use crate::ai::AIType;
use crate::special::{END_LUCK_MULTIPLIER, SpecialCard};
use crate::{Action, ConfigPlayer, DeckType, ErrorType, Game, GameError, MoveAction, PlayerType, Round};
use super::{TestGameBuilder, cards, play_special};

#[test]
fn config_update_and_validation_guards() {
    let mut game = Game::new();
    assert_eq!(game.round, Round::Room);

    // Duplicate player IDs rejected
    let mut dup_cfg = TestGameBuilder::new().build_config();
    dup_cfg.players = vec![ConfigPlayer::Human { id: 0 }, ConfigPlayer::Human { id: 0 }];
    assert_eq!(game.update_config(dup_cfg).unwrap_err(), GameError::DuplicateConfigID);

    // Room capacity exceeded rejected
    let over_cfg = TestGameBuilder::new().humans(3).max_players(2).build_config();
    assert_eq!(game.update_config(over_cfg).unwrap_err(), GameError::RoomFull);
    let valid_cfg = TestGameBuilder::new().humans(3).max_players(4).build_config();

    // Valid config applies fields cleanly
    game.update_config(valid_cfg).unwrap();
    assert_eq!(game.players.len(), 3);
    assert_eq!(game.ctx.starting_chips, 1000);
    assert_eq!(game.ctx.blind_size, 20);
    assert_eq!(game.ctx.deck_type, DeckType::Standard);

    // Config updates work in Room and Preround, and lock once hand enters Preflop
    let mut pr = Game::new();
    pr.update_config(TestGameBuilder::new().build_config()).unwrap();
    pr.initialise().unwrap();
    assert_eq!(pr.round, Round::Preround);
    pr.update_config(TestGameBuilder::new().humans(3).max_players(4).build_config()).unwrap();

    game.initialise().unwrap();
    assert_eq!(game.round, Round::Preround);
    game.start().unwrap();
    assert_eq!(game.round, Round::Preflop);
    assert_eq!(
        game.update_config(TestGameBuilder::new().build_config()).unwrap_err(),
        GameError::ConfigLocked
    );
}

#[test]
fn all_deck_types_build_expected_card_counts() {
    assert_eq!(DeckType::Standard.get_associated_deck().len(), 52);
    assert_eq!(DeckType::Half.get_associated_deck().len(), 26);
    assert_eq!(DeckType::Double.get_associated_deck().len(), 104);
    assert_eq!(DeckType::Restricted.get_associated_deck().len(), 36); // 6..=A (9 ranks) x 4 suits
    let one_joker = DeckType::JokerStandard.get_associated_deck();
    assert_eq!(one_joker.len(), 53);
    assert_eq!(one_joker.iter().filter(|c| matches!(c, crate::poker::ExpandedCard::Joker(_))).count(), 1);
    let two_joker = DeckType::TwoJokerStandard.get_associated_deck();
    assert_eq!(two_joker.len(), 54);
    assert_eq!(two_joker.iter().filter(|c| matches!(c, crate::poker::ExpandedCard::Joker(_))).count(), 2);

    // Fixed seed & DeckType::JokerStandard deal deterministically in TestGameBuilder
    let g1 = TestGameBuilder::new().humans(2).deck_type(DeckType::JokerStandard).seed(42).started();
    let g2 = TestGameBuilder::new().humans(2).deck_type(DeckType::JokerStandard).seed(42).started();
    assert_eq!(g1.deck.len(), 49);
    assert_eq!(g1.players[0].cards, g2.players[0].cards);
    assert_eq!(g1.players[1].cards, g2.players[1].cards);
}

