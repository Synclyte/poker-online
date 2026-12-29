use crate::ai::{AI, AIType};
use crate::api::view_game_state;
use crate::special::*;
use crate::{Action, GameError, MoveAction, PlayerType, Round};
use super::{TestGameBuilder, cards, check_down_to_showdown};

fn sum_prob(dist: &[(SpecialCard, f64)], pred: impl Fn(SpecialCard) -> bool) -> f64 {
    dist.iter().filter(|(c, _)| pred(*c)).map(|(_, p)| *p).sum()
}

#[test]
fn rarity_curve_anchors_monotonicity_damping_and_clamping() {
    let early = rarity_probabilities(1.0);
    let late = rarity_probabilities(END_LUCK_MULTIPLIER);
    for i in 0..4 {
        assert!((early[i] - EARLY_RARITY_PROBABILITIES[i]).abs() < 1e-9);
        assert!((late[i] - LATE_RARITY_PROBABILITIES[i]).abs() < 1e-9);
    }

    // Extreme negative/zero luck clamps cleanly to 0.05 without NaN
    assert_eq!(rarity_probabilities(-5.0), rarity_probabilities(0.05));
    assert_eq!(rarity_probabilities(0.0), rarity_probabilities(0.05));

    let lucks = [0.05, 0.5, 1.0, 1.5, 2.0, 5.0, 10.0];
    let mut prev_common = 1.0;
    let mut prev_legend = 0.0;
    for l in lucks {
        let p = rarity_probabilities(l);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(p.iter().all(|&x| x > 0.0 && x < 1.0 && x.is_finite()));
        assert!(p[0] <= prev_common && p[3] >= prev_legend);
        prev_common = p[0];
        prev_legend = p[3];
    }

    // Diminishing returns: gain from 5 -> 10 is smaller than gain from 1 -> 5
    let gain_low = rarity_probabilities(5.0)[3] - rarity_probabilities(1.0)[3];
    let gain_high = rarity_probabilities(10.0)[3] - rarity_probabilities(5.0)[3];
    assert!(gain_high < gain_low);
}

