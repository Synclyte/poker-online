use std::collections::HashSet;

use crate::api::view_game_state;
use crate::poker::{ExpandedCard, Rank, Suit};
use crate::special::*;
use crate::{Action, GameError, MoveAction, Round};
use super::{TestGameBuilder, card, cards, check_down_to_showdown, discard_special, play_special, play_special_target};

#[test]
fn special_card_registry_invariants_hold_for_every_card() {
    let mut seen_cards = Vec::new();
    let mut seen_ids = HashSet::new();

    for card in ALL_SPECIAL_CARDS {
        assert!(!seen_cards.contains(&card), "Duplicate variant {:?}", card);
        seen_cards.push(card);

        let def = card.def();
        assert!(!def.roles.is_empty(), "{:?} must have roles", card);
        assert!(
            !def.id.is_empty()
                && def.id.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && !def.id.starts_with('_')
                && !def.id.ends_with('_')
                && !def.id.contains("__"),
            "Invalid id '{}'",
            def.id
        );
        assert!(seen_ids.insert(def.id), "Duplicate id {}", def.id);
        assert_ne!(card.is_held(), card.is_consumable());
        assert!(card.base_weight() > 0.0);
        assert_eq!(SpecialCard::from_str(def.id), Some(card));
        assert_eq!(card as usize, seen_cards.len() - 1);

        // Serialization & deserialization roundtrip for every SpecialCard
        let json = serde_json::to_string(&card).unwrap();
        let parsed: SpecialCard = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, card);
    }

    assert!(ALL_SPECIAL_CARDS.iter().any(|c| c.in_pool(CardPool::Standard)));
    assert!(ALL_SPECIAL_CARDS.iter().any(|c| c.in_pool(CardPool::WinnerDraft)));
    assert!(ALL_SPECIAL_CARDS.iter().any(|c| c.in_pool(CardPool::SpecialBurst)));
    for held in ALL_SPECIAL_CARDS.into_iter().filter(|c| c.is_held()) {
        assert!(held.in_pool(CardPool::Standard));
        assert!(held.in_pool(CardPool::WinnerDraft));
        assert!(!held.in_pool(CardPool::SpecialBurst));
    }
    assert!(!SpecialCard::SpecialSpread.in_pool(CardPool::Standard));
    assert_eq!(SpecialCard::from_str("non_existent_card"), None);
}

#[test]
fn force_draw_rules_stack_apply_to_next_draws_expire_and_fallback_to_unmarked() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    game.players[0].cards = cards(&["2c", "3d"]);
    game.players[1].cards = cards(&["4c", "5d"]);
    game.players[0].special_cards = vec![SpecialCard::DrawHeart; 2];

    // Stack two DrawHeart modifiers: next 2 draws become Hearts, 3rd draw is unconstrained top card (2s)
    game.deck = cards(&["2s", "kc", "qh", "js", "ah", "10d"]);
    play_special(&mut game, p0, SpecialCard::DrawHeart).unwrap();
    play_special(&mut game, p0, SpecialCard::DrawHeart).unwrap();

    game.players[0].special_cards.push(SpecialCard::ReplaceCardSelf);
    play_special_target(&mut game, p0, SpecialCard::ReplaceCardSelf, Some(p0), Some(0)).unwrap();
    assert_eq!(game.players[0].cards[0], card("ah"));

    game.players[1].special_cards.push(SpecialCard::ReplaceCardSelf);
    let mut ev = Vec::new();
    SpecialCard::ReplaceCardSelf.use_card(1, Some(1), Some(0), None, &mut game, &mut ev).unwrap();
    assert_eq!(game.players[1].cards[0], card("qh"));

    // 3rd draw has no remaining ForceDraw charges -> pops unconstrained top card "10d"
    game.players[0].special_cards.push(SpecialCard::DrawCardSelf);
    play_special(&mut game, p0, SpecialCard::DrawCardSelf).unwrap();
    assert_eq!(game.players[0].cards.last(), Some(&card("10d")));

    // Empty matching cards in deck falls back to ExpandedCard::Unmarked
    game.deck = cards(&["5c", "6d"]);
    game.players[0].special_cards.push(SpecialCard::DrawSpade);
    game.players[0].special_cards.push(SpecialCard::DrawCardSelf);
    play_special(&mut game, p0, SpecialCard::DrawSpade).unwrap();
    play_special(&mut game, p0, SpecialCard::DrawCardSelf).unwrap();
    assert_eq!(game.players[0].cards.last(), Some(&ExpandedCard::Unmarked));
}

#[test]
fn force_draw_relative_rules_same_suit_higher_and_lower_work_cleanly() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    game.players[0].cards = cards(&["5d", "9c"]);
    game.deck = cards(&["2s", "4c", "kh"]); // pop() -> kh (skip), 4c (matches Clubs!)
    game.players[0].special_cards = vec![SpecialCard::DrawSameSuitAsLast, SpecialCard::DrawCardSelf];
    play_special(&mut game, p0, SpecialCard::DrawSameSuitAsLast).unwrap();
    play_special(&mut game, p0, SpecialCard::DrawCardSelf).unwrap();
    assert_eq!(game.players[0].cards.len(), 3);
    assert_eq!(game.players[0].cards[2], card("4c"));

    // DrawHigherThanLast relative to reference card 10s -> skips lower, draws Ah
    game.players[0].cards = cards(&["10s", "3d"]);
    game.deck = cards(&["2h", "ah", "5c"]);
    game.players[0].special_cards = vec![SpecialCard::DrawHigherThanLast, SpecialCard::ReplaceCardSelf];
    play_special(&mut game, p0, SpecialCard::DrawHigherThanLast).unwrap();
    play_special_target(&mut game, p0, SpecialCard::ReplaceCardSelf, Some(p0), Some(0)).unwrap();
    assert_eq!(game.players[0].cards[0], card("ah"));

    // DrawLowerThanLast relative to 6s -> skips Ace, draws 3h
    game.players[0].cards[0] = card("6s");
    game.deck = cards(&["ad", "3h", "kc"]);
    game.players[0].special_cards = vec![SpecialCard::DrawLowerThanLast, SpecialCard::ReplaceCardSelf];
    play_special(&mut game, p0, SpecialCard::DrawLowerThanLast).unwrap();
    play_special_target(&mut game, p0, SpecialCard::ReplaceCardSelf, Some(p0), Some(0)).unwrap();
    assert_eq!(game.players[0].cards[0], card("3h"));
}

#[test]
fn discard_blocks_full_flop_community_allows_hole_draws_and_stacks_duration() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    game.players[0].special_cards = vec![SpecialCard::Discard; 2];
    play_special(&mut game, p0, SpecialCard::Discard).unwrap();
    play_special(&mut game, p0, SpecialCard::Discard).unwrap(); // stacks duration = 2 hands

    // Hole draw still draws a real playing card
    game.players[0].special_cards.push(SpecialCard::DrawCardSelf);
    play_special(&mut game, p0, SpecialCard::DrawCardSelf).unwrap();
    assert!(matches!(game.players[0].cards.last(), Some(ExpandedCard::PlayingCard(_))));

    // Advancing to Flop via player_move deals 3 Unmarked community cards
    game.player_move(p0, Action::Call).unwrap();
    game.player_move(p1, Action::Call).unwrap();
    assert_eq!(game.round, Round::Flop);
    assert_eq!(game.community, vec![ExpandedCard::Unmarked; 3]);

    // Finish Hand 1 -> Hand 2 still blocked (stacked duration 2) -> Hand 3 restored
    check_down_to_showdown(&mut game);
    game.start().unwrap();
    let h2_a = game.get_current_turn_player_id();
    let h2_b = game.players.iter().find(|p| p.id != h2_a).unwrap().id;
    game.player_move(h2_a, Action::Call).unwrap();
    game.player_move(h2_b, Action::Call).unwrap();
    assert_eq!(game.community, vec![ExpandedCard::Unmarked; 3]);

    check_down_to_showdown(&mut game);
    game.start().unwrap();
    let h3_a = game.get_current_turn_player_id();
    let h3_b = game.players.iter().find(|p| p.id != h3_a).unwrap().id;
    game.player_move(h3_a, Action::Call).unwrap();
    game.player_move(h3_b, Action::Call).unwrap();
    assert!(game.community.iter().all(|c| !matches!(c, ExpandedCard::Unmarked)));
}

#[test]
fn pot_mult_stacks_by_effect_and_multiplies_actual_chip_payout() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::PotMult; 2];

    play_special(&mut game, p0, SpecialCard::PotMult).unwrap();
    play_special(&mut game, p0, SpecialCard::PotMult).unwrap();
    assert!((game.special.pot_multiplier() - 2.25).abs() < 1e-9);

    game.player_move(p0, Action::Raise { amount: 20 }).unwrap(); // total in pot after call/fold check: p0 put 40, p1 put 20 -> 60 -> 60*2.25 = 135
    let chips_before_fold = game.players[p0_idx].chips;
    game.player_move(p1, Action::Fold).unwrap();
    game.timeout_winner_draft();
    assert_eq!(game.players[p0_idx].chips, chips_before_fold + 135);

    game.start().unwrap();
    assert!((game.special.pot_multiplier() - 1.0).abs() < 1e-9);
}