#[test]
fn round_lifecycle_initialise_and_start_guards() {
    let mut game = Game::new();
    // Cannot start from Room
    assert_eq!(game.start().unwrap_err(), GameError::InvalidRound);
    game.update_config(TestGameBuilder::new().build_config()).unwrap();

    game.initialise().unwrap();
    assert_eq!(game.round, Round::Preround);
    assert_eq!(game.games_played, 0);

    // Cannot start again once already in Preflop, nor re-initialise mid-hand
    game.start().unwrap();
    assert_eq!(game.round, Round::Preflop);
    assert_eq!(game.start().unwrap_err(), GameError::InvalidRound);
    assert_eq!(game.initialise().unwrap_err(), GameError::InvalidRound);

    // Full street progression Preflop -> Flop -> Turn -> River -> Showdown
    for expected_round in [Round::Flop, Round::Turn, Round::River] {
        let a = game.get_current_turn_player_id();
        game.player_move(a, Action::Call).unwrap();
        let b = game.get_current_turn_player_id();
        game.player_move(b, Action::Call).unwrap();
        assert_eq!(game.round, expected_round);
        assert_eq!(game.bet, 0);
        assert_eq!(game.round_pool, 0);
    }
    assert_eq!(game.community.len(), 5);
    assert_eq!(game.pots.len(), 1);
    assert_eq!(game.pots[0].amount, 40);

    let a = game.get_current_turn_player_id();
    game.player_move(a, Action::Call).unwrap();
    let b = game.get_current_turn_player_id();
    game.player_move(b, Action::Call).unwrap();
    assert_eq!(game.round, Round::Showdown);

    // Initialising from GameEnd resets chips, bets, cards, capacity, and endless_mode
    game.players[0].special_cards.push(SpecialCard::ExtraSlot);
    game.special.add_extra_special_capacity(0, 1);
    game.endless_mode = true;
    game.round = Round::GameEnd;
    game.initialise().unwrap();

    assert_eq!(game.round, Round::Preround);
    assert!(!game.endless_mode);
    assert_eq!(game.games_played, 0);
    assert!(game.community.is_empty() && game.pots.is_empty());
    assert_eq!(game.player_special_card_limit(0), 0);
    assert!(game.players.iter().all(|p| p.chips == 1000 && p.total_bet == 0 && p.cards.is_empty()));
}

#[test]
fn player_move_validates_round_turn_and_double_primary_action() {
    let mut game = Game::new();
    game.update_config(TestGameBuilder::new().build_config()).unwrap();
    assert_eq!(game.player_move(0, Action::Call).unwrap_err(), GameError::InvalidRound);

    game.initialise().unwrap();
    assert_eq!(game.player_move(0, Action::Call).unwrap_err(), GameError::InvalidRound);

    game.start().unwrap();
    let first = game.get_current_turn_player_id();
    let second = game.players.iter().find(|p| p.id != first).unwrap().id;
    assert_eq!(game.player_move(second, Action::Call).unwrap_err(), GameError::InvalidTurn);

    // Internal apply_action double-act guard
    let first_idx = game.get_player_index(first).unwrap();
    game.apply_action(first_idx, Action::Call, &mut Vec::new()).unwrap();
    assert_eq!(
        game.apply_action(first_idx, Action::Call, &mut Vec::new()).unwrap_err(),
        GameError::PrimaryMoveAlreadyMade
    );

    // Finish via WinnerDraft -> Showdown -> GameEnd and confirm InvalidRound on each
    let mut g2 = TestGameBuilder::new().special_limit(3).started();
    let t0 = g2.get_current_turn_player_id();
    g2.player_move(t0, Action::Raise { amount: 100 }).unwrap();
    let t1 = g2.get_current_turn_player_id();
    g2.player_move(t1, Action::Fold).unwrap();
    assert_eq!(g2.round, Round::WinnerDraft);
    assert_eq!(g2.player_move(t0, Action::Call).unwrap_err(), GameError::InvalidRound);

    g2.skip_winner_draft(t0).unwrap();
    assert_eq!(g2.round, Round::Showdown);
    assert_eq!(g2.player_move(t0, Action::Call).unwrap_err(), GameError::InvalidRound);

    g2.round = Round::GameEnd;
    assert_eq!(g2.player_move(t0, Action::Call).unwrap_err(), GameError::InvalidRound);
}