#[test]
fn standard_and_draft_held_probabilities_scale_with_magnet_clover_and_progression() {
    // 1. Effective held chance formula checks
    assert_eq!(effective_held_chance(0.0, 4.0), 0.0);
    assert!((effective_held_chance(0.20, 1.0) - 0.20).abs() < 1e-9);
    let one_mag_std = effective_held_chance(0.20, 1.75);
    assert!((one_mag_std - (0.35 / 1.15)).abs() < 1e-9);
    assert!(one_mag_std < effective_held_chance(0.20, 4.0));
    assert!(effective_held_chance(0.40, 1.75) > 0.40);

    // 2. Standard pool analytical held probability rises early -> late and with PermanentMagnet
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).round_limit(30).started();
    let p0 = game.players[0].id;
    game.games_played = 0;
    let early_base = pool_card_probabilities(standard_draw_params(&game, p0, true), &[]);
    assert!((early_base.iter().map(|(_, p)| *p).sum::<f64>() - 1.0).abs() < 1e-9);
    let early_held_p = sum_prob(&early_base, |c| c.is_held());

    game.games_played = 30;
    let late_base = pool_card_probabilities(standard_draw_params(&game, p0, true), &[]);
    let late_held_p = sum_prob(&late_base, |c| c.is_held());
    assert!(late_held_p > early_held_p);

    game.players[0].special_cards = vec![SpecialCard::PermanentMagnet];
    let late_mag = pool_card_probabilities(standard_draw_params(&game, p0, true), &[]);
    let draft_mag = pool_card_probabilities(draft_draw_params(&game, 0.5, 1.0, Some(p0)), &[]);
    assert!(sum_prob(&late_mag, |c| c.is_held()) > late_held_p);
    assert!(sum_prob(&draft_mag, |c| c.is_held()) > sum_prob(&late_mag, |c| c.is_held()));

    // 3. FiveLeafClover lifts Rare+Legendary probabilities in BOTH Standard and WinnerDraft
    game.players[0].special_cards.clear();
    let base_std_hi = sum_prob(&pool_card_probabilities(standard_draw_params(&game, p0, true), &[]), |c| {
        matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary)
    });
    let base_draft_hi = sum_prob(&pool_card_probabilities(draft_draw_params(&game, 0.5, 1.0, Some(p0)), &[]), |c| {
        matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary)
    });
    game.players[0].special_cards = vec![SpecialCard::FiveLeafClover; 2];
    assert!((player_luck_multiplier(&game, p0) - 1.50).abs() < 1e-9);
    assert!(
        sum_prob(&pool_card_probabilities(standard_draw_params(&game, p0, true), &[]), |c| {
            matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary)
        }) > base_std_hi
    );
    assert!(
        sum_prob(&pool_card_probabilities(draft_draw_params(&game, 0.5, 1.0, Some(p0)), &[]), |c| {
            matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary)
        }) > base_draft_hi
    );

    // 4. Consumable-only params (VendingMachine/SpecialSpread) guarantee zero probability for every held card
    game.players[0].special_cards = vec![SpecialCard::PermanentMagnet; 4];
    let cons_dist = pool_card_probabilities(standard_draw_params(&game, p0, false), &[]);
    assert_eq!(sum_prob(&cons_dist, |c| c.is_held()), 0.0);
    assert!((cons_dist.iter().map(|(_, p)| *p).sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn wealth_standing_scales_consumable_economy_only_and_clamps_bounds() {
    let mut game = TestGameBuilder::new().humans(4).starting_chips(1000).started();
    let leader = 0usize;
    let even = 1usize;
    let poor_a = 2usize;
    let poor_b = 3usize;
    game.players[leader].chips = 2000;
    game.players[even].chips = 1000;
    game.players[poor_a].chips = 350;
    game.players[poor_b].chips = 250;
    for p in &mut game.players {
        p.total_bet = 0;
        p.round_bet = 0;
    }

    // Surviving average includes folded players with chips, but excludes busted (0 total) or removed players
    game.players[poor_a].folded = true;
    assert!((game.average_surviving_wealth() - ((2000.0 + 1000.0 + 350.0 + 250.0) / 4.0)).abs() < 1e-6);
    game.players[poor_a].chips = 0;
    assert!((game.average_surviving_wealth() - ((2000.0 + 1000.0 + 250.0) / 3.0)).abs() < 1e-6);
    assert!(game.player_comeback_luck_multiplier(poor_b) > 1.0);
    assert!((game.player_comeback_luck_multiplier(leader) - 1.0).abs() < 1e-9);
    assert!(game.player_economy_role_multiplier(poor_b) > game.player_economy_role_multiplier(leader));

    game.players[poor_a].chips = 350;
    game.players[poor_a].remove = true;
    assert!((game.average_surviving_wealth() - ((2000.0 + 1000.0 + 250.0) / 3.0)).abs() < 1e-6);

    // Analytical check: economy_mult boosts consumable Economy card probability, NOT held Economy cards
    let poor_dist = pool_card_probabilities(standard_draw_params(&game, poor_b, true), &[]);
    let leader_dist = pool_card_probabilities(standard_draw_params(&game, leader, true), &[]);
    assert!(
        sum_prob(&poor_dist, |c| c.is_consumable() && c.has_role(CardRole::Economy))
            > sum_prob(&leader_dist, |c| c.is_consumable() && c.has_role(CardRole::Economy))
    );
    let econ_mult = game.player_economy_role_multiplier(poor_b);
    assert!((card_bucket_weight(SpecialCard::ChipBoost, econ_mult, 1.0) - SpecialCard::ChipBoost.base_weight() * econ_mult).abs() < 1e-9);
    assert!((card_bucket_weight(SpecialCard::ChipSapling, econ_mult, 1.0) - SpecialCard::ChipSapling.base_weight()).abs() < 1e-9);

    // Extreme wealth ratios clamp cleanly
    let saved_chips = game.players[poor_b].chips;
    game.players[poor_b].chips = 0;
    assert!((game.player_wealth_standing(poor_b) - (-1.0)).abs() < 1e-9);
    game.players[poor_b].chips = saved_chips;
    game.players[leader].chips = 50_000;
    assert!((game.player_wealth_standing(leader) - 1.0).abs() < 1e-9);
}

#[test]
fn progress_luck_pot_factor_and_endless_ante_up_odds_scale_deterministically() {
    let mut game = TestGameBuilder::new().humans(2).round_limit(10).started();
    game.games_played = 0;
    assert!((game.progress_luck() - 1.0).abs() < 1e-9);
    game.games_played = 5;
    assert!((game.progress_luck() - 1.5).abs() < 1e-9);
    game.games_played = 10;
    assert!((game.progress_luck() - END_LUCK_MULTIPLIER).abs() < 1e-9);
    game.games_played = 15;
    assert!((game.progress_luck() - END_LUCK_MULTIPLIER).abs() < 1e-9);

    assert!((game.draft_pot_factor(0) - 0.0).abs() < 1e-9);
    assert!((game.draft_pot_factor(1000) - 0.5).abs() < 1e-9);
    assert!((game.draft_pot_factor(9999) - 1.0).abs() < 1e-9);

    // Pot factor raises WinnerDraft Rare+Legendary probability
    let low_pot = pool_card_probabilities(draft_draw_params(&game, 0.05, 1.0, Some(0)), &[]);
    let high_pot = pool_card_probabilities(draft_draw_params(&game, 0.95, 1.0, Some(0)), &[]);
    assert!(
        sum_prob(&high_pot, |c| matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary))
            > sum_prob(&low_pot, |c| matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary))
    );

    // Endless mode increases AnteUp probability independently in BOTH Standard and WinnerDraft pools
    game.endless_mode = false;
    let std_normal = sum_prob(&pool_card_probabilities(standard_draw_params(&game, 0, true), &[]), |c| c == SpecialCard::AnteUp);
    let draft_normal = sum_prob(&pool_card_probabilities(draft_draw_params(&game, 0.5, 1.0, Some(0)), &[]), |c| c == SpecialCard::AnteUp);
    game.endless_mode = true;
    let std_endless = sum_prob(&pool_card_probabilities(standard_draw_params(&game, 0, true), &[]), |c| c == SpecialCard::AnteUp);
    let draft_endless = sum_prob(&pool_card_probabilities(draft_draw_params(&game, 0.5, 1.0, Some(0)), &[]), |c| c == SpecialCard::AnteUp);
    assert!(std_endless > std_normal * 1.5);
    assert!(draft_endless > draft_normal * 1.5);
}

