/**
 * Handles AI moves
 */
use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::poker::{ExpandedCard, Hand, HandType, Rank, Suit};
use crate::special::{self, CardRole, SpecialCard, SpecialCardRarity};
use crate::{Action, Game, Player, Round};

/// bot archetypes
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) enum AIType {
    Safe,
    Risky,
    Smart,
    Random,
}

/// five core normalised personality characteristics controlling bot decisions
/// derives all other traits used for bot personality
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BotProfile {
    /// lowers raise thresholds, increases bet sizing and raises per street, boosts draw chasing, and favours 
    /// offensive and variance specials
    pub aggression: f64,
    /// raises calling floor and stack pressure fear, scales board penalties, and favours defensive and protective specials
    pub caution: f64,
    /// increases reliance on pure pot odds, increases awareness, improves special card timing and recycling, and increases 
    /// decision determinism for obvious decisions
    pub intelligence: f64,
    /// increases likelihood of semi-bluffing on draws and pure bluffing on streets, following a bluff through subsequent calls,
    /// and likelihood to pick disruptive specials
    pub bluff: f64,
    /// increases softness around decision thresholds and adds random action mixing
    pub randomness: f64,
}

impl BotProfile {
    /// returns a bot archetype preset
    pub(crate) fn for_type(ai_type: AIType) -> Self {
        match ai_type {
            AIType::Safe => Self {
                aggression: 0.18,
                caution: 0.85,
                intelligence: 0.65,
                bluff: 0.06,
                randomness: 0.12,
            },
            AIType::Risky => Self {
                aggression: 0.85,
                caution: 0.18,
                intelligence: 0.45,
                bluff: 0.55,
                randomness: 0.25,
            },
            AIType::Smart => Self {
                aggression: 0.60,
                caution: 0.50,
                intelligence: 0.92,
                bluff: 0.26,
                randomness: 0.08,
            },
            AIType::Random => Self {
                aggression: 0.55,
                caution: 0.45,
                intelligence: 0.25,
                bluff: 0.50,
                randomness: 0.78,
            },
        }
    }

    /// baseline hand strength floor needed to call before utilising pot odds (`0.08..=0.65`)
    pub(crate) fn tightness(&self) -> f64 {
        (0.14 + 0.34 * self.caution + 0.10 * self.intelligence - 0.10 * self.aggression).clamp(0.08, 0.65)
    }

    /// weight given to mathematical pot odds over tightness (`0.05..=1.0`)
    pub(crate) fn pot_odds_discipline(&self) -> f64 {
        (self.intelligence * (1.0 - 0.35 * self.randomness)).clamp(0.05, 1.0)
    }

    /// sensitivity to large bets relative to remaining chips (`0.03..=0.42`)
    pub(crate) fn stack_fear(&self) -> f64 {
        (0.04 + 0.34 * self.caution * (1.15 - 0.65 * self.aggression)).clamp(0.03, 0.42)
    }

    /// sunk cost commitment (`0.1..=0.38`)
    pub(crate) fn sunk_commitment_relief(&self) -> f64 {
        (0.1 + 0.16 * (1.0 - self.caution) + 0.1 * self.intelligence).clamp(0.1, 0.38)
    }

    /// multiplier applied to raw board danger penalties (`0.16..=1.50`)
    pub(crate) fn board_caution(&self) -> f64 {
        (0.55 + 0.45 * self.intelligence) * (0.45 + 1.05 * self.caution)
    }

    /// multiplier applied to Flop and Turn draw equity (`0.25..=1.50`)
    pub(crate) fn draw_optimism(&self) -> f64 {
        (0.50 + 0.75 * self.aggression + 0.25 * self.intelligence - 0.25 * self.caution).clamp(0.25, 1.50)
    }

    /// multiplier on multi way pots and visible opponent adjustments (`0.25..=1.15`)
    pub(crate) fn table_awareness(&self) -> f64 {
        (0.25 + 0.4 * self.intelligence + 0.5 * self.caution).clamp(0.25, 1.15)
    }

    /// width of smoothing around decision thresholds (`0.03..=0.22`)
    pub(crate) fn decision_softness(&self) -> f64 {
        (0.04 + 0.14 * self.randomness + 0.03 * (1.0 - self.intelligence)).clamp(0.03, 0.22)
    }

    /// base probability of mixing in an off-script wildcard action (`0.0..=0.5`)
    pub(crate) fn wildcard_rate(&self) -> f64 {
        self.randomness.powi(2) * 0.5
    }

    /// hand strength threshold at which value raising becomes likely (`0.42..=0.92`)
    pub(crate) fn value_raise_threshold(&self) -> f64 {
        (0.84 - 0.36 * self.aggression + 0.08 * self.caution).clamp(0.42, 0.92)
    }

    /// pot bet sizing multiplier driven by aggression (`0.35..=1.50`)
    pub(crate) fn raise_pot_scale(&self) -> f64 {
        0.35 + 1.15 * self.aggression
    }

    /// utility floor required to play or recycle a special card (`0.12..=0.72`)
    pub(crate) fn special_threshold(&self) -> f64 {
        (0.26 + 0.25 * self.intelligence + 0.17 * self.caution - 0.16 * self.aggression - 0.16 * self.randomness)
            .clamp(0.12, 0.72)
    }

    /// maximum raises this bot can make in a street (`1..=3`)
    pub(crate) fn max_raises_per_street(&self) -> u8 {
        (1.0 + self.aggression * 2.4).floor().clamp(1.0, 3.0) as u8
    }

    /// maximum special card actions a bot can execute in a turn (`1..=3`)
    pub(crate) fn max_specials_per_turn(&self) -> u8 {
        (1.7 + 1.0 * self.aggression + 1.0 * self.intelligence).floor().clamp(1.0, 3.0) as u8
    }
}

/// data structure holding all round/board information directly relevant to decision making
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoardTexture {
    pub card_count: usize,
    pub joker_count: usize,
    pub max_suit_count: u8,
    pub dominant_suit: Option<Suit>,
    pub flush_threat: f64,
    pub max_straight_window: u8,
    pub straight_threat: f64,
    pub max_rank_multiplicity: u8,
    pub pair_count: u8,
    pub pairing_threat: f64,
    pub top_rank: Rank,
    pub second_rank: Rank,
    pub community_draws_blocked: bool,
    pub overall_danger: f64,
}

impl BoardTexture {
    /// generates a [`BoardTexture`] from community cards and active game modifiers
    pub(crate) fn analyse(community: &[ExpandedCard], game: &Game) -> Self {
        let invalidated = game.special.invalidated_hands();
        let community_draws_blocked = special::community_draws_blocked(game);

        if community.is_empty() {
            return Self {
                card_count: 0,
                joker_count: 0,
                max_suit_count: 0,
                dominant_suit: None,
                flush_threat: 0.0,
                max_straight_window: 0,
                straight_threat: 0.0,
                max_rank_multiplicity: 0,
                pair_count: 0,
                pairing_threat: 0.0,
                top_rank: Rank::None,
                second_rank: Rank::None,
                community_draws_blocked,
                overall_danger: 0.0,
            };
        }

        let mut rank_counts = [0u8; 13];
        let mut rank_mask = 0u16;
        let mut suit_counts = [0u8; 4];
        let mut joker_count = 0usize;
        let mut top_rank = Rank::None;
        let mut second_rank = Rank::None;

        for &card in community {
            match card {
                ExpandedCard::Joker(_) => {
                    joker_count += 1;
                    record_top_ranks(Rank::Ace, &mut top_rank, &mut second_rank);
                }
                ExpandedCard::PlayingCard(c) => {
                    if let Some(r_idx) = rank_to_index(c.rank) {
                        rank_counts[r_idx] += 1;
                        rank_mask |= 1u16 << r_idx;
                    }
                    if let Some(s_idx) = suit_to_index(c.suit) {
                        suit_counts[s_idx] += 1;
                    }
                    record_top_ranks(c.rank, &mut top_rank, &mut second_rank);
                }
                ExpandedCard::Unmarked => {}
            }
        }

        let mut best_suit_idx = None;
        let mut max_nat_suit = 0u8;
        for (idx, &count) in suit_counts.iter().enumerate() {
            if count > max_nat_suit {
                max_nat_suit = count;
                best_suit_idx = Some(idx);
            }
        }
        let max_suit_count = max_nat_suit.saturating_add(joker_count.min(255) as u8);
        let dominant_suit = best_suit_idx.map(index_to_suit);

        // flush threat scaling with number of matched suit cards on board (including jokers)
        const FLUSH_THREAT_3: f64 = 0.35;
        const FLUSH_THREAT_4: f64 = 0.75;
        const FLUSH_THREAT_5: f64 = 0.95;
        let flush_threat = if invalidated.contains(&HandType::Flush) {
            0.0
        } else {
            match max_suit_count {
                0..=2 => 0.0,
                3 => FLUSH_THREAT_3,
                4 => FLUSH_THREAT_4,
                _ => FLUSH_THREAT_5,
            }
        };

        // straight threat scaling with number of cards in the longest straight window
        const STRAIGHT_THREAT_3: f64 = 0.25;
        const STRAIGHT_THREAT_4: f64 = 0.65;
        const STRAIGHT_THREAT_5: f64 = 0.90;
        let max_straight_window = best_straight_window(rank_mask, joker_count);
        let straight_threat = if invalidated.contains(&HandType::Straight) {
            0.0
        } else {
            match max_straight_window {
                0..=2 => 0.0,
                3 => STRAIGHT_THREAT_3,
                4 => STRAIGHT_THREAT_4,
                _ => STRAIGHT_THREAT_5,
            }
        };

        let mut max_rank_multiplicity = 0u8;
        let mut pair_count = 0u8;
        for &count in &rank_counts {
            if count > max_rank_multiplicity {
                max_rank_multiplicity = count;
            }
            if count >= 2 {
                pair_count += 1;
            }
        }
        max_rank_multiplicity = max_rank_multiplicity.saturating_add(joker_count.min(255) as u8);

        const PAIRING_THREAT_SINGLE: f64 = 0.35;
        const PAIRING_THREAT_DOUBLE: f64 = 0.60;
        const PAIRING_THREAT_TRIPS: f64 = 0.85;
        const INVALIDATED_FULL_HOUSE_SCALE: f64 = 0.6;
        let mut pairing_threat = if max_rank_multiplicity >= 3 {
            PAIRING_THREAT_TRIPS
        } else if pair_count >= 2 {
            PAIRING_THREAT_DOUBLE
        } else if pair_count == 1 || (joker_count > 0 && !community.is_empty()) {
            PAIRING_THREAT_SINGLE
        } else {
            0.0
        };
        if invalidated.contains(&HandType::FullHouse) {
            pairing_threat *= INVALIDATED_FULL_HOUSE_SCALE;
        }

        let overall_danger = flush_threat.max(straight_threat).max(pairing_threat).clamp(0.0, 1.0);

        Self {
            card_count: community.len(),
            joker_count,
            max_suit_count,
            dominant_suit,
            flush_threat,
            max_straight_window,
            straight_threat,
            max_rank_multiplicity,
            pair_count,
            pairing_threat,
            top_rank,
            second_rank,
            community_draws_blocked,
            overall_danger,
        }
    }
}

/// complete hand evaluation output combining current strength, draw equity, and board penalties
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HandEvaluation {
    pub hand_type: HandType,
    pub made_strength: f64,
    pub draw_equity: f64,
    pub board_penalty: f64,
    pub effective_strength: f64,
    pub hole_cards_used: u8,
    pub flush_draw_suit: Option<Suit>,
    pub is_blackjack: bool,
    pub blackjack_score: i32,
}