#[test]
fn blinds_turn_order_and_short_stack_blinds_work_in_heads_up_and_three_player() {
    // 3-player game: dealer=0 -> SB=1 (10), BB=2 (20), UTG=0 acts first preflop
    let mut g3 = TestGameBuilder::new().humans(3).started();
    assert_eq!(g3.dealer_index, 0);
    assert_eq!(g3.players[1].round_bet, 10);
    assert_eq!(g3.players[2].round_bet, 20);
    assert_eq!(g3.get_current_turn_player_id(), 0);
    assert_eq!(g3.round_pool, 30);

    // Preflop fold in 3-player advances turn cleanly to exact next player (SB = 1)
    g3.player_move(0, Action::Fold).unwrap();
    assert_eq!(g3.round, Round::Preflop);
    assert_eq!(g3.get_current_turn_player_id(), 1);
    g3.player_move(1, Action::Call).unwrap();
    assert_eq!(g3.get_current_turn_player_id(), 2);
    g3.player_move(2, Action::Call).unwrap();
    assert_eq!(g3.round, Round::Flop);
    assert_eq!(g3.get_current_turn_player_id(), 1); // first postflop active left of dealer

    // Raise on Flop reopens action to already-acted player
    g3.player_move(1, Action::Call).unwrap();
    assert_eq!(g3.get_current_turn_player_id(), 2);
    g3.player_move(2, Action::Raise { amount: 40 }).unwrap();
    assert_eq!(g3.round, Round::Flop);
    assert_eq!(g3.get_current_turn_player_id(), 1);

    // Short-stack blinds: SB has 5 (<10), BB has 8 (<20) -> bet = max(5, 8) = 8, both all-in
    let mut short = TestGameBuilder::new().humans(2).initialised();
    short.players[0].chips = 8;
    short.players[1].chips = 5;
    short.start().unwrap();
    assert_eq!(short.round, Round::Showdown); // both all-in from blinds, runs out automatically!
    assert_eq!(short.community.len(), 5);
    assert_eq!(short.players.iter().map(|p| p.chips).sum::<i32>(), 13);
}

#[test]
fn fold_and_timeout_eliminate_player_and_award_pot_with_events() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(3).started();
    let sb = game.get_current_turn_player_id();
    let sb_idx = game.get_player_index(sb).unwrap();
    let bb = game.players.iter().find(|p| p.id != sb).unwrap().id;
    let bb_idx = game.get_player_index(bb).unwrap();
    let bb_chips_before = game.players[bb_idx].chips;

    // Timeout behaves identically to Fold and emits Action::Timeout
    let events = game.player_move(sb, Action::Timeout).unwrap();
    assert_eq!(game.round, Round::Showdown);
    assert!(game.players[sb_idx].folded);
    assert_eq!(game.players[bb_idx].chips, bb_chips_before + 30);
    assert!(game.pots.is_empty() && game.round_pool == 0);
    assert!(events.iter().any(|e| {
        e.actor_id == Some(sb) && matches!(e.action, MoveAction::Action { action: Action::Timeout, .. })
    }));

    // Explicit Fold emits Action::Fold and awards pot identically
    let mut fold_game = TestGameBuilder::new().humans(2).special_limit(3).started();
    let fsb = fold_game.get_current_turn_player_id();
    let fbb = fold_game.players.iter().find(|p| p.id != fsb).unwrap().id;
    let fbb_idx = fold_game.get_player_index(fbb).unwrap();
    let f_ev = fold_game.player_move(fsb, Action::Fold).unwrap();
    assert_eq!(fold_game.round, Round::Showdown);
    assert_eq!(fold_game.players[fbb_idx].chips, 1010);
    assert!(f_ev.iter().any(|e| {
        e.actor_id == Some(fsb) && matches!(e.action, MoveAction::Action { action: Action::Fold, .. })
    }));
}