#[test]
fn ante_up_pity_curve_monotonically_increases_and_guarantees_draw_at_cap() {
    assert_eq!(ante_up_pity_chance(0, 2, false), 0.0);
    let mut prev = 0.0;
    for r in 1..=ANTE_UP_PITY_MAX_ROUNDS {
        let p = ante_up_pity_chance(r, 2, false);
        assert!(p > prev && p <= 1.0);
        prev = p;
    }
    assert_eq!(prev, 1.0);
    assert!(ante_up_pity_chance(4, 2, false) > ante_up_pity_chance(4, 6, false));
    assert!(ante_up_pity_chance(2, 2, true) > ante_up_pity_chance(2, 2, false));
    assert_eq!(ante_up_pity_chance(ENDLESS_ANTE_UP_PITY_MAX_ROUNDS, 4, true), 1.0);

    // Integration: pity increments on empty hands and resets immediately when drawn at cap
    let mut game = TestGameBuilder::new().humans(2).started();
    let mut events = Vec::new();
    for expected in 1..=ANTE_UP_PITY_MAX_ROUNDS {
        game.end_hand(&mut events);
        assert_eq!(game.special.rounds_since_ante_up, expected);
        game.start_new_hand(&mut events);
    }
    let drawn = SpecialCard::draw_special_cards(1, 0, &mut game);
    assert_eq!(drawn, vec![SpecialCard::AnteUp]);
    assert_eq!(game.special.rounds_since_ante_up, 0);
}