/// per bot controller storing personality parameters
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AI {
    profile: BotProfile,
    raises_this_street: u8,
    specials_used_this_turn: u8,
    bluff_committed_street: Option<Round>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BettingPolicy {
    #[cfg_attr(not(test), allow(dead_code))]
    pub min_continue_threshold: f64,
    pub fold_prob: f64,
    pub effective_fold_prob: f64,
    pub value_raise_prob: f64,
    pub semi_bluff_prob: f64,
    pub pure_bluff_prob: f64,
    pub wild_raise_prob: f64,
    pub is_royal: bool,
    pub can_raise: bool,
    pub call_cost: i32,
    pub effective_blind: i32,
    pub total_pot: i32,
}

impl AI {
    /// creates a new AI controller using a preset profile
    pub(crate) fn new(ai_type: AIType) -> Self {
        Self {
            profile: BotProfile::for_type(ai_type),
            raises_this_street: 0,
            specials_used_this_turn: 0,
            bluff_committed_street: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_profile(profile: BotProfile) -> Self {
        Self {
            profile,
            raises_this_street: 0,
            specials_used_this_turn: 0,
            bluff_committed_street: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn profile(&self) -> &BotProfile {
        &self.profile
    }

    pub(crate) fn on_new_hand(&mut self) {
        self.raises_this_street = 0;
        self.specials_used_this_turn = 0;
        self.bluff_committed_street = None;
    }

    pub(crate) fn on_new_street(&mut self) {
        self.raises_this_street = 0;
        self.specials_used_this_turn = 0;
        self.bluff_committed_street = None;
    }

    pub(crate) fn on_turn_end(&mut self) {
        self.specials_used_this_turn = 0;
    }

    /// computes deterministic continue thresholds, fold probability, and raise/bluff probabilities
    pub(crate) fn compute_betting_policy(
        &self,
        player_index: usize,
        game: &Game,
        eval: &HandEvaluation,
        board: &BoardTexture,
    ) -> BettingPolicy {
        let limits = game.player_bet_limits(player_index);
        let player = &game.players[player_index];

        let total_pot = (game.pots.iter().map(|p| p.amount).sum::<i32>() + game.round_pool).max(1);
        let call_cost = limits.call_cost;
        let can_raise = !game.special.raises_blocked()
            && !game.is_player_at_max_bet(player)
            && limits.max_raise > 0
            && player.chips > call_cost;

        let effective_blind = game.effective_blind().max(1);
        let pot_odds = if call_cost > 0 {
            call_cost as f64 / (total_pot + call_cost) as f64
        } else {
            0.0
        };

        let stack_total = (player.chips + player.total_bet).max(1) as f64;
        let sunk_commitment = (player.total_bet as f64 / stack_total).clamp(0.0, 1.0);
        let stack_pressure = if call_cost > 0 {
            (call_cost as f64 / player.chips.max(1) as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let is_royal = (eval.hand_type == HandType::RoyalFlush && eval.effective_strength >= 0.995)
            || (eval.is_blackjack && eval.blackjack_score == 21);

        // computes continue threshold from pot odds, stack fear, and amount already sunk into pot
        const DISCIPLINE_TIGHTNESS_OFFSET: f64 = 0.55;
        const CONTINUE_THRESHOLD_MIN: f64 = 0.04;
        const CONTINUE_THRESHOLD_MAX: f64 = 0.88;
        const FLOP_SPECIAL_BASE_RELIEF: f64 = 0.06;
        const FLOP_SPECIAL_INTEL_BONUS: f64 = 0.06;
        const FLOP_SPECIAL_PRESSURE_SCALE: f64 = 0.50;
        const PREFLOP_IMPLIED_BASE: f64 = 0.07;
        const PREFLOP_MAX_CHEAP_BLINDS: f64 = 3.0;
        const ANTE_ESCALATION_STEP: f64 = 3.0;
        const ANTE_RELIEF_MAX: f64 = 0.08;
        const SHORT_STACK_BLINDS_CEILING: f64 = 12.0;
        const SHORT_STACK_RELIEF_MAX: f64 = 0.07;

        let discipline = self.profile.pot_odds_discipline();
        let odds_plus_tightness = if game.round == Round::Preflop {
            pot_odds * discipline + self.profile.tightness() * (1.0 - discipline)
        } else {
            pot_odds * discipline + self.profile.tightness() * (1.0 - discipline * DISCIPLINE_TIGHTNESS_OFFSET)
        };

        let has_open_special_slot = game.player_special_card_limit(player_index) > player.special_cards.len();
        let flop_special_relief = if game.round == Round::Preflop && has_open_special_slot {
            let pressure_damp = (1.0 - stack_pressure * FLOP_SPECIAL_PRESSURE_SCALE).clamp(0.35, 1.0);
            (FLOP_SPECIAL_BASE_RELIEF + FLOP_SPECIAL_INTEL_BONUS * self.profile.intelligence) * pressure_damp
        } else {
            0.0
        };

        let preflop_cushion = if game.round == Round::Preflop {
            let blind_ratio = call_cost as f64 / effective_blind as f64;
            let cheapness = (1.0 - (blind_ratio / PREFLOP_MAX_CHEAP_BLINDS)).clamp(0.0, 1.0);
            PREFLOP_IMPLIED_BASE * cheapness
        } else {
            0.0
        };

        let ante_escalation = ((game.special.ante_multiplier() - 1.0) / ANTE_ESCALATION_STEP).clamp(0.0, 1.0);
        let blinds_remaining = player.chips as f64 / effective_blind as f64;
        let short_stack_urgency =
            ((SHORT_STACK_BLINDS_CEILING - blinds_remaining) / SHORT_STACK_BLINDS_CEILING).clamp(0.0, 1.0);
        let ante_defense_relief = ante_escalation * ANTE_RELIEF_MAX
            + short_stack_urgency * SHORT_STACK_RELIEF_MAX * (0.5 + 0.5 * self.profile.intelligence);

        let min_continue_threshold = (odds_plus_tightness
            + stack_pressure * self.profile.stack_fear()
            - sunk_commitment * self.profile.sunk_commitment_relief()
            - flop_special_relief
            - preflop_cushion
            - ante_defense_relief)
            .clamp(CONTINUE_THRESHOLD_MIN, CONTINUE_THRESHOLD_MAX);

        let softness = self.profile.decision_softness();
        let wildcard = self.profile.wildcard_rate();
        let fold_prob = if call_cost > 0 && !is_royal {
            let raw_fold = soft_prob(min_continue_threshold - eval.effective_strength, softness);
            (raw_fold * (1.0 - wildcard) + (1.0 - eval.effective_strength) * wildcard).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let effective_fold_prob = if call_cost > 0 && !is_royal {
            let mut effective_fold_p = fold_prob;

            // bluffing bots are less likely to fold immediately to small re-raises
            const BLUFF_CALL_BASE_BLINDS: f64 = 1.0;
            const BLUFF_CALL_BLUFF_SCALE: f64 = 3.0;
            const BLUFF_CALL_BOLDNESS_SCALE: f64 = 1.5;
            const BLUFF_CALL_DAMPING: f64 = 0.75;
            let bluff_call_blinds = (BLUFF_CALL_BASE_BLINDS
                + BLUFF_CALL_BLUFF_SCALE * self.profile.bluff
                + BLUFF_CALL_BOLDNESS_SCALE * (1.0 - self.profile.caution))
                .round() as i32;
            if self.bluff_committed_street == Some(game.round)
                && call_cost <= effective_blind * bluff_call_blinds
            {
                effective_fold_p *= 1.0 - BLUFF_CALL_DAMPING * self.profile.bluff;
            }

            // smoothly damps fold rate on minimum preflop peels for less cautious/less intelligent bots
            const PREFLOP_PEEL_DAMPING: f64 = 0.65;
            if game.round == Round::Preflop && call_cost <= effective_blind {
                let peel_factor =
                    (1.0 - self.profile.caution) * (1.0 - 0.5 * self.profile.intelligence) * PREFLOP_PEEL_DAMPING;
                effective_fold_p *= (1.0 - peel_factor).clamp(0.15, 1.0);
            }

            effective_fold_p.clamp(0.0, 1.0)
        } else {
            0.0
        };

        let (value_raise_prob, semi_bluff_prob, pure_bluff_prob, wild_raise_prob) =
            if can_raise && self.raises_this_street < self.profile.max_raises_per_street() {
                const RERAISE_CAUTION_TAX: f64 = 0.06;
                const VALUE_RAISE_AGGR_FLOOR: f64 = 0.25;
                const VALUE_RAISE_AGGR_SPAN: f64 = 0.75;
                let reraise_tax = if call_cost > 0 {
                    RERAISE_CAUTION_TAX * (1.0 - self.profile.aggression)
                } else {
                    0.0
                };
                let p_value_raise = (soft_prob(
                    eval.effective_strength - (self.profile.value_raise_threshold() + reraise_tax),
                    softness,
                ) * (VALUE_RAISE_AGGR_FLOOR + VALUE_RAISE_AGGR_SPAN * self.profile.aggression))
                    .clamp(0.0, 1.0);

                // semi-bluff with active draws on Flop and Turn
                const SEMI_BLUFF_MIN_DRAW_BASE: f64 = 0.22;
                const SEMI_BLUFF_BLUFF_RELIEF: f64 = 0.12;
                const SEMI_BLUFF_AGGR_RELIEF: f64 = 0.05;
                const SEMI_BLUFF_CAP: f64 = 0.85;
                let min_draw =
                    (SEMI_BLUFF_MIN_DRAW_BASE - SEMI_BLUFF_BLUFF_RELIEF * self.profile.bluff - SEMI_BLUFF_AGGR_RELIEF * self.profile.aggression)
                        .max(0.05);
                let max_bluff_blinds =
                    (1.5 + 3.5 * self.profile.bluff + 1.5 * self.profile.aggression).round() as i32;
                let p_semi_bluff = if eval.draw_equity >= min_draw && call_cost <= effective_blind * max_bluff_blinds {
                    (self.profile.bluff * (0.55 + 0.55 * self.profile.aggression) * (0.5 + eval.draw_equity * 1.5))
                        .clamp(0.0, SEMI_BLUFF_CAP)
                } else {
                    0.0
                };

                // pure bluff across all streets (including Preflop and River), scaled by board scariness & spot price
                const PURE_BLUFF_EXPONENT: f64 = 1.4;
                const PURE_BLUFF_FACING_BET_SCALE: f64 = 0.45;
                const PURE_BLUFF_SCARE_BOARD_WEIGHT: f64 = 0.45;
                const PURE_BLUFF_CAP: f64 = 0.65;
                let max_pure_blinds = 1 + (2.0 * self.profile.bluff).round() as i32;
                let p_pure_bluff = if call_cost <= effective_blind * max_pure_blinds {
                    let free_spot_bonus = if call_cost == 0 { 1.0 } else { PURE_BLUFF_FACING_BET_SCALE };
                    let scare_bonus = 1.0 + PURE_BLUFF_SCARE_BOARD_WEIGHT * board.overall_danger * self.profile.intelligence;
                    (self.profile.bluff.powf(PURE_BLUFF_EXPONENT)
                        * free_spot_bonus
                        * scare_bonus
                        * (0.35 + 0.65 * self.profile.aggression)
                        * (0.35 + 0.65 * (1.0 - eval.effective_strength)))
                        .clamp(0.0, PURE_BLUFF_CAP)
                } else {
                    0.0
                };

                let p_wild_raise = (wildcard * (0.35 + 0.45 * self.profile.aggression)).clamp(0.0, 0.5);
                (p_value_raise, p_semi_bluff, p_pure_bluff, p_wild_raise)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

        BettingPolicy {
            min_continue_threshold,
            fold_prob,
            effective_fold_prob,
            value_raise_prob,
            semi_bluff_prob,
            pure_bluff_prob,
            wild_raise_prob,
            is_royal,
            can_raise,
            call_cost,
            effective_blind,
            total_pot,
        }
    }

    /// selects a single action for the bot's turn
    pub(crate) fn choose_next_action(&mut self, player_index: usize, game: &mut Game) -> Action {
        let board = BoardTexture::analyse(&game.community, game);
        let eval = self.evaluate_hand(player_index, game);
        let policy = self.compute_betting_policy(player_index, game, &eval, &board);

        if let Some(special_action) =
            self.choose_special_action(player_index, game, &eval, &board, policy.fold_prob)
        {
            self.specials_used_this_turn = self.specials_used_this_turn.saturating_add(1);
            return special_action;
        }

        if game.is_player_all_in(&game.players[player_index]) {
            return Action::Call;
        }

        if policy.call_cost > 0 && !policy.is_royal && game.ctx.rng.random_bool(policy.effective_fold_prob) {
            return Action::Fold;
        }

        // value raise, bluffing, or wildcard raise decision
        if policy.can_raise && self.raises_this_street < self.profile.max_raises_per_street() {
            let limits = game.player_bet_limits(player_index);
            let wants_value_raise = policy.is_royal || game.ctx.rng.random_bool(policy.value_raise_prob);
            let bluff_prob = policy.semi_bluff_prob.max(policy.pure_bluff_prob).max(policy.wild_raise_prob);
            let wants_bluff = !wants_value_raise && game.ctx.rng.random_bool(bluff_prob);

            if wants_value_raise || wants_bluff {
                // raise sizing scales with hand strength, bluff, raise_pot_scale, and randomness jitter
                const JITTER_BASE_SPREAD: f64 = 0.08;
                const JITTER_RANDOM_SPREAD: f64 = 0.52;
                const MIN_JITTER_MULT: f64 = 0.35;

                let strength_mult = if policy.is_royal {
                    1.0
                } else if wants_bluff {
                    0.45 + 0.45 * self.profile.bluff
                } else {
                    0.35 + 0.70 * eval.effective_strength
                };
                let spread = JITTER_BASE_SPREAD + JITTER_RANDOM_SPREAD * self.profile.randomness;
                let jitter_mult = if policy.is_royal {
                    1.0
                } else {
                    ((1.0 - spread) + game.ctx.rng.random::<f64>() * 2.0 * spread).max(MIN_JITTER_MULT)
                };
                let pot_raise = ((policy.total_pot as f64)
                    * strength_mult
                    * self.profile.raise_pot_scale()
                    * jitter_mult)
                    .round() as i32;
                let raise_amount = pot_raise
                    .max(policy.effective_blind)
                    .max(limits.min_raise)
                    .min(limits.max_raise);

                if raise_amount > 0
                    && (raise_amount >= limits.min_raise || raise_amount == limits.max_raise)
                {
                    if wants_bluff {
                        self.bluff_committed_street = Some(game.round);
                    }
                    self.raises_this_street = self.raises_this_street.saturating_add(1);
                    return Action::Raise { amount: raise_amount };
                }
            }
        }

        Action::Call
    }

    /// chooses the highest value draft option based on bot characteristics
    pub(crate) fn choose_draft_option(
        &self,
        options: &[SpecialCard],
        _player_index: usize,
        game: &Game,
    ) -> usize {
        if options.is_empty() {
            return 0;
        }

        const DEFAULT_UNLIMITED_HANDS_REMAINING: i32 = 10;
        let hands_remaining = if game.endless_mode || game.ctx.round_limit <= 0 {
            DEFAULT_UNLIMITED_HANDS_REMAINING
        } else {
            game.ctx.round_limit.saturating_sub(game.games_played)
        };
        let mut best_idx = 0usize;
        let mut best_score = f64::NEG_INFINITY;

        for (idx, &card) in options.iter().enumerate() {
            let def = card.def();

            const RARITY_COMMON: f64 = 0.25;
            const RARITY_UNCOMMON: f64 = 0.45;
            const RARITY_RARE: f64 = 0.70;
            const RARITY_LEGENDARY: f64 = 0.95;
            let base_rarity = match def.rarity {
                SpecialCardRarity::Common => RARITY_COMMON,
                SpecialCardRarity::Uncommon => RARITY_UNCOMMON,
                SpecialCardRarity::Rare => RARITY_RARE,
                SpecialCardRarity::Legendary => RARITY_LEGENDARY,
            };
            let rarity_score = base_rarity * (0.45 + 0.55 * self.profile.intelligence);

            // smarter bots value held passives early and avoid held passives when few hands remain
            const EARLY_GAME_MIN_HANDS: i32 = 4;
            let held_bonus = if card.is_held() {
                if hands_remaining >= EARLY_GAME_MIN_HANDS {
                    0.18 + 0.24 * self.profile.intelligence
                } else {
                    0.16 - 0.14 * self.profile.intelligence
                }
            } else {
                0.10 + 0.10 * self.profile.aggression
            };

            let mut role_affinity = 0.0;
            for &role in def.roles {
                let weight = match role {
                    CardRole::Economy => {
                        0.42 * (0.45 + 0.35 * self.profile.intelligence + 0.30 * self.profile.caution
                            - 0.15 * self.profile.randomness)
                    }
                    CardRole::Hand => {
                        0.44 * (0.35 + 0.55 * self.profile.aggression + 0.25 * self.profile.intelligence)
                    }
                    CardRole::Board => {
                        0.42 * (0.30 + 0.55 * self.profile.caution + 0.30 * self.profile.intelligence)
                    }
                    CardRole::Chaos => {
                        0.50 * (0.15 + 0.50 * self.profile.bluff + 0.35 * self.profile.aggression
                            + 0.35 * self.profile.randomness
                            - 0.30 * self.profile.caution)
                    }
                };
                role_affinity = f64::max(role_affinity, weight);
            }

            // pseudo-random spread driven by randomness and table progress so chaotic bots vary drafts
            let mix = ((game.games_played as usize)
                .wrapping_mul(31)
                .wrapping_add(idx.wrapping_mul(17))
                .wrapping_add((card as usize).wrapping_mul(13))
                % 100) as f64
                / 99.0;
            let hash_noise = (mix - 0.5) * 0.50 * self.profile.randomness;

            let incubator_penalty = if card == SpecialCard::Incubator { -0.85 } else { 0.0 };
            let total = rarity_score + held_bonus + role_affinity + hash_noise + incubator_penalty;
            if total > best_score {
                best_score = total;
                best_idx = idx;
            }
        }

        best_idx
    }

    /// evaluates the player at `player_index` against the current game state and board
    pub(crate) fn evaluate_hand(&self, player_index: usize, game: &Game) -> HandEvaluation {
        let player = &game.players[player_index];
        self.evaluate_cards(&player.cards, game, Some(player.id))
    }

    /// evaluates an arbitrary set of hole cards against the game's board and active modifiers
    pub(crate) fn evaluate_cards(
        &self,
        hole_cards: &[ExpandedCard],
        game: &Game,
        viewer_id: Option<usize>,
    ) -> HandEvaluation {
        let board = BoardTexture::analyse(&game.community, game);
        let awareness = self.profile.table_awareness();

        if game.special.blackjack_active() {
            let bj_score = special::evaluate_blackjack_hand(hole_cards);
            let mut strength = score_blackjack_strength(bj_score);

            if bj_score >= 0
                && let Some(vid) = viewer_id
            {
                const BASE_VISIBLE_OPP_BLACKJACK_PENALTY: f64 = 0.35;
                let vis_penalty = 1.0 - (1.0 - BASE_VISIBLE_OPP_BLACKJACK_PENALTY) * awareness;
                for opp in &game.players {
                    if opp.folded || opp.id == vid {
                        continue;
                    }
                    let visible_cards = collect_visible_opponent_cards(opp, vid);
                    if !visible_cards.is_empty() && visible_cards.len() == opp.cards.len() {
                        let opp_bj = special::evaluate_blackjack_hand(&visible_cards);
                        if opp_bj > bj_score {
                            strength *= vis_penalty;
                        }
                    }
                }
            }

            return HandEvaluation {
                hand_type: HandType::None,
                made_strength: strength,
                draw_equity: 0.0,
                board_penalty: 0.0,
                effective_strength: strength.clamp(0.0, 1.0),
                hole_cards_used: hole_cards.len() as u8,
                flush_draw_suit: None,
                is_blackjack: true,
                blackjack_score: bj_score,
            };
        }

        if hole_cards.is_empty() && game.community.is_empty() {
            return HandEvaluation {
                hand_type: HandType::None,
                made_strength: 0.0,
                draw_equity: 0.0,
                board_penalty: 0.0,
                effective_strength: 0.0,
                hole_cards_used: 0,
                flush_draw_suit: None,
                is_blackjack: false,
                blackjack_score: 0,
            };
        }

        let invalidated = game.special.invalidated_hands();

        // chen-style preflop hand evaluation. not compatible with high hole card count hands
        const PREFLOP_MAX_HOLE_CARDS: usize = 4;
        if game.community.is_empty() && hole_cards.len() <= PREFLOP_MAX_HOLE_CARDS {
            const MULTIWAY_STEP: f64 = 0.04;
            const MULTIWAY_CAP: f64 = 0.20;
            const BASE_VISIBLE_OPP_PENALTY: f64 = 0.72;

            let made_hand = Hand::new(&hole_cards.to_vec(), &game.ctx.hand_fns, invalidated, game.ctx.hand_size);
            let mut strength = evaluate_preflop_cards(hole_cards);
            let active_opponents = count_unfolded_opponents(game, viewer_id);
            if active_opponents > 1 {
                let multiway = 1.0 - (MULTIWAY_STEP * awareness * (active_opponents - 1) as f64).min(MULTIWAY_CAP);
                strength *= multiway;
            }
            if let Some(vid) = viewer_id && has_stronger_visible_opponent_preflop(hole_cards, game, vid) {
                strength *= 1.0 - (1.0 - BASE_VISIBLE_OPP_PENALTY) * awareness;
            }
            let clamped = strength.clamp(0.0, 1.0);
            return HandEvaluation {
                hand_type: made_hand.hand_type,
                made_strength: clamped,
                draw_equity: 0.0,
                board_penalty: 0.0,
                effective_strength: clamped,
                hole_cards_used: hole_cards.len() as u8,
                flush_draw_suit: detect_hole_flush_suit(hole_cards),
                is_blackjack: false,
                blackjack_score: 0,
            };
        }

        let all_cards = [hole_cards, &game.community[..]].concat();
        let my_hand = Hand::new(&all_cards, &game.ctx.hand_fns, invalidated, game.ctx.hand_size);
        let board_hand = if game.community.is_empty() {
            Hand {
                hand_type: HandType::None,
                cards: Vec::new(),
                spare: Vec::new(),
            }
        } else {
            Hand::new(&game.community, &game.ctx.hand_fns, invalidated, game.ctx.hand_size)
        };

        let hole_cards_used = count_hole_cards_used(hole_cards, &my_hand);
        let mut made_strength = score_made_hand(&my_hand, &board, hole_cards_used);

        // penalise playing the board or sharing the board's primary category
        let mut playing_board_royal = false;
        if !game.community.is_empty() && my_hand.hand_type != HandType::None {
            const PLAYING_BOARD_ROYAL_STRENGTH: f64 = 0.50;
            const PLAYING_BOARD_SCALE: f64 = 0.35;
            const PLAYING_BOARD_CAP: f64 = 0.22;
            const SHARED_BOARD_TYPE_SCALE: f64 = 0.65;

            if my_hand == board_hand {
                if my_hand.hand_type == HandType::RoyalFlush {
                    made_strength = PLAYING_BOARD_ROYAL_STRENGTH;
                    playing_board_royal = true;
                } else {
                    made_strength = (made_strength * PLAYING_BOARD_SCALE).min(PLAYING_BOARD_CAP);
                }
            } else if my_hand.hand_type == board_hand.hand_type
                && board_hand.hand_type != HandType::HighCard
            {
                made_strength *= SHARED_BOARD_TYPE_SCALE;
            }
        }

        let (raw_draw_equity, flush_draw_suit) =
            compute_draw_equity(game.round, hole_cards, &all_cards, &my_hand, &board, invalidated);
        let draw_equity = raw_draw_equity * self.profile.draw_optimism();

        let raw_board_penalty = compute_board_penalty(&my_hand, &board, hole_cards);
        let board_penalty = raw_board_penalty * self.profile.board_caution();

        const DRAW_MADE_DAMPING: f64 = 0.6;
        const MAX_NON_ROYAL_STRENGTH: f64 = 0.995;
        let mut effective = if my_hand.hand_type == HandType::RoyalFlush && !playing_board_royal {
            1.0
        } else {
            (made_strength + draw_equity * (1.0 - made_strength * DRAW_MADE_DAMPING) - board_penalty)
                .clamp(0.0, MAX_NON_ROYAL_STRENGTH)
        };

        if my_hand.hand_type != HandType::RoyalFlush || playing_board_royal {
            const MULTIWAY_STEP: f64 = 0.045;
            const MULTIWAY_CAP: f64 = 0.22;
            const BASE_VISIBLE_OPP_PENALTY: f64 = 0.62;

            let active_opponents = count_unfolded_opponents(game, viewer_id);
            if active_opponents > 1 {
                let multiway = 1.0 - (MULTIWAY_STEP * awareness * (active_opponents - 1) as f64).min(MULTIWAY_CAP);
                effective *= multiway;
            }

            if let Some(vid) = viewer_id && opponent_has_stronger_cards(game, vid, &my_hand, invalidated) {
                effective *= 1.0 - (1.0 - BASE_VISIBLE_OPP_PENALTY) * awareness;
            }
        }

        HandEvaluation {
            hand_type: my_hand.hand_type,
            made_strength,
            draw_equity,
            board_penalty,
            effective_strength: effective.clamp(0.0, 1.0),
            hole_cards_used,
            flush_draw_suit,
            is_blackjack: false,
            blackjack_score: 0,
        }
    }

    /// scans held special cards for the best play or recycle action above a threshold
    fn choose_special_action(
        &self,
        player_index: usize,
        game: &mut Game,
        eval: &HandEvaluation,
        board: &BoardTexture,
        fold_prob: f64,
    ) -> Option<Action> {
        if game.special.specials_blocked() || self.specials_used_this_turn >= self.profile.max_specials_per_turn() {
            return None;
        }

        let card_count = game.players[player_index].special_cards.len();
        if card_count == 0 {
            return None;
        }

        const FULL_SLOT_THRESHOLD_RELIEF: f64 = 0.15;
        const MIN_PRESSURE_THRESHOLD: f64 = 0.08;
        const RECYCLE_MAX_PLAY_UTILITY: f64 = 0.18;
        const CLEAR_MARGIN: f64 = 0.25;
        const CLEAR_DISCARD_MARGIN: f64 = 0.20;

        let limit = game.player_special_card_limit(player_index);
        let at_capacity = limit > 0 && card_count >= limit;
        let near_capacity = limit > 1 && card_count + 1 >= limit;
        let slot_pressure = if at_capacity {
            1.0
        } else if near_capacity {
            0.45
        } else {
            0.0
        };
        let threshold = (self.profile.special_threshold()
            - slot_pressure
                * FULL_SLOT_THRESHOLD_RELIEF
                * (0.60 + 0.55 * self.profile.aggression + 0.30 * self.profile.randomness))
            .max(MIN_PRESSURE_THRESHOLD);

        let all_held = game.players[player_index]
            .special_cards
            .iter()
            .all(|card| card.is_held());

        let mut best_play: Option<(f64, Action)> = None;
        let mut best_recycle: Option<(f64, Action)> = None;
        let mut best_slot_discard: Option<(f64, Action)> = None;

        for slot_idx in 0..card_count {
            let card = game.players[player_index].special_cards[slot_idx];
            let can_play = special::can_play_card(game, player_index, card);
            let can_recycle = special::can_recycle_card(game, player_index, card);

            let play_option = self.score_special_play(player_index, slot_idx, card, game, eval, board, fold_prob);
            let play_utility = play_option.as_ref().map_or(0.0, |(s, _)| *s);

            if can_play && let Some((mut score, action)) = play_option {
                const CHAOS_NOISE_SPAN: f64 = 0.45;
                if self.profile.randomness > 0.0 && score > 0.0 {
                    score += (game.ctx.rng.random::<f64>() - 0.5) * self.profile.randomness * CHAOS_NOISE_SPAN;
                }
                if best_play.as_ref().is_none_or(|(b, _)| score > *b) {
                    best_play = Some((score, action));
                }
            }

            // smarter bots recognise less useful specials quickly and recycle them when they own a recycler
            let recycle_score = 0.28 + 0.48 * self.profile.intelligence + 0.10 * self.profile.randomness;
            if can_recycle
                && play_utility < RECYCLE_MAX_PLAY_UTILITY
                && recycle_score >= threshold
                && best_recycle.as_ref().is_none_or(|(b, _)| recycle_score > *b)
            {
                best_recycle = Some((recycle_score, Action::DiscardSpecial { card_index: slot_idx }));
            }

            // clears dead or unplayed slots when at full capacity
            if at_capacity && self.specials_used_this_turn == 0 && !can_recycle && play_utility == 0.0 {
                let keep_for_preflop = game.round == Round::Preflop
                    && matches!(card, SpecialCard::Blackjack | SpecialCard::DraftStar)
                    && can_play;
                let keep_withdraw = card == SpecialCard::WithdrawBet && fold_prob > 0.20;
                if !keep_for_preflop && !keep_withdraw {
                    let rarity_keep_penalty = match card.def().rarity {
                        SpecialCardRarity::Common => 0.0,
                        SpecialCardRarity::Uncommon => 0.06,
                        SpecialCardRarity::Rare => 0.20,
                        SpecialCardRarity::Legendary => 0.34,
                    };
                    let is_dead_draw_mod = matches!(
                        card,
                        SpecialCard::DrawHeart
                            | SpecialCard::DrawSpade
                            | SpecialCard::DrawDiamond
                            | SpecialCard::DrawClub
                            | SpecialCard::DrawFace
                            | SpecialCard::DrawHigh
                            | SpecialCard::DrawLow
                            | SpecialCard::DrawHigherThanLast
                            | SpecialCard::DrawLowerThanLast
                            | SpecialCard::DrawSameSuitAsLast
                    ) && (game.round >= Round::River
                        || board.community_draws_blocked
                        || (card == SpecialCard::DrawLow && !eval.is_blackjack));
                    let is_unsupported_or_dead = matches!(
                        card,
                        SpecialCard::HandSwap
                            | SpecialCard::DrawHigherThanLast
                            | SpecialCard::DrawLowerThanLast
                            | SpecialCard::DrawSameSuitAsLast
                    ) || (card == SpecialCard::CardMimic
                        && game.special.last_played_consumable.is_none())
                        || is_dead_draw_mod;

                    let discard_score = if card == SpecialCard::Electromagnet {
                        Some(0.72)
                    } else if card.is_held() {
                        if !all_held {
                            None
                        } else {
                            const UNCOMMON_HELD_DISCARD_BASE: f64 = 0.26;
                            const RARE_HELD_DISCARD_BASE: f64 = 0.18;
                            const LATE_SCALING_HELD_DISCARD_BONUS: f64 = 0.12;
                            match card.def().rarity {
                                SpecialCardRarity::Common | SpecialCardRarity::Uncommon => {
                                    Some(UNCOMMON_HELD_DISCARD_BASE + 0.15 * self.profile.aggression + 0.15 * self.profile.randomness)
                                }
                                SpecialCardRarity::Rare => {
                                    let is_late_match = !game.endless_mode
                                        && game.ctx.round_limit > 0
                                        && game.games_played * 4 >= game.ctx.round_limit * 3;
                                    let late_bonus = if matches!(card, SpecialCard::Incubator)
                                        || (is_late_match
                                            && matches!(
                                                card,
                                                SpecialCard::PermanentMagnet
                                                    | SpecialCard::Overdrafter
                                                    | SpecialCard::ScavengerArm
                                            ))
                                    {
                                        LATE_SCALING_HELD_DISCARD_BONUS
                                    } else {
                                        0.0
                                    };
                                    Some(RARE_HELD_DISCARD_BASE + late_bonus + 0.14 * self.profile.aggression + 0.14 * self.profile.randomness)
                                }
                                SpecialCardRarity::Legendary => None,
                            }
                        }
                    } else if is_unsupported_or_dead {
                        Some(
                            (0.58 + 0.20 * self.profile.aggression + 0.15 * self.profile.intelligence
                                - rarity_keep_penalty)
                                .max(0.05),
                        )
                    } else {
                        Some(
                            (0.36 + 0.24 * self.profile.aggression
                                + 0.14 * self.profile.intelligence
                                + 0.10 * self.profile.randomness
                                - rarity_keep_penalty)
                                .max(0.05),
                        )
                    };

                    if let Some(d_score) = discard_score
                        && best_slot_discard.as_ref().is_none_or(|(b, _)| d_score > *b)
                    {
                        best_slot_discard = Some((d_score, Action::DiscardSpecial { card_index: slot_idx }));
                    }
                }
            }
        }

        let chosen = match (best_play, best_recycle) {
            (Some(p), Some(r)) => if p.0 >= r.0 { Some(p) } else { Some(r) },
            (Some(p), None) => Some(p),
            (None, Some(r)) => Some(r),
            (None, None) => None,
        };

        if let Some((score, action)) = chosen {
            let margin = score - threshold;
            if margin >= CLEAR_MARGIN {
                return Some(action);
            }
            if margin >= -0.05 {
                let p_play = soft_prob(margin, self.profile.decision_softness() * 0.75);
                if game.ctx.rng.random_bool(p_play) {
                    return Some(action);
                }
            }
        } else if let Some((d_score, d_action)) = best_slot_discard {
            let margin = d_score - threshold;
            if margin >= CLEAR_DISCARD_MARGIN {
                return Some(d_action);
            }
            if d_score >= threshold && game.ctx.rng.random_bool(soft_prob(margin, self.profile.decision_softness())) {
                return Some(d_action);
            }
        }

        None
    }


    /// scores playing a special card in range `0.0..=1.0`. this score based on bot parameters, 
    /// changing scoring based on the bot personality
    pub(crate) fn score_special_play(
        &self,
        player_index: usize,
        slot_idx: usize,
        card: SpecialCard,
        game: &Game,
        eval: &HandEvaluation,
        board: &BoardTexture,
        fold_prob: f64,
    ) -> Option<(f64, Action)> {
        let player = &game.players[player_index];
        let effective_blind = game.effective_blind().max(1);
        let limit = game.player_special_card_limit(player_index);
        let has_open_slot = player.special_cards.len() < limit;
        let at_capacity = limit > 0 && player.special_cards.len() >= limit;
        let p = &self.profile;
        let draw_opt = p.draw_optimism();

        let (target_id, card_index, score) = match card {
            // --- Survival & economy ---
            SpecialCard::WithdrawBet => {
                let min_fold_p = (0.45 - 0.25 * p.caution).clamp(0.15, 0.70);
                if fold_prob >= min_fold_p && player.total_bet > 0 {
                    (None, None, (0.62 + 0.30 * fold_prob + 0.12 * p.caution).min(0.98))
                } else {
                    return None;
                }
            }
            SpecialCard::ExtraSlot => {
                (None, None, 0.68 + 0.20 * p.intelligence + 0.08 * p.aggression)
            }
            SpecialCard::Special => {
                (None, None, 0.56 + 0.20 * p.intelligence + 0.12 * p.aggression)
            }
            SpecialCard::SpecialSpread => {
                let score = if has_open_slot || eval.effective_strength < 0.40 + 0.15 * p.randomness {
                    0.46 + 0.24 * p.aggression + 0.18 * p.randomness - 0.14 * p.caution
                } else {
                    0.18 + 0.22 * p.randomness - 0.08 * p.caution
                };
                (None, None, score.clamp(0.05, 0.90))
            }
            SpecialCard::ChipBoost => {
                // prevents playing chipboost if all-in, as this would cause the all-in to be invalid
                if player.chips == 0 && game.bet > player.round_bet {
                    return None;
                }
                (None, None, (0.58 + 0.20 * p.intelligence + 0.10 * p.aggression).clamp(0.1, 0.95))
            }
            SpecialCard::ChipStipend => {
                (None, None, 0.54 + 0.18 * p.intelligence + 0.10 * p.caution)
            }
            SpecialCard::BetRebate => {
                (None, None, 0.48 + 0.18 * p.intelligence + 0.14 * p.caution)
            }
            SpecialCard::VendingMachine => {
                let max_ratio = 0.10 + 0.22 * p.aggression + 0.08 * p.intelligence;
                let max_spend = ((player.chips as f64) * max_ratio).round() as i32;
                let cost = special::vending_machine_cost(game);
                if has_open_slot && player.chips >= cost && cost <= max_spend.max(effective_blind) {
                    let score = 0.45 + 0.22 * p.intelligence + 0.14 * p.aggression - 0.12 * p.caution;
                    (None, None, score.clamp(0.1, 0.92))
                } else {
                    return None;
                }
            }
            SpecialCard::CardMimic => {
                const COPY_SCORE_DISCOUNT: f64 = 0.88;
                let copied = game.special.last_played_consumable?;
                let (copied_score, copied_action) = self.score_special_play(
                    player_index, slot_idx, copied, game, eval, board, fold_prob,
                )?;
                let (c_target, c_idx) = match copied_action {
                    Action::PlaySpecial { target_id, card_index, .. } => (target_id, card_index),
                    _ => (None, None),
                };
                (c_target, c_idx, copied_score * COPY_SCORE_DISCOUNT)
            }
            SpecialCard::DraftStar => {
                let min_strength =
                    (0.72 - 0.35 * p.aggression - 0.15 * p.randomness + 0.15 * p.caution).clamp(0.25, 0.85);
                if game.round == Round::Preflop && eval.effective_strength >= min_strength {
                    let score = 0.42 + 0.22 * p.aggression + 0.18 * p.intelligence - 0.12 * p.caution;
                    (None, None, score.clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            SpecialCard::ChipGamble => {
                let risk_appetite = 0.65 + 0.65 * p.aggression - 0.45 * p.caution + 0.25 * p.randomness;
                let safe_chance = game.special.gamble_success_chance() * risk_appetite;
                let gamble_blinds = 1 + (2.5 * p.aggression).round() as i32 + i32::from(at_capacity && p.aggression >= 0.55);
                let min_safe_chance = if at_capacity && p.aggression >= 0.55 { 0.52 } else { 0.60 };
                if fold_prob < 0.50
                    && eval.effective_strength < 0.72 - 0.15 * p.caution
                    && player.total_bet <= effective_blind * gamble_blinds
                    && safe_chance >= min_safe_chance
                {
                    let score =
                        0.28 + 0.36 * p.aggression - 0.24 * p.caution + 0.18 * p.randomness;
                    (None, None, score.clamp(0.05, 0.88))
                } else {
                    return None;
                }
            }

            SpecialCard::PotMult => {
                let floor = 0.74 - 0.22 * p.aggression + 0.10 * p.caution - if at_capacity { 0.14 } else { 0.0 };
                if eval.effective_strength >= floor {
                    let score = 0.45 + 0.25 * p.aggression + 0.18 * eval.effective_strength;
                    (None, None, score.clamp(0.1, 0.92))
                } else {
                    return None;
                }
            }
            SpecialCard::Appraiser => {
                let cost = special::appraiser_cost(game);
                let total_pot = game.pots.iter().map(|pt| pt.amount).sum::<i32>() + game.round_pool;
                let floor = 0.74 - 0.22 * p.aggression + 0.10 * p.caution - if at_capacity { 0.14 } else { 0.0 };
                if special::can_use_appraiser(game, player_index)
                    && player.chips >= cost.saturating_mul(2)
                    && total_pot >= cost.saturating_mul(4)
                    && eval.effective_strength >= floor
                {
                    let score = 0.42 + 0.24 * p.aggression + 0.18 * eval.effective_strength;
                    (None, None, score.clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            SpecialCard::AnteUp => {
                let floor = 0.70 - 0.24 * p.aggression + 0.14 * p.caution - if at_capacity { 0.14 } else { 0.0 };
                if eval.effective_strength >= floor && p.aggression >= p.caution * 0.65 {
                    let score = 0.26 + 0.38 * p.aggression - 0.20 * p.caution + 0.14 * p.bluff;
                    (None, None, score.clamp(0.05, 0.88))
                } else {
                    return None;
                }
            }
            SpecialCard::LossInsurance => {
                let min_bet_mult = (3.0 - 1.5 * p.caution).round() as i32;
                if player.total_bet >= effective_blind * min_bet_mult.max(1)
                    && eval.effective_strength >= 0.25
                    && eval.effective_strength < 0.75 + 0.10 * p.caution
                {
                    let score = 0.35 + 0.32 * p.caution + 0.20 * fold_prob + 0.10 * p.intelligence;
                    (None, None, score.clamp(0.1, 0.90))
                } else if at_capacity && player.total_bet > 0 && eval.effective_strength < 0.85 {
                    let score = 0.30 + 0.20 * p.caution + 0.15 * p.aggression;
                    (None, None, score.clamp(0.1, 0.80))
                } else {
                    return None;
                }
            }
            SpecialCard::RaiseBlock => {
                if !game.special.raises_blocked()
                    && (eval.draw_equity >= 0.12
                        || (eval.effective_strength >= 0.30 && eval.effective_strength < 0.65))
                {
                    let score = 0.30 + 0.26 * p.caution + 0.20 * p.bluff + 0.12 * p.intelligence;
                    (None, None, score.clamp(0.1, 0.85))
                } else if at_capacity && !game.special.raises_blocked() && eval.effective_strength < 0.78 {
                    let score = 0.26 + 0.18 * p.caution + 0.16 * p.bluff + 0.10 * p.aggression;
                    (None, None, score.clamp(0.1, 0.78))
                } else {
                    return None;
                }
            }
            SpecialCard::SpecialBlock => {
                let floor = 0.78 - 0.18 * p.aggression - 0.10 * p.bluff + 0.08 * p.caution - if at_capacity { 0.14 } else { 0.0 };
                if eval.effective_strength >= floor {
                    let score = 0.35 + 0.24 * p.intelligence + 0.20 * p.bluff + 0.12 * p.aggression;
                    (None, None, score.clamp(0.1, 0.88))
                } else {
                    return None;
                }
            }
            SpecialCard::Blackjack => {
                let trigger_floor =
                    (19 - (2.0 * p.aggression).round() as i32 + p.caution.round() as i32).clamp(16, 20);
                let bj = special::evaluate_blackjack_hand(&player.cards);
                if game.round == Round::Preflop
                    && !eval.is_blackjack
                    && eval.made_strength < 0.50 + 0.15 * p.intelligence
                    && (trigger_floor..=21).contains(&bj)
                {
                    let score = 0.72 + 0.18 * p.intelligence + 0.08 * p.caution;
                    (None, None, score.clamp(0.2, 0.96))
                } else {
                    return None;
                }
            }

            SpecialCard::ReplaceCardSelf => {
                if eval.is_blackjack {
                    let bj_ceil = (15 + (2.0 * (p.aggression - p.caution)).round() as i32).clamp(12, 17);
                    if eval.blackjack_score < 0 || eval.blackjack_score <= bj_ceil {
                        (
                            Some(player.id),
                            Some(worst_hole_card_index(player, eval)),
                            (0.48 + 0.22 * p.intelligence + 0.12 * p.aggression).clamp(0.1, 0.92),
                        )
                    } else {
                        return None;
                    }
                } else if eval.effective_strength < 0.36 + 0.12 * p.intelligence + if at_capacity { 0.12 } else { 0.0 }
                    && !player.cards.is_empty()
                {
                    (
                        Some(player.id),
                        Some(worst_hole_card_index(player, eval)),
                        (0.42 + 0.20 * p.intelligence + 0.10 * p.aggression).clamp(0.1, 0.88),
                    )
                } else {
                    return None;
                }
            }
            SpecialCard::RedrawHand => {
                if eval.is_blackjack {
                    let bj_ceil = (13 + (2.0 * (p.aggression - p.caution)).round() as i32).clamp(11, 15);
                    if eval.blackjack_score < 0 || eval.blackjack_score <= bj_ceil {
                        (None, None, (0.52 + 0.22 * p.intelligence + 0.10 * p.aggression).clamp(0.1, 0.92))
                    } else {
                        return None;
                    }
                } else if eval.made_strength < 0.20 + 0.08 * p.intelligence + if at_capacity { 0.12 } else { 0.0 }
                    && eval.draw_equity < if at_capacity { 0.22 } else { 0.10 }
                {
                    (None, None, (0.44 + 0.22 * p.intelligence + 0.12 * p.randomness).clamp(0.1, 0.88))
                } else {
                    return None;
                }
            }
            SpecialCard::DrawCardSelf => {
                if eval.is_blackjack {
                    let bj_ceil = (15 + (2.0 * (p.aggression - p.caution)).round() as i32).clamp(12, 16);
                    if (0..=bj_ceil).contains(&eval.blackjack_score) {
                        (None, None, (0.48 + 0.18 * p.aggression - 0.12 * p.caution + 0.14 * p.intelligence).clamp(0.1, 0.88))
                    } else {
                        return None;
                    }
                } else if eval.effective_strength < 0.55 + 0.15 * draw_opt + if at_capacity { 0.12 } else { 0.0 } {
                    (None, None, (0.40 + 0.18 * draw_opt + 0.12 * p.intelligence).clamp(0.1, 0.88))
                } else {
                    return None;
                }
            }
            SpecialCard::Draw => {
                if eval.is_blackjack {
                    let bj_ceil = (12 + (2.0 * (p.aggression - p.caution)).round() as i32).clamp(10, 14);
                    if (0..=bj_ceil).contains(&eval.blackjack_score) {
                        (None, None, (0.50 + 0.20 * p.aggression + 0.14 * p.intelligence).clamp(0.1, 0.90))
                    } else {
                        return None;
                    }
                } else if eval.effective_strength < 0.62 + 0.14 * draw_opt + if at_capacity { 0.12 } else { 0.0 } {
                    (None, None, (0.44 + 0.20 * draw_opt + 0.12 * p.intelligence).clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            SpecialCard::RankBoost => {
                if eval.effective_strength >= 0.88 - 0.08 * p.caution {
                    return None;
                }
                let target_idx = find_rank_boost_hole_target(player)?;
                (Some(player.id), Some(target_idx), (0.38 + 0.22 * p.intelligence + 0.14 * p.aggression).clamp(0.1, 0.86))
            }
            SpecialCard::SuitMatch => {
                if eval.effective_strength >= 0.84 - 0.08 * p.caution {
                    return None;
                }
                let target_idx = find_suit_match_hole_target(player, eval)?;
                (Some(player.id), Some(target_idx), (0.40 + 0.18 * draw_opt + 0.14 * p.intelligence).clamp(0.1, 0.88))
            }

            SpecialCard::Discard => {
                let floor = 0.64 - 0.20 * p.caution - if at_capacity { 0.12 } else { 0.0 };
                if !board.community_draws_blocked
                    && matches!(game.round, Round::Flop | Round::Turn)
                    && eval.made_strength >= floor
                {
                    (None, None, (0.46 + 0.24 * p.caution + 0.18 * p.intelligence).clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            SpecialCard::DrawCardCommunity => {
                if matches!(game.round, Round::Flop | Round::Turn)
                    && (eval.draw_equity >= 0.12 || eval.effective_strength < 0.42)
                {
                    (None, None, (0.32 + 0.24 * draw_opt + 0.12 * p.randomness).clamp(0.1, 0.85))
                } else if at_capacity
                    && !board.community_draws_blocked
                    && game.round < Round::River
                    && eval.effective_strength < 0.70
                {
                    (None, None, (0.26 + 0.18 * p.aggression + 0.12 * p.randomness).clamp(0.1, 0.78))
                } else {
                    return None;
                }
            }
            SpecialCard::Joker => {
                if eval.effective_strength < 0.78 - 0.12 * p.caution && !game.community.is_empty() {
                    let c_idx = find_low_community_target(&game.community, player)?;
                    (None, Some(c_idx), (0.58 + 0.20 * p.intelligence + 0.12 * p.aggression).clamp(0.1, 0.94))
                } else {
                    return None;
                }
            }
            SpecialCard::RemoveCardCommunity => {
                let danger_floor = 0.56 - 0.26 * p.caution - if at_capacity { 0.20 } else { 0.0 };
                let strength_cap = if at_capacity { 0.68 } else { 0.58 + 0.10 * p.caution };
                if board.overall_danger >= danger_floor && eval.effective_strength < strength_cap {
                    let c_idx = find_threatening_community_target(&game.community, player, board)?;
                    (None, Some(c_idx), (0.36 + 0.28 * p.caution + 0.18 * p.intelligence + 0.10 * p.bluff).clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            SpecialCard::ReplaceCardCommunity => {
                let danger_floor = 0.56 - 0.26 * p.caution - if at_capacity { 0.20 } else { 0.0 };
                let strength_cap = if at_capacity { 0.68 } else { 0.55 + 0.10 * p.caution };
                if board.overall_danger >= danger_floor && eval.effective_strength < strength_cap {
                    let c_idx = find_threatening_community_target(&game.community, player, board)?;
                    (None, Some(c_idx), (0.32 + 0.26 * p.caution + 0.16 * p.intelligence + 0.12 * p.bluff).clamp(0.1, 0.88))
                } else {
                    return None;
                }
            }

            // handles invalidating hands if there is enough associated risk
            SpecialCard::InvalidateFlush | SpecialCard::InvalidateStraight | SpecialCard::InvalidateFullHouse => {
                const THREAT_BONUS_SCALE: f64 = 0.25;
                let (hand_type, threat, base_min, base_score) = match card {
                    SpecialCard::InvalidateFlush => (HandType::Flush, board.flush_threat, 0.35, 0.42),
                    SpecialCard::InvalidateStraight => (HandType::Straight, board.straight_threat, 0.25, 0.38),
                    SpecialCard::InvalidateFullHouse => (HandType::FullHouse, board.pairing_threat, 0.35, 0.36),
                    _ => unreachable!(),
                };
                let min_threat = base_min
                    * (1.10 - 0.45 * p.caution)
                    * if at_capacity && !game.community.is_empty() { 0.50 } else { 1.0 };
                if eval.hand_type != hand_type && threat >= min_threat {
                    let score =
                        base_score + threat * THREAT_BONUS_SCALE + 0.24 * p.caution + 0.22 * p.intelligence;
                    (None, None, score.clamp(0.1, 0.95))
                } else {
                    return None;
                }
            }
            SpecialCard::InvalidateTwoPair => {
                if eval.hand_type != HandType::TwoPair && board.pair_count >= 1 {
                    (None, None, (0.28 + 0.24 * p.caution + 0.16 * p.intelligence).clamp(0.1, 0.84))
                } else {
                    return None;
                }
            }
            SpecialCard::InvalidateThreeOfAKind => {
                if eval.hand_type != HandType::ThreeOfAKind && board.pair_count >= 1 {
                    (None, None, (0.30 + 0.24 * p.caution + 0.18 * p.intelligence).clamp(0.1, 0.86))
                } else {
                    return None;
                }
            }

            SpecialCard::DrawHeart | SpecialCard::DrawSpade | SpecialCard::DrawDiamond | SpecialCard::DrawClub => {
                let wanted_suit = match card {
                    SpecialCard::DrawHeart => Suit::Hearts,
                    SpecialCard::DrawSpade => Suit::Spades,
                    SpecialCard::DrawDiamond => Suit::Diamonds,
                    SpecialCard::DrawClub => Suit::Clubs,
                    _ => unreachable!(),
                };
                let holds_suit = player.cards.iter().any(|c| match c {
                    ExpandedCard::PlayingCard(pc) => pc.suit == wanted_suit,
                    ExpandedCard::Joker(_) => true,
                    ExpandedCard::Unmarked => false,
                });
                if !board.community_draws_blocked && game.round < Round::River && eval.flush_draw_suit == Some(wanted_suit) {
                    (None, None, (0.42 + 0.22 * draw_opt + 0.14 * p.intelligence).clamp(0.1, 0.92))
                } else if at_capacity && !board.community_draws_blocked && game.round < Round::River && holds_suit {
                    (None, None, (0.26 + 0.16 * draw_opt).clamp(0.1, 0.75))
                } else {
                    return None;
                }
            }
            SpecialCard::DrawHigh | SpecialCard::DrawFace => {
                if eval.is_blackjack && (9..=11).contains(&eval.blackjack_score) {
                    (None, None, (0.48 + 0.16 * p.intelligence + 0.10 * p.aggression).clamp(0.1, 0.88))
                } else if !board.community_draws_blocked
                    && game.round < Round::River
                    && eval.effective_strength < 0.45 + 0.12 * p.aggression
                {
                    (None, None, (0.26 + 0.16 * draw_opt + 0.14 * p.aggression).clamp(0.1, 0.82))
                } else if at_capacity
                    && !board.community_draws_blocked
                    && game.round < Round::River
                    && eval.effective_strength < 0.70
                {
                    (None, None, (0.26 + 0.18 * p.aggression + 0.12 * p.randomness).clamp(0.1, 0.78))
                } else {
                    return None;
                }
            }
            SpecialCard::DrawLow => {
                let bj_low = 16 - p.aggression.round() as i32;
                let bj_hi = 19;
                if eval.is_blackjack && (bj_low..=bj_hi).contains(&eval.blackjack_score) {
                    (None, None, (0.42 + 0.20 * p.caution + 0.14 * p.intelligence).clamp(0.1, 0.86))
                } else {
                    return None;
                }
            }
            SpecialCard::RevealCard => {
                let (opp_id, card_idx) = find_reveal_target(player.id, game)?;
                (Some(opp_id), Some(card_idx), (0.34 + 0.30 * p.intelligence + 0.12 * p.caution).clamp(0.1, 0.88))
            }
            SpecialCard::OmniscientEye => {
                let any_hidden = game.players.iter().any(|pl| {
                    !pl.folded
                        && pl.id != player.id
                        && pl.card_visibility.iter().any(|vis| !vis.contains(&player.id))
                });
                if any_hidden && game.round >= Round::Flop {
                    (None, None, (0.38 + 0.32 * p.intelligence + 0.12 * p.caution).clamp(0.1, 0.90))
                } else {
                    return None;
                }
            }
            // some special cards are not included due to their complexity (handswap, drawlast)
            _ => return None,
        };

        let is_defensive_or_survival = matches!(
            card,
            SpecialCard::WithdrawBet
                | SpecialCard::InvalidateFlush
                | SpecialCard::InvalidateStraight
                | SpecialCard::InvalidateFullHouse
                | SpecialCard::InvalidateTwoPair
                | SpecialCard::InvalidateThreeOfAKind
                | SpecialCard::Blackjack
        );
        // smarter bots avoid wasting special cards in unwinnable hands
        let suppression_floor = 0.15 + 0.20 * p.intelligence;
        if fold_prob >= 0.50
            && !is_defensive_or_survival
            && eval.made_strength < suppression_floor
            && eval.effective_strength < suppression_floor
        {
            return None;
        }

        Some((
            score,
            Action::PlaySpecial {
                card,
                target_id,
                card_index,
                slot_index: Some(slot_idx),
            },
        ))
    }
}

/// logistic function mapping `margin` around `0.0` into `(0.0, 1.0)` based on temperature `softness`
fn soft_prob(margin: f64, softness: f64) -> f64 {
    let temp = softness.max(0.01);
    (1.0 / (1.0 + (-margin / temp).exp())).clamp(0.0, 1.0)
}

/// rank bitmasks for the 10 five-card straight windows
const STRAIGHT_WINDOW_MASKS: [u16; 10] = [
    (1 << 12) | 0b1111,
    0b1_1111,
    0b1_1111 << 1,
    0b1_1111 << 2,
    0b1_1111 << 3,
    0b1_1111 << 4,
    0b1_1111 << 5,
    0b1_1111 << 6,
    0b1_1111 << 7,
    0b1_1111 << 8,
];

/// finds the maximum number of cards present in a potential straight across the board/hand
fn best_straight_window(rank_mask: u16, joker_count: usize) -> u8 {
    let jokers = joker_count.min(5) as u8;
    let mut best = 0u8;
    for &window_mask in &STRAIGHT_WINDOW_MASKS {
        let hits = (rank_mask & window_mask).count_ones() as u8;
        best = best.max(hits.saturating_add(jokers).min(5));
    }
    best
}

fn rank_to_index(rank: Rank) -> Option<usize> {
    (rank as usize).checked_sub(1).filter(|&idx| idx < 13)
}

fn suit_to_index(suit: Suit) -> Option<usize> {
    match suit {
        Suit::Spades => Some(0),
        Suit::Diamonds => Some(1),
        Suit::Clubs => Some(2),
        Suit::Hearts => Some(3),
        Suit::Suitless => None,
    }
}

fn index_to_suit(idx: usize) -> Suit {
    match idx {
        0 => Suit::Spades,
        1 => Suit::Diamonds,
        2 => Suit::Clubs,
        _ => Suit::Hearts,
    }
}

/// updates the running top and second-highest board ranks
fn record_top_ranks(rank: Rank, top: &mut Rank, second: &mut Rank) {
    if rank >= *top {
        *second = *top;
        *top = rank;
    } else if rank > *second {
        *second = rank;
    }
}

/// returns the highest rank among `hole_cards` matching `suit`
fn highest_hole_rank_of_suit(hole_cards: &[ExpandedCard], suit: Suit) -> Rank {
    hole_cards
        .iter()
        .filter_map(|c| match c {
            ExpandedCard::Joker(_) => Some(Rank::Ace),
            ExpandedCard::PlayingCard(pc) if pc.suit == suit => Some(pc.rank),
            _ => None,
        })
        .max()
        .unwrap_or(Rank::None)
}

/// blackjack hand strength mapping function
fn score_blackjack_strength(bj_score: i32) -> f64 {
    match bj_score {
        s if s < 0 => 0.0,
        21 => 0.98,
        20 => 0.90,
        19 => 0.78,
        18 => 0.65,
        17 => 0.52,
        15..=16 => 0.36,
        12..=14 => 0.26,
        _ => 0.22,
    }
}

/// chen high card starting value strength score
fn chen_rank_score(rank: Rank) -> f64 {
    match rank {
        Rank::Ace => 10.0,
        Rank::King => 8.0,
        Rank::Queen => 7.0,
        Rank::Jack => 6.0,
        Rank::None => 0.0,
        r => ((r as u8) + 1) as f64 / 2.0,
    }
}

/// scores preflop hole cards using chen-like pair evaluation
fn evaluate_preflop_cards(hole_cards: &[ExpandedCard]) -> f64 {
    if hole_cards.is_empty() {
        return 0.0;
    }

    let jokers = hole_cards.iter().filter(|c| matches!(c, ExpandedCard::Joker(_))).count();

    if hole_cards.len() == 1 {
        const SINGLE_JOKER: f64 = 0.85;
        const UNMARKED_SCORE: f64 = 0.08;
        const SINGLE_BASE: f64 = 0.14;
        const SINGLE_RANK_SPAN: f64 = 0.36;
        return match hole_cards[0] {
            ExpandedCard::Joker(_) => SINGLE_JOKER,
            ExpandedCard::Unmarked => UNMARKED_SCORE,
            ExpandedCard::PlayingCard(c) => {
                SINGLE_BASE + SINGLE_RANK_SPAN * ((c.rank as u8).saturating_sub(1) as f64 / 12.0)
            }
        };
    }

    const DEFAULT_PAIR_FLOOR: f64 = 0.08;
    const DOUBLE_JOKER: f64 = 0.96;
    const JOKER_PAIR_BASE: f64 = 0.82;
    const JOKER_PAIR_RANK_SPAN: f64 = 0.10;
    const UNMARKED_PAIR: f64 = 0.10;
    const CHEN_MIN_PAIR_SCORE: f64 = 5.0;
    const CHEN_SUITED_BONUS: f64 = 2.0;
    const CHEN_LOW_CONNECTOR_BONUS: f64 = 1.0;
    const CHEN_NORM_OFFSET: f64 = 1.5;
    const CHEN_NORM_RANGE: f64 = 21.5;
    const NORM_BASE: f64 = 0.12;
    const NORM_SPAN: f64 = 0.82;

    let mut best_pair_norm = DEFAULT_PAIR_FLOOR;
    for i in 0..hole_cards.len() {
        for j in (i + 1)..hole_cards.len() {
            let norm = match (hole_cards[i], hole_cards[j]) {
                (ExpandedCard::Joker(_), ExpandedCard::Joker(_)) => DOUBLE_JOKER,
                (ExpandedCard::Joker(_), ExpandedCard::PlayingCard(other))
                | (ExpandedCard::PlayingCard(other), ExpandedCard::Joker(_)) => {
                    JOKER_PAIR_BASE + JOKER_PAIR_RANK_SPAN * ((other.rank as u8).saturating_sub(1) as f64 / 12.0)
                }
                (ExpandedCard::Unmarked, _) | (_, ExpandedCard::Unmarked) => UNMARKED_PAIR,
                (ExpandedCard::PlayingCard(a), ExpandedCard::PlayingCard(b)) => {
                    let (hi, lo) = if a.rank >= b.rank { (a, b) } else { (b, a) };
                    let mut chen = chen_rank_score(hi.rank);
                    let is_pair = hi.rank == lo.rank;
                    if is_pair {
                        chen = (chen * 2.0).max(CHEN_MIN_PAIR_SCORE);
                    }
                    if a.suit == b.suit && a.suit != Suit::Suitless {
                        chen += CHEN_SUITED_BONUS;
                    }
                    if !is_pair {
                        let natural_gap = (hi.rank as i32) - (lo.rank as i32) - 1;
                        let gap = if hi.rank == Rank::Ace && lo.rank <= Rank::Five {
                            natural_gap.min((lo.rank as i32) - 1)
                        } else {
                            natural_gap
                        };
                        let penalty = match gap {
                            0 => 0.0,
                            1 => 1.0,
                            2 => 2.0,
                            3 => 4.0,
                            _ => 5.0,
                        };
                        chen -= penalty;
                        if gap <= 1 && hi.rank < Rank::Queen {
                            chen += CHEN_LOW_CONNECTOR_BONUS;
                        }
                    }
                    let scaled = ((chen + CHEN_NORM_OFFSET) / CHEN_NORM_RANGE).clamp(0.0, 1.0);
                    NORM_BASE + NORM_SPAN * scaled
                }
            };
            if norm > best_pair_norm {
                best_pair_norm = norm;
            }
        }
    }

    const EXTRA_HOLE_BONUS: f64 = 0.06;
    const EXTRA_JOKER_BONUS: f64 = 0.08;
    const MIN_STRENGTH: f64 = 0.10;
    const MAX_STRENGTH: f64 = 0.97;
    let extra_hole_bonus = EXTRA_HOLE_BONUS * hole_cards.len().saturating_sub(2) as f64;
    let extra_joker_bonus = EXTRA_JOKER_BONUS * jokers.saturating_sub(1) as f64;
    (best_pair_norm + extra_hole_bonus + extra_joker_bonus).clamp(MIN_STRENGTH, MAX_STRENGTH)
}

/// normalized rank in range `0.0..=1.0`
fn rank_factor(card: &ExpandedCard) -> f64 {
    ((card.card().rank as u8).saturating_sub(1) as f64 / 12.0).clamp(0.0, 1.0)
}

/// counts how many distinct hole cards appear inside the winning 5 card hand
fn count_hole_cards_used(hole_cards: &[ExpandedCard], hand: &Hand) -> u8 {
    let mut used = vec![false; hole_cards.len()];
    let mut matches = 0u8;
    for group in &hand.cards {
        for &target in group {
            for (idx, &hole) in hole_cards.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                let hit = match (hole, target) {
                    (ExpandedCard::Joker(_), ExpandedCard::Joker(_)) => true,
                    _ => hole == target,
                };
                if hit {
                    used[idx] = true;
                    matches = matches.saturating_add(1);
                    break;
                }
            }
        }
    }
    matches
}

/// scores a made poker hand onto score bands in range `0.0..=1.0`:
/// `HighCard` (`0.06..=0.18`)
/// `Pair` (`0.20..=0.48`)
/// `TwoPair` (`0.50..=0.63`),
/// `ThreeOfAKind` (`0.65..=0.75`)
/// `Straight` (`0.76..=0.82`)
/// `Flush` (`0.83..=0.89`),
/// `FullHouse` (`0.90..=0.94`)
/// `FourOfAKind` (`0.95..=0.97`)
/// `StraightFlush` (`0.98..=0.99`),
/// `RoyalFlush` (`1.00`)
pub(crate) fn score_made_hand(hand: &Hand, board: &BoardTexture, hole_cards_used: u8) -> f64 {
    match hand.hand_type {
        HandType::None => 0.0,
        HandType::HighCard => {
            let primary = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            let kicker = hand.spare.first().map_or(0.0, rank_factor);
            0.06 + 0.09 * primary + 0.03 * kicker
        }
        HandType::Pair => {
            let pair_card = hand.cards.first().and_then(|g| g.first());
            let pair_rank = pair_card.map_or(Rank::None, |c| c.card().rank);
            let kicker = hand.spare.first().map_or(0.0, rank_factor);
            let rf = pair_card.map_or(0.0, rank_factor);
            if board.card_count > 0 {
                if pair_rank > board.top_rank && hole_cards_used >= 2 {
                    0.42 + 0.06 * rf
                } else if pair_rank >= board.top_rank {
                    0.34 + 0.05 * rf + 0.04 * kicker
                } else if pair_rank >= board.second_rank {
                    0.26 + 0.05 * rf + 0.03 * kicker
                } else {
                    0.20 + 0.05 * rf + 0.02 * kicker
                }
            } else {
                0.24 + 0.16 * rf + 0.04 * kicker
            }
        }
        HandType::TwoPair => {
            let hi = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            let lo = hand.cards.get(1).and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.50 + 0.08 * hi + 0.05 * lo
        }
        HandType::ThreeOfAKind => {
            const POCKET_SET_BONUS: f64 = 0.03;
            let rf = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            let set_bonus = if hole_cards_used >= 2 { POCKET_SET_BONUS } else { 0.0 };
            0.65 + 0.07 * rf + set_bonus
        }
        HandType::Straight => {
            let rf = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.76 + 0.06 * rf
        }
        HandType::Flush => {
            let rf = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.83 + 0.06 * rf
        }
        HandType::FullHouse => {
            const TRIPS_WEIGHT: f64 = 0.7;
            const PAIR_WEIGHT: f64 = 0.3;
            let trips = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            let pair = hand.cards.get(1).and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.90 + 0.04 * (TRIPS_WEIGHT * trips + PAIR_WEIGHT * pair)
        }
        HandType::FourOfAKind => {
            let rf = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.95 + 0.02 * rf
        }
        HandType::StraightFlush => {
            let rf = hand.cards.first().and_then(|g| g.first()).map_or(0.0, rank_factor);
            0.98 + 0.01 * rf
        }
        HandType::RoyalFlush => 1.0,
    }
}

/// estimates Flop/Turn draw equity and returns any active flush draw suit
pub(crate) fn compute_draw_equity(
    round: Round,
    hole_cards: &[ExpandedCard],
    all_cards: &[ExpandedCard],
    hand: &Hand,
    board: &BoardTexture,
    invalidated: &[HandType],
) -> (f64, Option<Suit>) {
    if board.community_draws_blocked || !matches!(round, Round::Flop | Round::Turn) {
        return (0.0, detect_hole_flush_suit(hole_cards));
    }

    let mut outs: f64 = 0.0;
    let mut flush_draw_suit = None;

    let mut suit_totals = [0u8; 4];
    let mut hole_suit_counts = [0u8; 4];
    let mut rank_mask = 0u16;
    let mut hole_rank_mask = 0u16;
    let mut total_jokers = 0u8;
    let mut hole_jokers = 0u8;

    for &c in hole_cards {
        match c {
            ExpandedCard::Joker(_) => hole_jokers = hole_jokers.saturating_add(1),
            ExpandedCard::PlayingCard(card) => {
                if let Some(s) = suit_to_index(card.suit) {
                    hole_suit_counts[s] += 1;
                }
                if let Some(r) = rank_to_index(card.rank) {
                    hole_rank_mask |= 1u16 << r;
                }
            }
            ExpandedCard::Unmarked => {}
        }
    }

    for &c in all_cards {
        match c {
            ExpandedCard::Joker(_) => total_jokers = total_jokers.saturating_add(1),
            ExpandedCard::PlayingCard(card) => {
                if let Some(s) = suit_to_index(card.suit) {
                    suit_totals[s] += 1;
                }
                if let Some(r) = rank_to_index(card.rank) {
                    rank_mask |= 1u16 << r;
                }
            }
            ExpandedCard::Unmarked => {}
        }
    }

    // flush draw detection
    if !invalidated.contains(&HandType::Flush) && hand.hand_type < HandType::Flush {
        const FLUSH_DRAW_OUTS: f64 = 9.0;
        const BACKDOOR_FLUSH_OUTS: f64 = 1.5;

        let mut best_suit_outs = 0.0;
        for s_idx in 0..4 {
            if hole_suit_counts[s_idx] == 0 && hole_jokers == 0 {
                continue;
            }
            let total = suit_totals[s_idx].saturating_add(total_jokers);
            if total == 4 && best_suit_outs < FLUSH_DRAW_OUTS {
                best_suit_outs = FLUSH_DRAW_OUTS;
                flush_draw_suit = Some(index_to_suit(s_idx));
            } else if total == 3 && round == Round::Flop && best_suit_outs < BACKDOOR_FLUSH_OUTS {
                best_suit_outs = BACKDOOR_FLUSH_OUTS;
                flush_draw_suit = Some(index_to_suit(s_idx));
            }
        }
        outs += best_suit_outs;
    }

    // straight draw detection
    if !invalidated.contains(&HandType::Straight) && hand.hand_type < HandType::Straight {
        const OESD_OUTS: f64 = 8.0;
        const GUTSHOT_OUTS: f64 = 4.0;

        let mut four_hit_windows = 0u8;
        for &window_mask in &STRAIGHT_WINDOW_MASKS {
            let hole_hits = (hole_rank_mask & window_mask).count_ones() as u8 + hole_jokers;
            if hole_hits == 0 {
                continue;
            }
            let hits = (rank_mask & window_mask).count_ones() as u8 + total_jokers;
            if hits == 4 {
                four_hit_windows += 1;
            }
        }
        if four_hit_windows >= 2 {
            outs += OESD_OUTS;
        } else if four_hit_windows == 1 {
            outs += GUTSHOT_OUTS;
        }
    }

    // discounted overcard outs when holding HighCard or Pair
    if hand.hand_type <= HandType::Pair && board.card_count > 0 {
        const OVERCARD_OUTS: f64 = 1.5;
        const MAX_OVERCARD_OUTS: f64 = 3.0;

        let mut overcards: f64 = 0.0;
        for &c in hole_cards {
            if let ExpandedCard::PlayingCard(card) = c
                && card.rank > board.top_rank
            {
                overcards += OVERCARD_OUTS;
            }
        }
        outs += overcards.min(MAX_OVERCARD_OUTS);
    }

    // convert outs into equity with conservative caps
    const FLOP_EQUITY_PER_OUT: f64 = 0.032;
    const FLOP_DRAW_EQUITY_CAP: f64 = 0.45;
    const TURN_EQUITY_PER_OUT: f64 = 0.018;
    const TURN_DRAW_EQUITY_CAP: f64 = 0.26;
    let equity = match round {
        Round::Flop => (outs * FLOP_EQUITY_PER_OUT).min(FLOP_DRAW_EQUITY_CAP),
        Round::Turn => (outs * TURN_EQUITY_PER_OUT).min(TURN_DRAW_EQUITY_CAP),
        _ => 0.0,
    };

    (equity, flush_draw_suit)
}

/// if it exists, returns the suit with at least two matching hole cards
fn detect_hole_flush_suit(hole_cards: &[ExpandedCard]) -> Option<Suit> {
    let mut counts = [0u8; 4];
    for &c in hole_cards {
        if let ExpandedCard::PlayingCard(card) = c
            && let Some(idx) = suit_to_index(card.suit)
        {
            counts[idx] += 1;
        }
    }
    let mut best_idx = None;
    let mut best = 0u8;
    for (i, &cnt) in counts.iter().enumerate() {
        if cnt > best {
            best = cnt;
            best_idx = Some(i);
        }
    }
    if best >= 2 { best_idx.map(index_to_suit) } else { None }
}

/// computes raw board danger, scaled by a bot's caution parameter
pub(crate) fn compute_board_penalty(
    hand: &Hand,
    board: &BoardTexture,
    hole_cards: &[ExpandedCard],
) -> f64 {
    if board.card_count == 0 {
        return 0.0;
    }

    match hand.hand_type {
        HandType::None | HandType::HighCard => {
            const DANGER_WEIGHT: f64 = 0.06;
            board.overall_danger * DANGER_WEIGHT
        }
        HandType::Pair | HandType::TwoPair => {
            const FLUSH_WEIGHT: f64 = 0.24;
            const STRAIGHT_WEIGHT: f64 = 0.20;
            const PAIRING_WEIGHT: f64 = 0.16;
            board.flush_threat * FLUSH_WEIGHT
                + board.straight_threat * STRAIGHT_WEIGHT
                + board.pairing_threat * PAIRING_WEIGHT
        }
        HandType::ThreeOfAKind => {
            const FLUSH_WEIGHT: f64 = 0.18;
            const STRAIGHT_WEIGHT: f64 = 0.16;
            board.flush_threat * FLUSH_WEIGHT + board.straight_threat * STRAIGHT_WEIGHT
        }
        HandType::Straight => {
            const FLUSH_WEIGHT: f64 = 0.20;
            const PAIRING_WEIGHT: f64 = 0.14;
            board.flush_threat * FLUSH_WEIGHT + board.pairing_threat * PAIRING_WEIGHT
        }
        HandType::Flush => {
            const PAIRING_WEIGHT: f64 = 0.16;
            const LOW_FLUSH_4BOARD: f64 = 0.12;
            const HIGH_FLUSH_4BOARD: f64 = 0.04;
            let low_flush_extra = if board.max_suit_count >= 4 {
                let high_hole = board.dominant_suit.map_or(Rank::Ace, |s| highest_hole_rank_of_suit(hole_cards, s));
                if high_hole < Rank::Ten { LOW_FLUSH_4BOARD } else { HIGH_FLUSH_4BOARD }
            } else {
                0.0
            };
            board.pairing_threat * PAIRING_WEIGHT + low_flush_extra
        }
        HandType::FullHouse => {
            const PAIRING_WEIGHT: f64 = 0.05;
            board.pairing_threat * PAIRING_WEIGHT
        }
        HandType::FourOfAKind | HandType::StraightFlush | HandType::RoyalFlush => 0.0,
    }
}

fn count_unfolded_opponents(game: &Game, viewer_id: Option<usize>) -> usize {
    game.players.iter().filter(|p| !p.folded && Some(p.id) != viewer_id).count()
}

fn collect_visible_opponent_cards(opp: &Player, viewer_id: usize) -> Vec<ExpandedCard> {
    opp.cards
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| {
            opp.card_visibility.get(i).is_some_and(|vis| vis.contains(&viewer_id)).then_some(c)
        })
        .collect()
}

fn has_stronger_visible_opponent_preflop(
    own_hole: &[ExpandedCard],
    game: &Game,
    viewer_id: usize,
) -> bool {
    const STRONGER_OPP_MARGIN: f64 = 0.08;
    let own_score = evaluate_preflop_cards(own_hole);
    for opp in &game.players {
        if opp.folded || opp.id == viewer_id {
            continue;
        }
        let vis = collect_visible_opponent_cards(opp, viewer_id);
        if vis.len() >= 2 && evaluate_preflop_cards(&vis) > own_score + STRONGER_OPP_MARGIN {
            return true;
        }
    }
    false
}

fn opponent_has_stronger_cards(
    game: &Game,
    viewer_id: usize,
    our_hand: &Hand,
    invalidated: &[HandType],
) -> bool {
    for opp in &game.players {
        if opp.folded || opp.id == viewer_id {
            continue;
        }
        let vis = collect_visible_opponent_cards(opp, viewer_id);
        if vis.is_empty() {
            continue;
        }
        let opp_cards = [&vis[..], &game.community[..]].concat();
        let opp_hand = Hand::new(&opp_cards, &game.ctx.hand_fns, invalidated, game.ctx.hand_size);
        if opp_hand > *our_hand {
            return true;
        }
    }
    false
}

/// gets the index of the lowest value hole card 
pub(crate) fn worst_hole_card_index(player: &Player, eval: &HandEvaluation) -> usize {
    const JOKER_KEEP_SCORE: f64 = 100.0;
    const UNMARKED_KEEP_SCORE: f64 = -10.0;
    const FLUSH_DRAW_KEEP_BONUS: f64 = 12.0;
    const PAIR_KEEP_BONUS: f64 = 20.0;

    let mut worst_idx = 0usize;
    let mut worst_score = f64::INFINITY;
    for (idx, &card) in player.cards.iter().enumerate() {
        let mut score = match card {
            ExpandedCard::Joker(_) => JOKER_KEEP_SCORE,
            ExpandedCard::Unmarked => UNMARKED_KEEP_SCORE,
            ExpandedCard::PlayingCard(c) => (c.rank as u8) as f64,
        };
        if let ExpandedCard::PlayingCard(c) = card {
            if eval.flush_draw_suit == Some(c.suit) {
                score += FLUSH_DRAW_KEEP_BONUS;
            }
            if player.cards.iter().enumerate().any(|(j, other)| j != idx && other.card().rank == c.rank) {
                score += PAIR_KEEP_BONUS;
            }
        }
        if score < worst_score {
            worst_score = score;
            worst_idx = idx;
        }
    }
    worst_idx
}

/// selects the best hole card to upgrade with RankBoost, prioritising potential rank pairings
pub(crate) fn find_rank_boost_hole_target(player: &Player) -> Option<usize> {
    let mut best_idx = None;
    let mut best_priority = -1i32;

    for (idx, &card) in player.cards.iter().enumerate() {
        let ExpandedCard::PlayingCard(c) = card else {
            continue;
        };
        if c.rank == Rank::Ace || c.rank == Rank::None {
            continue;
        }
        let next_rank = Rank::from((c.rank as u8) + 1);
        let pairs_other =
            player.cards.iter().enumerate().any(|(j, other)| j != idx && other.card().rank == next_rank);

        const PAIR_PRIORITY_BONUS: i32 = 30;
        let priority = (c.rank as i32) + if pairs_other { PAIR_PRIORITY_BONUS } else { 0 };
        if priority > best_priority {
            best_priority = priority;
            best_idx = Some(idx);
        }
    }

    best_idx
}

/// selects a target for SuitMatch to maximise flush chances
pub(crate) fn find_suit_match_hole_target(player: &Player, eval: &HandEvaluation) -> Option<usize> {
    for (idx, &card) in player.cards.iter().enumerate() {
        if let ExpandedCard::PlayingCard(c) = card
            && Some(c.suit) != eval.flush_draw_suit
        {
            let has_donor = player.cards.iter().enumerate().any(|(j, other)| {
                j != idx && matches!(other, ExpandedCard::PlayingCard(oc) if oc.suit != Suit::Suitless && oc.suit != c.suit)
            });
            if has_donor {
                return Some(idx);
            }
        }
    }
    None
}

/// selects the lowest impact community card index to replace with a Joker
pub(crate) fn find_low_community_target(community: &[ExpandedCard], player: &Player) -> Option<usize> {
    const CONNECT_KEEP_BONUS: i32 = 20;

    let mut best_idx = None;
    let mut lowest_score = i32::MAX;
    for (idx, &card) in community.iter().enumerate() {
        if matches!(card, ExpandedCard::Joker(_)) {
            continue;
        }
        let rank_val = card.card().rank as i32;
        let connects = player.cards.iter().any(|hc| hc.card().rank == card.card().rank);
        let score = rank_val + if connects { CONNECT_KEEP_BONUS } else { 0 };
        if score < lowest_score {
            lowest_score = score;
            best_idx = Some(idx);
        }
    }
    best_idx
}

/// selects the most dangerous community card index
pub(crate) fn find_threatening_community_target(
    community: &[ExpandedCard],
    player: &Player,
    board: &BoardTexture,
) -> Option<usize> {
    const MIN_FLUSH_THREAT: f64 = 0.35;
    const FLUSH_THREAT_BONUS: i32 = 15;
    const CONNECT_THREAT_PENALTY: i32 = 25;

    let mut best_idx = None;
    let mut best_threat = -1i32;

    for (idx, &card) in community.iter().enumerate() {
        let mut score = card.card().rank as i32;
        if let ExpandedCard::PlayingCard(c) = card {
            if Some(c.suit) == board.dominant_suit && board.flush_threat >= MIN_FLUSH_THREAT {
                score += FLUSH_THREAT_BONUS;
            }
            if player.cards.iter().any(|hc| hc.card().rank == c.rank) {
                score -= CONNECT_THREAT_PENALTY;
            }
        }
        if score > best_threat {
            best_threat = score;
            best_idx = Some(idx);
        }
    }

    best_idx
}

/// selects an unrevealed opponent (player_id, card_index) pair, weighted toward players actively betting
pub(crate) fn find_reveal_target(viewer_id: usize, game: &Game) -> Option<(usize, usize)> {
    const BET_THREAT_WEIGHT: i32 = 4;

    let mut best: Option<(i32, usize, usize)> = None;
    for opp in &game.players {
        if opp.folded || opp.id == viewer_id {
            continue;
        }
        let threat_rank = opp.total_bet * BET_THREAT_WEIGHT + opp.chips;
        for (c_idx, vis) in opp.card_visibility.iter().enumerate() {
            if !vis.contains(&viewer_id)
                && c_idx < opp.cards.len()
                && best.as_ref().is_none_or(|(b, _, _)| threat_rank > *b)
            {
                best = Some((threat_rank, opp.id, c_idx));
            }
        }
    }
    best.map(|(_, pid, c_idx)| (pid, c_idx))
}