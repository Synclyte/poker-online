use crate::ai::{
    AI, AIType, BoardTexture, BotProfile, compute_board_penalty, compute_draw_equity,
    find_low_community_target, find_rank_boost_hole_target, find_reveal_target,
    find_suit_match_hole_target, find_threatening_community_target, score_made_hand,
    worst_hole_card_index,
};
use crate::poker::{HAND_TYPES, Hand, HandType, Rank, Suit};
use crate::special::{SpecialCard, SpecialState};
use crate::{Action, PlayerType, Round};
use super::{TestGameBuilder, cards, play_special};

fn raw_hand(specs: &[&str], invalidated: &[HandType]) -> Hand {
    let fns: Vec<_> = HAND_TYPES
        .iter()
        .map(|&ht| (ht, HandType::get_check_fn(ht)))
        .collect();
    Hand::new(&cards(specs), &fns, invalidated, 5)
}

#[test]
fn bot_profile_traits_respect_bounds_and_parameter_monotonicity() {
    for ai_type in [AIType::Safe, AIType::Risky, AIType::Smart, AIType::Random] {
        let p = BotProfile::for_type(ai_type);
        assert!((0.08..=0.65).contains(&p.tightness()));
        assert!((0.05..=1.0).contains(&p.pot_odds_discipline()));
        assert!((0.03..=0.42).contains(&p.stack_fear()));
        assert!((0.1..=0.38).contains(&p.sunk_commitment_relief()));
        assert!((0.25..=1.50).contains(&p.draw_optimism()));
        assert!((0.25..=1.15).contains(&p.table_awareness()));
        assert!((0.03..=0.22).contains(&p.decision_softness()));
        assert!((0.0..=0.50).contains(&p.wildcard_rate()));
        assert!((0.42..=0.92).contains(&p.value_raise_threshold()));
        assert!((0.12..=0.72).contains(&p.special_threshold()));
        assert!((1..=3).contains(&p.max_raises_per_street()));
        assert!((1..=3).contains(&p.max_specials_per_turn()));
    }

    let base = BotProfile {
        aggression: 0.5,
        caution: 0.5,
        intelligence: 0.5,
        bluff: 0.5,
        randomness: 0.5,
    };
    let hi_aggr = BotProfile { aggression: 0.9, ..base };
    let hi_caut = BotProfile { caution: 0.9, ..base };
    let hi_intel = BotProfile { intelligence: 0.9, ..base };
    let hi_rand = BotProfile { randomness: 0.9, ..base };

    assert!(hi_aggr.value_raise_threshold() < base.value_raise_threshold());
    assert!(hi_aggr.raise_pot_scale() > base.raise_pot_scale());
    assert!(hi_aggr.max_raises_per_street() >= base.max_raises_per_street());
    assert!(hi_caut.tightness() > base.tightness());
    assert!(hi_caut.stack_fear() > base.stack_fear());
    assert!(hi_caut.board_caution() > base.board_caution());
    assert!(hi_intel.pot_odds_discipline() > base.pot_odds_discipline());
    assert!(hi_intel.table_awareness() > base.table_awareness());
    assert!(hi_rand.decision_softness() > base.decision_softness());
    assert!(hi_rand.wildcard_rate() > base.wildcard_rate());
}

#[test]
fn made_hand_score_tiers_are_strictly_non_overlapping_across_all_nine_boundaries() {
    let mut game = TestGameBuilder::new().humans(2).started();
    game.community = cards(&["ks", "qd", "8c", "5h", "2s"]);
    let dry_board = BoardTexture::analyse(&game.community, &game);

    // Pair (max vs min on same dry board) + every (best of tier k, worst of tier k+1) boundary
    let empty_board = BoardTexture::analyse(&[], &game);
    let boundaries: &[(&str, Hand, &BoardTexture, u8, Hand, &BoardTexture, u8)] = &[
        (
            "HighCard < Pair",
            raw_hand(&["as", "kd", "qc", "jh", "9s"], &[]),
            &empty_board,
            2,
            raw_hand(&["2s", "2h", "5d", "4c", "3s"], &[]),
            &dry_board,
            0,
        ),
        (
            "Pair < TwoPair",
            raw_hand(&["as", "ah", "ks", "qd", "8c"], &[]),
            &dry_board,
            2,
            raw_hand(&["3s", "3h", "2d", "2c", "4s"], &[]),
            &dry_board,
            2,
        ),
        (
            "TwoPair < ThreeOfAKind",
            raw_hand(&["as", "ah", "ks", "kh", "qd"], &[]),
            &dry_board,
            2,
            raw_hand(&["2s", "2h", "2d", "4c", "3s"], &[]),
            &dry_board,
            1,
        ),
        (
            "ThreeOfAKind < Straight",
            raw_hand(&["as", "ah", "ad", "ks", "qd"], &[]),
            &dry_board,
            2,
            raw_hand(&["5s", "4d", "3c", "2h", "as"], &[]),
            &dry_board,
            2,
        ),
        (
            "Straight < Flush",
            raw_hand(&["10s", "jd", "qc", "kh", "as"], &[]),
            &dry_board,
            2,
            raw_hand(&["7c", "5c", "4c", "3c", "2c"], &[]),
            &dry_board,
            2,
        ),
        (
            "Flush < FullHouse",
            raw_hand(&["as", "ks", "qs", "js", "9s"], &[]),
            &dry_board,
            2,
            raw_hand(&["3s", "3h", "3d", "2c", "2h"], &[]),
            &dry_board,
            2,
        ),
        (
            "FullHouse < FourOfAKind",
            raw_hand(&["as", "ah", "ad", "kc", "ks"], &[]),
            &dry_board,
            2,
            raw_hand(&["2c", "2d", "2h", "2s", "3c"], &[]),
            &dry_board,
            2,
        ),
        (
            "FourOfAKind < StraightFlush",
            raw_hand(&["as", "ah", "ad", "ac", "ks"], &[]),
            &dry_board,
            2,
            raw_hand(&["5d", "4d", "3d", "2d", "ad"], &[]),
            &dry_board,
            2,
        ),
        (
            "StraightFlush < RoyalFlush",
            raw_hand(&["kh", "qh", "jh", "10h", "9h"], &[]),
            &dry_board,
            2,
            raw_hand(&["10s", "js", "qs", "ks", "as"], &[]),
            &dry_board,
            2,
        ),
    ];

    for (label, lower, b_lo, used_lo, upper, b_hi, used_hi) in boundaries {
        let s_lo = score_made_hand(lower, b_lo, *used_lo);
        let s_hi = score_made_hand(upper, b_hi, *used_hi);
        assert!(s_lo < s_hi, "Boundary {} failed: {} >= {}", label, s_lo, s_hi);
    }
}

