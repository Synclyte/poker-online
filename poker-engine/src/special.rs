/**
 * Handles special card related logic
 */

use std::collections::HashMap;
use std::fmt;
use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::{ExpandedCard, Game, GameError, HandType, MoveAction, MoveEvent, Rank, Suit, poker::{Card, Hand}};

#[derive(Clone)]
pub(crate) struct SpecialState {
    pub(crate) modifiers: RoundModifiers,
    pub(crate) rounds_since_ante_up: u32,
    pub(crate) ante_up_drawn_this_hand: bool,
    pub(crate) hand_bets: HashMap<usize, i32>,
    pub(crate) recycler_uses_this_hand: HashMap<usize, usize>,
    pub(crate) last_played_consumable: Option<SpecialCard>,
    pub(crate) sapling_multipliers_tenths: HashMap<usize, Vec<u32>>,
    pub(crate) vending_stock: HashMap<usize, usize>,
    pub(crate) extra_special_capacity: HashMap<usize, usize>,
    pub(crate) gamble_success_chance: f64,
    #[cfg(test)]
    pub(crate) suppress_secret_drops: bool,
}
impl Default for SpecialState {
    fn default() -> Self {
        Self {
            modifiers: RoundModifiers::default(),
            rounds_since_ante_up: 0,
            ante_up_drawn_this_hand: false,
            hand_bets: HashMap::new(),
            recycler_uses_this_hand: HashMap::new(),
            last_played_consumable: None,
            sapling_multipliers_tenths: HashMap::new(),
            vending_stock: HashMap::new(),
            extra_special_capacity: HashMap::new(),
            gamble_success_chance: 0.9,
            #[cfg(test)]
            suppress_secret_drops: false,
        }
    }
}
impl SpecialState {
    pub(crate) fn active_modifiers(&self) -> &[Modifier] {
        &self.modifiers.active
    }

    pub(crate) fn vending_stock(&self, player_id: usize) -> usize {
        self.vending_stock.get(&player_id).copied().unwrap_or(0)
    }

    pub(crate) fn set_vending_stock(&mut self, player_id: usize, stock: usize) {
        if stock == 0 {
            self.vending_stock.remove(&player_id);
        } else {
            self.vending_stock.insert(player_id, stock);
        }
    }

    pub(crate) fn extra_special_capacity(&self, player_id: usize) -> usize {
        self.extra_special_capacity.get(&player_id).copied().unwrap_or(0)
    }

    pub(crate) fn add_extra_special_capacity(&mut self, player_id: usize, delta: usize) {
        if delta > 0 {
            *self.extra_special_capacity.entry(player_id).or_insert(0) += delta;
        }
    }

    pub(crate) fn sapling_tenths(&self, player_id: usize) -> &[u32] {
        self.sapling_multipliers_tenths
            .get(&player_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn pot_multiplier(&self) -> f64 {
        self.modifiers.vars.pot_multiplier
    }

    pub(crate) fn ante_multiplier(&self) -> f64 {
        self.modifiers.vars.ante_multiplier
    }

    pub(crate) fn gamble_success_chance(&self) -> f64 {
        self.gamble_success_chance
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

    pub(crate) fn invalidated_hands(&self) -> &[HandType] {
        self.modifiers.invalidated_hands()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawTarget {
    Community,
    Hole { player_id: usize },
}

#[derive(Debug, Clone)]
pub(crate) enum GameEvent {
    HandStarted,
    TurnAdvanced { player_id: usize },
    StreetEnded,
    CardDrawn { target: DrawTarget },
    PlayerBet { player_id: usize, amount: i32 },
    BetWithdrawn { player_id: usize, amount: i32 },
    PlayerFolded { player_id: usize, total_bet: i32 },
    ShowdownResolved { payouts: Vec<(usize, i32)>, reached_showdown: bool },
    HandEnded,
    GameEnded,
    SpecialPlayed { player_id: usize, card: SpecialCard },
    SpecialDiscarded { player_id: usize, card: SpecialCard, card_index: usize, copy_ordinal: usize },
    SpecialReceived { player_id: usize, card: SpecialCard },
}

fn dispatch_held_card_events(event: &GameEvent, game: &mut Game, move_events: &mut Vec<MoveEvent>) {
    let mut held_cards = [false; ALL_SPECIAL_CARDS.len()];
    let mut any_held = false;
    for player in &game.players {
        for &card in &player.special_cards {
            held_cards[card as usize] = true;
            any_held = true;
        }
    }
    if !any_held {
        return;
    }

    for &card in ON_EVENT_CARDS.as_slice() {
        if !held_cards[card as usize] {
            continue;
        }
        let Some(hook) = card.def().on_event else {
            continue;
        };
        for p_idx in 0..game.players.len() {
            let count = game.players[p_idx].count_special(card);
            if count > 0 {
                hook(event, p_idx, count, game, move_events);
            }
        }
    }
}

fn dispatch_global_card_events(event: &GameEvent, game: &mut Game, move_events: &mut Vec<MoveEvent>) {
    for &card in GLOBAL_EVENT_CARDS.as_slice() {
        if let Some(hook) = card.def().on_global_event {
            hook(event, game, move_events);
        }
    }
}

fn sync_bet_rebate_called_chips(game: &mut Game) {
    if !game
        .special
        .modifiers
        .active
        .iter()
        .any(|m| matches!(m.effect, ModifierEffect::BetRebate { .. }))
    {
        return;
    }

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
    match &event {
        GameEvent::HandStarted => {
            game.special.ante_up_drawn_this_hand = false;
            game.special.hand_bets.clear();
            game.special.recycler_uses_this_hand.clear();

            let stipend_payout = chip_stipend_payout(game);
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
                        if !game.players[idx].folded && game.players[idx].chips > 0 {
                            game.grant_chips(idx, stipend_payout, false, move_events);
                        }
                    }
                }
            }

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

            let expired = game.special.modifiers.hand_started();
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
                            if !game.players[idx].folded && game.players[idx].chips > 0 {
                                game.grant_chips(idx, base_payout, false, move_events);
                            }
                        }
                    }
                }
            }
            clear_modifier_effects(expired, game);

            dispatch_held_card_events(&event, game, move_events);
        }
        GameEvent::TurnAdvanced { player_id } => {
            let expired = game.special.modifiers.player_turn(*player_id);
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
        }
        GameEvent::CardDrawn { target } => {
            let expired = game.special.modifiers.card_draw(*target);
            clear_modifier_effects(expired, game);
            dispatch_global_card_events(&event, game, move_events);
        }
        GameEvent::PlayerBet { player_id, amount } => {
            if *amount > 0 {
                *game.special.hand_bets.entry(*player_id).or_insert(0) += *amount;
                sync_bet_rebate_called_chips(game);
            }
        }
        GameEvent::BetWithdrawn { player_id, amount } => {
            if let Some(total) = game.special.hand_bets.get_mut(player_id) {
                *total = (*total - *amount).max(0);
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
                    if *p_id == *player_id {
                        let revert = (*amount).min(*hand_credited);
                        *accumulated_bet = (*accumulated_bet - revert).max(0);
                        *hand_credited -= revert;
                        *street_credited = 0;
                        *street_start_bet = 0;
                    }
                }
            }
        }
        GameEvent::PlayerFolded { player_id, total_bet } => {
            let player_id = *player_id;
            let total_bet = *total_bet;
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
                        game.grant_chips(idx, base_refund, false, move_events);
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
        GameEvent::ShowdownResolved { payouts, .. } => {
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
                game.grant_chips(idx, base_refund, true, move_events);
            }

            dispatch_held_card_events(&event, game, move_events);

            game.special
                .modifiers
                .active
                .retain(|m| !matches!(m.effect, ModifierEffect::LossInsurance { .. }));
        }
        GameEvent::HandEnded => {
            dispatch_held_card_events(&event, game, move_events);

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
            clear_modifier_effects(expired, game);
        }
        GameEvent::GameEnded => {
            let expired = std::mem::take(&mut game.special.modifiers.active);
            clear_modifier_effects(expired, game);
            game.special.modifiers.game_ended();
            game.special.rounds_since_ante_up = 0;
            game.special.ante_up_drawn_this_hand = false;
            game.special.hand_bets.clear();
            game.special.recycler_uses_this_hand.clear();
            game.special.last_played_consumable = None;
            game.special.sapling_multipliers_tenths.clear();
            game.special.vending_stock.clear();
            game.special.extra_special_capacity.clear();
            game.special.gamble_success_chance = 0.9;
        }
        GameEvent::SpecialPlayed { card, .. } => {
            if card.def().tracks_as_last_consumable {
                game.special.last_played_consumable = Some(*card);
            }
            dispatch_held_card_events(&event, game, move_events);
            dispatch_global_card_events(&event, game, move_events);
        }
        GameEvent::SpecialDiscarded {
            player_id,
            card,
            card_index,
            copy_ordinal,
        } => {
            if let Ok(idx) = game.get_player_index(*player_id) {
                if let Some(hook) = card.def().on_discard_self {
                    hook(idx, *card_index, *copy_ordinal, game, move_events);
                }
            }
            dispatch_held_card_events(&event, game, move_events);
            dispatch_global_card_events(&event, game, move_events);
        }
        GameEvent::SpecialReceived { player_id, card } => {
            if let Ok(idx) = game.get_player_index(*player_id) {
                if let Some(hook) = card.def().on_receive_self {
                    hook(idx, game, move_events);
                }
            }
        }
    }
}

