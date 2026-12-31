/**
 * Handles strings related to special cards. 
 * Includes card descriptions, reference collection, text formatting, and active modifier view builders
 */

use std::collections::{BTreeMap, HashMap};
use serde::Serialize;

use super::*;
use crate::{ExpandedCard, Game, HandType, Rank, Suit};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveModifierView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub duration: ModifierDuration,
    pub icon: String,
    pub is_held: bool,
    pub clears_on_hand_end: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_personal: bool,
}

pub(super) fn sapling_tenths_for_ctx(ctx: DescribeContext<'_>) -> Option<(&Game, u32)> {
    match ctx {
        DescribeContext::Catalogue => None,
        DescribeContext::Draft { game } => Some((game, SAPLING_INITIAL_TENTHS)),
        DescribeContext::Hand { game, player_idx, slot_idx } => {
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
            Some((game, tenths))
        }
    }
}

pub(super) fn sapling_describe_from_tenths(game: &Game, tenths: u32) -> String {
    let chips = sapling_payout_for_tenths(game, tenths);
    let min_chips = min_sapling_payout(game);
    if chips <= min_chips {
        format!("Grants {{val:+{}}} chips at the start of each hand (minimum)", chips)
    } else {
        format!("Grants {{val:+{}}} chips at the start of each hand, decreasing each hand", chips)
    }
}

pub(super) fn sapling_advanced_describe_from_tenths(game: &Game, tenths: u32) -> String {
    let chips = sapling_payout_for_tenths(game, tenths);
    let min_chips = min_sapling_payout(game);
    let mult = format_multiplier(tenths as f64 / 10.0);
    if chips <= min_chips {
        format!("Grants {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) at hand start", chips, mult)
    } else {
        let decrease = sapling_decrease_per_hand(game);
        let decay_mult = format_multiplier(SAPLING_DECAY_TENTHS as f64 / 10.0);
        let min_mult = format_multiplier(SAPLING_MIN_TENTHS as f64 / 10.0);
        format!(
            "Grants {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) at hand start. Decreases by {{val:{}}} ({{val:{}x}}) per hand down to {{val:+{}}} ({{val:{}x}})",
            chips, mult, decrease, decay_mult, min_chips, min_mult
        )
    }
}

pub(super) fn appraiser_hand_status(game: &Game, player_idx: usize) -> String {
    let player = &game.players[player_idx];
    let copy_count = player.count_special(SpecialCard::Appraiser);
    let max_uses = appraiser_max_uses(copy_count);
    let state = game.special.appraiser_state(player.id);
    let uses = state.uses.min(max_uses);
    if uses < max_uses {
        let left = APPRAISER_RECHARGE_HANDS.saturating_sub(state.hands_since_recharge);
        let refill = copy_count.saturating_mul(APPRAISER_REFILL_PER_COPY);
        format!("{{val:{}/{}}} uses ({{val:+{}}} in {{val:{}}})", uses, max_uses, refill, format_plural(left, "hand", "hands"))
    } else {
        format!("{{val:{}/{}}} uses", uses, max_uses)
    }
}

pub(crate) fn describe_card(card: SpecialCard, ctx: DescribeContext<'_>) -> Option<String> {
    card.def().description.live(ctx)
}

pub(crate) fn describe_card_advanced(card: SpecialCard, ctx: DescribeContext<'_>) -> Option<String> {
    card.def().advanced_description.and_then(|d| d.live(ctx))
}

pub(crate) fn describe_card_for_reference(card: SpecialCard, game: &Game) -> Option<String> {
    let ctx = DescribeContext::Draft { game };
    match card.def().advanced_description {
        Some(desc) => desc.live(ctx),
        None => card.def().description.live(ctx),
    }
}

pub(crate) fn collect_referenced_card_descriptions(
    text: &str,
    game: &Game,
    out: &mut BTreeMap<String, String>,
) {
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let token = &after[..close];
        if let Some(body) = token.strip_prefix("card:") {
            let id = body.split_once('|').map(|(c, _)| c).unwrap_or(body).trim();
            if !id.is_empty() && !out.contains_key(id) {
                if let Some(card) = SpecialCard::from_str(id) {
                    if let Some(live_desc) = describe_card_for_reference(card, game) {
                        out.insert(id.to_string(), live_desc);
                    }
                }
            }
        }
        rest = &after[close + 1..];
    }
}