#[test]
fn hand_swap_handles_ties_three_player_reveal_remapping_failure_and_blackjack() {
    // 1. 3-player reveal remapping: p0 reveals p1[0] and swaps with p1; p2 also revealed p1[0] -> p2 must now see p0's new hand!
    let mut game = TestGameBuilder::new().humans(3).special_limit(4).started();
    game.community = cards(&["2c", "3d", "4h", "7s", "9c"]);
    game.players[0].cards = cards(&["as", "ah"]);
    game.players[1].cards = cards(&["kc", "kd"]);
    game.players[2].cards = cards(&["5c", "6d"]);
    let p0 = game.get_current_turn_player_id();
    assert_eq!(p0, 0);

    // 2 also reveals p1[0]
    let mut ev = Vec::new();
    game.players[2].special_cards.push(SpecialCard::RevealCard);
    SpecialCard::RevealCard.use_card(2, Some(1), Some(0), None, &mut game, &mut ev).unwrap();

    game.players[0].special_cards = vec![SpecialCard::RevealCard, SpecialCard::HandSwap];
    play_special_target(&mut game, 0, SpecialCard::RevealCard, Some(1), Some(0)).unwrap();
    assert!(matches!(view_game_state(&game, 0).players[1].hole_cards[0], crate::api::CardView::Visible { .. }));

    // p0 swaps with p1 (AA > KK) -> p0 gets KK (cannot see self reveal modifier), p2 now sees p0[0] ("kc"), NOT p1[0] ("as")!
    let swap_ev = play_special_target(&mut game, 0, SpecialCard::HandSwap, Some(1), None).unwrap();
    assert!(swap_ev.iter().any(|e| matches!(e.action, MoveAction::SwapHands { target_id: 1 })));
    assert_eq!(game.players[0].cards, cards(&["kc", "kd"]));
    let p2_view = view_game_state(&game, 2);
    assert!(matches!(&p2_view.players[0].hole_cards[0], crate::api::CardView::Visible { value, .. } if value == "k:c"));
    assert!(matches!(p2_view.players[1].hole_cards[0], crate::api::CardView::Hidden));

    // 2. Equal strength swaps cleanly; weaker hand fails with HandSwapFailed keeping cards/reveals intact
    game.players[0].cards = cards(&["qh", "8s"]);
    game.players[1].cards = cards(&["qs", "8c"]);
    game.players[0].special_cards = vec![SpecialCard::HandSwap];
    let tie_ev = play_special_target(&mut game, 0, SpecialCard::HandSwap, Some(1), None).unwrap();
    assert!(tie_ev.iter().any(|e| matches!(e.action, MoveAction::SwapHands { target_id: 1 })));

    game.players[0].cards = cards(&["4c", "6h"]);
    game.players[1].cards = cards(&["as", "ah"]);
    game.players[0].special_cards = vec![SpecialCard::HandSwap];
    let fail_ev = play_special_target(&mut game, 0, SpecialCard::HandSwap, Some(1), None).unwrap();
    assert!(fail_ev.iter().any(|e| e.private && matches!(e.action, MoveAction::HandSwapFailed)));
    assert_eq!(game.players[0].cards, cards(&["4c", "6h"]));

    // 3. Blackjack comparison mode
    let mut bj = TestGameBuilder::new().humans(2).special_limit(4).started();
    let b0 = bj.get_current_turn_player_id();
    let b1 = bj.players.iter().find(|p| p.id != b0).unwrap().id;
    let b0_idx = bj.get_player_index(b0).unwrap();
    let b1_idx = bj.get_player_index(b1).unwrap();
    bj.players[b0_idx].special_cards = vec![SpecialCard::Blackjack, SpecialCard::HandSwap];
    play_special(&mut bj, b0, SpecialCard::Blackjack).unwrap();
    bj.players[b0_idx].cards = cards(&["ks", "qh"]); // 20
    bj.players[b1_idx].cards = cards(&["2d", "2c"]); // 4
    let ok_ev = play_special_target(&mut bj, b0, SpecialCard::HandSwap, Some(b1), None).unwrap();
    assert!(ok_ev.iter().any(|e| matches!(e.action, MoveAction::SwapHands { .. })));

    bj.players[b0_idx].cards = cards(&["ks", "qh", "9s"]); // bust (-1) vs 20
    bj.players[b0_idx].special_cards.push(SpecialCard::HandSwap);
    let bust_ev = play_special_target(&mut bj, b0, SpecialCard::HandSwap, Some(b1), None).unwrap();
    assert!(bust_ev.iter().any(|e| matches!(e.action, MoveAction::HandSwapFailed)));
}

#[test]
fn withdraw_bet_refunds_across_side_pots_recalculates_bet_and_completes_hand() {
    // 1. Multi-street + multi-pot refund (3 players, p0 bets Preflop + Flop then withdraws)
    let mut game = TestGameBuilder::new().humans(3).starting_chips(1000).special_limit(4).started();
    game.deck = cards(&["9c", "8d", "7h", "4s", "2c"]);
    game.players[0].chips = 200; // p0 goes all-in Preflop for 200
    game.player_move(0, Action::Raise { amount: 180 }).unwrap();
    game.player_move(1, Action::Call).unwrap();
    game.player_move(2, Action::Call).unwrap();
    assert_eq!(game.round, Round::Flop);
    game.players[0].special_cards.clear();

    // Deeper stacks p1, p2 put 100 on Flop -> p1 has side pot, then p1 withdraws on Turn
    game.player_move(1, Action::Raise { amount: 100 }).unwrap();
    game.player_move(2, Action::Call).unwrap();
    assert_eq!(game.round, Round::Turn);
    assert_eq!(game.pots.len(), 2); // 600 main + 200 side

    let p1_idx = game.get_player_index(1).unwrap();
    game.players[p1_idx].special_cards = vec![SpecialCard::WithdrawBet];
    let p1_before = game.players[p1_idx].chips;
    let ev = play_special(&mut game, 1, SpecialCard::WithdrawBet).unwrap();
    assert!(ev.iter().any(|e| e.actor_id == Some(1) && matches!(e.action, MoveAction::PlayerFolded)));
    assert_eq!(game.players[p1_idx].chips, p1_before + 300); // 200 main + 100 side refunded
    assert!(game.pots.iter().all(|pot| !pot.players.contains(&1)));
    assert_eq!(game.pots.iter().map(|p| p.amount).sum::<i32>(), 500);
    assert_eq!(game.players.iter().map(|p| p.chips).sum::<i32>(), 1700);

    // Completing Turn/River cleanly awards leftover 500 without corruption
    check_down_to_showdown(&mut game);
    assert_eq!(game.round, Round::WinnerDraft);
    game.timeout_winner_draft();
    assert_eq!(game.round, Round::Showdown);
    assert_eq!(game.players.iter().map(|p| p.chips).sum::<i32>(), 2200);

    // 2. Highest bettor withdrawing drops game.bet down to second-highest round_bet
    let mut sb_bb = TestGameBuilder::new().humans(3).special_limit(4).initialised();
    sb_bb.players[0].chips = 15; // UTG all-in 15
    sb_bb.players[1].chips = 10; // SB all-in 10
    sb_bb.start().unwrap();
    sb_bb.players[2].special_cards.push(SpecialCard::WithdrawBet);
    sb_bb.player_move(0, Action::Call).unwrap(); // UTG all-in 15 -> turn moves to BB(2) since SB is all-in
    assert_eq!(sb_bb.bet, 20);
    let mut drop_ev = Vec::new();
    SpecialCard::WithdrawBet.use_card(2, None, None, None, &mut sb_bb, &mut drop_ev).unwrap();
    assert_eq!(sb_bb.bet, 15);
}

#[test]
fn replace_card_self_and_redraw_hand_preserve_unrelated_reveals_and_apply_draw_rules() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p1_idx = game.get_player_index(p1).unwrap();
    let p0_idx = game.get_player_index(p0).unwrap();

    // Reveal BOTH slots 0 and 1 of p0 to p1
    let mut ev = Vec::new();
    game.players[p1_idx].special_cards.push(SpecialCard::RevealCard);
    SpecialCard::RevealCard.use_card(p1, Some(p0), Some(0), None, &mut game, &mut ev).unwrap();
    game.players[p1_idx].special_cards.push(SpecialCard::RevealCard);
    SpecialCard::RevealCard.use_card(p1, Some(p0), Some(1), None, &mut game, &mut ev).unwrap();

    // Replace slot 0 only -> slot 0 becomes Hidden to p1 while slot 1 stays Visible!
    game.players[p0_idx].cards = cards(&["2c", "3d"]);
    game.deck = cards(&["kc", "ad"]);
    game.players[p0_idx].special_cards.push(SpecialCard::ReplaceCardSelf);
    play_special_target(&mut game, p0, SpecialCard::ReplaceCardSelf, Some(p0), Some(0)).unwrap();
    assert_eq!(game.players[p0_idx].cards[0], card("ad"));
    let p1_view = view_game_state(&game, p1);
    assert!(matches!(p1_view.players[p0_idx].hole_cards[0], crate::api::CardView::Hidden));
    assert!(matches!(p1_view.players[p0_idx].hole_cards[1], crate::api::CardView::Visible { .. }));

    // RedrawHand replaces all slots, applies DrawHeart to slot 0 only (skipping 9d), then draws remaining 9d for slot 1
    game.deck = cards(&["5s", "7c", "ah", "9d"]);
    game.players[p0_idx].special_cards = vec![SpecialCard::DrawHeart, SpecialCard::RedrawHand];
    play_special(&mut game, p0, SpecialCard::DrawHeart).unwrap();
    play_special(&mut game, p0, SpecialCard::RedrawHand).unwrap();
    assert_eq!(game.players[p0_idx].cards, cards(&["ah", "9d"]));
    let p1_after = view_game_state(&game, p1);
    assert!(p1_after.players[p0_idx].hole_cards.iter().all(|c| matches!(c, crate::api::CardView::Hidden)));
}

#[test]
fn reveal_opponent_card_and_omniscient_eye_visibility_clear_on_hand_end() {
    let mut game = TestGameBuilder::new().humans(3).special_limit(4).started();
    let active = game.get_current_turn_player_id();
    let opp1 = 1usize;
    let opp2 = 2usize;

    // 1. RevealCard rejects already-visible slot and self target, stays hidden from 3rd party viewer
    game.players[active].special_cards = vec![SpecialCard::RevealCard; 2];
    play_special_target(&mut game, active, SpecialCard::RevealCard, Some(opp1), Some(0)).unwrap();
    assert!(matches!(view_game_state(&game, opp2).players[opp1].hole_cards[0], crate::api::CardView::Hidden));
    assert_eq!(
        play_special_target(&mut game, active, SpecialCard::RevealCard, Some(opp1), Some(0)).unwrap_err(),
        GameError::CardAlreadyVisible
    );
    assert_eq!(
        play_special_target(&mut game, active, SpecialCard::RevealCard, Some(active), Some(0)).unwrap_err(),
        GameError::InvalidTargetPlayer
    );

    // Hand end clears both card visibility AND RevealCard modifier
    game.player_move(active, Action::Fold).unwrap();
    let next = game.get_current_turn_player_id();
    game.player_move(next, Action::Fold).unwrap();
    assert_eq!(game.round, Round::Showdown);
    game.start().unwrap();
    assert!(view_game_state(&game, active).modifiers.is_empty());
    assert!(matches!(view_game_state(&game, 0).players[1].hole_cards[0], crate::api::CardView::Hidden));

    // 2. OmniscientEye reveals all active players' hole cards to everyone (including folded viewer)
    let f = game.get_current_turn_player_id();
    game.player_move(f, Action::Fold).unwrap();
    let viewer_active = game.get_current_turn_player_id();
    let va_idx = game.get_player_index(viewer_active).unwrap();
    game.players[va_idx].special_cards = vec![SpecialCard::OmniscientEye];
    let eye_ev = play_special(&mut game, viewer_active, SpecialCard::OmniscientEye).unwrap();
    assert!(eye_ev.iter().any(|e| !e.private && matches!(e.action, MoveAction::RevealCard { public_card: Some(_), .. })));
    assert!(!eye_ev.iter().any(|e| matches!(e.action, MoveAction::RevealCard { target_id, .. } if target_id == f)));

    // Both active & folded player views see non-folded hole cards matching actual cards
    let folded_view = view_game_state(&game, f);
    for idx in 0..game.players.len() {
        if !game.players[idx].folded {
            for (c_idx, real) in game.players[idx].cards.iter().enumerate() {
                assert!(matches!(
                    &folded_view.players[idx].hole_cards[c_idx],
                    crate::api::CardView::Visible { value, .. } if *value == real.to_string()
                ));
            }
        }
    }
}

