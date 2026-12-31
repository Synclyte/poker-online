/**
 * Special card module entry point: balance constants, core types, state, queries, and card registry.
 */

mod cards;
mod modifiers;
mod pools;
mod views;

pub(crate) use modifiers::*;
pub(crate) use pools::*;
pub(crate) use views::*;

use std::collections::HashMap;
use std::fmt;
use serde::{Deserialize, Serialize};

use crate::{Game, GameError, HandType, MoveEvent};

// general game balance values
pub(crate) const END_LUCK_MULTIPLIER: f64 = 2.0;
pub(crate) const LUCK_DAMPING: f64 = 0.15;
pub(crate) const EARLY_RARITY_PROBABILITIES: [f64; 4] = [0.60, 0.30, 0.09, 0.01];
pub(crate) const LATE_RARITY_PROBABILITIES: [f64; 4] = [0.32, 0.43, 0.21, 0.04];
pub(crate) const ANTE_UP_PITY_MAX_ROUNDS: u32 = 12;
pub(crate) const ENDLESS_ANTE_UP_PITY_MAX_ROUNDS: u32 = 6;
pub(crate) const ENDLESS_ANTE_UP_WEIGHT_MULT: f64 = 3.0;
pub(crate) const HELD_SPECIAL_CHANCE: f64 = 0.40;
pub(crate) const STANDARD_HELD_SPECIAL_CHANCE: f64 = 0.15;
pub(crate) const COMEBACK_LUCK_BONUS: f64 = 0.30;
pub(crate) const WEALTH_ECONOMY_MAX_FACTOR: f64 = 2.0;
pub(crate) const DRAFT_POT_MULT_MIN: f64 = 0.75;
pub(crate) const DRAFT_POT_MULT_MAX: f64 = 1.50;
pub(crate) const BASE_WINNER_DRAFT_SIZE: usize = 3;

// consumable card balance values
pub(crate) const DRAW_CARD_SELF_COUNT: usize = 1;
pub(crate) const DRAW_CARD_COMMUNITY_COUNT: usize = 1;
pub(crate) const ANTE_UP_STEP: f64 = 0.5;
pub(crate) const ANTE_UP_CHIP_BOOST_COUNT: usize = 1;
pub(crate) const POT_MULT_MULTIPLIER: f64 = 1.5;
pub(crate) const POT_MULT_DURATION_HANDS: usize = 1;
pub(crate) const RAISE_BLOCK_TURNS: usize = 1;
pub(crate) const SPECIAL_BLOCK_TURNS: usize = 1;
pub(crate) const CHIP_BOOST_BLIND_MULT: f64 = 2.5;
pub(crate) const CHIP_GAMBLE_BLIND_MULT: f64 = 7.5;
pub(crate) const CHIP_GAMBLE_INITIAL_CHANCE: f64 = 0.9;
pub(crate) const CHIP_GAMBLE_SUCCESS_DECAY: f64 = 0.9;
pub(crate) const CHIP_GAMBLE_FAIL_CHIP_LOSS_FRACTION: f64 = 0.5;
pub(crate) const BLACKJACK_DURATION_HANDS: usize = 1;
pub(crate) const BLACKJACK_DRAW_CARD_COUNT: usize = 1;
pub(crate) const FORCE_DRAW_COUNT: usize = 1;
pub(crate) const FORCE_DRAW_SUIT_RANK_WEIGHT: f64 = 0.35;
pub(crate) const FORCE_DRAW_RELATIVE_WEIGHT: f64 = 0.50;
pub(crate) const INVALIDATE_HAND_DURATION_HANDS: usize = 1;
pub(crate) const INVALIDATE_HAND_WEIGHT: f64 = 0.40;
pub(crate) const SECRET_SPECIAL_BURST_COUNT: usize = 5;
pub(crate) const SECRET_SPECIAL_DROP_CHANCE: f64 = 0.005;
pub(crate) const DISCARD_DURATION_HANDS: usize = 1;
pub(crate) const SECRET_DISCARD_DROP_CHANCE: f64 = 0.01;
pub(crate) const SPECIAL_SPREAD_SELF_COUNT: usize = 3;
pub(crate) const SPECIAL_SPREAD_OTHER_COUNT: usize = 1;
pub(crate) const RANK_BOOST_STEP: u8 = 1;
pub(crate) const LOSS_INSURANCE_PERCENT: usize = 40;
pub(crate) const BET_REBATE_PERCENT: usize = 20;
pub(crate) const BET_REBATE_DURATION_HANDS: usize = 3;
pub(crate) const CHIP_STIPEND_BLIND_MULT: f64 = 1.0;
pub(crate) const CHIP_STIPEND_DURATION_HANDS: usize = 4;
pub(crate) const SECRET_DRAW_SELF_COUNT: usize = 3;
pub(crate) const SECRET_DRAW_OPPONENT_COUNT: usize = 1;
pub(crate) const SECRET_DRAW_COMMUNITY_COUNT: usize = 1;
pub(crate) const SECRET_DRAW_DROP_CHANCE: f64 = 0.002;
pub(crate) const EXTRA_SLOT_CAPACITY_BONUS: usize = 1;
pub(crate) const DRAFT_STAR_POT_BLIND_MULT: f64 = 20.0;
pub(crate) const DRAFT_STAR_LUCK_BONUS_PERCENT: usize = 150;
pub(crate) const DRAFT_STAR_DURATION_HANDS: usize = 1;