#[test]
fn dealer_rotates_across_hands_and_skips_eliminated_players() {
    let mut game = TestGameBuilder::new().humans(3).started();
    assert_eq!(game.dealer_index, 0);

    // Hand 1 ends by folds -> dealer rotates 0 -> 1
    let t0 = game.get_current_turn_player_id();
    game.player_move(t0, Action::Fold).unwrap();
    let t1 = game.get_current_turn_player_id();
    game.player_move(t1, Action::Fold).unwrap();
    assert_eq!(game.round, Round::Showdown);

    game.start().unwrap();
    assert_eq!(game.dealer_index, 1);

    // Finish Hand 2 to Showdown, eliminate player at index 2, and verify Hand 3 skips index 2 -> 0
    let f0 = game.get_current_turn_player_id();
    game.player_move(f0, Action::Fold).unwrap();
    let f1 = game.get_current_turn_player_id();
    game.player_move(f1, Action::Fold).unwrap();
    assert_eq!(game.round, Round::Showdown);

    game.players[2].chips = 0;
    game.start().unwrap();
    assert_eq!(game.dealer_index, 0);
}

#[test]
fn try_add_player_queue_remove_and_force_remove_adjust_indices_cleanly() {
    let mut game = Game::new();
    game.update_config(TestGameBuilder::new().humans(2).max_players(3).build_config()).unwrap();

    // Can add in Room up to max_players
    let added_id = game.try_add_player(PlayerType::Human).unwrap();
    assert_eq!(added_id, 2);
    assert_eq!(game.try_add_player(PlayerType::Human).unwrap_err(), GameError::RoomFull);

    // With max_players > len after Preflop start, hits GameAlreadyStarted (not RoomFull)
    let mut mid = TestGameBuilder::new().humans(2).max_players(4).started();
    assert_eq!(mid.try_add_player(PlayerType::Human).unwrap_err(), GameError::GameAlreadyStarted);

    // queue_remove_player errors on unknown target and purges on end_hand with clockwise dealer rotation
    let mut qg = TestGameBuilder::new().humans(3).special_limit(3).started();
    assert_eq!(qg.queue_remove_player(999).unwrap_err(), GameError::InvalidTargetPlayer);
    qg.dealer_index = 2;
    qg.queue_remove_player(0).unwrap(); // removing id 0 shifts id 2 to index 1, then dealer advances to index 0 (id 1)
    let turn0 = qg.get_current_turn_player_id();
    qg.player_move(turn0, Action::Raise { amount: 100 }).unwrap();
    let turn1 = qg.get_current_turn_player_id();
    qg.player_move(turn1, Action::Fold).unwrap();
    let turn2 = qg.get_current_turn_player_id();
    if qg.round == Round::Preflop {
        qg.player_move(turn2, Action::Fold).unwrap();
    }
    qg.timeout_winner_draft();
    qg.end_hand(&mut Vec::new());
    assert_eq!(qg.players.len(), 2);
    assert!(!qg.players.iter().any(|p| p.id == 0));
    assert_eq!(qg.dealer_index, 0);
    assert_eq!(qg.players[qg.dealer_index].id, 1);

    // Queueing the dealer itself for removal lands dealer on the next clockwise survivor without skipping one
    let mut dq = TestGameBuilder::new().humans(3).started();
    dq.dealer_index = 1; // id 1
    dq.queue_remove_player(1).unwrap();
    dq.end_hand(&mut Vec::new());
    assert_eq!(dq.players.len(), 2);
    assert_eq!(dq.players[dq.dealer_index].id, 2);

    // force_remove_player shifts turn_index/dealer_index, clears WinnerDraft -> Showdown, and removes last -> Room
    let mut fg = TestGameBuilder::new().humans(3).special_limit(3).started();
    assert_eq!(fg.force_remove_player(999).unwrap_err(), GameError::UnknownPlayer);
    let active = fg.get_current_turn_player_id();
    fg.player_move(active, Action::Raise { amount: 100 }).unwrap();
    let n1 = fg.get_current_turn_player_id();
    fg.player_move(n1, Action::Fold).unwrap();
    let n2 = fg.get_current_turn_player_id();
    fg.player_move(n2, Action::Fold).unwrap();
    assert_eq!(fg.round, Round::WinnerDraft);
    fg.force_remove_player(active).unwrap();
    assert_eq!(fg.round, Round::Showdown);
    fg.force_remove_player(1).unwrap();
    fg.force_remove_player(2).unwrap();
    assert_eq!(fg.round, Round::Room);
    assert!(fg.players.is_empty());
}