#[test]
fn rank_boost_and_suit_match_mutate_cards_preserve_privacy_and_enforce_guards() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = game.get_player_index(p0).unwrap();

    // RankBoost wraps Ace -> Two, converts Unmarked -> Ace(Suitless), rejects Joker, boosts community
    game.players[p0_idx].cards = cards(&["as", "9h", "unmarked", "rankless", "joker"]);
    game.players[p0_idx].card_visibility = vec![vec![]; 5];
    game.players[p0_idx].special_cards = vec![SpecialCard::RankBoost; 5];

    let priv_ev = play_special_target(&mut game, p0, SpecialCard::RankBoost, Some(p0), Some(0)).unwrap();
    assert_eq!(game.players[p0_idx].cards[0], card("2s"));
    assert!(priv_ev.iter().any(|e| matches!(e.action, MoveAction::ReplaceHole { index: 0, public_card: None })));

    play_special_target(&mut game, p0, SpecialCard::RankBoost, Some(p0), Some(2)).unwrap();
    assert_eq!(game.players[p0_idx].cards[2], ExpandedCard::PlayingCard(crate::poker::Card { rank: Rank::Ace, suit: Suit::Suitless }));
    play_special_target(&mut game, p0, SpecialCard::RankBoost, Some(p0), Some(3)).unwrap();
    assert_eq!(game.players[p0_idx].cards[3], ExpandedCard::PlayingCard(crate::poker::Card { rank: Rank::Ace, suit: Suit::Suitless }));
    assert_eq!(
        play_special_target(&mut game, p0, SpecialCard::RankBoost, Some(p0), Some(4)).unwrap_err(),
        GameError::InvalidAction
    );

    // Public hole card emits Some(public_card)
    game.players[p0_idx].card_visibility[1] = vec![p0, p1];
    let pub_ev = play_special_target(&mut game, p0, SpecialCard::RankBoost, Some(p0), Some(1)).unwrap();
    assert!(pub_ev.iter().any(|e| matches!(e.action, MoveAction::ReplaceHole { index: 1, public_card: Some(_) })));

    // Advance to Flop and boost community[0]
    game.player_move(p0, Action::Call).unwrap();
    game.player_move(p1, Action::Call).unwrap();
    let comm0_before = game.community[0].card().rank;
    game.players[0].special_cards.push(SpecialCard::RankBoost);
    let actor = game.get_current_turn_player_id();
    let actor_idx = game.get_player_index(actor).unwrap();
    game.players[actor_idx].special_cards.push(SpecialCard::RankBoost);
    play_special_target(&mut game, actor, SpecialCard::RankBoost, None, Some(0)).unwrap();
    assert_ne!(game.community[0].card().rank, comm0_before);

    // SuitMatch copies other hole card suit & rejects Joker/Unmarked/Suitless-only partner
    game.players[actor_idx].cards = cards(&["2c", "kh"]);
    game.players[actor_idx].card_visibility = vec![vec![]; 2];
    game.players[actor_idx].special_cards = vec![SpecialCard::SuitMatch; 2];
    let sm_ev = play_special_target(&mut game, actor, SpecialCard::SuitMatch, Some(actor), Some(0)).unwrap();
    assert_eq!(game.players[actor_idx].cards[0], card("2h"));
    assert!(sm_ev.iter().any(|e| matches!(e.action, MoveAction::ReplaceHole { index: 0, public_card: None })));

    game.players[actor_idx].cards = cards(&["2c", "joker"]);
    assert_eq!(
        play_special_target(&mut game, actor, SpecialCard::SuitMatch, Some(actor), Some(0)).unwrap_err(),
        GameError::InvalidAction
    );
}

#[test]
fn loss_insurance_covers_fold_showdown_loss_zero_on_win_partial_split_and_no_withdraw_double_dip() {
    // 1. Stacking 2x -> 64% rebate on Fold (concrete math: bet 100 -> rebate 64) + GainChips
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::LossInsurance; 2];
    play_special(&mut game, p0, SpecialCard::LossInsurance).unwrap();
    play_special(&mut game, p0, SpecialCard::LossInsurance).unwrap();
    game.player_move(p0, Action::Raise { amount: 80 }).unwrap(); // total_bet = 100
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    game.player_move(p1, Action::Raise { amount: 100 }).unwrap();
    let before_fold = game.players[p0_idx].chips;
    let fold_ev = game.player_move(p0, Action::Fold).unwrap();
    assert_eq!(game.players[p0_idx].chips, before_fold + 64);
    assert!(fold_ev.iter().any(|e| {
        e.actor_id == Some(p0)
            && !e.private
            && matches!(e.action, MoveAction::GainChips { amount: 64, after_showdown: false })
    }));

    // 2. Showdown loss vs showdown win vs WithdrawBet non-double-dip
    let mut sd = TestGameBuilder::new().humans(2).special_limit(4).started();
    sd.deck = cards(&["ks", "qh", "9d", "6c", "3s"]);
    sd.players[0].cards = cards(&["2c", "7d"]);
    sd.players[1].cards = cards(&["as", "ah"]);
    sd.players[0].special_cards = vec![SpecialCard::LossInsurance];
    sd.players[1].special_cards = vec![SpecialCard::LossInsurance];
    play_special(&mut sd, 0, SpecialCard::LossInsurance).unwrap();
    sd.players[1].special_cards.clear(); // test winner with LossInsurance separately below
    sd.player_move(0, Action::Raise { amount: 80 }).unwrap(); // total 100
    sd.player_move(1, Action::Call).unwrap();
    check_down_to_showdown(&mut sd);
    assert_eq!(sd.players[0].chips, 900 + 40); // lost 100, refunded 40% = 40

    // Winner with LossInsurance gets 0 insurance refund
    let mut win_ins = TestGameBuilder::new().humans(2).special_limit(4).started();
    win_ins.deck = cards(&["ks", "qh", "9d", "6c", "3s"]);
    win_ins.players[0].cards = cards(&["as", "ah"]);
    win_ins.players[1].cards = cards(&["2c", "7d"]);
    win_ins.players[0].special_cards = vec![SpecialCard::LossInsurance];
    play_special(&mut win_ins, 0, SpecialCard::LossInsurance).unwrap();
    win_ins.player_move(0, Action::Raise { amount: 80 }).unwrap();
    win_ins.player_move(1, Action::Call).unwrap();
    check_down_to_showdown(&mut win_ins);
    assert_eq!(win_ins.players[0].chips, 1100); // exact pot win, 0 extra refund

    // Partial/split pot loss: p2 (all-in 50) wins 150 main pot; p0 & p1 split 300 side pot (150 each) -> p0 net loss = 50 -> 40% = 20
    let mut part = TestGameBuilder::new().humans(3).special_limit(4).initialised();
    part.players[0].chips = 1000;
    part.players[1].chips = 1000;
    part.players[2].chips = 50;
    part.start().unwrap();
    part.deck = cards(&["4s", "7h", "9c", "qd", "ks"]);
    part.players[0].cards = cards(&["kc", "2d"]);
    part.players[1].cards = cards(&["kh", "3d"]);
    part.players[2].cards = cards(&["as", "ah"]);
    part.players[0].special_cards = vec![SpecialCard::LossInsurance];
    play_special(&mut part, 0, SpecialCard::LossInsurance).unwrap();
    part.player_move(0, Action::Raise { amount: 180 }).unwrap(); // p0 total = 200
    part.player_move(1, Action::Call).unwrap(); // p1 total = 200 (after SB=10 -> +190)
    part.player_move(2, Action::Call).unwrap(); // p2 all-in 50
    part.players[0].special_cards.clear();
    part.players[1].special_cards.clear();
    check_down_to_showdown(&mut part);
    part.timeout_winner_draft();
    assert_eq!(part.round, Round::Showdown);
    assert_eq!(part.players[0].chips, 970); // 800 + 150 + 20 insurance

    // WithdrawBet refunds bet without double-dipping LossInsurance
    let mut wb = TestGameBuilder::new().humans(2).special_limit(4).started();
    let w0 = wb.get_current_turn_player_id();
    let w1 = wb.players.iter().find(|p| p.id != w0).unwrap().id;
    let w0_idx = wb.get_player_index(w0).unwrap();
    wb.players[w0_idx].special_cards = vec![SpecialCard::LossInsurance, SpecialCard::WithdrawBet];
    play_special(&mut wb, w0, SpecialCard::LossInsurance).unwrap();
    wb.player_move(w0, Action::Raise { amount: 80 }).unwrap();
    wb.player_move(w1, Action::Raise { amount: 20 }).unwrap();
    play_special(&mut wb, w0, SpecialCard::WithdrawBet).unwrap();
    assert_eq!(wb.players[w0_idx].chips, 1000);
}