// held card balance values
pub(crate) const SAPLING_INITIAL_TENTHS: u32 = 16;
pub(crate) const SAPLING_DECAY_TENTHS: u32 = 2;
pub(crate) const SAPLING_MIN_TENTHS: u32 = 2;
pub(crate) const INCOME_BOOST_PERCENT_PER_COPY: usize = 5;
pub(crate) const COWBOY_HAT_BLIND_MULT: f64 = 1.5;
pub(crate) const PHOTOCOPIER_ATTEMPTS_PER_COPY: usize = 1;
pub(crate) const PHOTOCOPIER_COMMON_CHANCE_PERCENT: usize = 100;
pub(crate) const PHOTOCOPIER_UNCOMMON_CHANCE_PERCENT: usize = 80;
pub(crate) const PHOTOCOPIER_RARE_CHANCE_PERCENT: usize = 50;
pub(crate) const PHOTOCOPIER_LEGENDARY_CHANCE_PERCENT: usize = 20;
pub(crate) const CLOVER_LUCK_PERCENT_PER_COPY: usize = 25;
pub(crate) const OVERDRAFTER_EXTRA_OPTIONS_PER_COPY: usize = 2;
pub(crate) const PERMANENT_MAGNET_PERCENT_PER_COPY: usize = 75;
pub(crate) const REFUNDER_CHANCE_PERCENT_PER_COPY: usize = 15;
pub(crate) const ELECTROMAGNET_PASSIVE_LUCK_PERCENT: usize = 10;
pub(crate) const ELECTROMAGNET_DISCARD_LUCK_PERCENT: usize = 30;
pub(crate) const ELECTROMAGNET_BOOST_DURATION_HANDS: usize = 2;
pub(crate) const RECYCLER_USES_PER_COPY: usize = 1;
pub(crate) const SCAVENGER_BASE_OPTIONS: usize = 2;
pub(crate) const SCAVENGER_OPTIONS_PER_COPY: usize = 1;
pub(crate) const SCAVENGER_BASE_LUCK_MULT: f64 = 0.5;
pub(crate) const SCAVENGER_LUCK_STEP_PER_COPY: f64 = 0.4;
pub(crate) const VENDING_MACHINE_COST_BLIND_MULT: f64 = 0.5;
pub(crate) const VENDING_MACHINE_MIN_COST: i32 = 1;
pub(crate) const VENDING_MACHINE_INITIAL_STOCK: usize = 1;
pub(crate) const VENDING_MACHINE_RESTOCK_PER_COPY: usize = 1;
pub(crate) const VENDING_MACHINE_DRAW_COUNT: usize = 1;
pub(crate) const CARD_DISASSEMBLER_BLIND_MULT: f64 = 0.6;
pub(crate) const INCUBATOR_LUCK_PERCENT_PER_SKIP: usize = 50;
pub(crate) const INCUBATOR_OPTIONS_PER_SKIP: usize = 1;
pub(crate) const APPRAISER_COST_BLIND_MULT: f64 = 2.5;
pub(crate) const APPRAISER_MIN_COST: i32 = 1;
pub(crate) const APPRAISER_POT_MULTIPLIER: f64 = 1.25;
pub(crate) const APPRAISER_POT_MULT_DURATION_HANDS: usize = 1;
pub(crate) const APPRAISER_RECHARGE_HANDS: usize = 3;
pub(crate) const APPRAISER_CAPACITY_PER_COPY: usize = 2;
pub(crate) const APPRAISER_INITIAL_USES: usize = 1;
pub(crate) const APPRAISER_REFILL_PER_COPY: usize = 1;