#[test]
fn toggle_id_with_bot_swaps_types_auto_resolves_turn_and_pending_draft() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(3).started();
    let t0 = game.get_current_turn_player_id();
    game.player_move(t0, Action::Raise { amount: 100 }).unwrap();
    let t1 = game.get_current_turn_player_id();
    game.player_move(t1, Action::Fold).unwrap();
    assert_eq!(game.round, Round::WinnerDraft);

    // Swapping human winner with pending draft to bot auto-picks draft and advances to Showdown
    let bot_events = game.toggle_id_with_bot(t0, true).unwrap();
    assert!(bot_events.iter().any(|e| e.actor_id == Some(t0) && matches!(e.action, MoveAction::SwapBot)));
    assert_eq!(game.round, Round::Showdown);
    assert!(matches!(game.players[game.get_player_index(t0).unwrap()].player_type, PlayerType::Computer(_)));

    // Swapping back to human emits SwapHuman
    let human_events = game.toggle_id_with_bot(t0, false).unwrap();
    assert!(human_events.iter().any(|e| e.actor_id == Some(t0) && matches!(e.action, MoveAction::SwapHuman)));
    assert!(matches!(game.players[game.get_player_index(t0).unwrap()].player_type, PlayerType::Human));
    assert_eq!(game.toggle_id_with_bot(999, true).unwrap_err(), GameError::UnknownPlayer);
}

#[test]
fn bot_players_continue_after_human_fold_and_advance_turns_cleanly() {
    // 1 human + 2 bots: human folds preflop -> bots finish hand to Showdown automatically
    let mut game = TestGameBuilder::new()
        .humans(1)
        .bots(vec![AIType::Safe, AIType::Smart])
        .started();
    let human_id = 0usize;
    let first_actor = game.get_current_turn_player_id();
    assert_eq!(first_actor, human_id); // UTG in 3-player game is dealer_index=0
    let events = game.player_move(human_id, Action::Fold).unwrap();
    assert_eq!(game.round, Round::Showdown);
    assert!(events.iter().any(|e| e.actor_id == Some(1) || e.actor_id == Some(2)));

    // Human + bot: bot raise waits for human before dealing next street
    let mut hu = TestGameBuilder::new()
        .humans(1)
        .bots(vec![AIType::Risky])
        .started();
    let pre_turn = hu.get_current_turn_player_id();
    if pre_turn == 0 {
        hu.player_move(0, Action::Call).unwrap();
        let next_t = hu.get_current_turn_player_id();
        if hu.round == Round::Preflop && next_t == 0 {
            hu.player_move(0, Action::Call).unwrap();
        }
    }
    assert!(matches!(hu.round, Round::Preflop | Round::Flop | Round::Showdown));
}

#[test]
fn endless_mode_preserves_state_pins_luck_and_ends_on_elimination() {
    let mut game = TestGameBuilder::new()
        .humans(2)
        .special_limit(4)
        .round_limit(2)
        .started();

    assert_eq!(game.continue_endless().unwrap_err(), GameError::InvalidRound);

    // Carry-over state: ExtraSlot & AnteUp persist across GameEnd -> Endless
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards =
        vec![SpecialCard::ExtraSlot, SpecialCard::AnteUp];
    play_special(&mut game, p0, SpecialCard::ExtraSlot).unwrap();
    play_special(&mut game, p0, SpecialCard::AnteUp).unwrap();

    // Finish Hand 1 & Hand 2 to reach round_limit=2 -> GameEnd
    for _ in 0..2 {
        let f = game.get_current_turn_player_id();
        game.player_move(f, Action::Fold).unwrap();
        game.timeout_winner_draft();
        if game.round == Round::WinnerDraft || game.round == Round::Showdown {
            game.start().unwrap();
        }
    }

    assert_eq!(game.round, Round::GameEnd);
    assert_eq!(game.games_played, 2);
    assert!(game.can_continue_endless());
    let ante_before_endless = game.special.ante_multiplier();
    let limit_before_endless = game.player_special_card_limit(0);

    // Continue Endless -> Hand 3 starts (games_played stays 2 completed), endless_mode=true, progress_luck pinned
    let events = game.continue_endless().unwrap();
    assert!(game.endless_mode);
    assert!(!game.can_continue_endless());
    assert_eq!(game.round, Round::Preflop);
    assert_eq!(game.games_played, 2);
    assert!((game.progress_luck() - END_LUCK_MULTIPLIER).abs() < 1e-9);
    assert!((game.special.ante_multiplier() - ante_before_endless).abs() < 1e-9);
    assert_eq!(game.player_special_card_limit(0), limit_before_endless);
    assert!(events.iter().any(|e| matches!(e.action, MoveAction::DealHole { .. })));

    // Busting one player ends Endless game to Room when starting next hand
    let loser_idx = (game.players.iter().position(|p| p.id == p0).unwrap() + 1) % 2;
    let turn_id = game.get_current_turn_player_id();
    game.player_move(turn_id, Action::Fold).unwrap();
    game.timeout_winner_draft();
    assert_eq!(game.round, Round::Showdown);
    game.players[loser_idx].chips = 0;
    game.start().unwrap();
    assert_eq!(game.games_played, 3);
    assert_eq!(game.round, Round::Room);
    assert!(!game.can_continue_endless());
    assert_eq!(game.continue_endless().unwrap_err(), GameError::InvalidRound);
}