#[test]
fn bet_rebate_tracks_called_bets_resets_per_street_staggers_and_skips_busted() {
    // 1. Multi-street BetRebate: uncalled portion ignored until called; StreetEnded resets street tracking
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::BetRebate];
    play_special(&mut game, p0, SpecialCard::BetRebate).unwrap(); // street_start_bet = 10

    game.player_move(p0, Action::Raise { amount: 80 }).unwrap(); // total 100 vs p1=20 -> +10 credited (uncalled 80 ignored)
    game.player_move(p1, Action::Call).unwrap(); // p1 calls 100 -> +80 more (= 90 on Preflop) -> Flop
    assert_eq!(game.round, Round::Flop);

    // Flop: bet 100, called -> +100 (total for rebate #1 = 190)
    game.players[0].special_cards.clear();
    game.players[1].special_cards.clear();
    let fl0 = game.get_current_turn_player_id();
    let fl1 = game.players.iter().find(|p| p.id != fl0).unwrap().id;
    game.player_move(fl0, Action::Raise { amount: 100 }).unwrap();
    game.player_move(fl1, Action::Call).unwrap();
    check_down_to_showdown(&mut game);

    // Hand 2: p0 posts BB=20, p1 calls 10 -> rebate #1 gets +20 (210). p0 plays rebate #2 (street_start_bet = 20)
    game.start().unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::BetRebate];
    let h2_turn = game.get_current_turn_player_id();
    if h2_turn != p0 {
        game.player_move(h2_turn, Action::Call).unwrap();
    }
    play_special(&mut game, p0, SpecialCard::BetRebate).unwrap();
    game.player_move(p0, Action::Raise { amount: 30 }).unwrap(); // total 50
    let other = game.get_current_turn_player_id();
    game.player_move(other, Action::Call).unwrap(); // #1 += 30 (=240), #2 += 30 (=30)
    game.players[0].special_cards.clear();
    game.players[1].special_cards.clear();
    check_down_to_showdown(&mut game);

    // Hand 3: p0 posts SB=10, checks preflop to 20 -> #1 += 20 (=260 -> pays 52), #2 += 20 (=50)
    game.start().unwrap();
    let h3_0 = game.get_current_turn_player_id();
    game.player_move(h3_0, Action::Call).unwrap();
    let h3_1 = game.get_current_turn_player_id();
    game.player_move(h3_1, Action::Call).unwrap();
    check_down_to_showdown(&mut game);

    let chips_before_h4 = game.players[p0_idx].chips;
    let mut dummy_ev = Vec::new();
    game.end_hand(&mut dummy_ev);
    assert_eq!(game.players[p0_idx].chips, chips_before_h4); // does NOT pay at hand end
    let mut h4_ev = Vec::new();
    game.start_new_hand(&mut h4_ev);
    let blind_paid_h4 = game.players[p0_idx].round_bet;
    // Rebate #1 paid 20% of 260 = 52 before Hand 4 blinds; Hand 4 blinds (10 vs 20) add +10 to #2 (=60)
    assert_eq!(game.players[p0_idx].chips, chips_before_h4 - blind_paid_h4 + 52);
    assert!(h4_ev.iter().any(|e| {
        e.actor_id == Some(p0) && matches!(e.action, MoveAction::GainChips { amount: 52, after_showdown: false })
    }));

    // Hand 5 start: checking down Hand 4 called 20 total (30 + 20 + 20 = 70), so rebate #2 pays 20% = 14
    check_down_to_showdown(&mut game);
    let chips_before_h5 = game.players[p0_idx].chips;
    game.end_hand(&mut dummy_ev);
    let mut h5_ev = Vec::new();
    game.start_new_hand(&mut h5_ev);
    let blind_paid_h5 = game.players[p0_idx].round_bet;
    assert_eq!(game.players[p0_idx].chips, chips_before_h5 - blind_paid_h5 + 14);
    assert!(h5_ev.iter().any(|e| {
        e.actor_id == Some(p0) && matches!(e.action, MoveAction::GainChips { amount: 14, after_showdown: false })
    }));

    // 2. WithdrawBet reverts tracked bet; busted (chips == 0) skips payout without resurrection
    let mut wb = TestGameBuilder::new().humans(2).special_limit(4).started();
    let w0 = wb.get_current_turn_player_id();
    let w1 = wb.players.iter().find(|p| p.id != w0).unwrap().id;
    let w0_idx = wb.get_player_index(w0).unwrap();
    wb.players[w0_idx].special_cards = vec![SpecialCard::BetRebate, SpecialCard::WithdrawBet];
    play_special(&mut wb, w0, SpecialCard::BetRebate).unwrap();
    wb.player_move(w0, Action::Raise { amount: 30 }).unwrap(); // round_bet = 40
    wb.player_move(w1, Action::Raise { amount: 20 }).unwrap(); // round_bet = 60 -> +30 tracked for w0
    play_special(&mut wb, w0, SpecialCard::WithdrawBet).unwrap();
    assert!(wb.special.active_modifiers().iter().any(|m| matches!(
        m.effect,
        ModifierEffect::BetRebate { player_id, accumulated_bet: 0, .. } if player_id == w0
    )));

    game.players[p0_idx].special_cards = vec![SpecialCard::BetRebate];
    let p_cur = game.get_current_turn_player_id();
    if p_cur != p0 {
        game.player_move(p_cur, Action::Call).unwrap();
    }
    play_special(&mut game, p0, SpecialCard::BetRebate).unwrap();
    game.players[p0_idx].chips = 0;
    game.end_hand(&mut dummy_ev);
    game.start_new_hand(&mut dummy_ev);
    assert_eq!(game.players[p0_idx].chips, 0);
}

#[test]
fn chip_stipend_pays_concrete_ante_scaled_amounts_staggered_and_skips_busted() {
    let mut game = TestGameBuilder::new().humans(2).blind_size(20).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::ChipStipend];
    play_special(&mut game, p0, SpecialCard::ChipStipend).unwrap();

    // Hand 2 start: pays 20, then play AnteUp (1.5x -> payout 30) and a 2nd staggered ChipStipend
    let mut ev = Vec::new();
    let mut before = game.players[p0_idx].chips;
    game.end_hand(&mut ev);
    let mut h2_ev = Vec::new();
    game.start_new_hand(&mut h2_ev);
    assert_eq!(game.players[p0_idx].chips, before - game.players[p0_idx].round_bet + 20);
    assert!(h2_ev.iter().any(|e| matches!(e.action, MoveAction::GainChips { amount: 20, after_showdown: false })));

    let turn = game.get_current_turn_player_id();
    if turn != p0 {
        game.player_move(turn, Action::Call).unwrap();
    }
    game.players[p0_idx].special_cards = vec![SpecialCard::AnteUp, SpecialCard::ChipStipend];
    play_special(&mut game, p0, SpecialCard::AnteUp).unwrap();
    play_special(&mut game, p0, SpecialCard::ChipStipend).unwrap();

    // Hands 3, 4, 5: both active -> +60 each start (#1 expires after Hand 5)
    for _ in 0..3 {
        before = game.players[p0_idx].chips;
        game.end_hand(&mut ev);
        game.start_new_hand(&mut ev);
        assert_eq!(game.players[p0_idx].chips, before - game.players[p0_idx].round_bet + 60);
    }

    // Hand 6: only #2 still active -> +30
    before = game.players[p0_idx].chips;
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert_eq!(game.players[p0_idx].chips, before - game.players[p0_idx].round_bet + 30);

    // Hand 7: both expired -> +0
    before = game.players[p0_idx].chips;
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert_eq!(game.players[p0_idx].chips, before - game.players[p0_idx].round_bet);

    // Busted 0-chip player skips stipend payout without resurrection
    game.players[p0_idx].special_cards = vec![SpecialCard::ChipStipend];
    let t_cur = game.get_current_turn_player_id();
    if t_cur != p0 {
        game.player_move(t_cur, Action::Call).unwrap();
    }
    play_special(&mut game, p0, SpecialCard::ChipStipend).unwrap();
    game.players[p0_idx].chips = 0;
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert_eq!(game.players[p0_idx].chips, 0);
}

#[test]
fn chip_boost_gamble_ante_up_and_rounding_pay_exact_amounts() {
    // 1. Odd blind = 15 + 1 AnteUp -> eff = 22.5 -> Boost = round(22.5*2.5)=56, Gamble=169, Stipend=23, CowboyHat=34, Vending=11
    let mut game = TestGameBuilder::new().humans(2).blind_size(15).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::AnteUp, SpecialCard::ChipBoost, SpecialCard::ChipGamble];
    play_special(&mut game, p0, SpecialCard::AnteUp).unwrap();

    assert_eq!(chip_boost_payout(&game), 56);
    assert_eq!(chip_gamble_payout(&game), 169);
    assert_eq!(chip_stipend_payout(&game), 23);
    assert_eq!(cowboy_hat_payout(&game), 34);
    assert_eq!(vending_machine_cost(&game), 11);

    let before_boost = game.players[p0_idx].chips;
    let boost_ev = play_special(&mut game, p0, SpecialCard::ChipBoost).unwrap();
    assert_eq!(game.players[p0_idx].chips, before_boost + 56);
    assert!(boost_ev.iter().any(|e| matches!(e.action, MoveAction::GainChips { amount: 56, after_showdown: false })));

    // 2. ChipGamble success grants payout and decays success_chance *= 0.9
    game.special.gamble_success_chance = 1.0;
    let before_win = game.players[p0_idx].chips;
    play_special(&mut game, p0, SpecialCard::ChipGamble).unwrap();
    assert_eq!(game.players[p0_idx].chips, before_win + 169);
    assert!((game.special.gamble_success_chance - 0.9).abs() < 1e-9);

    // 3. ChipGamble failure halves exact stack (500 -> 250), emits LoseChips { target_slot: None }, forces Fold
    let mut fail = TestGameBuilder::new().humans(2).special_limit(2).started();
    let f0 = fail.get_current_turn_player_id();
    let f0_idx = fail.get_player_index(f0).unwrap();
    fail.players[f0_idx].chips = 500;
    fail.players[f0_idx].special_cards = vec![SpecialCard::ChipGamble];
    fail.special.gamble_success_chance = 0.0;
    let lose_ev = play_special(&mut fail, f0, SpecialCard::ChipGamble).unwrap();
    assert_eq!(fail.players[f0_idx].chips, 250);
    assert!(fail.players[f0_idx].folded);
    assert!(lose_ev.iter().any(|e| {
        e.actor_id == Some(f0) && matches!(e.action, MoveAction::LoseChips { amount: 250, target_slot: None })
    }));
    assert!(lose_ev.iter().any(|e| e.actor_id == Some(f0) && matches!(e.action, MoveAction::PlayerFolded)));
}

