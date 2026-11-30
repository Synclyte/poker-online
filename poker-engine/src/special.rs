/**
 * Handles special card related logic
 */

use std::collections::HashMap;
use std::fmt;
use rand::RngExt;
use serde::Serialize;

use crate::{ExpandedCard, Game, GameError, HandType, MoveAction, MoveEvent, Rank, Suit, poker::{Card, Hand}};

#[derive(Default, Clone)]
pub(crate) struct SpecialState {
    pub(crate) modifiers: RoundModifiers,
    pub(crate) rounds_since_ante_up: u32,
    pub(crate) ante_up_drawn_this_hand: bool,
    pub(crate) hand_bets: HashMap<usize, i32>,
    pub(crate) recycler_uses_this_hand: HashMap<usize, usize>,
    pub(crate) last_played_consumable: Option<SpecialCard>,
}
impl SpecialState {
    pub(crate) fn active_modifiers(&self) -> &[Modifier] {
        &self.modifiers.active
    }

    pub(crate) fn pot_multiplier(&self) -> f64 {
        self.modifiers.vars.pot_multiplier
    }

    pub(crate) fn ante_multiplier(&self) -> f64 {
        self.modifiers.vars.ante_multiplier
    }

    pub(crate) fn gamble_success_chance(&self) -> f64 {
        self.modifiers.vars.gamble_success_chance
    }

    pub(crate) fn draft_luck_multiplier(&self) -> f64 {
        let bonus: usize = self
            .modifiers
            .active
            .iter()
            .filter_map(|m| match m.effect {
                ModifierEffect::DraftLuckBoost { bonus_percent } => Some(bonus_percent),
                _ => None,
            })
            .sum();
        1.0 + (bonus as f64) / 100.0
    }

    pub(crate) fn blackjack_active(&self) -> bool {
        self.modifiers.blackjack_active()
    }

    pub(crate) fn specials_blocked(&self) -> bool {
        self.modifiers.specials_blocked()
    }

    pub(crate) fn raises_blocked(&self) -> bool {
        self.modifiers.raises_blocked()
    }