pub(crate) fn ante_multiplier_for_uses(uses: usize) -> f64 {
    1.0 + (ANTE_UP_STEP * 0.5) * (uses as f64) * ((uses + 1) as f64)
}

pub(crate) fn special_refunder_chance(count: usize) -> f64 {
    if count == 0 {
        0.0
    } else {
        let fail_rate = 1.0 - (REFUNDER_CHANCE_PERCENT_PER_COPY as f64 / 100.0);
        1.0 - fail_rate.powi(count as i32)
    }
}

pub(crate) fn chip_boost_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * CHIP_BOOST_BLIND_MULT).round() as i32
}

pub(crate) fn chip_gamble_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * CHIP_GAMBLE_BLIND_MULT).round() as i32
}

pub(crate) fn chip_stipend_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * CHIP_STIPEND_BLIND_MULT).round() as i32
}

pub(crate) fn vending_machine_cost(game: &Game) -> i32 {
    ((game.effective_blind_f64() * VENDING_MACHINE_COST_BLIND_MULT).round() as i32)
        .max(VENDING_MACHINE_MIN_COST)
}

pub(crate) fn card_disassembler_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * CARD_DISASSEMBLER_BLIND_MULT).round() as i32
}

pub(crate) fn appraiser_cost(game: &Game) -> i32 {
    ((game.effective_blind_f64() * APPRAISER_COST_BLIND_MULT).round() as i32)
        .max(APPRAISER_MIN_COST)
}

pub(crate) fn appraiser_max_uses(copy_count: usize) -> usize {
    copy_count.saturating_mul(APPRAISER_CAPACITY_PER_COPY)
}

pub(crate) fn draft_star_pot_bonus(game: &Game) -> i32 {
    (game.effective_blind_f64() * DRAFT_STAR_POT_BLIND_MULT).round() as i32
}