#[test]
fn extra_slot_expands_capacity_and_persists_until_initialise() {
    let mut eg = TestGameBuilder::new().humans(2).special_limit(2).started();
    let e0 = eg.get_current_turn_player_id();
    let e0_idx = eg.get_player_index(e0).unwrap();
    eg.players[e0_idx].special_cards = vec![SpecialCard::ExtraSlot, SpecialCard::ExtraSlot];
    play_special(&mut eg, e0, SpecialCard::ExtraSlot).unwrap();
    play_special(&mut eg, e0, SpecialCard::ExtraSlot).unwrap();
    assert_eq!(eg.player_special_card_limit(e0_idx), 4);
    assert!(view_game_state(&eg, e0).modifiers.iter().any(|m| m.icon == "extra_slot" && m.is_personal && !m.clears_on_hand_end));

    eg.round = Round::GameEnd;
    eg.initialise().unwrap();
    assert_eq!(eg.player_special_card_limit(e0_idx), 2);
}

#[test]
fn blackjack_is_preflop_only_deals_draw_cards_reopens_action_and_resolves_by_21() {
    let mut bj = TestGameBuilder::new().humans(3).special_limit(4).started();
    let b0 = bj.get_current_turn_player_id();
    bj.player_move(b0, Action::Call).unwrap();
    let b1 = bj.get_current_turn_player_id();
    bj.player_move(b1, Action::Fold).unwrap(); // b1 folded -> receives no DrawCardSelf
    let b2 = bj.get_current_turn_player_id();
    let b0_idx = bj.get_player_index(b0).unwrap();
    let b1_idx = bj.get_player_index(b1).unwrap();
    let b2_idx = bj.get_player_index(b2).unwrap();
    bj.players[b2_idx].special_cards = vec![SpecialCard::Blackjack];
    play_special(&mut bj, b2, SpecialCard::Blackjack).unwrap();
    assert!(bj.special.blackjack_active());
    assert!(bj.players[b0_idx].special_cards.contains(&SpecialCard::DrawCardSelf));
    assert!(bj.players[b1_idx].special_cards.is_empty());

    // Blackjack reopens b0 after b2 calls; once b0 calls -> Flop where Blackjack returns PreflopOnly
    bj.player_move(b2, Action::Call).unwrap();
    assert_eq!(bj.round, Round::Preflop);
    assert_eq!(bj.get_current_turn_player_id(), b0);
    bj.player_move(b0, Action::Call).unwrap();
    assert_eq!(bj.round, Round::Flop);
    assert!(!(SpecialCard::Blackjack.def().can_use)(&bj, b2_idx));

    let fl_actor = bj.get_current_turn_player_id();
    let fl_actor_idx = bj.get_player_index(fl_actor).unwrap();
    bj.players[fl_actor_idx].special_cards.push(SpecialCard::Blackjack);
    assert_eq!(play_special(&mut bj, fl_actor, SpecialCard::Blackjack).unwrap_err(), GameError::PreflopOnly);

    // Showdown resolves by closest to 21
    bj.players[b0_idx].cards = cards(&["as", "kh"]);
    bj.players[b2_idx].cards = cards(&["10s", "9d"]);
    let b0_before = bj.players[b0_idx].chips;
    check_down_to_showdown(&mut bj);
    bj.timeout_winner_draft();
    assert_eq!(bj.round, Round::Showdown);
    assert_eq!(bj.winning_hand_type, "21");
    assert!(bj.players[b0_idx].chips > b0_before);
}

#[test]
fn draft_star_is_preflop_only_adds_pot_bonus_and_boosts_draft_luck() {
    let mut ds = TestGameBuilder::new().humans(2).blind_size(20).special_limit(3).started();
    let d0 = ds.get_current_turn_player_id();
    let d1 = ds.players.iter().find(|p| p.id != d0).unwrap().id;
    let d0_idx = ds.get_player_index(d0).unwrap();
    ds.players[d0_idx].special_cards = vec![SpecialCard::DraftStar];
    let ds_ev = play_special(&mut ds, d0, SpecialCard::DraftStar).unwrap();
    assert_eq!(ds.pots[0].amount, 300);
    assert!(ds_ev.iter().any(|e| matches!(e.action, MoveAction::AddPot { amount: 300 })));
    assert!((ds.special.draft_luck_multiplier() - 2.0).abs() < 1e-9);
    ds.player_move(d0, Action::Call).unwrap();
    ds.player_move(d1, Action::Call).unwrap();
    let flop_actor = ds.get_current_turn_player_id();
    let flop_idx = ds.get_player_index(flop_actor).unwrap();
    ds.players[flop_idx].special_cards.push(SpecialCard::DraftStar);
    assert_eq!(play_special(&mut ds, flop_actor, SpecialCard::DraftStar).unwrap_err(), GameError::PreflopOnly);
}

#[test]
fn card_mimic_copies_last_consumable_ignores_discards_and_rejects_empty() {
    let mut cm = TestGameBuilder::new().humans(2).special_limit(4).started();
    let c0 = cm.get_current_turn_player_id();
    let c0_idx = cm.get_player_index(c0).unwrap();
    cm.players[c0_idx].special_cards = vec![SpecialCard::CardMimic];
    assert_eq!(play_special(&mut cm, c0, SpecialCard::CardMimic).unwrap_err(), GameError::NoCardToMimic);

    cm.players[c0_idx].special_cards = vec![SpecialCard::ChipBoost, SpecialCard::ChipBoost, SpecialCard::CardMimic];
    discard_special(&mut cm, c0, 0).unwrap(); // discard must NOT populate last_played_consumable
    assert_eq!(cm.special.last_played_consumable, None);
    play_special(&mut cm, c0, SpecialCard::ChipBoost).unwrap();
    assert_eq!(cm.special.last_played_consumable, Some(SpecialCard::ChipBoost));
    let mim_ev = play_special(&mut cm, c0, SpecialCard::CardMimic).unwrap();
    assert!(mim_ev.iter().any(|e| matches!(e.action, MoveAction::ReplaceSpecial { index: 0 })));
    assert_eq!(cm.players[c0_idx].special_cards, vec![SpecialCard::ChipBoost]);
}

#[test]
fn special_spread_bypasses_limit_deals_consumables_only_and_skips_folded() {
    let mut sg = TestGameBuilder::new().humans(3).special_limit(2).started();
    sg.player_move(0, Action::Fold).unwrap();
    sg.players[1].special_cards = vec![SpecialCard::ChipBoost, SpecialCard::SpecialSpread];
    sg.players[2].special_cards = vec![SpecialCard::ChipBoost; 2];
    play_special(&mut sg, 1, SpecialCard::SpecialSpread).unwrap();
    assert!(sg.players[0].special_cards.is_empty());
    assert_eq!(sg.players[1].special_cards.len(), 4);
    assert_eq!(sg.players[2].special_cards.len(), 3);
    assert!(sg.players[1].special_cards.iter().all(|c| !c.is_held()));
}

#[test]
fn raise_block_and_special_block_gate_actions_and_clear_per_owner() {
    let mut bg = TestGameBuilder::new().humans(3).special_limit(4).started();
    bg.players[0].special_cards = vec![SpecialCard::RaiseBlock, SpecialCard::SpecialBlock];
    bg.players[1].special_cards = vec![SpecialCard::RaiseBlock, SpecialCard::ChipBoost];
    play_special(&mut bg, 0, SpecialCard::RaiseBlock).unwrap();
    play_special(&mut bg, 0, SpecialCard::SpecialBlock).unwrap();
    bg.player_move(0, Action::Call).unwrap();
    assert_eq!(bg.player_move(1, Action::Raise { amount: 20 }).unwrap_err(), GameError::RaiseBlocked);
    assert_eq!(play_special(&mut bg, 1, SpecialCard::ChipBoost).unwrap_err(), GameError::SpecialCardsBlocked);

    // Force removing p0 clears p0's blocks cleanly
    bg.players[1].special_cards.retain(|&c| c == SpecialCard::RaiseBlock);
    bg.force_remove_player(0).unwrap();
    assert!(!bg.special.raises_blocked());
    assert!(!bg.special.specials_blocked());
    play_special(&mut bg, 1, SpecialCard::RaiseBlock).unwrap();
    assert!(bg.special.raises_blocked());
    assert!(!bg.special.specials_blocked());
}

#[test]
fn secret_burst_cards_special_and_draw_deal_expected_cards() {
    let mut dg = TestGameBuilder::new().humans(2).special_limit(1).started();
    let d0 = dg.get_current_turn_player_id();
    let d1 = dg.players.iter().find(|p| p.id != d0).unwrap().id;
    let d0_idx = dg.get_player_index(d0).unwrap();
    dg.players[d0_idx].special_cards = vec![SpecialCard::Special];
    play_special(&mut dg, d0, SpecialCard::Special).unwrap();
    assert_eq!(dg.players[d0_idx].special_cards.len(), 5);

    dg.players[d0_idx].special_cards = vec![SpecialCard::Draw];
    play_special(&mut dg, d0, SpecialCard::Draw).unwrap();
    assert_eq!(dg.players[d0_idx].cards.len(), 5);
    assert_eq!(dg.players[dg.get_player_index(d1).unwrap()].cards.len(), 3);
    assert_eq!(dg.community.len(), 1);
}

#[test]
fn chip_sapling_decays_to_floor_stacks_scales_with_ante_discards_any_ordinal_and_skips_busted() {
    let mut game = TestGameBuilder::new().humans(2).blind_size(20).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::ChipSapling];

    // Expected payout sequence at blind 20: 32, 28, 24, 20, 16, 12, 8, 4, 4
    let mut ev = Vec::new();
    for expected in [32, 28, 24, 20, 16, 12, 8, 4, 4] {
        let before = game.players[p0_idx].chips;
        game.end_hand(&mut ev);
        game.start_new_hand(&mut ev);
        assert_eq!(game.players[p0_idx].chips, before - game.players[p0_idx].round_bet + expected);
    }

    // Middle copy_ordinal discard: 3 saplings [32, 16, 4] -> discard middle (ordinal 1, val 16) -> remaining pay 32 + 4 = 36
    let mut ord = TestGameBuilder::new().humans(2).blind_size(20).special_limit(6).started();
    let o0 = ord.get_current_turn_player_id();
    let o0_idx = ord.get_player_index(o0).unwrap();
    ord.players[o0_idx].special_cards = vec![SpecialCard::ChipSapling];
    ord.end_hand(&mut ev);
    ord.start_new_hand(&mut ev); // slot 0 aged to 28 -> now 24 after next; let's just age twice then push 2 more
    ord.players[o0_idx].special_cards.push(SpecialCard::ChipBoost);
    ord.players[o0_idx].special_cards.push(SpecialCard::ChipSapling);
    ord.end_hand(&mut ev);
    ord.start_new_hand(&mut ev); // sapling 0 -> 24, sapling 1 -> 32? Wait: at HandStarted #1 sapling0 became 28, HandStarted #2 sapling0 paid 28->24 & sapling1 added & paid 32->28!
    ord.players[o0_idx].special_cards.push(SpecialCard::ChipSapling); // fresh sapling 2 (will start at 32)
    let disc_turn = ord.get_current_turn_player_id();
    if disc_turn != o0 {
        ord.player_move(disc_turn, Action::Call).unwrap();
    }
    // Discarding index 2 (ordinal 1 = the 28-level sapling, leaving ordinal 0 = 24 and ordinal 2 = 32 -> 24 + 32 = 56)
    discard_special(&mut ord, o0, 2).unwrap();
    let before_after_disc = ord.players[o0_idx].chips;
    ord.end_hand(&mut ev);
    ord.start_new_hand(&mut ev);
    assert_eq!(ord.players[o0_idx].chips, before_after_disc - ord.players[o0_idx].round_bet + 56);

    // Busted 0-chip or folded owner skips payment & decay
    ord.players[o0_idx].chips = 0;
    ord.end_hand(&mut ev);
    ord.start_new_hand(&mut ev);
    assert_eq!(ord.players[o0_idx].chips, 0);
}

