/**
 * Handles special card rarity curves, relative pool draw probabilities, pity draw timers, and special card drawing
 */

use rand::RngExt;

use super::*;
use crate::Game;

#[derive(Debug, Clone)]
pub(crate) struct WinnerDraft {
    pub(crate) player_id: usize,
    pub(crate) options: Vec<SpecialCard>,
    pub(crate) bypass_limit: bool,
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

pub(crate) fn compress_luck(luck: f64) -> f64 {
    let clamped = luck.max(0.05);
    if clamped <= 1.0 || LUCK_DAMPING <= 0.0 {
        clamped
    } else {
        1.0 + (1.0 + LUCK_DAMPING * (clamped - 1.0)).ln() / LUCK_DAMPING
    }
}

/// Produces rarity probabilities given luck following a preset curve from 2 probability sets. 
/// Damped outside of set curve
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

/// Increases ante up draw chance as more rounds go by without a draw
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
    let draft_luck_boost = game.special.draft_luck_multiplier_for_player(player_id);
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

/// Generic function to pick a an item index given an array of tuples of `(item, weight)` 
pub(super) fn pick_weighted_index<T>(items: &[(T, f64)], rng: &mut impl RngExt) -> Option<usize> {
    let total_weight: f64 = items.iter().map(|(_, w)| *w).filter(|w| *w > 0.0).sum();
    if total_weight <= 0.0 {
        return None;
    }
    let mut roll = rng.random_range(0.0..total_weight);
    let mut last_positive = None;
    // O(n) iterative lookup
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

fn roll_card_from_pool(
    params: PoolDrawParams,
    excluded: &[SpecialCard],
    rng: &mut impl RngExt,
) -> Option<SpecialCard> {
    let weighted = pool_card_probabilities(params, excluded);
    pick_weighted_index(&weighted, rng).map(|idx| weighted[idx].0)
}

impl SpecialCard {
    pub(crate) fn draw_special_cards(count: usize, player_id: usize, game: &mut Game) -> Vec<SpecialCard> {
        Self::draw_standard_special_cards(count, player_id, true, game)
    }

    pub(crate) fn draw_consumable_special_cards(count: usize, player_id: usize, game: &mut Game) -> Vec<SpecialCard> {
        Self::draw_standard_special_cards(count, player_id, false, game)
    }

    fn draw_standard_special_cards(
        count: usize,
        player_id: usize,
        allow_held: bool,
        game: &mut Game,
    ) -> Vec<SpecialCard> {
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

    /// Draws `count` distinct special card options for a winner draft.
    /// Card quality is scaled by a normalised total pot contribution factor - 
    /// larger pots relative to total game wealth produce luckier drafts
    pub(crate) fn draw_winner_draft_options(
        count: usize,
        pot_factor: f64,
        player_id: Option<usize>,
        game: &mut Game,
    ) -> Vec<SpecialCard> {
        Self::draw_draft_options(count, pot_factor, 1.0, player_id, game)
    }

    pub(crate) fn draw_draft_options(
        count: usize,
        pot_factor: f64,
        draft_luck_scale: f64,
        player_id: Option<usize>,
        game: &mut Game,
    ) -> Vec<SpecialCard> {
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