    pub(crate) fn invalidated_hands(&self) -> Vec<HandType> {
        self.modifiers.invalidated_hands()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawTarget {
    Community,
    Hole { player_id: usize },
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BetKind {
    Blind,
    Call,
    Raise,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) enum GameEvent {
    HandStarted,
    TurnAdvanced { player_id: usize },
    StreetEnded,
    CardDrawn { target: DrawTarget, card: ExpandedCard },
    PlayerBet { player_id: usize, amount: i32, kind: BetKind },
    BetWithdrawn { player_id: usize, amount: i32 },
    PlayerFolded { player_id: usize, total_bet: i32 },
    ShowdownResolved { payouts: Vec<(usize, i32)>, reached_showdown: bool },
    HandEnded,
    GameEnded,
    SpecialPlayed { player_id: usize, card: SpecialCard },
    SpecialDiscarded { player_id: usize, card: SpecialCard, card_index: usize },
    SpecialReceived { player_id: usize, card: SpecialCard },
}

fn sync_bet_rebate_called_chips(game: &mut Game) {
    let player_round_bets: Vec<(usize, i32)> = game
        .players
        .iter()
        .map(|p| (p.id, p.round_bet))
        .collect();

    for m in &mut game.special.modifiers.active {
        if let ModifierEffect::BetRebate {
            player_id: owner_id,
            accumulated_bet,
            street_start_bet,
            street_credited,
            hand_credited,
            ..
        } = &mut m.effect
        {
            let owner_bet = player_round_bets
                .iter()
                .find_map(|&(id, bet)| if id == *owner_id { Some(bet) } else { None })
                .unwrap_or(0);
            let max_other_bet = player_round_bets
                .iter()
                .filter_map(|&(id, bet)| if id != *owner_id { Some(bet) } else { None })
                .max()
                .unwrap_or(0);

            let total_called_on_street = owner_bet.min(max_other_bet);
            let eligible = (total_called_on_street - *street_start_bet).max(0);
            let delta = (eligible - *street_credited).max(0);
            *street_credited += delta;
            *hand_credited += delta;
            *accumulated_bet += delta;
        }
    }
}

pub(crate) fn on_event(event: GameEvent, game: &mut Game, move_events: &mut Vec<MoveEvent>) {
    match event {
        GameEvent::HandStarted => {
            game.special.ante_up_drawn_this_hand = false;
            game.special.hand_bets.clear();
            game.special.recycler_uses_this_hand.clear();
            for m in &mut game.special.modifiers.active {
                if let ModifierEffect::BetRebate {
                    street_start_bet,
                    street_credited,
                    hand_credited,
                    ..
                } = &mut m.effect
                {
                    *street_start_bet = 0;
                    *street_credited = 0;
                    *hand_credited = 0;
                }
            }

            for p_idx in 0..game.players.len() {
                if game.players[p_idx].folded {
                    continue;
                }
                let copier_slots: Vec<usize> = game.players[p_idx]
                    .special_cards
                    .iter()
                    .enumerate()
                    .filter_map(|(slot_idx, &c)| (c == SpecialCard::Photocopier).then_some(slot_idx))
                    .collect();
                if copier_slots.is_empty() {
                    continue;
                }
                let player_limit = game.player_special_card_limit(p_idx);
                if game.players[p_idx].special_cards.len() >= player_limit {
                    continue;
                }
                let consumables: Vec<SpecialCard> = game.players[p_idx]
                    .special_cards
                    .iter()
                    .copied()
                    .filter(|c| c.is_consumable())
                    .collect();
                if consumables.is_empty() {
                    continue;
                }

                let player_id = game.players[p_idx].id;
                for copier_slot in copier_slots {
                    if game.players[p_idx].special_cards.len() >= player_limit {
                        break;
                    }
                    let picked_idx = game.ctx.rng.random_range(0..consumables.len());
                    let candidate = consumables[picked_idx];
                    let chance = candidate.rarity().photocopier_copy_chance();
                    if game.ctx.rng.random_bool(chance) {
                        let _ = give_special_card_with_source(
                            candidate,
                            1,
                            false,
                            player_id,
                            Some(copier_slot),
                            game,
                            move_events,
                        );
                    }
                }
            }

            for p_idx in 0..game.players.len() {
                if game.players[p_idx].folded {
                    continue;
                }
                let vending_count = game.players[p_idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c == SpecialCard::VendingMachine)
                    .count();
                if vending_count > 0 {
                    game.players[p_idx].vending_stock =
                        game.players[p_idx].vending_stock.saturating_add(vending_count);
                }
            }
        }
        GameEvent::TurnAdvanced { player_id } => {
            let expired = game.special.modifiers.player_turn(player_id);
            clear_modifier_effects(expired, game);
        }
        GameEvent::StreetEnded => {
            for m in &mut game.special.modifiers.active {
                if let ModifierEffect::BetRebate {
                    street_start_bet,
                    street_credited,
                    ..
                } = &mut m.effect
                {
                    *street_start_bet = 0;
                    *street_credited = 0;
                }
            }
            let expired = game.special.modifiers.round_ended();
            clear_modifier_effects(expired, game);
        }
        GameEvent::CardDrawn { target, .. } => {
            let expired = game.special.modifiers.card_draw(target);
            clear_modifier_effects(expired, game);
            if let DrawTarget::Hole { player_id } = target {
                if game.ctx.special_card_limit > 0 && game.ctx.rng.random_bool(0.002) {
                    let _ = give_special_card(SpecialCard::Draw, 1, true, player_id, game, move_events);
                }
            }
        }
        GameEvent::PlayerBet { player_id, amount, .. } => {
            if amount > 0 {
                *game.special.hand_bets.entry(player_id).or_insert(0) += amount;
                sync_bet_rebate_called_chips(game);
            }
        }
        GameEvent::BetWithdrawn { player_id, amount } => {
            if let Some(total) = game.special.hand_bets.get_mut(&player_id) {
                *total = (*total - amount).max(0);
            }
            for m in &mut game.special.modifiers.active {
                if let ModifierEffect::BetRebate {
                    player_id: p_id,
                    accumulated_bet,
                    street_start_bet,
                    street_credited,
                    hand_credited,
                    ..
                } = &mut m.effect
                {
                    if *p_id == player_id {
                        let revert = amount.min(*hand_credited);
                        *accumulated_bet = (*accumulated_bet - revert).max(0);
                        *hand_credited -= revert;
                        *street_credited = 0;
                        *street_start_bet = 0;
                    }
                }
            }
        }
        GameEvent::PlayerFolded { player_id, total_bet } => {
            if total_bet > 0 {
                let rebate_rate = game.special.modifiers.active.iter().find_map(|m| match m.effect {
                    ModifierEffect::LossInsurance {
                        player_id: p_id,
                        rebate_rate,
                    } if p_id == player_id => Some(rebate_rate),
                    _ => None,
                });
                if let Some(rate) = rebate_rate {
                    let base_refund = ((total_bet as f64) * rate).round() as i32;
                    if let Ok(idx) = game.get_player_index(player_id) {
                        let refund = game.apply_income_boost(idx, base_refund);
                        if refund > 0 {
                            game.players[idx].chips += refund;
                            move_events.push(MoveEvent {
                                actor_id: Some(player_id),
                                action: MoveAction::GainChips {
                                    amount: refund,
                                    after_showdown: false,
                                },
                                private: false,
                            });
                        }
                    }
                    game.special.modifiers.active.retain(|m| {
                        !matches!(
                            m.effect,
                            ModifierEffect::LossInsurance { player_id: p_id, .. } if p_id == player_id
                        )
                    });
                }
            }
        }
        GameEvent::ShowdownResolved { payouts, reached_showdown } => {
            let active_insurances: Vec<(usize, f64)> = game
                .special
                .modifiers
                .active
                .iter()
                .filter_map(|m| match m.effect {
                    ModifierEffect::LossInsurance {
                        player_id,
                        rebate_rate,
                    } => Some((player_id, rebate_rate)),
                    _ => None,
                })
                .collect();

            for (player_id, rate) in active_insurances {
                let Ok(idx) = game.get_player_index(player_id) else {
                    continue;
                };
                if game.players[idx].folded {
                    continue;
                }
                let won: i32 = payouts
                    .iter()
                    .filter(|(id, _)| *id == player_id)
                    .map(|(_, amt)| *amt)
                    .sum();
                let spent = game
                    .special
                    .hand_bets
                    .get(&player_id)
                    .copied()
                    .unwrap_or(game.players[idx].total_bet);
                let net_loss = (spent - won).max(0);
                let base_refund = ((net_loss as f64) * rate).round() as i32;
                let refund = game.apply_income_boost(idx, base_refund);
                if refund > 0 {
                    game.players[idx].chips += refund;
                    move_events.push(MoveEvent {
                        actor_id: Some(player_id),
                        action: MoveAction::GainChips {
                            amount: refund,
                            after_showdown: true,
                        },
                        private: false,
                    });
                }
            }

            if reached_showdown {
                let single_hat_payout = game.cowboy_hat_payout();
                if single_hat_payout > 0 {
                    for p_idx in 0..game.players.len() {
                        if game.players[p_idx].folded {
                            continue;
                        }
                        let hat_count = game.players[p_idx]
                            .special_cards
                            .iter()
                            .filter(|&&c| c == SpecialCard::CowboyHat)
                            .count();
                        if hat_count == 0 {
                            continue;
                        }
                        let base_payout = single_hat_payout.saturating_mul(hat_count as i32);
                        let payout = game.apply_income_boost(p_idx, base_payout);
                        if payout > 0 {
                            let player_id = game.players[p_idx].id;
                            game.players[p_idx].chips += payout;
                            move_events.push(MoveEvent {
                                actor_id: Some(player_id),
                                action: MoveAction::GainChips {
                                    amount: payout,
                                    after_showdown: true,
                                },
                                private: false,
                            });
                        }
                    }
                }
            }

            game.special
                .modifiers
                .active
                .retain(|m| !matches!(m.effect, ModifierEffect::LossInsurance { .. }));
        }
        GameEvent::HandEnded => {
            let stipend_payout = (game.ctx.blind_size as f64 * game.special.ante_multiplier()).round() as i32;
            if stipend_payout > 0 {
                let stipend_recipients: Vec<usize> = game
                    .special
                    .modifiers
                    .active
                    .iter()
                    .filter_map(|m| match m.effect {
                        ModifierEffect::ChipStipend { player_id } => Some(player_id),
                        _ => None,
                    })
                    .collect();
                for player_id in stipend_recipients {
                    if let Ok(idx) = game.get_player_index(player_id) {
                        let boosted_payout = game.apply_income_boost(idx, stipend_payout);
                        game.players[idx].chips += boosted_payout;
                        move_events.push(MoveEvent {
                            actor_id: Some(player_id),
                            action: MoveAction::GainChips {
                                amount: boosted_payout,
                                after_showdown: false,
                            },
                            private: false,
                        });
                    }
                }
            }

            for p_idx in 0..game.players.len() {
                game.sync_player_sapling_payouts(p_idx);
                if game.players[p_idx].sapling_multipliers_tenths.is_empty() {
                    continue;
                }
                let base_payout: i32 = game.players[p_idx]
                    .sapling_multipliers_tenths
                    .iter()
                    .map(|&tenths| game.sapling_payout_for_tenths(tenths))
                    .sum();
                let payout = game.apply_income_boost(p_idx, base_payout);
                let player_id = game.players[p_idx].id;
                if payout > 0 {
                    game.players[p_idx].chips += payout;
                    move_events.push(MoveEvent {
                        actor_id: Some(player_id),
                        action: MoveAction::GainChips {
                            amount: payout,
                            after_showdown: false,
                        },
                        private: false,
                    });
                }
                for tenths in &mut game.players[p_idx].sapling_multipliers_tenths {
                    *tenths = tenths
                        .saturating_sub(Game::SAPLING_DECAY_TENTHS)
                        .max(Game::SAPLING_MIN_TENTHS);
                }
            }

            if game.special.ante_up_drawn_this_hand {
                game.special.rounds_since_ante_up = 0;
            } else {
                game.special.rounds_since_ante_up = game.special.rounds_since_ante_up.saturating_add(1);
            }
            game.special.ante_up_drawn_this_hand = false;
            game.special.hand_bets.clear();

            for m in &mut game.special.modifiers.active {
                if let ModifierEffect::BetRebate {
                    street_start_bet,
                    street_credited,
                    hand_credited,
                    ..
                } = &mut m.effect
                {
                    *street_start_bet = 0;
                    *street_credited = 0;
                    *hand_credited = 0;
                }
            }

            let expired = game.special.modifiers.hand_ended();
            for m in &expired {
                if let ModifierEffect::BetRebate {
                    player_id,
                    rebate_rate,
                    accumulated_bet,
                    ..
                } = m.effect
                {
                    let base_payout = ((accumulated_bet as f64) * rebate_rate).round() as i32;
                    if base_payout > 0 {
                        if let Ok(idx) = game.get_player_index(player_id) {
                            let payout = game.apply_income_boost(idx, base_payout);
                            game.players[idx].chips += payout;
                            move_events.push(MoveEvent {
                                actor_id: Some(player_id),
                                action: MoveAction::GainChips {
                                    amount: payout,
                                    after_showdown: false,
                                },
                                private: false,
                            });
                        }
                    }
                }
            }
            clear_modifier_effects(expired, game);
        }
        GameEvent::GameEnded => {
            let expired = game.special.modifiers.active.clone();
            clear_modifier_effects(expired, game);
            game.special.modifiers.game_ended();
            game.special.rounds_since_ante_up = 0;
            game.special.ante_up_drawn_this_hand = false;
            game.special.hand_bets.clear();
            game.special.recycler_uses_this_hand.clear();
            game.special.last_played_consumable = None;
        }
        GameEvent::SpecialPlayed { player_id, card } => {
            if card.is_consumable() {
                if card != SpecialCard::CardMimic {
                    game.special.last_played_consumable = Some(card);
                }
                if let Ok(idx) = game.get_player_index(player_id) {
                    let refunder_count = game.players[idx]
                        .special_cards
                        .iter()
                        .filter(|&&c| c == SpecialCard::SpecialRefunder)
                        .count();
                    if refunder_count > 0 {
                        let chance = 1.0 - 0.85_f64.powi(refunder_count as i32);
                        if game.ctx.rng.random_bool(chance) {
                            let _ = give_special_card(card, 1, true, player_id, game, move_events);
                        }
                    }
                }
            }
            if game.ctx.rng.random_bool(0.005) {
                let _ = give_special_card(SpecialCard::Special, 1, true, player_id, game, move_events);
            }
        }
        GameEvent::SpecialDiscarded { player_id, card, card_index } => {
            if let Ok(idx) = game.get_player_index(player_id) {
                let electromagnet_count = game.players[idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c == SpecialCard::Electromagnet)
                    .count();
                if electromagnet_count > 0 {
                    game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::ElectromagnetBoost {
                                player_id,
                                bonus_percent: electromagnet_count * 30,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 2 },
                            source: vec![player_id],
                        },
                        StackMode::Effect,
                    );
                }

                let recycler_count = game.players[idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c == SpecialCard::Recycler)
                    .count();
                let used = game
                    .special
                    .recycler_uses_this_hand
                    .get(&player_id)
                    .copied()
                    .unwrap_or(0);
                let player_limit = game.player_special_card_limit(idx);
                if card.is_consumable()
                    && recycler_count > used
                    && !game.players[idx].folded
                    && game.players[idx].special_cards.len() < player_limit
                {
                    let pool: Vec<SpecialCard> = ALL_SPECIAL_CARDS
                        .iter()
                        .copied()
                        .filter(|&c| c.is_consumable() && c.rarity() == card.rarity() && c != card)
                        .collect();
                    if !pool.is_empty() {
                        let picked_idx = game.ctx.rng.random_range(0..pool.len());
                        let drawn = pool[picked_idx];
                        on_event(
                            GameEvent::SpecialReceived {
                                player_id,
                                card: drawn,
                            },
                            game,
                            &mut Vec::new(),
                        );
                        let insert_idx = card_index.min(game.players[idx].special_cards.len());
                        game.players[idx].special_cards.insert(insert_idx, drawn);
                        move_events.push(MoveEvent {
                            actor_id: Some(player_id),
                            action: MoveAction::ReplaceSpecial { index: insert_idx },
                            private: true,
                        });
                        *game
                            .special
                            .recycler_uses_this_hand
                            .entry(player_id)
                            .or_insert(0) += 1;
                    }
                }
            }
            if game.ctx.rng.random_bool(0.01) {
                // should never fail so long as player_id and game are valid
                let _ = give_special_card(SpecialCard::Discard, 1, true, player_id, game, move_events);
            }
        }
        GameEvent::SpecialReceived { player_id, card } => {
            if card == SpecialCard::AnteUp {
                game.special.rounds_since_ante_up = 0;
                game.special.ante_up_drawn_this_hand = true;
            }
            if card == SpecialCard::ChipSapling {
                if let Ok(idx) = game.get_player_index(player_id) {
                    game.sync_player_sapling_payouts(idx);
                }
            }
            if card == SpecialCard::VendingMachine {
                if let Ok(idx) = game.get_player_index(player_id) {
                    game.players[idx].vending_stock = game.players[idx].vending_stock.saturating_add(1);
                }
            }
        }
    }
}

fn clear_modifier_effects(expired: Vec<Modifier>, game: &mut Game) {
    for m in expired {
        m.remove_effect(game);
    }
}

/**
 * Draws a single card from the deck for either community or player hole placement,
 * applying eligible active DrawRule modifiers and emitting GameEvent::CardDrawn.
 */
pub(crate) fn draw_deck_card(
    game: &mut Game,
    target: DrawTarget,
    reference_card: Option<ExpandedCard>,
    events: &mut Vec<MoveEvent>,
) -> ExpandedCard {
    let rules: Vec<Box<dyn Fn(&ExpandedCard) -> bool>> = game
        .special
        .modifiers
        .active
        .iter()
        .filter_map(|m| match m.effect {
            ModifierEffect::ForceDraw { rule, scope } => {
                let applies = match (target, scope) {
                    (DrawTarget::Community, _) => true,
                    (DrawTarget::Hole { .. }, DrawScope::AllDraws) => true,
                    _ => false,
                };
                if applies {
                    Some(rule.match_fn(reference_card))
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();

    let card = if let Some(index) = game.deck.iter().rposition(|c| rules.iter().all(|r| r(c))) {
        game.deck.remove(index)
    } else {
        ExpandedCard::Unmarked
    };

    on_event(GameEvent::CardDrawn { target, card }, game, events);
    card
}

#[derive(Default, Clone)]
pub(crate) struct RoundModifiers {
    pub active: Vec<Modifier>,
    pub vars: ModifierVars,
}
pub(crate) fn ante_multiplier_for_uses(uses: usize) -> f64 {
    1.0 + 0.25 * (uses as f64) * ((uses + 1) as f64)
}

impl RoundModifiers {
    pub(crate) fn recompute_vars(&mut self) {
        let mut pot_mult = 1.0;
        let mut ante_uses: usize = 0;

        for m in &self.active {
            match m.effect {
                ModifierEffect::PotMultiplier { multiplier } => {
                    pot_mult *= multiplier;
                }
                ModifierEffect::AnteMultiplier { uses, .. } => {
                    ante_uses += uses;
                }
                _ => {}
            }
        }

        self.vars.pot_multiplier = pot_mult;
        self.vars.ante_multiplier = ante_multiplier_for_uses(ante_uses);
    }

    pub(crate) fn player_turn(&mut self, player_id: usize) -> Vec<Modifier> {
        let mut expired = Vec::new();

        self.active.retain_mut(|m| {
            let retain = match m.expiry {
                ModifierExpiry::OnPlayerTurn { count, player_id: p_id } => {
                    if player_id != p_id {
                        true
                    } else if count > 1 {
                        m.expiry = ModifierExpiry::OnPlayerTurn { count: count - 1, player_id: p_id };
                        true
                    } else {
                        false
                    }
                },
                _ => true
            };

            if !retain { expired.push(m.clone()); }
            retain
        });
        self.recompute_vars();
        expired
    }

    pub(crate) fn hand_ended(&mut self) -> Vec<Modifier> {
        let mut expired = Vec::new();

        self.active.retain_mut(|m| {
            let retain = match m.expiry {
                ModifierExpiry::OnHandEnd { count } => {
                    match count {
                        2.. => { m.expiry = ModifierExpiry::OnHandEnd { count: count - 1 }; true }
                        _ => false
                    }
                },
                _ => true,
            };

            if !retain { expired.push(m.clone()) }
            retain
        });
        self.recompute_vars();
        expired
    }

    pub(crate) fn card_draw(&mut self, target: DrawTarget) -> Vec<Modifier> {
        let mut expired = Vec::new();

        self.active.retain_mut(|m| {
            let should_tick = match (m.effect, target) {
                (ModifierEffect::ForceDraw { .. }, DrawTarget::Community) => true,
                (
                    ModifierEffect::ForceDraw {
                        scope: DrawScope::AllDraws,
                        ..
                    },
                    DrawTarget::Hole { .. },
                ) => true,
                _ => false,
            };

            let retain = match m.expiry {
                ModifierExpiry::OnCardDraw { count } if should_tick => {
                    match count {
                        2.. => { m.expiry = ModifierExpiry::OnCardDraw { count: count - 1 }; true }
                        _ => false
                    }
                },
                _ => true,
            };

            if !retain { expired.push(m.clone()) }
            retain
        });
        self.recompute_vars();
        expired
    }

    pub(crate) fn round_ended(&mut self) -> Vec<Modifier> {
        let mut expired = Vec::new();

        self.active.retain_mut(|m| {
            let retain = match m.expiry {
                ModifierExpiry::OnRoundEnd { count } => {
                    match count {
                        2.. => { m.expiry = ModifierExpiry::OnRoundEnd { count: count - 1 }; true }
                        _ => false
                    }
                },
                _ => true,
            };

            if !retain { expired.push(m.clone()); }
            retain
        });
        self.recompute_vars();
        expired
    }

    pub(crate) fn game_ended(&mut self) {
        self.active.clear();
        self.recompute_vars();
    } 

    pub(crate) fn blackjack_active(&self) -> bool {
        self.active.iter().any(|m| matches!(m.effect, ModifierEffect::BlackjackScoring))
    }

    pub(crate) fn specials_blocked(&self) -> bool {
        self.active.iter().any(|m| matches!(m.effect, ModifierEffect::SpecialsBlocked))
    }

    pub(crate) fn raises_blocked(&self) -> bool {
        self.active.iter().any(|m| matches!(m.effect, ModifierEffect::RaisesBlocked))
    }

    pub(crate) fn invalidated_hands(&self) -> Vec<HandType> {
        self.active.iter().filter_map(|m| match m.effect {
            ModifierEffect::InvalidateHand(hand) => Some(hand),
            _ => None,
        }).collect()
    }

    fn combine_or_add_modifiers(&mut self, modifier: Modifier, stack_mode: StackMode) {
        if stack_mode == StackMode::Separate {
            self.active.push(modifier);
            self.recompute_vars();
            return;
        }

        for i in 0..self.active.len() {
            let effects_match = match (&self.active[i].effect, &modifier.effect, stack_mode) {
                (
                    ModifierEffect::AnteMultiplier { .. },
                    ModifierEffect::AnteMultiplier { .. },
                    StackMode::Effect,
                )
                | (
                    ModifierEffect::PotMultiplier { .. },
                    ModifierEffect::PotMultiplier { .. },
                    StackMode::Effect,
                ) => true,
                (
                    ModifierEffect::LossInsurance {
                        player_id: first_id, ..
                    },
                    ModifierEffect::LossInsurance {
                        player_id: second_id, ..
                    },
                    StackMode::Effect,
                )
                | (
                    ModifierEffect::ExtraSlot {
                        player_id: first_id, ..
                    },
                    ModifierEffect::ExtraSlot {
                        player_id: second_id, ..
                    },
                    StackMode::Effect,
                )
                | (
                    ModifierEffect::ElectromagnetBoost {
                        player_id: first_id, ..
                    },
                    ModifierEffect::ElectromagnetBoost {
                        player_id: second_id, ..
                    },
                    StackMode::Effect,
                ) => first_id == second_id,
                (
                    ModifierEffect::DraftLuckBoost { .. },
                    ModifierEffect::DraftLuckBoost { .. },
                    StackMode::Effect,
                ) => true,
                (a, b, _) => a == b,
            };

            let expiries_match = match (&self.active[i].effect, &modifier.effect) {
                (
                    ModifierEffect::ElectromagnetBoost { .. },
                    ModifierEffect::ElectromagnetBoost { .. },
                ) => self.active[i].expiry == modifier.expiry,
                _ => self.active[i].expiry.type_equal(&modifier.expiry),
            };

            if !effects_match || !expiries_match {
                continue;
            }

            match stack_mode {
                StackMode::Effect => match (&mut self.active[i].effect, &modifier.effect) {
                    (
                        ModifierEffect::AnteMultiplier {
                            multiplier: first_mult,
                            uses: first_uses,
                        },
                        ModifierEffect::AnteMultiplier {
                            uses: second_uses,
                            ..
                        },
                    ) => {
                        *first_uses += *second_uses;
                        *first_mult = ante_multiplier_for_uses(*first_uses);
                    }
                    (
                        ModifierEffect::PotMultiplier { multiplier: first_mult },
                        ModifierEffect::PotMultiplier { multiplier: second_mult },
                    ) => {
                        *first_mult *= *second_mult;
                    }
                    (
                        ModifierEffect::LossInsurance {
                            rebate_rate: first_rate, ..
                        },
                        ModifierEffect::LossInsurance {
                            rebate_rate: second_rate, ..
                        },
                    ) => {
                        *first_rate = 1.0 - (1.0 - *first_rate) * (1.0 - *second_rate);
                    }
                    (
                        ModifierEffect::ExtraSlot {
                            extra_slots: first_slots, ..
                        },
                        ModifierEffect::ExtraSlot {
                            extra_slots: second_slots, ..
                        },
                    ) => {
                        *first_slots += *second_slots;
                    }
                    (
                        ModifierEffect::ElectromagnetBoost {
                            bonus_percent: first_bonus, ..
                        },
                        ModifierEffect::ElectromagnetBoost {
                            bonus_percent: second_bonus, ..
                        },
                    )
                    | (
                        ModifierEffect::DraftLuckBoost {
                            bonus_percent: first_bonus,
                        },
                        ModifierEffect::DraftLuckBoost {
                            bonus_percent: second_bonus,
                        },
                    ) => {
                        *first_bonus += *second_bonus;
                    }
                    _ => {}
                },
                StackMode::Duration => {
                    self.active[i].expiry = match (self.active[i].expiry, modifier.expiry) {
                        (
                            ModifierExpiry::OnCardDraw { count: first_count },
                            ModifierExpiry::OnCardDraw { count: second_count },
                        ) => ModifierExpiry::OnCardDraw {
                            count: first_count + second_count,
                        },
                        (
                            ModifierExpiry::OnPlayerTurn { count: first_count, player_id: _ },
                            ModifierExpiry::OnPlayerTurn { count: second_count, player_id: p_id },
                        ) => ModifierExpiry::OnPlayerTurn {
                            count: first_count + second_count,
                            player_id: p_id,
                        },
                        (
                            ModifierExpiry::OnRoundEnd { count: first_count },
                            ModifierExpiry::OnRoundEnd { count: second_count },
                        ) => ModifierExpiry::OnRoundEnd {
                            count: first_count + second_count,
                        },
                        (
                            ModifierExpiry::OnHandEnd { count: first_count },
                            ModifierExpiry::OnHandEnd { count: second_count },
                        ) => ModifierExpiry::OnHandEnd {
                            count: first_count + second_count,
                        },
                        _ => ModifierExpiry::OnGameEnd,
                    };
                }
                StackMode::None | StackMode::Separate => {}
            }

            for source_id in modifier.source {
                if !self.active[i].source.contains(&source_id) {
                    self.active[i].source.push(source_id);
                }
            }
            self.recompute_vars();
            return;
        }

        self.active.push(modifier);
        self.recompute_vars();
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModifierVars {
    pub pot_multiplier: f64,
    pub ante_multiplier: f64,
    pub gamble_success_chance: f64,
}
impl Default for ModifierVars {
    fn default() -> Self {
        Self { 
            pot_multiplier: 1.0, 
            ante_multiplier: 1.0, 
            gamble_success_chance: 0.9,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DrawScope {
    CommunityOnly,
    AllDraws,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DrawRule {
    Heart,
    Spade,
    Diamond,
    Club,
    Face,
    High,
    Low,
    HigherThanLast,
    LowerThanLast,
    SameSuitAsLast,
    Nothing,
}
impl DrawRule {
    pub(crate) fn match_fn(&self, reference_card: Option<ExpandedCard>) -> Box<dyn Fn(&ExpandedCard) -> bool + 'static> {
        match self {
            DrawRule::Heart => Box::new(|c| c.card().suit == Suit::Hearts || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::Spade => Box::new(|c| c.card().suit == Suit::Spades || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::Diamond => Box::new(|c| c.card().suit == Suit::Diamonds || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::Club => Box::new(|c| c.card().suit == Suit::Clubs || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::Face => Box::new(|c| matches!(c.card().rank, Rank::Jack | Rank::Queen | Rank::King) || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::High => Box::new(|c| c.card().rank >= Rank::Ten || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::Low => Box::new(|c| c.card().rank <= Rank::Five || c.card().rank == Rank::Ace || matches!(c, ExpandedCard::Joker(_))),
            DrawRule::HigherThanLast => {
                let last_rank = reference_card.map_or(Rank::None, |c| c.card().rank);
                Box::new(move |c| c.card().rank >= last_rank || matches!(c, ExpandedCard::Joker(_)))
            },
            DrawRule::LowerThanLast => {
                let last_rank = reference_card.map_or(Rank::None, |c| c.card().rank);
                Box::new(move |c| c.card().rank <= last_rank || matches!(c, ExpandedCard::Joker(_)))
            },
            DrawRule::SameSuitAsLast => {
                let last_suit = reference_card.map_or(Suit::Suitless, |c| c.card().suit);
                Box::new(move |c| c.card().suit == last_suit || matches!(c, ExpandedCard::Joker(_)))
            },
            DrawRule::Nothing => Box::new(|_| false),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModifierEffect {
    PotMultiplier { multiplier: f64 },
    AnteMultiplier {
        multiplier: f64,
        #[serde(skip)]
        uses: usize,
    },
    RevealCard { target_id: usize, card_index: usize, viewer_id: usize },
    RaisesBlocked,
    SpecialsBlocked,
    BlackjackScoring,
    ForceDraw { rule: DrawRule, scope: DrawScope },
    InvalidateHand(HandType),
    LossInsurance { player_id: usize, rebate_rate: f64 },
    BetRebate {
        player_id: usize,
        rebate_rate: f64,
        accumulated_bet: i32,
        #[serde(skip)]
        street_start_bet: i32,
        #[serde(skip)]
        street_credited: i32,
        #[serde(skip)]
        hand_credited: i32,
    },
    ChipStipend { player_id: usize },
    ExtraSlot { player_id: usize, extra_slots: usize },
    HeldChipSapling { player_id: usize, chips: i32, decrease_per_hand: i32, min_chips: i32 },
    HeldIncomeBoost { player_id: usize, bonus_percent: usize },
    HeldCowboyHat { player_id: usize, chips: i32 },
    HeldFiveLeafClover { player_id: usize, bonus_percent: usize },
    HeldOverdrafter { player_id: usize, extra_options: usize },
    HeldPermanentMagnet { player_id: usize, bonus_percent: usize },
    HeldSpecialRefunder { player_id: usize, chance: f64 },
    HeldElectromagnet { player_id: usize, bonus_percent: usize, discard_bonus_percent: usize, is_active: bool },
    ElectromagnetBoost { player_id: usize, bonus_percent: usize },
    HeldScavengerArm { player_id: usize, options: usize, luck_percent: usize },
    DraftLuckBoost { bonus_percent: usize },
}
impl ModifierEffect {
    pub(crate) fn is_visible(&self, viewer_id: usize) -> bool {
        match self {
            ModifierEffect::RevealCard { target_id, card_index: _, viewer_id: v_id } => {
                *target_id == viewer_id || *v_id == viewer_id
            }
            ModifierEffect::LossInsurance { player_id, .. }
            | ModifierEffect::BetRebate { player_id, .. }
            | ModifierEffect::ChipStipend { player_id }
            | ModifierEffect::ExtraSlot { player_id, .. }
            | ModifierEffect::HeldChipSapling { player_id, .. }
            | ModifierEffect::HeldIncomeBoost { player_id, .. }
            | ModifierEffect::HeldCowboyHat { player_id, .. }
            | ModifierEffect::HeldFiveLeafClover { player_id, .. }
            | ModifierEffect::HeldOverdrafter { player_id, .. }
            | ModifierEffect::HeldPermanentMagnet { player_id, .. }
            | ModifierEffect::HeldSpecialRefunder { player_id, .. }
            | ModifierEffect::HeldElectromagnet { player_id, .. }
            | ModifierEffect::HeldScavengerArm { player_id, .. } => *player_id == viewer_id,
            ModifierEffect::ElectromagnetBoost { .. } => false,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ModifierExpiry {
    OnCardDraw { count: usize },
    OnPlayerTurn { count: usize, player_id: usize },
    OnRoundEnd { count: usize },
    OnHandEnd { count: usize },
    OnGameEnd,
    WhileHeld,
}
// modifier expiries considered equal if they are of the same type and (if relevant) target the same player
impl ModifierExpiry {
    fn type_equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OnPlayerTurn { count: _, player_id: l_player_id }, Self::OnPlayerTurn { count: _, player_id: r_player_id }) => l_player_id == r_player_id,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Modifier {
    pub(crate) effect: ModifierEffect,
    expiry: ModifierExpiry,
    source: Vec<usize>,
}
impl Modifier {
    pub(crate) fn remove_effect(&self, game: &mut Game) {
        match self.effect {
            ModifierEffect::RevealCard { target_id, card_index, viewer_id } => {
                if let Ok(idx) = game.get_player_index(target_id) {
                    let player = &mut game.players[idx];
                    if let Some(vis) = player.card_visibility.get_mut(card_index) {
                        vis.retain(|&id| id != viewer_id);
                    }
                }
            },
            _ => {},
        }
    }    
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardRole {
    Economy,
    Board,
    Hand,
    Chaos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetKind {
    None,
    SelfCard,
    CommunityCard,
    SelfOrCommunityCard,
    OpponentCard,
    OpponentPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardPool {
    Standard,
    WinnerDraft,
    SpecialBurst,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackMode {
    None,
    Duration,
    Effect,
    Separate,
}

pub(crate) struct UseContext<'a> {
    pub player_id: usize,
    pub player_idx: usize,
    pub self_idx: usize,
    pub target_id: usize,
    pub card_index: usize,
    pub stack_mode: StackMode,
    pub game: &'a mut Game,
    pub events: &'a mut Vec<MoveEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpecialCardKind {
    Consumable,
    Held,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SpecialCardRarity {
    Common,
    Uncommon,
    Rare,
    Legendary,
}
impl SpecialCardRarity {
    pub(crate) fn photocopier_copy_chance(self) -> f64 {
        match self {
            SpecialCardRarity::Common => 1.0,
            SpecialCardRarity::Uncommon => 0.8,
            SpecialCardRarity::Rare => 0.5,
            SpecialCardRarity::Legendary => 0.2,
        }
    }
}

#[derive(Clone)]
pub(crate) struct CardDef {
    pub kind: SpecialCardKind,
    pub rarity: SpecialCardRarity,
    pub id: &'static str,
    pub roles: Vec<CardRole>,
    pub target: TargetKind,
    pub stack_mode: StackMode,
    pub pools: Vec<CardPool>,
    pub base_weight: f64,
    pub on_use: fn(UseContext<'_>) -> Result<(), GameError>,
}

pub(crate) const END_LUCK_MULTIPLIER: f64 = 2.0;
pub(crate) const LUCK_DAMPING: f64 = 0.15;
pub(crate) const EARLY_RARITY_PROBABILITIES: [f64; 4] = [0.60, 0.30, 0.09, 0.01];
pub(crate) const LATE_RARITY_PROBABILITIES: [f64; 4] = [0.30, 0.46, 0.20, 0.04];
pub(crate) const HELD_SPECIAL_CHANCE: f64 = 0.40;
pub(crate) const COMEBACK_LUCK_BONUS: f64 = 0.30;
pub(crate) const WEALTH_ECONOMY_MAX_FACTOR: f64 = 2.0;
pub(crate) const DRAFT_POT_MULT_MIN: f64 = 0.75;
pub(crate) const DRAFT_POT_MULT_MAX: f64 = 1.50;

pub(crate) fn compress_luck(luck: f64) -> f64 {
    let clamped = luck.max(0.05);
    if clamped <= 1.0 || LUCK_DAMPING <= 0.0 {
        clamped
    } else {
        1.0 + (1.0 + LUCK_DAMPING * (clamped - 1.0)).ln() / LUCK_DAMPING
    }
}

pub(crate) fn rarity_probabilities(luck: f64) -> [f64; 4] {
    let eff_luck = compress_luck(luck);
    let eff_late = compress_luck(END_LUCK_MULTIPLIER);
    let denom = eff_late.ln();
    let early_base = EARLY_RARITY_PROBABILITIES[0];
    let late_base = LATE_RARITY_PROBABILITIES[0];

    let mut weights = [0.0f64; 4];
    for r in 0..4 {
        let exponent = if denom.abs() < 1e-12 || r == 0 {
            0.0
        } else {
            ((LATE_RARITY_PROBABILITIES[r] / EARLY_RARITY_PROBABILITIES[r]) * (early_base / late_base)).ln() / denom
        };
        weights[r] = EARLY_RARITY_PROBABILITIES[r] * eff_luck.powf(exponent);
    }

    let sum: f64 = weights.iter().sum();
    if sum > 0.0 {
        for w in &mut weights {
            *w /= sum;
        }
        weights
    } else {
        EARLY_RARITY_PROBABILITIES
    }
}

fn ante_up_pity_chance(rounds_since_ante_up: u32, active_players: usize) -> f64 {
    if rounds_since_ante_up == 0 {
        return 0.0;
    }
    if rounds_since_ante_up >= ANTE_UP_PITY_MAX_ROUNDS {
        return 1.0;
    }
    let ratio = (rounds_since_ante_up as f64) / (ANTE_UP_PITY_MAX_ROUNDS as f64);
    let player_scale = ((active_players.max(1) as f64) * 0.5).max(1.0);
    ((ratio * ratio) / player_scale).clamp(0.0, 1.0)
}

fn rarity_index(rarity: SpecialCardRarity) -> usize {
    match rarity {
        SpecialCardRarity::Common => 0,
        SpecialCardRarity::Uncommon => 1,
        SpecialCardRarity::Rare => 2,
        SpecialCardRarity::Legendary => 3,
    }
}

fn roll_card_from_pool(
    pool: CardPool,
    luck: f64,
    allow_held: bool,
    held_weight_mult: f64,
    economy_mult: f64,
    excluded: &[SpecialCard],
    rng: &mut impl RngExt,
) -> Option<SpecialCard> {
    let eligible: Vec<SpecialCard> = ALL_SPECIAL_CARDS
        .iter()
        .copied()
        .filter(|card| card.in_pool(pool) && !excluded.contains(card) && (allow_held || !card.is_held()))
        .collect();
    if eligible.is_empty() {
        return None;
    }

    let rarity_probs = rarity_probabilities(luck);
    let mut rarity_choices: Vec<(SpecialCardRarity, f64)> = Vec::new();
    for rarity in [
        SpecialCardRarity::Common,
        SpecialCardRarity::Uncommon,
        SpecialCardRarity::Rare,
        SpecialCardRarity::Legendary,
    ] {
        if eligible.iter().any(|c| c.rarity() == rarity) {
            rarity_choices.push((rarity, rarity_probs[rarity_index(rarity)]));
        }
    }

    let chosen_rarity = pick_weighted_index(&rarity_choices, rng).map(|idx| rarity_choices[idx].0)?;
    let in_rarity: Vec<SpecialCard> = eligible
        .into_iter()
        .filter(|c| c.rarity() == chosen_rarity)
        .collect();

    let (held_cards, consumable_cards): (Vec<SpecialCard>, Vec<SpecialCard>) =
        in_rarity.into_iter().partition(|c| c.is_held());

    let bucket = if allow_held && !held_cards.is_empty() && !consumable_cards.is_empty() {
        let held_odds = HELD_SPECIAL_CHANCE * held_weight_mult.max(0.0);
        let p_held = held_odds / (held_odds + (1.0 - HELD_SPECIAL_CHANCE));
        if rng.random_bool(p_held.clamp(0.0, 1.0)) {
            held_cards
        } else {
            consumable_cards
        }
    } else if !consumable_cards.is_empty() {
        consumable_cards
    } else {
        held_cards
    };

    let weighted_bucket: Vec<(SpecialCard, f64)> = bucket
        .into_iter()
        .map(|card| {
            let role_mult = if card.is_consumable() && card.has_role(CardRole::Economy) {
                economy_mult
            } else {
                1.0
            };
            (card, card.base_weight() * role_mult)
        })
        .collect();

    pick_weighted_index(&weighted_bucket, rng).map(|idx| weighted_bucket[idx].0)
}

fn add_force_draw(ctx: UseContext<'_>, rule: DrawRule) -> Result<(), GameError> {
    ctx.game.special.modifiers.combine_or_add_modifiers(
        Modifier {
            effect: ModifierEffect::ForceDraw {
                rule,
                scope: DrawScope::AllDraws,
            },
            expiry: ModifierExpiry::OnCardDraw { count: 1 },
            source: vec![ctx.player_id],
        },
        ctx.stack_mode,
    );
    Ok(())
}

fn add_invalidate_hand(ctx: UseContext<'_>, hand_type: HandType) -> Result<(), GameError> {
    ctx.game.special.modifiers.combine_or_add_modifiers(
        Modifier {
            effect: ModifierEffect::InvalidateHand(hand_type),
            expiry: ModifierExpiry::OnHandEnd { count: 1 },
            source: vec![ctx.player_id],
        },
        ctx.stack_mode,
    );
    Ok(())
}

fn clear_hole_card_reveals(game: &mut Game, player_id: usize, card_index: usize) {
    if let Ok(player_idx) = game.get_player_index(player_id) {
        if let Some(vis) = game.players[player_idx].card_visibility.get_mut(card_index) {
            vis.clear();
        }
    }
    game.special.modifiers.active.retain(|m| {
        !matches!(
            m.effect,
            ModifierEffect::RevealCard { target_id, card_index: idx, .. }
            if target_id == player_id && idx == card_index
        )
    });
}

fn pick_weighted_index<T>(items: &[(T, f64)], rng: &mut impl RngExt) -> Option<usize> {
    let total_weight: f64 = items.iter().map(|(_, w)| *w).filter(|w| *w > 0.0).sum();
    if total_weight <= 0.0 {
        return None;
    }

    let mut roll = rng.random_range(0.0..total_weight);
    let mut last_positive = None;
    for (idx, (_, weight)) in items.iter().enumerate() {
        if *weight <= 0.0 {
            continue;
        }
        last_positive = Some(idx);
        if roll < *weight {
            return Some(idx);
        }
        roll -= *weight;
    }
    last_positive
}

#[derive(Debug, Clone)]
pub(crate) struct WinnerDraft {
    pub(crate) player_id: usize,
    pub(crate) options: Vec<SpecialCard>,
    pub(crate) bypass_limit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SpecialCard {
    // unique special cards - have distinct effects
    ReplaceCardSelf, // replaces own card with index with one from deck
    DrawCardSelf, // add new own card, but card is visible to all players
    ReplaceCardCommunity, // replaces last drawn community card with new card
    RemoveCardCommunity, // remove last drawn community card without replacement
    DrawCardCommunity, // add new community card
    RevealCard, // reveals random card from selected opponent
    WithdrawBet, // fold, taking bet back
    AnteUp, // increases blind size for the remainder of the game
    PotMult, // multiplies the current size of the pot
    RaiseBlock, // prevents raising until the next user turn
    SpecialBlock, // prevents special cards from being played until next user turn
    ChipBoost, // gain some chips
    ChipGamble, // chance to gain a significant number of chips or lose all chips
    Blackjack, // changes game eval to blackjack for 1 round - closest hand cards to 21 wins
    // forces the next drawn community or owner hole card to have one of the following qualities
    DrawHeart,
    DrawSpade,
    DrawDiamond,
    DrawClub,
    DrawFace, // king/queen/jack
    DrawHigh, // 10/j/q/k/a
    DrawLow, // 2/3/4/5
    DrawHigherThanLast,
    DrawLowerThanLast,
    DrawSameSuitAsLast,
    // invalidates any of the following hand types for the duration of the round:
    // temporarily removes them from handfns in gamecontext
    InvalidateFlush,
    InvalidateStraight,
    InvalidateThreeOfAKind,
    InvalidateTwoPair,
    InvalidateFullHouse,
    Special, // grants a few special cards to the user. not obtainable through normal draws
    Discard, // prevents any more community cards from being drawn this round
    HandSwap, // swap hands with a given opponent. fails (but still consumes the card) if their hand is better
    Joker, // convert selected community card into a joker
    SpecialSpread, // give 3 special cards to the user and 1 to every other active player (bypassing special limits)
    RankBoost, // increments selected hole card rank by 1. wraps aces
    SuitMatch, // sets selected hole card suit to match another random card in hand
    RedrawHand, // discards and redraws all hole cards
    LossInsurance, // refunds 40% of lost chips this hand if used before round loss
    BetRebate, // tracks player's called chips for 3 hands and returns 20%
    ChipStipend, // pays 1x effective blind at the end of each hand for 4 hands
    Draw, // deals 3 revealed hole cards to user, 1 revealed to opponents, 1 community card
    ExtraSlot, // permanently increases user special card capacity by 1
    ChipSapling, // pays 1.6x blind cost and decays by 0.2x per hand down to 0.2x
    IncomeBoost, // +5% to all chip gains
    CowboyHat, // grants 1.5x blind cost when reaching showdown
    Photocopier, // at hand start, picks a random consumable special card to copy with rarity-based chance
    FiveLeafClover, // +25% luck
    Overdrafter, // +2 winner draft choices
    PermanentMagnet, // +75% chance to find held special cards
    SpecialRefunder, // 15% chance to return a used special card
    Electromagnet, // +10% luck; +30% luck until end of next round when a special card is discarded
    Recycler, // once per round, discarding a consumable special card grants a new random consumable of the same rarity
    ScavengerArm, // grants a reduced-luck draft when losing a contested showdown
    VendingMachine, // stocks 1 (+1 per copy) special card per round. allows players to pay 0.5x blind to draw 1 card without consuming
    OmniscientEye, // reveals all hole cards to everyone
    DraftStar, // adds 10x blind cost to pot and boosts draft luck by +100% this hand. cant be used outside preflop
    CardMimic, // gives a copy of the last played consumable special card this game
}
impl fmt::Display for SpecialCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.def().id)
    }
}

pub(crate) const ALL_SPECIAL_CARDS: [SpecialCard; 57] = [
    SpecialCard::ReplaceCardSelf,
    SpecialCard::DrawCardSelf,
    SpecialCard::ReplaceCardCommunity,
    SpecialCard::RemoveCardCommunity,
    SpecialCard::DrawCardCommunity,
    SpecialCard::RevealCard,
    SpecialCard::WithdrawBet,
    SpecialCard::AnteUp,
    SpecialCard::PotMult,
    SpecialCard::RaiseBlock,
    SpecialCard::SpecialBlock,
    SpecialCard::ChipBoost,
    SpecialCard::ChipGamble,
    SpecialCard::Blackjack,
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
    SpecialCard::InvalidateFlush,
    SpecialCard::InvalidateStraight,
    SpecialCard::InvalidateThreeOfAKind,
    SpecialCard::InvalidateTwoPair,
    SpecialCard::InvalidateFullHouse,
    SpecialCard::Special,
    SpecialCard::Discard,
    SpecialCard::HandSwap,
    SpecialCard::Joker,
    SpecialCard::SpecialSpread,
    SpecialCard::RankBoost,
    SpecialCard::SuitMatch,
    SpecialCard::RedrawHand,
    SpecialCard::LossInsurance,
    SpecialCard::BetRebate,
    SpecialCard::ChipStipend,
    SpecialCard::Draw,
    SpecialCard::ExtraSlot,
    SpecialCard::ChipSapling,
    SpecialCard::IncomeBoost,
    SpecialCard::CowboyHat,
    SpecialCard::Photocopier,
    SpecialCard::FiveLeafClover,
    SpecialCard::Overdrafter,
    SpecialCard::PermanentMagnet,
    SpecialCard::SpecialRefunder,
    SpecialCard::Electromagnet,
    SpecialCard::Recycler,
    SpecialCard::ScavengerArm,
    SpecialCard::VendingMachine,
    SpecialCard::OmniscientEye,
    SpecialCard::DraftStar,
    SpecialCard::CardMimic,
];

impl SpecialCard {
    pub(crate) fn def(self) -> CardDef {
        match self {
            SpecialCard::ReplaceCardSelf => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "replace_card_self",
                roles: vec![CardRole::Hand],
                target: TargetKind::SelfCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let reference_card = ctx.game.players[ctx.player_idx]
                        .cards
                        .get(ctx.card_index)
                        .copied()
                        .or_else(|| ctx.game.community.last().copied());
                    let card = draw_deck_card(
                        ctx.game,
                        DrawTarget::Hole {
                            player_id: ctx.player_id,
                        },
                        reference_card,
                        ctx.events,
                    );
                    ctx.game.replace_hole_card(ctx.player_id, ctx.card_index, card, ctx.events)?;
                    clear_hole_card_reveals(ctx.game, ctx.player_id, ctx.card_index);
                    Ok(())
                },
            },
            SpecialCard::DrawCardSelf => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_card_self",
                roles: vec![CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.deal_hole_card(ctx.player_id, ctx.events);
                    let drawn_index = ctx.game.players[ctx.player_idx].cards.len() - 1;
                    let all_player_ids = ctx.game.players.iter().map(|p| p.id).collect::<Vec<usize>>();
                    ctx.game.players[ctx.player_idx].card_visibility[drawn_index] = all_player_ids;
                    Ok(())
                },
            },
            SpecialCard::ReplaceCardCommunity => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "replace_card_community",
                roles: vec![CardRole::Board],
                target: TargetKind::CommunityCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let reference_card = ctx.game.community.last().copied();
                    let card = draw_deck_card(ctx.game, DrawTarget::Community, reference_card, ctx.events);
                    ctx.game.replace_community_card(ctx.card_index, card, ctx.events)
                },
            },
            SpecialCard::RemoveCardCommunity => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "remove_card_community",
                roles: vec![CardRole::Board],
                target: TargetKind::CommunityCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| ctx.game.remove_community_card(ctx.card_index, ctx.events),
            },
            SpecialCard::DrawCardCommunity => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_card_community",
                roles: vec![CardRole::Board],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.deal_community_cards(1, ctx.events);
                    Ok(())
                },
            },
            SpecialCard::RevealCard => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "reveal_card",
                roles: vec![CardRole::Hand],
                target: TargetKind::OpponentCard,
                stack_mode: StackMode::Separate,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let t_idx = ctx.game.get_player_index(ctx.target_id).unwrap_or(0);
                    let t_p = &mut ctx.game.players[t_idx];
                    if t_p.card_visibility[ctx.card_index].contains(&ctx.player_id) {
                        return Err(GameError::CardAlreadyVisible);
                    }
                    t_p.card_visibility[ctx.card_index].push(ctx.player_id);
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::RevealCard {
                                target_id: ctx.target_id,
                                card_index: ctx.card_index,
                                viewer_id: ctx.player_id,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::RevealCard {
                            target_id: ctx.target_id,
                            card_index: ctx.card_index,
                        },
                        private: true,
                    });
                    Ok(())
                },
            },
            SpecialCard::WithdrawBet => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "withdraw_bet",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let refund = withdraw_bet(ctx.player_id, ctx.player_idx, ctx.game, ctx.events);
                    ctx.game.players[ctx.player_idx].chips += refund;
                    ctx.game.force_fold_player(ctx.player_idx, ctx.events);
                    Ok(())
                },
            },
            SpecialCard::AnteUp => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "ante_up",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::Effect,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::AnteMultiplier {
                                multiplier: ante_multiplier_for_uses(1),
                                uses: 1,
                            },
                            expiry: ModifierExpiry::OnGameEnd,
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    ctx.game.special.modifiers.recompute_vars();
                    give_special_card(SpecialCard::ChipBoost, 1, true, ctx.player_id, ctx.game, ctx.events)
                },
            },
            SpecialCard::PotMult => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "pot_mult",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::Effect,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let pot_mult = 1.5;
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::PotMultiplier { multiplier: pot_mult },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    ctx.game.special.modifiers.recompute_vars();
                    Ok(())
                },
            },
            SpecialCard::RaiseBlock => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "raise_block",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::RaisesBlocked,
                            expiry: ModifierExpiry::OnPlayerTurn {
                                count: 1,
                                player_id: ctx.player_id,
                            },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::SpecialBlock => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "special_block",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::SpecialsBlocked,
                            expiry: ModifierExpiry::OnPlayerTurn {
                                count: 1,
                                player_id: ctx.player_id,
                            },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::ChipBoost => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_boost",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let base_gain = (ctx.game.ctx.blind_size as f64 * ctx.game.special.ante_multiplier() * 2.5) as i32;
                    let gain = ctx.game.apply_income_boost(ctx.player_idx, base_gain);
                    if gain > 0 {
                        ctx.game.players[ctx.player_idx].chips += gain;
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::GainChips {
                                amount: gain,
                                after_showdown: false,
                            },
                            private: false,
                        });
                    }
                    Ok(())
                },
            },
            SpecialCard::ChipGamble => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_gamble",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    if ctx.game.ctx.rng.random_bool(ctx.game.special.gamble_success_chance()) {
                        let base_gain = (ctx.game.ctx.blind_size as f64 * ctx.game.special.ante_multiplier() * 7.5) as i32;
                        let gain = ctx.game.apply_income_boost(ctx.player_idx, base_gain);
                        if gain > 0 {
                            ctx.game.players[ctx.player_idx].chips += gain;
                            ctx.events.push(MoveEvent {
                                actor_id: Some(ctx.player_id),
                                action: MoveAction::GainChips {
                                    amount: gain,
                                    after_showdown: false,
                                },
                                private: false,
                            });
                        }
                        ctx.game.special.modifiers.vars.gamble_success_chance *= 0.9;
                    } else {
                        withdraw_bet(ctx.player_id, ctx.player_idx, ctx.game, ctx.events);
                        let lost = {
                            let player = &mut ctx.game.players[ctx.player_idx];
                            let before = player.chips;
                            player.chips = (player.chips as f64 * 0.5).round() as i32;
                            before - player.chips
                        };
                        if lost > 0 {
                            ctx.events.push(MoveEvent {
                                actor_id: Some(ctx.player_id),
                                action: MoveAction::LoseChips {
                                    amount: lost,
                                    target_slot: None,
                                },
                                private: false,
                            });
                        }
                        ctx.game.force_fold_player(ctx.player_idx, ctx.events);
                    }
                    Ok(())
                },
            },
            SpecialCard::Blackjack => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "blackjack",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    // toggles hand eval function to blackjack
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::BlackjackScoring,
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    // gives all players a draw card and allows them to take another turn
                    give_special_card_to_all(SpecialCard::DrawCardSelf, 1, true, ctx.game, ctx.events)?;
                    ctx.game.players.iter_mut().for_each(|p| p.turn_ended = false);
                    Ok(())
                },
            },
            SpecialCard::DrawHeart => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_heart",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Heart),
            },
            SpecialCard::DrawSpade => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_spade",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Spade),
            },
            SpecialCard::DrawDiamond => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_diamond",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Diamond),
            },
            SpecialCard::DrawClub => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_club",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Club),
            },
            SpecialCard::DrawFace => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_face",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Face),
            },
            SpecialCard::DrawHigh => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_high",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::High),
            },
            SpecialCard::DrawLow => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "draw_low",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Low),
            },
            SpecialCard::DrawHigherThanLast => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_higher_than_last",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::HigherThanLast),
            },
            SpecialCard::DrawLowerThanLast => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_lower_than_last",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::LowerThanLast),
            },
            SpecialCard::DrawSameSuitAsLast => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_same_suit_as_last",
                roles: vec![CardRole::Board, CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::SameSuitAsLast),
            },
            SpecialCard::InvalidateFlush => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "invalidate_flush",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::Flush),
            },
            SpecialCard::InvalidateStraight => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "invalidate_straight",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::Straight),
            },
            SpecialCard::InvalidateThreeOfAKind => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "invalidate_three_of_a_kind",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::ThreeOfAKind),
            },
            SpecialCard::InvalidateTwoPair => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "invalidate_two_pair",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::TwoPair),
            },
            SpecialCard::InvalidateFullHouse => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Common,
                id: "invalidate_full_house",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::FullHouse),
            },
            SpecialCard::Special => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "special",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![],
                base_weight: 1.0,
                on_use: |ctx| {
                    let count = 5;
                    let pool: Vec<(SpecialCard, f64)> = ALL_SPECIAL_CARDS
                        .iter()
                        .copied()
                        .filter(|card| card.in_pool(CardPool::SpecialBurst))
                        .map(|card| (card, 1.0))
                        .collect();

                    if !pool.is_empty() {
                        for _ in 0..count {
                            if let Some(idx) = pick_weighted_index(&pool, &mut ctx.game.ctx.rng) {
                                let next_card = pool[idx].0;
                                give_special_card(next_card, 1, true, ctx.player_id, ctx.game, ctx.events)?;
                            }
                        }
                    }
                    Ok(())
                },
            },
            SpecialCard::Discard => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "discard",
                roles: vec![CardRole::Chaos, CardRole::Board],
                target: TargetKind::None,
                stack_mode: StackMode::Duration,
                pools: vec![],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::ForceDraw {
                                rule: DrawRule::Nothing,
                                scope: DrawScope::CommunityOnly,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::HandSwap => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "hand_swap",
                roles: vec![CardRole::Hand],
                target: TargetKind::OpponentPlayer,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let t_idx = ctx.game.get_player_index(ctx.target_id).unwrap_or(0);
                    let target = &ctx.game.players[t_idx];
                    let invalidated = ctx.game.special.invalidated_hands();
                    let target_cards: Vec<ExpandedCard> = [&ctx.game.community[..], &target.cards[..]].concat();
                    let target_hand = Hand::new(&target_cards, &ctx.game.ctx.hand_fns, &invalidated, ctx.game.ctx.hand_size);

                    let player = &ctx.game.players[ctx.player_idx];
                    let player_cards: Vec<ExpandedCard> = [&ctx.game.community[..], &player.cards[..]].concat();
                    let player_hand = Hand::new(&player_cards, &ctx.game.ctx.hand_fns, &invalidated, ctx.game.ctx.hand_size);

                    if player_hand > target_hand {
                        let temp_cards = player.cards.clone();
                        let temp_vis = player.card_visibility.clone();
                        ctx.game.players[ctx.player_idx].cards = ctx.game.players[t_idx].cards.clone();
                        ctx.game.players[ctx.player_idx].card_visibility = ctx.game.players[t_idx].card_visibility.clone();
                        ctx.game.players[t_idx].cards = temp_cards;
                        ctx.game.players[t_idx].card_visibility = temp_vis;

                        for vis in &mut ctx.game.players[ctx.player_idx].card_visibility {
                            vis.retain(|&id| id != ctx.player_id);
                        }
                        for vis in &mut ctx.game.players[t_idx].card_visibility {
                            vis.retain(|&id| id != ctx.target_id);
                        }

                        for m in &mut ctx.game.special.modifiers.active {
                            if let ModifierEffect::RevealCard { target_id, .. } = &mut m.effect {
                                if *target_id == ctx.player_id {
                                    *target_id = ctx.target_id;
                                } else if *target_id == ctx.target_id {
                                    *target_id = ctx.player_id;
                                }
                            }
                        }
                        ctx.game.special.modifiers.active.retain(|m| {
                            !matches!(
                                m.effect,
                                ModifierEffect::RevealCard { target_id, viewer_id, .. } if target_id == viewer_id
                            )
                        });

                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::SwapHands { target_id: ctx.target_id },
                            private: false,
                        });

                        Ok(())
                    } else {
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::HandSwapFailed,
                            private: true,
                        });
                        Ok(())
                    }
                },
            },
            SpecialCard::Joker => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "joker",
                roles: vec![CardRole::Board],
                target: TargetKind::CommunityCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.replace_community_card(ctx.card_index, ExpandedCard::get_joker(), ctx.events)
                },
            },
            SpecialCard::SpecialSpread => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Rare,
                id: "special_spread",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |ctx| {
                    let len = ctx.game.players.len();
                    for offset in 0..len {
                        let p_index = (ctx.game.dealer_index + 1 + offset) % len;
                        if ctx.game.players[p_index].folded || ctx.game.player_special_card_limit(p_index) == 0 {
                            continue;
                        }
                        let p_id = ctx.game.players[p_index].id;
                        let count = if p_id == ctx.player_id { 3 } else { 1 };
                        let drawn_cards = SpecialCard::draw_special_cards(count, p_id, ctx.game);
                        let dealt_count = drawn_cards.len();
                        if dealt_count > 0 {
                            ctx.game.players[p_index].special_cards.extend(drawn_cards);
                            ctx.events.push(MoveEvent {
                                actor_id: Some(p_id),
                                action: MoveAction::DealSpecial {
                                    count: dealt_count,
                                    source_slot: None,
                                },
                                private: false,
                            });
                        }
                    }
                    Ok(())
                },
            },
            SpecialCard::RankBoost => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "rank_boost",
                roles: vec![CardRole::Hand, CardRole::Board],
                target: TargetKind::SelfOrCommunityCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let is_self_target = ctx.target_id == ctx.player_id;
                    let target_card = if is_self_target {
                        ctx.game.players[ctx.player_idx]
                            .cards
                            .get_mut(ctx.card_index)
                    } else {
                        ctx.game.community.get_mut(ctx.card_index)
                    }
                    .ok_or(GameError::CardIndexInvalid)?;
                    match target_card {
                        ExpandedCard::PlayingCard(card) => {
                            card.rank = match card.rank {
                                Rank::None => Rank::Ace,
                                Rank::Ace => Rank::Two,
                                rank => Rank::from((rank as u8) + 1),
                            };
                        }
                        ExpandedCard::Unmarked => {
                            *target_card = ExpandedCard::PlayingCard(Card {
                                rank: Rank::Ace,
                                suit: Suit::Suitless,
                            });
                        }
                        ExpandedCard::Joker(_) => return Err(GameError::InvalidAction),
                    }
                    if is_self_target {
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::ReplaceHole { index: ctx.card_index },
                            private: false,
                        });
                    } else {
                        ctx.events.push(MoveEvent {
                            actor_id: None,
                            action: MoveAction::ReplaceCommunity { index: ctx.card_index },
                            private: false,
                        });
                    }
                    Ok(())
                },
            },
            SpecialCard::SuitMatch => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "suit_match",
                roles: vec![CardRole::Hand],
                target: TargetKind::SelfCard,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let cards = &ctx.game.players[ctx.player_idx].cards;
                    if ctx.card_index >= cards.len() {
                        return Err(GameError::CardIndexInvalid);
                    }
                    if !matches!(cards[ctx.card_index], ExpandedCard::PlayingCard(_)) {
                        return Err(GameError::InvalidAction);
                    }
                    let other_suits: Vec<Suit> = cards
                        .iter()
                        .enumerate()
                        .filter_map(|(i, c)| {
                            if i != ctx.card_index {
                                if let ExpandedCard::PlayingCard(card) = c {
                                    if card.suit != Suit::Suitless {
                                        return Some(card.suit);
                                    }
                                }
                            }
                            None
                        })
                        .collect();
                    if other_suits.is_empty() {
                        return Err(GameError::InvalidAction);
                    }
                    let chosen_suit = other_suits[ctx.game.ctx.rng.random_range(0..other_suits.len())];
                    if let ExpandedCard::PlayingCard(card) = &mut ctx.game.players[ctx.player_idx].cards[ctx.card_index]
                    {
                        card.suit = chosen_suit;
                    }
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::ReplaceHole { index: ctx.card_index },
                        private: false,
                    });
                    Ok(())
                },
            },
            SpecialCard::RedrawHand => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "redraw_hand",
                roles: vec![CardRole::Hand],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let card_count = ctx.game.players[ctx.player_idx].cards.len();
                    for card_index in 0..card_count {
                        let reference_card = ctx.game.players[ctx.player_idx]
                            .cards
                            .get(card_index)
                            .copied()
                            .or_else(|| ctx.game.community.last().copied());
                        let new_card = draw_deck_card(
                            ctx.game,
                            DrawTarget::Hole {
                                player_id: ctx.player_id,
                            },
                            reference_card,
                            ctx.events,
                        );
                        ctx.game.replace_hole_card(ctx.player_id, card_index, new_card, ctx.events)?;
                        clear_hole_card_reveals(ctx.game, ctx.player_id, card_index);
                    }
                    Ok(())
                },
            },
            SpecialCard::LossInsurance => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "loss_insurance",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::Effect,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::LossInsurance {
                                player_id: ctx.player_id,
                                rebate_rate: 0.40,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::BetRebate => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "bet_rebate",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::Separate,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::BetRebate {
                                player_id: ctx.player_id,
                                rebate_rate: 0.20,
                                accumulated_bet: 0,
                                street_start_bet: ctx.game.players[ctx.player_idx].round_bet,
                                street_credited: 0,
                                hand_credited: 0,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 3 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::ChipStipend => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_stipend",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::Separate,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::ChipStipend {
                                player_id: ctx.player_id,
                            },
                            expiry: ModifierExpiry::OnHandEnd { count: 4 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::Draw => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "draw",
                roles: vec![CardRole::Chaos, CardRole::Hand, CardRole::Board],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![],
                base_weight: 1.0,
                on_use: |ctx| {
                    let all_player_ids: Vec<usize> = ctx.game.players.iter().map(|p| p.id).collect();
                    for _ in 0..3 {
                        ctx.game.deal_hole_card(ctx.player_id, ctx.events);
                        let p_idx = ctx.game.get_player_index(ctx.player_id)?;
                        let drawn_index = ctx.game.players[p_idx].cards.len() - 1;
                        ctx.game.players[p_idx].card_visibility[drawn_index] = all_player_ids.clone();
                    }

                    let other_player_ids: Vec<usize> = ctx
                        .game
                        .players
                        .iter()
                        .filter(|p| p.id != ctx.player_id && !p.folded)
                        .map(|p| p.id)
                        .collect();
                    for target_id in other_player_ids {
                        ctx.game.deal_hole_card(target_id, ctx.events);
                        let t_idx = ctx.game.get_player_index(target_id)?;
                        let drawn_index = ctx.game.players[t_idx].cards.len() - 1;
                        ctx.game.players[t_idx].card_visibility[drawn_index] = all_player_ids.clone();
                    }

                    ctx.game.deal_community_cards(1, ctx.events);
                    Ok(())
                },
            },
            SpecialCard::ExtraSlot => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "extra_slot",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Effect,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    ctx.game.players[ctx.player_idx].extra_special_capacity += 1;
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::ExtraSlot {
                                player_id: ctx.player_id,
                                extra_slots: 1,
                            },
                            expiry: ModifierExpiry::OnGameEnd,
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::ChipSapling => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_sapling",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::IncomeBoost => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Uncommon,
                id: "income_boost",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::CowboyHat => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Rare,
                id: "cowboy_hat",
                roles: vec![CardRole::Economy],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::Photocopier => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Legendary,
                id: "photocopier",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::FiveLeafClover => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Uncommon,
                id: "five_leaf_clover",
                roles: vec![CardRole::Economy, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::Overdrafter => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Rare,
                id: "overdrafter",
                roles: vec![CardRole::Economy, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::PermanentMagnet => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Rare,
                id: "permanent_magnet",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::SpecialRefunder => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Uncommon,
                id: "special_refunder",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::Electromagnet => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Rare,
                id: "electromagnet",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::Recycler => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Legendary,
                id: "recycler",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::ScavengerArm => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Rare,
                id: "scavenger_arm",
                roles: vec![CardRole::Economy, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |_| Err(GameError::HeldCardNotUsable),
            },
            SpecialCard::VendingMachine => CardDef {
                kind: SpecialCardKind::Held,
                rarity: SpecialCardRarity::Legendary,
                id: "vending_machine",
                roles: vec![CardRole::Economy, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::WinnerDraft],
                base_weight: 1.0,
                on_use: |ctx| {
                    if ctx.game.players[ctx.player_idx].vending_stock == 0 {
                        return Err(GameError::VendingOutOfStock);
                    }
                    let cost = ctx.game.vending_machine_cost();
                    if ctx.game.players[ctx.player_idx].chips < cost {
                        return Err(GameError::NotEnoughChips);
                    }
                    let limit = ctx.game.player_special_card_limit(ctx.player_idx);
                    if ctx.game.players[ctx.player_idx].special_cards.len() >= limit {
                        return Err(GameError::SpecialCardsFull);
                    }
                    ctx.game.players[ctx.player_idx].chips -= cost;
                    ctx.game.players[ctx.player_idx].vending_stock -= 1;
                    if cost > 0 {
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::LoseChips {
                                amount: cost,
                                target_slot: Some(ctx.self_idx),
                            },
                            private: false,
                        });
                    }
                    let drawn = SpecialCard::draw_special_cards(1, ctx.player_id, ctx.game);
                    let dealt_count = drawn.len();
                    if dealt_count > 0 {
                        ctx.game.players[ctx.player_idx].special_cards.extend(drawn);
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::DealSpecial {
                                count: dealt_count,
                                source_slot: Some(ctx.self_idx),
                            },
                            private: false,
                        });
                    }
                    Ok(())
                },
            },
            SpecialCard::OmniscientEye => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "omniscient_eye",
                roles: vec![CardRole::Hand, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let all_player_ids: Vec<usize> = ctx.game.players.iter().map(|p| p.id).collect();
                    for p in &mut ctx.game.players {
                        if p.folded {
                            continue;
                        }
                        let target_id = p.id;
                        for (card_index, vis) in p.card_visibility.iter_mut().enumerate() {
                            *vis = all_player_ids.clone();
                            ctx.events.push(MoveEvent {
                                actor_id: Some(ctx.player_id),
                                action: MoveAction::RevealCard {
                                    target_id,
                                    card_index,
                                },
                                private: false,
                            });
                        }
                    }
                    Ok(())
                },
            },
            SpecialCard::DraftStar => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "draft_star",
                roles: vec![CardRole::Economy, CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::Effect,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    if ctx.game.round != crate::Round::Preflop {
                        return Err(GameError::PreflopOnly);
                    }
                    let bonus = ctx.game.draft_star_pot_bonus();
                    ctx.game.add_pot_bonus(bonus);
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::DraftLuckBoost { bonus_percent: 100 },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
            },
            SpecialCard::CardMimic => CardDef {
                kind: SpecialCardKind::Consumable,
                rarity: SpecialCardRarity::Legendary,
                id: "card_mimic",
                roles: vec![CardRole::Chaos],
                target: TargetKind::None,
                stack_mode: StackMode::None,
                pools: vec![CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                base_weight: 1.0,
                on_use: |ctx| {
                    let Some(copied) = ctx.game.special.last_played_consumable else {
                        return Err(GameError::NoCardToMimic);
                    };
                    ctx.game.players[ctx.player_idx].special_cards[ctx.self_idx] = copied;
                    on_event(
                        GameEvent::SpecialReceived {
                            player_id: ctx.player_id,
                            card: copied,
                        },
                        ctx.game,
                        ctx.events,
                    );
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::ReplaceSpecial { index: ctx.self_idx },
                        private: true,
                    });
                    Ok(())
                },
            },
        }
    }

    #[allow(dead_code)]
    pub(crate) fn rarity(self) -> SpecialCardRarity {
        self.def().rarity
    }

    pub(crate) fn is_held(self) -> bool {
        self.def().kind == SpecialCardKind::Held
    }

    pub(crate) fn is_consumable(self) -> bool {
        self.def().kind == SpecialCardKind::Consumable
    }

    pub(crate) fn is_usable_held(self) -> bool {
        matches!(self, SpecialCard::VendingMachine)
    }

    #[allow(dead_code)]
    pub(crate) fn has_role(self, role: CardRole) -> bool {
        self.def().roles.contains(&role)
    }

    #[allow(dead_code)]
    pub(crate) fn in_pool(self, pool: CardPool) -> bool {
        self.def().pools.contains(&pool)
    }

    pub(crate) fn base_weight(self) -> f64 {
        self.def().base_weight
    }

    pub(crate) fn use_card(&self, player_id: usize, target_id: Option<usize>, card_index: Option<usize>, slot_index: Option<usize>, game: &mut Game, events: &mut Vec<MoveEvent>) -> Result<usize, GameError> {
        if self.is_held() && !self.is_usable_held() {
            return Err(GameError::HeldCardNotUsable);
        }
        let t_id = target_id.unwrap_or(usize::MAX);
        let c_index = card_index.unwrap_or(usize::MAX);

        let player_idx = game
            .get_player_index(player_id)
            .map_err(|_| GameError::InvalidTargetPlayer)?;

        fn check_player_owns_card(player_idx: usize, c_index: usize, game: &Game) -> Result<(), GameError> {
            if game.players[player_idx].cards.get(c_index).is_none() {
                Err(GameError::CardIndexInvalid)
            } else {
                Ok(())
            }
        }

        let self_idx = if let Some(slot) = slot_index {
            if game.players[player_idx].special_cards.get(slot) == Some(self) {
                slot
            } else {
                return Err(GameError::CardIndexInvalid);
            }
        } else {
            game.players[player_idx]
                .special_cards
                .iter()
                .position(|s| s == self)
                .ok_or(GameError::CardIndexInvalid)?
        };

        let def = self.def();

        match def.target {
            TargetKind::None => {}
            TargetKind::SelfCard => {
                check_player_owns_card(player_idx, c_index, game)?;
            }
            TargetKind::CommunityCard => {
                if c_index >= game.community.len() {
                    return Err(GameError::CardIndexInvalid);
                }
            }
            TargetKind::SelfOrCommunityCard => {
                if t_id == player_id {
                    check_player_owns_card(player_idx, c_index, game)?;
                } else if t_id == usize::MAX {
                    if c_index >= game.community.len() {
                        return Err(GameError::CardIndexInvalid);
                    }
                } else {
                    return Err(GameError::InvalidTargetPlayer);
                }
            }
            TargetKind::OpponentPlayer => {
                if t_id == usize::MAX || t_id == player_id {
                    return Err(GameError::InvalidTargetPlayer);
                }
                let t_idx = game.get_player_index(t_id).map_err(|_| GameError::InvalidTargetPlayer)?;
                if game.players[t_idx].folded {
                    return Err(GameError::InvalidTargetPlayer);
                }
            }
            TargetKind::OpponentCard => {
                if t_id == usize::MAX || t_id == player_id {
                    return Err(GameError::InvalidTargetPlayer);
                }
                let t_idx = game.get_player_index(t_id).map_err(|_| GameError::InvalidTargetPlayer)?;
                if game.players[t_idx].folded {
                    return Err(GameError::InvalidTargetPlayer);
                }
                check_player_owns_card(t_idx, c_index, game)?;
            }
        }

        (def.on_use)(UseContext {
            player_id,
            player_idx,
            self_idx,
            target_id: t_id,
            card_index: c_index,
            stack_mode: def.stack_mode,
            game,
            events,
        })?;
        
        if self.is_consumable() {
            if !matches!(self, SpecialCard::CardMimic) {
                game.players[player_idx].special_cards.remove(self_idx);
            }

            on_event(
                GameEvent::SpecialPlayed {
                    player_id,
                    card: *self,
                },
                game,
                events,
            );
        }

        Ok(self_idx)
    }

    /**
     * Plays card discard effects
     */
    pub(crate) fn discard_card(&self, player_id: usize, card_index: usize, game: &mut Game, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        on_event(
            GameEvent::SpecialDiscarded {
                player_id,
                card: *self,
                card_index,
            },
            game,
            events,
        );

        Ok(())
    }

    pub(crate) fn from_str(card_name: &str) -> Option<Self> {
        ALL_SPECIAL_CARDS
            .iter()
            .copied()
            .find(|card| card.def().id == card_name)
    }

    pub(crate) fn draw_special_cards(count: usize, player_id: usize, game: &mut Game) -> Vec<SpecialCard> {
        let luck = game.progress_luck()
            * game.player_comeback_luck_multiplier(player_id)
            * game.player_luck_multiplier(player_id);
        let economy_mult = game.player_economy_role_multiplier(player_id);
        let active_players = game.players.iter().filter(|p| !p.folded).count().max(1);

        let mut cards_drawn: Vec<SpecialCard> = Vec::with_capacity(count);
        for _ in 0..count {
            let pity_chance = ante_up_pity_chance(game.special.rounds_since_ante_up, active_players);
            let drawn_card = if pity_chance >= 1.0 || (pity_chance > 0.0 && game.ctx.rng.random_bool(pity_chance)) {
                Some(SpecialCard::AnteUp)
            } else {
                roll_card_from_pool(
                    CardPool::Standard,
                    luck,
                    false,
                    1.0,
                    economy_mult,
                    &[],
                    &mut game.ctx.rng,
                )
            };

            if let Some(drawn_card) = drawn_card {
                on_event(
                    GameEvent::SpecialReceived {
                        player_id,
                        card: drawn_card,
                    },
                    game,
                    &mut Vec::new(),
                );
                cards_drawn.push(drawn_card);
            }
        }

        cards_drawn
    }

    /**
     * Draws count distinct special card options for a winner draft
     * Card quality is scaled by normalized pot factor relative to 2x average stack
     */
    pub(crate) fn draw_winner_draft_options(count: usize, pot_factor: f64, player_id: Option<usize>, game: &mut Game) -> Vec<SpecialCard> {
        Self::draw_draft_options(count, pot_factor, 1.0, player_id, game)
    }

    pub(crate) fn draw_draft_options(count: usize, pot_factor: f64, draft_luck_scale: f64, player_id: Option<usize>, game: &mut Game) -> Vec<SpecialCard> {
        let pot_t = ((pot_factor - 0.05) / 0.95).clamp(0.0, 1.0);
        let pot_mult = DRAFT_POT_MULT_MIN + (DRAFT_POT_MULT_MAX - DRAFT_POT_MULT_MIN) * pot_t;
        let progress = game.progress_luck();
        let comeback = player_id.map_or(1.0, |pid| game.player_comeback_luck_multiplier(pid));
        let luck_mult = player_id.map_or(1.0, |pid| game.player_luck_multiplier(pid));
        let held_weight_mult = player_id.map_or(1.0, |pid| game.player_held_weight_multiplier(pid));
        let economy_mult = player_id.map_or(1.0, |pid| game.player_economy_role_multiplier(pid));
        let draft_luck_boost = game.special.draft_luck_multiplier();
        let draft_luck = progress * pot_mult * comeback * luck_mult * draft_luck_boost * draft_luck_scale;

        let total_available = ALL_SPECIAL_CARDS
            .iter()
            .filter(|c| c.in_pool(CardPool::WinnerDraft))
            .count();
        let target_count = count.min(total_available);
        let mut chosen = Vec::with_capacity(target_count);

        for _ in 0..target_count {
            let Some(card) = roll_card_from_pool(
                CardPool::WinnerDraft,
                draft_luck,
                true,
                held_weight_mult,
                economy_mult,
                &chosen,
                &mut game.ctx.rng,
            ) else {
                break;
            };
            chosen.push(card);
        }

        chosen
    }
}