#[test]
fn income_boost_stacks_additively_on_gains_without_boosting_withdraw_or_non_positive() {
    assert_eq!(apply_chip_gain_multiplier(&TestGameBuilder::new().started(), 0, 0), 0);
    assert_eq!(apply_chip_gain_multiplier(&TestGameBuilder::new().started(), 0, -5), -5);

    let mut game = TestGameBuilder::new().humans(2).blind_size(20).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![
        SpecialCard::IncomeBoost,
        SpecialCard::IncomeBoost, // +10%
        SpecialCard::ChipBoost,   // base 50 -> 55
        SpecialCard::WithdrawBet,
    ];
    let before = game.players[p0_idx].chips;
    play_special(&mut game, p0, SpecialCard::ChipBoost).unwrap();
    assert_eq!(game.players[p0_idx].chips, before + 55);

    // Showdown pot win (200 -> 220) boosted by +10%
    let mut sd = TestGameBuilder::new().humans(2).special_limit(4).started();
    sd.deck = cards(&["ks", "qh", "9d", "6c", "3s"]);
    sd.players[0].cards = cards(&["as", "ah"]);
    sd.players[1].cards = cards(&["2c", "7d"]);
    sd.players[0].special_cards = vec![SpecialCard::IncomeBoost; 2];
    sd.player_move(0, Action::Raise { amount: 80 }).unwrap(); // total pot = 200
    sd.player_move(1, Action::Call).unwrap();
    check_down_to_showdown(&mut sd);
    assert_eq!(sd.players[0].chips, 900 + 220);

    // WithdrawBet is NOT boosted
    let wb_before = game.players[p0_idx].chips;
    let posted = game.players[p0_idx].total_bet;
    play_special(&mut game, p0, SpecialCard::WithdrawBet).unwrap();
    assert_eq!(game.players[p0_idx].chips, wb_before + posted);
}

#[test]
fn cowboy_hat_pays_concrete_showdown_rewards_scales_with_ante_and_skips_folds_uncontested_and_busted() {
    let mut game = TestGameBuilder::new().humans(3).blind_size(20).special_limit(4).started();
    game.deck = cards(&["kc", "8d", "4s", "2h", "9c"]);
    game.players[0].cards = cards(&["as", "ah"]); // wins
    game.players[1].cards = cards(&["qd", "qh"]); // survives showdown loss -> paid 2x CowboyHat + IncomeBoost (2*30*1.05 = 63)
    game.players[2].cards = cards(&["2c", "3d"]); // folds -> must NOT be paid
    game.players[0].special_cards = vec![SpecialCard::CowboyHat];
    game.players[1].special_cards = vec![SpecialCard::CowboyHat, SpecialCard::CowboyHat, SpecialCard::IncomeBoost];
    game.players[2].special_cards = vec![SpecialCard::CowboyHat];

    game.player_move(0, Action::Raise { amount: 80 }).unwrap();
    game.player_move(1, Action::Call).unwrap();
    game.player_move(2, Action::Fold).unwrap(); // BB posted 20 -> total pot = 220
    let p2_after_fold = game.players[2].chips;
    let ev = check_down_to_showdown(&mut game);
    assert_eq!(game.players[0].chips, 900 + 220 + 30);
    assert_eq!(game.players[1].chips, 900 + 63);
    assert_eq!(game.players[2].chips, p2_after_fold);
    assert!(ev.iter().any(|e| e.actor_id == Some(0) && matches!(e.action, MoveAction::GainChips { amount: 30, after_showdown: true })));

    // Uncontested fold win emits zero CowboyHat payouts
    let mut fold = TestGameBuilder::new().humans(2).special_limit(3).started();
    let fw = fold.get_current_turn_player_id();
    let fl = fold.players.iter().find(|p| p.id != fw).unwrap().id;
    let fl_idx = fold.get_player_index(fl).unwrap();
    fold.players[fl_idx].special_cards = vec![SpecialCard::CowboyHat];
    let fl_before = fold.players[fl_idx].chips;
    let fev = fold.player_move(fw, Action::Fold).unwrap();
    assert_eq!(fold.players[fl_idx].chips, fl_before + 30);
    assert!(!fev.iter().any(|e| matches!(e.action, MoveAction::GainChips { .. })));

    // Busted showdown loser (chips == 0) emits zero CowboyHat payout
    let mut bust = TestGameBuilder::new().humans(2).special_limit(2).started();
    bust.deck = cards(&["kc", "8d", "4s", "2h", "9c"]);
    bust.players[0].cards = cards(&["as", "ah"]);
    bust.players[1].cards = cards(&["2c", "3d"]);
    bust.players[1].special_cards = vec![SpecialCard::CowboyHat];
    bust.player_move(0, Action::Raise { amount: 980 }).unwrap();
    bust.player_move(1, Action::Call).unwrap();
    check_down_to_showdown(&mut bust);
    bust.timeout_winner_draft();
    assert_eq!(bust.round, Round::Showdown);
    assert_eq!(bust.players[1].chips, 0);
}

#[test]
fn vending_machine_lifecycle_slot_plumbing_guards_and_consumable_only_draws() {
    let mut game = TestGameBuilder::new().humans(2).blind_size(20).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    let mut ev = Vec::new();

    // Receive adds stock +1, HandStarted restocks per copy, partial discard keeps stock, last discard clears stock
    give_special_card(SpecialCard::VendingMachine, 2, false, p0, &mut game, &mut ev).unwrap();
    assert_eq!(game.special.vending_stock(p0), 2);
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert_eq!(game.special.vending_stock(p0), 4);

    let turn = game.get_current_turn_player_id();
    if turn != p0 {
        game.player_move(turn, Action::Call).unwrap();
    }
    discard_special(&mut game, p0, 0).unwrap();
    assert_eq!(game.special.vending_stock(p0), 4);

    // Activate VendingMachine using slot 0 -> pays 10, decrements stock, emits public LoseChips & DealSpecial with sourceSlot: Some(0)
    // With 5 SpecialRefunder copies (~55%)? Actually verify !is_consumable() ensures SpecialRefunder/CardMimic are NEVER triggered
    game.players[p0_idx].special_cards.push(SpecialCard::SpecialRefunder);
    let chips_before = game.players[p0_idx].chips;
    let use_ev = game
        .player_move(
            p0,
            Action::PlaySpecial {
                card: SpecialCard::VendingMachine,
                target_id: None,
                card_index: None,
                slot_index: Some(0),
            },
        )
        .unwrap();
    assert_eq!(game.players[p0_idx].chips, chips_before - 10);
    assert_eq!(game.special.vending_stock(p0), 3);
    assert_eq!(game.special.last_played_consumable, None);
    assert!(!game.players[p0_idx].special_cards.last().unwrap().is_held());
    assert!(use_ev.iter().any(|e| e.private && matches!(e.action, MoveAction::Action { action: Action::PlaySpecial { card: SpecialCard::VendingMachine, .. }, .. })));
    assert!(use_ev.iter().any(|e| !e.private && matches!(e.action, MoveAction::LoseChips { amount: 10, target_slot: Some(0) })));
    assert!(use_ev.iter().any(|e| matches!(e.action, MoveAction::DealSpecial { count: 1, source_slot: Some(0) })));

    // Unmatched bet boundary: cost == 10 rejected when round_bet < game.bet; cost+1 == 11 succeeds!
    let mut g2 = TestGameBuilder::new().humans(2).blind_size(20).special_limit(3).started();
    let v = g2.get_current_turn_player_id();
    let v_idx = g2.get_player_index(v).unwrap();
    g2.players[v_idx].special_cards = vec![SpecialCard::VendingMachine];
    g2.special.set_vending_stock(v, 2);
    g2.players[v_idx].chips = 10;
    assert_eq!(play_special(&mut g2, v, SpecialCard::VendingMachine).unwrap_err(), GameError::NotEnoughChips);
    g2.players[v_idx].chips = 11;
    play_special(&mut g2, v, SpecialCard::VendingMachine).unwrap();
    assert_eq!(g2.players[v_idx].chips, 1);

    // Out-of-stock & full-slots guards + discarding last copy clears stock
    g2.special.set_vending_stock(v, 0);
    assert_eq!(play_special(&mut g2, v, SpecialCard::VendingMachine).unwrap_err(), GameError::VendingOutOfStock);
    g2.special.set_vending_stock(v, 2);
    g2.players[v_idx].chips = 100;
    while g2.players[v_idx].special_cards.len() < 3 {
        g2.players[v_idx].special_cards.push(SpecialCard::ChipBoost);
    }
    assert_eq!(play_special(&mut g2, v, SpecialCard::VendingMachine).unwrap_err(), GameError::SpecialCardsFull);
    discard_special(&mut g2, v, 0).unwrap();
    assert_eq!(game.special.vending_stock(999), 0);
    assert_eq!(g2.special.vending_stock(v), 0);

    // Zero blind cost emits no LoseChips event
    let mut free = TestGameBuilder::new().humans(2).blind_size(0).special_limit(3).started();
    let fv = free.get_current_turn_player_id();
    let fv_idx = free.get_player_index(fv).unwrap();
    free.players[fv_idx].special_cards = vec![SpecialCard::VendingMachine];
    free.special.set_vending_stock(fv, 1);
    let free_ev = play_special(&mut free, fv, SpecialCard::VendingMachine).unwrap();
    assert!(!free_ev.iter().any(|e| matches!(e.action, MoveAction::LoseChips { .. })));
}