#[test]
fn preflop_evaluation_covers_chen_jokers_unmarked_and_multi_card_hands() {
    let game = TestGameBuilder::new().humans(2).started();
    let smart = AI::new(AIType::Smart);

    let empty = smart.evaluate_cards(&[], &game, Some(0));
    assert_eq!(empty.effective_strength, 0.0);

    let aces = smart.evaluate_cards(&cards(&["as", "ah"]), &game, Some(0));
    let ak_suited = smart.evaluate_cards(&cards(&["as", "ks"]), &game, Some(0));
    let ak_off = smart.evaluate_cards(&cards(&["as", "kh"]), &game, Some(0));
    let rags = smart.evaluate_cards(&cards(&["7c", "2d"]), &game, Some(0));
    let unmarked = smart.evaluate_cards(&cards(&["unmarked", "unmarked"]), &game, Some(0));
    let single_joker = smart.evaluate_cards(&cards(&["joker"]), &game, Some(0));
    let joker_king = smart.evaluate_cards(&cards(&["joker", "ks"]), &game, Some(0));
    let double_joker = smart.evaluate_cards(&cards(&["joker", "joker"]), &game, Some(0));
    let three_hole = smart.evaluate_cards(&cards(&["as", "ah", "ks"]), &game, Some(0));

    assert!(aces.effective_strength > ak_suited.effective_strength);
    assert!(ak_suited.effective_strength > ak_off.effective_strength);
    assert!(ak_off.effective_strength > rags.effective_strength);
    assert!(rags.effective_strength > unmarked.effective_strength);
    assert!(double_joker.effective_strength > joker_king.effective_strength);
    assert!(single_joker.effective_strength > rags.effective_strength);
    assert!(three_hole.effective_strength > 0.7);
}

#[test]
fn postflop_draw_equity_playing_board_and_board_royal_discount_work_accurately() {
    let mut game = TestGameBuilder::new().humans(2).started();
    let safe = AI::new(AIType::Safe);

    // 1. Flush draw + OESD equity decays from Flop -> Turn -> River
    game.community = cards(&["ks", "9s", "7d"]);
    game.round = Round::Flop;
    let flop_draw = safe.evaluate_cards(&cards(&["qs", "8s"]), &game, Some(0));
    assert_eq!(flop_draw.flush_draw_suit, Some(Suit::Spades));
    assert!(flop_draw.draw_equity > 0.0);

    game.round = Round::Turn;
    game.community.push(cards(&["2c"])[0]);
    let turn_draw = safe.evaluate_cards(&cards(&["qs", "8s"]), &game, Some(0));
    assert!(turn_draw.draw_equity < flop_draw.draw_equity && turn_draw.draw_equity > 0.0);

    game.round = Round::River;
    game.community.push(cards(&["3h"])[0]);
    let river_draw = safe.evaluate_cards(&cards(&["qs", "8s"]), &game, Some(0));
    assert_eq!(river_draw.draw_equity, 0.0);

    // Discard modifier blocks compute_draw_equity even on Flop; invalidating Flush removes flush draw outs
    let hole_draw = cards(&["qs", "8s"]);
    let all_draw: Vec<_> = hole_draw.iter().chain(game.community.iter()).copied().collect();
    let hand_draw = raw_hand(&["qs", "8s", "ks", "9s", "7d"], &[]);
    let flop_board = BoardTexture::analyse(&game.community, &game);
    let (raw_eq, suit) = compute_draw_equity(Round::Flop, &hole_draw, &all_draw, &hand_draw, &flop_board, &[]);
    let (no_flush_eq, _) = compute_draw_equity(Round::Flop, &hole_draw, &all_draw, &hand_draw, &flop_board, &[HandType::Flush]);
    assert!(raw_eq > no_flush_eq && suit == Some(Suit::Spades));

    game.round = Round::Flop;
    game.community = cards(&["ks", "9s", "7d"]);
    game.players[0].special_cards.push(SpecialCard::Discard);
    play_special(&mut game, 0, SpecialCard::Discard).unwrap();
    let blocked_draw = safe.evaluate_cards(&cards(&["qs", "8s"]), &game, Some(0));
    assert_eq!(blocked_draw.draw_equity, 0.0);

    // 3. Playing-the-board discount: identical Pair of Kings on board < owned Pair of Kings
    let mut bgame = TestGameBuilder::new().humans(2).started();
    bgame.round = Round::River;
    bgame.community = cards(&["ks", "kh", "9d", "6c", "4s"]);
    let playing_board = safe.evaluate_cards(&cards(&["2c", "3d"]), &bgame, Some(0));
    bgame.community = cards(&["9d", "6c", "4s", "2c", "3d"]);
    let owned_pair = safe.evaluate_cards(&cards(&["ks", "kh"]), &bgame, Some(0));
    assert_eq!(playing_board.hand_type, HandType::Pair);
    assert_eq!(owned_pair.hand_type, HandType::Pair);
    assert!(playing_board.made_strength < owned_pair.made_strength);

    // 4. Board Royal Flush discounted to 0.50 while owned Royal Flush stays 1.0 & auto-raises only when owned
    let mut rgame = TestGameBuilder::new().humans(2).started();
    rgame.round = Round::River;
    rgame.community = cards(&["10s", "js", "qs", "ks", "as"]);
    rgame.players[1].cards = cards(&["3h", "4c"]);
    let mut cautious = AI::with_profile(BotProfile {
        aggression: 0.15,
        caution: 0.90,
        intelligence: 0.85,
        bluff: 0.0,
        randomness: 0.0,
    });
    let board_royal = cautious.evaluate_cards(&cards(&["2c", "7d"]), &rgame, Some(0));
    assert_eq!(board_royal.hand_type, HandType::RoyalFlush);
    assert!((board_royal.effective_strength - 0.50).abs() < 1e-9);

    rgame.players[0].cards = cards(&["2c", "7d"]);
    rgame.players[0].round_bet = 20;
    rgame.bet = 520;
    rgame.round_pool = 540;
    assert!(!matches!(cautious.choose_next_action(0, &mut rgame), Action::Raise { .. }));

    rgame.community[4] = cards(&["2d"])[0];
    let owned_royal = cautious.evaluate_cards(&cards(&["as", "9c"]), &rgame, Some(0));
    assert!((owned_royal.effective_strength - 1.0).abs() < 1e-9);
}