pub(crate) fn held_card_modifiers(game: &Game, viewer_id: usize) -> Vec<Modifier> {
    let Ok(idx) = game.get_player_index(viewer_id) else {
        return Vec::new();
    };
    let player = &game.players[idx];
    let mut modifiers = Vec::new();

    let sapling_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::ChipSapling)
        .count();
    if sapling_count > 0 {
        let mut total_chips = 0i32;
        let mut next_total_chips = 0i32;
        for i in 0..sapling_count {
            let tenths = player
                .sapling_multipliers_tenths
                .get(i)
                .copied()
                .unwrap_or(Game::SAPLING_INITIAL_TENTHS);
            let next_tenths = tenths
                .saturating_sub(Game::SAPLING_DECAY_TENTHS)
                .max(Game::SAPLING_MIN_TENTHS);
            total_chips = total_chips.saturating_add(game.sapling_payout_for_tenths(tenths));
            next_total_chips = next_total_chips.saturating_add(game.sapling_payout_for_tenths(next_tenths));
        }
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldChipSapling {
                player_id: viewer_id,
                chips: total_chips,
                decrease_per_hand: total_chips.saturating_sub(next_total_chips),
                min_chips: game.min_sapling_payout().saturating_mul(sapling_count as i32),
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let income_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::IncomeBoost)
        .count();
    if income_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldIncomeBoost {
                player_id: viewer_id,
                bonus_percent: income_count * 5,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let cowboy_hat_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::CowboyHat)
        .count();
    if cowboy_hat_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldCowboyHat {
                player_id: viewer_id,
                chips: game.cowboy_hat_payout().saturating_mul(cowboy_hat_count as i32),
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let clover_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::FiveLeafClover)
        .count();
    if clover_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldFiveLeafClover {
                player_id: viewer_id,
                bonus_percent: clover_count * 25,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let overdrafter_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::Overdrafter)
        .count();
    if overdrafter_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldOverdrafter {
                player_id: viewer_id,
                extra_options: overdrafter_count * 2,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let magnet_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::PermanentMagnet)
        .count();
    if magnet_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldPermanentMagnet {
                player_id: viewer_id,
                bonus_percent: magnet_count * 75,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let refunder_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::SpecialRefunder)
        .count();
    if refunder_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldSpecialRefunder {
                player_id: viewer_id,
                chance: 1.0 - 0.85_f64.powi(refunder_count as i32),
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    let electromagnet_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::Electromagnet)
        .count();
    let mut electromagnet_boost_percent = 0usize;
    let mut electromagnet_boost_max_hands = 0usize;
    for m in game.special.active_modifiers() {
        if let ModifierEffect::ElectromagnetBoost {
            player_id,
            bonus_percent,
        } = m.effect
        {
            if player_id == viewer_id {
                electromagnet_boost_percent += bonus_percent;
                if let ModifierExpiry::OnHandEnd { count } = m.expiry {
                    electromagnet_boost_max_hands = electromagnet_boost_max_hands.max(count);
                }
            }
        }
    }
    if electromagnet_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldElectromagnet {
                player_id: viewer_id,
                bonus_percent: electromagnet_count * 10 + electromagnet_boost_percent,
                discard_bonus_percent: electromagnet_count * 30,
                is_active: electromagnet_boost_percent > 0,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    } else if electromagnet_boost_percent > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::ElectromagnetBoost {
                player_id: viewer_id,
                bonus_percent: electromagnet_boost_percent,
            },
            expiry: ModifierExpiry::OnHandEnd {
                count: electromagnet_boost_max_hands.max(1),
            },
            source: vec![viewer_id],
        });
    }

    let scavenger_count = player
        .special_cards
        .iter()
        .filter(|&&c| c == SpecialCard::ScavengerArm)
        .count();
    if scavenger_count > 0 {
        modifiers.push(Modifier {
            effect: ModifierEffect::HeldScavengerArm {
                player_id: viewer_id,
                options: game.player_scavenger_draft_size(viewer_id),
                luck_percent: (game.player_scavenger_draft_luck_multiplier(viewer_id) * 100.0).round() as usize,
            },
            expiry: ModifierExpiry::WhileHeld,
            source: vec![viewer_id],
        });
    }

    modifiers
}