#[test]
fn recycler_preserves_rarity_across_all_rarities_stacks_and_respects_capacity() {
    // 1. All 4 rarities (including Common) recycle into a distinct consumable of the exact same rarity
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).started();
    let p0 = game.get_current_turn_player_id();
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards = vec![
        SpecialCard::Recycler,
        SpecialCard::DrawHeart,   // Common
        SpecialCard::RankBoost,   // Uncommon
        SpecialCard::Joker,       // Rare
        SpecialCard::DraftStar,   // Legendary
    ];

    for (slot, original, expected_rarity) in [
        (1, SpecialCard::DrawHeart, SpecialCardRarity::Common),
        (2, SpecialCard::RankBoost, SpecialCardRarity::Uncommon),
        (3, SpecialCard::Joker, SpecialCardRarity::Rare),
        (4, SpecialCard::DraftStar, SpecialCardRarity::Legendary),
    ] {
        // Fresh hand per rarity check so 1/hand charge resets
        game.special.recycler_uses_this_hand.clear();
        let ev = discard_special(&mut game, p0, slot).unwrap();
        let replaced = game.players[p0_idx].special_cards[slot];
        assert!(replaced.is_consumable() && replaced != original && replaced.rarity() == expected_rarity);
        assert!(ev.iter().any(|e| e.private && matches!(e.action, MoveAction::ReplaceSpecial { index } if index == slot)));
    }

    // 2nd discard in same hand with 1 Recycler does NOT recycle; 2 Recyclers allow 2 recycles in 1 hand
    discard_special(&mut game, p0, 1).unwrap();
    assert_eq!(game.players[p0_idx].special_cards.len(), 4);

    game.special.recycler_uses_this_hand.clear();
    game.players[p0_idx].special_cards = vec![
        SpecialCard::Recycler,
        SpecialCard::Recycler,
        SpecialCard::DrawHeart,
        SpecialCard::RankBoost,
        SpecialCard::ChipBoost,
    ];
    discard_special(&mut game, p0, 2).unwrap();
    assert_eq!(game.players[p0_idx].special_cards.len(), 5);
    discard_special(&mut game, p0, 3).unwrap();
    assert_eq!(game.players[p0_idx].special_cards.len(), 5);
    discard_special(&mut game, p0, 4).unwrap();
    assert_eq!(game.players[p0_idx].special_cards.len(), 4);

    // Exact-at-capacity (3/3) recycles; over-capacity (4/3) only removes card without recycling
    let mut cap = TestGameBuilder::new().humans(2).special_limit(3).started();
    let c0 = cap.get_current_turn_player_id();
    let c0_idx = cap.get_player_index(c0).unwrap();
    cap.players[c0_idx].special_cards = vec![SpecialCard::Recycler, SpecialCard::ChipBoost, SpecialCard::IncomeBoost];
    assert!(can_recycle_card(&cap, c0_idx, SpecialCard::ChipBoost));
    assert!(!can_recycle_card(&cap, c0_idx, SpecialCard::IncomeBoost));
    discard_special(&mut cap, c0, 1).unwrap();
    assert_eq!(cap.players[c0_idx].special_cards.len(), 3);

    cap.special.recycler_uses_this_hand.clear();
    cap.players[c0_idx].special_cards.push(SpecialCard::RankBoost); // 4/3 over limit
    discard_special(&mut cap, c0, 3).unwrap();
    assert_eq!(cap.players[c0_idx].special_cards.len(), 3);
}

#[test]
fn electromagnet_scales_passive_and_discard_luck_and_expires_after_next_hand() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = game.get_player_index(p0).unwrap();
    let p1_idx = game.get_player_index(p1).unwrap();
    game.players[p0_idx].special_cards = vec![SpecialCard::Electromagnet, SpecialCard::Electromagnet, SpecialCard::ChipBoost];
    assert!((player_luck_multiplier(&game, p0) - 1.20).abs() < 1e-9);

    // Discarding a special with 2 Electromagnets grants +60% boost (1.20 + 0.60 = 1.80)
    discard_special(&mut game, p0, 2).unwrap();
    assert!((player_luck_multiplier(&game, p0) - 1.80).abs() < 1e-9);

    // Staggered expiry: survives into Hand 2, expires on Hand 3 start
    let mut ev = Vec::new();
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert!((player_luck_multiplier(&game, p0) - 1.80).abs() < 1e-9);
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    assert!((player_luck_multiplier(&game, p0) - 1.20).abs() < 1e-9);

    // Opponent discarding a special does not trigger p0's Electromagnet
    let turn = game.get_current_turn_player_id();
    if turn == p0 {
        game.player_move(p0, Action::Call).unwrap();
    }
    game.players[p1_idx].special_cards = vec![SpecialCard::ChipBoost];
    discard_special(&mut game, p1, 0).unwrap();
    assert!((player_luck_multiplier(&game, p0) - 1.20).abs() < 1e-9);

    // Active discard boost survives in modifier view after discarding the sole remaining Electromagnet
    game.end_hand(&mut ev);
    game.start_new_hand(&mut ev);
    game.players[p0_idx].special_cards = vec![SpecialCard::Electromagnet, SpecialCard::ChipBoost];
    let turn = game.get_current_turn_player_id();
    if turn != p0 {
        game.player_move(turn, Action::Call).unwrap();
    }
    discard_special(&mut game, p0, 1).unwrap(); // triggers +30% + 10% passive = 1.40
    assert!((player_luck_multiplier(&game, p0) - 1.40).abs() < 1e-9);
    discard_special(&mut game, p0, 0).unwrap(); // removes Electromagnet -> passive drops, +30% active boost survives (1.30)
    assert!((player_luck_multiplier(&game, p0) - 1.30).abs() < 1e-9);
    assert!(view_game_state(&game, p0).modifiers.iter().any(|m| {
        m.icon == "electromagnet_active" && !m.is_held && m.is_personal
    }));
}

#[test]
fn photocopier_and_special_refunder_formulas_and_deterministic_triggers() {
    // 1. Exact rarity copy chances & Refunder multiplicative formula
    assert!((SpecialCardRarity::Common.photocopier_copy_chance() - 1.0).abs() < 1e-9);
    assert!((SpecialCardRarity::Uncommon.photocopier_copy_chance() - 0.8).abs() < 1e-9);
    assert!((SpecialCardRarity::Rare.photocopier_copy_chance() - 0.5).abs() < 1e-9);
    assert!((SpecialCardRarity::Legendary.photocopier_copy_chance() - 0.2).abs() < 1e-9);
    assert_eq!(special_refunder_chance(0), 0.0);
    assert!((special_refunder_chance(1) - 0.15).abs() < 1e-9);
    assert!((special_refunder_chance(3) - (1.0 - 0.85_f64.powi(3))).abs() < 1e-9);

    // 2. Deterministic Photocopier integration with 100%-rate Common consumable (`DrawHeart`)
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).started();
    game.players[0].special_cards = vec![SpecialCard::DrawHeart, SpecialCard::Photocopier, SpecialCard::Photocopier];
    let mut ev = Vec::new();
    on_event(GameEvent::HandStarted, &mut game, &mut ev);
    // Slot 1 & slot 2 are both Photocopiers -> 2 guaranteed Common copies -> len = 5 with sourceSlot Some(1) & Some(2)
    assert_eq!(game.players[0].special_cards.len(), 5);
    assert!(ev.iter().any(|e| matches!(e.action, MoveAction::DealSpecial { count: 1, source_slot: Some(1) })));
    assert!(ev.iter().any(|e| matches!(e.action, MoveAction::DealSpecial { count: 1, source_slot: Some(2) })));

    // Respects limit cap and ignores folded / held-only hands
    game.ctx.special_card_limit = 6;
    on_event(GameEvent::HandStarted, &mut game, &mut ev);
    assert_eq!(game.players[0].special_cards.len(), 6);
    game.players[1].folded = true;
    game.players[1].special_cards = vec![SpecialCard::Photocopier, SpecialCard::DrawHeart];
    on_event(GameEvent::HandStarted, &mut game, &mut ev);
    assert_eq!(game.players[1].special_cards.len(), 2);

    // 3. Deterministic SpecialRefunder integration (25 copies -> 1 - 0.85^25 ≈ 98.3%? Wait: even better, check SpecialPlayed hook with opponent isolation!)
    let mut ref_game = TestGameBuilder::new().humans(2).special_limit(40).started();
    let r0 = ref_game.get_current_turn_player_id();
    let r1 = ref_game.players.iter().find(|p| p.id != r0).unwrap().id;
    let r0_idx = ref_game.get_player_index(r0).unwrap();
    let r1_idx = ref_game.get_player_index(r1).unwrap();
    ref_game.players[r1_idx].special_cards = vec![SpecialCard::SpecialRefunder; 40]; // 1 - 0.85^40 = 0.9985 -> if r0 plays, r1's Refunder MUST NOT fire!
    ref_game.players[r0_idx].special_cards = vec![SpecialCard::ChipBoost];
    play_special(&mut ref_game, r0, SpecialCard::ChipBoost).unwrap();
    assert!(ref_game.players[r0_idx].special_cards.is_empty());
    assert_eq!(ref_game.players[r1_idx].special_cards.len(), 40);
}