#[test]
fn anti_cheat_and_board_awareness_ignore_hidden_and_folded_opponents() {
    let mut game = TestGameBuilder::new().humans(3).started();
    game.round = Round::Turn;
    game.community = cards(&["kh", "9h", "4h", "2s"]);
    let ai = AI::new(AIType::Smart);
    let my_hole = cards(&["ks", "qd"]);

    // Baseline vs hidden monster opponent (As Ah unrevealed) -> identical strength!
    let base = ai.evaluate_cards(&my_hole, &game, Some(0));
    game.players[1].cards = cards(&["as", "ah"]);
    game.players[1].card_visibility = vec![vec![], vec![]];
    let with_hidden = ai.evaluate_cards(&my_hole, &game, Some(0));
    assert!((base.effective_strength - with_hidden.effective_strength).abs() < 1e-9);

    // Folding that revealed opponent also has no stronger-opponent penalty (plus reduces active_opponents)
    game.players[1].card_visibility = vec![vec![0], vec![0]];
    let with_visible_active = ai.evaluate_cards(&my_hole, &game, Some(0));
    assert!(with_visible_active.effective_strength < with_hidden.effective_strength);

    game.players[1].folded = true;
    game.players[2].cards = cards(&["2c", "3d"]);
    let with_visible_folded = ai.evaluate_cards(&my_hole, &game, Some(0));
    assert!(with_visible_folded.effective_strength > with_visible_active.effective_strength);

    // BoardTexture & invalidation + Joker inflation on board
    let wet_tex = BoardTexture::analyse(&cards(&["kh", "jh", "10h", "joker"]), &game);
    assert!(wet_tex.flush_threat > 0.0 && wet_tex.straight_threat > 0.0 && wet_tex.top_rank == Rank::Ace);
    let dry_hand = raw_hand(&["ks", "qd", "kh", "9c", "2s"], &[]);
    assert!(compute_board_penalty(&dry_hand, &wet_tex, &my_hole) > 0.0);

    // Flush invalidation clears flush threat
    game.players[0].special_cards.push(SpecialCard::InvalidateFlush);
    play_special(&mut game, 0, SpecialCard::InvalidateFlush).unwrap();
    assert_eq!(BoardTexture::analyse(&cards(&["kh", "jh", "10h"]), &game).flush_threat, 0.0);
}