pub(crate) const ANTE_UP_PITY_MAX_ROUNDS: u32 = 12;

/**
 * Evaluation function for blackjack modifier
 */
pub(crate) fn evaluate_blackjack_hand(player_cards: &[ExpandedCard]) -> i32 {
    let mut score = 0;
    let mut aces = 0;
    let mut jokers = 0;

    for card in player_cards {
        match card {
            ExpandedCard::PlayingCard(c) => match c.rank {
                Rank::Ace => { score += 11; aces += 1; },
                Rank::King | Rank::Queen | Rank::Jack => score += 10,
                r => score += r as u8 + 1,
            },
            ExpandedCard::Joker(_) => jokers += 1,
            ExpandedCard::Unmarked => {},
        }
    }

    while score > 21 && aces > 0 {
        score -= 10;
        aces -= 1;
    }

    // assuming a joker can become an unmarked card, jokers are worth 0-11
    while score < 21 && jokers > 0 {
        score += (21 - score).clamp(0, 11);
        jokers -= 1;
    }
    
    if score > 21 {
        -1
    } else { 
        score as i32
    }
}

pub(crate) fn withdraw_bet(player_id: usize, player_idx: usize, game: &mut Game, events: &mut Vec<MoveEvent>) -> i32 {
    let tracked_total = game.special.hand_bets.get(&player_id).copied().unwrap_or(0);
    let current_street_refund = game.players[player_idx].round_bet.min(tracked_total);
    game.round_pool -= current_street_refund;

    let mut remaining_from_pots = (tracked_total - current_street_refund).max(0);
    let mut refunded_from_pots = 0;

    for pot in game.pots.iter_mut().rev() {
        if pot.players.contains(&player_id) {
            if remaining_from_pots > 0 {
                let take = remaining_from_pots.min(pot.amount);
                pot.amount -= take;
                remaining_from_pots -= take;
                refunded_from_pots += take;
            }
            pot.players.retain(|&id| id != player_id);
        }
    }
    game.pots.retain(|pot| pot.amount > 0);

    let refund = current_street_refund + refunded_from_pots;

    let player = &mut game.players[player_idx];
    player.total_bet = (player.total_bet - refund).max(0);
    player.round_bet = 0;

    if refund > 0 {
        on_event(GameEvent::BetWithdrawn { player_id, amount: refund }, game, events);
    }

    refund
}