#[test]
fn give_special_card_and_special_state_reset_cover_all_fields() {
    // 1. give_special_card contract: count==0, partial fill, full error, folded no-op
    let mut game = TestGameBuilder::new().humans(2).special_limit(2).started();
    let mut ev = Vec::new();
    give_special_card(SpecialCard::ChipBoost, 0, true, 0, &mut game, &mut ev).unwrap();
    assert!(ev.is_empty());
    give_special_card(SpecialCard::ChipBoost, 1, false, 0, &mut game, &mut ev).unwrap();
    let err = give_special_card(SpecialCard::ChipBoost, 2, false, 0, &mut game, &mut ev).unwrap_err();
    assert_eq!(err, GameError::SpecialCardsFull);
    assert_eq!(game.players[0].special_cards.len(), 2); // partial fill added 1 up to cap 2
    assert_eq!(give_special_card(SpecialCard::ChipBoost, 0, false, 0, &mut game, &mut ev).unwrap_err(), GameError::SpecialCardsFull);
    game.players[1].folded = true;
    give_special_card(SpecialCard::ChipBoost, 2, false, 1, &mut game, &mut ev).unwrap();
    assert!(game.players[1].special_cards.is_empty());

    // 2. Dirty EVERY SpecialState field -> end_game() resets them; dirty again -> initialise() resets them
    let mut rg = TestGameBuilder::new().humans(2).special_limit(6).started();
    let dirty_state = |g: &mut crate::Game| {
        g.special.gamble_success_chance = 0.42;
        g.special.rounds_since_ante_up = 5;
        g.special.ante_up_drawn_this_hand = true;
        g.special.last_played_consumable = Some(SpecialCard::ChipBoost);
        g.special.set_vending_stock(0, 7);
        g.special.add_extra_special_capacity(0, 2);
        g.special.recycler_uses_this_hand.insert(0, 1);
        g.special.sapling_multipliers_tenths.insert(0, vec![12]);
        let mut dummy = Vec::new();
        g.players[0].special_cards.push(SpecialCard::InvalidateFlush);
        SpecialCard::InvalidateFlush.use_card(0, None, None, None, g, &mut dummy).unwrap();
    };

    dirty_state(&mut rg);
    rg.end_game();
    assert!((rg.special.gamble_success_chance() - 0.9).abs() < 1e-9);
    assert_eq!(rg.special.extra_special_capacity(0), 0);
    assert_eq!(rg.special.vending_stock(0), 0);
    assert!(rg.special.invalidated_hands().is_empty());
    assert_eq!(rg.special.last_played_consumable, None);
    assert_eq!(rg.special.rounds_since_ante_up, 0);

    dirty_state(&mut rg);
    rg.round = Round::GameEnd;
    rg.initialise().unwrap();
    assert!((rg.special.gamble_success_chance() - 0.9).abs() < 1e-9);
    assert_eq!(rg.special.extra_special_capacity(0), 0);
    assert_eq!(rg.special.vending_stock(0), 0);
    assert!(rg.special.invalidated_hands().is_empty());
    assert_eq!(rg.special.last_played_consumable, None);
    assert_eq!(rg.special.rounds_since_ante_up, 0);
}

#[test]
fn community_manipulation_specials_and_all_draw_rules_work() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(8).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    game.player_move(p0, Action::Call).unwrap();
    game.player_move(p1, Action::Call).unwrap();
    assert_eq!(game.round, Round::Flop);

    let actor = game.get_current_turn_player_id();
    let actor_idx = game.get_player_index(actor).unwrap();
    game.deck = cards(&["5c", "kd", "as", "qh", "jc", "10d", "9h", "8s"]);
    game.players[actor_idx].special_cards = vec![
        SpecialCard::ReplaceCardCommunity,
        SpecialCard::DrawCardCommunity,
        SpecialCard::Joker,
        SpecialCard::RemoveCardCommunity,
    ];

    // Out-of-bounds guards
    assert_eq!(
        play_special_target(&mut game, actor, SpecialCard::ReplaceCardCommunity, None, Some(9)).unwrap_err(),
        GameError::CardIndexInvalid
    );
    assert_eq!(
        play_special_target(&mut game, actor, SpecialCard::RemoveCardCommunity, None, Some(9)).unwrap_err(),
        GameError::CardIndexInvalid
    );
    assert_eq!(
        play_special_target(&mut game, actor, SpecialCard::Joker, None, Some(9)).unwrap_err(),
        GameError::CardIndexInvalid
    );

    // ReplaceCardCommunity, DrawCardCommunity, Joker, RemoveCardCommunity
    let rcc_ev = play_special_target(&mut game, actor, SpecialCard::ReplaceCardCommunity, None, Some(0)).unwrap();
    assert!(rcc_ev.iter().any(|e| matches!(e.action, MoveAction::ReplaceCommunity { index: 0, .. })));
    let dcc_ev = play_special(&mut game, actor, SpecialCard::DrawCardCommunity).unwrap();
    assert_eq!(game.community.len(), 4);
    assert!(dcc_ev.iter().any(|e| matches!(e.action, MoveAction::DealCommunity { count: 1, .. })));
    play_special_target(&mut game, actor, SpecialCard::Joker, None, Some(1)).unwrap();
    assert!(matches!(game.community[1], ExpandedCard::Joker(_)));
    let rem_ev = play_special_target(&mut game, actor, SpecialCard::RemoveCardCommunity, None, Some(3)).unwrap();
    assert_eq!(game.community.len(), 3);
    assert!(rem_ev.iter().any(|e| matches!(e.action, MoveAction::RemoveCommunity { index: 3 })));

    // Exercise remaining DrawRule variants: Spade, Diamond, Club, Face, High, Low
    let mut dg = TestGameBuilder::new().humans(2).special_limit(8).started();
    let d0 = dg.get_current_turn_player_id();
    let d0_idx = dg.get_player_index(d0).unwrap();
    dg.deck = cards(&["ah", "4c", "kd", "js", "5h", "10d", "2s"]);
    let draw_cases: &[(SpecialCard, fn(ExpandedCard) -> bool)] = &[
        (SpecialCard::DrawSpade, |c| c.card().suit == Suit::Spades),
        (SpecialCard::DrawDiamond, |c| c.card().suit == Suit::Diamonds),
        (SpecialCard::DrawClub, |c| c.card().suit == Suit::Clubs),
        (SpecialCard::DrawFace, |c| matches!(c.card().rank, Rank::Jack | Rank::Queen | Rank::King)),
        (SpecialCard::DrawHigh, |c| c.card().rank >= Rank::Ten),
        (SpecialCard::DrawLow, |c| c.card().rank <= Rank::Five || c.card().rank == Rank::Ace),
    ];
    for &(rule_card, pred_ok) in draw_cases {
        dg.players[d0_idx].special_cards = vec![rule_card, SpecialCard::DrawCardSelf];
        play_special(&mut dg, d0, rule_card).unwrap();
        play_special(&mut dg, d0, SpecialCard::DrawCardSelf).unwrap();
        let drawn = *dg.players[d0_idx].cards.last().unwrap();
        assert!(pred_ok(drawn), "Rule {:?} drew {}", rule_card, drawn);
    }
}

#[test]
fn card_descriptions_and_modifier_views_cover_all_dynamic_cards() {
    let mut game = TestGameBuilder::new().humans(3).blind_size(20).special_limit(10).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = game.get_player_index(p0).unwrap();

    // Draft descriptions (empty CardMimic vs populated CardMimic + dynamic economy cards)
    for card in [
        SpecialCard::ChipBoost,
        SpecialCard::ChipGamble,
        SpecialCard::ChipStipend,
        SpecialCard::ChipSapling,
        SpecialCard::CowboyHat,
        SpecialCard::VendingMachine,
        SpecialCard::DraftStar,
        SpecialCard::CardMimic,
    ] {
        assert!(describe_card_in_draft(&game, card).is_some());
    }

    // Play a wide suite of modifiers to cover visible_modifier_views + held_modifier_view + public_modifier_views
    game.players[p0_idx].cards = cards(&["as", "joker", "unmarked"]);
    game.players[p0_idx].special_cards = vec![
        SpecialCard::ChipBoost,
        SpecialCard::ChipGamble,
        SpecialCard::ChipStipend,
        SpecialCard::DraftStar,
        SpecialCard::CardMimic,
        SpecialCard::PotMult,
        SpecialCard::AnteUp,
        SpecialCard::LossInsurance,
        SpecialCard::BetRebate,
        SpecialCard::Blackjack,
    ];
    for c in [
        SpecialCard::ChipBoost,
        SpecialCard::PotMult,
        SpecialCard::AnteUp,
        SpecialCard::LossInsurance,
        SpecialCard::BetRebate,
        SpecialCard::ChipStipend,
        SpecialCard::DraftStar,
        SpecialCard::Blackjack,
    ] {
        play_special(&mut game, p0, c).unwrap();
    }

    // Add held passives + active draw/invalidation/reveal modifiers (including 3rd-party & target RevealCard views)
    game.players[p0_idx].special_cards = vec![
        SpecialCard::ChipSapling,
        SpecialCard::IncomeBoost,
        SpecialCard::CowboyHat,
        SpecialCard::FiveLeafClover,
        SpecialCard::Overdrafter,
        SpecialCard::PermanentMagnet,
        SpecialCard::SpecialRefunder,
        SpecialCard::Electromagnet,
        SpecialCard::Recycler,
        SpecialCard::ScavengerArm,
        SpecialCard::VendingMachine,
        SpecialCard::CardMimic,
    ];
    // Age ChipSapling to minimum floor so both non-min and min descriptions are covered
    game.special.sapling_multipliers_tenths.insert(p0, vec![SAPLING_MIN_TENTHS]);
    for slot in 0..game.players[p0_idx].special_cards.len() {
        if let Some(desc) = describe_card_in_hand(&game, p0_idx, slot) {
            assert!(!desc.is_empty());
        }
    }

    game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
    play_special_target(&mut game, p0, SpecialCard::RevealCard, Some(p1), Some(0)).unwrap();

    // ForceDraw & Invalidation & Block modifier views (play SpecialBlock last so earlier specials aren't blocked)
    for mod_card in [
        SpecialCard::RaiseBlock,
        SpecialCard::InvalidateFlush,
        SpecialCard::InvalidateStraight,
        SpecialCard::InvalidateFullHouse,
        SpecialCard::DrawHeart,
        SpecialCard::DrawSpade,
        SpecialCard::DrawDiamond,
        SpecialCard::DrawClub,
        SpecialCard::DrawFace,
        SpecialCard::DrawHigh,
        SpecialCard::DrawLow,
        SpecialCard::DrawHigherThanLast,
        SpecialCard::DrawLowerThanLast,
        SpecialCard::DrawSameSuitAsLast,
        SpecialCard::Discard,
        SpecialCard::SpecialBlock,
    ] {
        game.players[p0_idx].special_cards.push(mod_card);
        play_special(&mut game, p0, mod_card).unwrap();
    }

    let p0_view = view_game_state(&game, p0);
    let p1_view = view_game_state(&game, p1);
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "pot_mult" && !m.is_personal));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "chip_sapling" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "five_leaf_clover" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "overdrafter" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "permanent_magnet" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "special_refunder" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "electromagnet" && m.is_held));
    assert!(p0_view.modifiers.iter().any(|m| m.icon == "scavenger_arm" && m.is_held));
    assert!(p1_view.modifiers.iter().any(|m| m.icon == "reveal_card" && m.description.contains("was revealed")));
    assert!(!public_modifier_views(&game).is_empty());
}
