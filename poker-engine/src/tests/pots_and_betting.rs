use crate::special::SpecialCard;
use crate::{Action, GameError, Round};
use super::{TestGameBuilder, cards, check_down_to_showdown, play_special};

#[test]
fn process_pots_seals_all_in_main_pot_across_streets_and_merges_dead_money() {
    // 3-player Preflop short-stack all-in (200) must stay sealed when deeper stacks bet 100 on Flop
    let mut game = TestGameBuilder::new().humans(3).starting_chips(1000).started();
    game.players[0].chips = 200;
    game.deck = cards(&["7s", "5d", "4c", "9h", "2d"]); // pop() order -> Flop 2d,9h,4c; Turn 5d; River 7s
    game.players[0].cards = cards(&["2c", "2s"]);
    game.players[1].cards = cards(&["as", "ah"]);
    game.players[2].cards = cards(&["qs", "jh"]);

    game.player_move(0, Action::Raise { amount: 180 }).unwrap(); // p0 all-in 200
    game.player_move(1, Action::Call).unwrap();
    game.player_move(2, Action::Call).unwrap();
    assert_eq!(game.round, Round::Flop);
    assert_eq!(game.pots.len(), 1);
    assert_eq!(game.pots[0].amount, 600);
    assert_eq!(game.pots[0].players, vec![0, 1, 2]);

    let f1 = game.get_current_turn_player_id();
    assert_ne!(f1, 0);
    game.player_move(f1, Action::Raise { amount: 100 }).unwrap();
    let f2 = game.get_current_turn_player_id();
    game.player_move(f2, Action::Call).unwrap();
    assert_eq!(game.pots.len(), 2);
    assert_eq!(game.pots[0].amount, 600);
    assert_eq!(game.pots[0].players, vec![0, 1, 2]);
    assert_eq!(game.pots[1].amount, 200);
    assert_eq!(game.pots[1].players, vec![1, 2]);

    check_down_to_showdown(&mut game);
    assert_eq!(game.round, Round::Showdown);
    assert_eq!(game.players[0].chips, 600);
    assert_eq!(game.players[1].chips, 900);
    assert_eq!(game.players[2].chips, 700);
    assert_eq!(game.players.iter().map(|p| p.chips).sum::<i32>(), 2200);

    // Folded SB dead money (10) merges into single 410 main pot rather than splitting pots
    let mut dead = TestGameBuilder::new().humans(3).starting_chips(1000).started();
    dead.player_move(0, Action::Raise { amount: 180 }).unwrap();
    dead.player_move(1, Action::Fold).unwrap();
    dead.player_move(2, Action::Call).unwrap();
    assert_eq!(dead.round, Round::Flop);
    assert_eq!(dead.pots.len(), 1);
    assert_eq!(dead.pots[0].amount, 410);
    assert_eq!(dead.pots[0].players, vec![0, 2]);
}

#[test]
fn single_street_multi_way_side_pots_and_uncalled_excess_pay_correctly() {
    let mut game = TestGameBuilder::new().humans(4).initialised();
    game.players[0].chips = 1000;
    game.players[1].chips = 500;
    game.players[2].chips = 200;
    game.players[3].chips = 100;
    game.start().unwrap();
    game.deck = cards(&["9c", "7d", "5h", "4s", "2c"]);
    game.players[0].cards = cards(&["js", "jh"]);
    game.players[1].cards = cards(&["qs", "qh"]);
    game.players[2].cards = cards(&["ks", "kh"]);
    game.players[3].cards = cards(&["as", "ah"]);

    // 4-player preflop starts at index 3 (UTG)
    game.player_move(3, Action::Raise { amount: 80 }).unwrap(); // p3 all-in 100
    game.player_move(0, Action::Raise { amount: 900 }).unwrap(); // p0 all-in 1000
    game.player_move(1, Action::Call).unwrap(); // p1 all-in 500
    game.player_move(2, Action::Call).unwrap(); // p2 all-in 200 -> Showdown
    assert_eq!(game.round, Round::Showdown);

    // Pots: 100*4=400 (p3 wins -> 400), 100*3=300 (p2 wins -> 300), 300*2=600 (p1 wins -> 600), 500 (p0 wins uncalled)
    assert_eq!(game.players[3].chips, 400);
    assert_eq!(game.players[2].chips, 300);
    assert_eq!(game.players[1].chips, 600);
    assert_eq!(game.players[0].chips, 500);
    assert_eq!(game.players.iter().map(|p| p.chips).sum::<i32>(), 1800);
}