pub(crate) fn clear_modifier_effects(expired: Vec<Modifier>, game: &mut Game) {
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
    let index = game.deck.iter().rposition(|card| {
        game.special.modifiers.active.iter().all(|m| match m.effect {
            ModifierEffect::ForceDraw { rule, scope } => {
                let applies = matches!(
                    (target, scope),
                    (DrawTarget::Community, _) | (DrawTarget::Hole { .. }, DrawScope::AllDraws)
                );
                !applies || rule.matches(card, reference_card)
            }
            _ => true,
        })
    });

    let card = if let Some(index) = index {
        game.deck.remove(index)
    } else {
        ExpandedCard::Unmarked
    };

    on_event(GameEvent::CardDrawn { target }, game, events);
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
        let mut blackjack_active = false;
        let mut specials_blocked = false;
        let mut raises_blocked = false;
        let mut invalidated_hands = [HandType::None; 11];
        let mut invalidated_hands_len = 0usize;

        for m in &self.active {
            match m.effect {
                ModifierEffect::PotMultiplier { multiplier } => {
                    pot_mult *= multiplier;
                }
                ModifierEffect::AnteMultiplier { uses, .. } => {
                    ante_uses += uses;
                }
                ModifierEffect::BlackjackScoring => {
                    blackjack_active = true;
                }
                ModifierEffect::SpecialsBlocked => {
                    specials_blocked = true;
                }
                ModifierEffect::RaisesBlocked => {
                    raises_blocked = true;
                }
                ModifierEffect::InvalidateHand(hand) => {
                    if !invalidated_hands[..invalidated_hands_len].contains(&hand)
                        && invalidated_hands_len < invalidated_hands.len()
                    {
                        invalidated_hands[invalidated_hands_len] = hand;
                        invalidated_hands_len += 1;
                    }
                }
                _ => {}
            }
        }

        self.vars.pot_multiplier = pot_mult;
        self.vars.ante_multiplier = ante_multiplier_for_uses(ante_uses);
        self.vars.blackjack_active = blackjack_active;
        self.vars.specials_blocked = specials_blocked;
        self.vars.raises_blocked = raises_blocked;
        self.vars.invalidated_hands = invalidated_hands;
        self.vars.invalidated_hands_len = invalidated_hands_len;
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

    pub(crate) fn remove_player_turn_modifiers(&mut self, player_id: usize) -> Vec<Modifier> {
        let mut expired = Vec::new();
        self.active.retain(|m| {
            let retain = !matches!(
                m.expiry,
                ModifierExpiry::OnPlayerTurn { player_id: p_id, .. } if p_id == player_id
            );
            if !retain {
                expired.push(m.clone());
            }
            retain
        });
        if !expired.is_empty() {
            self.recompute_vars();
        }
        expired
    }

    pub(crate) fn hand_started(&mut self) -> Vec<Modifier> {
        let mut expired = Vec::new();

        self.active.retain_mut(|m| {
            let retain = match m.expiry {
                ModifierExpiry::OnHandStart { count } => {
                    match count {
                        2.. => {
                            m.expiry = ModifierExpiry::OnHandStart { count: count - 1 };
                            true
                        }
                        _ => false,
                    }
                }
                _ => true,
            };

            if !retain {
                expired.push(m.clone());
            }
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
                ModifierExpiry::OnPlayerTurn { .. } => false,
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

    pub(crate) fn game_ended(&mut self) {
        self.active.clear();
        self.vars = ModifierVars::default();
    } 

    pub(crate) fn blackjack_active(&self) -> bool {
        self.vars.blackjack_active
    }

    pub(crate) fn specials_blocked(&self) -> bool {
        self.vars.specials_blocked
    }

    pub(crate) fn raises_blocked(&self) -> bool {
        self.vars.raises_blocked
    }

    pub(crate) fn invalidated_hands(&self) -> &[HandType] {
        self.vars.invalidated_hands()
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
                    ModifierEffect::LossInsurance { player_id: first_id, .. },
                    ModifierEffect::LossInsurance { player_id: second_id, .. },
                    StackMode::Effect,
                )
                | (
                    ModifierEffect::ExtraSlot { player_id: first_id, .. },
                    ModifierEffect::ExtraSlot { player_id: second_id, .. },
                    StackMode::Effect,
                )
                | (
                    ModifierEffect::ElectromagnetBoost { player_id: first_id, .. },
                    ModifierEffect::ElectromagnetBoost { player_id: second_id, .. },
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
                        ModifierEffect::AnteMultiplier { multiplier: first_mult, uses: first_uses },
                        ModifierEffect::AnteMultiplier { uses: second_uses, .. },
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
                        ModifierEffect::LossInsurance { rebate_rate: first_rate, .. },
                        ModifierEffect::LossInsurance { rebate_rate: second_rate, .. },
                    ) => {
                        *first_rate = 1.0 - (1.0 - *first_rate) * (1.0 - *second_rate);
                    }
                    (
                        ModifierEffect::ExtraSlot { extra_slots: first_slots, .. },
                        ModifierEffect::ExtraSlot { extra_slots: second_slots, .. },
                    ) => {
                        *first_slots += *second_slots;
                    }
                    (
                        ModifierEffect::ElectromagnetBoost { bonus_percent: first_bonus, .. },
                        ModifierEffect::ElectromagnetBoost { bonus_percent: second_bonus, .. },
                    )
                    | (
                        ModifierEffect::DraftLuckBoost { bonus_percent: first_bonus },
                        ModifierEffect::DraftLuckBoost { bonus_percent: second_bonus },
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
                            ModifierExpiry::OnHandEnd { count: first_count },
                            ModifierExpiry::OnHandEnd { count: second_count },
                        ) => ModifierExpiry::OnHandEnd {
                            count: first_count + second_count,
                        },
                        (
                            ModifierExpiry::OnHandStart { count: first_count },
                            ModifierExpiry::OnHandStart { count: second_count },
                        ) => ModifierExpiry::OnHandStart {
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
    pub blackjack_active: bool,
    pub specials_blocked: bool,
    pub raises_blocked: bool,
    invalidated_hands: [HandType; 11],
    invalidated_hands_len: usize,
}
impl ModifierVars {
    pub(crate) fn invalidated_hands(&self) -> &[HandType] {
        &self.invalidated_hands[..self.invalidated_hands_len]
    }
}
impl Default for ModifierVars {
    fn default() -> Self {
        Self {
            pot_multiplier: 1.0,
            ante_multiplier: 1.0,
            blackjack_active: false,
            specials_blocked: false,
            raises_blocked: false,
            invalidated_hands: [HandType::None; 11],
            invalidated_hands_len: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawScope {
    CommunityOnly,
    AllDraws,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub(crate) fn matches(self, card: &ExpandedCard, reference_card: Option<ExpandedCard>) -> bool {
        let is_joker = matches!(card, ExpandedCard::Joker(_));
        match self {
            DrawRule::Heart => card.card().suit == Suit::Hearts || is_joker,
            DrawRule::Spade => card.card().suit == Suit::Spades || is_joker,
            DrawRule::Diamond => card.card().suit == Suit::Diamonds || is_joker,
            DrawRule::Club => card.card().suit == Suit::Clubs || is_joker,
            DrawRule::Face => matches!(card.card().rank, Rank::Jack | Rank::Queen | Rank::King) || is_joker,
            DrawRule::High => card.card().rank >= Rank::Ten || is_joker,
            DrawRule::Low => card.card().rank <= Rank::Five || card.card().rank == Rank::Ace || is_joker,
            DrawRule::HigherThanLast => {
                let last_rank = reference_card.map_or(Rank::None, |c| c.card().rank);
                card.card().rank >= last_rank || is_joker
            }
            DrawRule::LowerThanLast => {
                let last_rank = reference_card.map_or(Rank::None, |c| c.card().rank);
                card.card().rank <= last_rank || is_joker
            }
            DrawRule::SameSuitAsLast => {
                let last_suit = reference_card.map_or(Suit::Suitless, |c| c.card().suit);
                card.card().suit == last_suit || is_joker
            }
            DrawRule::Nothing => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ModifierEffect {
    PotMultiplier { multiplier: f64 },
    AnteMultiplier {
        multiplier: f64,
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
        street_start_bet: i32,
        street_credited: i32,
        hand_credited: i32,
    },
    ChipStipend { player_id: usize },
    ExtraSlot { player_id: usize, extra_slots: usize },
    ElectromagnetBoost { player_id: usize, bonus_percent: usize },
    DraftLuckBoost { bonus_percent: usize },
}
impl ModifierEffect {
    pub(crate) fn is_public(&self) -> bool {
        matches!(
            self,
            ModifierEffect::RaisesBlocked
                | ModifierEffect::SpecialsBlocked
                | ModifierEffect::BlackjackScoring
                | ModifierEffect::PotMultiplier { .. }
                | ModifierEffect::AnteMultiplier { .. }
                | ModifierEffect::DraftLuckBoost { .. }
                | ModifierEffect::InvalidateHand(_)
                | ModifierEffect::ForceDraw { .. }
        )
    }

    pub(crate) fn is_visible(&self, viewer_id: usize) -> bool {
        match self {
            ModifierEffect::RevealCard { target_id, card_index: _, viewer_id: v_id } => {
                *target_id == viewer_id || *v_id == viewer_id
            }
            ModifierEffect::LossInsurance { player_id, .. }
            | ModifierEffect::BetRebate { player_id, .. }
            | ModifierEffect::ChipStipend { player_id }
            | ModifierEffect::ExtraSlot { player_id, .. } => *player_id == viewer_id,
            ModifierEffect::ElectromagnetBoost { .. } => false,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModifierExpiry {
    OnCardDraw { count: usize },
    OnPlayerTurn { count: usize, player_id: usize },
    OnHandStart { count: usize },
    OnHandEnd { count: usize },
    OnGameEnd,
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

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TargetKind {
    None,
    SelfCard,
    CommunityCard,
    SelfOrCommunityCard,
    OpponentCard,
    OpponentPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PlayAnimation {
    Center,
    Click,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveModifierView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub duration: String,
    pub icon: String,
    pub is_held: bool,
    pub clears_on_hand_end: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_personal: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct LoserDraftBonus {
    pub base_options: usize,
    pub extra_options_per_copy: usize,
    pub base_luck_mult: f64,
    pub luck_step_per_copy: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct PassiveBonuses {
    pub income_boost_percent: usize,
    pub luck_percent: usize,
    pub held_weight_percent: usize,
    pub extra_draft_options: usize,
    pub recycles_per_hand: usize,
    pub loser_draft: Option<LoserDraftBonus>,
}
impl PassiveBonuses {
    pub const DEFAULT: Self = Self {
        income_boost_percent: 0,
        luck_percent: 0,
        held_weight_percent: 0,
        extra_draft_options: 0,
        recycles_per_hand: 0,
        loser_draft: None,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardPool {
    Standard,
    WinnerDraft,
    SpecialBurst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackMode {
    None,
    Duration,
    Effect,
    Separate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolvedTarget {
    None,
    SelfCard { card_index: usize },
    CommunityCard { card_index: usize },
    OpponentPlayer { target_id: usize, target_idx: usize },
    OpponentCard { target_id: usize, target_idx: usize, card_index: usize },
}

pub(crate) struct UseContext<'a> {
    pub player_id: usize,
    pub player_idx: usize,
    pub self_idx: usize,
    pub target: ResolvedTarget,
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

#[derive(Clone, Copy)]
pub(crate) struct CardDef {
    pub kind: SpecialCardKind,
    pub rarity: SpecialCardRarity,
    pub id: &'static str,
    pub name: &'static str,
    pub base_description: &'static str,
    pub roles: &'static [CardRole],
    pub target: TargetKind,
    pub stack_mode: StackMode,
    pub pools: &'static [CardPool],
    pub base_weight: f64,
    pub usable_held: bool,
    pub play_animation: PlayAnimation,
    pub consumes_on_use: bool,
    pub tracks_as_last_consumable: bool,
    pub passive: PassiveBonuses,
    pub can_use: fn(&Game, usize) -> bool,
    pub on_use: fn(UseContext<'_>) -> Result<(), GameError>,
    pub on_event: Option<fn(&GameEvent, usize, usize, &mut Game, &mut Vec<MoveEvent>)>,
    pub on_receive_self: Option<fn(usize, &mut Game, &mut Vec<MoveEvent>)>,
    pub on_discard_self: Option<fn(usize, usize, usize, &mut Game, &mut Vec<MoveEvent>)>,
    pub on_global_event: Option<fn(&GameEvent, &mut Game, &mut Vec<MoveEvent>)>,
    pub describe_in_hand: Option<fn(&Game, usize, usize) -> String>,
    pub describe_in_draft: Option<fn(&Game) -> String>,
    pub held_modifier_view: Option<fn(&Game, usize, usize) -> Option<ActiveModifierView>>,
}

fn always_usable(_game: &Game, _player_idx: usize) -> bool {
    true
}

fn never_usable(_game: &Game, _player_idx: usize) -> bool {
    false
}

fn held_not_usable(_ctx: UseContext<'_>) -> Result<(), GameError> {
    Err(GameError::HeldCardNotUsable)
}

const DEFAULT_CONSUMABLE: CardDef = CardDef {
    kind: SpecialCardKind::Consumable,
    rarity: SpecialCardRarity::Common,
    id: "",
    name: "",
    base_description: "",
    roles: &[],
    target: TargetKind::None,
    stack_mode: StackMode::None,
    pools: &[],
    base_weight: 1.0,
    usable_held: false,
    play_animation: PlayAnimation::Center,
    consumes_on_use: true,
    tracks_as_last_consumable: true,
    passive: PassiveBonuses::DEFAULT,
    can_use: always_usable,
    on_use: held_not_usable,
    on_event: None,
    on_receive_self: None,
    on_discard_self: None,
    on_global_event: None,
    describe_in_hand: None,
    describe_in_draft: None,
    held_modifier_view: None,
};

const DEFAULT_HELD: CardDef = CardDef {
    kind: SpecialCardKind::Held,
    rarity: SpecialCardRarity::Common,
    id: "",
    name: "",
    base_description: "",
    roles: &[],
    target: TargetKind::None,
    stack_mode: StackMode::None,
    pools: &[],
    base_weight: 1.0,
    usable_held: false,
    play_animation: PlayAnimation::None,
    consumes_on_use: false,
    tracks_as_last_consumable: false,
    passive: PassiveBonuses::DEFAULT,
    can_use: never_usable,
    on_use: held_not_usable,
    on_event: None,
    on_receive_self: None,
    on_discard_self: None,
    on_global_event: None,
    describe_in_hand: None,
    describe_in_draft: None,
    held_modifier_view: None,
};

pub(crate) const END_LUCK_MULTIPLIER: f64 = 2.0;
pub(crate) const LUCK_DAMPING: f64 = 0.15;
pub(crate) const EARLY_RARITY_PROBABILITIES: [f64; 4] = [0.60, 0.30, 0.09, 0.01];
pub(crate) const LATE_RARITY_PROBABILITIES: [f64; 4] = [0.32, 0.47, 0.17, 0.04];
pub(crate) const ANTE_UP_PITY_MAX_ROUNDS: u32 = 12;
pub(crate) const ENDLESS_ANTE_UP_PITY_MAX_ROUNDS: u32 = 6;
pub(crate) const ENDLESS_ANTE_UP_WEIGHT_MULT: f64 = 3.0;
pub(crate) const HELD_SPECIAL_CHANCE: f64 = 0.40;
pub(crate) const STANDARD_HELD_SPECIAL_CHANCE: f64 = 0.20;
pub(crate) const COMEBACK_LUCK_BONUS: f64 = 0.30;
pub(crate) const WEALTH_ECONOMY_MAX_FACTOR: f64 = 2.0;
pub(crate) const DRAFT_POT_MULT_MIN: f64 = 0.75;
pub(crate) const DRAFT_POT_MULT_MAX: f64 = 1.50;
pub(crate) const INCOME_BOOST_PERCENT_PER_COPY: usize = 5;
pub(crate) const CLOVER_LUCK_PERCENT_PER_COPY: usize = 25;
pub(crate) const OVERDRAFTER_EXTRA_OPTIONS_PER_COPY: usize = 2;
pub(crate) const PERMANENT_MAGNET_PERCENT_PER_COPY: usize = 75;
pub(crate) const REFUNDER_FAIL_RATE_PER_COPY: f64 = 0.85;
pub(crate) const ELECTROMAGNET_PASSIVE_LUCK_PERCENT: usize = 10;
pub(crate) const ELECTROMAGNET_DISCARD_LUCK_PERCENT: usize = 30;
pub(crate) const SCAVENGER_BASE_LUCK_MULT: f64 = 0.5;
pub(crate) const SCAVENGER_LUCK_STEP_PER_COPY: f64 = 0.25;
pub(crate) const DRAFT_STAR_LUCK_BONUS_PERCENT: usize = 100;
pub(crate) const BASE_WINNER_DRAFT_SIZE: usize = 3;
pub(crate) const SAPLING_INITIAL_TENTHS: u32 = 16;
pub(crate) const SAPLING_DECAY_TENTHS: u32 = 2;
pub(crate) const SAPLING_MIN_TENTHS: u32 = 2;

pub(crate) fn chip_boost_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * 2.5).round() as i32
}

pub(crate) fn chip_gamble_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * 7.5).round() as i32
}

pub(crate) fn chip_stipend_payout(game: &Game) -> i32 {
    game.effective_blind_f64().round() as i32
}

pub(crate) fn vending_machine_cost(game: &Game) -> i32 {
    if game.ctx.blind_size <= 0 {
        0
    } else {
        ((game.effective_blind_f64() * 0.5).round() as i32).max(1)
    }
}

pub(crate) fn draft_star_pot_bonus(game: &Game) -> i32 {
    (game.effective_blind_f64() * 15.0).round() as i32
}

pub(crate) fn cowboy_hat_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * 1.5).round() as i32
}

pub(crate) fn sapling_payout_for_tenths(game: &Game, tenths: u32) -> i32 {
    (game.effective_blind_f64() * (tenths as f64 / 10.0)).round() as i32
}

pub(crate) fn sapling_decrease_per_hand(game: &Game) -> i32 {
    sapling_payout_for_tenths(game, SAPLING_DECAY_TENTHS)
}

pub(crate) fn min_sapling_payout(game: &Game) -> i32 {
    sapling_payout_for_tenths(game, SAPLING_MIN_TENTHS)
}

pub(crate) fn sync_player_sapling_payouts(game: &mut Game, player_index: usize) {
    let player_id = game.players[player_index].id;
    let count = game.players[player_index].count_special(SpecialCard::ChipSapling);
    if count == 0 {
        game.special.sapling_multipliers_tenths.remove(&player_id);
    } else {
        game.special
            .sapling_multipliers_tenths
            .entry(player_id)
            .or_default()
            .resize(count, SAPLING_INITIAL_TENTHS);
    }
}

fn sapling_describe_from_tenths(game: &Game, tenths: u32) -> String {
    let chips = sapling_payout_for_tenths(game, tenths);
    let decrease = sapling_decrease_per_hand(game);
    let min_chips = min_sapling_payout(game);
    if chips <= min_chips {
        format!("Grants +{} chips at the start of each hand", chips)
    } else {
        format!(
            "Grants +{} chips at the start of each hand. Decreases by {} every hand down to +{}",
            chips, decrease, min_chips
        )
    }
}

pub(crate) fn can_use_vending_machine(game: &Game, player_index: usize) -> bool {
    let player = &game.players[player_index];
    let cost = vending_machine_cost(game);
    let can_afford = player.chips >= cost && (cost == 0 || player.round_bet >= game.bet || player.chips > cost);
    player.special_cards.contains(&SpecialCard::VendingMachine)
        && game.special.vending_stock(player.id) > 0
        && can_afford
        && player.special_cards.len() < game.player_special_card_limit(player_index)
}

pub(crate) fn apply_chip_gain_multiplier(game: &Game, player_index: usize, base_amount: i32) -> i32 {
    if base_amount <= 0 {
        return base_amount;
    }
    let bonus_percent: usize = game.players[player_index]
        .special_cards
        .iter()
        .map(|card| card.def().passive.income_boost_percent)
        .sum();
    if bonus_percent == 0 {
        base_amount
    } else {
        ((base_amount as f64) * (1.0 + (bonus_percent as f64) / 100.0)).round() as i32
    }
}

pub(crate) fn player_luck_multiplier(game: &Game, player_id: usize) -> f64 {
    let Ok(idx) = game.get_player_index(player_id) else {
        return 1.0;
    };
    let passive_luck_percent: usize = game.players[idx]
        .special_cards
        .iter()
        .map(|card| card.def().passive.luck_percent)
        .sum();
    let active_luck_bonus: usize = game
        .special
        .active_modifiers()
        .iter()
        .filter_map(|m| match m.effect {
            ModifierEffect::ElectromagnetBoost {
                player_id: p_id,
                bonus_percent,
            } if p_id == player_id => Some(bonus_percent),
            _ => None,
        })
        .sum();
    1.0 + (passive_luck_percent as f64) / 100.0 + (active_luck_bonus as f64) / 100.0
}

pub(crate) fn player_held_weight_multiplier(game: &Game, player_id: usize) -> f64 {
    let Ok(idx) = game.get_player_index(player_id) else {
        return 1.0;
    };
    let bonus_percent: usize = game.players[idx]
        .special_cards
        .iter()
        .map(|card| card.def().passive.held_weight_percent)
        .sum();
    1.0 + (bonus_percent as f64) / 100.0
}

pub(crate) fn player_winner_draft_size(game: &Game, player_id: usize) -> usize {
    let Ok(idx) = game.get_player_index(player_id) else {
        return BASE_WINNER_DRAFT_SIZE;
    };
    let extra_options: usize = game.players[idx]
        .special_cards
        .iter()
        .map(|card| card.def().passive.extra_draft_options)
        .sum();
    BASE_WINNER_DRAFT_SIZE.saturating_add(extra_options)
}

pub(crate) fn player_recycles_remaining(game: &Game, player_idx: usize) -> usize {
    let player = &game.players[player_idx];
    let total_recycles: usize = player
        .special_cards
        .iter()
        .map(|card| card.def().passive.recycles_per_hand)
        .sum();
    let used = game
        .special
        .recycler_uses_this_hand
        .get(&player.id)
        .copied()
        .unwrap_or(0);
    total_recycles.saturating_sub(used)
}

pub(crate) fn can_play_card(game: &Game, player_idx: usize, card: SpecialCard) -> bool {
    if game.special.specials_blocked() {
        return false;
    }
    (card.def().can_use)(game, player_idx)
}

pub(crate) fn can_recycle_card(game: &Game, player_idx: usize, card: SpecialCard) -> bool {
    let player = &game.players[player_idx];
    card.is_consumable()
        && !player.folded
        && player_recycles_remaining(game, player_idx) > 0
        && player.special_cards.len() <= game.player_special_card_limit(player_idx)
}

pub(crate) fn community_draws_blocked(game: &Game) -> bool {
    game.special.active_modifiers().iter().any(|m| {
        matches!(
            m.effect,
            ModifierEffect::ForceDraw {
                rule: DrawRule::Nothing,
                ..
            }
        )
    })
}

pub(crate) fn player_loser_draft_config(game: &Game, player_id: usize) -> Option<(usize, f64)> {
    let Ok(idx) = game.get_player_index(player_id) else {
        return None;
    };
    let mut bonus_count = 0usize;
    let mut first_bonus: Option<LoserDraftBonus> = None;
    for card in &game.players[idx].special_cards {
        if let Some(loser_bonus) = card.def().passive.loser_draft {
            if first_bonus.is_none() {
                first_bonus = Some(loser_bonus);
            }
            bonus_count += 1;
        }
    }
    let config = first_bonus?;
    let extra_draft_options: usize = game.players[idx]
        .special_cards
        .iter()
        .map(|card| card.def().passive.extra_draft_options)
        .sum();
    let options = config
        .base_options
        .saturating_add(
            bonus_count
                .saturating_sub(1)
                .saturating_mul(config.extra_options_per_copy),
        )
        .saturating_add(extra_draft_options);
    let luck_mult = config.base_luck_mult + config.luck_step_per_copy * ((bonus_count - 1) as f64);
    Some((options, luck_mult))
}

pub(crate) fn player_scavenger_draft_size(game: &Game, player_id: usize) -> usize {
    player_loser_draft_config(game, player_id).map_or(0, |(size, _)| size)
}

pub(crate) fn player_scavenger_draft_luck_multiplier(game: &Game, player_id: usize) -> f64 {
    player_loser_draft_config(game, player_id).map_or(0.0, |(_, luck)| luck)
}

pub(crate) fn showdown_draft_targets(
    game: &Game,
    main_pot_winners: &[usize],
    reached_showdown: bool,
) -> Vec<(usize, usize, f64)> {
    let mut targets: Vec<(usize, usize, f64)> = main_pot_winners
        .iter()
        .map(|&winner_id| (winner_id, player_winner_draft_size(game, winner_id), 1.0))
        .collect();

    if reached_showdown {
        for p in &game.players {
            if !p.folded && !p.remove && p.chips > 0 && !main_pot_winners.contains(&p.id) {
                if let Some((draft_size, luck_scale)) = player_loser_draft_config(game, p.id) {
                    targets.push((p.id, draft_size, luck_scale));
                }
            }
        }
    }

    targets
}

pub(crate) fn describe_card_in_hand(game: &Game, player_idx: usize, slot_idx: usize) -> Option<String> {
    let card = *game.players.get(player_idx)?.special_cards.get(slot_idx)?;
    let def = card.def();
    def.describe_in_hand.map(|f| f(game, player_idx, slot_idx))
}

pub(crate) fn describe_card_in_draft(game: &Game, card: SpecialCard) -> Option<String> {
    card.def().describe_in_draft.map(|f| f(game))
}

pub(crate) fn special_refunder_chance(count: usize) -> f64 {
    if count == 0 {
        0.0
    } else {
        1.0 - REFUNDER_FAIL_RATE_PER_COPY.powi(count as i32)
    }
}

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

pub(crate) fn ante_up_pity_chance(rounds_since_ante_up: u32, active_players: usize, endless_mode: bool) -> f64 {
    if rounds_since_ante_up == 0 {
        return 0.0;
    }
    let max_rounds = if endless_mode {
        ENDLESS_ANTE_UP_PITY_MAX_ROUNDS
    } else {
        ANTE_UP_PITY_MAX_ROUNDS
    };
    if rounds_since_ante_up >= max_rounds {
        return 1.0;
    }
    let ratio = (rounds_since_ante_up as f64) / (max_rounds as f64);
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct PoolDrawParams {
    pub(crate) pool: CardPool,
    pub(crate) luck: f64,
    pub(crate) base_held_chance: f64,
    pub(crate) held_weight_mult: f64,
    pub(crate) economy_mult: f64,
    pub(crate) ante_up_weight_mult: f64,
}

pub(crate) fn effective_held_chance(base_held_chance: f64, held_weight_mult: f64) -> f64 {
    if base_held_chance <= 0.0 {
        return 0.0;
    }
    let held_odds = base_held_chance * held_weight_mult.max(0.0);
    let denom = held_odds + (1.0 - base_held_chance).max(0.0);
    if denom > 0.0 {
        (held_odds / denom).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn card_bucket_weight(card: SpecialCard, economy_mult: f64, ante_up_weight_mult: f64) -> f64 {
    let role_mult = if card.is_consumable() && card.has_role(CardRole::Economy) {
        economy_mult
    } else {
        1.0
    };
    let ante_mult = if card == SpecialCard::AnteUp {
        ante_up_weight_mult
    } else {
        1.0
    };
    card.base_weight() * role_mult * ante_mult
}

pub(crate) fn standard_draw_params(game: &Game, player_id: usize, allow_held: bool) -> PoolDrawParams {
    let luck = game.progress_luck()
        * game.player_comeback_luck_multiplier(player_id)
        * player_luck_multiplier(game, player_id);
    let (base_held_chance, held_weight_mult) = if allow_held {
        (STANDARD_HELD_SPECIAL_CHANCE, player_held_weight_multiplier(game, player_id))
    } else {
        (0.0, 1.0)
    };
    let ante_up_weight_mult = if game.endless_mode {
        ENDLESS_ANTE_UP_WEIGHT_MULT
    } else {
        1.0
    };
    PoolDrawParams {
        pool: CardPool::Standard,
        luck,
        base_held_chance,
        held_weight_mult,
        economy_mult: game.player_economy_role_multiplier(player_id),
        ante_up_weight_mult,
    }
}

pub(crate) fn draft_draw_params(
    game: &Game,
    pot_factor: f64,
    draft_luck_scale: f64,
    player_id: Option<usize>,
) -> PoolDrawParams {
    let pot_t = ((pot_factor - 0.05) / 0.95).clamp(0.0, 1.0);
    let pot_mult = DRAFT_POT_MULT_MIN + (DRAFT_POT_MULT_MAX - DRAFT_POT_MULT_MIN) * pot_t;
    let progress = game.progress_luck();
    let comeback = player_id.map_or(1.0, |pid| game.player_comeback_luck_multiplier(pid));
    let luck_mult = player_id.map_or(1.0, |pid| player_luck_multiplier(game, pid));
    let held_weight_mult = player_id.map_or(1.0, |pid| player_held_weight_multiplier(game, pid));
    let economy_mult = player_id.map_or(1.0, |pid| game.player_economy_role_multiplier(pid));
    let draft_luck_boost = game.special.draft_luck_multiplier();
    let draft_luck = progress * pot_mult * comeback * luck_mult * draft_luck_boost * draft_luck_scale;
    let ante_up_weight_mult = if game.endless_mode {
        ENDLESS_ANTE_UP_WEIGHT_MULT
    } else {
        1.0
    };
    PoolDrawParams {
        pool: CardPool::WinnerDraft,
        luck: draft_luck,
        base_held_chance: HELD_SPECIAL_CHANCE,
        held_weight_mult,
        economy_mult,
        ante_up_weight_mult,
    }
}

#[cfg(test)]
pub(crate) fn pool_card_probabilities(params: PoolDrawParams, excluded: &[SpecialCard]) -> Vec<(SpecialCard, f64)> {
    let allow_held = params.base_held_chance > 0.0;
    let eligible: Vec<SpecialCard> = ALL_SPECIAL_CARDS
        .iter()
        .copied()
        .filter(|card| card.in_pool(params.pool) && !excluded.contains(card) && (allow_held || !card.is_held()))
        .collect();
    if eligible.is_empty() {
        return Vec::new();
    }

    let rarity_probs = rarity_probabilities(params.luck);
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
    let total_rarity_weight: f64 = rarity_choices.iter().map(|(_, w)| *w).sum();
    if total_rarity_weight <= 0.0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    for (rarity, r_weight) in rarity_choices {
        let r_prob = r_weight / total_rarity_weight;
        let (held_cards, consumable_cards): (Vec<SpecialCard>, Vec<SpecialCard>) = eligible
            .iter()
            .copied()
            .filter(|c| c.rarity() == rarity)
            .partition(|c| c.is_held());

        let (p_held, p_cons) = if allow_held && !held_cards.is_empty() && !consumable_cards.is_empty() {
            let ph = effective_held_chance(params.base_held_chance, params.held_weight_mult);
            (ph, 1.0 - ph)
        } else if !consumable_cards.is_empty() {
            (0.0, 1.0)
        } else {
            (1.0, 0.0)
        };

        for (bucket, bucket_prob) in [(held_cards, p_held), (consumable_cards, p_cons)] {
            if bucket.is_empty() || bucket_prob <= 0.0 {
                continue;
            }
            let weighted: Vec<(SpecialCard, f64)> = bucket
                .into_iter()
                .map(|c| (c, card_bucket_weight(c, params.economy_mult, params.ante_up_weight_mult)))
                .collect();
            let bucket_sum: f64 = weighted.iter().map(|(_, w)| *w).sum();
            if bucket_sum > 0.0 {
                for (card, w) in weighted {
                    out.push((card, r_prob * bucket_prob * (w / bucket_sum)));
                }
            }
        }
    }
    out
}

fn roll_card_from_pool(
    params: PoolDrawParams,
    excluded: &[SpecialCard],
    rng: &mut impl RngExt,
) -> Option<SpecialCard> {
    let allow_held = params.base_held_chance > 0.0;
    let eligible: Vec<SpecialCard> = ALL_SPECIAL_CARDS
        .iter()
        .copied()
        .filter(|card| card.in_pool(params.pool) && !excluded.contains(card) && (allow_held || !card.is_held()))
        .collect();
    if eligible.is_empty() {
        return None;
    }

    let rarity_probs = rarity_probabilities(params.luck);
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
        let p_held = effective_held_chance(params.base_held_chance, params.held_weight_mult);
        if rng.random_bool(p_held) {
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
        .map(|card| (card, card_bucket_weight(card, params.economy_mult, params.ante_up_weight_mult)))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SpecialCard {
    // unique special cards - have distinct effects
    ReplaceCardSelf, // replaces own card with index with one from deck
    DrawCardSelf, // add new own card, but card is visible to all players
    ReplaceCardCommunity, // replaces selected community card with new card
    RemoveCardCommunity, // remove selected community card without replacement
    DrawCardCommunity, // add new community card
    RevealCard, // reveals selected hole card from opponent
    WithdrawBet, // fold, taking bet back
    AnteUp, // increases blind size for the remainder of the game
    PotMult, // multiplies the current size of the pot
    RaiseBlock, // prevents raising until the next user turn
    SpecialBlock, // prevents special cards from being played until next user turn
    ChipBoost, // gain some chips
    ChipGamble, // chance to gain a significant number of chips or fold and lose half of remaining chips
    Blackjack, // changes game eval to blackjack for 1 round - closest hand cards to 21 wins
    // forces the next drawn community or owner hole card to have one of the following qualities
    DrawHeart,
    DrawSpade,
    DrawDiamond,
    DrawClub,
    DrawFace, // king/queen/jack
    DrawHigh, // 10/j/q/k/a
    DrawLow, // 2/3/4/5/a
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
    Electromagnet, // +10% luck; +30% luck until end of next hand when a special card is discarded
    Recycler, // once per hand (+1 per copy), discarding a consumable special card grants a new random consumable of the same rarity
    ScavengerArm, // grants a reduced-luck draft when losing a contested showdown
    VendingMachine, // stocks 1 (+1 per copy) special card per hand. allows players to pay 0.5x blind to draw 1 card without consuming
    OmniscientEye, // reveals all hole cards to everyone
    DraftStar, // adds 15x blind cost to pot and boosts draft luck by +100% this hand. cant be used outside preflop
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

const CARD_DEFS: [CardDef; ALL_SPECIAL_CARDS.len()] = {
    let mut defs = [DEFAULT_CONSUMABLE; ALL_SPECIAL_CARDS.len()];
    let mut i = 0;
    while i < ALL_SPECIAL_CARDS.len() {
        let card = ALL_SPECIAL_CARDS[i];
        assert!(card as usize == i);
        defs[i] = build_card_def(card);
        i += 1;
    }
    defs
};

struct CardIndexList {
    items: [SpecialCard; ALL_SPECIAL_CARDS.len()],
    len: usize,
}
impl CardIndexList {
    fn as_slice(&self) -> &[SpecialCard] {
        &self.items[..self.len]
    }
}

const ON_EVENT_CARDS: CardIndexList = {
    let mut items = [SpecialCard::ReplaceCardSelf; ALL_SPECIAL_CARDS.len()];
    let mut len = 0;
    let mut i = 0;
    while i < ALL_SPECIAL_CARDS.len() {
        if CARD_DEFS[i].on_event.is_some() {
            items[len] = ALL_SPECIAL_CARDS[i];
            len += 1;
        }
        i += 1;
    }
    CardIndexList { items, len }
};

const GLOBAL_EVENT_CARDS: CardIndexList = {
    let mut items = [SpecialCard::ReplaceCardSelf; ALL_SPECIAL_CARDS.len()];
    let mut len = 0;
    let mut i = 0;
    while i < ALL_SPECIAL_CARDS.len() {
        if CARD_DEFS[i].on_global_event.is_some() {
            items[len] = ALL_SPECIAL_CARDS[i];
            len += 1;
        }
        i += 1;
    }
    CardIndexList { items, len }
};

const HELD_VIEW_CARDS: CardIndexList = {
    let mut items = [SpecialCard::ReplaceCardSelf; ALL_SPECIAL_CARDS.len()];
    let mut len = 0;
    let mut i = 0;
    while i < ALL_SPECIAL_CARDS.len() {
        if CARD_DEFS[i].held_modifier_view.is_some() {
            items[len] = ALL_SPECIAL_CARDS[i];
            len += 1;
        }
        i += 1;
    }
    CardIndexList { items, len }
};

const fn build_card_def(card: SpecialCard) -> CardDef {
    match card {
            SpecialCard::ReplaceCardSelf => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "replace_card_self",
                name: "Replace Hole Card",
                base_description: "Replaces a selected hole card with a random new card, drawn from the deck",
                roles: &[CardRole::Hand],
                target: TargetKind::SelfCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::SelfCard { card_index } = ctx.target else {
                        return Err(GameError::CardIndexInvalid);
                    };
                    let reference_card = ctx.game.players[ctx.player_idx]
                        .cards
                        .get(card_index)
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
                    ctx.game.replace_hole_card(ctx.player_id, card_index, card, ctx.events)?;
                    clear_hole_card_reveals(ctx.game, ctx.player_id, card_index);
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawCardSelf => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_card_self",
                name: "Draw Hole Card",
                base_description: "Draws an additional hole card from the deck. This card is visible to opponents",
                roles: &[CardRole::Hand],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    ctx.game.deal_public_hole_card(ctx.player_id, ctx.events);
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ReplaceCardCommunity => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "replace_card_community",
                name: "Replace Community",
                base_description: "Replace a selected community card with a new card from the deck",
                roles: &[CardRole::Board],
                target: TargetKind::CommunityCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::CommunityCard { card_index } = ctx.target else {
                        return Err(GameError::CardIndexInvalid);
                    };
                    let reference_card = ctx.game.community.last().copied();
                    let card = draw_deck_card(ctx.game, DrawTarget::Community, reference_card, ctx.events);
                    ctx.game.replace_community_card(card_index, card, ctx.events)
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::RemoveCardCommunity => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "remove_card_community",
                name: "Remove Community",
                base_description: "Removes a selected community card",
                roles: &[CardRole::Board],
                target: TargetKind::CommunityCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::CommunityCard { card_index } = ctx.target else {
                        return Err(GameError::CardIndexInvalid);
                    };
                    ctx.game.remove_community_card(card_index, ctx.events)
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawCardCommunity => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_card_community",
                name: "Draw Community Card",
                base_description: "Draws an additional card from the deck, adding it to community cards",
                roles: &[CardRole::Board],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    ctx.game.deal_community_cards(1, None, ctx.events);
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::RevealCard => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "reveal_card",
                name: "Reveal Card",
                base_description: "Reveals a chosen hole card of a selected opponent to you until the end of the current hand",
                roles: &[CardRole::Hand],
                target: TargetKind::OpponentCard,
                stack_mode: StackMode::Separate,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::OpponentCard { target_id, target_idx, card_index } = ctx.target else {
                        return Err(GameError::InvalidTargetPlayer);
                    };
                    let t_p = &mut ctx.game.players[target_idx];
                    if t_p.card_visibility[card_index].contains(&ctx.player_id) {
                        return Err(GameError::CardAlreadyVisible);
                    }
                    t_p.card_visibility[card_index].push(ctx.player_id);
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::RevealCard {
                                target_id,
                                card_index,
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
                            target_id,
                            card_index,
                            public_card: None,
                        },
                        private: true,
                    });
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::WithdrawBet => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "withdraw_bet",
                name: "Withdraw Bet",
                base_description: "Fold, recovering your bet from the pot",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let refund = withdraw_bet(ctx.player_id, ctx.player_idx, ctx.game, ctx.events);
                    ctx.game.players[ctx.player_idx].chips += refund;
                    ctx.game.force_fold_player(ctx.player_idx, ctx.events);
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::PlayerFolded,
                        private: false,
                    });
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::AnteUp => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "ante_up",
                name: "Ante Up",
                base_description: "Permanently increases blind and minimum raise cost and provides a Chip Boost special card on use",
                roles: &[CardRole::Economy],
                stack_mode: StackMode::Effect,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                    give_special_card(SpecialCard::ChipBoost, 1, true, ctx.player_id, ctx.game, ctx.events)
                },
                on_receive_self: Some(|_player_idx, game, _events| {
                    game.special.rounds_since_ante_up = 0;
                    game.special.ante_up_drawn_this_hand = true;
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::PotMult => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "pot_mult",
                name: "Pot Multiplier",
                base_description: "Multiplies player winnings from the pot this hand by 1.5x",
                roles: &[CardRole::Economy],
                stack_mode: StackMode::Effect,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::RaiseBlock => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "raise_block",
                name: "Raise Block",
                base_description: "Prevents raises by all players until your next turn",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::SpecialBlock => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "special_block",
                name: "Special Block",
                base_description: "Prevent all special cards from being played until your next turn",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ChipBoost => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_boost",
                name: "Chip Boost",
                base_description: "Gain chips proportional to the blind cost",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let base_gain = chip_boost_payout(ctx.game);
                    ctx.game.grant_chips(ctx.player_idx, base_gain, false, ctx.events);
                    Ok(())
                },
                describe_in_hand: Some(|game, _, _| {
                    format!("Gain +{} chips on use, scaling with blind cost", chip_boost_payout(game))
                }),
                describe_in_draft: Some(|game| {
                    format!("Gain +{} chips on use, scaling with blind cost", chip_boost_payout(game))
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ChipGamble => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_gamble",
                name: "Chip Gamble",
                base_description: "When used, has a chance to give a significant number of chips. If it fails, lose half of your chips and fold",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    if ctx.game.ctx.rng.random_bool(ctx.game.special.gamble_success_chance()) {
                        let base_gain = chip_gamble_payout(ctx.game);
                        ctx.game.grant_chips(ctx.player_idx, base_gain, false, ctx.events);
                        ctx.game.special.gamble_success_chance *= 0.9;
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
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::PlayerFolded,
                            private: false,
                        });
                    }
                    Ok(())
                },
                describe_in_hand: Some(|game, _, _| {
                    let chips = chip_gamble_payout(game);
                    let pct = (game.special.gamble_success_chance() * 100.0).round() as i32;
                    format!(
                        "{}% chance to gain +{} chips, scaling with blind cost. {}% chance to force you to fold and lose half of your chips",
                        pct,
                        chips,
                        100 - pct
                    )
                }),
                describe_in_draft: Some(|game| {
                    let chips = chip_gamble_payout(game);
                    let pct = (game.special.gamble_success_chance() * 100.0).round() as i32;
                    format!(
                        "{}% chance to gain +{} chips, scaling with blind cost. {}% chance to force you to fold and lose half of your chips",
                        pct,
                        chips,
                        100 - pct
                    )
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::Blackjack => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "blackjack",
                name: "Blackjack",
                base_description: "Changes scoring system to Blackjack for the current hand. Provides a Draw Hole Card special card to all players on use. Only usable in preflop",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                can_use: |game, _| game.round == crate::Round::Preflop,
                on_use: |ctx| {
                    if ctx.game.round != crate::Round::Preflop {
                        return Err(GameError::PreflopOnly);
                    }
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
                    for p in ctx.game.players.iter_mut() {
                        if !p.folded {
                            p.acted = false;
                            p.turn_ended = false;
                        }
                    }
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawHeart => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_heart",
                name: "Draw Heart",
                base_description: "Forces the next drawn card to have the Heart suit",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Heart),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawSpade => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_spade",
                name: "Draw Spade",
                base_description: "Forces the next drawn card to have the Spade suit",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Spade),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawDiamond => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_diamond",
                name: "Draw Diamond",
                base_description: "Forces the next drawn card to have the Diamond suit",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Diamond),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawClub => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_club",
                name: "Draw Club",
                base_description: "Forces the next drawn card to have the Club suit",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Club),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawFace => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_face",
                name: "Draw Face",
                base_description: "Forces the next drawn card to be a face card",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Face),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawHigh => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_high",
                name: "Draw High",
                base_description: "Forces the next drawn card to be a 10 or above",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::High),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawLow => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "draw_low",
                name: "Draw Low",
                base_description: "Forces the next drawn card to be a 5 or below",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.35,
                on_use: |ctx| add_force_draw(ctx, DrawRule::Low),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawHigherThanLast => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_higher_than_last",
                name: "Draw Higher",
                base_description: "Forces the next drawn card to have a rank equal to or higher than the previous draw",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::HigherThanLast),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawLowerThanLast => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_lower_than_last",
                name: "Draw Lower",
                base_description: "Forces the next drawn card to have a rank equal to or lower than the previous draw",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::LowerThanLast),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DrawSameSuitAsLast => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "draw_same_suit_as_last",
                name: "Draw Same Suit",
                base_description: "Forces the next drawn card to be the same suit as the previous draw",
                roles: &[CardRole::Board, CardRole::Hand],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.50,
                on_use: |ctx| add_force_draw(ctx, DrawRule::SameSuitAsLast),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::InvalidateFlush => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "invalidate_flush",
                name: "No Flushes",
                base_description: "Invalidates Flushes for this hand",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::Flush),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::InvalidateStraight => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "invalidate_straight",
                name: "No Straights",
                base_description: "Invalidates Straights for this hand",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::Straight),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::InvalidateThreeOfAKind => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "invalidate_three_of_a_kind",
                name: "No Three of a Kind",
                base_description: "Invalidates Three of a Kinds for this hand",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::ThreeOfAKind),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::InvalidateTwoPair => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "invalidate_two_pair",
                name: "No Two Pair",
                base_description: "Invalidates Two Pairs for this hand",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::TwoPair),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::InvalidateFullHouse => CardDef {
                rarity: SpecialCardRarity::Common,
                id: "invalidate_full_house",
                name: "No Full House",
                base_description: "Invalidates Full Houses for this hand",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Duration,
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                base_weight: 0.40,
                on_use: |ctx| add_invalidate_hand(ctx, HandType::FullHouse),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::Special => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "special",
                name: "Special",
                base_description: "Small chance to obtain when using a special card. Gives multiple special cards on use, exceeding the typical special card limit",
                roles: &[CardRole::Chaos],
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
                on_global_event: Some(|event, game, move_events| {
                    #[cfg(test)]
                    if game.special.suppress_secret_drops {
                        return;
                    }
                    if let GameEvent::SpecialPlayed { player_id, .. } = event {
                        if game.ctx.rng.random_bool(0.005) {
                            let _ = give_special_card(SpecialCard::Special, 1, true, *player_id, game, move_events);
                        }
                    }
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::Discard => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "discard",
                name: "Discard",
                base_description: "Small chance to obtain when discarding a special card. Prevents any more community cards from being drawn this hand",
                roles: &[CardRole::Chaos, CardRole::Board],
                stack_mode: StackMode::Duration,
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
                on_global_event: Some(|event, game, move_events| {
                    #[cfg(test)]
                    if game.special.suppress_secret_drops {
                        return;
                    }
                    if let GameEvent::SpecialDiscarded { player_id, .. } = event {
                        if game.ctx.rng.random_bool(0.01) {
                            let _ = give_special_card(SpecialCard::Discard, 1, true, *player_id, game, move_events);
                        }
                    }
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::HandSwap => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "hand_swap",
                name: "Hand Swap",
                base_description: "Swaps your hand with that of a chosen opponent. Fails if their hand is currently better than yours",
                roles: &[CardRole::Hand],
                target: TargetKind::OpponentPlayer,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::OpponentPlayer { target_id, target_idx: t_idx } = ctx.target else {
                        return Err(GameError::InvalidTargetPlayer);
                    };
                    let target = &ctx.game.players[t_idx];
                    let player = &ctx.game.players[ctx.player_idx];
                    let swap_succeeds = if ctx.game.special.blackjack_active() {
                        evaluate_blackjack_hand(&player.cards) >= evaluate_blackjack_hand(&target.cards)
                    } else {
                        let invalidated = ctx.game.special.invalidated_hands();
                        let target_cards: Vec<ExpandedCard> = [&ctx.game.community[..], &target.cards[..]].concat();
                        let target_hand = Hand::new(&target_cards, &ctx.game.ctx.hand_fns, invalidated, ctx.game.ctx.hand_size);

                        let player_cards: Vec<ExpandedCard> = [&ctx.game.community[..], &player.cards[..]].concat();
                        let player_hand = Hand::new(&player_cards, &ctx.game.ctx.hand_fns, invalidated, ctx.game.ctx.hand_size);

                        player_hand >= target_hand
                    };

                    if swap_succeeds {
                        if ctx.player_idx != t_idx {
                            let (p_ref, t_ref) = if ctx.player_idx < t_idx {
                                let (left, right) = ctx.game.players.split_at_mut(t_idx);
                                (&mut left[ctx.player_idx], &mut right[0])
                            } else {
                                let (left, right) = ctx.game.players.split_at_mut(ctx.player_idx);
                                (&mut right[0], &mut left[t_idx])
                            };
                            std::mem::swap(&mut p_ref.cards, &mut t_ref.cards);
                            std::mem::swap(&mut p_ref.card_visibility, &mut t_ref.card_visibility);
                        }

                        for vis in &mut ctx.game.players[ctx.player_idx].card_visibility {
                            vis.retain(|&id| id != ctx.player_id);
                        }
                        for vis in &mut ctx.game.players[t_idx].card_visibility {
                            vis.retain(|&id| id != target_id);
                        }

                        for m in &mut ctx.game.special.modifiers.active {
                            if let ModifierEffect::RevealCard { target_id: mod_target_id, .. } = &mut m.effect {
                                if *mod_target_id == ctx.player_id {
                                    *mod_target_id = target_id;
                                } else if *mod_target_id == target_id {
                                    *mod_target_id = ctx.player_id;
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
                            action: MoveAction::SwapHands { target_id },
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::Joker => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "joker",
                name: "Joker",
                base_description: "Converts a selected community card into a Joker",
                roles: &[CardRole::Board],
                target: TargetKind::CommunityCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::CommunityCard { card_index } = ctx.target else {
                        return Err(GameError::CardIndexInvalid);
                    };
                    ctx.game.replace_community_card(card_index, ExpandedCard::get_joker(), ctx.events)
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::SpecialSpread => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "special_spread",
                name: "Special Spread",
                base_description: "Deals 3 consumable special cards to you and 1 to all other players, bypassing the special card limit",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::WinnerDraft],
                on_use: |ctx| {
                    let len = ctx.game.players.len();
                    for offset in 0..len {
                        let p_index = (ctx.game.dealer_index + 1 + offset) % len;
                        if ctx.game.players[p_index].folded || ctx.game.player_special_card_limit(p_index) == 0 {
                            continue;
                        }
                        let p_id = ctx.game.players[p_index].id;
                        let count = if p_id == ctx.player_id { 3 } else { 1 };
                        let drawn_cards = SpecialCard::draw_consumable_special_cards(count, p_id, ctx.game);
                        ctx.game.deal_drawn_special_cards(p_index, drawn_cards, None, ctx.events);
                    }
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::RankBoost => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "rank_boost",
                name: "Rank Boost",
                base_description: "Increases the rank of a selected hole or community card by 1",
                roles: &[CardRole::Hand, CardRole::Board],
                target: TargetKind::SelfOrCommunityCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let (is_self_target, card_index) = match ctx.target {
                        ResolvedTarget::SelfCard { card_index } => (true, card_index),
                        ResolvedTarget::CommunityCard { card_index } => (false, card_index),
                        _ => return Err(GameError::CardIndexInvalid),
                    };
                    let target_card = if is_self_target {
                        ctx.game.players[ctx.player_idx]
                            .cards
                            .get_mut(card_index)
                    } else {
                        ctx.game.community.get_mut(card_index)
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
                        let p = &ctx.game.players[ctx.player_idx];
                        let is_public = ctx.game.players.iter().all(|other| p.card_visibility[card_index].contains(&other.id));
                        let public_card = is_public.then(|| crate::api::convert_to_cardview(&p.cards[card_index]));
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::ReplaceHole {
                                index: card_index,
                                public_card,
                            },
                            private: false,
                        });
                    } else {
                        let card = crate::api::convert_to_cardview(&ctx.game.community[card_index]);
                        ctx.events.push(MoveEvent {
                            actor_id: None,
                            action: MoveAction::ReplaceCommunity {
                                index: card_index,
                                card,
                            },
                            private: false,
                        });
                    }
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::SuitMatch => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "suit_match",
                name: "Suit Match",
                base_description: "Changes a selected hole card's suit to match a random other card in your hand",
                roles: &[CardRole::Hand],
                target: TargetKind::SelfCard,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let ResolvedTarget::SelfCard { card_index } = ctx.target else {
                        return Err(GameError::CardIndexInvalid);
                    };
                    let cards = &ctx.game.players[ctx.player_idx].cards;
                    if card_index >= cards.len() {
                        return Err(GameError::CardIndexInvalid);
                    }
                    if !matches!(cards[card_index], ExpandedCard::PlayingCard(_)) {
                        return Err(GameError::InvalidAction);
                    }
                    let other_suits: Vec<Suit> = cards
                        .iter()
                        .enumerate()
                        .filter_map(|(i, c)| {
                            if i != card_index {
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
                    if let ExpandedCard::PlayingCard(card) = &mut ctx.game.players[ctx.player_idx].cards[card_index]
                    {
                        card.suit = chosen_suit;
                    }
                    let p = &ctx.game.players[ctx.player_idx];
                    let is_public = ctx.game.players.iter().all(|other| p.card_visibility[card_index].contains(&other.id));
                    let public_card = is_public.then(|| crate::api::convert_to_cardview(&p.cards[card_index]));
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::ReplaceHole {
                            index: card_index,
                            public_card,
                        },
                        private: false,
                    });
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::RedrawHand => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "redraw_hand",
                name: "Redraw Hand",
                base_description: "Redraws all of the cards in your hand",
                roles: &[CardRole::Hand],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::LossInsurance => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "loss_insurance",
                name: "Loss Insurance",
                base_description: "Refunds 40% of chips spent by you this hand on round loss",
                roles: &[CardRole::Economy],
                stack_mode: StackMode::Effect,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::BetRebate => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "bet_rebate",
                name: "Bet Rebate",
                base_description: "After 3 hands, refunds 20% of all called chips you bet while active",
                roles: &[CardRole::Economy],
                stack_mode: StackMode::Separate,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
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
                            expiry: ModifierExpiry::OnHandStart { count: 3 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ChipStipend => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_stipend",
                name: "Chip Stipend",
                base_description: "Gain 1x blind size at the start of each hand for 4 hands, scaling with ante",
                roles: &[CardRole::Economy],
                stack_mode: StackMode::Separate,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::ChipStipend {
                                player_id: ctx.player_id,
                            },
                            expiry: ModifierExpiry::OnHandStart { count: 4 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
                describe_in_hand: Some(|game, _, _| {
                    format!(
                        "Gain +{} chips at the start of each hand for 4 hands, scaling with blind cost",
                        chip_stipend_payout(game)
                    )
                }),
                describe_in_draft: Some(|game| {
                    format!(
                        "Gain +{} chips at the start of each hand for 4 hands, scaling with blind cost",
                        chip_stipend_payout(game)
                    )
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::Draw => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "draw",
                name: "Draw",
                base_description: "Provides a revealed card to all players and the board, and 3 to you",
                roles: &[CardRole::Chaos, CardRole::Hand, CardRole::Board],
                on_use: |ctx| {
                    for _ in 0..3 {
                        ctx.game.deal_public_hole_card(ctx.player_id, ctx.events);
                    }

                    let other_player_ids: Vec<usize> = ctx
                        .game
                        .players
                        .iter()
                        .filter(|p| p.id != ctx.player_id && !p.folded)
                        .map(|p| p.id)
                        .collect();
                    for target_id in other_player_ids {
                        ctx.game.deal_public_hole_card(target_id, ctx.events);
                    }

                    ctx.game.deal_community_cards(1, None, ctx.events);
                    Ok(())
                },
                on_global_event: Some(|event, game, move_events| {
                    #[cfg(test)]
                    if game.special.suppress_secret_drops {
                        return;
                    }
                    if let GameEvent::CardDrawn { target: DrawTarget::Hole { player_id } } = event {
                        if game.ctx.special_card_limit > 0 && game.ctx.rng.random_bool(0.002) {
                            let _ = give_special_card(SpecialCard::Draw, 1, true, *player_id, game, move_events);
                        }
                    }
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ExtraSlot => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "extra_slot",
                name: "Extra Slot",
                base_description: "Permanently increases your special card capacity by 1",
                roles: &[CardRole::Chaos],
                stack_mode: StackMode::Effect,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    ctx.game.special.add_extra_special_capacity(ctx.player_id, 1);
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
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::ChipSapling => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "chip_sapling",
                name: "Chip Sapling",
                base_description: "Grants a decreasing number of chips at the start of each hand",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                on_event: Some(|event, owner_idx, _copy_count, game, move_events| {
                    if !matches!(event, GameEvent::HandStarted)
                        || game.players[owner_idx].folded
                        || game.players[owner_idx].chips == 0
                    {
                        return;
                    }
                    sync_player_sapling_payouts(game, owner_idx);
                    let player_id = game.players[owner_idx].id;
                    let base_payout: i32 = game
                        .special
                        .sapling_tenths(player_id)
                        .iter()
                        .map(|&tenths| sapling_payout_for_tenths(game, tenths))
                        .sum();
                    game.grant_chips(owner_idx, base_payout, false, move_events);
                    if let Some(tenths_list) = game.special.sapling_multipliers_tenths.get_mut(&player_id) {
                        for tenths in tenths_list {
                            *tenths = tenths
                                .saturating_sub(SAPLING_DECAY_TENTHS)
                                .max(SAPLING_MIN_TENTHS);
                        }
                    }
                }),
                on_receive_self: Some(|player_idx, game, _move_events| {
                    sync_player_sapling_payouts(game, player_idx);
                }),
                on_discard_self: Some(|player_idx, _card_index, copy_ordinal, game, _move_events| {
                    let player_id = game.players[player_idx].id;
                    let post_discard_count = game.players[player_idx].count_special(SpecialCard::ChipSapling);
                    let pre_discard_count = post_discard_count + 1;
                    let entry = game
                        .special
                        .sapling_multipliers_tenths
                        .entry(player_id)
                        .or_default();
                    if entry.len() < pre_discard_count {
                        entry.resize(pre_discard_count, SAPLING_INITIAL_TENTHS);
                    }
                    if copy_ordinal < entry.len() {
                        entry.remove(copy_ordinal);
                    }
                    entry.truncate(post_discard_count);
                    if entry.is_empty() {
                        game.special.sapling_multipliers_tenths.remove(&player_id);
                    }
                }),
                describe_in_hand: Some(|game, player_idx, slot_idx| {
                    let player = &game.players[player_idx];
                    let sapling_ordinal = player.special_cards[..slot_idx]
                        .iter()
                        .filter(|&&c| c == SpecialCard::ChipSapling)
                        .count();
                    let tenths = game
                        .special
                        .sapling_tenths(player.id)
                        .get(sapling_ordinal)
                        .copied()
                        .unwrap_or(SAPLING_INITIAL_TENTHS);
                    sapling_describe_from_tenths(game, tenths)
                }),
                describe_in_draft: Some(|game| sapling_describe_from_tenths(game, SAPLING_INITIAL_TENTHS)),
                held_modifier_view: Some(|game, player_idx, copy_count| {
                    let player_id = game.players[player_idx].id;
                    let sapling_tenths = game.special.sapling_tenths(player_id);
                    let mut total_chips = 0i32;
                    let mut next_total_chips = 0i32;
                    for i in 0..copy_count {
                        let tenths = sapling_tenths
                            .get(i)
                            .copied()
                            .unwrap_or(SAPLING_INITIAL_TENTHS);
                        let next_tenths = tenths
                            .saturating_sub(SAPLING_DECAY_TENTHS)
                            .max(SAPLING_MIN_TENTHS);
                        total_chips = total_chips.saturating_add(sapling_payout_for_tenths(game, tenths));
                        next_total_chips = next_total_chips.saturating_add(sapling_payout_for_tenths(game, next_tenths));
                    }
                    let decrease = total_chips.saturating_sub(next_total_chips);
                    let min_chips = min_sapling_payout(game).saturating_mul(copy_count as i32);
                    let description = if decrease <= 0 || total_chips <= min_chips {
                        format!("Grants +{} chips at the start of each hand (minimum)", total_chips)
                    } else {
                        format!(
                            "Grants +{} chips at the start of each hand. Decreases by {} every hand down to +{}",
                            total_chips, decrease, min_chips
                        )
                    };
                    Some(ActiveModifierView {
                        id: "modifier-held_chip_sapling-0".to_string(),
                        name: format!("Chip Sapling (+{} chips)", total_chips),
                        description,
                        duration: "Duration: While Held".to_string(),
                        icon: "chip_sapling".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::IncomeBoost => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "income_boost",
                name: "Income Boost",
                base_description: "Increases all chip gain",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    income_boost_percent: INCOME_BOOST_PERCENT_PER_COPY,
                    ..PassiveBonuses::DEFAULT
                },
                held_modifier_view: Some(|_game, _player_idx, copy_count| {
                    let pct = copy_count * INCOME_BOOST_PERCENT_PER_COPY;
                    Some(ActiveModifierView {
                        id: "modifier-held_income_boost-0".to_string(),
                        name: format!("Income Boost (+{}%)", pct),
                        description: format!("Increases all chip gains by {}%", pct),
                        duration: "Duration: While Held".to_string(),
                        icon: "income_boost".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::CowboyHat => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "cowboy_hat",
                name: "Cowboy Hat",
                base_description: "Grants chips when you reach showdown",
                roles: &[CardRole::Economy],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                    if let GameEvent::ShowdownResolved { reached_showdown: true, .. } = event {
                        if !game.players[owner_idx].folded && game.players[owner_idx].chips > 0 {
                            let single_hat_payout = cowboy_hat_payout(game);
                            if single_hat_payout > 0 {
                                let base_payout = single_hat_payout.saturating_mul(copy_count as i32);
                                game.grant_chips(owner_idx, base_payout, true, move_events);
                            }
                        }
                    }
                }),
                describe_in_hand: Some(|game, _, _| {
                    format!(
                        "Grants +{} chips when you reach showdown, scaling with blind cost",
                        cowboy_hat_payout(game)
                    )
                }),
                describe_in_draft: Some(|game| {
                    format!(
                        "Grants +{} chips when you reach showdown, scaling with blind cost",
                        cowboy_hat_payout(game)
                    )
                }),
                held_modifier_view: Some(|game, _player_idx, copy_count| {
                    let chips = cowboy_hat_payout(game).saturating_mul(copy_count as i32);
                    Some(ActiveModifierView {
                        id: "modifier-held_cowboy_hat-0".to_string(),
                        name: format!("Cowboy Hat (+{} chips)", chips),
                        description: format!("Grants +{} chips when you reach showdown", chips),
                        duration: "Duration: While Held".to_string(),
                        icon: "cowboy_hat".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::Photocopier => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "photocopier",
                name: "Photocopier",
                base_description: "At the start of each hand, attempts to copy a random owned consumable special card. Success rate decreases with rarity",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                on_event: Some(|event, owner_idx, _copy_count, game, move_events| {
                    if !matches!(event, GameEvent::HandStarted) || game.players[owner_idx].folded {
                        return;
                    }
                    let copier_slots: Vec<usize> = game.players[owner_idx]
                        .special_cards
                        .iter()
                        .enumerate()
                        .filter_map(|(slot_idx, &c)| (c == SpecialCard::Photocopier).then_some(slot_idx))
                        .collect();
                    if copier_slots.is_empty() {
                        return;
                    }
                    let player_limit = game.player_special_card_limit(owner_idx);
                    if game.players[owner_idx].special_cards.len() >= player_limit {
                        return;
                    }
                    let consumables: Vec<SpecialCard> = game.players[owner_idx]
                        .special_cards
                        .iter()
                        .copied()
                        .filter(|c| c.is_consumable())
                        .collect();
                    if consumables.is_empty() {
                        return;
                    }

                    let player_id = game.players[owner_idx].id;
                    for copier_slot in copier_slots {
                        if game.players[owner_idx].special_cards.len() >= player_limit {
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
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::FiveLeafClover => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "five_leaf_clover",
                name: "5 Leaf Clover",
                base_description: "Lucky",
                roles: &[CardRole::Economy, CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    luck_percent: CLOVER_LUCK_PERCENT_PER_COPY,
                    ..PassiveBonuses::DEFAULT
                },
                held_modifier_view: Some(|_game, _player_idx, copy_count| {
                    let pct = copy_count * CLOVER_LUCK_PERCENT_PER_COPY;
                    Some(ActiveModifierView {
                        id: "modifier-held_five_leaf_clover-0".to_string(),
                        name: format!("5 Leaf Clover (+{}%)", pct),
                        description: format!("Increases your special card luck by {}%", pct),
                        duration: "Duration: While Held".to_string(),
                        icon: "five_leaf_clover".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::Overdrafter => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "overdrafter",
                name: "Overdrafter",
                base_description: "Increases your draft size by 2 cards",
                roles: &[CardRole::Economy, CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    extra_draft_options: OVERDRAFTER_EXTRA_OPTIONS_PER_COPY,
                    ..PassiveBonuses::DEFAULT
                },
                held_modifier_view: Some(|_game, _player_idx, copy_count| {
                    let extra_options = copy_count * OVERDRAFTER_EXTRA_OPTIONS_PER_COPY;
                    Some(ActiveModifierView {
                        id: "modifier-held_overdrafter-0".to_string(),
                        name: format!("Overdrafter (+{})", extra_options),
                        description: format!("Increases your draft size by {} cards", extra_options),
                        duration: "Duration: While Held".to_string(),
                        icon: "overdrafter".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::PermanentMagnet => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "permanent_magnet",
                name: "Permanent Magnet",
                base_description: "Greatly increases your chance to find held special cards",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    held_weight_percent: PERMANENT_MAGNET_PERCENT_PER_COPY,
                    ..PassiveBonuses::DEFAULT
                },
                held_modifier_view: Some(|_game, _player_idx, copy_count| {
                    let pct = copy_count * PERMANENT_MAGNET_PERCENT_PER_COPY;
                    Some(ActiveModifierView {
                        id: "modifier-held_permanent_magnet-0".to_string(),
                        name: format!("Permanent Magnet (+{}%)", pct),
                        description: format!("Increases your chance to find held special cards by {}%", pct),
                        duration: "Duration: While Held".to_string(),
                        icon: "permanent_magnet".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::SpecialRefunder => CardDef {
                rarity: SpecialCardRarity::Uncommon,
                id: "special_refunder",
                name: "Special Refunder",
                base_description: "15% chance to return a used special card",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                    if let GameEvent::SpecialPlayed { player_id, card } = event {
                        if game.players[owner_idx].id == *player_id && card.is_consumable() {
                            let chance = special_refunder_chance(copy_count);
                            if game.ctx.rng.random_bool(chance) {
                                let _ = give_special_card(*card, 1, true, *player_id, game, move_events);
                            }
                        }
                    }
                }),
                held_modifier_view: Some(|_game, _player_idx, copy_count| {
                    let pct = (special_refunder_chance(copy_count) * 100.0).round() as usize;
                    Some(ActiveModifierView {
                        id: "modifier-held_special_refunder-0".to_string(),
                        name: format!("Special Refunder ({}%)", pct),
                        description: format!("{}% chance to return a used special card", pct),
                        duration: "Duration: While Held".to_string(),
                        icon: "special_refunder".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::Electromagnet => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "electromagnet",
                name: "Electromagnet",
                base_description: "Magnetises when discarding a special card, granting +30% luck until the end of the next round",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    luck_percent: ELECTROMAGNET_PASSIVE_LUCK_PERCENT,
                    ..PassiveBonuses::DEFAULT
                },
                on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                    if let GameEvent::SpecialDiscarded { player_id, .. } = event {
                        if game.players[owner_idx].id == *player_id {
                            game.special.modifiers.combine_or_add_modifiers(
                                Modifier {
                                    effect: ModifierEffect::ElectromagnetBoost {
                                        player_id: *player_id,
                                        bonus_percent: copy_count * ELECTROMAGNET_DISCARD_LUCK_PERCENT,
                                    },
                                    expiry: ModifierExpiry::OnHandEnd { count: 2 },
                                    source: vec![*player_id],
                                },
                                StackMode::Effect,
                            );
                        }
                    }
                }),
                held_modifier_view: Some(|game, player_idx, copy_count| {
                    let owner_id = game.players[player_idx].id;
                    let boost_percent: usize = game
                        .special
                        .active_modifiers()
                        .iter()
                        .filter_map(|m| match m.effect {
                            ModifierEffect::ElectromagnetBoost {
                                player_id,
                                bonus_percent,
                            } if player_id == owner_id => Some(bonus_percent),
                            _ => None,
                        })
                        .sum();
                    let total_pct = copy_count * ELECTROMAGNET_PASSIVE_LUCK_PERCENT + boost_percent;
                    let discard_pct = copy_count * ELECTROMAGNET_DISCARD_LUCK_PERCENT;
                    let icon = if boost_percent > 0 {
                        "electromagnet_active"
                    } else {
                        "electromagnet"
                    };
                    Some(ActiveModifierView {
                        id: "modifier-held_electromagnet-0".to_string(),
                        name: format!("Electromagnet (+{}%)", total_pct),
                        description: format!(
                            "Magnetises when discarding a special card, granting +{}% luck until the end of the next round",
                            discard_pct
                        ),
                        duration: "Duration: While Held".to_string(),
                        icon: icon.to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::Recycler => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "recycler",
                name: "Recycler",
                base_description: "Allows you to recycle a consumable special card into another of equal rarity once per hand by discarding (+1 recycle per copy)",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    recycles_per_hand: 1,
                    ..PassiveBonuses::DEFAULT
                },
                on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                    let GameEvent::SpecialDiscarded {
                        player_id,
                        card,
                        card_index,
                        ..
                    } = *event
                    else {
                        return;
                    };
                    if game.players[owner_idx].id != player_id || !card.is_consumable() {
                        return;
                    }
                    let used = game
                        .special
                        .recycler_uses_this_hand
                        .get(&player_id)
                        .copied()
                        .unwrap_or(0);
                    let player_limit = game.player_special_card_limit(owner_idx);
                    if copy_count > used
                        && !game.players[owner_idx].folded
                        && game.players[owner_idx].special_cards.len() < player_limit
                    {
                        let target_rarity = card.rarity();
                        let pool: Vec<SpecialCard> = ALL_SPECIAL_CARDS
                            .iter()
                            .copied()
                            .filter(|&c| c.is_consumable() && c.rarity() == target_rarity && c != card)
                            .collect();
                        if !pool.is_empty() {
                            let picked_idx = game.ctx.rng.random_range(0..pool.len());
                            let drawn = pool[picked_idx];
                            let insert_idx = card_index.min(game.players[owner_idx].special_cards.len());
                            game.players[owner_idx].special_cards.insert(insert_idx, drawn);
                            on_event(
                                GameEvent::SpecialReceived {
                                    player_id,
                                    card: drawn,
                                },
                                game,
                                move_events,
                            );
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
                }),
                describe_in_hand: Some(|game, player_idx, _| {
                    format!(
                        "Allows you to recycle a consumable special card into another of equal rarity once per hand by discarding (+1 recycle per copy) ({} remaining)",
                        player_recycles_remaining(game, player_idx)
                    )
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::ScavengerArm => CardDef {
                rarity: SpecialCardRarity::Rare,
                id: "scavenger_arm",
                name: "Scavenger Arm",
                base_description: "Provides access to an inferior special card draft when losing a showdown",
                roles: &[CardRole::Economy, CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                passive: PassiveBonuses {
                    loser_draft: Some(LoserDraftBonus {
                        base_options: 2,
                        extra_options_per_copy: 1,
                        base_luck_mult: SCAVENGER_BASE_LUCK_MULT,
                        luck_step_per_copy: SCAVENGER_LUCK_STEP_PER_COPY,
                    }),
                    ..PassiveBonuses::DEFAULT
                },
                held_modifier_view: Some(|game, player_idx, _copy_count| {
                    let player_id = game.players[player_idx].id;
                    let options = player_scavenger_draft_size(game, player_id);
                    let luck_percent = (player_scavenger_draft_luck_multiplier(game, player_id) * 100.0).round() as usize;
                    Some(ActiveModifierView {
                        id: "modifier-held_scavenger_arm-0".to_string(),
                        name: "Scavenger Arm".to_string(),
                        description: format!(
                            "When losing a showdown, draft from {} special cards at {}% luck",
                            options, luck_percent
                        ),
                        duration: "Duration: While Held".to_string(),
                        icon: "scavenger_arm".to_string(),
                        is_held: true,
                        clears_on_hand_end: false,
                        is_personal: true,
                    })
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::VendingMachine => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "vending_machine",
                name: "Vending Machine",
                base_description: "Pay 0.5x blind cost to draw a random consumable special card from stock. Stock increases by 1 per hand",
                roles: &[CardRole::Economy, CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft],
                usable_held: true,
                play_animation: PlayAnimation::Click,
                can_use: can_use_vending_machine,
                on_use: |ctx| {
                    let stock = ctx.game.special.vending_stock(ctx.player_id);
                    if stock == 0 {
                        return Err(GameError::VendingOutOfStock);
                    }
                    let cost = vending_machine_cost(ctx.game);
                    let p = &ctx.game.players[ctx.player_idx];
                    if p.chips < cost || (cost > 0 && p.round_bet < ctx.game.bet && p.chips <= cost) {
                        return Err(GameError::NotEnoughChips);
                    }
                    let limit = ctx.game.player_special_card_limit(ctx.player_idx);
                    if ctx.game.players[ctx.player_idx].special_cards.len() >= limit {
                        return Err(GameError::SpecialCardsFull);
                    }
                    ctx.game.players[ctx.player_idx].chips -= cost;
                    ctx.game.special.set_vending_stock(ctx.player_id, stock - 1);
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
                    let drawn = SpecialCard::draw_consumable_special_cards(1, ctx.player_id, ctx.game);
                    ctx.game.deal_drawn_special_cards(ctx.player_idx, drawn, Some(ctx.self_idx), ctx.events);
                    Ok(())
                },
                on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                    if let GameEvent::HandStarted = event {
                        if !game.players[owner_idx].folded {
                            let player_id = game.players[owner_idx].id;
                            let current = game.special.vending_stock(player_id);
                            game.special.set_vending_stock(player_id, current.saturating_add(copy_count));
                        }
                    }
                }),
                on_receive_self: Some(|player_idx, game, _move_events| {
                    let player_id = game.players[player_idx].id;
                    let current = game.special.vending_stock(player_id);
                    game.special.set_vending_stock(player_id, current.saturating_add(1));
                }),
                on_discard_self: Some(|player_idx, _card_index, _copy_ordinal, game, _move_events| {
                    let player_id = game.players[player_idx].id;
                    if !game.players[player_idx].special_cards.contains(&SpecialCard::VendingMachine) {
                        game.special.set_vending_stock(player_id, 0);
                    }
                }),
                describe_in_hand: Some(|game, player_idx, _| {
                    let cost = vending_machine_cost(game);
                    let stock = game.special.vending_stock(game.players[player_idx].id);
                    format!(
                        "Pay {} chips to draw a random consumable special card from stock. Stock increases by 1 per hand ({} stock)",
                        cost, stock
                    )
                }),
                describe_in_draft: Some(|game| {
                    format!(
                        "Pay {} chips to draw a random consumable special card from stock. Stock increases by 1 per hand",
                        vending_machine_cost(game)
                    )
                }),
                ..DEFAULT_HELD
            },
            SpecialCard::OmniscientEye => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "omniscient_eye",
                name: "Omniscient Eye",
                base_description: "Reveals all hole cards to everyone",
                roles: &[CardRole::Hand, CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                on_use: |ctx| {
                    let all_player_ids: Vec<usize> = ctx.game.players.iter().map(|p| p.id).collect();
                    for p in &mut ctx.game.players {
                        if p.folded {
                            continue;
                        }
                        let target_id = p.id;
                        for (card_index, vis) in p.card_visibility.iter_mut().enumerate() {
                            *vis = all_player_ids.clone();
                            let public_card = Some(crate::api::convert_to_cardview(&p.cards[card_index]));
                            ctx.events.push(MoveEvent {
                                actor_id: Some(ctx.player_id),
                                action: MoveAction::RevealCard {
                                    target_id,
                                    card_index,
                                    public_card,
                                },
                                private: false,
                            });
                        }
                    }
                    Ok(())
                },
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::DraftStar => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "draft_star",
                name: "Draft Star",
                base_description: "Adds 15x blind cost to the pot and boosts draft luck by +100% this hand. Only usable in preflop",
                roles: &[CardRole::Economy, CardRole::Chaos],
                stack_mode: StackMode::Effect,
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                can_use: |game, _| game.round == crate::Round::Preflop,
                on_use: |ctx| {
                    if ctx.game.round != crate::Round::Preflop {
                        return Err(GameError::PreflopOnly);
                    }
                    let bonus = draft_star_pot_bonus(ctx.game);
                    ctx.game.add_pot_bonus(bonus);
                    if bonus > 0 {
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::AddPot { amount: bonus },
                            private: false,
                        });
                    }
                    ctx.game.special.modifiers.combine_or_add_modifiers(
                        Modifier {
                            effect: ModifierEffect::DraftLuckBoost { bonus_percent: DRAFT_STAR_LUCK_BONUS_PERCENT },
                            expiry: ModifierExpiry::OnHandEnd { count: 1 },
                            source: vec![ctx.player_id],
                        },
                        ctx.stack_mode,
                    );
                    Ok(())
                },
                describe_in_hand: Some(|game, _, _| {
                    format!(
                        "Adds +{} chips to the pot and boosts draft luck by +100% this hand. Only usable in preflop",
                        draft_star_pot_bonus(game)
                    )
                }),
                describe_in_draft: Some(|game| {
                    format!(
                        "Adds +{} chips to the pot and boosts draft luck by +100% this hand. Only usable in preflop",
                        draft_star_pot_bonus(game)
                    )
                }),
                ..DEFAULT_CONSUMABLE
            },
            SpecialCard::CardMimic => CardDef {
                rarity: SpecialCardRarity::Legendary,
                id: "card_mimic",
                name: "Card Mimic",
                base_description: "Grants a copy of the last consumable special card played this game",
                roles: &[CardRole::Chaos],
                pools: &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst],
                play_animation: PlayAnimation::None,
                consumes_on_use: false,
                tracks_as_last_consumable: false,
                can_use: |game, _| game.special.last_played_consumable.is_some(),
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
                describe_in_hand: Some(|game, _, _| match game.special.last_played_consumable {
                    Some(copied) => format!("Gain a copy of the last special card played ({})", copied.def().name),
                    None => "Gain a copy of the last special card played".to_string(),
                }),
                describe_in_draft: Some(|game| match game.special.last_played_consumable {
                    Some(copied) => format!("Gain a copy of the last special card played ({})", copied.def().name),
                    None => "Gain a copy of the last special card played".to_string(),
                }),
                ..DEFAULT_CONSUMABLE
            },
        }
}

impl SpecialCard {
    pub(crate) fn def(self) -> &'static CardDef {
        &CARD_DEFS[self as usize]
    }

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
        self.def().usable_held
    }

    pub(crate) fn is_private_play(self) -> bool {
        self.def().play_animation != PlayAnimation::Center
    }

    pub(crate) fn has_role(self, role: CardRole) -> bool {
        self.def().roles.contains(&role)
    }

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

        let target = match def.target {
            TargetKind::None => ResolvedTarget::None,
            TargetKind::SelfCard => {
                let c_index = card_index.ok_or(GameError::CardIndexInvalid)?;
                check_player_owns_card(player_idx, c_index, game)?;
                ResolvedTarget::SelfCard { card_index: c_index }
            }
            TargetKind::CommunityCard => {
                let c_index = card_index.ok_or(GameError::CardIndexInvalid)?;
                if c_index >= game.community.len() {
                    return Err(GameError::CardIndexInvalid);
                }
                ResolvedTarget::CommunityCard { card_index: c_index }
            }
            TargetKind::SelfOrCommunityCard => match target_id {
                Some(t_id) if t_id == player_id => {
                    let c_index = card_index.ok_or(GameError::CardIndexInvalid)?;
                    check_player_owns_card(player_idx, c_index, game)?;
                    ResolvedTarget::SelfCard { card_index: c_index }
                }
                None => {
                    let c_index = card_index.ok_or(GameError::CardIndexInvalid)?;
                    if c_index >= game.community.len() {
                        return Err(GameError::CardIndexInvalid);
                    }
                    ResolvedTarget::CommunityCard { card_index: c_index }
                }
                Some(_) => return Err(GameError::InvalidTargetPlayer),
            },
            TargetKind::OpponentPlayer => {
                let t_id = target_id.filter(|&id| id != player_id).ok_or(GameError::InvalidTargetPlayer)?;
                let t_idx = game.get_player_index(t_id).map_err(|_| GameError::InvalidTargetPlayer)?;
                if game.players[t_idx].folded {
                    return Err(GameError::InvalidTargetPlayer);
                }
                ResolvedTarget::OpponentPlayer { target_id: t_id, target_idx: t_idx }
            }
            TargetKind::OpponentCard => {
                let t_id = target_id.filter(|&id| id != player_id).ok_or(GameError::InvalidTargetPlayer)?;
                let t_idx = game.get_player_index(t_id).map_err(|_| GameError::InvalidTargetPlayer)?;
                if game.players[t_idx].folded {
                    return Err(GameError::InvalidTargetPlayer);
                }
                let c_index = card_index.ok_or(GameError::CardIndexInvalid)?;
                check_player_owns_card(t_idx, c_index, game)?;
                ResolvedTarget::OpponentCard { target_id: t_id, target_idx: t_idx, card_index: c_index }
            }
        };

        (def.on_use)(UseContext {
            player_id,
            player_idx,
            self_idx,
            target,
            stack_mode: def.stack_mode,
            game,
            events,
        })?;
        
        if self.is_consumable() {
            if def.consumes_on_use {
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
    pub(crate) fn discard_card(&self, player_id: usize, card_index: usize, copy_ordinal: usize, game: &mut Game, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        on_event(
            GameEvent::SpecialDiscarded {
                player_id,
                card: *self,
                card_index,
                copy_ordinal,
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
        Self::draw_standard_special_cards(count, player_id, true, game)
    }

    pub(crate) fn draw_consumable_special_cards(count: usize, player_id: usize, game: &mut Game) -> Vec<SpecialCard> {
        Self::draw_standard_special_cards(count, player_id, false, game)
    }

    fn draw_standard_special_cards(count: usize, player_id: usize, allow_held: bool, game: &mut Game) -> Vec<SpecialCard> {
        let params = standard_draw_params(game, player_id, allow_held);
        let active_players = game.players.iter().filter(|p| !p.folded).count().max(1);

        let mut cards_drawn: Vec<SpecialCard> = Vec::with_capacity(count);
        for _ in 0..count {
            let pity_chance = ante_up_pity_chance(game.special.rounds_since_ante_up, active_players, game.endless_mode);
            let drawn_card = if pity_chance >= 1.0 || (pity_chance > 0.0 && game.ctx.rng.random_bool(pity_chance)) {
                Some(SpecialCard::AnteUp)
            } else {
                roll_card_from_pool(params, &[], &mut game.ctx.rng)
            };

            if let Some(drawn_card) = drawn_card {
                if drawn_card == SpecialCard::AnteUp {
                    game.special.rounds_since_ante_up = 0;
                    game.special.ante_up_drawn_this_hand = true;
                }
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
        let params = draft_draw_params(game, pot_factor, draft_luck_scale, player_id);

        let total_available = ALL_SPECIAL_CARDS
            .iter()
            .filter(|c| c.in_pool(CardPool::WinnerDraft))
            .count();
        let target_count = count.min(total_available);
        let mut chosen = Vec::with_capacity(target_count);

        for _ in 0..target_count {
            let Some(card) = roll_card_from_pool(params, &chosen, &mut game.ctx.rng) else {
                break;
            };
            chosen.push(card);
        }

        chosen
    }
}

fn format_multiplier(raw: f64) -> String {
    let rounded = (raw * 100.0).round() / 100.0;
    let formatted = format!("{:.2}", rounded);
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn format_expanded_card_name(card: Option<&ExpandedCard>) -> String {
    let Some(card) = card else {
        return "Blank Card".to_string();
    };
    match card {
        ExpandedCard::Unmarked => "Blank Card".to_string(),
        ExpandedCard::Joker(_) => "Joker".to_string(),
        ExpandedCard::PlayingCard(c) => {
            let rank_name = match c.rank {
                Rank::None => return "Blank Card".to_string(),
                Rank::Two => "2",
                Rank::Three => "3",
                Rank::Four => "4",
                Rank::Five => "5",
                Rank::Six => "6",
                Rank::Seven => "7",
                Rank::Eight => "8",
                Rank::Nine => "9",
                Rank::Ten => "10",
                Rank::Jack => "Jack",
                Rank::Queen => "Queen",
                Rank::King => "King",
                Rank::Ace => "Ace",
            };
            let suit_name = match c.suit {
                Suit::Spades => Some("Spades"),
                Suit::Clubs => Some("Clubs"),
                Suit::Hearts => Some("Hearts"),
                Suit::Diamonds => Some("Diamonds"),
                Suit::Suitless => None,
            };
            match suit_name {
                Some(suit) => format!("{} of {}", rank_name, suit),
                None => rank_name.to_string(),
            }
        }
    }
}

fn hand_type_key(hand: HandType) -> &'static str {
    match hand {
        HandType::None => "none",
        HandType::HighCard => "high_card",
        HandType::Pair => "pair",
        HandType::TwoPair => "two_pair",
        HandType::ThreeOfAKind => "three_of_a_kind",
        HandType::Straight => "straight",
        HandType::Flush => "flush",
        HandType::FullHouse => "full_house",
        HandType::FourOfAKind => "four_of_a_kind",
        HandType::StraightFlush => "straight_flush",
        HandType::RoyalFlush => "royal_flush",
    }
}

fn format_modifier_duration(expiry: ModifierExpiry) -> String {
    match expiry {
        ModifierExpiry::OnGameEnd => "Duration: Game".to_string(),
        ModifierExpiry::OnCardDraw { count } => {
            format!("Duration: {} Draw{}", count, if count != 1 { "s" } else { "" })
        }
        ModifierExpiry::OnPlayerTurn { count, .. } => format!(
            "Duration: {} Turn Rotation{}",
            count,
            if count != 1 { "s" } else { "" }
        ),
        ModifierExpiry::OnHandStart { count } => {
            format!("Duration: {} Hand{}", count, if count != 1 { "s" } else { "" })
        }
        ModifierExpiry::OnHandEnd { count } => {
            format!("Duration: {} Hand{}", count, if count != 1 { "s" } else { "" })
        }
    }
}

fn modifier_clears_on_hand_end(expiry: ModifierExpiry) -> bool {
    matches!(expiry, ModifierExpiry::OnHandEnd { count } if count <= 1)
        || matches!(expiry, ModifierExpiry::OnHandStart { count } if count <= 1)
        || matches!(expiry, ModifierExpiry::OnPlayerTurn { .. })
}

fn build_modifier_view(
    game: &Game,
    viewer_id: Option<usize>,
    total_pot: i32,
    m: &Modifier,
    type_counts: &mut HashMap<String, usize>,
) -> Option<ActiveModifierView> {
    let allowed = match viewer_id {
        Some(vid) => m.effect.is_visible(vid),
        None => m.effect.is_public(),
    };
    if !allowed {
        return None;
    }

    let (name, description, type_key, icon) = match m.effect {
        ModifierEffect::RaisesBlocked => (
            "Raise Block".to_string(),
            "Raises are prevented".to_string(),
            "raises_blocked".to_string(),
            "raise_block".to_string(),
        ),
        ModifierEffect::SpecialsBlocked => (
            "Special Block".to_string(),
            "Special cards cannot be played".to_string(),
            "specials_blocked".to_string(),
            "special_block".to_string(),
        ),
        ModifierEffect::BlackjackScoring => (
            "Blackjack Scoring".to_string(),
            "Closest hand sum to 21 wins".to_string(),
            "blackjack_scoring".to_string(),
            "blackjack".to_string(),
        ),
        ModifierEffect::PotMultiplier { multiplier } => {
            let val = format_multiplier(multiplier);
            let multiplied_pot = ((total_pot as f64) * multiplier).round() as i32;
            (
                format!("Pot Multiplier ({}x)", val),
                format!(
                    "Multiplies all pot gains by {}x, making the pot contain {} effective chips",
                    val, multiplied_pot
                ),
                "pot_multiplier".to_string(),
                "pot_mult".to_string(),
            )
        }
        ModifierEffect::AnteMultiplier { multiplier, .. } => {
            let val = format_multiplier(multiplier);
            (
                format!("Ante Multiplier ({}x)", val),
                format!("Multiplies minimum bets and blinds by {}x.", val),
                "ante_multiplier".to_string(),
                "ante_up".to_string(),
            )
        }
        ModifierEffect::RevealCard {
            target_id,
            card_index,
            viewer_id: revealer_id,
        } => {
            let vid = viewer_id?;
            let revealed_card = game
                .players
                .iter()
                .find(|p| p.id == target_id)
                .and_then(|p| p.cards.get(card_index));
            let card_name = format_expanded_card_name(revealed_card);
            let description = if revealer_id == vid {
                format!("Revealed [[player:{}]]'s {}", target_id, card_name)
            } else if target_id == vid {
                format!("Your {} was revealed by [[player:{}]]", card_name, revealer_id)
            } else {
                format!(
                    "[[player:{}]]'s {} was revealed by [[player:{}]]",
                    target_id, card_name, revealer_id
                )
            };
            (
                "Reveal Card".to_string(),
                description,
                format!("reveal_card-{}-{}-{}", target_id, card_index, revealer_id),
                "reveal_card".to_string(),
            )
        }
        ModifierEffect::LossInsurance { rebate_rate, .. } => {
            let pct = (rebate_rate * 100.0).round() as i32;
            (
                format!("Loss Insurance ({}%)", pct),
                format!("Refunds {}% of lost chips on fold or showdown loss", pct),
                "loss_insurance".to_string(),
                "loss_insurance".to_string(),
            )
        }
        ModifierEffect::BetRebate {
            rebate_rate,
            accumulated_bet,
            ..
        } => {
            let pct = (rebate_rate * 100.0).round() as i32;
            (
                format!("Bet Rebate ({}%)", pct),
                format!(
                    "Refunds {}% of called chips bet while active at hand start on expiry ({} chips total)",
                    pct, accumulated_bet
                ),
                "bet_rebate".to_string(),
                "bet_rebate".to_string(),
            )
        }
        ModifierEffect::ChipStipend { .. } => {
            let chips = chip_stipend_payout(game);
            (
                format!("Chip Stipend (+{} chips)", chips),
                format!("Grants {} chips at the start of each hand", chips),
                "chip_stipend".to_string(),
                "chip_stipend".to_string(),
            )
        }
        ModifierEffect::ExtraSlot { extra_slots, .. } => (
            format!("Extra Slot (+{})", extra_slots),
            format!("Increases your special card capacity by {}", extra_slots),
            "extra_slot".to_string(),
            "extra_slot".to_string(),
        ),
        ModifierEffect::DraftLuckBoost { bonus_percent } => (
            format!("Draft Star (+{}%)", bonus_percent),
            format!("Increases draft luck by {}% for this hand", bonus_percent),
            "draft_luck_boost".to_string(),
            "draft_star".to_string(),
        ),
        ModifierEffect::InvalidateHand(hand) => {
            let hand_name = hand.to_string();
            let plural = if hand_name.ends_with("Flush") {
                format!("{}es", hand_name)
            } else if hand_name == "Nothing" {
                "Nothing".to_string()
            } else {
                format!("{}s", hand_name)
            };
            let key = hand_type_key(hand);
            (
                format!("{} Disabled", plural),
                format!("{} are disabled and cannot score", plural),
                format!("invalidate_hand-{}", key),
                format!("invalidate_{}", key),
            )
        }
        ModifierEffect::ForceDraw { rule, .. } => {
            let (name, description, key, icon) = match rule {
                DrawRule::Heart => (
                    "Draw Heart",
                    "Forces the next card draw to be a Heart",
                    "draw_heart",
                    "draw_heart",
                ),
                DrawRule::Spade => (
                    "Draw Spade",
                    "Forces the next card draw to be a Spade",
                    "draw_spade",
                    "draw_spade",
                ),
                DrawRule::Diamond => (
                    "Draw Diamond",
                    "Forces the next card draw to be a Diamond",
                    "draw_diamond",
                    "draw_diamond",
                ),
                DrawRule::Club => (
                    "Draw Club",
                    "Forces the next card draw to be a Club",
                    "draw_club",
                    "draw_club",
                ),
                DrawRule::Face => (
                    "Draw Face Card",
                    "Forces the next card draw to be a face card",
                    "draw_face",
                    "draw_face",
                ),
                DrawRule::High => (
                    "Draw High Card",
                    "Forces the next card draw to have a rank of 10 or higher",
                    "draw_high",
                    "draw_high",
                ),
                DrawRule::Low => (
                    "Draw Low Card",
                    "Forces the next card draw to have a rank of 5 or lower",
                    "draw_low",
                    "draw_low",
                ),
                DrawRule::HigherThanLast => (
                    "Draw Higher",
                    "Forces the next card draw to have a rank equal to or higher than the previous draw",
                    "draw_higher_than_last",
                    "draw_higher_than_last",
                ),
                DrawRule::LowerThanLast => (
                    "Draw Lower",
                    "Forces the next card draw to have a rank equal to or lower than the previous draw",
                    "draw_lower_than_last",
                    "draw_lower_than_last",
                ),
                DrawRule::SameSuitAsLast => (
                    "Draw Same Suit",
                    "Forces the next card draw to have the same suit as the previous draw",
                    "draw_same_suit_as_last",
                    "draw_same_suit_as_last",
                ),
                DrawRule::Nothing => (
                    "Draw Blank",
                    "Forces the next card draw to be a blank card",
                    "draw_nothing",
                    "discard",
                ),
            };

            (
                name.to_string(),
                description.to_string(),
                key.to_string(),
                icon.to_string(),
            )
        }
        ModifierEffect::ElectromagnetBoost { .. } => return None,
    };

    let instance_index = *type_counts.entry(type_key.clone()).or_insert(0);
    *type_counts.entry(type_key.clone()).or_insert(0) += 1;

    Some(ActiveModifierView {
        id: format!("modifier-{}-{}", type_key, instance_index),
        name,
        description,
        duration: format_modifier_duration(m.expiry),
        icon,
        is_held: false,
        clears_on_hand_end: modifier_clears_on_hand_end(m.expiry),
        is_personal: !m.effect.is_public(),
    })
}

pub(crate) fn public_modifier_views(game: &Game) -> Vec<ActiveModifierView> {
    let total_pot = game.pots.iter().map(|p| p.amount).sum::<i32>() + game.round_pool;
    let mut views = Vec::new();
    let mut type_counts: HashMap<String, usize> = HashMap::new();

    for m in game.special.active_modifiers() {
        if let Some(view) = build_modifier_view(game, None, total_pot, m, &mut type_counts) {
            views.push(view);
        }
    }

    views
}

pub(crate) fn visible_modifier_views(
    game: &Game,
    viewer_id: usize,
    total_pot: i32,
) -> Vec<ActiveModifierView> {
    let mut views = Vec::new();
    let mut type_counts: HashMap<String, usize> = HashMap::new();

    for m in game.special.active_modifiers() {
        if let Some(view) = build_modifier_view(game, Some(viewer_id), total_pot, m, &mut type_counts) {
            views.push(view);
        }
    }

    if let Ok(idx) = game.get_player_index(viewer_id) {
        let mut counts = [0usize; ALL_SPECIAL_CARDS.len()];
        let any_held = !game.players[idx].special_cards.is_empty();
        for &card in &game.players[idx].special_cards {
            counts[card as usize] += 1;
        }

        if any_held {
            for &card in HELD_VIEW_CARDS.as_slice() {
                let count = counts[card as usize];
                if count > 0 {
                    if let Some(build_view) = card.def().held_modifier_view {
                        if let Some(view) = build_view(game, idx, count) {
                            views.push(view);
                        }
                    }
                }
            }
        }

        if counts[SpecialCard::Electromagnet as usize] == 0 {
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
            if electromagnet_boost_percent > 0 {
                let hands = electromagnet_boost_max_hands.max(1);
                views.push(ActiveModifierView {
                    id: "modifier-electromagnet_boost-0".to_string(),
                    name: format!("Electromagnet (+{}%)", electromagnet_boost_percent),
                    description: format!("Increases your luck by {}%", electromagnet_boost_percent),
                    duration: format_modifier_duration(ModifierExpiry::OnHandEnd { count: hands }),
                    icon: "electromagnet_active".to_string(),
                    is_held: false,
                    clears_on_hand_end: hands <= 1,
                    is_personal: true,
                });
            }
        }
    }

    views
}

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
    game.bet = game.players.iter().map(|p| p.round_bet).max().unwrap_or(0);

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
        for _ in 0..given_cards {
            on_event(
                GameEvent::SpecialReceived {
                    player_id,
                    card: special_card,
                },
                game,
                events,
            );
        }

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