#[test]
fn betting_policy_monotonically_reflects_profiles_pot_incentives_and_bluff_follow_through() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(0).started();
    game.round = Round::Flop;
    game.community = cards(&["kd", "9c", "3s"]);
    game.players[0].cards = cards(&["ah", "ks"]);
    game.players[0].round_bet = 20;
    game.bet = 120;
    game.round_pool = 140;

    let board = BoardTexture::analyse(&game.community, &game);
    let cautious = AI::with_profile(BotProfile {
        aggression: 0.10,
        caution: 0.90,
        intelligence: 0.85,
        bluff: 0.0,
        randomness: 0.0,
    });
    let aggressive = AI::with_profile(BotProfile {
        aggression: 0.90,
        caution: 0.10,
        intelligence: 0.70,
        bluff: 0.85,
        randomness: 0.0,
    });

    // Weak hand facing bet: cautious has strictly higher fold probability than aggressive
    let weak_eval = cautious.evaluate_cards(&cards(&["2c", "7d"]), &game, Some(0));
    let p_caut = cautious.compute_betting_policy(0, &game, &weak_eval, &board);
    let p_aggr = aggressive.compute_betting_policy(0, &game, &weak_eval, &board);
    assert!(p_caut.fold_prob > p_aggr.fold_prob);

    // Checked-to spot: bluffer has positive pure_bluff_prob; zero-bluff zero-randomness has 0.0
    game.bet = 20;
    let p_check_honest = cautious.compute_betting_policy(0, &game, &weak_eval, &board);
    let p_check_bluff = aggressive.compute_betting_policy(0, &game, &weak_eval, &board);
    assert_eq!(p_check_honest.pure_bluff_prob, 0.0);
    assert!(p_check_bluff.pure_bluff_prob > 0.0);

    // Randomness increases decision_softness and wild_raise_prob
    let erratic = AI::with_profile(BotProfile { randomness: 0.95, ..*cautious.profile() });
    let p_err = erratic.compute_betting_policy(0, &game, &weak_eval, &board);
    assert_eq!(p_check_honest.wild_raise_prob, 0.0);
    assert!(p_err.wild_raise_prob > 0.0);
    assert!(erratic.profile().decision_softness() > cautious.profile().decision_softness());

    // Isolated Preflop incentives: open special slot, elevated ante, short stack each lower continue threshold
    let mut pre = TestGameBuilder::new().humans(2).special_limit(0).started();
    let smart = AI::new(AIType::Smart);
    let pre_board = BoardTexture::analyse(&[], &pre);
    let pre_eval = smart.evaluate_cards(&cards(&["9c", "4d"]), &pre, Some(0));
    pre.bet = 40;
    pre.players[0].round_bet = 20;
    let base_thresh = smart.compute_betting_policy(0, &pre, &pre_eval, &pre_board).min_continue_threshold;

    // 1. Open special slot relief alone
    pre.ctx.special_card_limit = 4;
    let slot_thresh = smart.compute_betting_policy(0, &pre, &pre_eval, &pre_board).min_continue_threshold;
    assert!(slot_thresh < base_thresh);
    pre.ctx.special_card_limit = 0;

    // 2. Elevated ante relief alone
    pre.players[0].special_cards.push(SpecialCard::AnteUp);
    play_special(&mut pre, 0, SpecialCard::AnteUp).unwrap();
    let ante_thresh = smart.compute_betting_policy(0, &pre, &pre_eval, &pre_board).min_continue_threshold;
    assert!(ante_thresh < base_thresh);

    // 3. Short-stack urgency relief alone
    pre.special = SpecialState::default();
    pre.players[0].chips = 80; // 4 blinds remaining (< 12 blinds)
    let short_thresh = smart.compute_betting_policy(0, &pre, &pre_eval, &pre_board).min_continue_threshold;
    assert!(short_thresh < base_thresh);

    // Semi-bluff probability activates on Flop draw for high-bluff bot
    pre.round = Round::Flop;
    pre.community = cards(&["as", "kd", "4s"]);
    pre.bet = 20;
    pre.players[0].chips = 1000;
    let draw_eval = aggressive.evaluate_cards(&cards(&["qs", "js"]), &pre, Some(0));
    let draw_policy = aggressive.compute_betting_policy(0, &pre, &draw_eval, &BoardTexture::analyse(&pre.community, &pre));
    assert!(draw_policy.semi_bluff_prob > 0.0);
}

#[test]
fn action_invariants_enforce_all_in_call_street_caps_state_resets_and_raise_bounds() {
    // 1. All-in and max-bet bots holding weak 2c 7d facing a giant bet must return Call (never Fold)
    let mut game = TestGameBuilder::new().humans(2).started();
    let mut ai = AI::new(AIType::Safe);
    game.round = Round::Flop;
    game.community = cards(&["as", "kd", "qh"]);
    game.players[0].cards = cards(&["2c", "7d"]);
    game.players[0].chips = 0;
    game.bet = 900;
    assert_eq!(ai.choose_next_action(0, &mut game), Action::Call);

    // 2. Raises-per-street cap and specials-per-turn cap reset on street/turn end (owned Royal guarantees raise)
    let mut g2 = TestGameBuilder::new().humans(2).special_limit(4).started();
    g2.round = Round::Flop;
    g2.community = cards(&["10s", "js", "qs"]);
    g2.players[0].cards = cards(&["ks", "as"]);
    g2.players[0].round_bet = 20;
    g2.bet = 20;
    let mut capped = AI::with_profile(BotProfile {
        aggression: 0.90,
        caution: 0.05,
        intelligence: 0.90,
        bluff: 0.0,
        randomness: 0.0,
    });
    let max_raises = capped.profile().max_raises_per_street();
    let mut seen_raises = 0u8;
    for _ in 0..max_raises {
        match capped.choose_next_action(0, &mut g2) {
            Action::Raise { amount } => {
                let lim = g2.player_bet_limits(0);
                assert!(amount >= lim.min_raise && amount <= lim.max_raise);
                seen_raises += 1;
            }
            other => panic!("Expected Raise before street cap, got {:?}", other),
        }
    }
    assert_eq!(seen_raises, max_raises);
    assert_eq!(capped.choose_next_action(0, &mut g2), Action::Call); // blocked at cap
    capped.on_new_street();
    assert!(matches!(capped.choose_next_action(0, &mut g2), Action::Raise { .. })); // restored after reset

    // Specials-per-turn reset on on_turn_end()
    g2.players[0].special_cards = vec![SpecialCard::ChipBoost; 4];
    for _ in 0..capped.profile().max_specials_per_turn() {
        assert!(matches!(capped.choose_next_action(0, &mut g2), Action::PlaySpecial { .. }));
    }
    assert!(!matches!(capped.choose_next_action(0, &mut g2), Action::PlaySpecial { .. }));
    capped.on_turn_end();
    assert!(matches!(capped.choose_next_action(0, &mut g2), Action::PlaySpecial { .. }));

    // 3. All 4 AITypes configure cleanly and play legal actions through Game
    for ai_type in [AIType::Safe, AIType::Risky, AIType::Smart, AIType::Random] {
        let mut live = TestGameBuilder::new().humans(1).bots(vec![ai_type]).started();
        assert!(matches!(
            &live.players[1].player_type,
            PlayerType::Computer(bot) if *bot == AI::new(ai_type)
        ));
        if live.get_current_turn_player_id() == 0 {
            live.player_move(0, Action::Call).unwrap();
        }
        assert!(matches!(live.round, Round::Preflop | Round::Flop | Round::Showdown));
    }
}