#[test]
fn winner_draft_thresholds_errors_parallel_ties_skip_timeout_and_bot_auto_pick() {
    // 1. Small/uncontested pot (<= 30) and special_card_limit == 0 suppress WinnerDraft
    let mut small = TestGameBuilder::new().humans(2).special_limit(3).started();
    let first = small.get_current_turn_player_id();
    small.player_move(first, Action::Fold).unwrap(); // 30 chips <= min_contested_pot (30)
    assert_eq!(small.round, Round::Showdown);
    assert!(small.pending_drafts.is_empty());

    let mut disabled = TestGameBuilder::new().humans(2).special_limit(0).started();
    let d0 = disabled.get_current_turn_player_id();
    disabled.player_move(d0, Action::Raise { amount: 200 }).unwrap();
    let d1 = disabled.get_current_turn_player_id();
    disabled.player_move(d1, Action::Fold).unwrap();
    assert_eq!(disabled.round, Round::Showdown);

    // 2. Contested draft offers private options, enforces error paths, and grants distinct options on pick
    let mut game = TestGameBuilder::new().humans(2).special_limit(3).started();
    let w = game.get_current_turn_player_id();
    let l = game.players.iter().find(|p| p.id != w).unwrap().id;
    assert_eq!(game.pick_winner_draft(w, 0).unwrap_err(), GameError::InvalidRound);
    assert_eq!(game.skip_winner_draft(w).unwrap_err(), GameError::InvalidRound);

    game.player_move(w, Action::Raise { amount: 100 }).unwrap();
    game.player_move(l, Action::Fold).unwrap();
    assert_eq!(game.round, Round::WinnerDraft);
    assert!(view_game_state(&game, w).winner_draft_options.is_some());
    assert!(view_game_state(&game, l).winner_draft_options.is_none());
    assert_eq!(game.pick_winner_draft(l, 0).unwrap_err(), GameError::InvalidAction);
    assert_eq!(game.skip_winner_draft(l).unwrap_err(), GameError::InvalidAction);
    assert_eq!(game.pick_winner_draft(w, 99).unwrap_err(), GameError::CardIndexInvalid);

    let opts = game.pending_drafts[0].options.clone();
    assert_eq!(opts.len(), BASE_WINNER_DRAFT_SIZE);
    assert!(opts.iter().enumerate().all(|(i, c)| !opts[i + 1..].contains(c)));
    game.pick_winner_draft(w, 1).unwrap();
    assert_eq!(game.round, Round::Showdown);
    assert_eq!(game.players[game.get_player_index(w).unwrap()].special_cards.last(), Some(&opts[1]));

    // 3. Full special slots emit DraftSkippedFull and stay in Showdown
    let mut full = TestGameBuilder::new().humans(2).special_limit(1).started();
    let fw = full.get_current_turn_player_id();
    let fl = full.players.iter().find(|p| p.id != fw).unwrap().id;
    let fw_idx = full.get_player_index(fw).unwrap();
    full.players[fw_idx].special_cards.push(SpecialCard::ChipBoost);
    full.player_move(fw, Action::Raise { amount: 100 }).unwrap();
    let ev = full.player_move(fl, Action::Fold).unwrap();
    assert_eq!(full.round, Round::Showdown);
    assert!(ev.iter().any(|e| e.actor_id == Some(fw) && e.private && matches!(e.action, MoveAction::DraftSkippedFull)));

    // 4. Tied showdown with 1 human + 1 bot: bot auto-picks, human skips -> Showdown
    let mut tie = TestGameBuilder::new().humans(2).special_limit(3).started();
    tie.deck = cards(&["as", "kh", "qd", "jc", "10s"]);
    tie.players[0].cards = cards(&["2c", "3d"]);
    tie.players[1].cards = cards(&["4h", "5s"]);
    let t0 = tie.get_current_turn_player_id();
    let t1 = tie.players.iter().find(|p| p.id != t0).unwrap().id;
    tie.player_move(t0, Action::Raise { amount: 100 }).unwrap();
    tie.player_move(t1, Action::Call).unwrap();
    tie.players[0].special_cards.clear();
    tie.players[1].special_cards.clear();
    for _ in 0..2 {
        let a = tie.get_current_turn_player_id();
        tie.player_move(a, Action::Call).unwrap();
        let b = tie.get_current_turn_player_id();
        tie.player_move(b, Action::Call).unwrap();
    }
    assert_eq!(tie.round, Round::River);
    let r0 = tie.get_current_turn_player_id();
    let r1 = tie.players.iter().find(|p| p.id != r0).unwrap().id;
    let r0_idx = tie.get_player_index(r0).unwrap();
    let r1_idx = tie.get_player_index(r1).unwrap();
    tie.player_move(r0, Action::Call).unwrap();
    tie.player_move(r1, Action::Raise { amount: 20 }).unwrap();
    tie.players[r1_idx].player_type = PlayerType::Computer(AI::new(AIType::Smart));
    tie.player_move(r0, Action::Call).unwrap();
    assert_eq!(tie.round, Round::WinnerDraft);
    assert_eq!(tie.pending_drafts.len(), 1);
    assert_eq!(tie.pending_drafts[0].player_id, r0); // bot r1 already auto-picked
    assert_eq!(tie.players[r1_idx].special_cards.len(), 1);
    tie.skip_winner_draft(r0).unwrap();
    assert_eq!(tie.round, Round::Showdown);
    assert!(tie.players[r0_idx].special_cards.is_empty());

    // 5. timeout_winner_draft grants options[0]
    let mut to = TestGameBuilder::new().humans(2).special_limit(3).started();
    let tw = to.get_current_turn_player_id();
    let tl = to.players.iter().find(|p| p.id != tw).unwrap().id;
    to.player_move(tw, Action::Raise { amount: 100 }).unwrap();
    to.player_move(tl, Action::Fold).unwrap();
    let expected = to.pending_drafts[0].options[0];
    to.timeout_winner_draft();
    assert_eq!(to.round, Round::Showdown);
    assert_eq!(to.players[to.get_player_index(tw).unwrap()].special_cards.last(), Some(&expected));
}