pub(crate) fn cowboy_hat_payout(game: &Game) -> i32 {
    (game.effective_blind_f64() * COWBOY_HAT_BLIND_MULT).round() as i32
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct IncubatorBonus {
    pub(crate) luck_percent: usize,
    pub(crate) extra_options: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AppraiserState {
    pub(crate) uses: usize,
    pub(crate) hands_since_recharge: usize,
}

impl AppraiserState {
    pub(super) fn clamp_to(&mut self, max_uses: usize) {
        self.uses = self.uses.min(max_uses);
        if self.uses >= max_uses {
            self.hands_since_recharge = 0;
        }
    }
}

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
    pub(crate) incubator_bonus: HashMap<usize, IncubatorBonus>,
    pub(crate) appraiser_state: HashMap<usize, AppraiserState>,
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
            incubator_bonus: HashMap::new(),
            appraiser_state: HashMap::new(),
            extra_special_capacity: HashMap::new(),
            gamble_success_chance: CHIP_GAMBLE_INITIAL_CHANCE,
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

    pub(crate) fn incubator_bonus(&self, player_id: usize) -> IncubatorBonus {
        self.incubator_bonus.get(&player_id).copied().unwrap_or_default()
    }

    pub(crate) fn add_incubator_bonus(&mut self, player_id: usize, luck_percent: usize, extra_options: usize) {
        if luck_percent == 0 && extra_options == 0 {
            return;
        }
        let entry = self.incubator_bonus.entry(player_id).or_default();
        entry.luck_percent = entry.luck_percent.saturating_add(luck_percent);
        entry.extra_options = entry.extra_options.saturating_add(extra_options);
    }

    pub(crate) fn appraiser_state(&self, player_id: usize) -> AppraiserState {
        self.appraiser_state.get(&player_id).copied().unwrap_or_default()
    }

    pub(crate) fn set_appraiser_state(&mut self, player_id: usize, state: AppraiserState) {
        self.appraiser_state.insert(player_id, state);
    }

    pub(super) fn remove_player(&mut self, player_id: usize) {
        self.hand_bets.remove(&player_id);
        self.recycler_uses_this_hand.remove(&player_id);
        self.sapling_multipliers_tenths.remove(&player_id);
        self.vending_stock.remove(&player_id);
        self.incubator_bonus.remove(&player_id);
        self.appraiser_state.remove(&player_id);
        self.extra_special_capacity.remove(&player_id);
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

    #[cfg(test)]
    pub(crate) fn draft_luck_multiplier(&self) -> f64 {
        self.draft_luck_multiplier_for_player(None)
    }

    pub(crate) fn draft_luck_multiplier_for_player(&self, player_id: Option<usize>) -> f64 {
        let bonus: usize = self
            .modifiers
            .active
            .iter()
            .filter_map(|m| match m.effect {
                ModifierEffect::DraftLuckBoost { bonus_percent } => Some(bonus_percent),
                _ => None,
            })
            .sum();
        let incubator_bonus = player_id.map_or(0, |pid| self.incubator_bonus(pid).luck_percent);
        1.0 + (bonus.saturating_add(incubator_bonus) as f64) / 100.0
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

impl UseContext<'_> {
    pub(super) fn add_modifier(&mut self, effect: ModifierEffect, expiry: ModifierExpiry) {
        self.game.special.modifiers.combine_or_add_modifiers(
            Modifier {
                effect,
                expiry,
                source: vec![self.player_id],
            },
            self.stack_mode,
        );
    }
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
    pub(crate) fn photocopier_copy_chance_percent(self) -> usize {
        match self {
            SpecialCardRarity::Common => PHOTOCOPIER_COMMON_CHANCE_PERCENT,
            SpecialCardRarity::Uncommon => PHOTOCOPIER_UNCOMMON_CHANCE_PERCENT,
            SpecialCardRarity::Rare => PHOTOCOPIER_RARE_CHANCE_PERCENT,
            SpecialCardRarity::Legendary => PHOTOCOPIER_LEGENDARY_CHANCE_PERCENT,
        }
    }

    pub(crate) fn photocopier_copy_chance(self) -> f64 {
        self.photocopier_copy_chance_percent() as f64 / 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CardTag {
    PreflopOnly,
    DraftOnly,
    Secret,
}

impl CardTag {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            CardTag::PreflopOnly => "Preflop Only",
            CardTag::DraftOnly => "Draft Only",
            CardTag::Secret => "Secret",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DescribeContext<'a> {
    Catalogue,
    Draft { game: &'a Game },
    Hand { game: &'a Game, player_idx: usize, slot_idx: usize },
}

impl<'a> DescribeContext<'a> {
    pub(crate) fn game(self) -> Option<&'a Game> {
        match self {
            DescribeContext::Catalogue => None,
            DescribeContext::Draft { game } | DescribeContext::Hand { game, .. } => Some(game),
        }
    }

    pub(crate) fn hand_slot(self) -> Option<(&'a Game, usize, usize)> {
        match self {
            DescribeContext::Hand { game, player_idx, slot_idx } => Some((game, player_idx, slot_idx)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CardDescription {
    Static(&'static str),
    Catalogue(fn() -> String),
    Dynamic(fn(DescribeContext<'_>) -> String),
}

impl CardDescription {
    pub(crate) fn catalogue(self) -> String {
        match self {
            CardDescription::Static(s) => s.to_string(),
            CardDescription::Catalogue(f) => f(),
            CardDescription::Dynamic(f) => f(DescribeContext::Catalogue),
        }
    }

    pub(crate) fn live(self, ctx: DescribeContext<'_>) -> Option<String> {
        match self {
            CardDescription::Static(_) | CardDescription::Catalogue(_) => None,
            CardDescription::Dynamic(f) => Some(f(ctx)),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CardDef {
    pub kind: SpecialCardKind,
    pub rarity: SpecialCardRarity,
    pub id: &'static str,
    pub name: &'static str,
    pub description: CardDescription,
    pub advanced_description: Option<CardDescription>,
    pub tags: &'static [CardTag],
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

pub(super) const DEFAULT_CONSUMABLE: CardDef = CardDef {
    kind: SpecialCardKind::Consumable,
    rarity: SpecialCardRarity::Common,
    id: "",
    name: "",
    description: CardDescription::Static(""),
    advanced_description: None,
    tags: &[],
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
    held_modifier_view: None,
};

pub(super) const DEFAULT_HELD: CardDef = CardDef {
    kind: SpecialCardKind::Held,
    rarity: SpecialCardRarity::Common,
    id: "",
    name: "",
    description: CardDescription::Static(""),
    advanced_description: None,
    tags: &[],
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
    held_modifier_view: None,
};

// sapling_multipliers_tenths maps players to the income of their owned sapling cards
// this function resynchronises sapling payouts if the count has changed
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

pub(crate) fn can_afford_held_cost(game: &Game, player_idx: usize, cost: i32) -> bool {
    let player = &game.players[player_idx];
    player.chips >= cost && (cost == 0 || player.round_bet >= game.bet || player.chips > cost)
}

pub(crate) fn can_use_vending_machine(game: &Game, player_index: usize) -> bool {
    let player = &game.players[player_index];
    player.special_cards.contains(&SpecialCard::VendingMachine)
        && game.special.vending_stock(player.id) > 0
        && can_afford_held_cost(game, player_index, vending_machine_cost(game))
        && player.special_cards.len() < game.player_special_card_limit(player_index)
}

pub(crate) fn can_use_appraiser(game: &Game, player_index: usize) -> bool {
    let player = &game.players[player_index];
    player.special_cards.contains(&SpecialCard::Appraiser)
        && game.special.appraiser_state(player.id).uses > 0
        && can_afford_held_cost(game, player_index, appraiser_cost(game))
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
    let incubator_options = game.special.incubator_bonus(player_id).extra_options;
    BASE_WINNER_DRAFT_SIZE
        .saturating_add(extra_options)
        .saturating_add(incubator_options)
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
    let incubator_options = game.special.incubator_bonus(player_id).extra_options;
    let options = config
        .base_options
        .saturating_add(
            bonus_count
                .saturating_sub(1)
                .saturating_mul(config.extra_options_per_copy),
        )
        .saturating_add(extra_draft_options)
        .saturating_add(incubator_options);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SpecialCard {
    ReplaceCardSelf, // replaces a chosen hole card 
    DrawCardSelf, // draws a revealed hole card
    ReplaceCardCommunity, // replaces a chosen community card
    RemoveCardCommunity, // removes a chosen community card
    DrawCardCommunity, // draws another community card
    RevealCard, // reveals a chosen opponent hole card
    WithdrawBet, // withdraws the full player bet from the pot, folding the player
    AnteUp, // increases min bet per use, and grants a chip boost
    PotMult, // multiplies the value of the pot
    RaiseBlock, // temporarily blocks raises
    SpecialBlock, // temporarily blocks special cards from being used
    ChipBoost, // grants chips to the user
    ChipGamble, // chance to grant many chips to the user. if it fails, forces a withdrawing fold and removes chips
    Blackjack, // changes scoring to blackjack. gives all players DrawCardSelf
    DrawHeart, // forces the suit of the next card drawn to be a heart
    DrawSpade, // forces the suit of the next card drawn to be a spade
    DrawDiamond, // forces the suit of the next card drawn to be a diamond
    DrawClub, // forces the suit of the next card drawn to be a club
    DrawFace, // forces the rank of the next card drawn to be a face card
    DrawHigh, // forces the rank of the next card drawn to be >=10
    DrawLow, // forces the rank of the next card drawn to be <=5
    DrawHigherThanLast, // forces the rank of the next card drawn to be >= prev rank
    DrawLowerThanLast, // forces the rank of the next card drawn to be <= prev rank
    DrawSameSuitAsLast, // forces the suit of the next card drawn to be == prev suit
    InvalidateFlush, // temporarily changes flushes to no longer be a valid hand type
    InvalidateStraight, // temporarily changes straights to no longer be a valid hand type
    InvalidateThreeOfAKind, // temporarily changes 3oaks to no longer be a valid hand type
    InvalidateTwoPair, // temporarily changes 2 pairs to no longer be a valid hand type
    InvalidateFullHouse, // temporarily changes full houses to no longer be a valid hand type
    Special, // secret card from playing special cards. grants many special cards to the user on use
    Discard, // secret card from discarding special cards. makes all drawn community cards unmarked for the remainder of the hand
    HandSwap, // swaps the hand of the player with a chosen hand of an opponent if the opponent hand is worse 
    Joker, // converts a chosen community card into a Joker
    SpecialSpread, // gives specials to all players
    RankBoost, // boosts the rank of a chosen community/hole card
    SuitMatch, // changes the suit of a chosen hole card to match the suit of another hole card
    RedrawHand, // redraws the entire user hand
    LossInsurance, // refunds part of the user bet on showdown loss
    BetRebate, // after some turns, refunds part of the users matched bets
    ChipStipend, // grants chips every hand for a few hands
    Draw, // secret card from drawing cards. makes the user, opponents, and the community draw some revealed cards 
    ExtraSlot, // permanently grants an extra special card slot
    ChipSapling, // held. grants a decreasing number of chips per turn
    IncomeBoost, // held. grants a boost to all chips earned
    CowboyHat, // held. grants chips on reaching showdown
    Photocopier, // held. attempts to copy a random owned special card at the start of a hand
    FiveLeafClover, // held. grants increased special card draw luck
    Overdrafter, // held. grants increased draft options
    PermanentMagnet, // held. grants an increased chance to draw held special cards 
    SpecialRefunder, // held. grants a chance to return used special cards
    Electromagnet, // held. grants increased special card draw luck when discarding special cards
    Recycler, // held. allows players to recycle special cards into other special cards of the same rarity, refeshing uses every hand 
    ScavengerArm, // held. grants access to a less powerful draft when losing a showdown
    VendingMachine, // held. allows players to purchase random special cards from a refeshing stock
    OmniscientEye, // reveals all cards to all players
    DraftStar, // adds many chips to the pot and increases draft luck for a hand
    CardMimic, // becomes the last played special card on use
    CardDisassembler, // held. grants chips when discarding or recycling special cards
    Incubator, // held. skipping drafts boosts luck and options for the next draft
    Appraiser, // held. pay chips into the pot for a global pot multiplier on the current pot
}

impl fmt::Display for SpecialCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.def().id)
    }
}

pub(crate) const ALL_SPECIAL_CARDS: [SpecialCard; 60] = [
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
    SpecialCard::CardDisassembler,
    SpecialCard::Incubator,
    SpecialCard::Appraiser,
];

const CARD_DEFS: [CardDef; ALL_SPECIAL_CARDS.len()] = {
    let mut defs = [DEFAULT_CONSUMABLE; ALL_SPECIAL_CARDS.len()];
    let mut i = 0;
    while i < ALL_SPECIAL_CARDS.len() {
        let card = ALL_SPECIAL_CARDS[i];
        assert!(card as usize == i);
        defs[i] = cards::build_card_def(card);
        i += 1;
    }
    defs
};

pub(super) struct CardIndexList {
    items: [SpecialCard; ALL_SPECIAL_CARDS.len()],
    len: usize,
}

impl CardIndexList {
    pub(super) fn as_slice(&self) -> &[SpecialCard] {
        &self.items[..self.len]
    }
}

macro_rules! card_index_list {
    ($name:ident, $field:ident) => {
        pub(super) const $name: CardIndexList = {
            let mut items = [SpecialCard::ReplaceCardSelf; ALL_SPECIAL_CARDS.len()];
            let mut len = 0;
            let mut i = 0;
            while i < ALL_SPECIAL_CARDS.len() {
                if CARD_DEFS[i].$field.is_some() {
                    items[len] = ALL_SPECIAL_CARDS[i];
                    len += 1;
                }
                i += 1;
            }
            CardIndexList { items, len }
        };
    };
}

card_index_list!(ON_EVENT_CARDS, on_event);
card_index_list!(GLOBAL_EVENT_CARDS, on_global_event);
card_index_list!(HELD_VIEW_CARDS, held_modifier_view);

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

    pub(crate) fn use_card(
        &self,
        player_id: usize,
        target_id: Option<usize>,
        card_index: Option<usize>,
        slot_index: Option<usize>,
        game: &mut Game,
        events: &mut Vec<MoveEvent>,
    ) -> Result<usize, GameError> {
        if self.is_held() && !self.is_usable_held() {
            return Err(GameError::HeldCardNotUsable);
        }

        let player_idx = game.get_player_index(player_id).map_err(|_| GameError::InvalidTargetPlayer)?;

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

    /// Plays card discard effects
    pub(crate) fn discard_card(
        &self,
        player_id: usize,
        card_index: usize,
        copy_ordinal: usize,
        game: &mut Game,
        events: &mut Vec<MoveEvent>,
    ) -> Result<(), GameError> {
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
}