#[test]
fn blackjack_mode_evaluation_and_special_card_scoring() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();
    game.players[0].special_cards = vec![SpecialCard::Blackjack];
    play_special(&mut game, 0, SpecialCard::Blackjack).unwrap();

    let smart = AI::new(AIType::Smart);
    let twenty_one = smart.evaluate_cards(&cards(&["as", "kh"]), &game, Some(0));
    let nineteen = smart.evaluate_cards(&cards(&["10s", "9d"]), &game, Some(0));
    let eleven = smart.evaluate_cards(&cards(&["6c", "5d"]), &game, Some(0));
    let bust = smart.evaluate_cards(&cards(&["ks", "qd", "5c"]), &game, Some(0));

    assert!(twenty_one.is_blackjack && twenty_one.blackjack_score == 21);
    assert!((twenty_one.effective_strength - 0.98).abs() < 1e-9);
    assert!(twenty_one.effective_strength > nineteen.effective_strength);
    assert!(nineteen.effective_strength > eleven.effective_strength);
    assert_eq!(bust.blackjack_score, -1);
    assert_eq!(bust.effective_strength, 0.0);

    // Partial opponent reveal doesn't penalize; full visible 21 lowers strength
    game.players[1].cards = cards(&["ac", "qd"]);
    game.players[1].card_visibility = vec![vec![0], vec![]];
    let vs_partial = smart.evaluate_cards(&cards(&["10s", "9d"]), &game, Some(0));
    assert!((vs_partial.effective_strength - nineteen.effective_strength).abs() < 1e-9);
    game.players[1].card_visibility = vec![vec![0], vec![0]];
    let vs_full = smart.evaluate_cards(&cards(&["10s", "9d"]), &game, Some(0));
    assert!(vs_full.effective_strength < nineteen.effective_strength);

    // Blackjack special scoring: DrawLow favored on 16, rejected/0 on 10; DrawHigh favored on 10
    let board = BoardTexture::analyse(&game.community, &game);
    let sixteen = smart.evaluate_cards(&cards(&["10s", "6d"]), &game, Some(0));
    let ten = smart.evaluate_cards(&cards(&["6s", "4d"]), &game, Some(0));
    let (_, low_on_16) = smart.score_special_play(0, 0, SpecialCard::DrawLow, &game, &sixteen, &board, 0.2).unwrap();
    assert!(matches!(low_on_16, Action::PlaySpecial { card: SpecialCard::DrawLow, .. }));
    assert!(smart.score_special_play(0, 0, SpecialCard::DrawLow, &game, &ten, &board, 0.2).is_none());
    let (_, high_on_10) = smart.score_special_play(0, 0, SpecialCard::DrawHigh, &game, &ten, &board, 0.2).unwrap();
    assert!(matches!(high_on_10, Action::PlaySpecial { card: SpecialCard::DrawHigh, .. }));
}

