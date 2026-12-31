/**
 * All definitions for special cards
 */

use rand::RngExt;

use super::*;
use crate::{
    ExpandedCard, GameError, HandType, MoveAction, MoveEvent, Rank, Suit,
    poker::{Card, Hand},
};

const ALL_POOLS: &[CardPool] = &[CardPool::Standard, CardPool::WinnerDraft, CardPool::SpecialBurst];
const STANDARD_AND_DRAFT: &[CardPool] = &[CardPool::Standard, CardPool::WinnerDraft];

fn add_force_draw(mut ctx: UseContext<'_>, rule: DrawRule) -> Result<(), GameError> {
    ctx.add_modifier(
        ModifierEffect::ForceDraw { rule, scope: DrawScope::AllDraws },
        ModifierExpiry::OnCardDraw { count: FORCE_DRAW_COUNT },
    );
    Ok(())
}

fn add_invalidate_hand(mut ctx: UseContext<'_>, hand_type: HandType) -> Result<(), GameError> {
    ctx.add_modifier(
        ModifierEffect::InvalidateHand(hand_type),
        ModifierExpiry::OnHandEnd { count: INVALIDATE_HAND_DURATION_HANDS },
    );
    Ok(())
}

// template for cards which force draws (e.g. draw_heart, draw_low, draw_higher_than_last)
const fn force_draw_card(
    rarity: SpecialCardRarity,
    id: &'static str,
    name: &'static str,
    description: &'static str,
    advanced_description: fn() -> String,
    base_weight: f64,
    on_use: fn(UseContext<'_>) -> Result<(), GameError>,
) -> CardDef {
    CardDef {
        rarity,
        id,
        name,
        description: CardDescription::Static(description),
        advanced_description: Some(CardDescription::Catalogue(advanced_description)),
        roles: &[CardRole::Board, CardRole::Hand],
        stack_mode: StackMode::Duration,
        pools: STANDARD_AND_DRAFT,
        base_weight,
        on_use,
        ..DEFAULT_CONSUMABLE
    }
}

// template for cards which invalidate hands
const fn invalidate_hand_card(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    advanced_description: fn() -> String,
    on_use: fn(UseContext<'_>) -> Result<(), GameError>,
) -> CardDef {
    CardDef {
        rarity: SpecialCardRarity::Common,
        id,
        name,
        description: CardDescription::Static(description),
        advanced_description: Some(CardDescription::Catalogue(advanced_description)),
        roles: &[CardRole::Chaos],
        stack_mode: StackMode::Duration,
        pools: STANDARD_AND_DRAFT,
        base_weight: INVALIDATE_HAND_WEIGHT,
        on_use,
        ..DEFAULT_CONSUMABLE
    }
}

// template for active modifiers
fn held_view(id_key: &str, icon: &str, name: String, description: String) -> Option<ActiveModifierView> {
    Some(ActiveModifierView {
        id: format!("modifier-held_{}-0", id_key),
        name,
        description,
        duration: ModifierDuration::WhileHeld,
        icon: icon.to_string(),
        is_held: true,
        clears_on_hand_end: false,
        is_personal: true,
    })
}

pub(super) const fn build_card_def(card: SpecialCard) -> CardDef {
    match card {
        // definitions of all consumable cards

        SpecialCard::ReplaceCardSelf => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "replace_card_self",
            name: "Replace Hole Card",
            description: CardDescription::Static("Replaces a selected hole card with a new card from the deck"),
            roles: &[CardRole::Hand],
            target: TargetKind::SelfCard,
            pools: ALL_POOLS,
            on_use: |ctx| {
                let ResolvedTarget::SelfCard { card_index } = ctx.target else {
                    return Err(GameError::CardIndexInvalid);
                };
                // create a reference copy of the original card
                let reference_card = ctx.game.players[ctx.player_idx]
                    .cards
                    .get(card_index)
                    .copied()
                    .or_else(|| ctx.game.community.last().copied());
                // draw a new card following draw rules
                let card = draw_deck_card(
                    ctx.game,
                    DrawTarget::Hole { player_id: ctx.player_id },
                    reference_card,
                    ctx.events,
                );
                // and replace the original card, and clear previous reveals if applicable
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
            description: CardDescription::Static("Draws an extra hole card from the deck, visible to everyone"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Deals {{val:{}}} additional hole {} from the deck following {{kw:forced_draw}} rules, visible to all players",
                DRAW_CARD_SELF_COUNT,
                plural_word(DRAW_CARD_SELF_COUNT, "card", "cards")
            ))),
            roles: &[CardRole::Hand],
            pools: ALL_POOLS,
            on_use: |ctx| {
                for _ in 0..DRAW_CARD_SELF_COUNT {
                    ctx.game.deal_public_hole_card(ctx.player_id, ctx.events);
                }
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::ReplaceCardCommunity => CardDef {
            rarity: SpecialCardRarity::Common,
            id: "replace_card_community",
            name: "Replace Community",
            description: CardDescription::Static("Replaces a selected community card with a new card from the deck"),
            advanced_description: Some(CardDescription::Static("Replaces a selected community card with a new card from the deck following {kw:forced_draw} rules")),
            roles: &[CardRole::Board],
            target: TargetKind::CommunityCard,
            pools: ALL_POOLS,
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
            description: CardDescription::Static("Removes a selected community card"),
            roles: &[CardRole::Board],
            target: TargetKind::CommunityCard,
            pools: ALL_POOLS,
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
            description: CardDescription::Static("Draws an extra community card from the deck"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Deals {{val:{}}} additional community {} from the deck following {{kw:forced_draw}} rules",
                DRAW_CARD_COMMUNITY_COUNT,
                plural_word(DRAW_CARD_COMMUNITY_COUNT, "card", "cards")
            ))),
            roles: &[CardRole::Board],
            pools: ALL_POOLS,
            on_use: |ctx| {
                ctx.game.deal_community_cards(DRAW_CARD_COMMUNITY_COUNT, None, ctx.events);
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::RevealCard => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "reveal_card",
            name: "Reveal Card",
            description: CardDescription::Static("Reveals {val:1} chosen opponent hole card to you"),
            advanced_description: Some(CardDescription::Static("Reveals {val:1} chosen opponent hole card to you. Expires when the round ends or the card is replaced")),
            roles: &[CardRole::Hand],
            target: TargetKind::OpponentCard,
            stack_mode: StackMode::Separate,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                // validate target and target card exists
                let ResolvedTarget::OpponentCard { target_id, target_idx, card_index } = ctx.target else {
                    return Err(GameError::InvalidTargetPlayer);
                };
                let t_p = &mut ctx.game.players[target_idx];
                // validate card is not already visible
                if t_p.card_visibility[card_index].contains(&ctx.player_id) {
                    return Err(GameError::CardAlreadyVisible);
                }
                // make the card visible to the user
                t_p.card_visibility[card_index].push(ctx.player_id);
                let viewer_id = ctx.player_id;
                // then produce the corresponding modifier
                ctx.add_modifier(
                    ModifierEffect::RevealCard { target_id, card_index, viewer_id },
                    ModifierExpiry::OnHandEnd { count: 1 },
                );
                // and make an event to trigger the animation client-side
                ctx.events.push(MoveEvent {
                    actor_id: Some(ctx.player_id),
                    action: MoveAction::RevealCard { target_id, card_index, public_card: None },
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
            description: CardDescription::Static("{neg:Fold}, but recover your bet from the pot"),
            advanced_description: Some(CardDescription::Static("Immediately {neg:folds} you and refunds your full committed bet from the pot. Unaffected by {kw:income_boost} and does not count as lost chips")),
            roles: &[CardRole::Economy],
            pools: ALL_POOLS,
            on_use: |ctx| {
                // get calculated bet amount and add it to player chips
                let refund = withdraw_bet(ctx.player_id, ctx.player_idx, ctx.game, ctx.events);
                ctx.game.players[ctx.player_idx].chips += refund;
                // fold the player and trigger the corresponding move animation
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
            description: CardDescription::Catalogue(|| {
                let grant = if ANTE_UP_CHIP_BOOST_COUNT == 1 {
                    "a {card:chip_boost}".to_string()
                } else {
                    format!("{{val:{}}} {{card:chip_boost}}s", ANTE_UP_CHIP_BOOST_COUNT)
                };
                format!("Permanently raises blind and minimum raise cost, and gives you {}", grant)
            }),
            advanced_description: Some(CardDescription::Catalogue(|| {
                let step = format_multiplier(ANTE_UP_STEP);
                let grant = if ANTE_UP_CHIP_BOOST_COUNT == 1 {
                    "a {card:chip_boost}".to_string()
                } else {
                    format!("{{val:{}}} {{card:chip_boost}}s", ANTE_UP_CHIP_BOOST_COUNT)
                };
                format!(
                    "Permanently increases {{kw:effective_blind}} across the game, starting at {{val:+{}x}} and growing by {{val:{}x}} per use. Grants {}, bypassing your {{kw:slot_limit}}.",
                    step, step, grant
                )
            })),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Effect,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                ctx.add_modifier(
                    ModifierEffect::AnteMultiplier { multiplier: ante_multiplier_for_uses(1), uses: 1 },
                    ModifierExpiry::OnGameEnd,
                );
                give_special_card(SpecialCard::ChipBoost, ANTE_UP_CHIP_BOOST_COUNT, true, ctx.player_id, ctx.game, ctx.events)
            },
            // ante up uses a pity system, such that it is guaranteed to be rolled within some number of rolls
            // this is done because ante up is a major source of game pressure, permanently making the game more expensive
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
            description: CardDescription::Catalogue(|| format!(
                "Multiplies pot winnings this hand by {{val:{}x}}",
                format_multiplier(POT_MULT_MULTIPLIER)
            )),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Multiplies all pot payouts this hand by {{val:{}x}}. Stacks multiplicatively with additional uses",
                format_multiplier(POT_MULT_MULTIPLIER)
            ))),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Effect,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                ctx.add_modifier(
                    ModifierEffect::PotMultiplier { multiplier: POT_MULT_MULTIPLIER },
                    ModifierExpiry::OnHandEnd { count: POT_MULT_DURATION_HANDS },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::RaiseBlock => CardDef {
            rarity: SpecialCardRarity::Common,
            id: "raise_block",
            name: "Raise Block",
            description: CardDescription::Static("Prevents raises by all players until your next turn"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Prevents raises by all players until your next turn. Additional uses extend duration by {{val:+{}}}",
                format_plural(RAISE_BLOCK_TURNS, "turn", "turns")
            ))),
            roles: &[CardRole::Chaos],
            stack_mode: StackMode::Duration,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                ctx.add_modifier(
                    ModifierEffect::RaisesBlocked,
                    ModifierExpiry::OnPlayerTurn { count: RAISE_BLOCK_TURNS, player_id },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::SpecialBlock => CardDef {
            rarity: SpecialCardRarity::Common,
            id: "special_block",
            name: "Special Block",
            description: CardDescription::Static("Prevents special cards from being played until your next turn"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Prevents special cards from being played until your next turn. Additional uses extend duration by {{val:+{}}}",
                format_plural(SPECIAL_BLOCK_TURNS, "turn", "turns")
            ))),
            roles: &[CardRole::Chaos],
            stack_mode: StackMode::Duration,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                ctx.add_modifier(
                    ModifierEffect::SpecialsBlocked,
                    ModifierExpiry::OnPlayerTurn { count: SPECIAL_BLOCK_TURNS, player_id },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::ChipBoost => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "chip_boost",
            name: "Chip Boost",
            description: CardDescription::Dynamic(|ctx| match ctx.game() {
                Some(game) => format!("Gain {{val:+{}}} chips", chip_boost_payout(game)),
                None => "Gain chips scaling with the blind".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(CHIP_BOOST_BLIND_MULT);
                match ctx.game() {
                    Some(game) => format!("Gain {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}})", chip_boost_payout(game), mult),
                    None => format!("Gain {{val:{}x}} {{kw:effective_blind}}", mult),
                }
            })),
            roles: &[CardRole::Economy],
            pools: ALL_POOLS,
            on_use: |ctx| {
                let base_gain = chip_boost_payout(ctx.game);
                ctx.game.grant_chips(ctx.player_idx, base_gain, false, ctx.events);
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::ChipGamble => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "chip_gamble",
            name: "Chip Gamble",
            description: CardDescription::Dynamic(|ctx| {
                let loss = format_chip_gamble_loss();
                match ctx.game() {
                    Some(game) => {
                        let chips = chip_gamble_payout(game);
                        let pct = (game.special.gamble_success_chance() * 100.0).round() as i32;
                        format!(
                            "{{val:{}%}} chance to gain {{val:+{}}} chips. On failure, {{neg:{}}} and {{neg:fold}}",
                            pct, chips, loss
                        )
                    }
                    None => format!(
                        "Chance to gain a significant number of chips, or force you to {{neg:{}}} and {{neg:fold}}",
                        loss
                    ),
                }
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let loss = format_chip_gamble_loss();
                let mult = format_multiplier(CHIP_GAMBLE_BLIND_MULT);
                let decay = format_multiplier(CHIP_GAMBLE_SUCCESS_DECAY);
                match ctx.game() {
                    Some(game) => {
                        let chips = chip_gamble_payout(game);
                        let pct = (game.special.gamble_success_chance() * 100.0).round() as i32;
                        let next_pct = (game.special.gamble_success_chance() * CHIP_GAMBLE_SUCCESS_DECAY * 100.0).round() as i32;
                        format!(
                            "{{val:{}%}} chance to gain {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}). Successes multiply win chance by {{val:{}x}} (next: {{val:{}%}}). Failure forces you to {{neg:{}}} and {{neg:fold}}, and resets the success chance of this card",
                            pct, chips, mult, decay, next_pct, loss
                        )
                    }
                    None => format!(
                        "Chance to gain {{val:{}x}} {{kw:effective_blind}}. Successes multiply win chance by {{val:{}x}}. Failure forces you to {{neg:{}}} and {{neg:fold}}, and resets the success chance of this card",
                        mult, decay, loss
                    ),
                }
            })),
            roles: &[CardRole::Economy],
            pools: ALL_POOLS,
            on_use: |ctx| {
                // rolls to see whether the player receives or loses chips
                if ctx.game.ctx.rng.random_bool(ctx.game.special.gamble_success_chance()) {
                    // calculate and give chips
                    let base_gain = chip_gamble_payout(ctx.game);
                    ctx.game.grant_chips(ctx.player_idx, base_gain, false, ctx.events);
                    // reduce future success chance
                    ctx.game.special.gamble_success_chance *= CHIP_GAMBLE_SUCCESS_DECAY;
                } else {
                    // take player chips back from pot
                    withdraw_bet(ctx.player_id, ctx.player_idx, ctx.game, ctx.events);
                    // remove player chips and return loss
                    let lost = {
                        let player = &mut ctx.game.players[ctx.player_idx];
                        let before = player.chips;
                        player.chips = (player.chips as f64 * (1.0 - CHIP_GAMBLE_FAIL_CHIP_LOSS_FRACTION)).round() as i32;
                        before - player.chips
                    };
                    if lost > 0 {
                        ctx.events.push(MoveEvent {
                            actor_id: Some(ctx.player_id),
                            action: MoveAction::LoseChips { amount: lost, target_slot: None },
                            private: false,
                        });
                    }
                    // fold the player
                    ctx.game.force_fold_player(ctx.player_idx, ctx.events);
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::PlayerFolded,
                        private: false,
                    });
                    // reset success chance
                    ctx.game.special.gamble_success_chance = CHIP_GAMBLE_INITIAL_CHANCE;
                }
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::Blackjack => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "blackjack",
            name: "Blackjack",
            description: CardDescription::Catalogue(|| {
                let deal = if BLACKJACK_DRAW_CARD_COUNT == 1 {
                    "a {card:draw_card_self}".to_string()
                } else {
                    format!("{{val:{}}} {{card:draw_card_self}}s", BLACKJACK_DRAW_CARD_COUNT)
                };
                format!("Switches this hand to use blackjack scoring and deals everyone {}", deal)
            }),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Changes hand scoring to {{kw:blackjack}} for this hand. Deals {{val:{}}} {{card:draw_card_self}}{} to every player (bypassing {{kw:slot_limit}})",
                BLACKJACK_DRAW_CARD_COUNT,
                plural_word(BLACKJACK_DRAW_CARD_COUNT, "", "s")
            ))),
            tags: &[CardTag::PreflopOnly],
            roles: &[CardRole::Chaos],
            stack_mode: StackMode::Duration,
            pools: ALL_POOLS,
            can_use: |game, _| game.round == crate::Round::Preflop,
            on_use: |mut ctx| {
                if ctx.game.round != crate::Round::Preflop {
                    return Err(GameError::PreflopOnly);
                }
                ctx.add_modifier(
                    ModifierEffect::BlackjackScoring,
                    ModifierExpiry::OnHandEnd { count: BLACKJACK_DURATION_HANDS },
                );
                give_special_card_to_all(SpecialCard::DrawCardSelf, BLACKJACK_DRAW_CARD_COUNT, true, ctx.game, ctx.events)?;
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

        // force draw rules - these are all very similar in definition and purpose
        // therefore this draws heavily on the force_draw_card template function
        // and the format_force_draw_adv function to generate advanced descriptions

        SpecialCard::DrawHeart => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_heart", 
            "Draw Heart",
            "Forces the next drawn card to be a {suit:heart}",
            || format_force_draw_adv("a {suit:heart}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::Heart),
        ),
        SpecialCard::DrawSpade => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_spade", 
            "Draw Spade",
            "Forces the next drawn card to be a {suit:spade}",
            || format_force_draw_adv("a {suit:spade}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::Spade),
        ),
        SpecialCard::DrawDiamond => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_diamond", 
            "Draw Diamond",
            "Forces the next drawn card to be a {suit:diamond}",
            || format_force_draw_adv("a {suit:diamond}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::Diamond),
        ),
        SpecialCard::DrawClub => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_club", 
            "Draw Club",
            "Forces the next drawn card to be a {suit:club}",
            || format_force_draw_adv("a {suit:club}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::Club),
        ),
        SpecialCard::DrawFace => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_face", 
            "Draw Face",
            "Forces the next drawn card to be a face card",
            || format_force_draw_adv("a {val:J}, {val:Q}, or {val:K}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::Face),
        ),
        SpecialCard::DrawHigh => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_high", 
            "Draw High",
            "Forces the next drawn card to be a {val:10} or higher",
            || format_force_draw_adv("a {val:10}, {val:J}, {val:Q}, {val:K}, or {val:A}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::High),
        ),
        SpecialCard::DrawLow => force_draw_card(
            SpecialCardRarity::Common, 
            "draw_low", 
            "Draw Low",
            "Forces the next drawn card to be a {val:5} or lower",
            || format_force_draw_adv("a {val:2}, {val:3}, {val:4}, or {val:5}"),
            FORCE_DRAW_SUIT_RANK_WEIGHT, |ctx| add_force_draw(ctx, DrawRule::Low),
        ),
        SpecialCard::DrawHigherThanLast => force_draw_card(
            SpecialCardRarity::Uncommon, 
            "draw_higher_than_last", 
            "Draw Higher",
            "Forces the next drawn card to be at least as high as the previous card",
            || format_force_draw_adv("a rank greater than or equal to the last card drawn"),
            FORCE_DRAW_RELATIVE_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::HigherThanLast),
        ),
        SpecialCard::DrawLowerThanLast => force_draw_card(
            SpecialCardRarity::Uncommon, 
            "draw_lower_than_last", 
            "Draw Lower",
            "Forces the next drawn card to be at most as high as the previous card",
            || format_force_draw_adv("a rank less than or equal to the last card drawn"),
            FORCE_DRAW_RELATIVE_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::LowerThanLast),
        ),
        SpecialCard::DrawSameSuitAsLast => force_draw_card(
            SpecialCardRarity::Uncommon, 
            "draw_same_suit_as_last", 
            "Draw Same Suit",
            "Forces the next drawn card to match the suit of the previous card",
            || format_force_draw_adv("the suit of the last card drawn"),
            FORCE_DRAW_RELATIVE_WEIGHT, 
            |ctx| add_force_draw(ctx, DrawRule::SameSuitAsLast),
        ),

        // invalidation rules. similarly to force draw rules, these are all very
        // similar in definition, so this is templated 

        SpecialCard::InvalidateFlush => invalidate_hand_card(
            "invalidate_flush", 
            "No Flushes", 
            "Disables Flushes for this hand",
            || format_invalidate_hand_adv("Flushes"), 
            |ctx| add_invalidate_hand(ctx, HandType::Flush),
        ),
        SpecialCard::InvalidateStraight => invalidate_hand_card(
            "invalidate_straight", "No Straights", "Disables Straights for this hand",
            || format_invalidate_hand_adv("Straights"), |ctx| add_invalidate_hand(ctx, HandType::Straight),
        ),
        SpecialCard::InvalidateThreeOfAKind => invalidate_hand_card(
            "invalidate_three_of_a_kind", "No Three of a Kind", "Disables Three of a Kind for this hand",
            || format_invalidate_hand_adv("Three of a Kind"), |ctx| add_invalidate_hand(ctx, HandType::ThreeOfAKind),
        ),
        SpecialCard::InvalidateTwoPair => invalidate_hand_card(
            "invalidate_two_pair", "No Two Pair", "Disables Two Pair for this hand",
            || format_invalidate_hand_adv("Two Pair"), |ctx| add_invalidate_hand(ctx, HandType::TwoPair),
        ),
        SpecialCard::InvalidateFullHouse => invalidate_hand_card(
            "invalidate_full_house", "No Full House", "Disables Full Houses for this hand",
            || format_invalidate_hand_adv("Full Houses"), |ctx| add_invalidate_hand(ctx, HandType::FullHouse),
        ),

        // Secret / chaos / economy consumables
        SpecialCard::Special => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "special",
            name: "Special",
            description: CardDescription::Static("Gives you a burst of random special cards, ignoring your card limit"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Grants {{val:{}}} random {{kw:consumable}} {} from the {{kw:burst_pool}}, bypassing the {{kw:slot_limit}}",
                SECRET_SPECIAL_BURST_COUNT,
                plural_word(SECRET_SPECIAL_BURST_COUNT, "card", "cards")
            ))),
            tags: &[CardTag::Secret],
            roles: &[CardRole::Chaos],
            on_use: |ctx| {
                let pool: Vec<(SpecialCard, f64)> = ALL_SPECIAL_CARDS
                    .iter()
                    .copied()
                    .filter(|card| card.in_pool(CardPool::SpecialBurst))
                    .map(|card| (card, 1.0))
                    .collect();

                if !pool.is_empty() {
                    for _ in 0..SECRET_SPECIAL_BURST_COUNT {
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
                    if game.ctx.rng.random_bool(SECRET_SPECIAL_DROP_CHANCE) {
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
            description: CardDescription::Static("Prevents any more community cards from being dealt this hand"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Forces remaining community deals to be {{kw:unmarked}} this hand. Additional uses extend duration by {{val:+{}}}",
                format_plural(DISCARD_DURATION_HANDS, "hand", "hands")
            ))),
            tags: &[CardTag::Secret],
            roles: &[CardRole::Chaos, CardRole::Board],
            stack_mode: StackMode::Duration,
            on_use: |mut ctx| {
                ctx.add_modifier(
                    ModifierEffect::ForceDraw { rule: DrawRule::Nothing, scope: DrawScope::CommunityOnly },
                    ModifierExpiry::OnHandEnd { count: DISCARD_DURATION_HANDS },
                );
                Ok(())
            },
            on_global_event: Some(|event, game, move_events| {
                #[cfg(test)]
                if game.special.suppress_secret_drops {
                    return;
                }
                if let GameEvent::SpecialDiscarded { player_id, .. } = event {
                    if game.ctx.rng.random_bool(SECRET_DISCARD_DROP_CHANCE) {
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
            description: CardDescription::Static("Swaps your hand with that of a chosen opponent, unless their hand is currently stronger"),
            advanced_description: Some(CardDescription::Static("Swaps your hand with that of a chosen opponent, unless their hand is currently stronger. Respects {kw:blackjack} scoring and revealed cards")),
            roles: &[CardRole::Hand],
            target: TargetKind::OpponentPlayer,
            pools: ALL_POOLS,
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
                } else {
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::HandSwapFailed,
                        private: true,
                    });
                }
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::Joker => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "joker",
            name: "Joker",
            description: CardDescription::Static("Converts a selected community card into a joker"),
            advanced_description: Some(CardDescription::Static("Replaces a selected community card with a {kw:joker} for the rest of this hand")),
            roles: &[CardRole::Board],
            target: TargetKind::CommunityCard,
            pools: ALL_POOLS,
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
            description: CardDescription::Catalogue(|| format!(
                "Deals {{val:{}}} consumable special {} to you and {{val:{}}} to everyone else",
                SPECIAL_SPREAD_SELF_COUNT,
                plural_word(SPECIAL_SPREAD_SELF_COUNT, "card", "cards"),
                SPECIAL_SPREAD_OTHER_COUNT
            )),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Deals {{val:{}}} {{kw:consumable}} {} to you and {{val:{}}} to each other unfolded player, bypassing the {{kw:slot_limit}}",
                SPECIAL_SPREAD_SELF_COUNT,
                plural_word(SPECIAL_SPREAD_SELF_COUNT, "card", "cards"),
                SPECIAL_SPREAD_OTHER_COUNT
            ))),
            tags: &[CardTag::DraftOnly],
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
                    let count = if p_id == ctx.player_id { SPECIAL_SPREAD_SELF_COUNT } else { SPECIAL_SPREAD_OTHER_COUNT };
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
            description: CardDescription::Catalogue(|| format!(
                "Increases the rank of a selected hole or community card by {{val:{}}}",
                RANK_BOOST_STEP
            )),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Increases the rank of a selected hole or community card by {{val:{}}}. Changes {{val:A}} to {{val:2}} and converts {{kw:unmarked}} into {{val:A}}",
                RANK_BOOST_STEP
            ))),
            roles: &[CardRole::Hand, CardRole::Board],
            target: TargetKind::SelfOrCommunityCard,
            pools: ALL_POOLS,
            on_use: |ctx| {
                let (is_self_target, card_index) = match ctx.target {
                    ResolvedTarget::SelfCard { card_index } => (true, card_index),
                    ResolvedTarget::CommunityCard { card_index } => (false, card_index),
                    _ => return Err(GameError::CardIndexInvalid),
                };
                let target_card = if is_self_target {
                    ctx.game.players[ctx.player_idx].cards.get_mut(card_index)
                } else {
                    ctx.game.community.get_mut(card_index)
                }
                .ok_or(GameError::CardIndexInvalid)?;
                match target_card {
                    ExpandedCard::PlayingCard(card) => {
                        for _ in 0..RANK_BOOST_STEP {
                            card.rank = match card.rank {
                                Rank::None => Rank::Ace,
                                Rank::Ace => Rank::Two,
                                rank => Rank::from((rank as u8) + 1),
                            };
                        }
                    }
                    ExpandedCard::Unmarked => {
                        *target_card = ExpandedCard::PlayingCard(Card { rank: Rank::Ace, suit: Suit::Suitless });
                    }
                    ExpandedCard::Joker(_) => return Err(GameError::InvalidAction),
                }
                if is_self_target {
                    let p = &ctx.game.players[ctx.player_idx];
                    let is_public = ctx.game.players.iter().all(|other| p.card_visibility[card_index].contains(&other.id));
                    let public_card = is_public.then(|| crate::api::convert_to_cardview(&p.cards[card_index]));
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::ReplaceHole { index: card_index, public_card },
                        private: false,
                    });
                } else {
                    let card = crate::api::convert_to_cardview(&ctx.game.community[card_index]);
                    ctx.events.push(MoveEvent {
                        actor_id: None,
                        action: MoveAction::ReplaceCommunity { index: card_index, card },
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
            description: CardDescription::Static("Changes the suit of a selected hole card to match another card in your hand"),
            advanced_description: Some(CardDescription::Static("Changes the suit of a selected hole card to match another card in your hand. Fails if there are no valid suits to copy")),
            roles: &[CardRole::Hand],
            target: TargetKind::SelfCard,
            pools: ALL_POOLS,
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
                if let ExpandedCard::PlayingCard(card) = &mut ctx.game.players[ctx.player_idx].cards[card_index] {
                    card.suit = chosen_suit;
                }
                let p = &ctx.game.players[ctx.player_idx];
                let is_public = ctx.game.players.iter().all(|other| p.card_visibility[card_index].contains(&other.id));
                let public_card = is_public.then(|| crate::api::convert_to_cardview(&p.cards[card_index]));
                ctx.events.push(MoveEvent {
                    actor_id: Some(ctx.player_id),
                    action: MoveAction::ReplaceHole { index: card_index, public_card },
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
            description: CardDescription::Static("Replaces all of your hole cards from the deck"),
            roles: &[CardRole::Hand],
            pools: ALL_POOLS,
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
                        DrawTarget::Hole { player_id: ctx.player_id },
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
            description: CardDescription::Static("Refunds some of the chips spent this hand on {neg:loss}"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Refunds {{val:{}%}} of chips spent this hand on {{neg:folding}} or {{neg:losing showdown}}. Stacks multiplicatively",
                LOSS_INSURANCE_PERCENT
            ))),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Effect,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                ctx.add_modifier(
                    ModifierEffect::LossInsurance {
                        player_id,
                        rebate_rate: LOSS_INSURANCE_PERCENT as f64 / 100.0,
                    },
                    ModifierExpiry::OnHandEnd { count: 1 },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::BetRebate => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "bet_rebate",
            name: "Bet Rebate",
            description: CardDescription::Static("After a few hands, refunds part of your called bets made while active"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Tracks {{val:{}%}} of your {{kw:called_chips}} and returns them at the start of the {{val:{}}} hand after use. Stacks separately",
                BET_REBATE_PERCENT,
                format_ordinal(BET_REBATE_DURATION_HANDS)
            ))),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Separate,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                let street_start_bet = ctx.game.players[ctx.player_idx].round_bet;
                ctx.add_modifier(
                    ModifierEffect::BetRebate {
                        player_id,
                        rebate_rate: BET_REBATE_PERCENT as f64 / 100.0,
                        accumulated_bet: 0,
                        street_start_bet,
                        street_credited: 0,
                        hand_credited: 0,
                    },
                    ModifierExpiry::OnHandStart { count: BET_REBATE_DURATION_HANDS },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::ChipStipend => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "chip_stipend",
            name: "Chip Stipend",
            description: CardDescription::Dynamic(|ctx| match ctx.game() {
                Some(game) => format!(
                    "Gain {{val:+{}}} chips at the start of each hand for {{val:{}}}",
                    chip_stipend_payout(game),
                    format_plural(CHIP_STIPEND_DURATION_HANDS, "hand", "hands")
                ),
                None => "Gain chips at the start of each hand for several hands".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(CHIP_STIPEND_BLIND_MULT);
                let duration = format_plural(CHIP_STIPEND_DURATION_HANDS, "hand", "hands");
                match ctx.game() {
                    Some(game) => format!(
                        "Grants {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) at the start of each hand for {{val:{}}}. Stacks separately",
                        chip_stipend_payout(game), mult, duration
                    ),
                    None => format!(
                        "Grants {{val:{}x}} {{kw:effective_blind}} at hand start for {{val:{}}}. Stacks separately",
                        mult, duration
                    ),
                }
            })),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Separate,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                ctx.add_modifier(
                    ModifierEffect::ChipStipend { player_id },
                    ModifierExpiry::OnHandStart { count: CHIP_STIPEND_DURATION_HANDS },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::Draw => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "draw",
            name: "Draw",
            description: CardDescription::Static("Deals revealed cards to every player, extra cards to you, and one to the board"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Deals {{val:{}}} revealed hole {} to you, {{val:{}}} to each unfolded opponent, and {{val:{}}} community {}",
                SECRET_DRAW_SELF_COUNT,
                plural_word(SECRET_DRAW_SELF_COUNT, "card", "cards"),
                SECRET_DRAW_OPPONENT_COUNT,
                SECRET_DRAW_COMMUNITY_COUNT,
                plural_word(SECRET_DRAW_COMMUNITY_COUNT, "card", "cards")
            ))),
            tags: &[CardTag::Secret],
            roles: &[CardRole::Chaos, CardRole::Hand, CardRole::Board],
            on_use: |ctx| {
                for _ in 0..SECRET_DRAW_SELF_COUNT {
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
                    for _ in 0..SECRET_DRAW_OPPONENT_COUNT {
                        ctx.game.deal_public_hole_card(target_id, ctx.events);
                    }
                }

                ctx.game.deal_community_cards(SECRET_DRAW_COMMUNITY_COUNT, None, ctx.events);
                Ok(())
            },
            on_global_event: Some(|event, game, move_events| {
                #[cfg(test)]
                if game.special.suppress_secret_drops {
                    return;
                }
                if let GameEvent::CardDrawn { target: DrawTarget::Hole { player_id } } = event {
                    if game.ctx.special_card_limit > 0 && game.ctx.rng.random_bool(SECRET_DRAW_DROP_CHANCE) {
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
            description: CardDescription::Catalogue(|| format!(
                "Permanently increases your special card capacity by {{val:{}}}",
                EXTRA_SLOT_CAPACITY_BONUS
            )),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Permanently adds {{val:+{}}} to your {{kw:slot_limit}} for the rest of the game. Stacks additively",
                EXTRA_SLOT_CAPACITY_BONUS
            ))),
            roles: &[CardRole::Chaos],
            stack_mode: StackMode::Effect,
            pools: ALL_POOLS,
            on_use: |mut ctx| {
                let player_id = ctx.player_id;
                ctx.game.special.add_extra_special_capacity(player_id, EXTRA_SLOT_CAPACITY_BONUS);
                ctx.add_modifier(
                    ModifierEffect::ExtraSlot { player_id, extra_slots: EXTRA_SLOT_CAPACITY_BONUS },
                    ModifierExpiry::OnGameEnd,
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::OmniscientEye => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "omniscient_eye",
            name: "Omniscient Eye",
            description: CardDescription::Static("Reveals all hole cards to everyone"),
            advanced_description: Some(CardDescription::Static("Reveals the hole cards of every unfolded player to all players. Expires at the end of the hand")),
            roles: &[CardRole::Hand, CardRole::Chaos],
            pools: ALL_POOLS,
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
                            action: MoveAction::RevealCard { target_id, card_index, public_card },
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
            description: CardDescription::Dynamic(|ctx| match ctx.game() {
                Some(game) => format!(
                    "Adds {{val:+{}}} chips to the pot and boosts draft luck this hand",
                    draft_star_pot_bonus(game)
                ),
                None => "Adds chips to the pot and boosts draft luck this hand".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let pot_mult = format_multiplier(DRAFT_STAR_POT_BLIND_MULT);
                match ctx.game() {
                    Some(game) => format!(
                        "Adds {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) to the pot and grants {{val:+{}%}} {{kw:draft}} {{kw:luck}} this hand. Stacks additively",
                        draft_star_pot_bonus(game), pot_mult, DRAFT_STAR_LUCK_BONUS_PERCENT
                    ),
                    None => format!(
                        "Adds {{val:{}x}} {{kw:effective_blind}} to the pot and grants {{val:+{}%}} {{kw:draft}} {{kw:luck}} this hand. Stacks additively",
                        pot_mult, DRAFT_STAR_LUCK_BONUS_PERCENT
                    ),
                }
            })),
            tags: &[CardTag::PreflopOnly],
            roles: &[CardRole::Economy, CardRole::Chaos],
            stack_mode: StackMode::Effect,
            pools: ALL_POOLS,
            can_use: |game, _| game.round == crate::Round::Preflop,
            on_use: |mut ctx| {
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
                ctx.add_modifier(
                    ModifierEffect::DraftLuckBoost { bonus_percent: DRAFT_STAR_LUCK_BONUS_PERCENT },
                    ModifierExpiry::OnHandEnd { count: DRAFT_STAR_DURATION_HANDS },
                );
                Ok(())
            },
            ..DEFAULT_CONSUMABLE
        },
        SpecialCard::CardMimic => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "card_mimic",
            name: "Card Mimic",
            description: CardDescription::Dynamic(|ctx| match ctx.game().and_then(|g| g.special.last_played_consumable) {
                Some(copied) => format!("Becomes the last consumable card played ({{card:{}}})", copied.def().id),
                None => "Becomes the last consumable card played".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| match ctx.game().and_then(|g| g.special.last_played_consumable) {
                Some(copied) => format!(
                    "Replaces itself with the last {{kw:consumable}} card played ({{card:{}}}). Cannot copy itself",
                    copied.def().id
                ),
                None => "Replaces itself with the last {kw:consumable} card played. Cannot copy itself".to_string(),
            })),
            roles: &[CardRole::Chaos],
            pools: ALL_POOLS,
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
                    GameEvent::SpecialReceived { player_id: ctx.player_id, card: copied },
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
            ..DEFAULT_CONSUMABLE
        },

        // definitions of all held cards

        SpecialCard::ChipSapling => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "chip_sapling",
            name: "Chip Sapling",
            description: CardDescription::Dynamic(|ctx| match sapling_tenths_for_ctx(ctx) {
                Some((game, tenths)) => sapling_describe_from_tenths(game, tenths),
                None => "Grants a decreasing amount of chips at the start of each hand".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| match sapling_tenths_for_ctx(ctx) {
                Some((game, tenths)) => sapling_advanced_describe_from_tenths(game, tenths),
                None => format!(
                    "Starts at {{val:{}x}} {{kw:effective_blind}}, decaying {{val:{}x}} per hand down to {{val:{}x}}",
                    format_multiplier(SAPLING_INITIAL_TENTHS as f64 / 10.0),
                    format_multiplier(SAPLING_DECAY_TENTHS as f64 / 10.0),
                    format_multiplier(SAPLING_MIN_TENTHS as f64 / 10.0)
                ),
            })),
            roles: &[CardRole::Economy],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, _copy_count, game, move_events| {
                if !matches!(event, GameEvent::HandStarted)
                    || game.players[owner_idx].folded
                    || game.players[owner_idx].chips == 0
                {
                    return;
                }
                sync_player_sapling_payouts(game, owner_idx);
                let player_id = game.players[owner_idx].id;
                // calculates payouts from the sapling_multipliers_tenths hashmap
                let base_payout: i32 = game
                    .special
                    .sapling_tenths(player_id)
                    .iter()
                    .map(|&tenths| sapling_payout_for_tenths(game, tenths))
                    .sum();
                // pays out
                game.grant_chips(owner_idx, base_payout, false, move_events);
                // reduces sapling values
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
            // handles removing the sapling from the pay hashmap if it is removed from the player card slots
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
            // sums over individual payouts to get the total payout and decrease, and shows this in
            // the summary modifier
            held_modifier_view: Some(|game, player_idx, copy_count| {
                let player_id = game.players[player_idx].id;
                let sapling_tenths = game.special.sapling_tenths(player_id);
                let mut total_chips = 0i32;
                let mut next_total_chips = 0i32;
                for i in 0..copy_count {
                    let tenths = sapling_tenths.get(i).copied().unwrap_or(SAPLING_INITIAL_TENTHS);
                    let next_tenths = tenths.saturating_sub(SAPLING_DECAY_TENTHS).max(SAPLING_MIN_TENTHS);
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
                held_view("chip_sapling", "chip_sapling", format!("Chip Sapling (+{} chips)", total_chips), description)
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::IncomeBoost => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "income_boost",
            name: "Income Boost",
            description: CardDescription::Static("Slightly increases all chip gains"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Adds {{val:+{}%}} {{kw:income_boost}} per copy held. Stacks additively",
                INCOME_BOOST_PERCENT_PER_COPY
            ))),
            roles: &[CardRole::Economy],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                income_boost_percent: INCOME_BOOST_PERCENT_PER_COPY,
                ..PassiveBonuses::DEFAULT
            },
            held_modifier_view: Some(|_game, _player_idx, copy_count| {
                let pct = copy_count * INCOME_BOOST_PERCENT_PER_COPY;
                held_view("income_boost", "income_boost", format!("Income Boost (+{}%)", pct), format!("Increases all chip gains by {}%", pct))
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::CowboyHat => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "cowboy_hat",
            name: "Cowboy Hat",
            description: CardDescription::Dynamic(|ctx| match ctx.game() {
                Some(game) => format!("Grants {{val:+{}}} chips when you reach the showdown", cowboy_hat_payout(game)),
                None => "Grants chips when you reach showdown".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(COWBOY_HAT_BLIND_MULT);
                match ctx.game() {
                    Some(game) => format!(
                        "Grants {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) per copy at {{kw:showdown}}. Fails if you are out of chips",
                        cowboy_hat_payout(game), mult
                    ),
                    None => format!(
                        "Grants {{val:{}x}} {{kw:effective_blind}} per copy at {{kw:showdown}}. Fails if you are out of chips",
                        mult
                    ),
                }
            })),
            roles: &[CardRole::Economy],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                // when reaching showdown and not folded, pay out according to calculated payout amount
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
            held_modifier_view: Some(|game, _player_idx, copy_count| {
                let chips = cowboy_hat_payout(game).saturating_mul(copy_count as i32);
                held_view("cowboy_hat", "cowboy_hat", format!("Cowboy Hat (+{} chips)", chips), format!("Grants +{} chips when you reach showdown", chips))
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Photocopier => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "photocopier",
            name: "Photocopier",
            description: CardDescription::Catalogue(|| format!(
                "At hand start, attempts to copy {{val:{}}} of your consumable cards. Rarer cards are harder to copy",
                PHOTOCOPIER_ATTEMPTS_PER_COPY
            )),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "At hand start, attempts to copy {{val:{}}} of your {{kw:consumable}} cards per copy of this card. Success chance decreases with rarity. Common {{val:{}%}}, Uncommon {{val:{}%}}, Rare {{val:{}%}}, Legendary {{val:{}%}}",
                PHOTOCOPIER_ATTEMPTS_PER_COPY,
                PHOTOCOPIER_COMMON_CHANCE_PERCENT,
                PHOTOCOPIER_UNCOMMON_CHANCE_PERCENT,
                PHOTOCOPIER_RARE_CHANCE_PERCENT,
                PHOTOCOPIER_LEGENDARY_CHANCE_PERCENT
            ))),
            roles: &[CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, _copy_count, game, move_events| {
                if !matches!(event, GameEvent::HandStarted) || game.players[owner_idx].folded {
                    return;
                }
                // gets the slots with photocopiers in them - used in animations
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
                // gets all owned consumables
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
                // for every photocopier owned, attempt to copy a random consumable
                for copier_slot in copier_slots {
                    for _ in 0..PHOTOCOPIER_ATTEMPTS_PER_COPY {
                        if game.players[owner_idx].special_cards.len() >= player_limit {
                            break;
                        }
                        let picked_idx = game.ctx.rng.random_range(0..consumables.len());
                        let candidate = consumables[picked_idx];
                        let chance = candidate.rarity().photocopier_copy_chance();
                        // if it succeeds, give the player the card, animating from the photocopier slot
                        if game.ctx.rng.random_bool(chance) {
                            let _ = give_special_card_with_source(
                                candidate, 1, false, player_id, Some(copier_slot), game, move_events,
                            );
                        }
                    }
                }
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::FiveLeafClover => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "five_leaf_clover",
            name: "5 Leaf Clover",
            description: CardDescription::Static("Lucky"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Grants {{val:+{}%}} {{kw:luck}} per copy. Stacks additively",
                CLOVER_LUCK_PERCENT_PER_COPY
            ))),
            roles: &[CardRole::Economy, CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                luck_percent: CLOVER_LUCK_PERCENT_PER_COPY,
                ..PassiveBonuses::DEFAULT
            },
            held_modifier_view: Some(|_game, _player_idx, copy_count| {
                let pct = copy_count * CLOVER_LUCK_PERCENT_PER_COPY;
                held_view("five_leaf_clover", "five_leaf_clover", format!("5 Leaf Clover (+{}%)", pct), format!("Increases your luck by {}%", pct))
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Overdrafter => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "overdrafter",
            name: "Overdrafter",
            description: CardDescription::Static("Increases the number of cards offered in drafts"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Adds {{val:+{}}} {} per copy to all {{kw:draft}}s",
                OVERDRAFTER_EXTRA_OPTIONS_PER_COPY,
                plural_word(OVERDRAFTER_EXTRA_OPTIONS_PER_COPY, "option", "options")
            ))),
            roles: &[CardRole::Economy, CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                extra_draft_options: OVERDRAFTER_EXTRA_OPTIONS_PER_COPY,
                ..PassiveBonuses::DEFAULT
            },
            held_modifier_view: Some(|_game, _player_idx, copy_count| {
                let extra_options = copy_count * OVERDRAFTER_EXTRA_OPTIONS_PER_COPY;
                held_view(
                    "overdrafter", "overdrafter",
                    format!("Overdrafter (+{})", extra_options),
                    format!("Increases your draft size by {} {}", extra_options, plural_word(extra_options, "card", "cards")),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::PermanentMagnet => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "permanent_magnet",
            name: "Permanent Magnet",
            description: CardDescription::Static("Greatly increases your chance to find held cards"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "Adds {{val:+{}%}} {{kw:held}} card draw weight per copy",
                PERMANENT_MAGNET_PERCENT_PER_COPY
            ))),
            roles: &[CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                held_weight_percent: PERMANENT_MAGNET_PERCENT_PER_COPY,
                ..PassiveBonuses::DEFAULT
            },
            held_modifier_view: Some(|_game, _player_idx, copy_count| {
                let pct = copy_count * PERMANENT_MAGNET_PERCENT_PER_COPY;
                held_view(
                    "permanent_magnet", "permanent_magnet",
                    format!("Permanent Magnet (+{}%)", pct),
                    format!("Increases your chance to find held special cards by {}%", pct),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::SpecialRefunder => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "special_refunder",
            name: "Special Refunder",
            description: CardDescription::Static("Adds a chance to return a used consumable card"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "{{val:{}%}} chance to return any played {{kw:consumable}} card, bypassing your {{kw:slot_limit}}. Stacks multiplicatively",
                REFUNDER_CHANCE_PERCENT_PER_COPY
            ))),
            roles: &[CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                // when a special card is used, give it back if the random roll succeeds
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
                held_view(
                    "special_refunder", "special_refunder",
                    format!("Special Refunder ({}%)", pct),
                    format!("{}% chance to return a used special card", pct),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Electromagnet => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "electromagnet",
            name: "Electromagnet",
            description: CardDescription::Static("Magnetises when discarding a special card, temporarily boosting luck"),
            advanced_description: Some(CardDescription::Catalogue(|| {
                let duration = match ELECTROMAGNET_BOOST_DURATION_HANDS {
                    1 => "until the end of this hand".to_string(),
                    2 => "until the end of the next hand".to_string(),
                    n => format!("for {{val:{}}}", format_plural(n, "hand", "hands")),
                };
                format!(
                    "Grants {{val:+{}%}} {{kw:luck}}. Discarding any special card adds {{val:+{}%}} {{kw:luck}} {}. Stacks additively",
                    ELECTROMAGNET_PASSIVE_LUCK_PERCENT,
                    ELECTROMAGNET_DISCARD_LUCK_PERCENT,
                    duration
                )
            })),
            roles: &[CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                luck_percent: ELECTROMAGNET_PASSIVE_LUCK_PERCENT,
                ..PassiveBonuses::DEFAULT
            },
            on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                // when a special is discarded, create a modifier for N hands to boost luck
                if let GameEvent::SpecialDiscarded { player_id, .. } = event {
                    if game.players[owner_idx].id == *player_id {
                        game.special.modifiers.combine_or_add_modifiers(
                            Modifier {
                                effect: ModifierEffect::ElectromagnetBoost {
                                    player_id: *player_id,
                                    bonus_percent: copy_count * ELECTROMAGNET_DISCARD_LUCK_PERCENT,
                                },
                                expiry: ModifierExpiry::OnHandEnd { count: ELECTROMAGNET_BOOST_DURATION_HANDS },
                                source: vec![*player_id],
                            },
                            StackMode::Effect,
                        );
                    }
                }
            }),
            held_modifier_view: Some(|game, player_idx, copy_count| {
                let owner_id = game.players[player_idx].id;
                // sums all existing electromagnetboost modifier boosts to get total boosted pct
                let boost_percent: usize = game
                    .special
                    .active_modifiers()
                    .iter()
                    .filter_map(|m| match m.effect {
                        ModifierEffect::ElectromagnetBoost { player_id, bonus_percent } if player_id == owner_id => {
                            Some(bonus_percent)
                        }
                        _ => None,
                    })
                    .sum();
                let total_pct = copy_count * ELECTROMAGNET_PASSIVE_LUCK_PERCENT + boost_percent;
                let discard_pct = copy_count * ELECTROMAGNET_DISCARD_LUCK_PERCENT;
                // icon changes if boosted
                let icon = if boost_percent > 0 { "electromagnet_active" } else { "electromagnet" };
                held_view(
                    "electromagnet", icon,
                    format!("Electromagnet (+{}%)", total_pct),
                    format!("Magnetises when discarding a special card, temporarily granting +{}% luck", discard_pct),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Recycler => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "recycler",
            name: "Recycler",
            description: CardDescription::Dynamic(|ctx| match ctx.hand_slot() {
                Some((game, player_idx, _)) => format!(
                    "Grants the ability to recycle consumable cards when discarding ({{val:{}}} remaining)",
                    player_recycles_remaining(game, player_idx),
                ),
                None => "Grants the ability to recycle consumable cards when discarding".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let per_copy = format_plural(RECYCLER_USES_PER_COPY, "recycle", "recycles");
                match ctx.hand_slot() {
                    Some((game, player_idx, _)) => format!(
                        "Grants the ability to recycle on discard, swapping a {{kw:consumable}} with a new {{kw:consumable}} of the same rarity. {{val:+{}}} per copy at the start of each hand ({{val:{}}} remaining)",
                        per_copy,
                        player_recycles_remaining(game, player_idx)
                    ),
                    None => format!(
                        "Grants the ability to recycle on discard, swapping a {{kw:consumable}} with a new {{kw:consumable}} of the same rarity. {{val:+{}}} per copy at the start of each hand",
                        per_copy
                    ),
                }
            })),
            roles: &[CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                recycles_per_hand: RECYCLER_USES_PER_COPY,
                ..PassiveBonuses::DEFAULT
            },
            on_event: Some(|event, owner_idx, _copy_count, game, move_events| {
                // when the owner of this card discards a card and has recycles remaining, reroll the card 
                // from all consumable cards in that rarity tier with duplicate protection
                let GameEvent::SpecialDiscarded { player_id, card, card_index, .. } = *event else {
                    return;
                };
                if game.players[owner_idx].id != player_id || !card.is_consumable() {
                    return;
                }
                let player_limit = game.player_special_card_limit(owner_idx);
                if player_recycles_remaining(game, owner_idx) > 0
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
                            GameEvent::SpecialReceived { player_id, card: drawn },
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
            ..DEFAULT_HELD
        },
        SpecialCard::ScavengerArm => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "scavenger_arm",
            name: "Scavenger Arm",
            description: CardDescription::Static("Grants an inferior special card draft when you lose a showdown"),
            advanced_description: Some(CardDescription::Catalogue(|| format!(
                "When losing a {{kw:showdown}}, {{kw:draft}} from {{val:{}}} options at {{val:{}%}} {{kw:luck}}. Additional copies add {{val:+{}}} {} and {{val:+{}%}} {{kw:luck}}",
                SCAVENGER_BASE_OPTIONS,
                (SCAVENGER_BASE_LUCK_MULT * 100.0).round() as usize,
                SCAVENGER_OPTIONS_PER_COPY,
                plural_word(SCAVENGER_OPTIONS_PER_COPY, "option", "options"),
                (SCAVENGER_LUCK_STEP_PER_COPY * 100.0).round() as usize
            ))),
            roles: &[CardRole::Economy, CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            passive: PassiveBonuses {
                loser_draft: Some(LoserDraftBonus {
                    base_options: SCAVENGER_BASE_OPTIONS,
                    extra_options_per_copy: SCAVENGER_OPTIONS_PER_COPY,
                    base_luck_mult: SCAVENGER_BASE_LUCK_MULT,
                    luck_step_per_copy: SCAVENGER_LUCK_STEP_PER_COPY,
                }),
                ..PassiveBonuses::DEFAULT
            },
            held_modifier_view: Some(|game, player_idx, _copy_count| {
                let player_id = game.players[player_idx].id;
                let options = player_scavenger_draft_size(game, player_id);
                let luck_percent = (player_scavenger_draft_luck_multiplier(game, player_id) * 100.0).round() as usize;
                held_view(
                    "scavenger_arm", "scavenger_arm",
                    "Scavenger Arm".to_string(),
                    format!("When losing a showdown, draft from {} special cards at {}% luck", options, luck_percent),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::VendingMachine => CardDef {
            rarity: SpecialCardRarity::Legendary,
            id: "vending_machine",
            name: "Vending Machine",
            description: CardDescription::Dynamic(|ctx| match ctx {
                DescribeContext::Hand { game, player_idx, .. } => {
                    let cost = vending_machine_cost(game);
                    let stock = game.special.vending_stock(game.players[player_idx].id);
                    format!("Pay {{val:{}}} chips to draw a random consumable card ({{val:{}}} stock)", cost, stock)
                }
                DescribeContext::Draft { game } => format!(
                    "Pay {{val:{}}} chips to draw a random consumable card from stock. Restocks each hand",
                    vending_machine_cost(game)
                ),
                DescribeContext::Catalogue => "Pay chips to draw a random consumable card from stock. Restocks each hand".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(VENDING_MACHINE_COST_BLIND_MULT);
                match ctx {
                    DescribeContext::Hand { game, player_idx, .. } => {
                        let cost = vending_machine_cost(game);
                        let stock = game.special.vending_stock(game.players[player_idx].id);
                        format!(
                            "Pay {{val:{}}} chips ({{val:{}x}} {{kw:effective_blind}}) to draw a random {{kw:consumable}} card ({{val:{}}} stock). Gains {{val:+{}}} per copy at hand start",
                            cost, mult, stock, VENDING_MACHINE_RESTOCK_PER_COPY
                        )
                    }
                    DescribeContext::Draft { game } => format!(
                        "Pay {{val:{}}} chips ({{val:{}x}} {{kw:effective_blind}}) to draw a random {{kw:consumable}} card. Starts with {{val:{}}} stock and gains {{val:+{}}} per copy at hand start",
                        vending_machine_cost(game), mult, VENDING_MACHINE_INITIAL_STOCK, VENDING_MACHINE_RESTOCK_PER_COPY
                    ),
                    DescribeContext::Catalogue => format!(
                        "Pay {{val:{}x}} {{kw:effective_blind}} to draw a random {{kw:consumable}} card. Gains {{val:+{}}} stock per copy at hand start",
                        mult, VENDING_MACHINE_RESTOCK_PER_COPY
                    ),
                }
            })),
            roles: &[CardRole::Economy, CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            usable_held: true,
            play_animation: PlayAnimation::Click,
            can_use: can_use_vending_machine,
            on_use: |ctx| {
                // on use, take player chips, reduce stock, and grant a random special card
                let stock = ctx.game.special.vending_stock(ctx.player_id);
                if stock == 0 {
                    return Err(GameError::VendingOutOfStock);
                }
                let cost = vending_machine_cost(ctx.game);
                if !can_afford_held_cost(ctx.game, ctx.player_idx, cost) {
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
                        action: MoveAction::LoseChips { amount: cost, target_slot: Some(ctx.self_idx) },
                        private: false,
                    });
                }
                let drawn = SpecialCard::draw_consumable_special_cards(VENDING_MACHINE_DRAW_COUNT, ctx.player_id, ctx.game);
                ctx.game.deal_drawn_special_cards(ctx.player_idx, drawn, Some(ctx.self_idx), ctx.events);
                Ok(())
            },
            on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                // grant +N stock at the start of a hand
                if let GameEvent::HandStarted = event {
                    if !game.players[owner_idx].folded {
                        let player_id = game.players[owner_idx].id;
                        let current = game.special.vending_stock(player_id);
                        game.special.set_vending_stock(
                            player_id,
                            current.saturating_add(copy_count.saturating_mul(VENDING_MACHINE_RESTOCK_PER_COPY)),
                        );
                    }
                }
            }),
            on_receive_self: Some(|player_idx, game, _move_events| {
                let player_id = game.players[player_idx].id;
                let current = game.special.vending_stock(player_id);
                game.special.set_vending_stock(player_id, current.saturating_add(VENDING_MACHINE_INITIAL_STOCK));
            }),
            on_discard_self: Some(|player_idx, _card_index, _copy_ordinal, game, _move_events| {
                let player_id = game.players[player_idx].id;
                if !game.players[player_idx].special_cards.contains(&SpecialCard::VendingMachine) {
                    game.special.set_vending_stock(player_id, 0);
                }
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::CardDisassembler => CardDef {
            rarity: SpecialCardRarity::Uncommon,
            id: "card_disassembler",
            name: "Card Disassembler",
            description: CardDescription::Dynamic(|ctx| match ctx.game() {
                Some(game) => format!("Discarding a special card grants {{val:+{}}} chips", card_disassembler_payout(game)),
                None => "Discarding a special card grants chips".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(CARD_DISASSEMBLER_BLIND_MULT);
                match ctx.game() {
                    Some(game) => format!(
                        "Discarding a special card grants {{val:+{}}} chips ({{val:{}x}} {{kw:effective_blind}}) per copy",
                        card_disassembler_payout(game), mult
                    ),
                    None => format!(
                        "Discarding a special card grants {{val:{}x}} {{kw:effective_blind}} per copy",
                        mult
                    ),
                }
            })),
            roles: &[CardRole::Economy],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, copy_count, game, move_events| {
                if let GameEvent::SpecialDiscarded { player_id, .. } = *event {
                    if game.players[owner_idx].id == player_id && !game.players[owner_idx].folded {
                        let single = card_disassembler_payout(game);
                        if single > 0 {
                            let base_payout = single.saturating_mul(copy_count as i32);
                            game.grant_chips(owner_idx, base_payout, false, move_events);
                        }
                    }
                }
            }),
            held_modifier_view: Some(|game, _player_idx, copy_count| {
                let chips = card_disassembler_payout(game).saturating_mul(copy_count as i32);
                held_view(
                    "card_disassembler", "card_disassembler",
                    format!("Card Disassembler (+{} chips)", chips),
                    format!("Grants +{} chips when discarding a special card", chips),
                )
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Incubator => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "incubator",
            name: "Incubator",
            description: CardDescription::Dynamic(|ctx| match ctx.hand_slot() {
                Some((game, player_idx, _)) => {
                    let inc = game.special.incubator_bonus(game.players[player_idx].id);
                    if inc.luck_percent > 0 || inc.extra_options > 0 {
                        format!(
                            "Skipping a draft boosts luck and draft options for your next draft ({{val:+{}%}}, {{val:+{}}})",
                            inc.luck_percent, inc.extra_options
                        )
                    } else {
                        "Skipping a draft boosts luck and draft options for your next draft".to_string()
                    }
                }
                None => "Skipping a draft boosts luck and options for your next draft".to_string(),
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let base = format!(
                    "Skipping a {{kw:draft}} adds {{val:+{}%}} {{kw:luck}} and {{val:+{}}} draft {} per copy until you pick a card",
                    INCUBATOR_LUCK_PERCENT_PER_SKIP,
                    INCUBATOR_OPTIONS_PER_SKIP,
                    plural_word(INCUBATOR_OPTIONS_PER_SKIP, "option", "options")
                );
                match ctx.hand_slot() {
                    Some((game, player_idx, _)) => {
                        let inc = game.special.incubator_bonus(game.players[player_idx].id);
                        if inc.luck_percent > 0 || inc.extra_options > 0 {
                            format!("{} (current: {{val:+{}%}}, {{val:+{}}})", base, inc.luck_percent, inc.extra_options)
                        } else {
                            base
                        }
                    }
                    None => base,
                }
            })),
            roles: &[CardRole::Economy, CardRole::Chaos],
            pools: STANDARD_AND_DRAFT,
            on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                if let GameEvent::DraftSkipped { player_id } = *event {
                    if game.players[owner_idx].id == player_id {
                        game.special.add_incubator_bonus(
                            player_id,
                            copy_count.saturating_mul(INCUBATOR_LUCK_PERCENT_PER_SKIP),
                            copy_count.saturating_mul(INCUBATOR_OPTIONS_PER_SKIP),
                        );
                    }
                }
            }),
            held_modifier_view: Some(|game, player_idx, copy_count| {
                let player_id = game.players[player_idx].id;
                let inc = game.special.incubator_bonus(player_id);
                let per_luck = copy_count.saturating_mul(INCUBATOR_LUCK_PERCENT_PER_SKIP);
                let per_opts = copy_count.saturating_mul(INCUBATOR_OPTIONS_PER_SKIP);
                let title = if inc.luck_percent > 0 || inc.extra_options > 0 {
                    format!("Incubator (+{}%, +{})", inc.luck_percent, inc.extra_options)
                } else {
                    "Incubator".to_string()
                };
                let desc = if inc.luck_percent > 0 || inc.extra_options > 0 {
                    format!(
                        "Next draft gets +{}% luck and +{} {} (+{}% and +{} per skipped draft)",
                        inc.luck_percent,
                        inc.extra_options,
                        plural_word(inc.extra_options, "option", "options"),
                        per_luck,
                        per_opts
                    )
                } else {
                    format!(
                        "Skipping a draft adds +{}% luck and +{} {} to your next draft",
                        per_luck,
                        per_opts,
                        plural_word(per_opts, "option", "options")
                    )
                };
                held_view("incubator", "incubator", title, desc)
            }),
            ..DEFAULT_HELD
        },
        SpecialCard::Appraiser => CardDef {
            rarity: SpecialCardRarity::Rare,
            id: "appraiser",
            name: "Appraiser",
            description: CardDescription::Dynamic(|ctx| {
                let mult = format_multiplier(APPRAISER_POT_MULTIPLIER);
                let cost_clause = match ctx.game() {
                    Some(game) => format!("{{val:{}}} chips", appraiser_cost(game)),
                    None => "chips".to_string(),
                };
                match ctx {
                    DescribeContext::Hand { game, player_idx, .. } => format!(
                        "Pay {} into the pot for a {{val:{}x}} pot multiplier ({})",
                        cost_clause, mult, appraiser_hand_status(game, player_idx)
                    ),
                    DescribeContext::Draft { .. } | DescribeContext::Catalogue => format!(
                        "Pay {} into the pot for a {{val:{}x}} pot multiplier. Recharges every {{val:{}}}",
                        cost_clause, mult, format_plural(APPRAISER_RECHARGE_HANDS, "hand", "hands")
                    ),
                }
            }),
            advanced_description: Some(CardDescription::Dynamic(|ctx| {
                let cost_mult = format_multiplier(APPRAISER_COST_BLIND_MULT);
                let pot_mult = format_multiplier(APPRAISER_POT_MULTIPLIER);
                let recharge = format_plural(APPRAISER_RECHARGE_HANDS, "hand", "hands");
                let cost_clause = match ctx.game() {
                    Some(game) => format!("{{val:{}}} chips ({{val:{}x}} {{kw:effective_blind}})", appraiser_cost(game), cost_mult),
                    None => format!("{{val:{}x}} {{kw:effective_blind}}", cost_mult),
                };
                let tail = match ctx {
                    DescribeContext::Hand { game, player_idx, .. } => format!(
                        " ({}). Gains {{val:+{}}} per copy every {{val:{}}} (max {{val:{}}} per copy)",
                        appraiser_hand_status(game, player_idx),
                        APPRAISER_REFILL_PER_COPY,
                        recharge,
                        APPRAISER_CAPACITY_PER_COPY
                    ),
                    DescribeContext::Draft { .. } | DescribeContext::Catalogue => format!(
                        ". Starts with {{val:{}}} {}, gains {{val:+{}}} per copy every {{val:{}}} (max {{val:{}}} per copy)",
                        APPRAISER_INITIAL_USES,
                        plural_word(APPRAISER_INITIAL_USES, "use", "uses"),
                        APPRAISER_REFILL_PER_COPY,
                        recharge,
                        APPRAISER_CAPACITY_PER_COPY
                    ),
                };
                format!("Pay {} into the pot to multiply pot payouts by {{val:{}x}} this hand{}", cost_clause, pot_mult, tail)
            })),
            roles: &[CardRole::Economy],
            stack_mode: StackMode::Effect,
            pools: STANDARD_AND_DRAFT,
            usable_held: true,
            play_animation: PlayAnimation::Click,
            can_use: can_use_appraiser,
            on_use: |mut ctx| {
                let mut state = ctx.game.special.appraiser_state(ctx.player_id);
                if state.uses == 0 {
                    return Err(GameError::AppraiserNoUses);
                }
                let cost = appraiser_cost(ctx.game);
                if !can_afford_held_cost(ctx.game, ctx.player_idx, cost) {
                    return Err(GameError::NotEnoughChips);
                }
                state.uses -= 1;
                ctx.game.special.set_appraiser_state(ctx.player_id, state);
                ctx.game.players[ctx.player_idx].chips -= cost;
                ctx.game.add_pot_bonus(cost);
                if cost > 0 {
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::LoseChips { amount: cost, target_slot: Some(ctx.self_idx) },
                        private: false,
                    });
                    ctx.events.push(MoveEvent {
                        actor_id: Some(ctx.player_id),
                        action: MoveAction::AddPot { amount: cost },
                        private: false,
                    });
                }
                ctx.add_modifier(
                    ModifierEffect::PotMultiplier { multiplier: APPRAISER_POT_MULTIPLIER },
                    ModifierExpiry::OnHandEnd { count: APPRAISER_POT_MULT_DURATION_HANDS },
                );
                Ok(())
            },
            on_event: Some(|event, owner_idx, copy_count, game, _move_events| {
                if let GameEvent::HandStarted = event {
                    if !game.players[owner_idx].folded && game.players[owner_idx].chips > 0 {
                        let player_id = game.players[owner_idx].id;
                        let max_uses = appraiser_max_uses(copy_count);
                        let mut state = game.special.appraiser_state.get(&player_id).copied().unwrap_or(
                            AppraiserState { uses: copy_count.saturating_mul(APPRAISER_INITIAL_USES).min(max_uses), hands_since_recharge: 0 },
                        );
                        state.clamp_to(max_uses);
                        if state.uses < max_uses {
                            state.hands_since_recharge = state.hands_since_recharge.saturating_add(1);
                            if state.hands_since_recharge >= APPRAISER_RECHARGE_HANDS {
                                state.uses = state.uses.saturating_add(copy_count.saturating_mul(APPRAISER_REFILL_PER_COPY));
                                state.hands_since_recharge = 0;
                                state.clamp_to(max_uses);
                            }
                        }
                        game.special.set_appraiser_state(player_id, state);
                    }
                }
            }),
            on_receive_self: Some(|player_idx, game, _move_events| {
                let player_id = game.players[player_idx].id;
                let max_uses = appraiser_max_uses(game.players[player_idx].count_special(SpecialCard::Appraiser));
                let mut state = game.special.appraiser_state(player_id);
                state.uses = state.uses.saturating_add(APPRAISER_INITIAL_USES);
                state.clamp_to(max_uses);
                game.special.set_appraiser_state(player_id, state);
            }),
            on_discard_self: Some(|player_idx, _card_index, _copy_ordinal, game, _move_events| {
                let player_id = game.players[player_idx].id;
                let remaining = game.players[player_idx].count_special(SpecialCard::Appraiser);
                if remaining == 0 {
                    game.special.appraiser_state.remove(&player_id);
                } else if let Some(state) = game.special.appraiser_state.get_mut(&player_id) {
                    state.clamp_to(appraiser_max_uses(remaining));
                }
            }),
            ..DEFAULT_HELD
        },
    }
}