#[test]
fn split_pot_distributes_even_chips_and_odd_remainder_plus_modifiers() {
    // 3-way tie on 100-chip pot (2 players put 33/34? Easy: blind_size=20 -> SB=10 folds (dead), p0/p1/p2 put 30 each -> 100! Wait 4p or p0+p1+p2 put 30 + p3 puts 10 and folds = 100!)
    let mut game = TestGameBuilder::new().humans(4).starting_chips(1000).started();
    // dealer=0, SB=1(10), BB=2(20), UTG=3. UTG puts 30, dealer calls 30, SB folds(10), BB calls 30 -> 30+30+10+30 = 100!
    game.deck = cards(&["as", "kh", "qd", "jc", "10s"]); // Broadway on board -> all 3 remaining players tie with Royal/Straight!
    game.players[0].cards = cards(&["2c", "3d"]);
    game.players[1].cards = cards(&["2h", "3c"]);
    game.players[2].cards = cards(&["4c", "5d"]);
    game.players[3].cards = cards(&["4h", "5s"]);

    game.player_move(3, Action::Raise { amount: 10 }).unwrap(); // total 30
    game.player_move(0, Action::Call).unwrap(); // total 30
    game.player_move(1, Action::Fold).unwrap(); // SB dead 10
    game.player_move(2, Action::Call).unwrap(); // total 30 -> Flop
    check_down_to_showdown(&mut game);
    assert_eq!(game.round, Round::Showdown);

    // Remaining 3 players started at 1000, bet 30 (970) and split 100 -> 34, 33, 33 -> total 3010 (+ 990 for folded SB = 4000)
    let end_chips: Vec<i32> = [0usize, 2, 3].iter().map(|&i| game.players[i].chips).collect();
    assert_eq!(end_chips.iter().sum::<i32>(), 3010);
    assert_eq!(end_chips.iter().filter(|&&c| c == 1004).count(), 1);
    assert_eq!(end_chips.iter().filter(|&&c| c == 1003).count(), 2);
}

#[test]
fn betting_limits_enforce_min_raise_zero_raise_and_short_stack_all_in() {
    let mut game = TestGameBuilder::new().humans(2).blind_size(20).started();
    let sb = game.get_current_turn_player_id();
    let bb = game.players.iter().find(|p| p.id != sb).unwrap().id;

    // Zero, negative, and below-min raises are rejected
    assert_eq!(game.player_move(sb, Action::Raise { amount: 0 }).unwrap_err(), GameError::InvalidAction);
    assert_eq!(game.player_move(sb, Action::Raise { amount: -10 }).unwrap_err(), GameError::InvalidAction);
    assert_eq!(game.player_move(sb, Action::Raise { amount: 5 }).unwrap_err(), GameError::RaiseBelowMin);

    // AnteUp scales effective_min_raise
    let sb_idx = game.get_player_index(sb).unwrap();
    game.players[sb_idx].special_cards.push(SpecialCard::AnteUp);
    play_special(&mut game, sb, SpecialCard::AnteUp).unwrap();
    let min_r = game.effective_min_raise();
    assert_eq!(min_r, 15);
    assert_eq!(game.player_move(sb, Action::Raise { amount: 14 }).unwrap_err(), GameError::RaiseBelowMin);

    // Short stack raising all-in below min_raise IS permitted
    game.players[sb_idx].chips = 15; // call_cost=10, remaining for raise=5 (< min_r=15)
    game.player_move(sb, Action::Raise { amount: 5 }).unwrap();
    assert_eq!(game.players[sb_idx].chips, 0);
    assert_eq!(game.get_current_turn_player_id(), bb);
}