#[test]
fn special_card_targeting_helpers_pick_optimal_hole_community_and_reveal_targets() {
    let mut game = TestGameBuilder::new().humans(3).special_limit(4).started();
    game.round = Round::Turn;
    game.community = cards(&["kh", "jh", "9h", "2c"]);
    let smart = AI::new(AIType::Smart);

    // 1. worst_hole_card_index preserves Joker, pair, and flush draw suit; picks rag/Unmarked
    game.players[0].cards = cards(&["joker", "ah", "ks", "3d", "unmarked"]);
    let eval = smart.evaluate_cards(&game.players[0].cards, &game, Some(0));
    assert_eq!(worst_hole_card_index(&game.players[0], &eval), 4);
    game.players[0].cards[4] = cards(&["2c"])[0];
    assert_eq!(worst_hole_card_index(&game.players[0], &eval), 4);

    // 2. find_rank_boost_hole_target skips Aces and prioritizes creating a pair (King -> Ace)
    game.players[0].cards = cards(&["as", "kd", "4c"]);
    assert_eq!(find_rank_boost_hole_target(&game.players[0]), Some(1));

    // 3. find_suit_match_hole_target picks non-flush-draw card when another suited donor exists
    game.players[0].cards = cards(&["ah", "7d"]);
    let flush_eval = smart.evaluate_cards(&game.players[0].cards, &game, Some(0));
    assert_eq!(find_suit_match_hole_target(&game.players[0], &flush_eval), Some(1));

    // 4. find_low_community_target avoids Jokers and community cards pairing our hole cards
    game.players[0].cards = cards(&["2s", "5h"]);
    let comm_with_joker = cards(&["joker", "2d", "8c"]);
    assert_eq!(find_low_community_target(&comm_with_joker, &game.players[0]), Some(2));

    // 5. find_threatening_community_target hits highest dominant-suit flush threat unconnected to us
    game.players[0].cards = cards(&["ks", "5c"]);
    let board = BoardTexture::analyse(&game.community, &game);
    assert_eq!(find_threatening_community_target(&game.community, &game.players[0], &board), Some(1)); // Jh (connected Kh penalized)

    // 6. find_reveal_target picks unrevealed card of highest-betting unfolded opponent
    game.players[1].total_bet = 40;
    game.players[2].total_bet = 200;
    game.players[2].card_visibility = vec![vec![0], vec![]]; // slot 0 already visible to viewer 0
    assert_eq!(find_reveal_target(0, &game), Some((2, 1)));
}

#[test]
fn special_play_scoring_and_full_slot_discard_rules_are_deterministic() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(3).started();
    game.round = Round::Flop;
    game.community = cards(&["kd", "7h", "3c"]);
    game.players[0].cards = cards(&["as", "9c"]);
    let smart = AI::new(AIType::Smart);
    let board = BoardTexture::analyse(&game.community, &game);
    let eval = smart.evaluate_cards(&game.players[0].cards, &game, Some(0));

    // Blocked when SpecialsBlocked or ChipBoost while all-in facing a bet
    game.players[0].chips = 0;
    game.bet = 100;
    assert!(smart.score_special_play(0, 0, SpecialCard::ChipBoost, &game, &eval, &board, 0.0).is_none());
    game.players[0].chips = 1000;
    game.bet = 20;
    assert!(smart.score_special_play(0, 0, SpecialCard::ChipBoost, &game, &eval, &board, 0.0).is_some());

    // DrawHeart scores only when hole card/flush matches; CardMimic returns None without prior consumable
    assert!(smart.score_special_play(0, 0, SpecialCard::CardMimic, &game, &eval, &board, 0.0).is_none());
    game.special.last_played_consumable = Some(SpecialCard::ChipBoost);
    assert!(smart.score_special_play(0, 0, SpecialCard::CardMimic, &game, &eval, &board, 0.0).is_some());

    // Full capacity with only unplayable consumables deterministically discards (never silently stalls)
    let mut risky = AI::new(AIType::Risky);
    game.ctx.special_card_limit = 4;
    game.players[0].special_cards = vec![
        SpecialCard::HandSwap,
        SpecialCard::DrawHigherThanLast,
        SpecialCard::DrawLowerThanLast,
        SpecialCard::DrawSameSuitAsLast,
    ];
    assert!(matches!(risky.choose_next_action(0, &mut game), Action::DiscardSpecial { .. }));

    // Mixed [Rare held, unplayable consumable] discards the consumable (idx 1), NOT PermanentMagnet
    risky.on_turn_end();
    game.ctx.special_card_limit = 2;
    game.players[0].special_cards = vec![SpecialCard::PermanentMagnet, SpecialCard::DrawHigherThanLast];
    assert_eq!(risky.choose_next_action(0, &mut game), Action::DiscardSpecial { card_index: 1 });

    // All-held Rare late-game discards scaling Rare (PermanentMagnet) rather than keeping dead slots
    risky.on_turn_end();
    game.games_played = game.ctx.round_limit;
    game.ctx.special_card_limit = 3;
    game.players[0].special_cards = vec![
        SpecialCard::PermanentMagnet,
        SpecialCard::Overdrafter,
        SpecialCard::CowboyHat,
    ];
    assert!(matches!(risky.choose_next_action(0, &mut game), Action::DiscardSpecial { card_index: 0 | 1 }));

    // All-held Legendary never discarded
    risky.on_turn_end();
    game.players[0].special_cards = vec![
        SpecialCard::Photocopier,
        SpecialCard::Recycler,
        SpecialCard::VendingMachine,
    ];
    assert!(!matches!(risky.choose_next_action(0, &mut game), Action::DiscardSpecial { .. }));
}

#[test]
fn choose_draft_option_handles_empty_early_vs_late_helds_and_archetype_roles() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).round_limit(20).started();
    let smart = AI::new(AIType::Smart);
    let cautious = AI::with_profile(BotProfile {
        aggression: 0.10,
        caution: 0.90,
        intelligence: 0.85,
        bluff: 0.0,
        randomness: 0.0,
    });
    let aggressive = AI::with_profile(BotProfile {
        aggression: 0.90,
        caution: 0.10,
        intelligence: 0.85,
        bluff: 0.80,
        randomness: 0.0,
    });

    assert_eq!(smart.choose_draft_option(&[], 0, &game), 0);

    // Early game favors high-value held passive over same-rarity consumable; late game (< 4 hands left) flips
    game.games_played = 1;
    let options = [SpecialCard::ChipBoost, SpecialCard::ChipSapling];
    assert_eq!(smart.choose_draft_option(&options, 0, &game), 1);
    game.games_played = 18;
    assert_eq!(smart.choose_draft_option(&options, 0, &game), 0);
    game.games_played = 1;

    // Archetype role preference (same-rarity consumables): cautious picks WithdrawBet; aggressive picks Blackjack
    let role_opts = [SpecialCard::WithdrawBet, SpecialCard::Blackjack];
    assert_eq!(cautious.choose_draft_option(&role_opts, 0, &game), 0);
    assert_eq!(aggressive.choose_draft_option(&role_opts, 0, &game), 1);
}

