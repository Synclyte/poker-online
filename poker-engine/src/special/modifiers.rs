/**
 * Modifier system, event dispatch, and shared gameplay mutation helpers.
 */

use serde::Serialize;

use super::*;
use crate::{ExpandedCard, Game, GameError, HandType, MoveAction, MoveEvent, Rank, Suit};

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
    DraftSkipped { player_id: usize },
    DraftPicked { player_id: usize },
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

    pub(super) fn view_meta(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            DrawRule::Heart => ("Draw Heart", "Forces the next card draw to be a Heart", "draw_heart", "draw_heart"),
            DrawRule::Spade => ("Draw Spade", "Forces the next card draw to be a Spade", "draw_spade", "draw_spade"),
            DrawRule::Diamond => ("Draw Diamond", "Forces the next card draw to be a Diamond", "draw_diamond", "draw_diamond"),
            DrawRule::Club => ("Draw Club", "Forces the next card draw to be a Club", "draw_club", "draw_club"),
            DrawRule::Face => ("Draw Face Card", "Forces the next card draw to be a face card", "draw_face", "draw_face"),
            DrawRule::High => ("Draw High Card", "Forces the next card draw to have a rank of 10 or higher", "draw_high", "draw_high"),
            DrawRule::Low => ("Draw Low Card", "Forces the next card draw to have a rank of 5 or lower", "draw_low", "draw_low"),
            DrawRule::HigherThanLast => ("Draw Higher", "Forces the next card draw to have a rank equal to or higher than the previous draw", "draw_higher_than_last", "draw_higher_than_last"),
            DrawRule::LowerThanLast => ("Draw Lower", "Forces the next card draw to have a rank equal to or lower than the previous draw", "draw_lower_than_last", "draw_lower_than_last"),
            DrawRule::SameSuitAsLast => ("Draw Same Suit", "Forces the next card draw to have the same suit as the previous draw", "draw_same_suit_as_last", "draw_same_suit_as_last"),
            DrawRule::Nothing => ("Draw Blank", "Forces the next card draw to be a blank card", "draw_nothing", "discard"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ModifierEffect {
    PotMultiplier { multiplier: f64 },
    AnteMultiplier { multiplier: f64, uses: usize },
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
            ModifierEffect::RevealCard { target_id, viewer_id: v_id, .. } => {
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
pub(crate) enum ModifierExpiry {
    OnCardDraw { count: usize },
    OnPlayerTurn { count: usize, player_id: usize },
    OnHandStart { count: usize },
    OnHandEnd { count: usize },
    OnGameEnd,
}

impl ModifierExpiry {
    /// Expiries match when they have the same variant and (if applicable) target the same player.
    fn type_equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OnPlayerTurn { player_id: l, .. }, Self::OnPlayerTurn { player_id: r, .. }) => l == r,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    fn add_duration(self, other: Self) -> Self {
        match (self, other) {
            (Self::OnCardDraw { count: a }, Self::OnCardDraw { count: b }) => {
                Self::OnCardDraw { count: a + b }
            }
            (Self::OnPlayerTurn { count: a, .. }, Self::OnPlayerTurn { count: b, player_id }) => {
                Self::OnPlayerTurn { count: a + b, player_id }
            }
            (Self::OnHandEnd { count: a }, Self::OnHandEnd { count: b }) => {
                Self::OnHandEnd { count: a + b }
            }
            (Self::OnHandStart { count: a }, Self::OnHandStart { count: b }) => {
                Self::OnHandStart { count: a + b }
            }
            _ => Self::OnGameEnd,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModifierDuration {
    WhileHeld,
    Game,
    Draws(usize),
    TurnRotations(usize),
    Hands(usize),
    NextDraft,
}

impl ModifierDuration {
    pub(crate) fn from_expiry(expiry: ModifierExpiry) -> Self {
        match expiry {
            ModifierExpiry::OnGameEnd => ModifierDuration::Game,
            ModifierExpiry::OnCardDraw { count } => ModifierDuration::Draws(count),
            ModifierExpiry::OnPlayerTurn { count, .. } => ModifierDuration::TurnRotations(count),
            ModifierExpiry::OnHandStart { count } | ModifierExpiry::OnHandEnd { count } => {
                ModifierDuration::Hands(count)
            }
        }
    }
}

impl std::fmt::Display for ModifierDuration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            ModifierDuration::WhileHeld => f.write_str("Duration: While Held"),
            ModifierDuration::Game => f.write_str("Duration: Game"),
            ModifierDuration::Draws(count) => {
                write!(f, "Duration: {} Draw{}", count, plural_word(count, "", "s"))
            }
            ModifierDuration::TurnRotations(count) => {
                write!(f, "Duration: {} Turn Rotation{}", count, plural_word(count, "", "s"))
            }
            ModifierDuration::Hands(count) => {
                write!(f, "Duration: {} Hand{}", count, plural_word(count, "", "s"))
            }
            ModifierDuration::NextDraft => f.write_str("Duration: Next Draft"),
        }
    }
}

impl Serialize for ModifierDuration {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Modifier {
    pub(crate) effect: ModifierEffect,
    pub(super) expiry: ModifierExpiry,
    pub(super) source: Vec<usize>,
}

impl Modifier {
    pub(crate) fn remove_effect(&self, game: &mut Game) {
        if let ModifierEffect::RevealCard { target_id, card_index, viewer_id } = self.effect {
            if let Ok(idx) = game.get_player_index(target_id) {
                if let Some(vis) = game.players[idx].card_visibility.get_mut(card_index) {
                    vis.retain(|&id| id != viewer_id);
                }
            }
        }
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

#[derive(Default, Clone)]
pub(crate) struct RoundModifiers {
    pub active: Vec<Modifier>,
    pub vars: ModifierVars,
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
                ModifierEffect::PotMultiplier { multiplier } => pot_mult *= multiplier,
                ModifierEffect::AnteMultiplier { uses, .. } => ante_uses += uses,
                ModifierEffect::BlackjackScoring => blackjack_active = true,
                ModifierEffect::SpecialsBlocked => specials_blocked = true,
                ModifierEffect::RaisesBlocked => raises_blocked = true,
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

    fn retain_or_expire(&mut self, mut keep: impl FnMut(&mut Modifier) -> bool) -> Vec<Modifier> {
        let mut expired = Vec::new();
        self.active.retain_mut(|m| {
            let retain = keep(m);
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

    pub(crate) fn player_turn(&mut self, player_id: usize) -> Vec<Modifier> {
        self.retain_or_expire(|m| match m.expiry {
            ModifierExpiry::OnPlayerTurn { count, player_id: p_id } if player_id == p_id => {
                if count > 1 {
                    m.expiry = ModifierExpiry::OnPlayerTurn { count: count - 1, player_id: p_id };
                    true
                } else {
                    false
                }
            }
            _ => true,
        })
    }

    pub(crate) fn remove_player_modifiers(&mut self, player_id: usize) -> Vec<Modifier> {
        self.retain_or_expire(|m| {
            let matches_turn_expiry = matches!(
                m.expiry,
                ModifierExpiry::OnPlayerTurn { player_id: p_id, .. } if p_id == player_id
            );
            let matches_effect = match m.effect {
                ModifierEffect::RevealCard { target_id, viewer_id, .. } => {
                    target_id == player_id || viewer_id == player_id
                }
                ModifierEffect::LossInsurance { player_id: p_id, .. }
                | ModifierEffect::BetRebate { player_id: p_id, .. }
                | ModifierEffect::ChipStipend { player_id: p_id }
                | ModifierEffect::ExtraSlot { player_id: p_id, .. }
                | ModifierEffect::ElectromagnetBoost { player_id: p_id, .. } => p_id == player_id,
                _ => false,
            };
            !(matches_turn_expiry || matches_effect)
        })
    }

    pub(crate) fn hand_started(&mut self) -> Vec<Modifier> {
        self.retain_or_expire(|m| match m.expiry {
            ModifierExpiry::OnHandStart { count: 2.. } => {
                if let ModifierExpiry::OnHandStart { count } = &mut m.expiry {
                    *count -= 1;
                }
                true
            }
            ModifierExpiry::OnHandStart { .. } => false,
            _ => true,
        })
    }

    pub(crate) fn hand_ended(&mut self) -> Vec<Modifier> {
        self.retain_or_expire(|m| match m.expiry {
            ModifierExpiry::OnHandEnd { count: 2.. } => {
                if let ModifierExpiry::OnHandEnd { count } = &mut m.expiry {
                    *count -= 1;
                }
                true
            }
            ModifierExpiry::OnHandEnd { .. } | ModifierExpiry::OnPlayerTurn { .. } => false,
            _ => true,
        })
    }

    pub(crate) fn card_draw(&mut self, target: DrawTarget) -> Vec<Modifier> {
        self.retain_or_expire(|m| {
            let should_tick = matches!(
                (m.effect, target),
                (ModifierEffect::ForceDraw { .. }, DrawTarget::Community)
                    | (ModifierEffect::ForceDraw { scope: DrawScope::AllDraws, .. }, DrawTarget::Hole { .. })
            );
            match m.expiry {
                ModifierExpiry::OnCardDraw { count: 2.. } if should_tick => {
                    if let ModifierExpiry::OnCardDraw { count } = &mut m.expiry {
                        *count -= 1;
                    }
                    true
                }
                ModifierExpiry::OnCardDraw { .. } if should_tick => false,
                _ => true,
            }
        })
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

    pub(super) fn combine_or_add_modifiers(&mut self, modifier: Modifier, stack_mode: StackMode) {
        if stack_mode == StackMode::Separate {
            self.active.push(modifier);
            self.recompute_vars();
            return;
        }

        for existing in &mut self.active {
            let effects_match = match (&existing.effect, &modifier.effect, stack_mode) {
                (ModifierEffect::AnteMultiplier { .. }, ModifierEffect::AnteMultiplier { .. }, StackMode::Effect)
                | (ModifierEffect::PotMultiplier { .. }, ModifierEffect::PotMultiplier { .. }, StackMode::Effect)
                | (ModifierEffect::DraftLuckBoost { .. }, ModifierEffect::DraftLuckBoost { .. }, StackMode::Effect) => true,
                (ModifierEffect::LossInsurance { player_id: a, .. }, ModifierEffect::LossInsurance { player_id: b, .. }, StackMode::Effect)
                | (ModifierEffect::ExtraSlot { player_id: a, .. }, ModifierEffect::ExtraSlot { player_id: b, .. }, StackMode::Effect)
                | (ModifierEffect::ElectromagnetBoost { player_id: a, .. }, ModifierEffect::ElectromagnetBoost { player_id: b, .. }, StackMode::Effect) => a == b,
                (a, b, _) => a == b,
            };

            let expiries_match = match (&existing.effect, &modifier.effect) {
                (ModifierEffect::ElectromagnetBoost { .. }, ModifierEffect::ElectromagnetBoost { .. }) => {
                    existing.expiry == modifier.expiry
                }
                _ => existing.expiry.type_equal(&modifier.expiry),
            };

            if !effects_match || !expiries_match {
                continue;
            }

            match stack_mode {
                StackMode::Effect => match (&mut existing.effect, &modifier.effect) {
                    (
                        ModifierEffect::AnteMultiplier { multiplier: m, uses: u1 },
                        ModifierEffect::AnteMultiplier { uses: u2, .. },
                    ) => {
                        *u1 += *u2;
                        *m = ante_multiplier_for_uses(*u1);
                    }
                    (
                        ModifierEffect::PotMultiplier { multiplier: m1 },
                        ModifierEffect::PotMultiplier { multiplier: m2 },
                    ) => *m1 *= *m2,
                    (
                        ModifierEffect::LossInsurance { rebate_rate: r1, .. },
                        ModifierEffect::LossInsurance { rebate_rate: r2, .. },
                    ) => *r1 = 1.0 - (1.0 - *r1) * (1.0 - *r2),
                    (
                        ModifierEffect::ExtraSlot { extra_slots: s1, .. },
                        ModifierEffect::ExtraSlot { extra_slots: s2, .. },
                    ) => *s1 += *s2,
                    (
                        ModifierEffect::ElectromagnetBoost { bonus_percent: b1, .. },
                        ModifierEffect::ElectromagnetBoost { bonus_percent: b2, .. },
                    )
                    | (
                        ModifierEffect::DraftLuckBoost { bonus_percent: b1 },
                        ModifierEffect::DraftLuckBoost { bonus_percent: b2 },
                    ) => *b1 += *b2,
                    _ => {}
                },
                StackMode::Duration => {
                    existing.expiry = existing.expiry.add_duration(modifier.expiry);
                }
                StackMode::None | StackMode::Separate => {}
            }

            for source_id in modifier.source {
                if !existing.source.contains(&source_id) {
                    existing.source.push(source_id);
                }
            }
            self.recompute_vars();
            return;
        }

        self.active.push(modifier);
        self.recompute_vars();
    }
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

fn reset_bet_rebate_tracking(modifiers: &mut [Modifier], reset_hand_credited: bool) {
    for m in modifiers {
        if let ModifierEffect::BetRebate {
            street_start_bet,
            street_credited,
            hand_credited,
            ..
        } = &mut m.effect
        {
            *street_start_bet = 0;
            *street_credited = 0;
            if reset_hand_credited {
                *hand_credited = 0;
            }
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
                .find_map(|&(id, bet)| (id == *owner_id).then_some(bet))
                .unwrap_or(0);
            let max_other_bet = player_round_bets
                .iter()
                .filter_map(|&(id, bet)| (id != *owner_id).then_some(bet))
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

            reset_bet_rebate_tracking(&mut game.special.modifiers.active, true);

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
            reset_bet_rebate_tracking(&mut game.special.modifiers.active, false);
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
            let rebate_rate = game.special.modifiers.active.iter().find_map(|m| match m.effect {
                ModifierEffect::LossInsurance {
                    player_id: p_id,
                    rebate_rate,
                } if p_id == player_id => Some(rebate_rate),
                _ => None,
            });
            if total_bet > 0 {
                if let Some(rate) = rebate_rate {
                    let base_refund = ((total_bet as f64) * rate).round() as i32;
                    if let Ok(idx) = game.get_player_index(player_id) {
                        game.grant_chips(idx, base_refund, false, move_events);
                    }
                }
            }
            if rebate_rate.is_some() {
                game.special.modifiers.active.retain(|m| {
                    !matches!(
                        m.effect,
                        ModifierEffect::LossInsurance { player_id: p_id, .. } if p_id == player_id
                    )
                });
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

            reset_bet_rebate_tracking(&mut game.special.modifiers.active, true);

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
            game.special.incubator_bonus.clear();
            game.special.appraiser_state.clear();
            game.special.extra_special_capacity.clear();
            game.special.gamble_success_chance = CHIP_GAMBLE_INITIAL_CHANCE;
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
        GameEvent::DraftSkipped { .. } => {
            dispatch_held_card_events(&event, game, move_events);
        }
        GameEvent::DraftPicked { player_id } => {
            game.special.incubator_bonus.remove(player_id);
        }
    }
}

pub(crate) fn clear_modifier_effects(expired: Vec<Modifier>, game: &mut Game) {
    for m in expired {
        m.remove_effect(game);
    }
}

pub(crate) fn remove_player(player_id: usize, game: &mut Game) {
    let expired = game.special.modifiers.remove_player_modifiers(player_id);
    clear_modifier_effects(expired, game);
    game.special.remove_player(player_id);
}

/// Draws a single card from the deck to either the community or player hole, applying DrawRule modifiers
/// and emitting GameEvent::CardDrawn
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

/// Clears reveals on a given hole card, and removes the corresponding modifier
pub(super) fn clear_hole_card_reveals(game: &mut Game, player_id: usize, card_index: usize) {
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

/// Evaluation function for blackjack modifier
pub(crate) fn evaluate_blackjack_hand(player_cards: &[ExpandedCard]) -> i32 {
    let mut score = 0;
    let mut aces = 0;
    let mut jokers = 0;

    for card in player_cards {
        match card {
            ExpandedCard::PlayingCard(c) => match c.rank {
                Rank::Ace => {
                    score += 11;
                    aces += 1;
                }
                Rank::King | Rank::Queen | Rank::Jack => score += 10,
                r => score += r as u8 + 1,
            },
            ExpandedCard::Joker(_) => jokers += 1,
            ExpandedCard::Unmarked => {}
        }
    }

    while score > 21 && aces > 0 {
        score -= 10;
        aces -= 1;
    }

    // Assuming a joker can become an unmarked card, jokers are worth 0-11.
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

pub(crate) fn withdraw_bet(
    player_id: usize,
    player_idx: usize,
    game: &mut Game,
    events: &mut Vec<MoveEvent>,
) -> i32 {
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

/// Gives a specified special card count times to all remaining players, conditionally ignoring the card limit.
pub(crate) fn give_special_card_to_all(
    special_card: SpecialCard,
    count: usize,
    ignore_limit: bool,
    game: &mut Game,
    events: &mut Vec<MoveEvent>,
) -> Result<(), GameError> {
    for i in 0..game.players.len() {
        give_special_card(special_card, count, ignore_limit, game.players[i].id, game, events)?;
    }
    Ok(())
}

/// Gives a specified special card count times to one player by ID, conditionally ignoring limits.
pub(crate) fn give_special_card(
    special_card: SpecialCard,
    count: usize,
    ignore_limit: bool,
    player_id: usize,
    game: &mut Game,
    events: &mut Vec<MoveEvent>,
) -> Result<(), GameError> {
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

    // Return without error if player is folded or special cards are disabled.
    if game.players[p_id].folded || player_limit == 0 {
        return Ok(());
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
            private: false,
        });
    }

    if !ignore_limit && given_cards < count {
        return Err(GameError::SpecialCardsFull);
    }

    Ok(())
}