#[test]
fn scavenger_arm_and_overdrafter_control_draft_sizes_and_showdown_loss_drafts() {
    let mut game = TestGameBuilder::new().humans(3).special_limit(6).started();
    game.players[1].special_cards = vec![SpecialCard::ScavengerArm, SpecialCard::Overdrafter];
    assert_eq!(player_winner_draft_size(&game, 1), BASE_WINNER_DRAFT_SIZE + OVERDRAFTER_EXTRA_OPTIONS_PER_COPY);
    assert_eq!(player_scavenger_draft_size(&game, 1), SCAVENGER_BASE_OPTIONS + OVERDRAFTER_EXTRA_OPTIONS_PER_COPY);
    assert!((player_scavenger_draft_luck_multiplier(&game, 1) - SCAVENGER_BASE_LUCK_MULT).abs() < 1e-9);
    game.players[1].special_cards.push(SpecialCard::ScavengerArm);
    assert_eq!(
        player_scavenger_draft_size(&game, 1),
        SCAVENGER_BASE_OPTIONS + SCAVENGER_OPTIONS_PER_COPY + OVERDRAFTER_EXTRA_OPTIONS_PER_COPY
    );
    assert!(
        (player_scavenger_draft_luck_multiplier(&game, 1) - (SCAVENGER_BASE_LUCK_MULT + SCAVENGER_LUCK_STEP_PER_COPY)).abs() < 1e-9
    );

    // Showdown loss grants loser a ScavengerArm draft, skips folded & busted players
    let mut sd = TestGameBuilder::new().humans(3).special_limit(4).started();
    sd.deck = cards(&["kc", "8d", "4s", "2h", "9c"]);
    sd.players[0].cards = cards(&["as", "ah"]);
    sd.players[1].cards = cards(&["qd", "qh"]);
    sd.players[2].cards = cards(&["3c", "5d"]);
    sd.players[1].special_cards = vec![SpecialCard::ScavengerArm];
    sd.players[2].special_cards = vec![SpecialCard::ScavengerArm];

    sd.player_move(0, Action::Raise { amount: 100 }).unwrap();
    sd.player_move(1, Action::Call).unwrap();
    sd.player_move(2, Action::Fold).unwrap(); // p2 folded -> must NOT get ScavengerArm draft
    check_down_to_showdown(&mut sd);
    assert_eq!(sd.round, Round::WinnerDraft);
    let ids: Vec<usize> = sd.pending_drafts.iter().map(|d| d.player_id).collect();
    assert_eq!(ids, vec![0, 1]);

    // Uncontested fold win never grants loser ScavengerArm draft even when pot > 3%
    let mut fold_win = TestGameBuilder::new().humans(2).special_limit(3).started();
    fold_win.players[1].special_cards = vec![SpecialCard::ScavengerArm];
    let w = fold_win.get_current_turn_player_id();
    let l = fold_win.players.iter().find(|p| p.id != w).unwrap().id;
    let l_idx = fold_win.get_player_index(l).unwrap();
    fold_win.players[l_idx].special_cards = vec![SpecialCard::ScavengerArm];
    fold_win.player_move(w, Action::Raise { amount: 100 }).unwrap();
    fold_win.player_move(l, Action::Fold).unwrap();
    assert_eq!(fold_win.pending_drafts.iter().map(|d| d.player_id).collect::<Vec<_>>(), vec![w]);

    // Busted showdown loser (chips == 0) never gets ScavengerArm draft
    let mut bust = TestGameBuilder::new().humans(2).special_limit(3).started();
    bust.deck = cards(&["kc", "8d", "4s", "2h", "9c"]);
    bust.players[0].cards = cards(&["as", "ah"]);
    bust.players[1].cards = cards(&["2c", "3d"]);
    bust.players[1].special_cards = vec![SpecialCard::ScavengerArm];
    bust.player_move(0, Action::Raise { amount: 980 }).unwrap();
    bust.player_move(1, Action::Call).unwrap();
    check_down_to_showdown(&mut bust);
    assert_eq!(bust.round, Round::WinnerDraft);
    assert_eq!(bust.players[1].chips, 0);
    assert_eq!(bust.pending_drafts.iter().map(|d| d.player_id).collect::<Vec<_>>(), vec![0]);
}