#[test]
fn endless_mode_requires_active_human_and_records_tied_winners_at_game_end() {
    let mut game = TestGameBuilder::new().humans(2).round_limit(1).started();
    let f = game.get_current_turn_player_id();
    game.player_move(f, Action::Fold).unwrap();
    game.end_hand(&mut Vec::new());
    assert_eq!(game.round, Round::GameEnd);
    assert!(game.can_continue_endless());

    // Simulate all humans removed -> can_continue_endless becomes false
    game.players[0].chips = 0;
    game.round = Round::GameEnd;
    assert!(!game.can_continue_endless());
    assert_eq!(game.continue_endless().unwrap_err(), GameError::InvalidRound);

    // Tied winner_ids when equal chips at GameEnd
    let mut tied = TestGameBuilder::new().humans(2).round_limit(1).initialised();
    tied.end_game();
    assert_eq!(tied.winner_ids, vec![0, 1]);
}

#[test]
fn move_event_contracts_preserve_point_in_time_cards_and_bet_deltas() {
    // 1. start() emits one public DealHole event per hole card per player
    let mut game = TestGameBuilder::new().humans(2).special_limit(1).initialised();
    let start_events = game.start().unwrap();
    for pid in [0usize, 1] {
        let hole_deals: Vec<_> = start_events
            .iter()
            .filter(|e| e.actor_id == Some(pid) && matches!(e.action, MoveAction::DealHole { count: 1, .. }))
            .collect();
        assert_eq!(hole_deals.len(), 2);
        assert!(hole_deals.iter().all(|e| !e.private));
    }

    // 2. Multi-street actions record exact bet_delta / round_bet / total_bet
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    let p0_start_rb = game.players[p0_idx].round_bet;
    let raise_ev = game.player_move(p0, Action::Raise { amount: 20 }).unwrap();
    let expected_delta = (20 + 20) - p0_start_rb;
    assert!(raise_ev.iter().any(|e| {
        e.actor_id == Some(p0)
            && matches!(
                e.action,
                MoveAction::Action {
                    action: Action::Raise { amount: 20 },
                    bet_delta: Some(d),
                    round_bet: Some(40),
                    total_bet: Some(40),
                } if d == expected_delta
            )
    }));

    // 3. Flop DealCommunity emits 1 batched event with no actor_id and preserves point-in-time card values before Joker overwrite
    let p1 = game.get_current_turn_player_id();
    let flop_ev = game.player_move(p1, Action::Call).unwrap();
    let comm_deals: Vec<_> = flop_ev
        .iter()
        .filter(|e| matches!(e.action, MoveAction::DealCommunity { .. }))
        .collect();
    assert_eq!(comm_deals.len(), 1);
    assert!(comm_deals[0].actor_id.is_none() && !comm_deals[0].private);
    let original_second = game.community[1];
    let mut rep_ev = Vec::new();
    game.replace_community_card(1, cards(&["joker"])[0], &mut rep_ev).unwrap();
    assert!(matches!(
        &comm_deals[0].action,
        MoveAction::DealCommunity { count: 3, cards, street }
            if street.as_deref() == Some("flop")
                && cards.len() == 3
                && matches!(cards.get(1), Some(crate::api::CardView::Visible { value, .. }) if *value == original_second.to_string())
    ));

    // 4. Capped special draw emits DealSpecial only for uncapped player
    let mut cap_game = TestGameBuilder::new().humans(2).special_limit(2).started();
    cap_game.players[0].special_cards = vec![SpecialCard::ChipBoost, SpecialCard::ChipBoost];
    let a = cap_game.get_current_turn_player_id();
    cap_game.player_move(a, Action::Call).unwrap();
    let b = cap_game.get_current_turn_player_id();
    let deal_ev = cap_game.player_move(b, Action::Call).unwrap();
    assert!(!deal_ev.iter().any(|e| e.actor_id == Some(0) && matches!(e.action, MoveAction::DealSpecial { .. })));
    assert!(deal_ev.iter().any(|e| e.actor_id == Some(1) && matches!(e.action, MoveAction::DealSpecial { count: 1, .. })));
}