#[test]
fn score_special_play_covers_all_card_categories_and_blackjack_branches() {
    let smart = AI::new(AIType::Smart);
    let risky = AI::new(AIType::Risky);
    let safe = AI::new(AIType::Safe);

    let mut game = TestGameBuilder::new().humans(3).special_limit(4).started();
    game.round = Round::Flop;
    game.community = cards(&["ks", "qh", "10d", "4c"]);
    game.players[0].cards = cards(&["js", "9s"]);
    game.players[0].total_bet = 100;
    game.players[0].special_cards = vec![SpecialCard::Special; 4]; // at_capacity = true
    game.special.gamble_success_chance = 0.9;
    let board = BoardTexture::analyse(&game.community, &game);
    let eval = smart.evaluate_cards(&game.players[0].cards, &game, Some(0));

    // Exercise scoring branches across Survival/Economy, Board/Hand, Invalidations, Draws, and Vision
    for card in [
        SpecialCard::ExtraSlot,
        SpecialCard::Special,
        SpecialCard::SpecialSpread,
        SpecialCard::ChipStipend,
        SpecialCard::BetRebate,
        SpecialCard::VendingMachine,
        SpecialCard::ChipGamble,
        SpecialCard::LossInsurance,
        SpecialCard::RaiseBlock,
        SpecialCard::ReplaceCardSelf,
        SpecialCard::RedrawHand,
        SpecialCard::DrawCardSelf,
        SpecialCard::Draw,
        SpecialCard::RankBoost,
        SpecialCard::SuitMatch,
        SpecialCard::DrawCardCommunity,
        SpecialCard::Joker,
        SpecialCard::RemoveCardCommunity,
        SpecialCard::ReplaceCardCommunity,
        SpecialCard::InvalidateFlush,
        SpecialCard::InvalidateStraight,
        SpecialCard::InvalidateFullHouse,
        SpecialCard::DrawSpade,
        SpecialCard::DrawFace,
        SpecialCard::RevealCard,
        SpecialCard::OmniscientEye,
    ] {
        if let Some((score, _)) = risky.score_special_play(0, 0, card, &game, &eval, &board, 0.2) {
            assert!((0.0..=1.0).contains(&score), "Out-of-range score {} for {:?}", score, card);
        }
    }

    // WithdrawBet scores positively when fold_prob is high; PotMult, AnteUp, SpecialBlock, Discard score when made hand is strong
    game.players[0].cards = cards(&["as", "ah"]);
    game.community = cards(&["ad", "ac", "kd"]);
    let quad_board = BoardTexture::analyse(&game.community, &game);
    let quad_eval = risky.evaluate_cards(&game.players[0].cards, &game, Some(0));
    assert!(risky.score_special_play(0, 0, SpecialCard::WithdrawBet, &game, &quad_eval, &quad_board, 0.80).is_some());
    assert!(risky.score_special_play(0, 0, SpecialCard::PotMult, &game, &quad_eval, &quad_board, 0.0).is_some());
    assert!(risky.score_special_play(0, 0, SpecialCard::AnteUp, &game, &quad_eval, &quad_board, 0.0).is_some());
    assert!(risky.score_special_play(0, 0, SpecialCard::SpecialBlock, &game, &quad_eval, &quad_board, 0.0).is_some());
    assert!(safe.score_special_play(0, 0, SpecialCard::Discard, &game, &quad_eval, &quad_board, 0.0).is_some());

    // Paired board triggers InvalidateTwoPair & InvalidateThreeOfAKind
    game.community = cards(&["ks", "kh", "9d"]);
    game.players[0].cards = cards(&["4c", "5s"]);
    let pair_board = BoardTexture::analyse(&game.community, &game);
    let weak_eval = safe.evaluate_cards(&game.players[0].cards, &game, Some(0));
    assert!(safe.score_special_play(0, 0, SpecialCard::InvalidateTwoPair, &game, &weak_eval, &pair_board, 0.2).is_some());
    assert!(safe.score_special_play(0, 0, SpecialCard::InvalidateThreeOfAKind, &game, &weak_eval, &pair_board, 0.2).is_some());

    // High fold probability with trash suppresses offensive specials (e.g. ChipBoost) while preserving WithdrawBet
    assert!(smart.score_special_play(0, 0, SpecialCard::ChipBoost, &game, &weak_eval, &pair_board, 0.70).is_none());
    assert!(safe.score_special_play(0, 0, SpecialCard::WithdrawBet, &game, &weak_eval, &pair_board, 0.70).is_some());

    // Preflop DraftStar (strong pair) & Blackjack (19/20) triggers
    let mut pre = TestGameBuilder::new().humans(2).special_limit(4).started();
    let pre_board = BoardTexture::analyse(&[], &pre);
    let pocket_eval = smart.evaluate_cards(&cards(&["as", "ah"]), &pre, Some(0));
    assert!(risky.score_special_play(0, 0, SpecialCard::DraftStar, &pre, &pocket_eval, &pre_board, 0.0).is_some());
    pre.players[0].cards = cards(&["as", "8d"]);
    let nineteen_eval = smart.evaluate_cards(&pre.players[0].cards, &pre, Some(0));
    assert!(smart.score_special_play(0, 0, SpecialCard::Blackjack, &pre, &nineteen_eval, &pre_board, 0.0).is_some());

    // Blackjack-mode scoring for ReplaceCardSelf, RedrawHand, DrawCardSelf, Draw
    pre.players[0].special_cards = vec![SpecialCard::Blackjack];
    play_special(&mut pre, 0, SpecialCard::Blackjack).unwrap();
    let bj_low = smart.evaluate_cards(&cards(&["6s", "5d"]), &pre, Some(0));
    let bj_mid = smart.evaluate_cards(&cards(&["10s", "4d"]), &pre, Some(0));
    let bj_hi = smart.evaluate_cards(&cards(&["10s", "9d"]), &pre, Some(0));
    assert!(smart.score_special_play(0, 0, SpecialCard::ReplaceCardSelf, &pre, &bj_mid, &pre_board, 0.0).is_some());
    assert!(smart.score_special_play(0, 0, SpecialCard::ReplaceCardSelf, &pre, &bj_hi, &pre_board, 0.0).is_none());
    assert!(smart.score_special_play(0, 0, SpecialCard::RedrawHand, &pre, &bj_low, &pre_board, 0.0).is_some());
    assert!(smart.score_special_play(0, 0, SpecialCard::RedrawHand, &pre, &bj_hi, &pre_board, 0.0).is_none());
    assert!(smart.score_special_play(0, 0, SpecialCard::DrawCardSelf, &pre, &bj_low, &pre_board, 0.0).is_some());
    assert!(smart.score_special_play(0, 0, SpecialCard::DrawCardSelf, &pre, &bj_hi, &pre_board, 0.0).is_none());
    assert!(smart.score_special_play(0, 0, SpecialCard::Draw, &pre, &bj_low, &pre_board, 0.0).is_some());
    assert!(smart.score_special_play(0, 0, SpecialCard::Draw, &pre, &bj_hi, &pre_board, 0.0).is_none());
}