pub(crate) fn collect_card_references(
    card: SpecialCard,
    description_live: Option<&str>,
    advanced_live: Option<&str>,
    game: &Game,
    out: &mut BTreeMap<String, String>,
) {
    let def = card.def();
    let (live, desc) = match def.advanced_description {
        Some(adv) => (advanced_live, adv),
        None => (description_live, def.description),
    };
    let owned: String;
    let active_text = match (live, desc) {
        (Some(s), _) => s,
        (None, CardDescription::Static(s)) => s,
        (None, CardDescription::Catalogue(f)) => {
            owned = f();
            &owned
        }
        (None, CardDescription::Dynamic(_)) => return,
    };
    collect_referenced_card_descriptions(active_text, game, out);
}

pub(crate) fn format_multiplier(raw: f64) -> String {
    let rounded = (raw * 100.0).round() / 100.0;
    let formatted = format!("{:.2}", rounded);
    formatted.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(crate) fn plural_word<'a>(count: usize, singular: &'a str, plural: &'a str) -> &'a str {
    if count == 1 { singular } else { plural }
}

pub(crate) fn format_plural(count: usize, singular: &str, plural: &str) -> String {
    format!("{} {}", count, plural_word(count, singular, plural))
}

pub(crate) fn format_ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{}{}", n, suffix)
}

pub(super) fn format_force_draw_adv(condition: &str) -> String {
    format!(
        "Creates {{val:{}}} {{kw:forced_draw}} for {}. Additional uses add {{val:+{}}}",
        FORCE_DRAW_COUNT,
        condition,
        format_plural(FORCE_DRAW_COUNT, "draw", "draws")
    )
}

pub(super) fn format_invalidate_hand_adv(hand_label: &str) -> String {
    format!(
        "Invalidates {} during hand evaluation for this hand. Additional uses extend duration by {{val:+{}}}",
        hand_label,
        format_plural(INVALIDATE_HAND_DURATION_HANDS, "hand", "hands")
    )
}

pub(super) fn format_chip_gamble_loss() -> String {
    let loss_pct = (CHIP_GAMBLE_FAIL_CHIP_LOSS_FRACTION * 100.0).round() as i32;
    if loss_pct == 50 {
        "lose half your chips".to_string()
    } else {
        format!("lose {}% of your chips", loss_pct)
    }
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
            let (name, description, key, icon) = rule.view_meta();
            (name.to_string(), description.to_string(), key.to_string(), icon.to_string())
        }
        ModifierEffect::ElectromagnetBoost { .. } => return None,
    };

    let instance_index = *type_counts.entry(type_key.clone()).or_insert(0);
    *type_counts.entry(type_key.clone()).or_insert(0) += 1;

    Some(ActiveModifierView {
        id: format!("modifier-{}-{}", type_key, instance_index),
        name,
        description,
        duration: ModifierDuration::from_expiry(m.expiry),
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
                    duration: ModifierDuration::Hands(hands),
                    icon: "electromagnet_active".to_string(),
                    is_held: false,
                    clears_on_hand_end: hands <= 1,
                    is_personal: true,
                });
            }
        }

        if counts[SpecialCard::Incubator as usize] == 0 {
            let inc = game.special.incubator_bonus(viewer_id);
            if inc.luck_percent > 0 || inc.extra_options > 0 {
                views.push(ActiveModifierView {
                    id: "modifier-incubator_bonus-0".to_string(),
                    name: format!("Incubator (+{}%, +{})", inc.luck_percent, inc.extra_options),
                    description: format!(
                        "Increases your next draft's luck by {}% and adds {} {}",
                        inc.luck_percent,
                        inc.extra_options,
                        plural_word(inc.extra_options, "option", "options")
                    ),
                    duration: ModifierDuration::NextDraft,
                    icon: "incubator".to_string(),
                    is_held: false,
                    clears_on_hand_end: false,
                    is_personal: true,
                });
            }
        }
    }

    views
}