#[test]
fn error_display_error_types_and_console_bot_draft_paths_work() {
    let errors = [
        GameError::InvalidConfig("bad".to_string()),
        GameError::ConfigLocked,
        GameError::InvalidRound,
        GameError::InvalidTurn,
        GameError::NoActiveTurnPlayer,
        GameError::UnknownPlayer,
        GameError::RoomFull,
        GameError::GameAlreadyStarted,
        GameError::InvalidPlayerType,
        GameError::InvalidAction,
        GameError::RaiseBelowMin,
        GameError::RaiseBlocked,
        GameError::SpecialCardsBlocked,
        GameError::SpecialCardNotOwned,
        GameError::InvalidTargetPlayer,
        GameError::CardIndexInvalid,
        GameError::TurnEndedBeforeAction,
        GameError::SpecialCardsFull,
        GameError::DuplicateConfigID,
        GameError::PrimaryMoveAlreadyMade,
        GameError::CardAlreadyVisible,
        GameError::HeldCardNotUsable,
        GameError::PreflopOnly,
        GameError::VendingOutOfStock,
        GameError::NotEnoughChips,
        GameError::NoCardToMimic,
    ];
    for err in &errors {
        assert!(!err.to_string().is_empty());
        assert!(matches!(err.error_type(), ErrorType::Error | ErrorType::Warning));
    }
    assert!(matches!(GameError::PreflopOnly.error_type(), ErrorType::Warning));
    assert!(matches!(GameError::InvalidRound.error_type(), ErrorType::Error));

    // Console /card_draft on bot + multi-hand /skip_hand + player GiveCard
    let mut game = TestGameBuilder::new().humans(1).bots(vec![AIType::Smart]).special_limit(3).round_limit(6).started();
    let (out, ev) = game
        .execute_console_command(crate::api::ConsoleCommand::CardDraft {
            player_id: 1,
            simulated_chips: Some(400),
        })
        .unwrap();
    assert!(matches!(out, crate::api::ConsoleCommandOutcome::BotCardDrafted { player_id: 1, .. }));
    assert!(!ev.is_empty());
    assert_eq!(game.players[1].special_cards.len(), 1);

    let (pgc, _) = game
        .execute_console_command(crate::api::ConsoleCommand::GiveCard {
            target: crate::api::CardTarget::Player(0),
            card: cards(&["as"])[0],
            count: 1,
        })
        .unwrap();
    assert!(matches!(pgc, crate::api::ConsoleCommandOutcome::CardGiven { .. }));

    let (sh, _) = game.execute_console_command(crate::api::ConsoleCommand::SkipHand { count: 3 }).unwrap();
    assert!(matches!(sh, crate::api::ConsoleCommandOutcome::HandsSkipped { skipped: 3, .. }));
}