#[test]
fn board_texture_and_penalties_cover_monotone_paired_empty_and_flush_tiers() {
    let mut game = TestGameBuilder::new().humans(2).special_limit(4).started();

    // Empty board & HandType::None scoring
    let empty_tex = BoardTexture::analyse(&[], &game);
    assert_eq!(compute_board_penalty(&raw_hand(&["as", "kd"], &[]), &empty_tex, &cards(&["as", "kd"])), 0.0);
    assert_eq!(score_made_hand(&raw_hand(&[], &[]), &empty_tex, 0), 0.0);
    assert!(score_made_hand(&raw_hand(&["ks", "kh"], &[]), &empty_tex, 2) > 0.24);

    // 4-flush board distinguishes low-card flush penalty vs high-card flush penalty
    let flush4_board = cards(&["as", "qs", "8s", "4s", "2d"]);
    let f4_tex = BoardTexture::analyse(&flush4_board, &game);
    assert!((f4_tex.flush_threat - 0.75).abs() < 1e-9);
    let low_flush_hand = raw_hand(&["as", "qs", "8s", "4s", "3s"], &[]);
    let high_flush_hand = raw_hand(&["as", "ks", "qs", "8s", "4s"], &[]);
    assert!(
        compute_board_penalty(&low_flush_hand, &f4_tex, &cards(&["3s", "7c"]))
            > compute_board_penalty(&high_flush_hand, &f4_tex, &cards(&["ks", "7c"]))
    );

    // Trips, FullHouse, 5-flush, 5-straight, Unmarked card, and Straight/FullHouse invalidations
    let trips_tex = BoardTexture::analyse(&cards(&["9s", "9h", "9d", "unmarked"]), &game);
    let wet_trips_tex = BoardTexture::analyse(&cards(&["9s", "8s", "7s", "2h"]), &game);
    assert!(trips_tex.pairing_threat >= 0.8);
    assert!(compute_board_penalty(&raw_hand(&["ks", "kh", "kd", "4c", "2s"], &[]), &wet_trips_tex, &cards(&["kc", "2c"])) > 0.0);
    assert!(compute_board_penalty(&raw_hand(&["ks", "kh", "kd", "9s", "9h"], &[]), &trips_tex, &cards(&["kc", "kd"])) > 0.0);

    let mono5_tex = BoardTexture::analyse(&cards(&["10s", "js", "qs", "ks", "as"]), &game);
    assert!((mono5_tex.flush_threat - 0.95).abs() < 1e-9);
    assert!((mono5_tex.straight_threat - 0.90).abs() < 1e-9);

    game.players[0].special_cards = vec![SpecialCard::InvalidateStraight, SpecialCard::InvalidateFullHouse];
    play_special(&mut game, 0, SpecialCard::InvalidateStraight).unwrap();
    play_special(&mut game, 0, SpecialCard::InvalidateFullHouse).unwrap();
    let inv_tex = BoardTexture::analyse(&cards(&["9s", "9h", "7c", "8d", "10s", "jh"]), &game);
    assert_eq!(inv_tex.straight_threat, 0.0);
    assert!(inv_tex.pairing_threat < 0.35);
}