/**
 * Gives a specified special card count times to all remaining players, conditionally ignoring the card limit
 */
pub(crate) fn give_special_card_to_all(special_card: SpecialCard, count: usize, ignore_limit: bool, game: &mut Game, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
    for i in 0..game.players.len() {
        give_special_card(special_card, count, ignore_limit, game.players[i].id, game, events)?;
    }
    Ok(())
}

/**
 * Gives a specified special card count times to one player by ID, conditionally ignoring limits
 */
pub(crate) fn give_special_card(special_card: SpecialCard, count: usize, ignore_limit: bool, player_id: usize, game: &mut Game, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
    give_special_card_with_source(special_card, count, ignore_limit, player_id, None, game, events)
}

pub(crate) fn give_special_card_with_source(
    special_card: SpecialCard,
    count: usize,
    ignore_limit: bool,
    player_id: usize,
    source_slot: Option<usize>,
    game: &mut Game,
    events: &mut Vec<MoveEvent>,
) -> Result<(), GameError> {
    let p_id = game
        .get_player_index(player_id)
        .map_err(|_| GameError::InvalidTargetPlayer)?;

    let player_limit = game.player_special_card_limit(p_id);

    // return without error if player is folded or special cards are disabled
    if game.players[p_id].folded || player_limit == 0 {
        return Ok(())
    }

    if !ignore_limit && game.players[p_id].special_cards.len() >= player_limit {
        return Err(GameError::SpecialCardsFull);
    }

    let mut given_cards = 0;
    for _ in 0..count {
        if !ignore_limit && game.players[p_id].special_cards.len() >= player_limit {
            break;
        } else {
            game.players[p_id].special_cards.push(special_card);
            given_cards += 1;
        }
    }

    if given_cards > 0 {
        on_event(
            GameEvent::SpecialReceived {
                player_id,
                card: special_card,
            },
            game,
            events,
        );

        events.push(MoveEvent { 
            actor_id: Some(player_id), 
            action: MoveAction::DealSpecial {
                count: given_cards,
                source_slot,
            }, 
            private: false 
        });
    }


    if !ignore_limit && given_cards < count {
        return Err(GameError::SpecialCardsFull);
    }

    Ok(())
}