#[test]
fn all_in_player_turn_handling_with_and_without_usable_specials() {
    // 1. All-in player holding usable special retains turn opportunity after opponent calls, and ends on Call
    let mut g1 = TestGameBuilder::new().humans(2).special_limit(3).started();
    let p0 = g1.get_current_turn_player_id();
    let p1 = g1.players.iter().find(|p| p.id != p0).unwrap().id;
    let p0_idx = g1.get_player_index(p0).unwrap();
    g1.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost];
    g1.player_move(p0, Action::Raise { amount: 980 }).unwrap(); // p0 all-in for 1000
    assert_eq!(g1.players[p0_idx].chips, 0);
    g1.player_move(p1, Action::Call).unwrap(); // p1 calls 1000 -> advances to Flop with p0 usable special!
    assert_ne!(g1.round, Round::Showdown);
    assert_eq!(g1.get_current_turn_player_id(), p0);
    g1.player_move(p0, Action::Call).unwrap();
    // Run remaining streets (or Showdown once specials clear)
    check_down_to_showdown(&mut g1);
    assert_eq!(g1.round, Round::WinnerDraft);
    g1.timeout_winner_draft();
    assert_eq!(g1.round, Round::Showdown);

    // 2. All-in players holding ONLY passive held card (CowboyHat) at full cap have no usable specials -> auto-run out
    let mut g2 = TestGameBuilder::new().humans(2).special_limit(1).started();
    let a = g2.get_current_turn_player_id();
    let b = g2.players.iter().find(|p| p.id != a).unwrap().id;
    let a_idx = g2.get_player_index(a).unwrap();
    let b_idx = g2.get_player_index(b).unwrap();
    g2.players[a_idx].special_cards = vec![SpecialCard::CowboyHat];
    g2.players[b_idx].special_cards = vec![SpecialCard::CowboyHat];
    assert!(!g2.player_has_usable_specials(&g2.players[a_idx]));
    assert!(!g2.player_has_usable_specials(&g2.players[b_idx]));
    g2.player_move(a, Action::Raise { amount: 980 }).unwrap();
    g2.player_move(b, Action::Call).unwrap();
    assert_eq!(g2.round, Round::Showdown);
    assert_eq!(g2.community.len(), 5);
}

#[test]
fn max_bet_multiplier_caps_bets_rejects_capped_raises_and_scales_with_ante() {
    // 1. Cap enforcement & AnteUp dynamic scaling
    let mut game = TestGameBuilder::new()
        .humans(2)
        .starting_chips(5000)
        .blind_size(20)
        .special_limit(2)
        .max_bet_multiplier(Some(25)) // cap = 500
        .started();
    assert_eq!(game.get_current_max_bet(), Some(500));

    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;
    game.player_move(p0, Action::Raise { amount: 1000 }).unwrap(); // clamped to total_bet = 500
    assert_eq!(game.players[game.get_player_index(p0).unwrap()].total_bet, 500);

    // At Flop (acted == false), if p0 has a special card so p0 gets a turn, raising again must return InvalidAction
    let p0_idx = game.get_player_index(p0).unwrap();
    game.players[p0_idx].special_cards.push(SpecialCard::ChipBoost);
    game.player_move(p1, Action::Call).unwrap(); // advances to Flop with p0 at cap=500 and SpecialCard
    assert_eq!(game.round, Round::Flop);
    assert_eq!(game.get_current_turn_player_id(), p0);
    assert!(!game.player_bet_limits(p0_idx).can_raise);
    assert_eq!(game.player_move(p0, Action::Raise { amount: 20 }).unwrap_err(), GameError::InvalidAction);

    // Playing AnteUp lifts max_bet from 500 to 750 and unlocks raising again
    game.players[p0_idx].special_cards.push(SpecialCard::AnteUp);
    play_special(&mut game, p0, SpecialCard::AnteUp).unwrap();
    assert_eq!(game.get_current_max_bet(), Some(750));
    assert!(game.player_bet_limits(p0_idx).can_raise);
    game.player_move(p0, Action::Raise { amount: 250 }).unwrap();
    assert_eq!(game.players[p0_idx].total_bet, 750);

    // 2. max_bet_multiplier = Some(0) behaves as uncapped
    let mut uncapped = TestGameBuilder::new()
        .humans(2)
        .starting_chips(5000)
        .max_bet_multiplier(Some(0))
        .started();
    assert_eq!(uncapped.get_current_max_bet(), None);
    let u0 = uncapped.get_current_turn_player_id();
    uncapped.player_move(u0, Action::Raise { amount: 2000 }).unwrap();
    assert_eq!(uncapped.players[uncapped.get_player_index(u0).unwrap()].total_bet, 2020);
}
