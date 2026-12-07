/**
 * Contains tests for modules
 */

#[cfg(test)]
mod tests {
    #[cfg(test)]
    mod special_tests {
        use std::collections::HashSet;
        use crate::Action::{Call, Fold, PlaySpecial, Raise};
        use crate::poker::{Card, ExpandedCard, Rank, Suit};
        use crate::special::*;
        use crate::{ConfigPlayer, DeckType, Game, GameConfig, GameError, Round};

        fn started_players_game(player_count: usize) -> Game {
            let mut game = Game::new();
            let players = (0..player_count).map(|id| ConfigPlayer::Human { id }).collect();
            let config = GameConfig {
                players,
                rng_seed: 0,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 3,
                deck_type: DeckType::Standard,
                max_players: player_count,
                round_limit: 30,
                max_bet_multiplier: None,
            };
            game.update_config(config).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();
            game
        }

        fn started_game() -> Game {
            started_players_game(2)
        }

        #[test]
        fn test_card_registry_metadata_and_pools() {
            let mut seen_cards = Vec::new();
            let mut seen_ids = HashSet::new();

            for card in ALL_SPECIAL_CARDS {
                assert!(!seen_cards.contains(&card), "Duplicate variant in ALL_SPECIAL_CARDS: {:?}", card);
                seen_cards.push(card);

                let def = card.def();
                assert!(!def.roles.is_empty(), "{:?} must have at least one CardRole", card);
                assert!(
                    !def.id.is_empty()
                        && def.id.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                        && !def.id.starts_with('_')
                        && !def.id.ends_with('_')
                        && !def.id.contains("__"),
                    "CardDef.id must be valid snake_case for {:?}, got '{}'",
                    card,
                    def.id
                );
                assert_eq!(card.to_string(), def.id, "Display ID mismatch for {:?}", card);
                assert_eq!(
                    serde_json::to_string(&card).unwrap(),
                    format!("\"{}\"", def.id),
                    "Serde ID mismatch for {:?}",
                    card
                );
                assert!(seen_ids.insert(def.id), "Duplicate id in registry: {}", def.id);
                assert_eq!(SpecialCard::from_str(def.id), Some(card), "from_str (snake_case) failed for {}", def.id);
            }

            assert_eq!(SpecialCard::from_str("ReplaceCardSelf"), None);
            assert_eq!(SpecialCard::from_str("replaceCardSelf"), None);
            assert_eq!(SpecialCard::from_str("reveal_opponent_card"), None);
            assert_eq!(serde_json::to_string(&PlayAnimation::Center).unwrap(), "\"center\"");
            assert_eq!(serde_json::to_string(&PlayAnimation::Click).unwrap(), "\"click\"");
            assert_eq!(serde_json::to_string(&PlayAnimation::None).unwrap(), "\"none\"");
            assert_eq!(serde_json::to_string(&crate::poker::HandType::ThreeOfAKind).unwrap(), "\"three_of_a_kind\"");
            assert_eq!(serde_json::to_string(&SpecialCardRarity::Common).unwrap(), "\"common\"");
            assert_eq!(serde_json::to_string(&SpecialCardRarity::Uncommon).unwrap(), "\"uncommon\"");
            assert_eq!(serde_json::to_string(&SpecialCardRarity::Rare).unwrap(), "\"rare\"");
            assert_eq!(serde_json::to_string(&SpecialCardRarity::Legendary).unwrap(), "\"legendary\"");

            assert!(SpecialCard::Special.def().pools.is_empty());
            assert!(SpecialCard::Discard.def().pools.is_empty());
            assert!(SpecialCard::SpecialSpread.in_pool(CardPool::WinnerDraft));
            assert!(!SpecialCard::SpecialSpread.in_pool(CardPool::Standard));
            assert!(SpecialCard::Draw.def().pools.is_empty());
            assert!(SpecialCard::VendingMachine.is_held());
            assert!(SpecialCard::VendingMachine.is_usable_held());
            assert!(!SpecialCard::VendingMachine.in_pool(CardPool::Standard));
            assert!(SpecialCard::VendingMachine.in_pool(CardPool::WinnerDraft));
            for new_consumable in [
                SpecialCard::OmniscientEye,
                SpecialCard::DraftStar,
                SpecialCard::CardMimic,
            ] {
                assert!(new_consumable.is_consumable());
                assert_eq!(new_consumable.rarity(), SpecialCardRarity::Legendary);
                assert!(new_consumable.in_pool(CardPool::Standard));
                assert!(new_consumable.in_pool(CardPool::WinnerDraft));
                assert!(new_consumable.in_pool(CardPool::SpecialBurst));
            }
            assert_eq!(
                SpecialCard::Draw.def().roles,
                vec![CardRole::Chaos, CardRole::Hand, CardRole::Board]
            );

            for card in ALL_SPECIAL_CARDS {
                assert!(
                    card.base_weight() > 0.0,
                    "{:?} must have positive base_weight",
                    card
                );
            }

            for draw_card in [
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
            ] {
                assert!(draw_card.has_role(CardRole::Board), "{:?} should have Board role", draw_card);
                assert!(draw_card.has_role(CardRole::Hand), "{:?} should have Hand role", draw_card);
                assert!(draw_card.in_pool(CardPool::Standard));
                assert!(draw_card.in_pool(CardPool::WinnerDraft));
                assert!(!draw_card.in_pool(CardPool::SpecialBurst));
                assert!(draw_card.base_weight() < 1.0);
            }

            let held_cards: Vec<SpecialCard> = ALL_SPECIAL_CARDS
                .into_iter()
                .filter(|c| c.is_held())
                .collect();
            assert!(!held_cards.is_empty(), "Registry should contain Held special cards");
            for held_card in held_cards {
                assert!(!held_card.in_pool(CardPool::Standard), "{:?} must not be in Standard pool", held_card);
                assert!(held_card.in_pool(CardPool::WinnerDraft), "{:?} must be in WinnerDraft pool", held_card);
                assert!(
                    held_card.base_weight() > 0.0,
                    "{:?} should have positive base_weight",
                    held_card
                );
                assert!(!held_card.in_pool(CardPool::SpecialBurst), "{:?} must not be in SpecialBurst pool", held_card);
            }

            let mut common_count = 0usize;
            let mut uncommon_count = 0usize;
            let mut rare_count = 0usize;
            let mut legendary_count = 0usize;
            for card in ALL_SPECIAL_CARDS {
                match card.rarity() {
                    SpecialCardRarity::Common => common_count += 1,
                    SpecialCardRarity::Uncommon => uncommon_count += 1,
                    SpecialCardRarity::Rare => rare_count += 1,
                    SpecialCardRarity::Legendary => legendary_count += 1,
                }
            }
            assert!(common_count > 0 && uncommon_count > 0 && rare_count > 0 && legendary_count > 0);
        }

        #[test]
        fn test_draw_rule_applies_to_any_player_hole_draw_and_stacks() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].special_cards.push(SpecialCard::DrawHeart);
            game.players[p1_idx].special_cards.push(SpecialCard::DrawHeart);
            game.players[p1_idx].special_cards.push(SpecialCard::ReplaceCardSelf);
            game.players[p0_idx].special_cards.push(SpecialCard::ReplaceCardSelf);

            // Push non-hearts on top of the deck so unconstrained pops would draw Spades/Clubs
            game.deck.push(ExpandedCard::get_card("3", "c"));
            game.deck.push(ExpandedCard::get_card("2", "s"));

            // p0 plays DrawHeart, ends turn; p1 also plays DrawHeart -> merges into count: 2
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DrawHeart,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            game.player_move(p0_id, Call).unwrap();

            game.player_move(
                p1_id,
                PlaySpecial {
                    card: SpecialCard::DrawHeart,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.special.active_modifiers().len(), 1);

            // p1 replaces their own card -> skips non-Heart top card and consumes 1 draw charge
            game.player_move(
                p1_id,
                PlaySpecial {
                    card: SpecialCard::ReplaceCardSelf,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.players[p1_idx].cards[0].card().suit, Suit::Hearts);
            assert_eq!(
                game.special.active_modifiers().len(),
                1,
                "Second ForceDraw charge should remain active after first draw"
            );

            // p1 raises so action returns to p0 in Preflop without dealing Flop community cards
            let _ = game.player_move(p1_id, crate::Action::Raise { amount: 20 }).unwrap();
            assert_eq!(game.get_current_turn_player_id(), p0_id);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::ReplaceCardSelf,
                    target_id: Some(p0_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.players[p0_idx].cards[0].card().suit, Suit::Hearts);
            assert!(
                game.special.active_modifiers().is_empty(),
                "Merged ForceDraw modifier should expire after second draw"
            );
        }

        #[test]
        fn test_draw_rule_last_card_rules_work_on_preflop_hole_draws() {
            let mut game = started_game();
            assert!(game.community.is_empty());

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            // Set deterministic hole cards: index 0 = 5 of Diamonds, last = 9 of Clubs
            game.players[p0_idx].cards = vec![
                ExpandedCard::get_card("5", "d"),
                ExpandedCard::get_card("9", "c"),
            ];
            game.players[p0_idx].card_visibility = vec![vec![], vec![]];
            game.players[p0_idx].special_cards.push(SpecialCard::DrawSameSuitAsLast);
            game.players[p0_idx].special_cards.push(SpecialCard::DrawCardSelf);
            game.players[p0_idx].special_cards.push(SpecialCard::DrawHigherThanLast);
            game.players[p0_idx].special_cards.push(SpecialCard::ReplaceCardSelf);

            // Top of deck is 2 of Hearts (neither Clubs nor >= Queen)
            game.deck.push(ExpandedCard::get_card("q", "s"));
            game.deck.push(ExpandedCard::get_card("2", "h"));

            // Preflop DrawSameSuitAsLast + DrawCardSelf uses player's last hole card (Clubs)
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DrawSameSuitAsLast,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DrawCardSelf,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.players[p0_idx].cards.last().unwrap().card().suit, Suit::Clubs);

            // Set index 0 to King of Spades; DrawHigherThanLast + ReplaceCardSelf(0) must draw >= King
            game.players[p0_idx].cards[0] = ExpandedCard::get_card("k", "s");
            game.deck.push(ExpandedCard::get_card("4", "d"));
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DrawHigherThanLast,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::ReplaceCardSelf,
                    target_id: Some(p0_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(game.players[p0_idx].cards[0].card().rank >= Rank::King);
        }

        #[test]
        fn test_discard_blocks_community_draws_but_not_hole_draws() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            game.players[p0_idx].special_cards.push(SpecialCard::Discard);
            game.players[p0_idx].special_cards.push(SpecialCard::ReplaceCardSelf);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::Discard,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            // ReplaceCardSelf must still draw a real card even while Discard is active
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::ReplaceCardSelf,
                    target_id: Some(p0_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_ne!(game.players[p0_idx].cards[0], ExpandedCard::Unmarked);

            // Community deal must still be blocked by Discard
            let mut events = Vec::new();
            game.deal_community_cards(1, None, &mut events);
            assert_eq!(game.community.last(), Some(&ExpandedCard::Unmarked));
        }

        #[test]
        fn test_pot_mult_stacks_by_effect_not_duration() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            game.players[p0_idx].special_cards.push(SpecialCard::PotMult);
            game.players[p0_idx].special_cards.push(SpecialCard::PotMult);

            for _ in 0..2 {
                game.player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::PotMult,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            }

            assert_eq!(game.special.active_modifiers().len(), 1);
            assert!((game.special.pot_multiplier() - 2.25).abs() < 1e-6);

            let mut events = Vec::new();
            game.end_hand(&mut events);
            assert!(game.special.active_modifiers().is_empty());
            assert!((game.special.pot_multiplier() - 1.0).abs() < 1e-6);
        }

        #[test]
        fn test_hand_swap_swaps_card_visibility_and_remaps_reveals() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            // Give p0 a 3-card royal/trips hand (with a public 3rd card) that beats p1's 2-card hand
            let p0_cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("a", "d"),
            ];
            let p1_cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            game.players[p0_idx].cards = p0_cards.clone();
            game.players[p0_idx].card_visibility = vec![vec![], vec![], vec![p0_id, p1_id]];
            game.players[p1_idx].cards = p1_cards.clone();
            game.players[p1_idx].card_visibility = vec![vec![], vec![]];

            // p0 reveals p1's slot 0 first, then plays HandSwap targeting p1
            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
            game.players[p0_idx].special_cards.push(SpecialCard::HandSwap);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            let swap_events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::HandSwap,
                        target_id: Some(p1_id),
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            assert!(swap_events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && !e.private
                    && matches!(e.action, crate::MoveAction::SwapHands { target_id } if target_id == p1_id)
            }));
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::SwapHands { target_id: p1_id }).unwrap(),
                serde_json::json!({ "type": "swapHands", "targetId": p1_id })
            );

            assert_eq!(game.players[p0_idx].cards, p1_cards);
            assert_eq!(game.players[p1_idx].cards, p0_cards);
            assert_eq!(game.players[p0_idx].card_visibility.len(), 2);
            assert_eq!(game.players[p1_idx].card_visibility.len(), 3);
            assert!(game.players[p1_idx].card_visibility[2].contains(&p0_id));
            assert!(!game.players[p0_idx].card_visibility[0].contains(&p0_id));
            assert!(
                !game
                    .special
                    .active_modifiers()
                    .iter()
                    .any(|m| matches!(m.effect, ModifierEffect::RevealCard { target_id, viewer_id, .. } if target_id == viewer_id)),
                "Self-reveal modifier should be pruned after HandSwap"
            );

            // Subsequent reveal on p1's new 3rd slot (already public to p0) fails cleanly;
            // revealing unrevealed slot 1 succeeds without panic
            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
            let res_already_visible = game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(2),
                    slot_index: None,
                },
            );
            assert_eq!(res_already_visible.unwrap_err(), GameError::CardAlreadyVisible);
            let res_hidden_slot = game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(1),
                    slot_index: None,
                },
            );
            assert!(res_hidden_slot.is_ok());
        }

        #[test]
        fn test_hand_swap_failure_consumes_card_emits_action_and_private_failure_event() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            let p0_cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            let p1_cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "h"),
            ];
            game.players[p0_idx].cards = p0_cards.clone();
            game.players[p1_idx].cards = p1_cards.clone();
            game.players[p0_idx].special_cards.push(SpecialCard::HandSwap);

            let events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::HandSwap,
                        target_id: Some(p1_id),
                        card_index: None,
                        slot_index: None,
                    },
                )
                .expect("Failed HandSwap should return Ok events so client syncs and animates");

            assert_eq!(game.players[p0_idx].cards, p0_cards);
            assert_eq!(game.players[p1_idx].cards, p1_cards);
            assert!(!game.players[p0_idx].special_cards.contains(&SpecialCard::HandSwap));

            let action_idx = events
                .iter()
                .position(|e| {
                    e.actor_id == Some(p0_id)
                        && !e.private
                        && matches!(
                            e.action,
                            crate::MoveAction::Action {
                                action: PlaySpecial {
                                    card: SpecialCard::HandSwap,
                                    target_id: Some(t),
                                    ..
                                },
                                ..
                            } if t == p1_id
                        )
                })
                .expect("Expected public PlaySpecial { HandSwap } action event");
            let fail_idx = events
                .iter()
                .position(|e| {
                    e.actor_id == Some(p0_id)
                        && e.private
                        && matches!(e.action, crate::MoveAction::HandSwapFailed)
                })
                .expect("Expected private HandSwapFailed event");
            assert!(action_idx < fail_idx, "PlaySpecial action event must precede HandSwapFailed");

            assert_eq!(
                serde_json::to_value(&crate::MoveAction::HandSwapFailed).unwrap(),
                serde_json::json!({ "type": "handSwapFailed" })
            );
        }

        #[test]
        fn test_withdraw_bet_refunds_exact_multi_street_bets_and_clears_pot_players() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            let initial_total_chips: i32 = game.players.iter().map(|p| p.chips + p.total_bet).sum();

            // Preflop: p0 raises 100 (total bet 120), p1 calls 100 (total bet 120) -> moves to Flop
            game.player_move(p0_id, crate::Action::Raise { amount: 100 }).unwrap();
            game.player_move(p1_id, Call).unwrap();

            // Flop: first actor raises 50, other calls -> moves to Turn
            let flop_first = game.get_current_turn_player_id();
            let flop_second = if flop_first == p0_id { p1_id } else { p0_id };
            game.player_move(flop_first, crate::Action::Raise { amount: 50 }).unwrap();
            game.player_move(flop_second, Call).unwrap();

            // Turn: current actor bets 30, next actor plays WithdrawBet (after investing 170 total)
            let turn_first = game.get_current_turn_player_id();
            let turn_second = if turn_first == p0_id { p1_id } else { p0_id };
            game.player_move(turn_first, crate::Action::Raise { amount: 30 }).unwrap();

            let withdrawer_idx = game.get_player_index(turn_second).unwrap();
            let chips_before = game.players[withdrawer_idx].chips;
            let tracked_before = game.special.hand_bets.get(&turn_second).copied().unwrap_or(0);
            assert_eq!(tracked_before, 170);

            game.players[withdrawer_idx].special_cards.push(SpecialCard::WithdrawBet);
            game.player_move(
                turn_second,
                PlaySpecial {
                    card: SpecialCard::WithdrawBet,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            assert_eq!(game.players[withdrawer_idx].chips, chips_before + 170);
            assert!(game.players[withdrawer_idx].folded);
            assert!(game.players[withdrawer_idx].acted);
            assert!(game.players[withdrawer_idx].turn_ended);
            assert!(
                game.pots.iter().all(|pot| !pot.players.contains(&turn_second)),
                "Withdrawn player must have zero entries remaining in any pot"
            );

            // Advance/complete hand check: total chips across players + pots + round_pool remain conserved
            let remaining_pool = game.pots.iter().map(|p| p.amount).sum::<i32>() + game.round_pool;
            let current_player_chips: i32 = game.players.iter().map(|p| p.chips).sum();
            assert_eq!(current_player_chips + remaining_pool, initial_total_chips);
        }

        #[test]
        fn test_replace_card_self_clears_existing_reveal() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
            game.players[p1_idx].special_cards.push(SpecialCard::ReplaceCardSelf);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(game.players[p1_idx].card_visibility[0].contains(&p0_id));

            game.player_move(p0_id, Call).unwrap();
            game.player_move(
                p1_id,
                PlaySpecial {
                    card: SpecialCard::ReplaceCardSelf,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();

            assert!(game.players[p1_idx].card_visibility[0].is_empty());
            assert!(game.special.active_modifiers().is_empty());
        }

        #[test]
        fn test_give_special_card_zero_count_emits_no_event() {
            let mut game = started_game();
            let p0_id = game.players[0].id;
            let mut events = Vec::new();

            let res = give_special_card(SpecialCard::ChipBoost, 0, true, p0_id, &mut game, &mut events);
            assert!(res.is_ok());
            assert!(events.is_empty());
        }

        #[test]
        fn test_reveal_opponent_card_rejects_already_visible_card() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.players[p1_idx].card_visibility[0], vec![p0_id]);

            let dup = game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            );
            assert_eq!(dup.unwrap_err(), GameError::CardAlreadyVisible);
            assert_eq!(game.players[p0_idx].special_cards, vec![SpecialCard::RevealCard]);

            // Different target slot on the same opponent stacks separately
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(1),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.special.active_modifiers().len(), 2);
            assert_eq!(game.players[p1_idx].card_visibility[1], vec![p0_id]);

            assert_eq!(
                serde_json::to_value(&crate::MoveAction::RevealCard {
                    target_id: 1,
                    card_index: 0,
                    public_card: None,
                })
                .unwrap(),
                serde_json::json!({
                    "type": "revealCard",
                    "targetId": 1,
                    "cardIndex": 0,
                })
            );
            assert_eq!(
                serde_json::to_value(&crate::Action::DiscardSpecial { card_index: 2 }).unwrap(),
                serde_json::json!({
                    "type": "discardSpecial",
                    "cardIndex": 2,
                })
            );
        }

        #[test]
        fn test_rank_boost_increments_and_wraps_ace_to_two() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            game.players[p0_idx].cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("9", "h"),
                ExpandedCard::Unmarked,
                ExpandedCard::PlayingCard(Card {
                    rank: Rank::None,
                    suit: Suit::Suitless,
                }),
                ExpandedCard::get_joker(),
            ];
            game.players[p0_idx].card_visibility = vec![vec![], vec![], vec![], vec![], vec![]];
            for _ in 0..5 {
                game.players[p0_idx].special_cards.push(SpecialCard::RankBoost);
            }

            let rb_hole_events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::RankBoost,
                        target_id: Some(p0_id),
                        card_index: Some(1),
                        slot_index: None,
                    },
                )
                .unwrap();
            assert_eq!(game.players[p0_idx].cards[1].card().rank, Rank::Ten);
            assert_eq!(game.players[p0_idx].cards[1].card().suit, Suit::Hearts);
            assert!(rb_hole_events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && !e.private
                    && matches!(e.action, crate::MoveAction::ReplaceHole { index: 1, .. })
            }));

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RankBoost,
                    target_id: Some(p0_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.players[p0_idx].cards[0].card().rank, Rank::Two);
            assert_eq!(game.players[p0_idx].cards[0].card().suit, Suit::Spades);

            // Unmarked rankless card converts to a suitless Ace
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RankBoost,
                    target_id: Some(p0_id),
                    card_index: Some(2),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(matches!(game.players[p0_idx].cards[2], ExpandedCard::PlayingCard(_)));
            assert_eq!(game.players[p0_idx].cards[2].card().rank, Rank::Ace);
            assert_eq!(game.players[p0_idx].cards[2].card().suit, Suit::Suitless);

            // PlayingCard with Rank::None converts to an Ace while preserving suitless
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RankBoost,
                    target_id: Some(p0_id),
                    card_index: Some(3),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(matches!(game.players[p0_idx].cards[3], ExpandedCard::PlayingCard(_)));
            assert_eq!(game.players[p0_idx].cards[3].card().rank, Rank::Ace);
            assert_eq!(game.players[p0_idx].cards[3].card().suit, Suit::Suitless);

            let err = game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RankBoost,
                    target_id: Some(p0_id),
                    card_index: Some(4),
                    slot_index: None,
                },
            );
            assert_eq!(err.unwrap_err(), GameError::InvalidAction);
            assert_eq!(game.players[p0_idx].special_cards, vec![SpecialCard::RankBoost]);

            // RankBoost also boosts community cards (regular and rankless)
            game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::Unmarked,
            ];
            game.players[p0_idx].special_cards.push(SpecialCard::RankBoost);
            let rb_comm_events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::RankBoost,
                        target_id: None,
                        card_index: Some(0),
                        slot_index: None,
                    },
                )
                .unwrap();
            assert_eq!(game.community[0].card().rank, Rank::Ace);
            assert_eq!(game.community[0].card().suit, Suit::Diamonds);
            assert!(rb_comm_events.iter().any(|e| {
                e.actor_id.is_none()
                    && !e.private
                    && matches!(e.action, crate::MoveAction::ReplaceCommunity { index: 0, .. })
            }));

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RankBoost,
                    target_id: None,
                    card_index: Some(1),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(matches!(game.community[1], ExpandedCard::PlayingCard(_)));
            assert_eq!(game.community[1].card().rank, Rank::Ace);
            assert_eq!(game.community[1].card().suit, Suit::Suitless);
        }

        #[test]
        fn test_suit_match_matches_other_hole_card_suit() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            game.players[p0_idx].cards = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("a", "h"),
            ];
            game.players[p0_idx].card_visibility = vec![vec![], vec![], vec![]];
            game.players[p0_idx].special_cards.push(SpecialCard::SuitMatch);

            let sm_events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::SuitMatch,
                        target_id: Some(p0_id),
                        card_index: Some(0),
                        slot_index: None,
                    },
                )
                .unwrap();
            assert_eq!(game.players[p0_idx].cards[0].card().rank, Rank::Two);
            assert_eq!(game.players[p0_idx].cards[0].card().suit, Suit::Hearts);
            assert!(sm_events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && !e.private
                    && matches!(e.action, crate::MoveAction::ReplaceHole { index: 0, .. })
            }));

            // Rejects when no other suited PlayingCard exists in hand
            game.players[p0_idx].cards = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_joker(),
            ];
            game.players[p0_idx].special_cards.push(SpecialCard::SuitMatch);
            let err = game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::SuitMatch,
                    target_id: Some(p0_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            );
            assert_eq!(err.unwrap_err(), GameError::InvalidAction);
            assert_eq!(game.players[p0_idx].special_cards, vec![SpecialCard::SuitMatch]);
        }

        #[test]
        fn test_redraw_hand_replaces_all_cards_clears_reveals_and_uses_draw_rules() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.players[p1_idx].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("3", "d"),
            ];
            game.players[p1_idx].card_visibility = vec![vec![], vec![]];
            let initial_p1_cards = game.players[p1_idx].cards.clone();

            game.players[p0_idx].special_cards.push(SpecialCard::RevealCard);
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(game.players[p1_idx].card_visibility[0].contains(&p0_id));

            game.player_move(p0_id, Call).unwrap();

            // Place non-Hearts on top of deck so DrawHeart must skip them on index 0
            game.deck.push(ExpandedCard::get_card("4", "c"));
            game.deck.push(ExpandedCard::get_card("5", "s"));
            game.players[p1_idx].special_cards.push(SpecialCard::DrawHeart);
            game.players[p1_idx].special_cards.push(SpecialCard::RedrawHand);

            game.player_move(
                p1_id,
                PlaySpecial {
                    card: SpecialCard::DrawHeart,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            game.player_move(
                p1_id,
                PlaySpecial {
                    card: SpecialCard::RedrawHand,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            assert_eq!(game.players[p1_idx].cards.len(), 2);
            assert_eq!(game.players[p1_idx].cards[0].card().suit, Suit::Hearts);
            assert_ne!(game.players[p1_idx].cards, initial_p1_cards);
            assert!(game.players[p1_idx].card_visibility.iter().all(|v| v.is_empty()));
            assert!(game.special.active_modifiers().is_empty());
        }

        #[test]
        fn test_loss_insurance_stacks_multiplicatively_and_pays_on_fold_and_showdown() {
            // 1. Fold refund with multiplicative stacking: 40% + 40% -> 64%
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].special_cards.push(SpecialCard::LossInsurance);
            game.players[p0_idx].special_cards.push(SpecialCard::LossInsurance);
            for _ in 0..2 {
                game.player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::LossInsurance,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            }
            assert_eq!(game.special.active_modifiers().len(), 1);
            match game.special.active_modifiers()[0].effect {
                ModifierEffect::LossInsurance { rebate_rate, .. } => {
                    assert!((rebate_rate - 0.64).abs() < 1e-6);
                }
                other => panic!("Expected LossInsurance modifier, got {:?}", other),
            }

            game.player_move(p0_id, Raise { amount: 100 }).unwrap();
            game.player_move(p1_id, Raise { amount: 50 }).unwrap();

            let risked = game.players[p0_idx].total_bet;
            let chips_before_fold = game.players[p0_idx].chips;
            game.player_move(p0_id, Fold).unwrap();
            let expected_fold_refund = ((risked as f64) * 0.64).round() as i32;
            assert_eq!(game.players[p0_idx].chips, chips_before_fold + expected_fold_refund);

            // 2. Showdown loss refund (40%)
            let mut showdown_game = started_game();
            let s0_id = showdown_game.get_current_turn_player_id();
            let s0_idx = showdown_game.get_player_index(s0_id).unwrap();
            let s1_idx = 1 - s0_idx;
            let s1_id = showdown_game.players[s1_idx].id;

            showdown_game.players[s0_idx].special_cards.push(SpecialCard::LossInsurance);
            showdown_game.player_move(
                s0_id,
                PlaySpecial {
                    card: SpecialCard::LossInsurance,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            showdown_game.player_move(s0_id, Raise { amount: 100 }).unwrap();
            showdown_game.player_move(s1_id, Call).unwrap();

            while matches!(showdown_game.round, Round::Flop | Round::Turn) {
                let turn_id = showdown_game.get_current_turn_player_id();
                showdown_game.player_move(turn_id, Call).unwrap();
            }
            assert_eq!(showdown_game.round, Round::River);

            showdown_game.players[s0_idx].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            showdown_game.players[s1_idx].cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "h"),
            ];
            showdown_game.community = vec![
                ExpandedCard::get_card("a", "d"),
                ExpandedCard::get_card("a", "c"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("q", "h"),
                ExpandedCard::get_card("9", "s"),
            ];

            let s0_risked = showdown_game.special.hand_bets[&s0_id];
            let s0_chips_before = showdown_game.players[s0_idx].chips;
            while showdown_game.round == Round::River {
                let turn_id = showdown_game.get_current_turn_player_id();
                showdown_game.player_move(turn_id, Call).unwrap();
            }
            if showdown_game.round == Round::WinnerDraft {
                let _ = showdown_game.timeout_winner_draft();
            }
            assert_eq!(showdown_game.round, Round::Showdown);
            assert_eq!(
                showdown_game.players[s0_idx].chips,
                s0_chips_before + ((s0_risked as f64) * 0.40).round() as i32
            );

            // 3. WithdrawBet must not double-dip with LossInsurance
            let mut wb_game = started_game();
            let w0_id = wb_game.get_current_turn_player_id();
            let w0_idx = wb_game.get_player_index(w0_id).unwrap();
            let w1_idx = 1 - w0_idx;
            let w1_id = wb_game.players[w1_idx].id;

            wb_game.players[w0_idx].special_cards.push(SpecialCard::LossInsurance);
            wb_game.players[w0_idx].special_cards.push(SpecialCard::WithdrawBet);
            wb_game.player_move(
                w0_id,
                PlaySpecial {
                    card: SpecialCard::LossInsurance,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            wb_game.player_move(w0_id, Raise { amount: 100 }).unwrap();
            wb_game.player_move(w1_id, Raise { amount: 50 }).unwrap();

            let risked_before_wb = wb_game.special.hand_bets[&w0_id];
            let chips_before_wb = wb_game.players[w0_idx].chips;
            wb_game.player_move(
                w0_id,
                PlaySpecial {
                    card: SpecialCard::WithdrawBet,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(wb_game.players[w0_idx].chips, chips_before_wb + risked_before_wb);
        }

        #[test]
        fn test_bet_rebate_tracks_blinds_and_bets_separately_and_pays_after_three_hands() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            // Hand 1: activate BetRebate #1, raise 100 uncalled, then p1 folds.
            // Uncalled raise must NOT count; only chips matching p1's blind count.
            let p0_before_h1 = game.players[p0_idx].round_bet;
            let p1_before_h1 = game.players[p1_idx].round_bet;
            game.players[p0_idx].special_cards.push(SpecialCard::BetRebate);
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::BetRebate,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            game.player_move(p0_id, Raise { amount: 100 }).unwrap();
            let h1_expected_called = (game.players[p0_idx].round_bet.min(game.players[p1_idx].round_bet)
                - p0_before_h1.min(p1_before_h1))
            .max(0);
            let h1_called_tracked = match game.special.active_modifiers()[0].effect {
                ModifierEffect::BetRebate { accumulated_bet, .. } => accumulated_bet,
                _ => panic!("Expected BetRebate"),
            };
            assert_eq!(h1_called_tracked, h1_expected_called);
            assert!(h1_called_tracked < 100, "Uncalled raise must not accumulate in BetRebate");
            game.player_move(p1_id, Fold).unwrap();
            let mut events = Vec::new();
            game.end_hand(&mut events);

            // Hand 2: opponent-matched blind counts toward #1; activate independent BetRebate #2
            game.start_new_hand(&mut events);
            let h2_blind_total = match game.special.active_modifiers()[0].effect {
                ModifierEffect::BetRebate { accumulated_bet, .. } => accumulated_bet,
                _ => panic!("Expected BetRebate"),
            };
            assert!(h2_blind_total > h1_called_tracked);

            if game.get_current_turn_player_id() != p0_id {
                game.player_move(p1_id, Call).unwrap();
            }
            game.players[p0_idx].special_cards.push(SpecialCard::BetRebate);
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::BetRebate,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(
                game.special.active_modifiers().len(),
                2,
                "BetRebate uses StackMode::Separate so both trackers run independently"
            );

            let acc1_before_raise = match game.special.active_modifiers()[0].effect {
                ModifierEffect::BetRebate { accumulated_bet, .. } => accumulated_bet,
                _ => panic!("Expected BetRebate"),
            };
            let called_before_raise = game.players[p0_idx].round_bet.min(game.players[p1_idx].round_bet);

            // Raise 50 (only any unmatched opponent blind portion counts before p1 calls)
            game.player_move(p0_id, Raise { amount: 50 }).unwrap();
            let called_after_raise = game.players[p0_idx].round_bet.min(game.players[p1_idx].round_bet);
            let immediate_called = (called_after_raise - called_before_raise).max(0);
            assert!(immediate_called < 50);

            let acc_after_raise: Vec<i32> = game
                .special
                .active_modifiers()
                .iter()
                .filter_map(|m| match m.effect {
                    ModifierEffect::BetRebate { accumulated_bet, .. } => Some(accumulated_bet),
                    _ => None,
                })
                .collect();
            assert_eq!(acc_after_raise, vec![acc1_before_raise + immediate_called, immediate_called]);

            // Partial all-in call by p1 (25 chips): only those 25 called chips are added to both trackers
            game.players[p1_idx].chips = 25;
            game.player_move(p1_id, Call).unwrap();
            let acc_h2_end: Vec<i32> = game
                .special
                .active_modifiers()
                .iter()
                .filter_map(|m| match m.effect {
                    ModifierEffect::BetRebate { accumulated_bet, .. } => Some(accumulated_bet),
                    _ => None,
                })
                .collect();
            assert_eq!(acc_h2_end, vec![acc_after_raise[0] + 25, acc_after_raise[1] + 25]);
            game.end_hand(&mut events);

            // Hand 3: restore p1 chips so Hand 3 deals blinds; WithdrawBet reverts only Hand 3's credited blind
            game.players[p1_idx].chips = 1000;
            game.start_new_hand(&mut events);
            let acc_h3_with_blind: Vec<i32> = game
                .special
                .active_modifiers()
                .iter()
                .filter_map(|m| match m.effect {
                    ModifierEffect::BetRebate { accumulated_bet, .. } => Some(accumulated_bet),
                    _ => None,
                })
                .collect();
            assert!(acc_h3_with_blind[0] > acc_h2_end[0] && acc_h3_with_blind[1] > acc_h2_end[1]);

            let withdrawn = crate::special::withdraw_bet(p0_id, p0_idx, &mut game, &mut events);
            assert!(withdrawn > 0);
            let acc_after_withdraw: Vec<i32> = game
                .special
                .active_modifiers()
                .iter()
                .filter_map(|m| match m.effect {
                    ModifierEffect::BetRebate { accumulated_bet, .. } => Some(accumulated_bet),
                    _ => None,
                })
                .collect();
            assert_eq!(acc_after_withdraw, acc_h2_end);

            let chips_before_h3_end = game.players[p0_idx].chips;
            game.end_hand(&mut events);
            assert_eq!(game.players[p0_idx].chips, chips_before_h3_end);
            assert_eq!(game.special.active_modifiers().len(), 2);

            // Hand 4 start: restore p1 chips and BetRebate #1 expires & pays out at hand start
            let expected_r1 = ((acc_h2_end[0] as f64) * 0.20).round() as i32;
            game.players[p1_idx].chips = 1000;
            let chips_before_h4 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_before_h4 + expected_r1
            );
            assert_eq!(game.special.active_modifiers().len(), 1);

            let acc_h4_final = match game.special.active_modifiers()[0].effect {
                ModifierEffect::BetRebate { accumulated_bet, .. } => accumulated_bet,
                _ => panic!("Expected BetRebate"),
            };
            assert!(acc_h4_final > acc_h2_end[1]);
            game.end_hand(&mut events);

            // Hand 5 start: restore p1 chips so BetRebate #2 expires & pays out at hand start
            let expected_r2 = ((acc_h4_final as f64) * 0.20).round() as i32;
            game.players[p1_idx].chips = 1000;
            let chips_before_h5 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_before_h5 + expected_r2
            );
            assert!(game.special.active_modifiers().is_empty());
        }

        #[test]
        fn test_chip_stipend_scales_with_ante_and_stacks_separately() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            game.players[p0_idx].special_cards.push(SpecialCard::ChipStipend);
            game.players[p0_idx].special_cards.push(SpecialCard::ChipStipend);

            for _ in 0..2 {
                game.player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::ChipStipend,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            }
            assert_eq!(
                game.special.active_modifiers().len(),
                2,
                "ChipStipend uses StackMode::Separate so both modifiers run concurrently"
            );

            let mut events = Vec::new();
            game.end_hand(&mut events);
            let chips_before_h2 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_before_h2 + 40
            );

            let turn_id = game.get_current_turn_player_id();
            let turn_idx = game.get_player_index(turn_id).unwrap();
            game.players[turn_idx].special_cards.push(SpecialCard::AnteUp);
            game.player_move(
                turn_id,
                PlaySpecial {
                    card: SpecialCard::AnteUp,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            let expected_stipend = 2 * (game.ctx.blind_size as f64 * crate::special::ante_multiplier_for_uses(1)).round() as i32;
            for hand in 2..=4 {
                game.end_hand(&mut events);
                let chips_before = game.players[p0_idx].chips;
                game.start_new_hand(&mut events);
                assert_eq!(
                    game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                    chips_before + expected_stipend,
                    "Hand {hand} start should pay 2x ante-scaled blind ({expected_stipend})"
                );
            }

            assert!(
                !game
                    .special
                    .active_modifiers()
                    .iter()
                    .any(|m| matches!(m.effect, ModifierEffect::ChipStipend { .. })),
                "All ChipStipend modifiers should expire after 4 start-of-hand payouts"
            );

            // Stipends expired after 4 payouts; next hand start pays nothing
            game.end_hand(&mut events);
            let chips_before_h5 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_before_h5
            );
        }

        #[test]
        fn test_draw_secret_card_deals_revealed_hole_cards_and_community_card() {
            let mut game = Game::new();
            let config = GameConfig {
                players: vec![
                    ConfigPlayer::Human { id: 0 },
                    ConfigPlayer::Human { id: 1 },
                    ConfigPlayer::Human { id: 2 },
                ],
                rng_seed: 0,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 3,
                deck_type: DeckType::Standard,
                max_players: 3,
                round_limit: 30,
                max_bet_multiplier: None,
            };
            game.update_config(config).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            let caster_id = game.get_current_turn_player_id();
            let caster_idx = game.get_player_index(caster_id).unwrap();
            let active_opp_idx = (caster_idx + 1) % 3;
            let folded_opp_idx = (caster_idx + 2) % 3;
            game.players[folded_opp_idx].folded = true;

            game.players[caster_idx].special_cards.push(SpecialCard::Draw);
            assert!(game.community.is_empty());

            game.player_move(
                caster_id,
                PlaySpecial {
                    card: SpecialCard::Draw,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            assert_eq!(game.players[caster_idx].cards.len(), 5);
            assert_eq!(game.players[caster_idx].card_visibility[2], vec![0, 1, 2]);
            assert_eq!(game.players[caster_idx].card_visibility[3], vec![0, 1, 2]);
            assert_eq!(game.players[caster_idx].card_visibility[4], vec![0, 1, 2]);
            assert_eq!(game.players[active_opp_idx].cards.len(), 3);
            assert_eq!(game.players[active_opp_idx].card_visibility[2], vec![0, 1, 2]);
            assert_eq!(game.players[folded_opp_idx].cards.len(), 2);
            assert_eq!(game.community.len(), 1);
        }

        #[test]
        fn test_chip_creating_specials_emit_gain_chips_events() {
            // 1. ChipBoost emits GainChips { amount: 50, after_showdown: false }
            let mut boost_game = started_game();
            let b0_id = boost_game.get_current_turn_player_id();
            let b0_idx = boost_game.get_player_index(b0_id).unwrap();
            boost_game.players[b0_idx].special_cards.push(SpecialCard::ChipBoost);
            let boost_events = boost_game
                .player_move(
                    b0_id,
                    PlaySpecial {
                        card: SpecialCard::ChipBoost,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            assert!(boost_events.iter().any(|e| {
                e.actor_id == Some(b0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount: 50,
                            after_showdown: false
                        }
                    )
            }));

            // 2. LossInsurance on Fold emits GainChips with after_showdown: false
            let mut fold_game = started_game();
            let f0_id = fold_game.get_current_turn_player_id();
            let f0_idx = fold_game.get_player_index(f0_id).unwrap();
            let f1_id = fold_game.players[1 - f0_idx].id;
            fold_game.players[f0_idx].special_cards.push(SpecialCard::LossInsurance);
            fold_game
                .player_move(
                    f0_id,
                    PlaySpecial {
                        card: SpecialCard::LossInsurance,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            fold_game.player_move(f0_id, Raise { amount: 100 }).unwrap();
            fold_game.player_move(f1_id, Raise { amount: 50 }).unwrap();
            let expected_fold_refund = ((fold_game.players[f0_idx].total_bet as f64) * 0.40).round() as i32;
            let fold_events = fold_game.player_move(f0_id, Fold).unwrap();
            assert!(fold_events.iter().any(|e| {
                e.actor_id == Some(f0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount,
                            after_showdown: false
                        } if amount == expected_fold_refund
                    )
            }));

            // 3. LossInsurance on Showdown loss emits GainChips with after_showdown: true
            let mut sd_game = started_game();
            let s0_id = sd_game.get_current_turn_player_id();
            let s0_idx = sd_game.get_player_index(s0_id).unwrap();
            let s1_idx = 1 - s0_idx;
            let s1_id = sd_game.players[s1_idx].id;
            sd_game.players[s0_idx].special_cards.push(SpecialCard::LossInsurance);
            sd_game
                .player_move(
                    s0_id,
                    PlaySpecial {
                        card: SpecialCard::LossInsurance,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            sd_game.player_move(s0_id, Raise { amount: 100 }).unwrap();
            sd_game.player_move(s1_id, Call).unwrap();
            while matches!(sd_game.round, Round::Flop | Round::Turn) {
                let tid = sd_game.get_current_turn_player_id();
                sd_game.player_move(tid, Call).unwrap();
            }
            sd_game.players[s0_idx].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            sd_game.players[s1_idx].cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "h"),
            ];
            sd_game.community = vec![
                ExpandedCard::get_card("a", "d"),
                ExpandedCard::get_card("a", "c"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("q", "h"),
                ExpandedCard::get_card("9", "s"),
            ];
            let expected_sd_refund = ((sd_game.special.hand_bets[&s0_id] as f64) * 0.40).round() as i32;
            let mut sd_events = Vec::new();
            while sd_game.round == Round::River {
                let tid = sd_game.get_current_turn_player_id();
                sd_events.extend(sd_game.player_move(tid, Call).unwrap());
            }
            assert!(sd_events.iter().any(|e| {
                e.actor_id == Some(s0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount,
                            after_showdown: true
                        } if amount == expected_sd_refund
                    )
            }));

            // 4. ChipStipend & BetRebate emit GainChips { after_showdown: false } on end_hand
            let mut end_game = started_game();
            let e0_id = end_game.get_current_turn_player_id();
            let e0_idx = end_game.get_player_index(e0_id).unwrap();
            end_game.players[e0_idx].special_cards.push(SpecialCard::ChipStipend);
            end_game.players[e0_idx].special_cards.push(SpecialCard::BetRebate);
            end_game
                .player_move(
                    e0_id,
                    PlaySpecial {
                        card: SpecialCard::ChipStipend,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            end_game
                .player_move(
                    e0_id,
                    PlaySpecial {
                        card: SpecialCard::BetRebate,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            end_game.player_move(e0_id, Raise { amount: 50 }).unwrap();
            let e1_id = end_game.players[1 - e0_idx].id;
            end_game.player_move(e1_id, Call).unwrap();
            let tracked_bet = end_game
                .special
                .active_modifiers()
                .iter()
                .find_map(|m| match m.effect {
                    ModifierEffect::BetRebate {
                        player_id,
                        accumulated_bet,
                        ..
                    } if player_id == e0_id => Some(accumulated_bet),
                    _ => None,
                })
                .expect("Expected active BetRebate modifier");
            assert!(tracked_bet > 0);
            for _ in 0..2 {
                let mut h_events = Vec::new();
                end_game.end_hand(&mut h_events);
                end_game.start_new_hand(&mut h_events);
                assert!(h_events.iter().any(|e| {
                    e.actor_id == Some(e0_id)
                        && matches!(
                            e.action,
                            crate::MoveAction::GainChips {
                                amount: 20,
                                after_showdown: false
                            }
                        )
                }));
            }
            let tracked_bet_before_h4 = end_game
                .special
                .active_modifiers()
                .iter()
                .find_map(|m| match m.effect {
                    ModifierEffect::BetRebate {
                        player_id,
                        accumulated_bet,
                        ..
                    } if player_id == e0_id => Some(accumulated_bet),
                    _ => None,
                })
                .expect("Expected active BetRebate modifier before expiry hand");
            let expected_rebate = ((tracked_bet_before_h4 as f64) * 0.20).round() as i32;
            let mut h3_events = Vec::new();
            end_game.end_hand(&mut h3_events);
            end_game.start_new_hand(&mut h3_events);
            assert!(h3_events.iter().any(|e| {
                e.actor_id == Some(e0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount: 20,
                            after_showdown: false
                        }
                    )
            }));
            assert!(h3_events.iter().any(|e| {
                e.actor_id == Some(e0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount,
                            after_showdown: false
                        } if amount == expected_rebate
                    )
            }));
        }

        #[test]
        fn test_chip_losing_specials_emit_lose_chips_events() {
            // 1. VendingMachine with 0 cost emits no LoseChips event
            let mut free_vend_game = started_game();
            free_vend_game.ctx.blind_size = 0;
            let v0_id = free_vend_game.get_current_turn_player_id();
            let v0_idx = free_vend_game.get_player_index(v0_id).unwrap();
            free_vend_game.players[v0_idx].special_cards.push(SpecialCard::VendingMachine);
            free_vend_game.special.set_vending_stock(v0_id, 1);
            let free_vend_events = free_vend_game
                .player_move(
                    v0_id,
                    PlaySpecial {
                        card: SpecialCard::VendingMachine,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            assert!(
                !free_vend_events
                    .iter()
                    .any(|e| matches!(e.action, crate::MoveAction::LoseChips { .. })),
                "Zero-cost VendingMachine should not emit LoseChips"
            );

            // 2. ChipGamble failure emits public LoseChips equal to non-pot chips lost
            let mut gamble_game = started_game();
            let g0_id = gamble_game.get_current_turn_player_id();
            let g0_idx = gamble_game.get_player_index(g0_id).unwrap();
            gamble_game.special.gamble_success_chance = 0.0;
            gamble_game.players[g0_idx].chips = 500;
            gamble_game.players[g0_idx].special_cards.push(SpecialCard::ChipGamble);
            let chips_before = gamble_game.players[g0_idx].chips;
            let gamble_events = gamble_game
                .player_move(
                    g0_id,
                    PlaySpecial {
                        card: SpecialCard::ChipGamble,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            let expected_loss = chips_before - gamble_game.players[g0_idx].chips;
            assert!(expected_loss > 0);
            assert!(gamble_events.iter().any(|e| {
                e.actor_id == Some(g0_id)
                    && !e.private
                    && matches!(e.action, crate::MoveAction::LoseChips { amount, .. } if amount == expected_loss)
            }));
        }

        #[test]
        fn test_extra_slot_permanently_increases_player_special_card_capacity() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            let base_limit = game.ctx.special_card_limit;
            assert_eq!(game.player_special_card_limit(p0_idx), base_limit);
            assert_eq!(game.player_special_card_limit(p1_idx), base_limit);

            game.players[p0_idx].special_cards.push(SpecialCard::ExtraSlot);
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::ExtraSlot,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();

            assert_eq!(game.player_special_card_limit(p0_idx), base_limit + 1);
            assert_eq!(game.player_special_card_limit(p1_idx), base_limit);
            let p0_view = crate::api::view_game_state(&game, p0_id);
            let p1_view = crate::api::view_game_state(&game, p1_id);
            assert!(p0_view.modifiers.iter().any(|m| {
                m.id == "modifier-extra_slot-0" && m.name == "Extra Slot (+1)"
            }));
            assert!(p1_view.modifiers.is_empty());

            // Persists across hands and allows filling up to base_limit + 1
            let mut events = Vec::new();
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            assert_eq!(game.player_special_card_limit(p0_idx), base_limit + 1);
            assert!(crate::api::view_game_state(&game, p0_id).modifiers.iter().any(|m| {
                m.id == "modifier-extra_slot-0" && m.name == "Extra Slot (+1)"
            }));

            game.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost; base_limit];
            game.players[p1_idx].special_cards = vec![SpecialCard::ChipBoost; base_limit];
            game.deal_special_cards(1, &mut events);
            assert_eq!(game.players[p0_idx].special_cards.len(), base_limit + 1);
            assert_eq!(game.players[p1_idx].special_cards.len(), base_limit);

            let err_p0_full = give_special_card(SpecialCard::ChipBoost, 1, false, p0_id, &mut game, &mut events);
            assert_eq!(err_p0_full.unwrap_err(), GameError::SpecialCardsFull);
            let err_p1_full = give_special_card(SpecialCard::ChipBoost, 1, false, p1_id, &mut game, &mut events);
            assert_eq!(err_p1_full.unwrap_err(), GameError::SpecialCardsFull);

            // Capacity resets on game re-initialisation
            game.round = Round::GameEnd;
            game.initialise().unwrap();
            assert_eq!(game.player_special_card_limit(p0_idx), base_limit);
            assert!(crate::api::view_game_state(&game, p0_id).modifiers.is_empty());
        }

        #[test]
        fn test_modifier_visibility_only_exposes_relevant_effects() {
            let mut game = Game::new();
            let config = GameConfig {
                players: vec![
                    ConfigPlayer::Human { id: 0 },
                    ConfigPlayer::Human { id: 1 },
                    ConfigPlayer::Human { id: 2 },
                ],
                rng_seed: 0,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 8,
                deck_type: DeckType::Standard,
                max_players: 3,
                round_limit: 30,
                max_bet_multiplier: None,
            };
            game.update_config(config).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = (p0_idx + 1) % 3;
            let p2_idx = (p0_idx + 2) % 3;
            let p1_id = game.players[p1_idx].id;
            let p2_id = game.players[p2_idx].id;

            game.players[p0_idx].special_cards = vec![
                SpecialCard::LossInsurance,
                SpecialCard::BetRebate,
                SpecialCard::ChipStipend,
                SpecialCard::ExtraSlot,
                SpecialCard::ExtraSlot,
                SpecialCard::RevealCard,
                SpecialCard::PotMult,
            ];

            for (card, target_id, card_index) in [
                (SpecialCard::LossInsurance, None, None),
                (SpecialCard::BetRebate, None, None),
                (SpecialCard::ChipStipend, None, None),
                (SpecialCard::ExtraSlot, None, None),
                (SpecialCard::ExtraSlot, None, None),
                (SpecialCard::RevealCard, Some(p1_id), Some(0)),
                (SpecialCard::PotMult, None, None),
            ] {
                game.player_move(
                    p0_id,
                    PlaySpecial {
                        card,
                        target_id,
                        card_index,
                        slot_index: None,
                    },
                )
                .unwrap();
            }

            let p0_mods = crate::api::view_game_state(&game, p0_id).modifiers;
            assert!(p0_mods.iter().any(|m| m.id.starts_with("modifier-loss_insurance-")));
            assert!(p0_mods.iter().any(|m| m.id.starts_with("modifier-bet_rebate-")));
            assert!(p0_mods.iter().any(|m| m.id.starts_with("modifier-chip_stipend-")));
            assert!(p0_mods.iter().any(|m| m.id.starts_with("modifier-extra_slot-") && m.name == "Extra Slot (+2)"));
            assert!(p0_mods.iter().any(|m| {
                m.id == format!("modifier-reveal_card-{}-0-{}-0", p1_id, p0_id)
                    && m.description.contains(&format!("[[player:{}]]", p1_id))
            }));
            assert!(p0_mods.iter().any(|m| m.id.starts_with("modifier-pot_multiplier-")));
            assert_eq!(p0_mods.len(), 6);

            let p1_mods = crate::api::view_game_state(&game, p1_id).modifiers;
            assert_eq!(p1_mods.len(), 2);
            assert!(p1_mods.iter().any(|m| {
                m.id == format!("modifier-reveal_card-{}-0-{}-0", p1_id, p0_id)
                    && m.description.contains(&format!("[[player:{}]]", p0_id))
            }));
            assert!(p1_mods.iter().any(|m| m.id.starts_with("modifier-pot_multiplier-")));

            let p2_mods = crate::api::view_game_state(&game, p2_id).modifiers;
            assert_eq!(p2_mods.len(), 1);
            assert!(p2_mods[0].id.starts_with("modifier-pot_multiplier-"));
        }

        #[test]
        fn test_held_cards_cannot_be_played_but_can_be_discarded() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            for held in ALL_SPECIAL_CARDS.into_iter().filter(|c| c.is_held()) {
                assert!(held.is_held());
                assert!(!held.is_consumable());

                game.players[p0_idx].special_cards.clear();
                game.players[p0_idx].special_cards.push(held);

                if !held.is_usable_held() {
                    let play_res = game.player_move(
                        p0_id,
                        PlaySpecial {
                            card: held,
                            target_id: None,
                            card_index: None,
                            slot_index: None,
                        },
                    );
                    assert_eq!(play_res.unwrap_err(), GameError::HeldCardNotUsable);
                    assert_eq!(game.players[p0_idx].special_cards, vec![held]);
                }

                let discard_res = game.player_move(
                    p0_id,
                    crate::Action::DiscardSpecial { card_index: 0 },
                );
                assert!(discard_res.is_ok());
                assert!(game.players[p0_idx].special_cards.is_empty());
            }

            // All-in player with only a Held card is treated as having no usable specials
            let all_in_idx = p0_idx;
            game.players[all_in_idx].chips = 0;
            game.players[all_in_idx].special_cards = vec![SpecialCard::IncomeBoost];
            assert!(!game.player_has_usable_specials(&game.players[all_in_idx]));
        }

        #[test]
        fn test_chip_sapling_decays_per_hand_to_floor_scales_with_ante_stacks_additively_and_discards_cleanly() {
            assert_eq!(SpecialCard::ChipSapling.rarity(), SpecialCardRarity::Uncommon);

            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            let base = crate::special::base_sapling_payout(&game);
            let dec1 = crate::special::sapling_decrease_per_hand(&game);
            let min1 = crate::special::min_sapling_payout(&game);
            assert!(base > min1 && dec1 > 0 && min1 > 0);

            game.players[p0_idx].special_cards.push(SpecialCard::ChipSapling);
            let mut events = Vec::new();

            // Hand 2 start: pays initial base (1.6x), decays by -0.2x
            game.end_hand(&mut events);
            let chips_0 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(game.players[p0_idx].chips + game.players[p0_idx].total_bet, chips_0 + base);
            let t0_h1 = SAPLING_INITIAL_TENTHS - SAPLING_DECAY_TENTHS;
            assert_eq!(game.special.sapling_tenths(p0_id), &[t0_h1]);
            let expected_h1 = crate::special::sapling_payout_for_tenths(&game, t0_h1);
            assert_eq!(expected_h1, base - dec1);
            assert!(matches!(
                &crate::api::view_game_state(&game, p0_id).players[p0_idx].special_cards[0],
                crate::api::CardView::Visible { value, description: Some(desc) }
                    if value == "chip_sapling" && desc.contains(&format!("Grants +{} chips", expected_h1))
            ));

            // Hand 3 start: pays decayed amount, decays again
            game.end_hand(&mut events);
            let chips_1 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_1 + expected_h1
            );
            let t0_h2 = t0_h1 - SAPLING_DECAY_TENTHS;
            assert_eq!(game.special.sapling_tenths(p0_id), &[t0_h2]);
            let expected_h2 = crate::special::sapling_payout_for_tenths(&game, t0_h2);

            // Add a second fresh sapling: payouts stack additively, each decays independently
            game.players[p0_idx].special_cards.push(SpecialCard::ChipSapling);
            game.end_hand(&mut events);
            let chips_2 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_2 + expected_h2 + base
            );
            let t0_h3 = t0_h2 - SAPLING_DECAY_TENTHS;
            let t1_h3 = SAPLING_INITIAL_TENTHS - SAPLING_DECAY_TENTHS;
            assert_eq!(game.special.sapling_tenths(p0_id), &[t0_h3, t1_h3]);

            // AnteUp scales existing, decayed, and minimum payouts proportionally
            let turn_id = game.get_current_turn_player_id();
            let turn_idx = game.get_player_index(turn_id).unwrap();
            game.players[turn_idx].special_cards.push(SpecialCard::AnteUp);
            game.player_move(
                turn_id,
                PlaySpecial {
                    card: SpecialCard::AnteUp,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            let dec2 = crate::special::sapling_decrease_per_hand(&game);
            let min2 = crate::special::min_sapling_payout(&game);
            assert!(dec2 > dec1 && min2 > min1, "AnteUp should scale sapling decay and floor");
            let pay0_before_ante_start = crate::special::sapling_payout_for_tenths(&game, t0_h3);
            let pay1_before_ante_start = crate::special::sapling_payout_for_tenths(&game, t1_h3);
            game.end_hand(&mut events);
            let chips_3 = game.players[p0_idx].chips;
            game.start_new_hand(&mut events);
            assert_eq!(
                game.players[p0_idx].chips + game.players[p0_idx].total_bet,
                chips_3 + pay0_before_ante_start + pay1_before_ante_start
            );
            let t0_h4 = t0_h3 - SAPLING_DECAY_TENTHS;
            let t1_h4 = t1_h3 - SAPLING_DECAY_TENTHS;
            assert_eq!(game.special.sapling_tenths(p0_id), &[t0_h4, t1_h4]);

            // New sapling obtained under higher ante initializes to SAPLING_INITIAL_TENTHS
            game.ctx.special_card_limit = 6;
            let base_high_ante = crate::special::base_sapling_payout(&game);
            give_special_card(SpecialCard::ChipSapling, 1, true, p0_id, &mut game, &mut events).unwrap();
            assert_eq!(
                game.special.sapling_tenths(p0_id),
                &[t0_h4, t1_h4, SAPLING_INITIAL_TENTHS]
            );
            let expected_s1_h4 = crate::special::sapling_payout_for_tenths(&game, t1_h4);

            // Discard the first sapling (at index 0): only remaining saplings stay
            let first_sapling_idx = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::ChipSapling)
                .unwrap();
            game.turn_index = p0_idx;
            game.players[p0_idx].acted = false;
            game.players[p0_idx].turn_ended = false;
            game.players[p0_idx].folded = false;
            game.player_move(
                p0_id,
                crate::Action::DiscardSpecial {
                    card_index: first_sapling_idx,
                },
            )
            .unwrap();
            assert_eq!(
                game.special.sapling_tenths(p0_id),
                &[t1_h4, SAPLING_INITIAL_TENTHS]
            );
            let sapling_view_after_discard = crate::api::view_game_state(&game, p0_id);
            let sapling_descs: Vec<&str> = sapling_view_after_discard.players[p0_idx]
                .special_cards
                .iter()
                .filter_map(|c| match c {
                    crate::api::CardView::Visible { value, description: Some(desc) } if value == "chip_sapling" => Some(desc.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(sapling_descs.len(), 2);
            assert!(sapling_descs[0].contains(&format!("Grants +{} chips", expected_s1_h4)));
            assert!(sapling_descs[1].contains(&format!("Grants +{} chips", base_high_ante)));

            // Opponent view must not leak sapling payouts or card descriptions
            let p1_id = game.players[1 - p0_idx].id;
            assert!(crate::api::view_game_state(&game, p1_id).players[p0_idx].special_cards.iter().all(|c| matches!(c, crate::api::CardView::Hidden)));

            // Decay all the way down to the minimum floor (0.2x) and verify it never drops below
            let mut floor_game = started_game();
            let f0_id = floor_game.get_current_turn_player_id();
            let f0_idx = floor_game.get_player_index(f0_id).unwrap();
            let f_min = crate::special::min_sapling_payout(&floor_game);
            floor_game.players[f0_idx].special_cards.push(SpecialCard::ChipSapling);
            let mut f_events = Vec::new();
            let steps_to_floor = ((SAPLING_INITIAL_TENTHS - SAPLING_MIN_TENTHS) / SAPLING_DECAY_TENTHS) as usize;
            for step in 0..=steps_to_floor {
                let expected_t = (SAPLING_INITIAL_TENTHS - (step as u32) * SAPLING_DECAY_TENTHS)
                    .max(SAPLING_MIN_TENTHS);
                let expected_pay = crate::special::sapling_payout_for_tenths(&floor_game, expected_t);
                floor_game.end_hand(&mut f_events);
                let before_chips = floor_game.players[f0_idx].chips;
                floor_game.start_new_hand(&mut f_events);
                assert_eq!(
                    floor_game.players[f0_idx].chips + floor_game.players[f0_idx].total_bet,
                    before_chips + expected_pay
                );
            }
            assert_eq!(floor_game.special.sapling_tenths(f0_id), &[SAPLING_MIN_TENTHS]);

            // At the floor, held ChipSapling modifier reports (minimum) and subsequent hand starts keep paying min
            let floor_view = crate::api::view_game_state(&floor_game, f0_id);
            let held_floor = floor_view
                .modifiers
                .iter()
                .find(|m| m.id == "modifier-held_chip_sapling-0")
                .expect("ChipSapling held modifier should be visible");
            assert_eq!(held_floor.name, format!("Chip Sapling (+{} chips)", f_min));
            assert!(held_floor.description.contains("(minimum)"));
            assert!(held_floor.is_held);

            for _ in 0..3 {
                floor_game.end_hand(&mut f_events);
                let before_chips = floor_game.players[f0_idx].chips;
                floor_game.start_new_hand(&mut f_events);
                assert_eq!(
                    floor_game.players[f0_idx].chips + floor_game.players[f0_idx].total_bet,
                    before_chips + f_min
                );
                assert_eq!(floor_game.special.sapling_tenths(f0_id), &[SAPLING_MIN_TENTHS]);
            }
        }

        #[test]
        fn test_income_boost_stacks_additively_across_chip_gains_without_boosting_withdraw() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            // 1 vs 2 IncomeBoosts stack additively
            game.players[p0_idx].special_cards = vec![SpecialCard::IncomeBoost];
            let delta1 = crate::special::apply_chip_gain_multiplier(&game, p0_idx, 1000) - 1000;
            assert!(delta1 > 0);
            game.players[p0_idx].special_cards.push(SpecialCard::IncomeBoost);
            let delta2 = crate::special::apply_chip_gain_multiplier(&game, p0_idx, 1000) - 1000;
            assert!((delta2 - 2 * delta1).abs() <= 1, "IncomeBoost should stack additively ({delta1} vs {delta2})");

            // Baseline ChipBoost without IncomeBoost vs with 2 IncomeBoosts
            let mut base_game = started_game();
            let b0_id = base_game.get_current_turn_player_id();
            let b0_idx = base_game.get_player_index(b0_id).unwrap();
            base_game.players[b0_idx].special_cards = vec![SpecialCard::ChipBoost];
            let b_before = base_game.players[b0_idx].chips;
            base_game.player_move(b0_id, PlaySpecial { card: SpecialCard::ChipBoost, target_id: None, card_index: None, slot_index: None }).unwrap();
            let base_cb_gain = base_game.players[b0_idx].chips - b_before;

            game.players[p0_idx].special_cards = vec![
                SpecialCard::IncomeBoost,
                SpecialCard::IncomeBoost,
                SpecialCard::ChipBoost,
            ];
            let chips_before_cb = game.players[p0_idx].chips;
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::ChipBoost,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            let boosted_cb_gain = game.players[p0_idx].chips - chips_before_cb;
            assert_eq!(boosted_cb_gain, crate::special::apply_chip_gain_multiplier(&game, p0_idx, base_cb_gain));
            assert!(boosted_cb_gain > base_cb_gain);

            // Pot payout on opponent fold gets IncomeBoost too
            let chips_before_raise = game.players[p0_idx].chips;
            game.player_move(p0_id, Raise { amount: 100 }).unwrap();
            let spent_by_raise = chips_before_raise - game.players[p0_idx].chips;
            let pot_after_raise = game.round_pool;
            game.player_move(p1_id, Fold).unwrap();
            let expected_payout = crate::special::apply_chip_gain_multiplier(&game, p0_idx, pot_after_raise);
            assert!(expected_payout > pot_after_raise);
            assert_eq!(
                game.players[p0_idx].chips,
                chips_before_raise - spent_by_raise + expected_payout
            );

            // WithdrawBet must refund exact risked bet with NO IncomeBoost
            let mut wb_game = started_game();
            let w0_id = wb_game.get_current_turn_player_id();
            let w0_idx = wb_game.get_player_index(w0_id).unwrap();
            let w1_id = wb_game.players[1 - w0_idx].id;
            wb_game.players[w0_idx].special_cards = vec![
                SpecialCard::IncomeBoost,
                SpecialCard::IncomeBoost,
                SpecialCard::WithdrawBet,
            ];
            wb_game.player_move(w0_id, Raise { amount: 100 }).unwrap();
            wb_game.player_move(w1_id, Raise { amount: 50 }).unwrap();
            let risked = wb_game.players[w0_idx].total_bet;
            let before_wb = wb_game.players[w0_idx].chips;
            wb_game
                .player_move(
                    w0_id,
                    PlaySpecial {
                        card: SpecialCard::WithdrawBet,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            assert_eq!(wb_game.players[w0_idx].chips, before_wb + risked);
        }

        #[test]
        fn test_photocopier_scales_chance_by_rarity_and_stacks_separately() {
            let mut game = Game::new();
            let config = GameConfig {
                players: vec![ConfigPlayer::Human { id: 0 }, ConfigPlayer::Human { id: 1 }],
                rng_seed: 1,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 12,
                deck_type: DeckType::Standard,
                max_players: 2,
                round_limit: 50,
                max_bet_multiplier: None,
            };
            game.update_config(config).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            // Rarity copy chance decreases strictly from Common -> Uncommon -> Rare -> Legendary > 0
            assert!(
                SpecialCardRarity::Common.photocopier_copy_chance()
                    > SpecialCardRarity::Uncommon.photocopier_copy_chance()
                    && SpecialCardRarity::Uncommon.photocopier_copy_chance()
                        > SpecialCardRarity::Rare.photocopier_copy_chance()
                    && SpecialCardRarity::Rare.photocopier_copy_chance()
                        > SpecialCardRarity::Legendary.photocopier_copy_chance()
                    && SpecialCardRarity::Legendary.photocopier_copy_chance() > 0.0
            );

            // Holding only Held cards -> Photocopier never copies a Held card
            game.players[0].special_cards = vec![SpecialCard::Photocopier, SpecialCard::IncomeBoost];
            for _ in 0..30 {
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                assert_eq!(game.players[0].special_cards.len(), 2);
            }

            // Full special slots -> never exceeds limit
            game.ctx.special_card_limit = 2;
            game.players[0].special_cards = vec![SpecialCard::Photocopier, SpecialCard::DrawHeart];
            for _ in 0..30 {
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                assert_eq!(game.players[0].special_cards.len(), 2);
            }

            // Common copies strictly more often than Legendary, while Legendary still copies > 0 times
            game.ctx.special_card_limit = 10;
            let trials = 400;
            let mut common_hits = 0usize;
            for _ in 0..trials {
                game.players[0].special_cards = vec![SpecialCard::Photocopier, SpecialCard::DrawHeart];
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                if game.players[0].special_cards.len() == 3 {
                    assert_eq!(game.players[0].special_cards[2], SpecialCard::DrawHeart);
                    assert!(events.iter().any(|e| {
                        e.actor_id == Some(game.players[0].id)
                            && matches!(
                                e.action,
                                crate::MoveAction::DealSpecial {
                                    count: 1,
                                    source_slot: Some(0),
                                }
                            )
                    }));
                    common_hits += 1;
                }
            }

            let mut legendary_hits = 0usize;
            for _ in 0..trials {
                game.players[0].special_cards = vec![SpecialCard::Photocopier, SpecialCard::ExtraSlot];
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                if game.players[0].special_cards.len() == 3 {
                    assert_eq!(game.players[0].special_cards[2], SpecialCard::ExtraSlot);
                    legendary_hits += 1;
                }
            }

            assert!(
                common_hits > legendary_hits && legendary_hits > 0,
                "Common should copy strictly more often than Legendary ({common_hits} vs {legendary_hits})"
            );

            // Separate stacking: 2 Photocopiers can trigger twice in a single HandStarted when room permits
            let mut double_hits = 0usize;
            for _ in 0..100 {
                game.players[0].special_cards = vec![
                    SpecialCard::Photocopier,
                    SpecialCard::Photocopier,
                    SpecialCard::DrawHeart,
                ];
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                if game.players[0].special_cards.len() == 5 {
                    assert_eq!(game.players[0].special_cards[3], SpecialCard::DrawHeart);
                    assert_eq!(game.players[0].special_cards[4], SpecialCard::DrawHeart);
                    double_hits += 1;
                }
            }
            assert!(double_hits > 0, "2 Photocopiers should be able to copy twice in one hand");

            // Respects special_card_limit when only 1 free slot remains with multiple Photocopiers
            game.ctx.special_card_limit = 4;
            for _ in 0..30 {
                game.players[0].special_cards = vec![
                    SpecialCard::Photocopier,
                    SpecialCard::Photocopier,
                    SpecialCard::DrawHeart,
                ];
                let mut events = Vec::new();
                on_event(GameEvent::HandStarted, &mut game, &mut events);
                assert!(game.players[0].special_cards.len() <= 4);
            }

            // Folded players do not trigger Photocopier
            game.ctx.special_card_limit = 10;
            game.players[0].folded = true;
            game.players[0].special_cards = vec![SpecialCard::Photocopier; 5];
            game.players[0].special_cards.push(SpecialCard::DrawHeart);
            let mut fold_events = Vec::new();
            on_event(GameEvent::HandStarted, &mut game, &mut fold_events);
            assert_eq!(game.players[0].special_cards.len(), 6);
        }

        #[test]
        fn test_five_leaf_clover_overdrafter_and_permanent_magnet() {
            let mut game = started_game();
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;

            // Default multipliers and draft size
            let base_draft = crate::special::player_winner_draft_size(&game, p0_id);
            assert!((crate::special::player_luck_multiplier(&game, p0_id) - 1.0).abs() < 1e-6);
            assert!((crate::special::player_held_weight_multiplier(&game, p0_id) - 1.0).abs() < 1e-6);

            // Single copy increases multipliers and draft size
            game.ctx.special_card_limit = 8;
            game.players[0].special_cards = vec![
                SpecialCard::FiveLeafClover,
                SpecialCard::Overdrafter,
                SpecialCard::PermanentMagnet,
            ];
            let luck_1 = crate::special::player_luck_multiplier(&game, p0_id);
            let mag_1 = crate::special::player_held_weight_multiplier(&game, p0_id);
            let draft_1 = crate::special::player_winner_draft_size(&game, p0_id);
            assert!(luck_1 > 1.0);
            assert!(mag_1 > 1.0);
            assert!(draft_1 > base_draft);

            // Second copy stacks additively
            game.players[0].special_cards.extend([
                SpecialCard::FiveLeafClover,
                SpecialCard::Overdrafter,
                SpecialCard::PermanentMagnet,
            ]);
            let luck_2 = crate::special::player_luck_multiplier(&game, p0_id);
            let mag_2 = crate::special::player_held_weight_multiplier(&game, p0_id);
            let draft_2 = crate::special::player_winner_draft_size(&game, p0_id);
            assert!(((luck_2 - 1.0) - 2.0 * (luck_1 - 1.0)).abs() < 1e-6);
            assert!(((mag_2 - 1.0) - 2.0 * (mag_1 - 1.0)).abs() < 1e-6);
            assert_eq!(draft_2 - base_draft, 2 * (draft_1 - base_draft));

            // Verify WinnerDraft offers player_winner_draft_size(p0_id) cards
            let turn_id = game.get_current_turn_player_id();
            let other_id = if turn_id == p0_id { p1_id } else { p0_id };
            if turn_id == p0_id {
                game.player_move(p0_id, Raise { amount: 200 }).unwrap();
                game.player_move(p1_id, Fold).unwrap();
            } else {
                game.player_move(other_id, Raise { amount: 200 }).unwrap();
                game.player_move(p0_id, Raise { amount: 200 }).unwrap();
                game.player_move(other_id, Fold).unwrap();
            }
            assert_eq!(game.round, Round::WinnerDraft);
            assert_eq!(game.pending_drafts[0].player_id, p0_id);
            assert_eq!(game.pending_drafts[0].options.len(), draft_2);

            // Standard draws must never produce Held cards, even with PermanentMagnets
            let mut g_base = started_game();
            let mut g_mag = started_game();
            g_mag.players[0].special_cards = vec![SpecialCard::PermanentMagnet; 4];

            for _ in 0..300 {
                g_mag.special.rounds_since_ante_up = 0;
                assert!(
                    !SpecialCard::draw_special_cards(1, g_mag.players[0].id, &mut g_mag)[0].is_held(),
                    "Held cards must not appear in standard special draws"
                );
            }

            // WinnerDraft must offer Held cards more frequently with PermanentMagnet
            let trials = 800;
            let mut base_held = 0usize;
            let mut mag_held = 0usize;
            for _ in 0..trials {
                base_held += SpecialCard::draw_winner_draft_options(3, 0.45, Some(g_base.players[0].id), &mut g_base)
                    .into_iter()
                    .filter(|c| c.is_held())
                    .count();
                mag_held += SpecialCard::draw_winner_draft_options(3, 0.45, Some(g_mag.players[0].id), &mut g_mag)
                    .into_iter()
                    .filter(|c| c.is_held())
                    .count();
            }
            assert!(
                mag_held > base_held,
                "PermanentMagnets should increase winner-draft held frequency ({mag_held} vs {base_held})"
            );
        }

        #[test]
        fn test_rarity_curve_hits_anchors_and_scales_monotonically_with_damping() {
            let early = rarity_probabilities(1.0);
            let late = rarity_probabilities(END_LUCK_MULTIPLIER);
            for i in 0..4 {
                assert!((early[i] - EARLY_RARITY_PROBABILITIES[i]).abs() < 1e-9);
                assert!((late[i] - LATE_RARITY_PROBABILITIES[i]).abs() < 1e-9);
            }

            let luck_levels = [0.5, 1.0, 1.5, 2.0, 5.0, 10.0];
            let mut prev_common = 1.0f64;
            let mut prev_legendary = 0.0f64;
            for &l in &luck_levels {
                let probs = rarity_probabilities(l);
                let sum: f64 = probs.iter().sum();
                assert!((sum - 1.0).abs() < 1e-9);
                assert!(probs[0] < prev_common, "Common must decrease monotonically at L={l}");
                assert!(probs[3] > prev_legendary, "Legendary must increase monotonically at L={l}");
                prev_common = probs[0];
                prev_legendary = probs[3];
            }

            let extreme = rarity_probabilities(10.0);
            assert!(
                extreme[3] < 0.50,
                "Log damping should keep L=10 Legendary odds bounded (got {})",
                extreme[3]
            );
        }

        #[test]
        fn test_wealth_standing_boosts_all_equally_behind_players_and_scales_consumable_economy_only() {
            let mut game = started_players_game(4);
            // Set total surviving wealths = [2000, 1000, 500, 500] -> avg = 1000
            for (idx, &chips) in [2000, 1000, 500, 500].iter().enumerate() {
                game.players[idx].chips = chips;
                game.players[idx].total_bet = 0;
                game.players[idx].round_bet = 0;
                game.players[idx].folded = false;
            }

            let leader_id = game.players[0].id;
            let even_id = game.players[1].id;
            let poor_a_id = game.players[2].id;
            let poor_b_id = game.players[3].id;

            assert!((game.average_surviving_wealth() - 1000.0).abs() < 1e-6);

            // Both equally behind players receive the same comeback luck boost and economy multiplier
            let expected_comeback = 1.0 + COMEBACK_LUCK_BONUS;
            assert!((game.player_comeback_luck_multiplier(poor_a_id) - expected_comeback).abs() < 1e-9);
            assert!((game.player_comeback_luck_multiplier(poor_b_id) - expected_comeback).abs() < 1e-9);
            assert!((game.player_economy_role_multiplier(poor_a_id) - WEALTH_ECONOMY_MAX_FACTOR).abs() < 1e-9);
            assert!((game.player_economy_role_multiplier(poor_b_id) - WEALTH_ECONOMY_MAX_FACTOR).abs() < 1e-9);

            // Average player is neutral
            assert!((game.player_comeback_luck_multiplier(even_id) - 1.0).abs() < 1e-9);
            assert!((game.player_economy_role_multiplier(even_id) - 1.0).abs() < 1e-9);

            // Dominating leader has NO luck penalty (stays 1.0), and reduced economy rate (0.5x)
            assert!((game.player_comeback_luck_multiplier(leader_id) - 1.0).abs() < 1e-9);
            assert!((game.player_economy_role_multiplier(leader_id) - (1.0 / WEALTH_ECONOMY_MAX_FACTOR)).abs() < 1e-9);

            // Folding one poor player must NOT alter surviving wealth average or spoof standings
            game.players[2].folded = true;
            assert!((game.average_surviving_wealth() - 1000.0).abs() < 1e-6);
            assert!((game.player_comeback_luck_multiplier(even_id) - 1.0).abs() < 1e-9);
            assert!((game.player_comeback_luck_multiplier(poor_b_id) - expected_comeback).abs() < 1e-9);

            // Statistical draw check: struggling player draws more consumable Economy cards than leader
            let trials = 600;
            let mut poor_econ = 0usize;
            let mut leader_econ = 0usize;
            for _ in 0..trials {
                game.special.rounds_since_ante_up = 0;
                let poor_card = SpecialCard::draw_special_cards(1, poor_b_id, &mut game)[0];
                if poor_card.has_role(CardRole::Economy) {
                    poor_econ += 1;
                }
                game.special.rounds_since_ante_up = 0;
                let leader_card = SpecialCard::draw_special_cards(1, leader_id, &mut game)[0];
                if leader_card.has_role(CardRole::Economy) {
                    leader_econ += 1;
                }
            }
            assert!(
                poor_econ > leader_econ * 2,
                "Struggling player should draw substantially more Economy cards than leader ({poor_econ} vs {leader_econ})"
            );
        }

        #[test]
        fn test_progress_luck_normalizes_by_round_limit_and_draft_pot_factor_is_player_count_independent() {
            let mut short_game = started_players_game(2);
            short_game.ctx.round_limit = 10;
            short_game.games_played = 0;
            assert!((short_game.progress_luck() - 1.0).abs() < 1e-9);
            short_game.games_played = 5;
            assert!((short_game.progress_luck() - 1.5).abs() < 1e-9);
            short_game.games_played = 10;
            assert!((short_game.progress_luck() - END_LUCK_MULTIPLIER).abs() < 1e-9);

            let mut long_game = started_players_game(2);
            long_game.ctx.round_limit = 50;
            long_game.games_played = 25;
            assert!((long_game.progress_luck() - 1.5).abs() < 1e-9);
            long_game.games_played = 50;
            assert!((long_game.progress_luck() - END_LUCK_MULTIPLIER).abs() < 1e-9);

            // Draft pot_factor normalizes against 2 * avg_surviving_wealth regardless of lobby size
            let mut two_p = started_players_game(2);
            let mut six_p = started_players_game(6);
            for p in &mut two_p.players {
                p.chips = 1000;
                p.total_bet = 0;
            }
            for p in &mut six_p.players {
                p.chips = 1000;
                p.total_bet = 0;
            }
            assert!((two_p.draft_pot_factor(2000) - 1.0).abs() < 1e-9);
            assert!((six_p.draft_pot_factor(2000) - 1.0).abs() < 1e-9);
            assert!((two_p.draft_pot_factor(500) - six_p.draft_pot_factor(500)).abs() < 1e-9);

            // PermanentMagnet multiplier matches held_permanent_magnet bonus percent (+75% per copy)
            let p0_id = two_p.players[0].id;
            two_p.players[0].special_cards = vec![SpecialCard::PermanentMagnet];
            let view = crate::api::view_game_state(&two_p, p0_id);
            let mag_mod = view
                .modifiers
                .iter()
                .find(|m| m.id == "modifier-held_permanent_magnet-0")
                .unwrap();
            assert_eq!(mag_mod.name, "Permanent Magnet (+75%)");
            assert!(
                (crate::special::player_held_weight_multiplier(&two_p, p0_id) - 1.75).abs() < 1e-9
            );
        }

        #[test]
        fn test_held_card_side_effect_modifiers_visible_only_to_holder() {
            let mut game = started_game();
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            game.ctx.special_card_limit = 20;

            let one_of_each: Vec<SpecialCard> = ALL_SPECIAL_CARDS
                .into_iter()
                .filter(|c| c.is_held())
                .collect();
            game.players[0].special_cards = one_of_each.clone();
            game.special.set_vending_stock(p0_id, 3);
            crate::special::sync_player_sapling_payouts(&mut game, 0);

            let p0_view_1 = crate::api::view_game_state(&game, p0_id);
            let p1_view_1 = crate::api::view_game_state(&game, p1_id);

            assert!(
                !p1_view_1.modifiers.iter().any(|m| m.is_held || m.id.starts_with("modifier-held_")),
                "Opponent must not see any held side-effect modifiers"
            );

            let base_sapling = crate::special::base_sapling_payout(&game);
            let hat_single = crate::special::cowboy_hat_payout(&game);
            let scav_opts_1 = crate::special::player_scavenger_draft_size(&game, p0_id);
            let scav_luck_1 = (crate::special::player_scavenger_draft_luck_multiplier(&game, p0_id) * 100.0).round() as usize;

            let find_mod = |view: &crate::api::GameState, id: &str| -> crate::special::ActiveModifierView {
                view.modifiers
                    .iter()
                    .find(|m| m.id == id)
                    .unwrap_or_else(|| panic!("Missing modifier {}", id))
                    .clone()
            };

            let m_sap_1 = find_mod(&p0_view_1, "modifier-held_chip_sapling-0");
            assert_eq!(m_sap_1.name, format!("Chip Sapling (+{} chips)", base_sapling));
            assert!(m_sap_1.is_held);
            let m_inc_1 = find_mod(&p0_view_1, "modifier-held_income_boost-0");
            assert_eq!(m_inc_1.name, "Income Boost (+5%)");
            let m_hat_1 = find_mod(&p0_view_1, "modifier-held_cowboy_hat-0");
            assert_eq!(m_hat_1.name, format!("Cowboy Hat (+{} chips)", hat_single));
            let m_clv_1 = find_mod(&p0_view_1, "modifier-held_five_leaf_clover-0");
            assert_eq!(m_clv_1.name, "5 Leaf Clover (+25%)");
            let m_ovd_1 = find_mod(&p0_view_1, "modifier-held_overdrafter-0");
            assert_eq!(m_ovd_1.name, "Overdrafter (+2)");
            let m_mag_1 = find_mod(&p0_view_1, "modifier-held_permanent_magnet-0");
            assert_eq!(m_mag_1.name, "Permanent Magnet (+75%)");
            let m_ref_1 = find_mod(&p0_view_1, "modifier-held_special_refunder-0");
            let pct_1 = (special_refunder_chance(1) * 100.0).round() as usize;
            assert_eq!(m_ref_1.name, format!("Special Refunder ({}%)", pct_1));
            let m_em_1 = find_mod(&p0_view_1, "modifier-held_electromagnet-0");
            assert_eq!(m_em_1.name, "Electromagnet (+10%)");
            assert_eq!(m_em_1.icon, "electromagnet");
            let m_scav_1 = find_mod(&p0_view_1, "modifier-held_scavenger_arm-0");
            assert_eq!(
                m_scav_1.description,
                format!("When losing a showdown, draft from {} special cards at {}% luck", scav_opts_1, scav_luck_1)
            );

            // Second copy stacks additively or multiplicatively in modifier outputs
            game.players[0].special_cards.extend(one_of_each);
            crate::special::sync_player_sapling_payouts(&mut game, 0);
            let p0_view_2 = crate::api::view_game_state(&game, p0_id);

            let scav_opts_2 = crate::special::player_scavenger_draft_size(&game, p0_id);
            let scav_luck_2 = (crate::special::player_scavenger_draft_luck_multiplier(&game, p0_id) * 100.0).round() as usize;

            assert_eq!(
                find_mod(&p0_view_2, "modifier-held_chip_sapling-0").name,
                format!("Chip Sapling (+{} chips)", 2 * base_sapling)
            );
            assert_eq!(find_mod(&p0_view_2, "modifier-held_income_boost-0").name, "Income Boost (+10%)");
            assert_eq!(
                find_mod(&p0_view_2, "modifier-held_cowboy_hat-0").name,
                format!("Cowboy Hat (+{} chips)", 2 * hat_single)
            );
            assert_eq!(find_mod(&p0_view_2, "modifier-held_five_leaf_clover-0").name, "5 Leaf Clover (+50%)");
            assert_eq!(find_mod(&p0_view_2, "modifier-held_overdrafter-0").name, "Overdrafter (+4)");
            assert_eq!(find_mod(&p0_view_2, "modifier-held_permanent_magnet-0").name, "Permanent Magnet (+150%)");
            let pct_2 = (special_refunder_chance(2) * 100.0).round() as usize;
            assert_eq!(find_mod(&p0_view_2, "modifier-held_special_refunder-0").name, format!("Special Refunder ({}%)", pct_2));
            assert!(pct_2 > pct_1 && pct_2 < pct_1 * 2);
            assert_eq!(find_mod(&p0_view_2, "modifier-held_electromagnet-0").name, "Electromagnet (+20%)");
            assert_eq!(
                find_mod(&p0_view_2, "modifier-held_scavenger_arm-0").description,
                format!("When losing a showdown, draft from {} special cards at {}% luck", scav_opts_2, scav_luck_2)
            );
            assert!(scav_opts_2 > scav_opts_1);
            assert!(scav_luck_2 > scav_luck_1);

            // Photocopier and Recycler produce no active modifiers
            game.players[0].special_cards = vec![SpecialCard::Photocopier, SpecialCard::Recycler];
            assert!(crate::api::view_game_state(&game, p0_id).modifiers.is_empty());
        }

        #[test]
        fn test_vending_machine_stocks_uncapped_uses_without_consuming_and_preserves_stock_on_discard() {
            let mut game = started_game();
            game.ctx.special_card_limit = 6;
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let mut events = Vec::new();

            // Receiving VendingMachine starts stock at 1 and does not create an active modifier
            give_special_card(SpecialCard::VendingMachine, 1, false, p0_id, &mut game, &mut events).unwrap();
            assert_eq!(game.special.vending_stock(p0_id), 1);
            assert!(game.player_has_usable_specials(&game.players[p0_idx]));
            assert!(crate::api::view_game_state(&game, p0_id).modifiers.is_empty());

            // Accumulates uncapped across hands and scales restock rate with additional copies
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            assert_eq!(game.special.vending_stock(p0_id), 2);

            give_special_card(SpecialCard::VendingMachine, 1, false, p0_id, &mut game, &mut events).unwrap();
            assert_eq!(game.special.vending_stock(p0_id), 3);
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            assert_eq!(game.special.vending_stock(p0_id), 5);

            // Discarding one copy keeps existing stock and lowers restock rate back to 1 per hand
            let turn_id = game.get_current_turn_player_id();
            let turn_idx = game.get_player_index(turn_id).unwrap();
            if turn_id != p0_id {
                game.player_move(turn_id, Call).unwrap();
            }
            let disc_idx = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::VendingMachine)
                .unwrap();
            game.player_move(p0_id, crate::Action::DiscardSpecial { card_index: disc_idx }).unwrap();
            assert_eq!(game.special.vending_stock(p0_id), 5);
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            assert_eq!(game.special.vending_stock(p0_id), 6);

            // Ensure p0 has SpecialRefunder to confirm VendingMachine usage does NOT trigger SpecialRefunder or CardMimic
            game.players[p0_idx].special_cards.push(SpecialCard::SpecialRefunder);
            let turn_after = game.get_current_turn_player_id();
            if turn_after != p0_id {
                let _ = game.player_move(turn_after, Call).unwrap();
            }
            assert_eq!(game.get_current_turn_player_id(), p0_id);

            let chips_before = game.players[p0_idx].chips;
            let cost = crate::special::vending_machine_cost(&game);
            let cards_before = game.players[p0_idx].special_cards.len();
            let stock_before = game.special.vending_stock(p0_id);
            let vending_slot = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::VendingMachine)
                .unwrap();

            let use_events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::VendingMachine,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();

            // Action event is private so opponents don't learn about hidden VendingMachine, while LoseChips & DealSpecial are public
            assert!(use_events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::Action { action: crate::Action::PlaySpecial { card: SpecialCard::VendingMachine, .. }, .. })
            }));
            let lose_idx = use_events
                .iter()
                .position(|e| {
                    e.actor_id == Some(p0_id)
                        && !e.private
                        && matches!(
                            e.action,
                            crate::MoveAction::LoseChips {
                                amount,
                                target_slot: Some(slot),
                            } if amount == cost && slot == vending_slot
                        )
                })
                .expect("VendingMachine use should emit public LoseChips event with target_slot");
            let deal_idx = use_events
                .iter()
                .position(|e| {
                    e.actor_id == Some(p0_id)
                        && matches!(
                            e.action,
                            crate::MoveAction::DealSpecial {
                                count: 1,
                                source_slot: Some(slot),
                            } if slot == vending_slot
                        )
                })
                .expect("VendingMachine use should emit DealSpecial event with source_slot");
            assert!(lose_idx < deal_idx, "LoseChips should precede DealSpecial");
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::LoseChips {
                    amount: cost,
                    target_slot: None,
                })
                .unwrap(),
                serde_json::json!({
                    "type": "loseChips",
                    "amount": cost,
                })
            );
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::LoseChips {
                    amount: cost,
                    target_slot: Some(vending_slot),
                })
                .unwrap(),
                serde_json::json!({
                    "type": "loseChips",
                    "amount": cost,
                    "targetSlot": vending_slot,
                })
            );
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::DealSpecial {
                    count: 1,
                    source_slot: None,
                })
                .unwrap(),
                serde_json::json!({
                    "type": "dealSpecial",
                    "count": 1,
                })
            );
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::DealSpecial {
                    count: 1,
                    source_slot: Some(vending_slot),
                })
                .unwrap(),
                serde_json::json!({
                    "type": "dealSpecial",
                    "count": 1,
                    "sourceSlot": vending_slot,
                })
            );

            assert_eq!(game.players[p0_idx].chips, chips_before - cost);
            assert_eq!(game.special.vending_stock(p0_id), stock_before - 1);
            assert_eq!(game.players[p0_idx].special_cards.len(), cards_before + 1);
            assert!(game.players[p0_idx].special_cards.contains(&SpecialCard::VendingMachine));
            assert!(!game.players[p0_idx].special_cards.last().unwrap().is_held());
            assert_eq!(game.special.last_played_consumable, None);

            // Rejects when slots are full
            while game.players[p0_idx].special_cards.len() < game.ctx.special_card_limit {
                game.players[p0_idx].special_cards.push(SpecialCard::ChipBoost);
            }
            assert!(!crate::special::can_use_vending_machine(&game, p0_idx));
            let full_err = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::VendingMachine,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap_err();
            assert_eq!(full_err, GameError::SpecialCardsFull);

            // Rejects when out of chips or out of stock
            game.players[p0_idx].special_cards = vec![SpecialCard::VendingMachine];
            game.players[p0_idx].chips = cost - 1;
            assert!(!game.player_has_usable_specials(&game.players[p0_idx]));
            assert_eq!(
                game.player_move(
                    p0_id,
                    PlaySpecial { card: SpecialCard::VendingMachine, target_id: None, card_index: None, slot_index: None }
                ).unwrap_err(),
                GameError::NotEnoughChips
            );

            game.players[p0_idx].chips = 500;
            game.special.set_vending_stock(p0_id, 0);
            assert!(!game.player_has_usable_specials(&game.players[p0_idx]));
            assert_eq!(
                game.player_move(
                    p0_id,
                    PlaySpecial { card: SpecialCard::VendingMachine, target_id: None, card_index: None, slot_index: None }
                ).unwrap_err(),
                GameError::VendingOutOfStock
            );
            let _ = turn_idx;
        }

        #[test]
        fn test_omniscient_eye_reveals_all_active_hole_cards_and_redraw_hides_again() {
            let mut game = started_players_game(3);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let p2_id = game.players[2].id;

            // Fold p2 before OmniscientEye is used
            game.players[2].folded = true;
            if game.get_current_turn_player_id() == p2_id {
                game.advance_turn_index(&mut Vec::new());
            }

            let actor_id = game.get_current_turn_player_id();
            let actor_idx = game.get_player_index(actor_id).unwrap();
            game.players[actor_idx].special_cards = vec![SpecialCard::OmniscientEye, SpecialCard::RedrawHand];

            let mod_count_before = game.special.active_modifiers().len();
            let events = game
                .player_move(
                    actor_id,
                    PlaySpecial {
                        card: SpecialCard::OmniscientEye,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();

            // No lingering modifier added
            assert_eq!(game.special.active_modifiers().len(), mod_count_before);

            // Both active players' hole cards are visible to everyone; folded p2 stays hidden
            let p0_view = crate::api::view_game_state(&game, p0_id);
            let p1_view = crate::api::view_game_state(&game, p1_id);
            assert!(p0_view.players[1].hole_cards.iter().all(|c| matches!(c, crate::api::CardView::Visible { .. })));
            assert!(p1_view.players[0].hole_cards.iter().all(|c| matches!(c, crate::api::CardView::Visible { .. })));
            assert!(p0_view.players[2].hole_cards.iter().all(|c| matches!(c, crate::api::CardView::Hidden)));
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e.action, crate::MoveAction::RevealCard { target_id, .. } if target_id == p0_id || target_id == p1_id))
                    .count(),
                4
            );

            // RedrawHand hides the redrawn hole cards from opponents again
            game.player_move(
                actor_id,
                PlaySpecial {
                    card: SpecialCard::RedrawHand,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            let other_id = if actor_id == p0_id { p1_id } else { p0_id };
            let other_view_after_redraw = crate::api::view_game_state(&game, other_id);
            assert!(
                other_view_after_redraw.players[actor_idx]
                    .hole_cards
                    .iter()
                    .all(|c| matches!(c, crate::api::CardView::Hidden))
            );
        }

        #[test]
        fn test_draft_star_preflop_only_adds_pot_bonus_and_boosts_draft_luck() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[1 - p0_idx].id;

            game.players[p0_idx].special_cards = vec![SpecialCard::DraftStar, SpecialCard::DraftStar];
            assert_eq!(game.round, Round::Preflop);
            assert!(game.player_has_usable_specials(&game.players[p0_idx]));

            let bonus = crate::special::draft_star_pot_bonus(&game);
            assert!(bonus > 0);
            assert!((game.special.draft_luck_multiplier() - 1.0).abs() < 1e-9);

            // Play two DraftStars preflop -> pot bonus + stackable +100% + +100% draft luck boost
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DraftStar,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.pots[0].amount, bonus);
            assert!((game.special.draft_luck_multiplier() - 2.0).abs() < 1e-9);

            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::DraftStar,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert_eq!(game.pots[0].amount, bonus * 2);
            assert!((game.special.draft_luck_multiplier() - 3.0).abs() < 1e-9);

            // Publicly visible modifier
            let opp_view = crate::api::view_game_state(&game, p1_id);
            assert!(opp_view.modifiers.iter().any(|m| {
                m.id == "modifier-draft_luck_boost-0" && m.name == "Draft Star (+200%)"
            }));

            // Advance to Flop: DraftStar must fail with PreflopOnly
            let pot_after_preflop = game.pots[0].amount;
            game.player_move(p0_id, Call).unwrap();
            game.player_move(p1_id, Call).unwrap();
            assert_eq!(game.round, Round::Flop);

            let flop_actor = game.get_current_turn_player_id();
            let flop_idx = game.get_player_index(flop_actor).unwrap();
            game.players[flop_idx].special_cards = vec![SpecialCard::DraftStar];
            assert!(!game.player_has_usable_specials(&game.players[flop_idx]));
            assert_eq!(
                game.player_move(
                    flop_actor,
                    PlaySpecial { card: SpecialCard::DraftStar, target_id: None, card_index: None, slot_index: None }
                ).unwrap_err(),
                GameError::PreflopOnly
            );

            // Fold remaining opponent so winner receives pot including DraftStar bonus
            let winner_id = game.players[1 - flop_idx].id;
            let winner_idx = 1 - flop_idx;
            let winner_chips_before = game.players[winner_idx].chips;
            let active_bets: i32 = game.players.iter().map(|p| p.round_bet).sum();
            game.player_move(flop_actor, Fold).unwrap();
            assert!(game.players[winner_idx].chips >= winner_chips_before + pot_after_preflop + active_bets);

            // Next hand clears DraftLuckBoost
            let mut ev = Vec::new();
            game.end_hand(&mut ev);
            game.start_new_hand(&mut ev);
            assert!((game.special.draft_luck_multiplier() - 1.0).abs() < 1e-9);
            let _ = winner_id;
        }

        #[test]
        fn test_card_mimic_copies_last_consumable_across_hands_and_ignores_self_and_held() {
            let mut game = started_game();
            game.ctx.special_card_limit = 3;
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[1 - p0_idx].id;
            let p1_idx = 1 - p0_idx;

            // Cannot use CardMimic when no consumable has been played yet
            game.players[p0_idx].special_cards = vec![SpecialCard::CardMimic];
            assert!(!game.player_has_usable_specials(&game.players[p0_idx]));
            assert_eq!(
                game.player_move(
                    p0_id,
                    PlaySpecial { card: SpecialCard::CardMimic, target_id: None, card_index: None, slot_index: None }
                ).unwrap_err(),
                GameError::NoCardToMimic
            );

            // Using active held VendingMachine must NOT populate last_played_consumable
            game.players[p0_idx].special_cards = vec![SpecialCard::VendingMachine];
            game.special.set_vending_stock(p0_id, 1);
            game.player_move(
                p0_id,
                PlaySpecial { card: SpecialCard::VendingMachine, target_id: None, card_index: None, slot_index: None }
            ).unwrap();
            assert_eq!(game.special.last_played_consumable, None);

            // Opponent plays ChipBoost; then hand ends -> CardMimic STILL remembers ChipBoost in next hand
            game.players[p0_idx].special_cards.clear();
            game.players[p1_idx].special_cards = vec![SpecialCard::ChipBoost];
            game.player_move(p0_id, Call).unwrap();
            game.player_move(
                p1_id,
                PlaySpecial { card: SpecialCard::ChipBoost, target_id: None, card_index: None, slot_index: None }
            ).unwrap();
            assert_eq!(game.special.last_played_consumable, Some(SpecialCard::ChipBoost));
            assert_eq!(
                crate::special::describe_card_in_draft(&game, SpecialCard::CardMimic).as_deref(),
                Some("Gain a copy of the last special card played (Chip Boost)")
            );

            let mut ev = Vec::new();
            game.end_hand(&mut ev);
            game.start_new_hand(&mut ev);

            let turn_id = game.get_current_turn_player_id();
            let turn_idx = game.get_player_index(turn_id).unwrap();
            // Full hand (3/3): CardMimic replaces itself cleanly without overflowing or failing on full slots
            game.players[turn_idx].special_cards = vec![
                SpecialCard::RaiseBlock,
                SpecialCard::RaiseBlock,
                SpecialCard::CardMimic,
            ];
            let mimic_events = game
                .player_move(
                    turn_id,
                    PlaySpecial { card: SpecialCard::CardMimic, target_id: None, card_index: None, slot_index: None },
                )
                .unwrap();
            assert_eq!(
                game.players[turn_idx].special_cards,
                vec![SpecialCard::RaiseBlock, SpecialCard::RaiseBlock, SpecialCard::ChipBoost]
            );
            assert!(mimic_events.iter().any(|e| {
                e.actor_id == Some(turn_id)
                    && e.private
                    && matches!(
                        e.action,
                        crate::MoveAction::Action {
                            action: PlaySpecial {
                                card: SpecialCard::CardMimic,
                                slot_index: Some(2),
                                ..
                            },
                            ..
                        }
                    )
            }));
            assert!(mimic_events.iter().any(|e| {
                e.actor_id == Some(turn_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::ReplaceSpecial { index: 2 })
            }));
            assert!(!mimic_events.iter().any(|e| matches!(e.action, crate::MoveAction::DealSpecial { .. })));
            assert_eq!(
                serde_json::to_value(&crate::MoveAction::ReplaceSpecial { index: 2 }).unwrap(),
                serde_json::json!({ "type": "replaceSpecial", "index": 2 })
            );
            // Playing CardMimic does NOT overwrite last_played_consumable with CardMimic
            assert_eq!(game.special.last_played_consumable, Some(SpecialCard::ChipBoost));

            // Duplicate CardMimic slots: playing slot 2 transforms slot 2 in place; mismatched slot rejects
            game.players[turn_idx].special_cards = vec![
                SpecialCard::CardMimic,
                SpecialCard::RaiseBlock,
                SpecialCard::CardMimic,
            ];
            assert_eq!(
                game.player_move(
                    turn_id,
                    PlaySpecial { card: SpecialCard::CardMimic, target_id: None, card_index: None, slot_index: Some(1) },
                ).unwrap_err(),
                GameError::CardIndexInvalid
            );
            let dup_mimic_events = game
                .player_move(
                    turn_id,
                    PlaySpecial { card: SpecialCard::CardMimic, target_id: None, card_index: None, slot_index: Some(2) },
                )
                .unwrap();
            assert_eq!(
                game.players[turn_idx].special_cards,
                vec![SpecialCard::CardMimic, SpecialCard::RaiseBlock, SpecialCard::ChipBoost]
            );
            assert!(dup_mimic_events.iter().any(|e| {
                e.actor_id == Some(turn_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::ReplaceSpecial { index: 2 })
            }));

            // Slot-based playback via JSON Action parsing removes the exact slot and logs slot_index
            game.players[turn_idx].special_cards = vec![
                SpecialCard::ChipBoost,
                SpecialCard::RaiseBlock,
                SpecialCard::ChipBoost,
            ];
            let parsed_action = crate::api::parse_action(r#"{"type":"playSpecial","card":"chip_boost","slotIndex":2}"#).unwrap();
            let slot_events = game.player_move(turn_id, parsed_action).unwrap();
            assert_eq!(
                game.players[turn_idx].special_cards,
                vec![SpecialCard::ChipBoost, SpecialCard::RaiseBlock]
            );
            assert!(slot_events.iter().any(|e| {
                e.actor_id == Some(turn_id)
                    && !e.private
                    && matches!(
                        e.action,
                        crate::MoveAction::Action {
                            action: PlaySpecial {
                                card: SpecialCard::ChipBoost,
                                slot_index: Some(2),
                                ..
                            },
                            ..
                        }
                    )
            }));

            // Game end clears last_played_consumable
            game.end_game();
            assert_eq!(game.special.last_played_consumable, None);
        }

        #[test]
        fn test_cowboy_hat_pays_on_showdown_only_stacks_additively_and_skips_folded_or_uncontested() {
            assert_eq!(SpecialCard::CowboyHat.rarity(), SpecialCardRarity::Rare);
            assert!(SpecialCard::CowboyHat.is_held());
            assert!(SpecialCard::CowboyHat.in_pool(CardPool::WinnerDraft));
            assert!(!SpecialCard::CowboyHat.in_pool(CardPool::Standard));

            // 1. Real showdown in 3-player game:
            //    - p0 (winner) holds 1 CowboyHat
            //    - p1 (loser reaching showdown) holds 2 CowboyHats + 1 IncomeBoost
            //    - p2 folds pre-flop while holding 1 CowboyHat (must NOT be paid)
            let mut game = Game::new();
            game.update_config(GameConfig {
                players: vec![
                    ConfigPlayer::Human { id: 0 },
                    ConfigPlayer::Human { id: 1 },
                    ConfigPlayer::Human { id: 2 },
                ],
                rng_seed: 7,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 3,
                deck_type: DeckType::Standard,
                max_players: 3,
                round_limit: 30,
                max_bet_multiplier: None,
            })
            .unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            game.players[0].special_cards = vec![SpecialCard::CowboyHat];
            game.players[1].special_cards = vec![
                SpecialCard::CowboyHat,
                SpecialCard::CowboyHat,
                SpecialCard::IncomeBoost,
            ];
            game.players[2].special_cards = vec![SpecialCard::CowboyHat];

            // Fix hole cards so player 0 beats player 1 cleanly at showdown regardless of board
            game.players[0].cards = vec![ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            game.players[1].cards = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];

            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let p2_id = game.players[2].id;
            let single_hat = crate::special::cowboy_hat_payout(&game);
            assert!(single_hat > 0);
            let expected_p0_hat = crate::special::apply_chip_gain_multiplier(&game, 0, single_hat);
            let expected_p1_hat = crate::special::apply_chip_gain_multiplier(&game, 1, 2 * single_hat);
            assert!(expected_p1_hat > 2 * expected_p0_hat);

            // Fold p2 pre-flop while calling p0/p1 to level bets
            let mut steps = 0;
            while game.round == Round::Preflop && steps < 10 {
                let actor = game.get_current_turn_player_id();
                if actor == p2_id {
                    game.player_move(actor, Fold).unwrap();
                } else {
                    game.player_move(actor, Call).unwrap();
                }
                steps += 1;
            }
            assert!(game.players[2].folded);
            assert_eq!(game.round, Round::Flop);

            // Check through Flop, Turn, and River until Showdown resolves
            let p0_chips_before_river_end = game.players[0].chips;
            let p1_chips_before_river_end = game.players[1].chips;
            let p2_chips_after_fold = game.players[2].chips;
            let pot_before_showdown: i32 =
                game.pots.iter().map(|p| p.amount).sum::<i32>() + game.round_pool;

            let mut showdown_events = Vec::new();
            let mut safety = 0;
            while game.round != Round::Showdown && safety < 20 {
                let actor = game.get_current_turn_player_id();
                let ev = game.player_move(actor, Call).unwrap();
                showdown_events.extend(ev);
                safety += 1;
            }
            assert_eq!(game.round, Round::Showdown);

            // Non-folded p0 (winner) gets pot + 1x CowboyHat; non-folded p1 (loser) gets 2x CowboyHat + IncomeBoost; folded p2 gets nothing
            assert_eq!(
                game.players[0].chips,
                p0_chips_before_river_end + pot_before_showdown + expected_p0_hat
            );
            assert_eq!(game.players[1].chips, p1_chips_before_river_end + expected_p1_hat);
            assert_eq!(game.players[2].chips, p2_chips_after_fold);

            assert!(showdown_events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount,
                            after_showdown: true
                        } if amount == expected_p0_hat
                    )
            }));
            assert!(showdown_events.iter().any(|e| {
                e.actor_id == Some(p1_id)
                    && matches!(
                        e.action,
                        crate::MoveAction::GainChips {
                            amount,
                            after_showdown: true
                        } if amount == expected_p1_hat
                    )
            }));
            assert!(!showdown_events.iter().any(|e| e.actor_id == Some(p2_id)));

            // 2. AnteUp increases CowboyHat payout proportionally
            let mut end_ev = Vec::new();
            game.start_new_hand(&mut end_ev);
            let turn_id = game.get_current_turn_player_id();
            let turn_idx = game.get_player_index(turn_id).unwrap();
            game.players[turn_idx].special_cards.push(SpecialCard::AnteUp);
            game.player_move(
                turn_id,
                PlaySpecial {
                    card: SpecialCard::AnteUp,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            )
            .unwrap();
            assert!(crate::special::cowboy_hat_payout(&game) > single_hat);

            // 3. Uncontested fold win does NOT trigger CowboyHat (player did not reach showdown)
            let mut fold_game = started_game();
            let f0_id = fold_game.get_current_turn_player_id();
            let f0_idx = fold_game.get_player_index(f0_id).unwrap();
            let f1_id = fold_game.players[1 - f0_idx].id;
            fold_game.players[f0_idx].special_cards = vec![SpecialCard::CowboyHat];
            let f0_chips_before = fold_game.players[f0_idx].chips;
            let uncontested_pot: i32 =
                fold_game.pots.iter().map(|p| p.amount).sum::<i32>() + fold_game.round_pool;

            fold_game.player_move(f0_id, Call).unwrap();
            let additional_bet = fold_game.players[f0_idx].chips - f0_chips_before;
            let total_pot_after_call = uncontested_pot - additional_bet;
            let f0_chips_after_call = fold_game.players[f0_idx].chips;

            let fold_events = fold_game.player_move(f1_id, Fold).unwrap();
            assert_eq!(fold_game.round, Round::Showdown);
            assert_eq!(fold_game.players[f0_idx].chips, f0_chips_after_call + total_pot_after_call);
            assert!(!fold_events.iter().any(|e| {
                matches!(
                    e.action,
                    crate::MoveAction::GainChips {
                        after_showdown: true,
                        ..
                    }
                )
            }));
        }

        #[test]
        fn test_special_refunder_refunds_played_card_and_stacks_multiplicatively() {
            let mut game = started_game();
            game.ctx.special_card_limit = 8;
            let p0_id = game.players[0].id;

            let trials = 400;
            let mut hits_1 = 0usize;
            for _ in 0..trials {
                game.players[0].special_cards = vec![SpecialCard::SpecialRefunder, SpecialCard::ChipBoost];
                let mut events = Vec::new();
                SpecialCard::ChipBoost
                    .use_card(p0_id, None, None, None, &mut game, &mut events)
                    .unwrap();
                if game.players[0].special_cards.contains(&SpecialCard::ChipBoost) {
                    assert!(events.iter().any(|e| {
                        e.actor_id == Some(p0_id)
                            && matches!(e.action, crate::MoveAction::DealSpecial { count: 1, .. })
                    }));
                    hits_1 += 1;
                }
            }

            let mut hits_3 = 0usize;
            for _ in 0..trials {
                game.players[0].special_cards = vec![
                    SpecialCard::SpecialRefunder,
                    SpecialCard::SpecialRefunder,
                    SpecialCard::SpecialRefunder,
                    SpecialCard::ChipBoost,
                ];
                let mut events = Vec::new();
                SpecialCard::ChipBoost
                    .use_card(p0_id, None, None, None, &mut game, &mut events)
                    .unwrap();
                if game.players[0].special_cards.contains(&SpecialCard::ChipBoost) {
                    hits_3 += 1;
                }
            }

            assert!(
                hits_3 > hits_1 && hits_1 > 0,
                "3 SpecialRefunders should refund strictly more often than 1: {hits_3} vs {hits_1}"
            );

            // Returning a used card still succeeds even when the player is over special_card_limit
            game.ctx.special_card_limit = 2;
            let mut hits_over_limit = 0usize;
            for _ in 0..40 {
                game.players[0].special_cards = vec![
                    SpecialCard::SpecialRefunder,
                    SpecialCard::SpecialRefunder,
                    SpecialCard::SpecialRefunder,
                    SpecialCard::ChipBoost,
                ];
                let mut events = Vec::new();
                SpecialCard::ChipBoost
                    .use_card(p0_id, None, None, None, &mut game, &mut events)
                    .unwrap();
                if game.players[0].special_cards.contains(&SpecialCard::ChipBoost) {
                    assert_eq!(game.players[0].special_cards.len(), 4);
                    hits_over_limit += 1;
                } else {
                    assert_eq!(game.players[0].special_cards.len(), 3);
                }
            }
            assert!(
                hits_over_limit > 0,
                "SpecialRefunder should return the played card even when over special_card_limit"
            );
        }

        #[test]
        fn test_electromagnet_passive_luck_and_discard_boost_persists_until_end_of_next_round() {
            let mut game = started_game();
            game.ctx.special_card_limit = 8;
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[1 - p0_idx].id;

            // Measure 1 vs 2 Electromagnet passive luck dynamically
            game.players[p0_idx].special_cards = vec![SpecialCard::Electromagnet];
            let passive_1 = crate::special::player_luck_multiplier(&game, p0_id) - 1.0;
            assert!(passive_1 > 0.0);

            game.players[p0_idx].special_cards = vec![
                SpecialCard::Electromagnet,
                SpecialCard::Electromagnet,
                SpecialCard::ChipBoost,
                SpecialCard::PotMult,
                SpecialCard::RankBoost,
            ];
            let passive_2 = crate::special::player_luck_multiplier(&game, p0_id) - 1.0;
            assert!((passive_2 - 2.0 * passive_1).abs() < 1e-6);

            // Hand 1 discard #1 -> positive boost d_single
            let boost_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::ChipBoost)
                .unwrap();
            game.player_move(
                p0_id,
                crate::Action::DiscardSpecial {
                    card_index: boost_pos,
                },
            )
            .unwrap();
            let d_single = crate::special::player_luck_multiplier(&game, p0_id) - (1.0 + passive_2);
            assert!(d_single > 0.0);

            // Hand 1 discard #2 -> stacks additively into the same Hand 1 boost
            let pot_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::PotMult)
                .unwrap();
            game.player_move(
                p0_id,
                crate::Action::DiscardSpecial {
                    card_index: pot_pos,
                },
            )
            .unwrap();
            let after_discard_2 = crate::special::player_luck_multiplier(&game, p0_id);
            assert!((after_discard_2 - (1.0 + passive_2 + 2.0 * d_single)).abs() < 1e-6);

            // Compacted into a single held electromagnet modifier visible only to the holder
            let p0_view = crate::api::view_game_state(&game, p0_id);
            let p1_view = crate::api::view_game_state(&game, p1_id);
            let expected_pct_h1 = ((passive_2 + 2.0 * d_single) * 100.0).round() as usize;
            let held_em_h1 = p0_view
                .modifiers
                .iter()
                .filter(|m| m.id == "modifier-held_electromagnet-0")
                .collect::<Vec<_>>();
            assert_eq!(held_em_h1.len(), 1);
            assert_eq!(held_em_h1[0].name, format!("Electromagnet (+{}%)", expected_pct_h1));
            assert_eq!(held_em_h1[0].icon, "electromagnet_active");
            assert!(held_em_h1[0].is_held);
            assert!(!p0_view.modifiers.iter().any(|m| m.id.starts_with("modifier-electromagnet_boost")));
            assert!(!p1_view.modifiers.iter().any(|m| m.id.contains("electromagnet")));

            // End Hand 1 -> boost MUST persist through Hand 2 ("until the end of the next round")
            let mut events = Vec::new();
            game.end_hand(&mut events);
            assert!((crate::special::player_luck_multiplier(&game, p0_id) - (1.0 + passive_2 + 2.0 * d_single)).abs() < 1e-6);

            // Discard in Hand 2 -> adds an independent boost without refreshing Hand 1's expiry,
            // while still compacting into one held electromagnet modifier
            game.start_new_hand(&mut events);
            game.turn_index = p0_idx;
            game.players[p0_idx].acted = false;
            game.players[p0_idx].turn_ended = false;
            game.players[p0_idx].folded = false;
            let rank_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::RankBoost)
                .unwrap();
            game.player_move(
                p0_id,
                crate::Action::DiscardSpecial {
                    card_index: rank_pos,
                },
            )
            .unwrap();
            assert!((crate::special::player_luck_multiplier(&game, p0_id) - (1.0 + passive_2 + 3.0 * d_single)).abs() < 1e-6);
            let p0_view_h2 = crate::api::view_game_state(&game, p0_id);
            let expected_pct_h2 = ((passive_2 + 3.0 * d_single) * 100.0).round() as usize;
            let em_h2 = p0_view_h2
                .modifiers
                .iter()
                .find(|m| m.id == "modifier-held_electromagnet-0")
                .unwrap();
            assert_eq!(em_h2.name, format!("Electromagnet (+{}%)", expected_pct_h2));
            assert_eq!(em_h2.icon, "electromagnet_active");
            assert!(!p0_view_h2.modifiers.iter().any(|m| m.id.starts_with("modifier-electromagnet_boost")));

            // End Hand 2 -> Hand 1's 2*d_single boost expires, while Hand 2's d_single remains for Hand 3
            game.end_hand(&mut events);
            assert!((crate::special::player_luck_multiplier(&game, p0_id) - (1.0 + passive_2 + d_single)).abs() < 1e-6);
            let p0_view_after_h2 = crate::api::view_game_state(&game, p0_id);
            let expected_pct_after_h2 = ((passive_2 + d_single) * 100.0).round() as usize;
            let em_after_h2 = p0_view_after_h2
                .modifiers
                .iter()
                .find(|m| m.id == "modifier-held_electromagnet-0")
                .unwrap();
            assert_eq!(em_after_h2.name, format!("Electromagnet (+{}%)", expected_pct_after_h2));
            assert_eq!(em_after_h2.icon, "electromagnet_active");

            // End Hand 3 -> Hand 2's boost expires, leaving only passive luck
            game.end_hand(&mut events);
            assert!((crate::special::player_luck_multiplier(&game, p0_id) - (1.0 + passive_2)).abs() < 1e-6);
            let p0_view_after_h3 = crate::api::view_game_state(&game, p0_id);
            let expected_pct_after_h3 = (passive_2 * 100.0).round() as usize;
            let em_after_h3 = p0_view_after_h3
                .modifiers
                .iter()
                .find(|m| m.id == "modifier-held_electromagnet-0")
                .unwrap();
            assert_eq!(em_after_h3.name, format!("Electromagnet (+{}%)", expected_pct_after_h3));
            assert_eq!(em_after_h3.icon, "electromagnet");
            assert!(!p0_view_after_h3.modifiers.iter().any(|m| m.id.starts_with("modifier-electromagnet_boost")));

            // Discarding the last held Electromagnet after gaining a boost keeps one fallback boost modifier
            let mut fallback_game = started_game();
            fallback_game.ctx.special_card_limit = 8;
            let f0_id = fallback_game.get_current_turn_player_id();
            let f0_idx = fallback_game.get_player_index(f0_id).unwrap();
            let f1_id = fallback_game.players[1 - f0_idx].id;
            fallback_game.players[f0_idx].special_cards = vec![SpecialCard::Electromagnet, SpecialCard::ChipBoost];
            fallback_game
                .player_move(f0_id, crate::Action::DiscardSpecial { card_index: 1 })
                .unwrap();
            let d_fallback = crate::special::player_luck_multiplier(&fallback_game, f0_id) - (1.0 + passive_1);
            fallback_game
                .player_move(f0_id, crate::Action::DiscardSpecial { card_index: 0 })
                .unwrap();
            let f0_view = crate::api::view_game_state(&fallback_game, f0_id);
            let f1_view = crate::api::view_game_state(&fallback_game, f1_id);
            assert!(!f0_view.modifiers.iter().any(|m| m.id == "modifier-held_electromagnet-0"));
            let fallback_mods: Vec<_> = f0_view
                .modifiers
                .iter()
                .filter(|m| m.id.starts_with("modifier-electromagnet_boost"))
                .collect();
            assert_eq!(fallback_mods.len(), 1);
            assert_eq!(fallback_mods[0].name, format!("Electromagnet (+{}%)", (d_fallback * 100.0).round() as usize));
            assert_eq!(fallback_mods[0].icon, "electromagnet_active");
            assert!(!fallback_mods[0].is_held);
            assert!(!f1_view.modifiers.iter().any(|m| m.id.contains("electromagnet")));

            // Discarding the only held Electromagnet does not trigger itself
            let mut solo_game = started_game();
            let s0_id = solo_game.get_current_turn_player_id();
            let s0_idx = solo_game.get_player_index(s0_id).unwrap();
            solo_game.players[s0_idx].special_cards = vec![SpecialCard::Electromagnet];
            solo_game
                .player_move(s0_id, crate::Action::DiscardSpecial { card_index: 0 })
                .unwrap();
            assert!((crate::special::player_luck_multiplier(&solo_game, s0_id) - 1.0).abs() < 1e-6);
            assert!(
                !crate::api::view_game_state(&solo_game, s0_id)
                    .modifiers
                    .iter()
                    .any(|m| m.id.contains("electromagnet"))
            );
        }

        #[test]
        fn test_recycler_consumable_only_same_rarity_once_per_round_and_stacks_additively() {
            let mut game = started_game();
            game.ctx.special_card_limit = 10;
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[1 - p0_idx].id;

            game.players[p0_idx].special_cards = vec![
                SpecialCard::Recycler,
                SpecialCard::IncomeBoost, // Held (must NOT trigger Recycler)
                SpecialCard::ChipBoost,   // Uncommon consumable
                SpecialCard::PotMult,     // Rare consumable
                SpecialCard::ExtraSlot,   // Legendary consumable
            ];

            // Before discarding: 1 recycle remaining to holder, Recycler creates no modifier, description shows (1 remaining)
            let p0_before = crate::api::view_game_state(&game, p0_id);
            let p1_before = crate::api::view_game_state(&game, p1_id);
            assert!(
                p0_before
                    .modifiers
                    .iter()
                    .all(|m| m.id == "modifier-held_income_boost-0"),
                "Recycler should not create any modifier effect"
            );
            assert_eq!(crate::special::player_recycles_remaining(&game, p0_idx), 1);
            assert!(matches!(
                &p0_before.players[p0_idx].special_cards[0],
                crate::api::CardView::Visible { value, description: Some(desc) }
                    if value == "recycler" && desc.contains("(1 remaining)")
            ));
            assert!(p1_before.players[p0_idx].special_cards.iter().all(|c| matches!(c, crate::api::CardView::Hidden)));

            // Discarding a Held card (IncomeBoost) does NOT trigger Recycler and keeps its charge
            let held_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::IncomeBoost)
                .unwrap();
            game.player_move(p0_id, crate::Action::DiscardSpecial { card_index: held_pos })
                .unwrap();
            assert_eq!(
                game.players[p0_idx]
                    .special_cards
                    .iter()
                    .copied()
                    .filter(|&c| c != SpecialCard::Discard)
                    .collect::<Vec<_>>(),
                vec![
                    SpecialCard::Recycler,
                    SpecialCard::ChipBoost,
                    SpecialCard::PotMult,
                    SpecialCard::ExtraSlot,
                ]
            );
            assert_eq!(crate::special::player_recycles_remaining(&game, p0_idx), 1);

            // Discarding Uncommon consumable (ChipBoost) replaces slot in place with 1 Uncommon consumable != ChipBoost
            let chip_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::ChipBoost)
                .unwrap();
            let res1 = game
                .player_move(p0_id, crate::Action::DiscardSpecial { card_index: chip_pos })
                .unwrap();
            assert!(res1.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::Action { action: crate::Action::DiscardSpecial { card_index }, .. } if card_index == chip_pos)
            }));
            assert!(res1.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::ReplaceSpecial { index } if index == chip_pos)
            }));
            assert!(!res1.iter().any(|e| matches!(e.action, crate::MoveAction::DealSpecial { .. })));
            let drawn_uncommon = game.players[p0_idx].special_cards[chip_pos];
            assert_eq!(drawn_uncommon.rarity(), SpecialCardRarity::Uncommon);
            assert!(drawn_uncommon.is_consumable());
            assert_ne!(drawn_uncommon, SpecialCard::ChipBoost);
            assert_eq!(crate::special::player_recycles_remaining(&game, p0_idx), 0);

            // 2nd consumable discard in same hand -> Recycler is already used, grants 0 cards and emits public discard
            let pot_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::PotMult)
                .unwrap();
            let expected_after_h1_second = game.players[p0_idx]
                .special_cards
                .iter()
                .filter(|&&c| c != SpecialCard::PotMult && c != SpecialCard::Discard)
                .count();
            let res2 = game
                .player_move(p0_id, crate::Action::DiscardSpecial { card_index: pot_pos })
                .unwrap();
            assert!(res2.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && !e.private
                    && matches!(e.action, crate::MoveAction::Action { action: crate::Action::DiscardSpecial { card_index }, .. } if card_index == pot_pos)
            }));
            assert_eq!(
                game.players[p0_idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c != SpecialCard::Discard)
                    .count(),
                expected_after_h1_second
            );

            // Hand 2: resets charge; put Rare (PotMult) back and discard it -> Rare consumable != PotMult in place
            let mut events = Vec::new();
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            game.turn_index = p0_idx;
            game.players[p0_idx].acted = false;
            game.players[p0_idx].turn_ended = false;
            game.players[p0_idx].folded = false;
            game.players[p0_idx].special_cards.push(SpecialCard::PotMult);
            assert_eq!(crate::special::player_recycles_remaining(&game, p0_idx), 1);
            let pot_pos_h2 = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::PotMult)
                .unwrap();
            game.player_move(p0_id, crate::Action::DiscardSpecial { card_index: pot_pos_h2 })
                .unwrap();
            let drawn_rare = game.players[p0_idx].special_cards[pot_pos_h2];
            assert_eq!(drawn_rare.rarity(), SpecialCardRarity::Rare);
            assert!(drawn_rare.is_consumable());
            assert_ne!(drawn_rare, SpecialCard::PotMult);

            // Hand 3: discarding Legendary consumable (ExtraSlot) -> Legendary consumable != ExtraSlot in place
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);
            game.turn_index = p0_idx;
            game.players[p0_idx].acted = false;
            game.players[p0_idx].turn_ended = false;
            game.players[p0_idx].folded = false;
            let extra_pos = game.players[p0_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::ExtraSlot)
                .unwrap();
            game.player_move(p0_id, crate::Action::DiscardSpecial { card_index: extra_pos })
                .unwrap();
            let drawn_legendary = game.players[p0_idx].special_cards[extra_pos];
            assert_eq!(drawn_legendary.rarity(), SpecialCardRarity::Legendary);
            assert!(drawn_legendary.is_consumable());
            assert_ne!(drawn_legendary, SpecialCard::ExtraSlot);

            // Multiple Recyclers stack by granting +1 recycle per hand per copy (always 1-for-1 in place)
            let mut multi_game = started_game();
            multi_game.ctx.special_card_limit = 8;
            let m0_id = multi_game.get_current_turn_player_id();
            let m0_idx = multi_game.get_player_index(m0_id).unwrap();
            multi_game.players[m0_idx].special_cards = vec![
                SpecialCard::Recycler,
                SpecialCard::Recycler,
                SpecialCard::ChipBoost,
                SpecialCard::PotMult,
            ];
            assert_eq!(crate::special::player_recycles_remaining(&multi_game, m0_idx), 2);
            let multi_res_1 = multi_game
                .player_move(m0_id, crate::Action::DiscardSpecial { card_index: 2 })
                .unwrap();
            assert!(multi_res_1.iter().any(|e| {
                e.actor_id == Some(m0_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::ReplaceSpecial { index: 2 })
            }));
            assert!(!multi_res_1.iter().any(|e| matches!(e.action, crate::MoveAction::DealSpecial { .. })));
            let recycled_1 = multi_game.players[m0_idx].special_cards[2];
            assert_eq!(recycled_1.rarity(), SpecialCardRarity::Uncommon);
            assert!(recycled_1.is_consumable() && recycled_1 != SpecialCard::ChipBoost);
            assert_eq!(multi_game.players[m0_idx].special_cards[3], SpecialCard::PotMult);
            assert_eq!(
                multi_game.players[m0_idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c != SpecialCard::Discard)
                    .count(),
                4
            );
            assert_eq!(crate::special::player_recycles_remaining(&multi_game, m0_idx), 1);

            let multi_res_2 = multi_game
                .player_move(m0_id, crate::Action::DiscardSpecial { card_index: 3 })
                .unwrap();
            assert!(multi_res_2.iter().any(|e| {
                e.actor_id == Some(m0_id)
                    && e.private
                    && matches!(e.action, crate::MoveAction::ReplaceSpecial { index: 3 })
            }));
            assert!(!multi_res_2.iter().any(|e| matches!(e.action, crate::MoveAction::DealSpecial { .. })));
            let recycled_2 = multi_game.players[m0_idx].special_cards[3];
            assert_eq!(recycled_2.rarity(), SpecialCardRarity::Rare);
            assert!(recycled_2.is_consumable() && recycled_2 != SpecialCard::PotMult);
            assert_eq!(
                multi_game.players[m0_idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c != SpecialCard::Discard)
                    .count(),
                4
            );
            assert_eq!(crate::special::player_recycles_remaining(&multi_game, m0_idx), 0);

            let multi_res_3 = multi_game
                .player_move(m0_id, crate::Action::DiscardSpecial { card_index: 2 })
                .unwrap();
            assert!(!multi_res_3.iter().any(|e| matches!(e.action, crate::MoveAction::ReplaceSpecial { .. })));
            assert_eq!(
                multi_game.players[m0_idx]
                    .special_cards
                    .iter()
                    .filter(|&&c| c != SpecialCard::Discard)
                    .count(),
                3
            );
            assert_eq!(crate::special::player_recycles_remaining(&multi_game, m0_idx), 0);

            // If player remains at/over capacity after discarding, Recycler neither draws nor consumes its charge
            let mut cap_game = started_game();
            cap_game.ctx.special_card_limit = 2;
            let c0_id = cap_game.get_current_turn_player_id();
            let c0_idx = cap_game.get_player_index(c0_id).unwrap();
            cap_game.players[c0_idx].special_cards = vec![
                SpecialCard::Recycler,
                SpecialCard::ChipBoost,
                SpecialCard::PotMult,
            ];
            cap_game
                .player_move(c0_id, crate::Action::DiscardSpecial { card_index: 1 })
                .unwrap();
            assert_eq!(
                cap_game.players[c0_idx]
                    .special_cards
                    .iter()
                    .copied()
                    .filter(|&c| c != SpecialCard::Discard)
                    .collect::<Vec<_>>(),
                vec![SpecialCard::Recycler, SpecialCard::PotMult]
            );
            assert_eq!(crate::special::player_recycles_remaining(&cap_game, c0_idx), 1);

            // Discarding the only held Recycler does not trigger itself
            let mut solo_game = started_game();
            let s0_id = solo_game.get_current_turn_player_id();
            let s0_idx = solo_game.get_player_index(s0_id).unwrap();
            solo_game.players[s0_idx].special_cards = vec![SpecialCard::Recycler];
            solo_game
                .player_move(s0_id, crate::Action::DiscardSpecial { card_index: 0 })
                .unwrap();
            assert!(solo_game.players[s0_idx]
                .special_cards
                .iter()
                .all(|&c| c == SpecialCard::Discard));
            assert_eq!(solo_game.special.recycler_uses_this_hand.get(&s0_id).copied().unwrap_or(0), 0);
        }

        #[test]
        fn test_special_spread_deals_three_to_user_and_one_to_other_active_players_bypassing_limit() {
            let mut game = Game::new();
            let config = GameConfig {
                players: vec![
                    ConfigPlayer::Human { id: 0 },
                    ConfigPlayer::Human { id: 1 },
                    ConfigPlayer::Human { id: 2 },
                ],
                rng_seed: 7,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 2,
                deck_type: DeckType::Standard,
                max_players: 3,
                round_limit: 50,
                max_bet_multiplier: None,
            };
            game.update_config(config).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = (p0_idx + 1) % 3;
            let p2_idx = (p0_idx + 2) % 3;
            let p1_id = game.players[p1_idx].id;
            let p2_id = game.players[p2_idx].id;

            game.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost, SpecialCard::SpecialSpread];
            game.players[p1_idx].special_cards = vec![SpecialCard::ChipBoost; 2];
            game.players[p2_idx].folded = true;

            let events = game
                .player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::SpecialSpread,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();

            assert!(events.iter().any(|e| {
                e.actor_id == Some(p0_id) && matches!(e.action, crate::MoveAction::DealSpecial { count: 3, .. })
            }));
            assert!(events.iter().any(|e| {
                e.actor_id == Some(p1_id) && matches!(e.action, crate::MoveAction::DealSpecial { count: 1, .. })
            }));
            assert!(!events.iter().any(|e| {
                e.actor_id == Some(p2_id) && matches!(e.action, crate::MoveAction::DealSpecial { .. })
            }));

            let p0_non_secret: Vec<SpecialCard> = game.players[p0_idx]
                .special_cards
                .iter()
                .copied()
                .filter(|&c| c != SpecialCard::Special)
                .collect();
            assert_eq!(p0_non_secret.len(), 4);
            assert!(p0_non_secret[1..].iter().all(|c| !c.is_held()));

            assert_eq!(game.players[p1_idx].special_cards.len(), 3);
            assert!(!game.players[p1_idx].special_cards[2].is_held());
            assert!(game.players[p2_idx].special_cards.is_empty());
        }

        #[test]
        fn test_player_turn_blocks_clear_on_force_remove_and_hand_end() {
            // 1. force_remove_player clears OnPlayerTurn modifiers owned by removed player
            let mut game = started_players_game(3);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].special_cards.push(SpecialCard::RaiseBlock);
            game.players[p0_idx].special_cards.push(SpecialCard::SpecialBlock);

            game.player_move(
                p0_id,
                PlaySpecial { card: SpecialCard::RaiseBlock, target_id: None, card_index: None, slot_index: None },
            ).unwrap();
            game.player_move(
                p0_id,
                PlaySpecial { card: SpecialCard::SpecialBlock, target_id: None, card_index: None, slot_index: None },
            ).unwrap();
            assert!(game.special.raises_blocked());
            assert!(game.special.specials_blocked());

            game.force_remove_player(p0_id).unwrap();
            assert!(!game.special.raises_blocked());
            assert!(!game.special.specials_blocked());

            // 2. end_hand expires OnPlayerTurn modifiers so they never leak to the next hand
            let mut hand_end_game = started_players_game(2);
            let h0_id = hand_end_game.get_current_turn_player_id();
            let h0_idx = hand_end_game.get_player_index(h0_id).unwrap();
            hand_end_game.players[h0_idx].special_cards.push(SpecialCard::RaiseBlock);
            hand_end_game.player_move(
                h0_id,
                PlaySpecial { card: SpecialCard::RaiseBlock, target_id: None, card_index: None, slot_index: None },
            ).unwrap();
            assert!(hand_end_game.special.raises_blocked());

            let mut events = Vec::new();
            hand_end_game.end_hand(&mut events);
            assert!(!hand_end_game.special.raises_blocked());
        }

        #[test]
        fn test_blackjack_allows_acted_non_folded_opponents_another_turn() {
            let mut game = started_players_game(3);
            assert_eq!(game.round, Round::Preflop);

            let first_id = game.get_current_turn_player_id();
            game.player_move(first_id, Raise { amount: 20 }).unwrap();
            let folded_id = game.get_current_turn_player_id();
            game.player_move(folded_id, Fold).unwrap();

            let third_id = game.get_current_turn_player_id();
            let third_idx = game.get_player_index(third_id).unwrap();
            game.players[third_idx].special_cards.push(SpecialCard::Blackjack);
            game.player_move(
                third_id,
                PlaySpecial { card: SpecialCard::Blackjack, target_id: None, card_index: None, slot_index: None },
            ).unwrap();

            let first_idx = game.get_player_index(first_id).unwrap();
            let folded_idx = game.get_player_index(folded_id).unwrap();
            assert!(!game.players[first_idx].acted);
            assert!(!game.players[first_idx].turn_ended);
            assert!(game.players[folded_idx].folded);

            // End third_id's turn and verify first_id gets another turn on Preflop
            game.player_move(third_id, Call).unwrap();
            assert_eq!(game.round, Round::Preflop);
            assert_eq!(game.get_current_turn_player_id(), first_id);

            // Finish Preflop -> Blackjack must not be playable on Flop or later streets
            game.player_move(first_id, Call).unwrap();
            assert_eq!(game.round, Round::Flop);
            let flop_id = game.get_current_turn_player_id();
            let flop_idx = game.get_player_index(flop_id).unwrap();
            game.players[flop_idx].special_cards.push(SpecialCard::Blackjack);
            assert!(!crate::special::can_play_card(&game, flop_idx, SpecialCard::Blackjack));
            let err = game
                .player_move(
                    flop_id,
                    PlaySpecial { card: SpecialCard::Blackjack, target_id: None, card_index: None, slot_index: None },
                )
                .unwrap_err();
            assert_eq!(err, crate::GameError::PreflopOnly);
        }

        #[test]
        fn test_vending_machine_zero_chip_guard_and_discard_stock_reset() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            let cost = crate::special::vending_machine_cost(&game);
            assert!(cost > 0);

            // Raise from p0 so p1 faces an unmatched bet (round_bet < game.bet)
            game.player_move(p0_id, Raise { amount: 40 }).unwrap();
            assert_eq!(game.get_current_turn_player_id(), p1_id);

            game.players[p1_idx].special_cards = vec![SpecialCard::VendingMachine];
            game.special.set_vending_stock(p1_id, 1);
            game.players[p1_idx].chips = cost;

            // Facing unmatched bet with chips == cost: cannot drop to 0 chips via VendingMachine
            assert!(!crate::special::can_use_vending_machine(&game, p1_idx));
            assert_eq!(
                game.player_move(
                    p1_id,
                    PlaySpecial { card: SpecialCard::VendingMachine, target_id: None, card_index: None, slot_index: None }
                ).unwrap_err(),
                GameError::NotEnoughChips
            );

            // Facing matched bet (round_bet == game.bet) with chips == cost: allowed
            game.players[p1_idx].round_bet = game.bet;
            assert!(crate::special::can_use_vending_machine(&game, p1_idx));
            game.player_move(
                p1_id,
                PlaySpecial { card: SpecialCard::VendingMachine, target_id: None, card_index: None, slot_index: None }
            ).unwrap();
            assert_eq!(game.players[p1_idx].chips, 0);

            // Discarding the last VendingMachine clears vending_stock
            game.special.set_vending_stock(p1_id, 2);
            let vm_idx = game.players[p1_idx]
                .special_cards
                .iter()
                .position(|&c| c == SpecialCard::VendingMachine)
                .unwrap();
            game.player_move(p1_id, crate::Action::DiscardSpecial { card_index: vm_idx }).unwrap();
            assert_eq!(game.special.vending_stock(p1_id), 0);
        }

        #[test]
        fn test_withdraw_bet_recalculates_highest_game_bet() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = 1 - p0_idx;
            let p1_id = game.players[p1_idx].id;

            game.player_move(p0_id, Raise { amount: 60 }).unwrap();
            let p0_round_bet = game.players[p0_idx].round_bet;
            assert_eq!(game.bet, p0_round_bet);

            game.player_move(p1_id, Raise { amount: 40 }).unwrap();
            let withdrawn_bet = game.bet;
            assert!(withdrawn_bet > p0_round_bet);

            let p1_idx = game.get_player_index(p1_id).unwrap();
            let mut events = Vec::new();
            let refund = crate::special::withdraw_bet(p1_id, p1_idx, &mut game, &mut events);
            assert_eq!(refund, withdrawn_bet);
            assert!(game.bet < withdrawn_bet);
            assert_eq!(game.bet, p0_round_bet);
        }

        #[test]
        fn test_give_multiple_vending_machines_grants_matching_stock() {
            let mut game = started_game();
            let p0_id = game.players[0].id;
            let mut events = Vec::new();
            give_special_card(SpecialCard::VendingMachine, 2, false, p0_id, &mut game, &mut events).unwrap();
            assert_eq!(game.special.vending_stock(p0_id), 2);
        }

        #[test]
        fn test_view_game_state_is_turn_false_in_room_and_game_end() {
            let mut game = Game::new();
            game.update_config(GameConfig {
                players: vec![ConfigPlayer::Human { id: 0 }, ConfigPlayer::Human { id: 1 }],
                rng_seed: 0,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 3,
                deck_type: DeckType::Standard,
                max_players: 2,
                round_limit: 1,
                max_bet_multiplier: None,
            }).unwrap();

            let room_view = crate::api::view_game_state(&game, 0);
            assert!(room_view.players.iter().all(|p| !p.is_turn));

            game.initialise().unwrap();
            game.start().unwrap();
            let mut events = Vec::new();
            game.end_hand(&mut events);
            assert_eq!(game.round, Round::GameEnd);

            let end_view = crate::api::view_game_state(&game, 0);
            assert!(end_view.players.iter().all(|p| !p.is_turn));
        }

        #[test]
        fn test_special_card_catalog_and_serde_roundtrip() {
            let catalog_json = crate::api::special_card_catalog_json();
            let entries: Vec<serde_json::Value> = serde_json::from_str(&catalog_json).unwrap();
            assert_eq!(entries.len(), ALL_SPECIAL_CARDS.len());

            for (card, entry) in ALL_SPECIAL_CARDS.iter().zip(entries.iter()) {
                let def = card.def();
                assert_eq!(entry["id"].as_str(), Some(def.id));
                assert_eq!(
                    serde_json::to_value(def.rarity).unwrap(),
                    entry["rarity"]
                );
                assert_eq!(
                    serde_json::to_value(def.target).unwrap(),
                    entry["target"]
                );
                assert_eq!(entry["isHeld"].as_bool(), Some(card.is_held()));
                assert_eq!(entry["isUsableHeld"].as_bool(), Some(card.is_usable_held()));

                let serialized = serde_json::to_string(card).unwrap();
                let roundtrip: SpecialCard = serde_json::from_str(&serialized).unwrap();
                assert_eq!(roundtrip, *card);
            }
        }

        #[test]
        fn test_parse_action_json_wire_contract() {
            use crate::Action;
            assert_eq!(
                crate::api::parse_action(r#"{"type":"call"}"#).unwrap(),
                Action::Call
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"fold"}"#).unwrap(),
                Action::Fold
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"timeout"}"#).unwrap(),
                Action::Timeout
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"raise","amount":40}"#).unwrap(),
                Action::Raise { amount: 40 }
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"discardSpecial","cardIndex":1}"#).unwrap(),
                Action::DiscardSpecial { card_index: 1 }
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"playSpecial","card":"hand_swap","targetId":2}"#).unwrap(),
                Action::PlaySpecial {
                    card: SpecialCard::HandSwap,
                    target_id: Some(2),
                    card_index: None,
                    slot_index: None,
                }
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"raise","amount":0}"#).unwrap_err(),
                GameError::InvalidAction
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"raise","amount":-10}"#).unwrap_err(),
                GameError::InvalidAction
            );
            assert_eq!(
                crate::api::parse_action("call").unwrap_err(),
                GameError::InvalidAction
            );
            assert_eq!(
                crate::api::parse_action(r#"{"type":"unknown"}"#).unwrap_err(),
                GameError::InvalidAction
            );
        }

        #[test]
        fn test_economy_cards_use_rounding() {
            let mut game = Game::new();
            game.update_config(GameConfig {
                players: vec![ConfigPlayer::Human { id: 0 }, ConfigPlayer::Human { id: 1 }],
                rng_seed: 7,
                blind_size: 15,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 5,
                deck_type: DeckType::Standard,
                max_players: 2,
                round_limit: 5,
                max_bet_multiplier: None,
            }).unwrap();
            game.initialise().unwrap();
            game.start().unwrap();

            // 15 * 2.5 = 37.5 -> rounds to 38; 15 * 7.5 = 112.5 -> rounds to 113
            assert_eq!(crate::special::chip_boost_payout(&game), 38);
            assert_eq!(crate::special::chip_gamble_payout(&game), 113);
            assert_eq!(crate::special::chip_stipend_payout(&game), 15);

            assert!(crate::special::describe_card_in_draft(&game, SpecialCard::ChipBoost).unwrap().contains("+38 chips"));
            assert!(crate::special::describe_card_in_draft(&game, SpecialCard::ChipGamble).unwrap().contains("+113 chips"));
            assert!(crate::special::describe_card_in_draft(&game, SpecialCard::ChipStipend).unwrap().contains("+15 chips"));

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost, SpecialCard::ChipGamble];

            let chips_before_boost = game.players[p0_idx].chips;
            game.player_move(p0_id, PlaySpecial {
                card: SpecialCard::ChipBoost,
                target_id: None,
                card_index: None,
                slot_index: Some(0),
            }).unwrap();
            assert_eq!(game.players[p0_idx].chips - chips_before_boost, 38);

            game.special.gamble_success_chance = 1.0;
            let chips_before_gamble = game.players[p0_idx].chips;
            game.player_move(p0_id, PlaySpecial {
                card: SpecialCard::ChipGamble,
                target_id: None,
                card_index: None,
                slot_index: Some(0),
            }).unwrap();
            assert_eq!(game.players[p0_idx].chips - chips_before_gamble, 113);
        }

        #[test]
        fn test_viewer_turn_actions_match_engine_rules() {
            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[1 - p0_idx].id;

            game.special.set_extra_special_capacity(p0_id, 2);
            game.players[p0_idx].special_cards = vec![
                SpecialCard::Recycler,
                SpecialCard::DraftStar,
                SpecialCard::CardMimic,
                SpecialCard::VendingMachine,
            ];
            game.special.set_vending_stock(p0_id, 0);

            let view = crate::api::view_game_state(&game, p0_id);
            let p0_view = view.players.iter().find(|p| p.id == p0_id).unwrap();
            let p1_view = view.players.iter().find(|p| p.id == p1_id).unwrap();

            assert!(p1_view.turn_actions.is_none());
            let actions = p0_view.turn_actions.as_ref().expect("viewer should receive turnActions");
            assert!(actions.can_raise);
            assert_eq!(actions.special_cards_usable, vec![false, true, false, false]);
            assert_eq!(actions.special_cards_recyclable, vec![false, true, true, false]);

            // After using DraftStar in preflop, CardMimic becomes usable
            game.player_move(p0_id, PlaySpecial {
                card: SpecialCard::DraftStar,
                target_id: None,
                card_index: None,
                slot_index: Some(1),
            }).unwrap();
            let view_after = crate::api::view_game_state(&game, p0_id);
            let actions_after = view_after.players.iter().find(|p| p.id == p0_id).unwrap().turn_actions.as_ref().unwrap();
            // Remaining: [Recycler, CardMimic, VendingMachine]
            assert_eq!(actions_after.special_cards_usable, vec![false, true, false]);

            // RaiseBlock sets can_raise to false
            game.players[p0_idx].special_cards.push(SpecialCard::RaiseBlock);
            let rb_slot = game.players[p0_idx].special_cards.len() - 1;
            game.player_move(p0_id, PlaySpecial {
                card: SpecialCard::RaiseBlock,
                target_id: None,
                card_index: None,
                slot_index: Some(rb_slot),
            }).unwrap();
            let view_blocked = crate::api::view_game_state(&game, p0_id);
            assert!(!view_blocked.players.iter().find(|p| p.id == p0_id).unwrap().turn_actions.as_ref().unwrap().can_raise);

            // SpecialBlock sets all special_cards_usable to false
            game.players[p0_idx].special_cards.push(SpecialCard::SpecialBlock);
            let sb_slot = game.players[p0_idx].special_cards.len() - 1;
            game.player_move(p0_id, PlaySpecial {
                card: SpecialCard::SpecialBlock,
                target_id: None,
                card_index: None,
                slot_index: Some(sb_slot),
            }).unwrap();
            let view_sb = crate::api::view_game_state(&game, p0_id);
            let sb_usable = &view_sb.players.iter().find(|p| p.id == p0_id).unwrap().turn_actions.as_ref().unwrap().special_cards_usable;
            assert!(sb_usable.iter().all(|&u| !u));
        }

        #[test]
        fn test_special_card_catalog_json_complete_and_valid() {
            let raw = crate::api::special_card_catalog_json();
            let entries: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();
            assert_eq!(entries.len(), ALL_SPECIAL_CARDS.len());

            for entry in &entries {
                let id = entry["id"].as_str().unwrap();
                let label = entry["label"].as_str().unwrap();
                let description = entry["description"].as_str().unwrap();
                let anim = entry["playAnimation"].as_str().unwrap();
                assert!(!id.is_empty());
                assert!(!label.is_empty(), "Empty label for {}", id);
                assert!(!description.is_empty(), "Empty description for {}", id);
                assert!(matches!(anim, "center" | "click" | "none"));
            }

            let anim_for = |card_id: &str| -> String {
                entries
                    .iter()
                    .find(|e| e["id"].as_str() == Some(card_id))
                    .unwrap()["playAnimation"]
                    .as_str()
                    .unwrap()
                    .to_string()
            };
            assert_eq!(anim_for("card_mimic"), "none");
            assert_eq!(anim_for("vending_machine"), "click");
            assert_eq!(anim_for("chip_boost"), "center");
            assert_eq!(anim_for("chip_sapling"), "none");
        }

        #[test]
        fn test_reveal_card_modifier_view_emits_player_placeholders_and_clears_on_hand_end() {
            let mut game = started_players_game(3);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players[(p0_idx + 1) % 3].id;
            let p2_id = game.players[(p0_idx + 2) % 3].id;

            game.players[p0_idx].special_cards = vec![SpecialCard::RevealCard];
            game.player_move(
                p0_id,
                PlaySpecial {
                    card: SpecialCard::RevealCard,
                    target_id: Some(p1_id),
                    card_index: Some(0),
                    slot_index: Some(0),
                },
            )
            .unwrap();

            let p0_view = crate::api::view_game_state(&game, p0_id);
            let p1_view = crate::api::view_game_state(&game, p1_id);
            let p2_view = crate::api::view_game_state(&game, p2_id);

            let p0_mod = p0_view.modifiers.iter().find(|m| m.id.starts_with("modifier-reveal_card-")).unwrap();
            assert!(p0_mod.description.starts_with(&format!("Revealed [[player:{}]]'s ", p1_id)));
            assert!(p0_mod.clears_on_hand_end);

            let p1_mod = p1_view.modifiers.iter().find(|m| m.id.starts_with("modifier-reveal_card-")).unwrap();
            assert!(p1_mod.description.contains(&format!("revealed by [[player:{}]]", p0_id)));
            assert!(p1_mod.clears_on_hand_end);

            assert!(!p2_view.modifiers.iter().any(|m| m.id.starts_with("modifier-reveal_card-")));
        }

        #[test]
        fn test_static_card_defs_cached_modifier_vars_and_special_state_resets() {
            for (i, &card) in crate::special::ALL_SPECIAL_CARDS.iter().enumerate() {
                assert_eq!(card as usize, i);
                assert!(std::ptr::eq(card.def(), card.def()));
            }

            let mut game = started_game();
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            assert!(!game.special.blackjack_active());
            assert!(!game.special.specials_blocked());
            assert!(!game.special.raises_blocked());
            assert!(game.special.invalidated_hands().is_empty());
            assert!((game.special.gamble_success_chance() - 0.9).abs() < 1e-9);

            game.players[p0_idx].special_cards = vec![
                SpecialCard::Blackjack,
                SpecialCard::RaiseBlock,
                SpecialCard::SpecialBlock,
                SpecialCard::InvalidateFlush,
                SpecialCard::ExtraSlot,
            ];
            for _ in 0..5 {
                let card = game.players[p0_idx].special_cards[0];
                let _ = card.use_card(p0_id, None, None, Some(0), &mut game, &mut Vec::new());
            }

            assert!(game.special.blackjack_active());
            assert!(game.special.raises_blocked());
            assert!(game.special.specials_blocked());
            assert_eq!(game.special.invalidated_hands(), &[crate::HandType::Flush]);
            assert_eq!(game.special.extra_special_capacity(p0_id), 1);

            game.special.modifiers.hand_ended();
            assert!(!game.special.blackjack_active());
            assert!(game.special.invalidated_hands().is_empty());

            game.end_game();
            assert_eq!(game.special.extra_special_capacity(p0_id), 0);
            assert!((game.special.gamble_success_chance() - 0.9).abs() < 1e-9);

            game.initialise().unwrap();
            assert_eq!(game.special.extra_special_capacity(p0_id), 0);
            assert!((game.special.gamble_success_chance() - 0.9).abs() < 1e-9);
        }
    }

    #[cfg(test)]
    mod game_tests {
        use crate::Action::{Raise, Call, Fold, PlaySpecial};
        use crate::api::view_game_state;
        use crate::ai::{AI, AIType};
        use crate::{Action, ConfigPlayer, DeckType, Game, GameConfig, GameError, MoveAction, MoveEvent, PlayerType, Round, SpecialCard};
        use crate::poker::*;
        use crate::special::*;

        fn get_configured_started_game(player_count: usize, bot_count: usize) -> Game {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(player_count, bot_count));
            let _ = game.initialise();
            let _ = game.start();

            game
        }

        fn create_valid_config(player_count: usize, bot_count: usize) -> GameConfig {
            let mut players = Vec::with_capacity(player_count + bot_count);

            for id in 0..player_count {
                players.push(ConfigPlayer::Human { id });
            }

            for offset in 0..bot_count {
                players.push(ConfigPlayer::Bot {
                    id: player_count + offset,
                    ai_type: AIType::Smart,
                });
            }

            GameConfig { 
                players, 
                rng_seed: 0, 
                blind_size: 20, 
                min_raise: 10, 
                starting_chips: 1000, 
                special_card_limit: 3, 
                deck_type: DeckType::Standard, 
                max_players: player_count + bot_count, 
                round_limit: 30,
                max_bet_multiplier: None,
            }
        }

        fn first_hand_beats_second_hand(first_hand: Vec<ExpandedCard>, second_hand: Vec<ExpandedCard>) -> bool {
            let mut game = get_configured_started_game(2, 0);

            let (p1_id, p2_id) = (game.players[0].id as i32, game.players[1].id as i32);

            // preflop
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            // flop
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            // river
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            // turn
            game.community.clear();

            let p1_idx = game.get_player_index(p1_id as usize).unwrap();
            game.players[p1_idx].cards = first_hand;

            let p2_idx = game.get_player_index(p2_id as usize).unwrap();
            game.players[p2_idx].cards = second_hand;

            make_move_and_end_turn(Raise { amount: 10000 }, game.players[game.turn_index].id, &mut game);
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);

            game.players[p1_idx].chips == game.ctx.starting_chips * 2 && game.players[p2_idx].chips == 0
        }

        fn make_move_and_end_turn(player_move: Action, player_id: usize, game: &mut Game) {
            let _ = game.player_move(player_id, player_move);
        }

        #[test]
        fn test_game_creation_and_config_update() {
            let mut game = Game::new();
            assert_eq!(game.round, Round::Room);

            let config = create_valid_config(2, 0);
            let err = game.update_config(config);
            assert!(err.is_ok());
        }

        #[test]
        fn test_initialise_transition() {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(2, 2));

            let _ =game.initialise();
            assert_eq!(game.round, Round::Preround);

            let state = view_game_state(&game, 0);
            let players = state.players;

            assert_eq!(players.len(), 4);
            for player in players {
                assert_eq!(player.chips, 1000);
                assert_eq!(player.folded, false);
            }
        }

        #[test]
        fn test_initialise_from_game_end_resets_bets_cards_visibility_and_capacity() {
            let mut game = get_configured_started_game(2, 0);
            game.players[0].total_bet = 120;
            game.players[0].round_bet = 40;
            game.players[0].card_visibility = vec![vec![game.players[1].id], vec![]];
            game.players[0].special_cards.push(SpecialCard::ChipBoost);
            let p0_id = game.players[0].id;
            game.special.set_extra_special_capacity(p0_id, 2);
            game.games_played = game.ctx.round_limit;
            game.end_game();
            assert_eq!(game.round, Round::GameEnd);

            game.initialise().unwrap();
            assert_eq!(game.round, Round::Preround);
            assert_eq!(game.games_played, 0);
            for p in &game.players {
                assert_eq!(p.chips, game.ctx.starting_chips);
                assert_eq!(p.total_bet, 0);
                assert_eq!(p.round_bet, 0);
                assert!(p.cards.is_empty());
                assert!(p.card_visibility.is_empty());
                assert!(p.special_cards.is_empty());
                assert_eq!(game.special.extra_special_capacity(p.id), 0);
            }
        }

        #[test]
        fn test_round_transition_from_preround_to_preflop() {
            let game = get_configured_started_game(2, 0);

            let state = view_game_state(&game, 0);
            let players = state.players;

            // players should have received their hole cards
            assert_eq!(players[0].hole_cards.len(), 2);
            assert_eq!(players[1].hole_cards.len(), 2);

            // and should have paid blinds
            assert_eq!(players[0].total_bet, 10, "Expected total bet to be 10 (small blind), was {}", players[0].total_bet);
            assert_eq!(players[1].total_bet, 20, "Expected total bet to be 20 (big blind), was {}", players[1].total_bet);
        }

        #[test]
        fn test_player_moves_and_turn_rotation() {
            let mut game = get_configured_started_game(2, 0);

            let active_player = game.get_current_turn_player_id();
            
            let _ = game.player_move(active_player, Call);
            
            let state = view_game_state(&game, active_player);
            assert_eq!(state.highest_bet, 20);
        }

        #[test]
        fn test_bot_execution_without_panic() {
            // 1 human, 1 bot
            let mut game = get_configured_started_game(1, 1);

            let human_id = game.players.iter().find(|p| match p.player_type {
                PlayerType::Human => true,
                _ => false
            }).map(|p| p.id).unwrap_or(0);

            // make a move if it is currently the player's turn
            if game.get_current_turn_player_id() == human_id {
                let _ = game.player_move(human_id, Call);
            }

            assert!(matches!(game.round, Round::Preflop | Round::Flop));
        }

        #[test]
        fn test_midgame_add_and_remove_player() {
            let mut game = get_configured_started_game(2, 0);
            
            let add_res_str = game.try_add_player(PlayerType::Human);
            assert!(add_res_str.is_err(), "Adding player mid-hand should fail");
        }

        #[test]
        fn test_game_ends_after_no_humans_remain() {
            let mut game = get_configured_started_game(1, 1);

            let human_id = game.players.iter().find(|p| match p.player_type {
                PlayerType::Human => true,
                _ => false
            }).map(|p| p.id).unwrap_or(0);

            let _ = game.player_move(human_id, Fold);

            assert_eq!(game.round, Round::Showdown, "Expected round to end after last human player folded, instead round is {}", game.round);
        }

        #[test]
        fn test_game_round_progresses_after_moves() {
            let mut game = get_configured_started_game(2, 0);

            assert_eq!(game.round, Round::Preflop, "Game round expected to be Preflop, actual: {}", game.round);

            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);
            make_move_and_end_turn(Call, game.players[game.turn_index].id, &mut game);

            assert_eq!(game.round, Round::Flop, "Game round expected to be Flop, actual: {}", game.round);
        }

        #[test]
        fn test_complex_pot_paid_correctly() {
            let mut game = Game::new();
            let mut config = create_valid_config(3, 0);
            config.special_card_limit = 0;
            _ = game.update_config(config);
            _ = game.initialise();

            let (p1_id, p2_id, p3_id) = (game.players[0].id, game.players[1].id, game.players[2].id);
            game.players[0].chips = 200;
            game.players[1].chips = 500;
            game.players[2].chips = 1000;

            _ = game.start();

            // p1 has 4 aces (wins overall round)
            game.players[0].cards = vec![
                ExpandedCard::get_card("a", "s"), 
                ExpandedCard::get_card("a", "s"), 
                ExpandedCard::get_card("a", "s"), 
                ExpandedCard::get_card("a", "s")
            ];
            // p2 has 4 kings (second)
            game.players[1].cards = vec![
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("k", "s")
            ];
            // p3 has 4 queens (loses)
            game.players[2].cards = vec![
                ExpandedCard::get_card("q", "s"), 
                ExpandedCard::get_card("q", "s"), 
                ExpandedCard::get_card("q", "s"), 
                ExpandedCard::get_card("q", "s")
            ];

            // all players go all in
            make_move_and_end_turn(Raise { amount: 10000 }, p1_id, &mut game);
            make_move_and_end_turn(Raise { amount: 10000 }, p2_id, &mut game);
            make_move_and_end_turn(Raise { amount: 10000 }, p3_id, &mut game);

            // p1 has 600 chips at the end (200 from p1, p2, and p3)
            assert_eq!(game.players[0].chips, 600, "Expected P1 to have 600 chips. Instead P1: {}, P2: {}, P3: {}", game.players[0].chips, game.players[1].chips, game.players[2].chips);

            // p2 has 600 chips at the end (300 from p2, and p3)
            assert_eq!(game.players[1].chips, 600, "Expected P2 to have 600 chips. Instead P1: {}, P2: {}, P3: {}", game.players[0].chips, game.players[1].chips, game.players[2].chips);

            // p3 has 500 chips at the end (lost 200 to p1, 300 to p2)
            assert_eq!(game.players[2].chips, 500);
        }

        #[test]
        fn test_full_house_beats_flush() {
            // full house of king/10
            let first_hand = vec![
                ExpandedCard::get_card("k", "d"), 
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("k", "c"), 
                ExpandedCard::get_card("10", "s"), 
                ExpandedCard::get_card("10", "h")
            ];

            // flush, ace high
            let second_hand = vec![
                ExpandedCard::get_card("a", "h"), 
                ExpandedCard::get_card("q", "h"), 
                ExpandedCard::get_card("j", "h"), 
                ExpandedCard::get_card("9", "h"), 
                ExpandedCard::get_card("7", "h")
            ];

            assert!(first_hand_beats_second_hand(first_hand, second_hand))
        }

        #[test]
        fn test_high_flush_beats_low_flush() {
            // flush, ace high
            let first_hand = vec![
                ExpandedCard::get_card("a", "h"), 
                ExpandedCard::get_card("q", "h"), 
                ExpandedCard::get_card("j", "h"), 
                ExpandedCard::get_card("9", "h"), 
                ExpandedCard::get_card("7", "h")
            ];

            // flush, king high
            let second_hand = vec![
                ExpandedCard::get_card("k", "d"), 
                ExpandedCard::get_card("j", "d"), 
                ExpandedCard::get_card("10", "d"), 
                ExpandedCard::get_card("8", "d"), 
                ExpandedCard::get_card("7", "d")
            ];

            assert!(first_hand_beats_second_hand(first_hand, second_hand))
        }

        #[test]
        fn test_better_2pair_kickers_win() {
            // two pair, king+9 with jack kicker
            let first_hand = vec![
                ExpandedCard::get_card("k", "d"), 
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("9", "h"), 
                ExpandedCard::get_card("9", "c"), 
                ExpandedCard::get_card("j", "c")
            ];

            // two pair, king+9 with 8 kicker
            let second_hand = vec![
                ExpandedCard::get_card("k", "d"), 
                ExpandedCard::get_card("k", "s"), 
                ExpandedCard::get_card("9", "h"), 
                ExpandedCard::get_card("9", "c"), 
                ExpandedCard::get_card("8", "d")
            ];

            assert!(first_hand_beats_second_hand(first_hand, second_hand))
        }

        #[test]
        fn test_ace_low_straight_detected() {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(2, 0));

            let cards = vec![
                ExpandedCard::get_card("a", "d"), 
                ExpandedCard::get_card("2", "d"), 
                ExpandedCard::get_card("3", "d"), 
                ExpandedCard::get_card("4", "d"), 
                ExpandedCard::get_card("5", "d")
            ];
            let hand = Hand::new(&cards, &game.ctx.hand_fns, &game.special.invalidated_hands(), game.ctx.hand_size);

            assert_eq!(hand.hand_type, HandType::StraightFlush);
        }

        #[test]
        fn test_ace_high_straight_detected() {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(2, 0));
        
            let cards = vec![
                ExpandedCard::get_card("a", "d"), 
                ExpandedCard::get_card("k", "d"), 
                ExpandedCard::get_card("q", "d"), 
                ExpandedCard::get_card("j", "d"), 
                ExpandedCard::get_card("10", "d")
            ];
            let hand = Hand::new(&cards, &game.ctx.hand_fns, &game.special.invalidated_hands(), game.ctx.hand_size);

            assert_eq!(hand.hand_type, HandType::RoyalFlush);
        }    

        #[test]
        fn test_4oak_detected() {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(2, 0));

            let cards = vec![
                ExpandedCard::get_card("a", "d"), 
                ExpandedCard::get_card("a", "s"), 
                ExpandedCard::get_card("a", "c"), 
                ExpandedCard::get_card("a", "h")
                ];
            let hand = Hand::new(&cards, &game.ctx.hand_fns, &game.special.invalidated_hands(), game.ctx.hand_size);

            assert_eq!(hand.hand_type, HandType::FourOfAKind);
        }

        #[test]
        fn test_flush_detected() {
            let mut game = Game::new();
            let _ = game.update_config(create_valid_config(2, 0));
        
            let cards = vec![
                ExpandedCard::get_card("a", "d"), 
                ExpandedCard::get_card("3", "d"), 
                ExpandedCard::get_card("5", "d"), 
                ExpandedCard::get_card("7", "d"), 
                ExpandedCard::get_card("9", "d")
            ];
            let hand = Hand::new(&cards, &game.ctx.hand_fns, &game.special.invalidated_hands(), game.ctx.hand_size);

            assert_eq!(hand.hand_type, HandType::Flush);
        }

        #[test]
        fn test_turn_advances_immediately_when_acting_even_with_special_cards() {
            let mut game = get_configured_started_game(2, 0);

            let active_player_id = game.get_current_turn_player_id();
            let active_idx = game.get_player_index(active_player_id as usize).unwrap();

            // gives current player a special card
            game.players[active_idx].special_cards.push(SpecialCard::ChipBoost);

            // player calls while holding special card - turn ends immediately
            let _ = game.player_move(active_player_id, Call);

            assert_ne!(game.get_current_turn_player_id(), active_player_id, "Turn should advance immediately after primary move");
            assert_eq!(game.players[active_idx].acted, true);
        }

        #[test]
        fn test_turn_advances_automatically_when_player_has_no_special_cards() {
            let mut game = get_configured_started_game(2, 0);

            let p1_id = game.get_current_turn_player_id();
            let p1_idx = game.get_player_index(p1_id as usize).unwrap();

            // player has no special cards
            game.players[p1_idx].special_cards.clear();
            let _ = game.player_move(p1_id, Call);

            assert_ne!(game.get_current_turn_player_id(), p1_id, "Turn should automatically advance to next player when no special cards are held");
        }

        #[test]
        fn test_turn_advances_immediately_on_fold_even_with_special_cards() {
            let mut game = get_configured_started_game(2, 0);

            let active_player_id = game.get_current_turn_player_id();
            let active_idx = game.get_player_index(active_player_id as usize).unwrap();

            // gives the current player a special card
            game.players[active_idx].special_cards.push(SpecialCard::ChipBoost);
            let _ = game.player_move(active_player_id, Fold);

            assert_eq!(game.players[active_idx].folded, true);
            assert_ne!(game.get_current_turn_player_id(), active_player_id, "Folding must immediately yield turn even if special cards remain");
        }

        #[test]
        fn test_zero_chip_player_skipped_in_turn_order() {
            let mut game = get_configured_started_game(3, 0);

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = (p0_idx + 1) % 3;
            let p1_id = game.players[p1_idx].id;

            // set p1 chips to 0 (all-in)
            game.players[p1_idx].chips = 0;
            game.players[p1_idx].round_bet = 10;

            // p0 raises
            let _ = game.player_move(p0_id, Action::Raise { amount: 50 });

            // turn should skip p1 (0 chips)
            assert_ne!(game.get_current_turn_player_id(), p1_id, "Player with 0 chips must be skipped in turn order");
        }

        #[test]
        fn test_all_in_player_with_special_cards_retains_turn_opportunity() {
            let mut game = get_configured_started_game(2, 0);

            let p0_idx = game.get_player_index(game.get_current_turn_player_id()).unwrap();
            game.players[p0_idx].chips = 0;
            game.players[p0_idx].special_cards.push(SpecialCard::ChipBoost);

            assert!(!game.is_round_complete(), "Round must not complete if all-in players hold unplayed special cards");
        }

        #[test]
        fn test_playing_special_card_consumes_card_and_keeps_turn() {
            let mut game = get_configured_started_game(2, 0);

            let p1_id = game.get_current_turn_player_id();
            let p1_idx = game.get_player_index(p1_id as usize).unwrap();

            game.players[p1_idx].special_cards.push(SpecialCard::ChipBoost);

            // play owned special card
            let _ = game.player_move(p1_id, PlaySpecial { card: SpecialCard::ChipBoost, target_id: None, card_index: None, slot_index: None });

            assert!(game.players[p1_idx].special_cards.is_empty());
            assert_eq!(game.get_current_turn_player_id(), p1_id, "turn should not change after playing special card");
        }

        #[test]
        fn test_special_card_block_prevents_play_and_allows_turn_auto_completion() {
            let mut game = get_configured_started_game(2, 0);

            let p1_id = game.get_current_turn_player_id();
            let p1_idx = game.get_player_index(p1_id as usize).unwrap();

            // player plays special block card
            game.players[p1_idx].special_cards.push(SpecialCard::SpecialBlock);
            let _ = game.player_move(p1_id, PlaySpecial { card: SpecialCard::SpecialBlock, target_id: None, card_index: None, slot_index: None });
            make_move_and_end_turn(Call, p1_id, &mut game);

            let p2_id = game.get_current_turn_player_id();
            let p2_idx = game.get_player_index(p2_id as usize).unwrap();

            // second player attempts to play special card
            game.players[p2_idx].special_cards.push(SpecialCard::ChipBoost);
            let result = game.player_move(p2_id, PlaySpecial { card: SpecialCard::ChipBoost, target_id: None, card_index: None, slot_index: None });
            assert!(result.is_err());

            let _ = game.player_move(p2_id, Call);
            assert_ne!(game.get_current_turn_player_id(), p2_id, "Turn should auto-complete when special cards are blocked");
        }

        #[test]
        fn invalid_special_card_index_returns_error() {
            let mut game = get_configured_started_game(2, 0);
            let player_id = game.get_current_turn_player_id();
            let player_index = game.get_player_index(player_id as usize).unwrap();

            game.players[player_index].special_cards.push(SpecialCard::ReplaceCardSelf);

            let before = game.players[player_index].cards.clone();
            let result = game.player_move(
                player_id,
                PlaySpecial { card: SpecialCard::ReplaceCardSelf, target_id: None, card_index: Some(999), slot_index: None },
            );

            assert!(result.is_err());
            assert_eq!(game.players[player_index].cards, before);
            assert!(game.players[player_index].special_cards.contains(&SpecialCard::ReplaceCardSelf));
        }

        #[test]
        fn start_emits_one_hole_deal_per_card_and_player() {
            let mut game = Game::new();
            game.update_config(create_valid_config(2, 0)).unwrap();
            game.initialise().unwrap();

            let events = game.start().unwrap();

            let hole_deals: Vec<_> = events
                .iter()
                .filter(|event| {
                    matches!(
                        event.action,
                        MoveAction::DealHole { count: 1, .. }
                    )
                })
                .collect();

            assert_eq!(hole_deals.len(), 4);
        }

        #[test]
        fn community_deal_is_public_and_has_no_player_owner() {
            let mut game = get_configured_started_game(2, 0);

            let mut events = Vec::new();
            game.deal_community_cards(1, None, &mut events);

            assert!(matches!(
                events.as_slice(),
                [MoveEvent {
                    actor_id: None,
                    action: MoveAction::DealCommunity { count: 1, .. },
                    private: false,
                }]
            ));
        }

        #[test]
        fn capped_special_draw_emits_no_false_deal_event() {
            let mut game = get_configured_started_game(2, 0);
            let player_index = 0;

            game.players[player_index].special_cards =
                vec![SpecialCard::ChipBoost; game.ctx.special_card_limit];

            let mut events = Vec::new();
            game.deal_special_cards(1, &mut events);

            assert!(!events.iter().any(|event| {
                matches!(event.action, MoveAction::DealSpecial { .. })
                    && event.actor_id == Some(game.players[player_index].id)
            }));
        }

        #[test]
        fn rejects_second_normal_action_in_a_turn() {
            let mut game = get_configured_started_game(2, 0);
            let index = game.turn_index;
            let mut events = Vec::new();

            game.apply_action(index, Action::Call, &mut events).unwrap();

            assert_eq!(
                game.apply_action(index, Action::Raise { amount: 10 }, &mut events),
                Err(GameError::PrimaryMoveAlreadyMade),
            );
        }        

        #[test]
        fn allows_special_at_start_of_turn() {
            let mut game = get_configured_started_game(2, 0);
            let index = game.turn_index;
            game.players[index]
                .special_cards
                .push(SpecialCard::ChipBoost);

            let mut events = Vec::new();

            // play special card at start of turn (before acting)
            game.apply_action(
                index,
                Action::PlaySpecial {
                    card: SpecialCard::ChipBoost,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
                &mut events,
            ).unwrap();

            game.apply_action(index, Action::Call, &mut events).unwrap();

            assert!(game.players[index].acted);
        }

        #[test]
        fn rejects_special_after_primary_action() {
            let mut game = get_configured_started_game(2, 0);
            let index = game.turn_index;
            game.players[index]
                .special_cards
                .push(SpecialCard::ChipBoost);

            let mut events = Vec::new();

            game.apply_action(index, Action::Call, &mut events).unwrap();

            assert_eq!(
                game.apply_action(
                    index,
                    Action::PlaySpecial {
                        card: SpecialCard::ChipBoost,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                    &mut events,
                ),
                Err(GameError::PrimaryMoveAlreadyMade),
            );
        }

        #[test]
        fn test_zero_chip_player_eliminated_in_next_hand() {
            let mut game = Game::new();
            let config = create_valid_config(3, 0);
            _ = game.update_config(config);
            _ = game.initialise();
            _ = game.start();

            // player 0 loses all chips
            game.players[0].chips = 0;
            game.players[1].chips = 1000;
            game.players[2].chips = 1000;

            // transition to next hand via start_new_hand
            let mut events = Vec::new();
            game.start_new_hand(&mut events);

            // player 0 should be marked folded, as they are eliminated, and not receive cards
            assert!(game.players[0].folded, "0-chip player should be folded automatically");
            assert!(game.players[0].acted, "0-chip player should be marked acted");
            assert!(game.players[0].cards.is_empty(), "0-chip player should not be dealt hole cards");

            // active turn must be assigned to an active player with chips
            assert_ne!(game.turn_index, 0, "0-chip player should not receive turn");
            assert!(game.players[game.turn_index].chips > 0, "Turn player must have chips");
        }

        #[test]
        fn test_game_ends_when_only_one_player_has_chips() {
            let mut game = Game::new();
            let config = create_valid_config(3, 0);
            _ = game.update_config(config);
            _ = game.initialise();
            _ = game.start();

            // players 0 and 1 lose all chips
            game.players[0].chips = 0;
            game.players[1].chips = 0;
            game.players[2].chips = 2000;

            let mut events = Vec::new();
            game.start_new_hand(&mut events);

            // game should end and transition to Room round
            assert_eq!(game.round, Round::Room, "Game should transition to Room round when only 1 player has chips");
        }

        #[test]
        fn test_fold_eliminates_player_from_round_and_awards_pot() {
            let mut game = get_configured_started_game(3, 0);

            let t1 = game.get_current_turn_player_id();
            make_move_and_end_turn(Fold, t1, &mut game);

            let t2 = game.get_current_turn_player_id();
            make_move_and_end_turn(Fold, t2, &mut game);

            // active non-folded players should be 1
            let active_count = game.players.iter().filter(|p| !p.folded).count();
            assert_eq!(active_count, 1, "Only 1 active player should remain after others fold");
        }

        #[test]
        fn test_game_ends_when_all_humans_eliminated() {
            let mut game = Game::new();
            let config = create_valid_config(1, 2); // 1 human, 2 bots
            _ = game.update_config(config);
            _ = game.initialise();
            _ = game.start();

            // human player (player 0) loses all chips
            game.players[0].chips = 0;
            game.players[1].chips = 1200;
            game.players[2].chips = 800;

            let mut events = Vec::new();
            game.start_new_hand(&mut events);

            // game ends, and bots retain their current chip balances
            assert_eq!(game.round, Round::Room, "Game should end when all humans are eliminated");
            assert_eq!(game.players[1].chips, 1200, "Bot 1 should retain its chip balance");
            assert_eq!(game.players[2].chips, 800, "Bot 2 should retain its chip balance");
        }

        #[test]
        fn test_all_in_player_with_specials_advances_turn_on_call() {
            let mut game = get_configured_started_game(2, 0);

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            // set player 0 to 0 chips, forcing an all in, and give them a special card
            game.players[p0_idx].chips = 0;
            game.players[p0_idx].special_cards.push(SpecialCard::ChipBoost);

            // player 0 calls
            let result = game.player_move(p0_id, Action::Call);
            assert!(result.is_ok(), "Game should not stall on all in player move");

            // turn should advance correctly
            let next_turn_id = game.get_current_turn_player_id();
            assert_ne!(next_turn_id, p0_id, "Turn must advance past all in player after they make a move");
        }

        #[test]
        fn test_reveal_opponent_card_cleans_up_on_new_hand() {
            let mut game = get_configured_started_game(2, 0);

            // forces player 1 to see player 0s first hole card through modifying visibility
            game.players[0].card_visibility[0].push(1);

            // start new hand
            let mut events = Vec::new();
            game.start_new_hand(&mut events);

            // check that player 1 can no longer see player 0s card
            assert!(game.players[0].card_visibility[0].is_empty(), "Card visibility must be cleared between hands");
        }

        #[test]
        fn test_special_card_ignores_limit_when_specified() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();

            // fill player 0s special cards
            let limit = game.ctx.special_card_limit;
            game.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost; limit];

            let mut events = Vec::new();
            // ensure that player 0 cannot receive any more special cards through typical draw
            let mut limit_ignored = false;
            let err_res = give_special_card(SpecialCard::DrawCardSelf, 1, limit_ignored, p0_id, &mut game, &mut events);
            assert!(err_res.is_err(), "Should respect limit when ignore_limit is false");

            // but is able to when limit is ignored
            limit_ignored = true;
            let ok_res = give_special_card(SpecialCard::DrawCardSelf, 2, limit_ignored, p0_id, &mut game, &mut events);
            assert!(ok_res.is_ok(), "Should exceed limit when ignore_limit is true");
            assert_eq!(game.players[p0_idx].special_cards.len(), limit + 2);
        }

        #[test]
        fn test_bet_capped_at_maximum_threshold() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            // blind cost is 20 and multiplier is 25x, so max bet should be 500
            assert_eq!(game.get_current_max_bet(), Some(500));

            let p_turn = game.get_current_turn_player_id();
            let p_idx = game.get_player_index(p_turn).unwrap();
            game.players[p_idx].chips = 5000;

            // attempt to raise by 2000
            let res = game.player_move(p_turn, Action::Raise { amount: 2000 });
            assert!(res.is_ok());

            // player total bet should still be 500
            assert_eq!(game.players[p_idx].total_bet, 500);
            assert_eq!(game.players[p_idx].round_bet, 500);
            assert_eq!(game.bet, 500);
            assert!(game.is_player_at_max_bet(&game.players[p_idx]));
        }

        #[test]
        fn test_player_at_max_bet_cannot_raise() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].chips = 5000;

            // player 0 raises to cap (500)
            let _ = game.player_move(p0_id, Action::Raise { amount: 1000 });
            assert_eq!(game.players[p0_idx].total_bet, 500);

            // error on additional raise
            let mut events = Vec::new();
            let raise_err = game.apply_action(p0_idx, Action::Raise { amount: 100 }, &mut events);
            assert!(raise_err.is_err(), "Player at max bet and should not be able to raise further");
        }

        #[test]
        fn test_player_at_max_bet_all_in_treatment_and_call() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = (p0_idx + 1) % 2;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].chips = 5000;
            game.players[p1_idx].chips = 5000;

            // player 0 raises to cap (500)
            let _ = game.player_move(p0_id, Action::Raise { amount: 1000 });
            assert_eq!(game.players[p0_idx].total_bet, 500);

            // player 1 can call to match the max bet
            let res = game.player_move(p1_id, Action::Call);
            assert!(res.is_ok());
            assert_eq!(game.players[p1_idx].total_bet, 500);
            assert!(game.is_player_at_max_bet(&game.players[p1_idx]));

            // as both are now at max bet and acted, round must advance
            assert_ne!(game.round, Round::Preflop, "Round should advance when all active players match max bet");
        }

        #[test]
        fn test_max_bet_persists_across_rounds_within_hand() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            // cap is 500 per hand
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_idx = (p0_idx + 1) % 2;
            let p1_id = game.players[p1_idx].id;

            game.players[p0_idx].chips = 5000;
            game.players[p1_idx].chips = 5000;

            // player 0 calls for 20 on preflop
            let _ = game.player_move(p0_id, Action::Call);
            // player 1 calls
            let _ = game.player_move(p1_id, Action::Call);

            // both players should have bet 20 by flop
            assert_eq!(game.round, Round::Flop);
            assert_eq!(game.players[p0_idx].total_bet, 20);
            assert_eq!(game.players[p1_idx].total_bet, 20);

            let flop_turn_id = game.get_current_turn_player_id();
            let flop_turn_idx = game.get_player_index(flop_turn_id).unwrap();

            // attempt to raise by 2000 on the flop
            let res = game.player_move(flop_turn_id, Action::Raise { amount: 2000 });
            assert!(res.is_ok());

            // flop raise must be capped at 480 (reaching 500 total_bet for the hand)
            assert_eq!(game.players[flop_turn_idx].round_bet, 480);
            assert_eq!(game.players[flop_turn_idx].total_bet, 500);
            assert!(game.is_player_at_max_bet(&game.players[flop_turn_idx]));
        }

        #[test]
        fn test_max_bet_scales_dynamically_with_ante_up() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            // cap is 500 chips
            assert_eq!(game.get_current_max_bet(), Some(500));

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].chips = 5000;
            game.players[p0_idx].special_cards.push(SpecialCard::AnteUp);

            // play Ante Up special card
            let res = game.player_move(p0_id, Action::PlaySpecial { 
                card: SpecialCard::AnteUp, 
                target_id: None, 
                card_index: None,
                slot_index: None, 
            });
            assert!(res.is_ok());

            // ante multiplier is now 1.5, so blind cost is 30 - max bet should now be 750
            let expected_max_bet = ((game.ctx.blind_size as f64 * crate::special::ante_multiplier_for_uses(1)) as i32) * 25;
            assert_eq!(expected_max_bet, 750);
            assert_eq!(game.get_current_max_bet(), Some(expected_max_bet));

            // player can now raise up to 750
            let raise_res = game.player_move(p0_id, Action::Raise { amount: 2000 });
            assert!(raise_res.is_ok());
            assert_eq!(game.players[p0_idx].round_bet, expected_max_bet);
            assert_eq!(game.bet, expected_max_bet);
        }

        #[test]
        fn test_uncapped_mode() {
            let mut game = get_configured_started_game(2, 0);
            // set max_bet_multiplier to none, uncapping it
            game.ctx.max_bet_multiplier = None;
            assert_eq!(game.get_current_max_bet(), None);

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].chips = 5000;

            // player raises by 2000
            let res = game.player_move(p0_id, Action::Raise { amount: 2000 });
            assert!(res.is_ok());
            // round bet goes through, and total bet is now blind cost (20) + bet (2000)
            assert_eq!(game.players[p0_idx].round_bet, 2020);
        }

        #[test]
        fn test_non_targeting_special_card_succeeds_after_player_zero_folds() {
            let mut game = get_configured_started_game(3, 0);

            // Fold player 0
            let p0_idx = game.get_player_index(0).unwrap();
            game.players[p0_idx].folded = true;
            if game.get_current_turn_player_id() == 0 {
                game.advance_turn_index(&mut Vec::new());
            }

            let active_id = game.get_current_turn_player_id();
            let active_idx = game.get_player_index(active_id).unwrap();
            game.players[active_idx].special_cards.push(SpecialCard::ChipBoost);
            game.players[active_idx].special_cards.push(SpecialCard::DrawCardCommunity);

            // Even if target_id is Some(0) (folded player), non-targeting cards should succeed
            let res_with_zero = game.player_move(
                active_id,
                PlaySpecial {
                    card: SpecialCard::ChipBoost,
                    target_id: Some(0),
                    card_index: Some(0),
                    slot_index: None,
                },
            );
            assert!(res_with_zero.is_ok(), "Non-targeting special card should succeed even if target_id is Some(0) and player 0 folded");

            // And with target_id: None
            let res_with_none = game.player_move(
                active_id,
                PlaySpecial {
                    card: SpecialCard::DrawCardCommunity,
                    target_id: None,
                    card_index: None,
                    slot_index: None,
                },
            );
            assert!(res_with_none.is_ok(), "Non-targeting special card should succeed with target_id: None");

            // Targeting special card against folded player 0 should still fail with InvalidTargetPlayer
            game.players[active_idx].special_cards.push(SpecialCard::HandSwap);
            let res_targeting_folded = game.player_move(
                active_id,
                PlaySpecial {
                    card: SpecialCard::HandSwap,
                    target_id: Some(0),
                    card_index: None,
                    slot_index: None,
                },
            );
            assert!(matches!(res_targeting_folded, Err(GameError::InvalidTargetPlayer)));
        }

        #[test]
        fn test_ante_up_stacks_quadratically_and_persists_across_hands() {
            let mut game = get_configured_started_game(2, 0);
            game.ctx.max_bet_multiplier = Some(25);
            assert_eq!(game.special.ante_multiplier(), 1.0);
            assert_eq!(game.get_current_max_bet(), Some(500));

            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.players[p0_idx].chips = 20000;
            for _ in 0..5 {
                game.players[p0_idx].special_cards.push(SpecialCard::AnteUp);
            }

            let mut prev_mult = game.special.ante_multiplier();
            let expected_mults = [1.5, 2.5, 4.0, 6.0, 8.5];
            for (idx, expected_literal) in expected_mults.iter().enumerate() {
                let uses = idx + 1;
                let res = game.player_move(
                    p0_id,
                    PlaySpecial {
                        card: SpecialCard::AnteUp,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                );
                assert!(res.is_ok());
                let expected_mult = crate::special::ante_multiplier_for_uses(uses);
                assert_eq!(expected_mult, *expected_literal);
                assert_eq!(game.special.ante_multiplier(), expected_mult);
                assert_eq!(game.special.ante_multiplier() - prev_mult, 0.5 * (uses as f64));
                prev_mult = expected_mult;
            }

            let expected_max_bet = ((game.ctx.blind_size as f64 * crate::special::ante_multiplier_for_uses(5)) as i32) * 25;
            assert_eq!(game.get_current_max_bet(), Some(expected_max_bet));
            assert_eq!(
                game.special
                    .active_modifiers()
                    .iter()
                    .filter(|m| matches!(m.effect, ModifierEffect::AnteMultiplier { .. }))
                    .count(),
                1
            );

            // End current hand and start a new hand: stacked ante multiplier should persist and scale blinds
            let mut events = Vec::new();
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);

            assert_eq!(game.special.ante_multiplier(), crate::special::ante_multiplier_for_uses(5));
            // Blind size is 20 * 8.5 = 170 (SB = 85, BB = 170)
            assert_eq!(game.bet, 170);
            assert_eq!(game.round_pool, 255);
        }

        #[test]
        fn test_winner_draft_disabled_on_uncontested_small_pot() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.get_current_turn_player_id();
            let _ = game.player_move(p0_id, Fold).unwrap();

            assert_eq!(game.round, Round::Showdown);
            assert!(game.pending_drafts.is_empty());
        }

        #[test]
        fn test_winner_draft_offered_privately_and_pick_transitions_to_showdown() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.get_current_turn_player_id();
            let p1_id = game.players.iter().find(|p| p.id != p0_id).unwrap().id;

            // p0 raises meaningfully (> 2% of 2000 chips and > 1.5x blind), p1 folds
            let _ = game.player_move(p0_id, Raise { amount: 200 }).unwrap();
            let _ = game.player_move(p1_id, Fold).unwrap();

            assert_eq!(game.round, Round::WinnerDraft);
            assert_eq!(game.pending_drafts.len(), 1);
            assert_eq!(game.pending_drafts[0].options.len(), 3);

            // Winner sees 3 options; loser does not
            let winner_view = view_game_state(&game, p0_id);
            let loser_view = view_game_state(&game, p1_id);
            assert_eq!(winner_view.winner_draft_options.as_ref().map(|v| v.len()), Some(3));
            assert!(loser_view.winner_draft_options.is_none());
            assert_eq!(winner_view.winner_draft_pending_players, vec![p0_id]);

            let expected_card = game.pending_drafts[0].options[1];
            let pick_events = game.pick_winner_draft(p0_id, 1).unwrap();
            assert_eq!(game.round, Round::Showdown);
            assert!(game.pending_drafts.is_empty());
            assert!(pick_events.iter().any(|e| e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::DealSpecial { count: 1, .. })));

            let winner_idx = game.get_player_index(p0_id).unwrap();
            assert_eq!(game.players[winner_idx].special_cards, vec![expected_card]);
        }

        #[test]
        fn test_winner_draft_parallel_tie_and_timeout() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;

            // Give both players identical royal flush hands and go all-in to tie the main pot
            let royal = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            game.players[0].cards = royal.clone();
            game.players[1].cards = royal;

            let first_id = game.get_current_turn_player_id();
            let second_id = if first_id == p0_id { p1_id } else { p0_id };
            let _ = game.player_move(first_id, Raise { amount: 10000 }).unwrap();
            let _ = game.player_move(second_id, Call).unwrap();

            // All-in players receive a special card on Turn and get a chance to act on Turn/River
            while matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                let turn_id = game.get_current_turn_player_id();
                let _ = game.player_move(turn_id, Call).unwrap();
            }

            assert_eq!(game.round, Round::WinnerDraft);
            assert_eq!(game.pending_drafts.len(), 2);

            // Second player picks first (parallel order independence)
            let _ = game.pick_winner_draft(second_id, 0).unwrap();
            assert_eq!(game.round, Round::WinnerDraft);
            assert_eq!(game.pending_drafts.len(), 1);

            // Timeout resolves remaining player and moves to Showdown
            let timeout_events = game.timeout_winner_draft();
            assert_eq!(game.round, Round::Showdown);
            assert!(game.pending_drafts.is_empty());
            assert_eq!(timeout_events.len(), 1);
            assert_eq!(timeout_events[0].actor_id, Some(first_id));
        }

        #[test]
        fn test_winner_draft_can_be_skipped_without_granting_card() {
            // Single-winner draft skip immediately enters Showdown with no card dealt
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.get_current_turn_player_id();
            let p1_id = game.players.iter().find(|p| p.id != p0_id).unwrap().id;
            let _ = game.player_move(p0_id, Raise { amount: 200 }).unwrap();
            let _ = game.player_move(p1_id, Fold).unwrap();
            assert_eq!(game.round, Round::WinnerDraft);

            let skip_events = game.skip_winner_draft(p0_id).unwrap();
            assert!(skip_events.is_empty());
            assert_eq!(game.round, Round::Showdown);
            assert!(game.pending_drafts.is_empty());
            let winner_idx = game.get_player_index(p0_id).unwrap();
            assert!(game.players[winner_idx].special_cards.is_empty());

            // Tied 2-winner draft: one player skips, other still picks
            let mut tie_game = get_configured_started_game(2, 0);
            let t0_id = tie_game.players[0].id;
            let t1_id = tie_game.players[1].id;
            let royal = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            tie_game.players[0].cards = royal.clone();
            tie_game.players[1].cards = royal;

            let first_id = tie_game.get_current_turn_player_id();
            let second_id = if first_id == t0_id { t1_id } else { t0_id };
            let _ = tie_game.player_move(first_id, Raise { amount: 10000 }).unwrap();
            let _ = tie_game.player_move(second_id, Call).unwrap();
            while matches!(tie_game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                let turn_id = tie_game.get_current_turn_player_id();
                let _ = tie_game.player_move(turn_id, Call).unwrap();
            }
            assert_eq!(tie_game.round, Round::WinnerDraft);
            assert_eq!(tie_game.pending_drafts.len(), 2);

            let _ = tie_game.skip_winner_draft(first_id).unwrap();
            assert_eq!(tie_game.round, Round::WinnerDraft);
            assert_eq!(tie_game.pending_drafts.len(), 1);
            let first_idx = tie_game.get_player_index(first_id).unwrap();
            let first_cards_after_skip = tie_game.players[first_idx].special_cards.len();

            let expected_second = tie_game.pending_drafts[0].options[0];
            let _ = tie_game.pick_winner_draft(second_id, 0).unwrap();
            assert_eq!(tie_game.round, Round::Showdown);
            assert!(tie_game.pending_drafts.is_empty());
            assert_eq!(tie_game.players[first_idx].special_cards.len(), first_cards_after_skip);
            let second_idx = tie_game.get_player_index(second_id).unwrap();
            assert_eq!(tie_game.players[second_idx].special_cards.last(), Some(&expected_second));
        }

        #[test]
        fn test_winner_draft_scales_card_quality_by_pot_ratio() {
            let mut game = get_configured_started_game(2, 0);

            let mut low_pot_high_hits = 0usize;
            let mut high_pot_high_hits = 0usize;
            let mut low_pot_common_hits = 0usize;
            let mut high_pot_common_hits = 0usize;
            let samples = 400;

            for _ in 0..samples {
                let low_opts = SpecialCard::draw_winner_draft_options(3, 0.03, None, &mut game);
                low_pot_high_hits += low_opts
                    .iter()
                    .filter(|c| matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary))
                    .count();
                low_pot_common_hits += low_opts
                    .iter()
                    .filter(|c| c.rarity() == SpecialCardRarity::Common)
                    .count();

                let high_opts = SpecialCard::draw_winner_draft_options(3, 0.95, None, &mut game);
                high_pot_high_hits += high_opts
                    .iter()
                    .filter(|c| matches!(c.rarity(), SpecialCardRarity::Rare | SpecialCardRarity::Legendary))
                    .count();
                high_pot_common_hits += high_opts
                    .iter()
                    .filter(|c| c.rarity() == SpecialCardRarity::Common)
                    .count();
            }

            assert!(
                high_pot_high_hits > low_pot_high_hits * 2,
                "High pots should offer substantially more Rare/Legendary cards ({high_pot_high_hits} vs {low_pot_high_hits})"
            );
            assert!(
                high_pot_common_hits < low_pot_common_hits,
                "High pots should offer fewer Common cards ({high_pot_common_hits} vs {low_pot_common_hits})"
            );
        }

        #[test]
        fn test_bot_forced_all_in_previous_street_handles_next_street_without_panic_or_fold() {
            let mut game = get_configured_started_game(1, 1);
            let human_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Human))
                .unwrap();
            let bot_idx = 1 - human_idx;
            let human_id = game.players[human_idx].id;

            // Give human plenty of chips and short-stack the bot so bot is forced all-in on Preflop
            game.players[human_idx].chips = 2000;
            game.players[bot_idx].chips = 40;
            game.players[bot_idx].round_bet = 0;
            game.players[bot_idx].total_bet = 0;

            // Human raises 500; if it's currently bot's turn first, let bot act first
            if game.get_current_turn_player_id() != human_id {
                let _ = game.player_move(game.players[bot_idx].id, Call);
            }
            let _ = game.player_move(human_id, Raise { amount: 500 });

            // If bot wasn't already forced all-in on preflop, advance until Flop/Turn
            if game.round == Round::Preflop && game.get_current_turn_player_id() == human_id {
                let _ = game.player_move(human_id, Call);
            }

            // Force bot to all-in (0 chips) with a special card on Turn while human bets
            game.round = Round::Turn;
            game.players[bot_idx].chips = 0;
            game.players[bot_idx].folded = false;
            game.players[bot_idx].acted = false;
            game.players[bot_idx].turn_ended = false;
            game.players[bot_idx].round_bet = 0;
            game.players[bot_idx].special_cards.push(SpecialCard::ChipBoost);
            game.players[human_idx].acted = false;
            game.players[human_idx].turn_ended = false;
            game.players[human_idx].round_bet = 0;
            game.bet = 0;
            game.turn_index = human_idx;

            let res = game.player_move(human_id, Raise { amount: 100 });
            assert!(res.is_ok());
            assert!(!game.players[bot_idx].folded, "All-in bot must not fold on Turn");
        }

        #[test]
        fn test_winner_draft_skipped_when_special_cards_full() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.get_current_turn_player_id();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            let p1_id = game.players.iter().find(|p| p.id != p0_id).unwrap().id;

            game.players[p0_idx].special_cards = vec![SpecialCard::ChipBoost; game.ctx.special_card_limit];

            let _ = game.player_move(p0_id, Raise { amount: 200 }).unwrap();
            let events = game.player_move(p1_id, Fold).unwrap();

            assert_eq!(game.round, Round::Showdown);
            assert!(game.pending_drafts.is_empty());
            assert!(events.iter().any(|e| {
                e.actor_id == Some(p0_id)
                    && e.private
                    && matches!(e.action, MoveAction::DraftSkippedFull)
            }));
        }

        #[test]
        fn test_scavenger_arm_drafts_on_contested_showdown_loss_stacks_and_synergizes_with_overdrafter() {
            assert_eq!(SpecialCard::ScavengerArm.rarity(), SpecialCardRarity::Rare);
            assert!(SpecialCard::ScavengerArm.is_held());
            assert!(SpecialCard::ScavengerArm.in_pool(CardPool::WinnerDraft));
            assert!(!SpecialCard::ScavengerArm.in_pool(CardPool::Standard));

            // 1. Verify stacking formulas (+1 option and +25% luck per extra copy) and Overdrafter synergy
            let mut calc_game = get_configured_started_game(2, 0);
            let c0_id = calc_game.players[0].id;
            calc_game.ctx.special_card_limit = 6;
            assert_eq!(crate::special::player_scavenger_draft_size(&calc_game, c0_id), 0);
            assert_eq!(crate::special::player_scavenger_draft_luck_multiplier(&calc_game, c0_id), 0.0);

            calc_game.players[0].special_cards = vec![SpecialCard::ScavengerArm];
            assert_eq!(crate::special::player_scavenger_draft_size(&calc_game, c0_id), 2);
            assert!((crate::special::player_scavenger_draft_luck_multiplier(&calc_game, c0_id) - 0.5).abs() < 1e-9);

            calc_game.players[0].special_cards.push(SpecialCard::ScavengerArm);
            assert_eq!(crate::special::player_scavenger_draft_size(&calc_game, c0_id), 3);
            assert!((crate::special::player_scavenger_draft_luck_multiplier(&calc_game, c0_id) - 0.75).abs() < 1e-9);

            calc_game.players[0].special_cards.push(SpecialCard::Overdrafter);
            assert_eq!(crate::special::player_scavenger_draft_size(&calc_game, c0_id), 5);
            assert!((crate::special::player_scavenger_draft_luck_multiplier(&calc_game, c0_id) - 0.75).abs() < 1e-9);

            // 2. Contested 3-player showdown:
            //    - p0 wins showdown (3-card Winner Draft)
            //    - p1 reaches showdown and loses while holding ScavengerArm (2-card Scavenger Draft)
            //    - p2 folds pre-flop while holding ScavengerArm (NO draft)
            let mut game = get_configured_started_game(3, 0);
            game.ctx.special_card_limit = 6;
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let p2_id = game.players[2].id;

            game.players[0].cards = vec![ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            game.players[1].cards = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];
            game.players[1].special_cards = vec![SpecialCard::ScavengerArm];
            game.players[2].special_cards = vec![SpecialCard::ScavengerArm];
            // Fix board cards so p0 cleanly wins with AA over p1's 23 (no wheel straight or shared tie)
            game.community = Vec::new();
            let board_cards = [
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("j", "h"),
                ExpandedCard::get_card("7", "s"),
                ExpandedCard::get_card("q", "c"),
            ];
            for c in board_cards.into_iter().rev() {
                game.deck.push(c);
            }

            // Pre-flop: everyone calls 20 into main pot; on Flop p2 folds and p0 raises 200 (p1 calls)
            let mut safety = 0;
            while game.round == Round::Preflop && safety < 12 {
                let actor = game.get_current_turn_player_id();
                let _ = game.player_move(actor, Call).unwrap();
                safety += 1;
            }
            assert_eq!(game.round, Round::Flop);

            let mut raised = false;
            let mut flop_safety = 0;
            while game.round == Round::Flop && flop_safety < 12 {
                let actor = game.get_current_turn_player_id();
                if actor == p2_id {
                    let _ = game.player_move(actor, Fold).unwrap();
                } else if actor == p0_id && !raised {
                    let _ = game.player_move(actor, Raise { amount: 200 }).unwrap();
                    raised = true;
                } else {
                    let _ = game.player_move(actor, Call).unwrap();
                }
                flop_safety += 1;
            }
            assert!(game.players[2].folded);
            assert_eq!(game.round, Round::Turn);

            let mut street_safety = 0;
            while matches!(game.round, Round::Turn | Round::River) && street_safety < 20 {
                let actor = game.get_current_turn_player_id();
                let _ = game.player_move(actor, Call).unwrap();
                street_safety += 1;
            }

            assert_eq!(game.round, Round::WinnerDraft);
            assert_eq!(game.pending_drafts.len(), 2);

            let p2_cards_before_draft = game.players[2].special_cards.clone();
            let p0_view = view_game_state(&game, p0_id);
            let p1_view = view_game_state(&game, p1_id);
            let p2_view = view_game_state(&game, p2_id);
            assert_eq!(p0_view.winner_draft_options.as_ref().map(|v| v.len()), Some(3));
            assert_eq!(p1_view.winner_draft_options.as_ref().map(|v| v.len()), Some(2));
            assert!(p2_view.winner_draft_options.is_none());

            let expected_p1_pick = p1_view.winner_draft_options.as_ref().unwrap()[0].id.clone();
            let _ = game.pick_winner_draft(p0_id, 0).unwrap();
            assert_eq!(game.round, Round::WinnerDraft);
            let _ = game.pick_winner_draft(p1_id, 0).unwrap();
            assert_eq!(game.round, Round::Showdown);
            assert_eq!(
                game.players[1].special_cards.last().map(|c| c.to_string()),
                Some(expected_p1_pick)
            );
            assert_eq!(game.players[2].special_cards, p2_cards_before_draft);

            // 3. Uncontested fold win does NOT grant ScavengerArm draft
            let mut fold_game = get_configured_started_game(2, 0);
            let f0_id = fold_game.get_current_turn_player_id();
            let f1_id = fold_game.players.iter().find(|p| p.id != f0_id).unwrap().id;
            let f1_idx = fold_game.get_player_index(f1_id).unwrap();
            fold_game.players[f1_idx].special_cards = vec![SpecialCard::ScavengerArm];
            let _ = fold_game.player_move(f0_id, Raise { amount: 200 }).unwrap();
            let _ = fold_game.player_move(f1_id, Fold).unwrap();
            assert_eq!(fold_game.round, Round::WinnerDraft);
            assert_eq!(fold_game.pending_drafts.len(), 1);
            assert_eq!(fold_game.pending_drafts[0].player_id, f0_id);

            // 4. Busted loser (chips == 0 after showdown) does NOT get ScavengerArm draft
            let mut bust_game = get_configured_started_game(2, 0);
            let b0_id = bust_game.players[0].id;
            let b1_id = bust_game.players[1].id;
            bust_game.players[0].cards = vec![ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            bust_game.players[1].cards = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];
            bust_game.players[1].special_cards = vec![SpecialCard::ScavengerArm];
            for c in [
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("j", "h"),
                ExpandedCard::get_card("7", "s"),
                ExpandedCard::get_card("q", "c"),
            ]
            .into_iter()
            .rev()
            {
                bust_game.deck.push(c);
            }
            let first = bust_game.get_current_turn_player_id();
            let second = if first == b0_id { b1_id } else { b0_id };
            let _ = bust_game.player_move(first, Raise { amount: 10000 }).unwrap();
            let _ = bust_game.player_move(second, Call).unwrap();
            let mut b_safety = 0;
            while matches!(bust_game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) && b_safety < 20 {
                let actor = bust_game.get_current_turn_player_id();
                let _ = bust_game.player_move(actor, Call).unwrap();
                b_safety += 1;
            }
            assert_eq!(bust_game.round, Round::WinnerDraft);
            assert_eq!(bust_game.players[1].chips, 0);
            assert_eq!(bust_game.pending_drafts.len(), 1);
            assert_eq!(bust_game.pending_drafts[0].player_id, b0_id);

            // 5. Small uncontested check-down pot below min_contested_pot does NOT grant ScavengerArm draft
            let mut small_game = Game::new();
            small_game
                .update_config(GameConfig {
                    players: vec![ConfigPlayer::Human { id: 0 }, ConfigPlayer::Human { id: 1 }],
                    rng_seed: 1,
                    blind_size: 20,
                    min_raise: 10,
                    starting_chips: 2000,
                    special_card_limit: 5,
                    deck_type: DeckType::Standard,
                    max_players: 2,
                    round_limit: 30,
                    max_bet_multiplier: None,
                })
                .unwrap();
            small_game.initialise().unwrap();
            small_game.start().unwrap();
            small_game.players[0].cards = vec![ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            small_game.players[1].cards = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];
            small_game.players[1].special_cards = vec![SpecialCard::ScavengerArm];
            // Put total chips high enough that blind check-down (40) is < 3% of total_chips (4000)
            let mut s_safety = 0;
            while matches!(small_game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) && s_safety < 20 {
                let actor = small_game.get_current_turn_player_id();
                let _ = small_game.player_move(actor, Call).unwrap();
                s_safety += 1;
            }
            assert_eq!(small_game.round, Round::Showdown);
            assert!(small_game.pending_drafts.is_empty());
        }

        #[test]
        fn test_console_parse_compact_card_and_give_card() {
            assert_eq!(
                crate::api::parse_compact_card("5d").unwrap(),
                ExpandedCard::get_card("5", "d")
            );
            assert_eq!(
                crate::api::parse_compact_card("10H").unwrap(),
                ExpandedCard::get_card("10", "h")
            );
            assert_eq!(
                crate::api::parse_compact_card("as").unwrap(),
                ExpandedCard::get_card("a", "s")
            );
            assert_eq!(
                crate::api::parse_compact_card("joker").unwrap(),
                ExpandedCard::get_joker()
            );
            assert_eq!(
                crate::api::parse_compact_card("unmarked").unwrap(),
                ExpandedCard::Unmarked
            );
            assert!(crate::api::parse_compact_card("5:d").is_err());
            assert!(crate::api::parse_compact_card("a:s").is_err());
            assert!(crate::api::parse_compact_card("1d").is_err());
            assert!(crate::api::parse_compact_card("9x").is_err());

            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let initial_deck_len = game.deck.len();

            // Default caller target via api::parse_console_command
            let cmd1 = crate::api::parse_console_command(p0_id, "/give_card qh").unwrap();
            let (_, ev1) = game.execute_console_command(cmd1).unwrap();
            assert_eq!(game.players[0].cards.len(), 3);
            assert_eq!(game.players[0].cards[2], ExpandedCard::get_card("q", "h"));
            assert_eq!(game.deck.len(), initial_deck_len);
            assert!(ev1.iter().any(|e| e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::DealHole { count: 1, .. })));

            // Explicit player + board target
            let cmd2 = crate::api::parse_console_command(p0_id, &format!("/give_card {} unmarked", p1_id)).unwrap();
            game.execute_console_command(cmd2).unwrap();
            assert_eq!(game.players[1].cards.len(), 3);
            assert_eq!(game.players[1].cards[2], ExpandedCard::Unmarked);

            let cmd_board = crate::api::parse_console_command(p0_id, "/give_card board 9c").unwrap();
            let (_, ev_board) = game.execute_console_command(cmd_board).unwrap();
            assert_eq!(game.community, vec![ExpandedCard::get_card("9", "c")]);
            assert!(ev_board.iter().any(|e| matches!(e.action, MoveAction::DealCommunity { count: 1, .. })));

            // Multi-count give_card variants (caller, explicit player, board, zero rejection)
            let cmd_multi_self = crate::api::parse_console_command(p0_id, "/give_card qh 2").unwrap();
            let (_, ev_multi_self) = game.execute_console_command(cmd_multi_self).unwrap();
            assert_eq!(game.players[0].cards.len(), 5);
            assert_eq!(game.players[0].cards[3], ExpandedCard::get_card("q", "h"));
            assert_eq!(game.players[0].cards[4], ExpandedCard::get_card("q", "h"));
            assert!(ev_multi_self.iter().any(|e| e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::DealHole { count: 2, .. })));

            let cmd_multi_p1 = crate::api::parse_console_command(p0_id, &format!("/give_card {} as 3", p1_id)).unwrap();
            let (_, ev_multi_p1) = game.execute_console_command(cmd_multi_p1).unwrap();
            assert_eq!(game.players[1].cards.len(), 6);
            assert!(ev_multi_p1.iter().any(|e| e.actor_id == Some(p1_id) && matches!(e.action, MoveAction::DealHole { count: 3, .. })));

            let cmd_multi_board = crate::api::parse_console_command(p0_id, "/give_card board 9c 2").unwrap();
            let (_, ev_multi_board) = game.execute_console_command(cmd_multi_board).unwrap();
            assert_eq!(game.community.len(), 3);
            assert!(ev_multi_board.iter().any(|e| matches!(e.action, MoveAction::DealCommunity { count: 2, .. })));

            assert!(crate::api::parse_console_command(p0_id, "/give_card as 0").is_err());
        }

        #[test]
        fn test_console_set_chips_give_special_and_deal_special() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;

            let cmd1 = crate::api::parse_console_command(p0_id, "/set_chips 2500").unwrap();
            game.execute_console_command(cmd1).unwrap();
            assert_eq!(game.players[0].chips, 2500);
            let cmd2 = crate::api::parse_console_command(p0_id, &format!("/set_chips {} 420", p1_id)).unwrap();
            game.execute_console_command(cmd2).unwrap();
            assert_eq!(game.players[1].chips, 420);
            assert!(crate::api::parse_console_command(p0_id, "/set_chips -10").is_err());

            // Fill p0 to special_card_limit and verify both commands bypass the limit
            game.players[0].special_cards = vec![SpecialCard::ChipBoost; game.ctx.special_card_limit];
            let cmd3 = crate::api::parse_console_command(p0_id, "/give_special pot_mult").unwrap();
            game.execute_console_command(cmd3).unwrap();
            assert_eq!(game.players[0].special_cards.len(), game.ctx.special_card_limit + 1);
            assert_eq!(*game.players[0].special_cards.last().unwrap(), SpecialCard::PotMult);

            // Multi-count give_special (caller + explicit player)
            let cmd_gs_multi_self = crate::api::parse_console_command(p0_id, "/give_special pot_mult 2").unwrap();
            let (_, ev_gs_multi_self) = game.execute_console_command(cmd_gs_multi_self).unwrap();
            assert_eq!(game.players[0].special_cards.len(), game.ctx.special_card_limit + 3);
            assert!(ev_gs_multi_self.iter().any(|e| e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::DealSpecial { count: 2, .. })));

            let cmd_gs_multi_p1 = crate::api::parse_console_command(p0_id, &format!("/give_special {} chip_boost 3", p1_id)).unwrap();
            let (_, ev_gs_multi_p1) = game.execute_console_command(cmd_gs_multi_p1).unwrap();
            assert_eq!(game.players[1].special_cards, vec![SpecialCard::ChipBoost; 3]);
            assert!(ev_gs_multi_p1.iter().any(|e| e.actor_id == Some(p1_id) && matches!(e.action, MoveAction::DealSpecial { count: 3, .. })));

            // deal_special: default 1 to caller, multi-count to caller, multi-count to explicit player
            let p0_before = game.players[0].special_cards.len();
            let cmd4 = crate::api::parse_console_command(p0_id, "/deal_special").unwrap();
            game.execute_console_command(cmd4).unwrap();
            assert_eq!(game.players[0].special_cards.len(), p0_before + 1);

            let cmd5 = crate::api::parse_console_command(p0_id, "/deal_special 3").unwrap();
            let (_, ev5) = game.execute_console_command(cmd5).unwrap();
            assert_eq!(game.players[0].special_cards.len(), p0_before + 4);
            assert!(ev5.iter().any(|e| e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::DealSpecial { count: 3, .. })));

            let p1_before = game.players[1].special_cards.len();
            let cmd6 = crate::api::parse_console_command(p0_id, &format!("/deal_special {} 2", p1_id)).unwrap();
            let (_, ev6) = game.execute_console_command(cmd6).unwrap();
            assert_eq!(game.players[1].special_cards.len(), p1_before + 2);
            assert!(ev6.iter().any(|e| e.actor_id == Some(p1_id) && matches!(e.action, MoveAction::DealSpecial { count: 2, .. })));

            assert!(crate::api::parse_console_command(p0_id, "/deal_special 0").is_err());
            assert!(crate::api::parse_console_command(p0_id, "/give_special pot_mult 0").is_err());
        }

        #[test]
        fn test_console_skip_street_sweeps_unmatched_bets_and_stops_at_showdown() {
            let mut game = get_configured_started_game(2, 0);
            let turn_id = game.get_current_turn_player_id();
            let p0_id = game.players[0].id;

            // Unmatched raise on Preflop
            let _ = game.player_move(turn_id, Raise { amount: 150 }).unwrap();
            let cmd1 = crate::api::parse_console_command(p0_id, "/skip_street 2").unwrap();
            game.execute_console_command(cmd1).unwrap();
            assert_eq!(game.round, Round::Turn);
            assert_eq!(game.community.len(), 4);
            assert_eq!(game.round_pool, 0);
            assert_eq!(game.pots.len(), 1);
            assert!(game.players.iter().all(|p| game.pots[0].players.contains(&p.id)));

            // Skipping past River resolves showdown/draft and stops rather than entering next hand
            let cmd2 = crate::api::parse_console_command(p0_id, "/skip_street 5").unwrap();
            game.execute_console_command(cmd2).unwrap();
            assert!(matches!(game.round, Round::Showdown | Round::WinnerDraft));
        }

        #[test]
        fn test_console_skip_hand_refunds_active_bets_and_ticks_modifiers() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let turn_id = game.get_current_turn_player_id();

            // Active unmatched raise + ChipStipend + BetRebate (duration 3 hands)
            let _ = game.player_move(turn_id, Raise { amount: 100 }).unwrap();
            game.players[0].special_cards.push(SpecialCard::ChipStipend);
            game.players[0].special_cards.push(SpecialCard::BetRebate);
            let next_turn = game.get_current_turn_player_id();
            if next_turn == p0_id {
                let _ = game.player_move(p0_id, PlaySpecial { card: SpecialCard::ChipStipend, target_id: None, card_index: None, slot_index: None }).unwrap();
                let _ = game.player_move(p0_id, PlaySpecial { card: SpecialCard::BetRebate, target_id: None, card_index: None, slot_index: None }).unwrap();
            } else {
                let _ = game.player_move(p1_id, Call).unwrap();
                let _ = game.player_move(p0_id, PlaySpecial { card: SpecialCard::ChipStipend, target_id: None, card_index: None, slot_index: None }).unwrap();
                let _ = game.player_move(p0_id, PlaySpecial { card: SpecialCard::BetRebate, target_id: None, card_index: None, slot_index: None }).unwrap();
            }

            let expected_total_pool_chips = game.players[0].chips
                + game.players[0].total_bet
                + game.players[1].chips
                + game.players[1].total_bet;

            let cmd = crate::api::parse_console_command(p0_id, "/skip_hand 3").unwrap();
            game.execute_console_command(cmd).unwrap();
            assert_eq!(game.games_played, 3);
            assert_eq!(game.round, Round::Preflop);
            assert!(game.pots.is_empty());

            // 3 hands ended -> ChipStipend (20/hand * 3 = 60) + BetRebate (20% of p0's bet) added cleanly
            let new_total_chips = game.players[0].chips
                + game.players[0].total_bet
                + game.players[1].chips
                + game.players[1].total_bet;
            assert!(new_total_chips >= expected_total_pool_chips + 60);
        }

        #[test]
        fn test_console_card_draft_works_mid_hand_and_bypasses_limit() {
            let mut game = get_configured_started_game(2, 1);
            let human_idx = game.players.iter().position(|p| matches!(p.player_type, PlayerType::Human)).unwrap();
            let bot_idx = game.players.iter().position(|p| matches!(p.player_type, PlayerType::Computer(_))).unwrap();
            let human_id = game.players[human_idx].id;
            let bot_id = game.players[bot_idx].id;

            // Fill both players' special card slots
            game.players[human_idx].special_cards = vec![SpecialCard::ChipBoost; game.ctx.special_card_limit];
            game.players[bot_idx].special_cards = vec![SpecialCard::ChipBoost; game.ctx.special_card_limit];

            let round_before = game.round;
            let cmd1 = crate::api::parse_console_command(human_id, &format!("/card_draft {} 800", human_id)).unwrap();
            game.execute_console_command(cmd1).unwrap();
            assert_eq!(game.round, round_before);
            assert_eq!(game.pending_drafts.len(), 1);
            assert_eq!(game.pending_drafts[0].options.len(), 3);

            // Picking from simulated draft grants card even though slots were full, without altering round
            let view = crate::api::view_game_state(&game, human_id);
            assert_eq!(view.winner_draft_options.as_ref().map(|v| v.len()), Some(3));
            let _ = game.pick_winner_draft(human_id, 0).unwrap();
            assert_eq!(game.round, round_before);
            assert!(game.pending_drafts.is_empty());
            assert_eq!(game.players[human_idx].special_cards.len(), game.ctx.special_card_limit + 1);

            // Bot draft auto-picks and bypasses limit
            let cmd2 = crate::api::parse_console_command(human_id, &format!("/card_draft {} 500", bot_id)).unwrap();
            game.execute_console_command(cmd2).unwrap();
            assert!(game.pending_drafts.is_empty());
            assert_eq!(game.players[bot_idx].special_cards.len(), game.ctx.special_card_limit + 1);
        }

        #[test]
        fn test_short_stack_raise_rejected_and_bot_falls_back_to_call() {
            let mut game = get_configured_started_game(1, 1);
            let human_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Human))
                .unwrap();
            let bot_idx = 1 - human_idx;

            game.round = Round::Flop;
            game.bet = 100;
            game.players[human_idx].round_bet = 100;
            game.players[human_idx].acted = true;
            game.players[human_idx].turn_ended = true;

            // Bot only has 50 chips while facing a 100-chip bet (cannot cover call, let alone raise)
            game.players[bot_idx].chips = 50;
            game.players[bot_idx].round_bet = 0;
            game.players[bot_idx].acted = false;
            game.players[bot_idx].turn_ended = false;
            game.players[bot_idx].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            game.turn_index = bot_idx;

            let mut events = Vec::new();
            let direct_raise = game.apply_action(bot_idx, Raise { amount: 20 }, &mut events);
            assert!(matches!(direct_raise, Err(GameError::InvalidAction)));

            let mut ai = AI::new(AIType::Risky);
            let action = ai.choose_next_action(bot_idx, &mut game);
            assert!(
                !matches!(action, Action::Raise { .. }),
                "Short-stacked bot unable to cover call must not emit Action::Raise"
            );
        }

        #[test]
        fn test_bot_raise_waits_for_human_before_advancing_street() {
            let mut game = get_configured_started_game(1, 1);
            let human_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Human))
                .unwrap();
            let bot_idx = 1 - human_idx;
            let human_id = game.players[human_idx].id;

            game.round = Round::Flop;
            game.bet = 0;
            game.round_pool = 0;
            game.players[human_idx].chips = 2000;
            game.players[human_idx].round_bet = 0;
            game.players[human_idx].acted = false;
            game.players[human_idx].turn_ended = false;

            // Give Risky bot a Royal Flush on Flop so it raises when human checks
            game.players[bot_idx].player_type = PlayerType::Computer(AI::new(AIType::Risky));
            game.players[bot_idx].chips = 2000;
            game.players[bot_idx].round_bet = 0;
            game.players[bot_idx].acted = false;
            game.players[bot_idx].turn_ended = false;
            game.players[bot_idx].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            game.turn_index = human_idx;

            let events = game.player_move(human_id, Call).unwrap();

            assert!(
                events.iter().any(|e| e.actor_id == Some(game.players[bot_idx].id)
                    && matches!(e.action, MoveAction::Action { action: Action::Raise { .. }, .. })),
                "Expected bot to raise on Flop"
            );
            assert_eq!(game.round, Round::Flop, "Street must not advance until human matches bot raise");
            assert!(game.bet > 0);
            assert!(!game.players[human_idx].acted, "Human must be reset to acted = false after bot raise");
            assert_eq!(game.get_current_turn_player_id(), human_id);
        }

        #[test]
        fn test_multi_street_events_record_per_action_bet_deltas() {
            let mut game = get_configured_started_game(1, 2);
            let human_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Human))
                .unwrap();
            let human_id = game.players[human_idx].id;

            // Position on Preflop where human acts last, bot acts right after on Flop with a Royal Flush
            let bot1_idx = (human_idx + 1) % 3;
            let bot2_idx = (human_idx + 2) % 3;

            game.players[human_idx].chips = 2000;
            game.players[human_idx].round_bet = 0;
            game.players[human_idx].total_bet = 0;
            game.players[human_idx].acted = false;
            game.players[human_idx].turn_ended = false;

            game.players[bot1_idx].player_type = PlayerType::Computer(AI::new(AIType::Risky));
            game.players[bot1_idx].chips = 2000;
            game.players[bot1_idx].round_bet = 20;
            game.players[bot1_idx].total_bet = 20;
            game.players[bot1_idx].acted = true;
            game.players[bot1_idx].turn_ended = true;
            game.players[bot1_idx].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];

            game.players[bot2_idx].player_type = PlayerType::Computer(AI::new(AIType::Safe));
            game.players[bot2_idx].chips = 2000;
            game.players[bot2_idx].round_bet = 20;
            game.players[bot2_idx].total_bet = 20;
            game.players[bot2_idx].acted = true;
            game.players[bot2_idx].turn_ended = true;

            game.round = Round::Preflop;
            game.bet = 20;
            game.round_pool = 40;
            game.dealer_index = human_idx;
            game.turn_index = human_idx;

            let events = game.player_move(human_id, Call).unwrap();

            // First event is human's Preflop Call (bet_delta = 20, round_bet = 20, total_bet = 20)
            assert!(matches!(
                events.first().map(|e| &e.action),
                Some(MoveAction::Action {
                    action: Action::Call,
                    bet_delta: Some(20),
                    round_bet: Some(20),
                    total_bet: Some(20),
                })
            ));

            // Subsequent DealCommunity should precede any Flop Raise by bot1
            let deal_pos = events.iter().position(|e| matches!(e.action, MoveAction::DealCommunity { count: 3, .. })).unwrap();
            let flop_raise = events[deal_pos + 1..].iter().find(|e| {
                e.actor_id == Some(game.players[bot1_idx].id)
                    && matches!(e.action, MoveAction::Action { action: Action::Raise { .. }, .. })
            });
            assert!(flop_raise.is_some(), "Expected bot1 to raise on Flop after DealCommunity");
            if let MoveAction::Action {
                action: Action::Raise { amount },
                bet_delta: Some(delta),
                round_bet: Some(rb),
                total_bet: Some(tb),
            } = &flop_raise.unwrap().action
            {
                assert_eq!(delta, amount);
                assert_eq!(rb, amount);
                assert_eq!(*tb, 20 + *amount);
            } else {
                panic!("Expected bet metadata on Flop Raise event");
            }
        }

        #[test]
        fn test_ante_up_pity_increments_across_rounds_and_resets_on_draw() {
            let mut game = get_configured_started_game(2, 0);
            assert_eq!(game.special.rounds_since_ante_up, 0);
            assert!(!game.special.ante_up_drawn_this_hand);

            let mut events = Vec::new();
            // Simulate consecutive hands with no AnteUp drawn
            for expected_round in 1..=ANTE_UP_PITY_MAX_ROUNDS {
                game.end_hand(&mut events);
                assert_eq!(game.special.rounds_since_ante_up, expected_round);
                assert!(!game.special.ante_up_drawn_this_hand);
                game.start_new_hand(&mut events);
            }

            // At max pity rounds, next draw is guaranteed to be AnteUp and immediately resets pity
            let drawn = SpecialCard::draw_special_cards(2, game.players[0].id, &mut game);
            assert_eq!(drawn[0], SpecialCard::AnteUp);
            assert_eq!(game.special.rounds_since_ante_up, 0);
            assert!(game.special.ante_up_drawn_this_hand);

            // Ending the hand where AnteUp was drawn keeps rounds_since_ante_up at 0
            game.end_hand(&mut events);
            assert_eq!(game.special.rounds_since_ante_up, 0);
            assert!(!game.special.ante_up_drawn_this_hand);

            // Ending the subsequent hand with no AnteUp steps pity to 1
            game.end_hand(&mut events);
            assert_eq!(game.special.rounds_since_ante_up, 1);
        }

        #[test]
        fn test_ante_up_pity_increases_draw_rate_over_rounds() {
            let mut game = get_configured_started_game(2, 0);
            let player_id = game.players[0].id;
            let trials = 200;

            let mut hits_round_0 = 0usize;
            for _ in 0..trials {
                game.special.rounds_since_ante_up = 0;
                game.special.ante_up_drawn_this_hand = false;
                if SpecialCard::draw_special_cards(1, player_id, &mut game)[0] == SpecialCard::AnteUp {
                    hits_round_0 += 1;
                }
            }

            let mut hits_round_5 = 0usize;
            for _ in 0..trials {
                game.special.rounds_since_ante_up = 5;
                game.special.ante_up_drawn_this_hand = false;
                if SpecialCard::draw_special_cards(1, player_id, &mut game)[0] == SpecialCard::AnteUp {
                    hits_round_5 += 1;
                }
            }

            assert!(
                hits_round_5 > hits_round_0 * 3,
                "Expected AnteUp draw rate to step up substantially after 5 rounds ({hits_round_5} vs {hits_round_0})"
            );
        }

        #[test]
        fn test_dealer_position_cycles_across_folds_showdowns_and_eliminations() {
            // 1. 2-player human (id: 0) vs bot (id: 1)
            let mut game = get_configured_started_game(1, 1);
            let human_id = game.players[0].id;
            assert_eq!(game.dealer_index, 0);

            // Hand 1 ends via human folding -> Hand 2 dealer should move to bot (index 1)
            if game.get_current_turn_player_id() != human_id {
                let bot_id = game.get_current_turn_player_id();
                make_move_and_end_turn(Call, bot_id, &mut game);
            }
            if matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                make_move_and_end_turn(Fold, human_id, &mut game);
            }
            game.start().unwrap();
            assert_eq!(game.dealer_index, 1, "Hand 2 dealer should advance to bot (index 1)");

            // Hand 2 ends via human folding again -> Hand 3 dealer must cycle back to human (index 0)
            if game.get_current_turn_player_id() != human_id {
                let bot_id = game.get_current_turn_player_id();
                make_move_and_end_turn(Call, bot_id, &mut game);
            }
            if matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                make_move_and_end_turn(Fold, human_id, &mut game);
            }
            game.start().unwrap();
            assert_eq!(game.dealer_index, 0, "Hand 3 dealer must rotate back to human (index 0) even after consecutive human folds");

            // Hand 3 ends via showdown -> Hand 4 dealer must advance to bot (index 1)
            game.players[0].chips = 2000;
            game.players[1].chips = 2000;
            while matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                let turn_id = game.get_current_turn_player_id();
                if turn_id == human_id {
                    let _ = game.player_move(human_id, Call);
                } else {
                    break;
                }
            }
            if matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                // Ensure showdown is reached cleanly regardless of bot raise decisions
                let mut events = Vec::new();
                while matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                    game.advance_to_next_round(&mut events);
                }
            }
            game.start().unwrap();
            assert_eq!(game.dealer_index, 1, "Hand 4 dealer should advance to bot (index 1) after showdown");

            // 2. 3-player rotation (0 -> 1 -> 2 -> 0) and skipping 0-chip eliminated seat
            let mut three_p = get_configured_started_game(3, 0);
            assert_eq!(three_p.dealer_index, 0);
            let mut events = Vec::new();
            three_p.end_hand(&mut events);
            three_p.start_new_hand(&mut events);
            assert_eq!(three_p.dealer_index, 1);
            three_p.end_hand(&mut events);
            three_p.start_new_hand(&mut events);
            assert_eq!(three_p.dealer_index, 2);
            three_p.end_hand(&mut events);
            three_p.start_new_hand(&mut events);
            assert_eq!(three_p.dealer_index, 0);

            // Eliminate player 1 -> dealer should skip 1 (0 -> 2 -> 0)
            three_p.players[1].chips = 0;
            three_p.end_hand(&mut events);
            three_p.start_new_hand(&mut events);
            assert_eq!(three_p.dealer_index, 2);
            three_p.end_hand(&mut events);
            three_p.start_new_hand(&mut events);
            assert_eq!(three_p.dealer_index, 0);
        }

        #[test]
        fn point_in_time_card_payloads_survive_subsequent_replacements() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;

            let mut events = Vec::new();
            game.deal_community_cards(3, Some(Round::Flop), &mut events);
            let original_comm_views: Vec<crate::api::CardView> = game
                .community
                .iter()
                .map(crate::api::convert_to_cardview)
                .collect();
            game.replace_community_card(1, ExpandedCard::get_joker(), &mut events).unwrap();

            assert!(matches!(
                &events[0].action,
                MoveAction::DealCommunity { count: 3, cards, street: Some(s) }
                    if *cards == original_comm_views && s == "flop"
            ));
            assert!(matches!(
                &events[1].action,
                MoveAction::ReplaceCommunity {
                    index: 1,
                    card: crate::api::CardView::Visible { value, .. }
                } if value.starts_with('*')
            ));

            let mut hole_events = Vec::new();
            game.deal_hole_card(p0_id, &mut hole_events);
            assert!(matches!(
                &hole_events[0].action,
                MoveAction::DealHole { count: 1, public_cards } if public_cards.is_empty()
            ));

            game.deal_public_hole_card(p0_id, &mut hole_events);
            assert!(matches!(
                &hole_events[1].action,
                MoveAction::DealHole { count: 1, public_cards } if public_cards.len() == 1
            ));
        }

        #[test]
        fn withdraw_bet_and_failed_gamble_emit_player_folded() {
            let mut game = get_configured_started_game(2, 0);
            let p0_id = game.players[0].id;
            let p0_idx = game.get_player_index(p0_id).unwrap();
            game.turn_index = p0_idx;
            game.players[p0_idx].round_bet = 40;
            game.players[p0_idx].total_bet = 40;
            game.round_pool = 80;
            game.special.hand_bets.insert(p0_id, 40);
            game.players[p0_idx].special_cards.push(SpecialCard::WithdrawBet);

            let chips_before = game.players[p0_idx].chips;
            let wb_events = game
                .player_move(
                    p0_id,
                    Action::PlaySpecial {
                        card: SpecialCard::WithdrawBet,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            let p0_idx = game.get_player_index(p0_id).unwrap();
            assert_eq!(game.players[p0_idx].chips, chips_before + 40);
            assert!(wb_events.iter().any(|e| {
                e.actor_id == Some(p0_id) && matches!(e.action, MoveAction::PlayerFolded)
            }));

            let mut g2 = get_configured_started_game(2, 0);
            let p1_id = g2.players[1].id;
            let p1_idx = g2.get_player_index(p1_id).unwrap();
            g2.turn_index = p1_idx;
            g2.special.gamble_success_chance = 0.0;
            g2.players[p1_idx].special_cards.push(SpecialCard::ChipGamble);

            let cg_events = g2
                .player_move(
                    p1_id,
                    Action::PlaySpecial {
                        card: SpecialCard::ChipGamble,
                        target_id: None,
                        card_index: None,
                        slot_index: None,
                    },
                )
                .unwrap();
            assert!(cg_events.iter().any(|e| {
                e.actor_id == Some(p1_id) && matches!(e.action, MoveAction::PlayerFolded)
            }));
        }

        #[test]
        fn sync_modifiers_and_add_pot_emitted_immediately_after_special_use() {
            let mut game = get_configured_started_game(2, 1);
            let bot_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Computer(_)))
                .unwrap();
            let human_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Human))
                .unwrap();
            let bot_id = game.players[bot_idx].id;
            let human_id = game.players[human_idx].id;

            game.turn_index = human_idx;
            game.players[human_idx].acted = false;
            game.players[human_idx].turn_ended = false;
            // Bot holds public specials (PotMult, DraftStar, DrawHeart) and private special (ChipStipend)
            game.players[bot_idx].special_cards = vec![
                SpecialCard::PotMult,
                SpecialCard::DraftStar,
                SpecialCard::DrawHeart,
                SpecialCard::ChipStipend,
            ];
            let mut events = Vec::new();
            game.apply_action(
                bot_idx,
                PlaySpecial { card: SpecialCard::ChipStipend, target_id: None, card_index: None, slot_index: None },
                &mut events,
            ).unwrap();
            game.apply_action(
                bot_idx,
                PlaySpecial { card: SpecialCard::PotMult, target_id: None, card_index: None, slot_index: None },
                &mut events,
            ).unwrap();
            game.apply_action(
                bot_idx,
                PlaySpecial { card: SpecialCard::DraftStar, target_id: None, card_index: None, slot_index: None },
                &mut events,
            ).unwrap();
            game.apply_action(
                bot_idx,
                PlaySpecial { card: SpecialCard::DrawHeart, target_id: None, card_index: None, slot_index: None },
                &mut events,
            ).unwrap();
            game.deal_community_cards(1, Some(Round::Flop), &mut events);

            // PotMult -> SyncModifiers contains PotMultiplier, never leaks ChipStipend
            let syncs: Vec<&Vec<crate::special::ActiveModifierView>> = events
                .iter()
                .filter_map(|e| match &e.action {
                    MoveAction::SyncModifiers { modifiers } => Some(modifiers),
                    _ => None,
                })
                .collect();
            assert!(syncs.len() >= 4, "Expected immediate SyncModifiers after each public modifier change");
            assert!(syncs[0].iter().any(|m| m.icon == "pot_mult"));
            for sync in &syncs {
                assert!(
                    !sync.iter().any(|m| m.icon == "chip_stipend" || m.is_personal),
                    "Public SyncModifiers must never include personal modifiers"
                );
            }
            // Final SyncModifiers after DrawHeart is consumed by Flop deal drops DrawHeart
            assert!(!syncs.last().unwrap().iter().any(|m| m.icon == "draw_heart"));

            // DraftStar emits AddPot immediately after PlaySpecial
            assert!(events.iter().any(|e| {
                e.actor_id == Some(bot_id) && matches!(e.action, MoveAction::AddPot { amount } if amount > 0)
            }));
            let _ = human_id;
        }

        #[test]
        fn start_of_hand_chip_effects_and_cowboy_hat_do_not_resurrect_eliminated_players() {
            // 3-player setup: player 1 busts to 0 chips and must stay at 0 across start_new_hand even with ChipSapling/ChipStipend/BetRebate
            let mut game = get_configured_started_game(3, 0);
            let p0_id = game.players[0].id;
            let p1_id = game.players[1].id;
            let p2_id = game.players[2].id;

            game.turn_index = 1;
            game.players[1].special_cards.push(SpecialCard::ChipStipend);
            game.players[1].special_cards.push(SpecialCard::BetRebate);
            game.player_move(
                p1_id,
                PlaySpecial { card: SpecialCard::ChipStipend, target_id: None, card_index: None, slot_index: None },
            ).unwrap();
            game.player_move(
                p1_id,
                PlaySpecial { card: SpecialCard::BetRebate, target_id: None, card_index: None, slot_index: None },
            ).unwrap();
            game.players[1].special_cards.push(SpecialCard::ChipSapling);

            // Advance 3 hands while p1 still has chips, then bust p1 to 0 chips before Hand 4 starts (when BetRebate expires)
            let mut events = Vec::new();
            for _ in 0..2 {
                game.end_hand(&mut events);
                game.start_new_hand(&mut events);
            }
            game.players[1].chips = 0;
            game.end_hand(&mut events);
            game.start_new_hand(&mut events);

            assert_eq!(game.players[1].chips, 0, "Eliminated 0-chip player must not be resurrected by ChipStipend/BetRebate/ChipSapling");
            assert!(game.players[1].folded);

            // CowboyHat must not resurrect an all-in loser whose stack reaches 0 at showdown
            let mut hat_game = get_configured_started_game(2, 0);
            hat_game.ctx.max_bet_multiplier = None;
            hat_game.players[0].cards = vec![ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            hat_game.players[1].cards = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];
            hat_game.players[1].special_cards = vec![SpecialCard::CowboyHat];
            // Put both all-in preflop so p1 loses all chips at showdown
            let actor = hat_game.get_current_turn_player_id();
            let actor_idx = hat_game.get_player_index(actor).unwrap();
            let all_in_amt = hat_game.players[actor_idx].chips;
            hat_game.player_move(actor, Raise { amount: all_in_amt }).unwrap();
            let responder = hat_game.get_current_turn_player_id();
            hat_game.player_move(responder, Call).unwrap();
            let mut safety = 0;
            while matches!(hat_game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) && safety < 20 {
                let t = hat_game.get_current_turn_player_id();
                hat_game.player_move(t, Call).unwrap();
                safety += 1;
            }
            if hat_game.round == Round::WinnerDraft {
                hat_game.timeout_winner_draft();
            }

            assert_eq!(hat_game.round, Round::Showdown);
            assert!(hat_game.players[0].chips > 0);
            assert_eq!(hat_game.players[1].chips, 0, "Busting all-in loser with CowboyHat must remain at 0 chips");

            let mut end_ev = Vec::new();
            hat_game.end_hand(&mut end_ev);
            hat_game.start_new_hand(&mut end_ev);
            assert_eq!(hat_game.round, Round::Room, "Game must end cleanly after busting all-in loser");
            let _ = (p0_id, p2_id);
        }
    }

    #[cfg(test)]
    mod ai_tests {
        use rand::SeedableRng;
        use crate::ai::{AIType, BoardTexture, BotProfile, AI};
        use crate::poker::*;
        use crate::special::{SpecialCard, SpecialState};
        use crate::{Action, ConfigPlayer, DeckType, Game, GameConfig, MoveAction, PlayerType, Round};

        fn get_test_game(player_count: usize, bot_count: usize) -> Game {
            let mut game = Game::new();
            let mut players = Vec::with_capacity(player_count + bot_count);

            for id in 0..player_count {
                players.push(ConfigPlayer::Human { id });
            }

            for offset in 0..bot_count {
                players.push(ConfigPlayer::Bot {
                    id: player_count + offset,
                    ai_type: AIType::Smart,
                });
            }

            let config = GameConfig {
                players,
                rng_seed: 0,
                blind_size: 20,
                min_raise: 10,
                starting_chips: 1000,
                special_card_limit: 3,
                deck_type: DeckType::Standard,
                max_players: player_count + bot_count,
                round_limit: 30,
                max_bet_multiplier: None,
            };
            let _ = game.update_config(config);
            let _ = game.initialise();
            let _ = game.start();

            game
        }

        #[test]
        fn test_all_ai_types_can_be_configured_and_play() {
            let ai_types = [AIType::Safe, AIType::Risky, AIType::Smart, AIType::Random];

            for (idx, ai_type) in ai_types.into_iter().enumerate() {
                let mut game = Game::new();
                let config = GameConfig {
                    players: vec![
                        ConfigPlayer::Human { id: 0 },
                        ConfigPlayer::Bot { id: 1, ai_type },
                    ],
                    rng_seed: (idx + 1) as u64,
                    blind_size: 20,
                    min_raise: 10,
                    starting_chips: 1000,
                    special_card_limit: 3,
                    deck_type: DeckType::Standard,
                    max_players: 2,
                    round_limit: 30,
                    max_bet_multiplier: None,
                };
                assert!(game.update_config(config).is_ok());
                assert!(game.initialise().is_ok());
                assert!(game.start().is_ok());

                let mut ai = AI::new(ai_type);
                let action = ai.choose_next_action(1, &mut game);
                assert!(matches!(action, Action::Call | Action::Raise { .. } | Action::Fold));
            }
        }

        #[test]
        fn test_ai_resets_state_between_rounds() {
            let mut game = get_test_game(2, 0);
            let mut ai = AI::new(AIType::Smart);

            let preflop_action = ai.choose_next_action(0, &mut game);
            assert!(matches!(preflop_action, Action::Call | Action::Raise { .. } | Action::Fold));

            ai.on_turn_end();
            ai.on_new_street();

            game.round = Round::Flop;
            game.community = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("7", "h"),
                ExpandedCard::get_card("k", "d"),
            ];
            let flop_action = ai.choose_next_action(0, &mut game);
            assert!(matches!(flop_action, Action::Call | Action::Raise { .. } | Action::Fold));
        }

        #[test]
        fn test_ai_facing_bet_behavior() {
            let mut game = get_test_game(2, 0);

            // 1. Calling an affordable small raise with a decent pair
            let mut ai_caller = AI::new(AIType::Safe);
            game.bet = 30;
            game.players[0].round_bet = 20;
            game.players[0].cards = vec![
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("j", "h"),
            ];
            let call_action = ai_caller.choose_next_action(0, &mut game);
            assert_eq!(call_action, Action::Call);

            // 2. Folding when facing an overwhelming bet with weak holdings
            let mut ai_folder = AI::new(AIType::Safe);
            game.bet = 800;
            game.players[0].round_bet = 20;
            game.players[0].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            let fold_action = ai_folder.choose_next_action(0, &mut game);
            assert_eq!(fold_action, Action::Fold);

            // 3. Re-raising with a dominant hand
            let mut ai_raiser = AI::new(AIType::Risky);
            game.bet = 100;
            game.players[0].round_bet = 20;
            game.players[0].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            let raise_action = ai_raiser.choose_next_action(0, &mut game);
            assert!(matches!(raise_action, Action::Raise { .. }));

            // 4. Calling when player is already at the table's max bet limit
            let mut ai_max_bet = AI::new(AIType::Safe);
            game.ctx.max_bet_multiplier = Some(5);
            game.players[0].total_bet = 100;
            game.bet = 200;
            game.players[0].round_bet = 20;
            let max_action = ai_max_bet.choose_next_action(0, &mut game);
            assert_eq!(max_action, Action::Call);

            // 5. Calling when player has no chips left to raise
            let mut ai_all_in = AI::new(AIType::Risky);
            game.ctx.max_bet_multiplier = None;
            game.players[0].total_bet = 0;
            game.players[0].chips = 0;
            game.bet = 100;
            game.players[0].round_bet = 20;
            let all_in_action = ai_all_in.choose_next_action(0, &mut game);
            assert_eq!(all_in_action, Action::Call);
        }

        #[test]
        fn test_ai_uncontested_betting_behavior() {
            let mut game = get_test_game(2, 0);

            // 1. Checking when holding weak cards and no bet is needed
            let mut ai_checker = AI::new(AIType::Safe);
            game.bet = 20;
            game.players[0].round_bet = 20;
            game.players[0].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            let check_action = ai_checker.choose_next_action(0, &mut game);
            assert_eq!(check_action, Action::Call);

            // 2. Value-betting / Raising when holding a premium hand
            let mut ai_value_better = AI::new(AIType::Risky);
            game.bet = 20;
            game.players[0].round_bet = 20;
            game.players[0].chips = 1000;
            game.players[0].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            let value_action = ai_value_better.choose_next_action(0, &mut game);
            assert!(matches!(value_action, Action::Raise { .. }));

            // 3. Checking when already at table max-bet limit
            let mut ai_at_max = AI::new(AIType::Risky);
            game.ctx.max_bet_multiplier = Some(5);
            game.players[0].total_bet = 100;
            game.bet = 20;
            game.players[0].round_bet = 20;
            let at_max_action = ai_at_max.choose_next_action(0, &mut game);
            assert_eq!(at_max_action, Action::Call);
        }

        #[test]
        fn test_hand_value_hierarchy_and_street_dynamics() {
            let mut game = get_test_game(2, 0);
            let ai = AI::new(AIType::Smart);

            // 1. Empty cards with empty community have zero value
            assert_eq!(ai.evaluate_cards(&[], &game, None).effective_strength, 0.0);

            // 2. Preflop Chen-style ranking accuracy
            let aa = [ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("a", "h")];
            let kk = [ExpandedCard::get_card("k", "s"), ExpandedCard::get_card("k", "h")];
            let aks = [ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("k", "s")];
            let aqo = [ExpandedCard::get_card("a", "s"), ExpandedCard::get_card("q", "h")];
            let c72o = [ExpandedCard::get_card("7", "c"), ExpandedCard::get_card("2", "d")];
            let v_aa = ai.evaluate_cards(&aa, &game, None).effective_strength;
            let v_kk = ai.evaluate_cards(&kk, &game, None).effective_strength;
            let v_aks = ai.evaluate_cards(&aks, &game, None).effective_strength;
            let v_aqo = ai.evaluate_cards(&aqo, &game, None).effective_strength;
            let v_72o = ai.evaluate_cards(&c72o, &game, None).effective_strength;
            assert!(v_aa > v_kk && v_kk > v_aks && v_aks > v_aqo && v_aqo > v_72o);

            // 3. Postflop relative hand tier monotonicity + kickers
            let high_card = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("4", "h"),
                ExpandedCard::get_card("6", "d"),
                ExpandedCard::get_card("8", "c"),
                ExpandedCard::get_card("10", "s"),
            ];
            let pair = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("4", "d"),
                ExpandedCard::get_card("6", "c"),
                ExpandedCard::get_card("8", "s"),
            ];
            let two_pair = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("4", "d"),
                ExpandedCard::get_card("4", "c"),
                ExpandedCard::get_card("8", "s"),
            ];
            let trips = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("2", "d"),
                ExpandedCard::get_card("4", "c"),
                ExpandedCard::get_card("8", "s"),
            ];
            let straight = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("3", "h"),
                ExpandedCard::get_card("4", "d"),
                ExpandedCard::get_card("5", "c"),
                ExpandedCard::get_card("6", "s"),
            ];
            let flush = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("4", "s"),
                ExpandedCard::get_card("6", "s"),
                ExpandedCard::get_card("8", "s"),
                ExpandedCard::get_card("10", "s"),
            ];
            let full_house = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("2", "d"),
                ExpandedCard::get_card("3", "c"),
                ExpandedCard::get_card("3", "s"),
            ];
            let quads = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("2", "d"),
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("8", "s"),
            ];
            let straight_flush = vec![
                ExpandedCard::get_card("2", "s"),
                ExpandedCard::get_card("3", "s"),
                ExpandedCard::get_card("4", "s"),
                ExpandedCard::get_card("5", "s"),
                ExpandedCard::get_card("6", "s"),
            ];
            let royal_flush = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];

            let v_high = ai.evaluate_cards(&high_card, &game, None).effective_strength;
            let v_pair = ai.evaluate_cards(&pair, &game, None).effective_strength;
            let v_two_pair = ai.evaluate_cards(&two_pair, &game, None).effective_strength;
            let v_trips = ai.evaluate_cards(&trips, &game, None).effective_strength;
            let v_straight = ai.evaluate_cards(&straight, &game, None).effective_strength;
            let v_flush = ai.evaluate_cards(&flush, &game, None).effective_strength;
            let v_full_house = ai.evaluate_cards(&full_house, &game, None).effective_strength;
            let v_quads = ai.evaluate_cards(&quads, &game, None).effective_strength;
            let v_straight_flush = ai.evaluate_cards(&straight_flush, &game, None).effective_strength;
            let v_royal_flush = ai.evaluate_cards(&royal_flush, &game, None).effective_strength;

            assert!(v_pair > v_high, "Pair must rank above High Card");
            assert!(v_two_pair > v_pair, "Two Pair must rank above Pair");
            assert!(v_trips > v_two_pair, "Three of a Kind must rank above Two Pair");
            assert!(v_straight > v_trips, "Straight must rank above Three of a Kind");
            assert!(v_flush > v_straight, "Flush must rank above Straight");
            assert!(v_full_house > v_flush, "Full House must rank above Flush");
            assert!(v_quads > v_full_house, "Four of a Kind must rank above Full House");
            assert!(v_straight_flush > v_quads, "Straight Flush must rank above Four of a Kind");
            assert!(v_royal_flush > v_straight_flush, "Royal Flush must rank above Straight Flush");

            // 4. Street dynamics for drawing hands on Flop/Turn/River
            let drawing_hand = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("2", "c"),
            ];

            game.round = Round::Flop;
            let val_flop = ai.evaluate_cards(&drawing_hand, &game, None).effective_strength;

            game.round = Round::Turn;
            let val_turn = ai.evaluate_cards(&drawing_hand, &game, None).effective_strength;

            game.round = Round::River;
            let val_river = ai.evaluate_cards(&drawing_hand, &game, None).effective_strength;

            assert!(val_flop > val_turn, "Drawing potential on Flop must exceed Turn");
            assert!(val_turn > val_river, "Drawing potential on Turn must exceed River");

            // 5. Playing the board discount vs owning the pair in hole cards
            game.community = vec![
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("9", "d"),
                ExpandedCard::get_card("6", "c"),
                ExpandedCard::get_card("4", "s"),
            ];
            let rag_hole = vec![ExpandedCard::get_card("2", "c"), ExpandedCard::get_card("3", "d")];
            let val_on_board = ai.evaluate_cards(&rag_hole, &game, None).effective_strength;
            let k_top_pair = vec![ExpandedCard::get_card("k", "d"), ExpandedCard::get_card("a", "c")];
            let val_real_trips = ai.evaluate_cards(&k_top_pair, &game, None).effective_strength;
            assert!(val_on_board < 0.25 && val_real_trips > val_on_board);
        }

        #[test]
        fn test_ai_board_awareness_invalidations_and_visible_opponents() {
            let mut game = get_test_game(2, 0);
            let ai = AI::new(AIType::Smart);
            let p0_id = game.players[0].id;
            game.round = Round::Flop;

            // Top pair vs bottom pair on same board, and top pair + A kicker vs 2 kicker
            game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("8", "c"),
                ExpandedCard::get_card("4", "h"),
            ];
            let top_a = [ExpandedCard::get_card("k", "s"), ExpandedCard::get_card("a", "d")];
            let top_2 = [ExpandedCard::get_card("k", "s"), ExpandedCard::get_card("2", "d")];
            let bottom = [ExpandedCard::get_card("4", "s"), ExpandedCard::get_card("5", "d")];
            let s_top_a = ai.evaluate_cards(&top_a, &game, Some(p0_id)).effective_strength;
            let s_top_2 = ai.evaluate_cards(&top_2, &game, Some(p0_id)).effective_strength;
            let s_bottom = ai.evaluate_cards(&bottom, &game, Some(p0_id)).effective_strength;
            assert!(s_top_a > s_top_2 && s_top_2 > s_bottom);

            // Wet 4-flush board penalizes a pair compared to a dry board
            let dry_board = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("7", "c"),
                ExpandedCard::get_card("2", "h"),
                ExpandedCard::get_card("9", "s"),
            ];
            let wet_4flush_board = vec![
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("7", "h"),
                ExpandedCard::get_card("3", "h"),
                ExpandedCard::get_card("9", "h"),
            ];
            game.round = Round::Turn;
            game.community = dry_board;
            let on_dry = ai.evaluate_cards(&top_a, &game, None).effective_strength;
            game.community = wet_4flush_board.clone();
            let on_wet = ai.evaluate_cards(&top_a, &game, None).effective_strength;
            assert!(on_dry > on_wet, "Pair must be penalized on 4-flush board");

            // Invalidating Flush clears the flush danger penalty
            let flush_inv = SpecialCard::InvalidateFlush;
            game.players[0].special_cards.push(flush_inv);
            let _ = flush_inv.use_card(p0_id, None, None, Some(0), &mut game, &mut Vec::new());
            let texture = BoardTexture::analyse(&game.community, &game);
            assert_eq!(texture.flush_threat, 0.0);
            let after_inv = ai.evaluate_cards(&top_a, &game, None).effective_strength;
            assert!(after_inv > on_wet, "Invalidated Flush should remove flush penalty");
            game.special = SpecialState::default();

            // Legally visible opponent Flush reduces bot's perceived strength of a Pair
            game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("7", "d"),
                ExpandedCard::get_card("2", "d"),
            ];
            let without_vis = ai.evaluate_cards(&top_a, &game, Some(p0_id)).effective_strength;
            game.players[1].cards = vec![
                ExpandedCard::get_card("a", "d"),
                ExpandedCard::get_card("q", "d"),
            ];
            game.players[1].card_visibility = vec![vec![p0_id], vec![p0_id]];
            let with_vis = ai.evaluate_cards(&top_a, &game, Some(p0_id)).effective_strength;
            assert!(with_vis < without_vis, "Visible winning opponent hand must lower perceived strength");
        }

        #[test]
        fn test_ai_blackjack_and_special_card_usage() {
            // 1. WithdrawBet is chosen instead of folding when chips are invested
            let mut game = get_test_game(1, 1);
            let bot_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Computer(_)))
                .unwrap();
            game.players[bot_idx].player_type = PlayerType::Computer(AI::new(AIType::Safe));
            game.players[bot_idx].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            game.players[bot_idx].total_bet = 100;
            game.players[bot_idx].round_bet = 20;
            game.bet = 900;
            game.players[bot_idx].special_cards = vec![SpecialCard::WithdrawBet];
            let ai_wb = AI::new(AIType::Safe);
            assert_eq!(
                ai_wb.evaluate_cards(&game.players[bot_idx].cards, &game, None).effective_strength < 0.3,
                true
            );
            let mut bot = AI::new(AIType::Safe);
            let wb_action = bot.choose_next_action(bot_idx, &mut game);
            assert_eq!(
                wb_action,
                Action::PlaySpecial {
                    card: SpecialCard::WithdrawBet,
                    target_id: None,
                    card_index: None,
                    slot_index: Some(0),
                }
            );

            // 2. Blackjack card played in Preflop when holding 20 vs weak hand, NOT played on Flop
            let mut bj_game = get_test_game(1, 1);
            let b_idx = bj_game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Computer(_)))
                .unwrap();
            bj_game.round = Round::Preflop;
            bj_game.community.clear();
            bj_game.players[b_idx].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("k", "d"),
            ];
            bj_game.players[b_idx].special_cards = vec![SpecialCard::Blackjack];
            let mut bj_bot = AI::new(AIType::Smart);
            let bj_action = bj_bot.choose_next_action(b_idx, &mut bj_game);
            assert_eq!(
                bj_action,
                Action::PlaySpecial {
                    card: SpecialCard::Blackjack,
                    target_id: None,
                    card_index: None,
                    slot_index: Some(0),
                }
            );
            bj_game.round = Round::Flop;
            bj_game.community = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("5", "d"),
                ExpandedCard::get_card("8", "h"),
            ];
            let mut bj_bot_flop = AI::new(AIType::Smart);
            assert!(
                !matches!(
                    bj_bot_flop.choose_next_action(b_idx, &mut bj_game),
                    Action::PlaySpecial { card: SpecialCard::Blackjack, .. }
                ),
                "Blackjack must not be played after Preflop"
            );

            // 3. InvalidateFlush played on 3-flush board when holding Pair, NOT played when holding Flush
            let mut inv_game = get_test_game(2, 0);
            inv_game.round = Round::Flop;
            inv_game.community = vec![
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("9", "h"),
                ExpandedCard::get_card("4", "h"),
            ];
            inv_game.players[0].cards = vec![
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("k", "d"),
            ];
            inv_game.players[0].special_cards = vec![SpecialCard::InvalidateFlush];
            let mut inv_bot = AI::new(AIType::Smart);
            assert_eq!(
                inv_bot.choose_next_action(0, &mut inv_game),
                Action::PlaySpecial {
                    card: SpecialCard::InvalidateFlush,
                    target_id: None,
                    card_index: None,
                    slot_index: Some(0),
                }
            );

            inv_game.players[0].cards = vec![
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("q", "h"),
            ];
            assert!(!matches!(
                inv_bot.choose_next_action(0, &mut inv_game),
                Action::PlaySpecial {
                    card: SpecialCard::InvalidateFlush,
                    ..
                }
            ));

            // 4. Recycler discards a dead postflop DraftStar
            let mut rec_game = get_test_game(2, 0);
            rec_game.round = Round::Flop;
            rec_game.players[0].special_cards = vec![SpecialCard::Recycler, SpecialCard::DraftStar];
            rec_game.players[0].cards = vec![
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("k", "d"),
            ];
            let mut rec_bot = AI::new(AIType::Smart);
            assert_eq!(
                rec_bot.choose_next_action(0, &mut rec_game),
                Action::DiscardSpecial { card_index: 1 }
            );

            // 5. Draft choice prefers high-value card over low-value common card
            let draft_choice = rec_bot.choose_draft_option(
                &[SpecialCard::DrawClub, SpecialCard::ExtraSlot],
                0,
                &rec_game,
            );
            assert_eq!(draft_choice, 1);

            // 6. Bot turn cap prevents infinite loop when SpecialRefunder or multiple specials exist
            let mut cap_game = get_test_game(1, 1);
            let cap_bot_idx = cap_game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Computer(_)))
                .unwrap();
            let cap_human_idx = 1 - cap_bot_idx;
            let cap_human_id = cap_game.players[cap_human_idx].id;
            cap_game.special.set_extra_special_capacity(cap_game.players[cap_bot_idx].id, 3);
            cap_game.players[cap_bot_idx].special_cards = vec![
                SpecialCard::ChipBoost,
                SpecialCard::ChipBoost,
                SpecialCard::ChipBoost,
                SpecialCard::ChipBoost,
                SpecialCard::ChipBoost,
            ];
            cap_game.turn_index = cap_human_idx;
            let evs = cap_game.player_move(cap_human_id, crate::Action::Call).unwrap();
            let special_plays = evs
                .iter()
                .filter(|e| {
                    e.actor_id == Some(cap_game.players[cap_bot_idx].id)
                        && matches!(e.action, MoveAction::Action { action: Action::PlaySpecial { .. }, .. })
                })
                .count();
            assert!(special_plays <= 3, "Bot must respect max_specials_per_turn cap");
        }

        #[test]
        fn test_ai_archetypes_diverge_on_borderline_hands_and_persist_state() {
            let mut game = get_test_game(2, 0);
            game.round = Round::Flop;
            game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("3", "s"),
            ];
            game.players[0].cards = vec![
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("k", "s"),
            ];
            game.players[0].chips = 1000;
            game.players[0].round_bet = 20;
            game.bet = 160; // sizable raise against top pair top kicker

            let mut safe_bot = AI::new(AIType::Safe);
            let mut risky_bot = AI::new(AIType::Risky);
            // Facing a pot-sized bet with Top Pair Top Kicker: Safe folds, Risky calls.
            game.round_pool = 120;
            game.bet = 160;
            let safe_decision = safe_bot.choose_next_action(0, &mut game);
            let risky_decision = risky_bot.choose_next_action(0, &mut game);
            assert_ne!(safe_decision, risky_decision);

            // Risky raises on checked-to top pair at least within its max_raises_per_street cap, then stops raising.
            let mut loop_bot = AI::new(AIType::Risky);
            game.bet = 20;
            game.players[0].round_bet = 20;
            game.players[0].cards = vec![
                ExpandedCard::get_card("10", "s"),
                ExpandedCard::get_card("j", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("a", "s"),
            ];
            let mut raises = 0;
            for _ in 0..5 {
                if matches!(loop_bot.choose_next_action(0, &mut game), Action::Raise { .. }) {
                    raises += 1;
                }
            }
            assert_eq!(raises, loop_bot.profile().max_raises_per_street());
        }

        #[test]
        fn test_made_hand_tiers_strictly_non_overlapping() {
            let mut game = get_test_game(2, 0);
            let ai = AI::new(AIType::Smart);
            game.round = Round::Turn;

            // Even worst-case TwoPair on a paired board must still score higher made_strength than AA overpair,
            // while effective_strength drops via board_penalty on wet/paired boards.
            game.community = vec![
                ExpandedCard::get_card("8", "c"),
                ExpandedCard::get_card("8", "d"),
                ExpandedCard::get_card("5", "h"),
                ExpandedCard::get_card("2", "s"),
            ];
            let low_two_pair_hole = [ExpandedCard::get_card("3", "c"), ExpandedCard::get_card("3", "d")];
            let eval_two_pair = ai.evaluate_cards(&low_two_pair_hole, &game, None);

            game.community = vec![
                ExpandedCard::get_card("k", "c"),
                ExpandedCard::get_card("7", "d"),
                ExpandedCard::get_card("4", "h"),
                ExpandedCard::get_card("2", "s"),
            ];
            let aa_overpair_hole = [ExpandedCard::get_card("a", "c"), ExpandedCard::get_card("a", "d")];
            let eval_overpair = ai.evaluate_cards(&aa_overpair_hole, &game, None);

            assert_eq!(eval_two_pair.hand_type, HandType::TwoPair);
            assert_eq!(eval_overpair.hand_type, HandType::Pair);
            assert!(
                eval_two_pair.made_strength > eval_overpair.made_strength,
                "Lowest TwoPair on paired board ({}) must outrank highest Pair ({})",
                eval_two_pair.made_strength,
                eval_overpair.made_strength
            );
            assert!(eval_two_pair.board_penalty > 0.0);

            // Even worst-case Flush on a 4-flush board must outrank Ace-high Straight in made_strength.
            game.community = vec![
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("q", "h"),
                ExpandedCard::get_card("9", "h"),
            ];
            let low_flush_hole = [ExpandedCard::get_card("3", "h"), ExpandedCard::get_card("4", "c")];
            let eval_flush = ai.evaluate_cards(&low_flush_hole, &game, None);

            game.community = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("q", "c"),
                ExpandedCard::get_card("2", "h"),
            ];
            let broadway_hole = [ExpandedCard::get_card("j", "s"), ExpandedCard::get_card("10", "d")];
            let eval_straight = ai.evaluate_cards(&broadway_hole, &game, None);

            assert_eq!(eval_flush.hand_type, HandType::Flush);
            assert_eq!(eval_straight.hand_type, HandType::Straight);
            assert!(
                eval_flush.made_strength > eval_straight.made_strength,
                "Low Flush on 4-flush board ({}) must outrank Ace-high Straight ({})",
                eval_flush.made_strength,
                eval_straight.made_strength
            );
            assert!(eval_flush.board_penalty > 0.0);
        }

        #[test]
        fn test_custom_profiles_diverge_across_betting_bluffing_specials_and_drafts() {
            // (a) Borderline call/fold divergence driven by caution vs aggression
            let mut call_game = get_test_game(2, 0);
            call_game.round = Round::Flop;
            call_game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("3", "s"),
            ];
            call_game.players[0].cards = vec![
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("k", "s"),
            ];
            call_game.players[0].chips = 1000;
            call_game.players[0].round_bet = 20;
            call_game.round_pool = 160;
            call_game.bet = 120;

            let cautious_profile = BotProfile {
                aggression: 0.10,
                caution: 0.95,
                intelligence: 0.85,
                bluff: 0.0,
                randomness: 0.0,
            };
            let aggressive_profile = BotProfile {
                aggression: 0.95,
                caution: 0.05,
                intelligence: 0.50,
                bluff: 0.40,
                randomness: 0.0,
            };

            let mut cautious_folds = 0usize;
            let mut aggressive_continues = 0usize;
            for trial in 0..10u64 {
                call_game.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(100 + trial);
                let mut b_cautious = AI::with_profile(cautious_profile);
                if matches!(b_cautious.choose_next_action(0, &mut call_game), Action::Fold) {
                    cautious_folds += 1;
                }
                let mut b_aggr = AI::with_profile(aggressive_profile);
                if !matches!(b_aggr.choose_next_action(0, &mut call_game), Action::Fold) {
                    aggressive_continues += 1;
                }
            }
            assert!(cautious_folds >= 8);
            assert!(aggressive_continues >= 8);

            // (b) River pure bluffing works with bluff > 0 and draw_equity == 0 (no AIType::Random special case)
            let mut river_game = get_test_game(2, 0);
            river_game.round = Round::River;
            river_game.bet = 20;
            river_game.players[0].round_bet = 20;
            river_game.players[0].chips = 1000;
            river_game.community = vec![
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("q", "s"),
                ExpandedCard::get_card("j", "d"),
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("4", "h"),
            ];
            river_game.players[0].cards = vec![
                ExpandedCard::get_card("2", "c"),
                ExpandedCard::get_card("7", "d"),
            ];
            let honest_profile = BotProfile {
                aggression: 0.40,
                caution: 0.50,
                intelligence: 0.85,
                bluff: 0.0,
                randomness: 0.0,
            };
            let bluffer_profile = BotProfile {
                aggression: 0.85,
                caution: 0.15,
                intelligence: 0.75,
                bluff: 0.90,
                randomness: 0.0,
            };
            let mut honest_raises = 0usize;
            let mut bluffer_raises = 0usize;
            for trial in 0..30u64 {
                river_game.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(200 + trial);
                let mut honest = AI::with_profile(honest_profile);
                if matches!(honest.choose_next_action(0, &mut river_game), Action::Raise { .. }) {
                    honest_raises += 1;
                }
                let mut bluffer = AI::with_profile(bluffer_profile);
                if matches!(bluffer.choose_next_action(0, &mut river_game), Action::Raise { .. }) {
                    bluffer_raises += 1;
                }
            }
            assert_eq!(honest_raises, 0);
            assert!(bluffer_raises >= 5, "High-bluff profile should pure-bluff on River");

            // (c) Special-card willingness diverges cleanly: AnteUp vs InvalidateFlush
            let mut sp_game = get_test_game(2, 0);
            sp_game.round = Round::Flop;
            sp_game.community = vec![
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("9", "h"),
                ExpandedCard::get_card("4", "h"),
            ];
            sp_game.players[0].cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "d"),
            ];
            sp_game.players[0].special_cards = vec![SpecialCard::AnteUp];
            let mut c_bot = AI::with_profile(cautious_profile);
            let mut a_bot = AI::with_profile(aggressive_profile);
            assert!(!matches!(
                c_bot.choose_next_action(0, &mut sp_game),
                Action::PlaySpecial { card: SpecialCard::AnteUp, .. }
            ));
            assert!(matches!(
                a_bot.choose_next_action(0, &mut sp_game),
                Action::PlaySpecial { card: SpecialCard::AnteUp, .. }
            ));

            // (d) Draft selection diverges on equal-rarity (Common) cards by role affinity
            let draft_options = [SpecialCard::ReplaceCardCommunity, SpecialCard::RaiseBlock];
            let c_draft_bot = AI::with_profile(cautious_profile);
            let b_draft_bot = AI::with_profile(bluffer_profile);
            assert_eq!(c_draft_bot.choose_draft_option(&draft_options, 0, &sp_game), 0);
            assert_eq!(b_draft_bot.choose_draft_option(&draft_options, 0, &sp_game), 1);

            // (e) High-randomness profile exhibits stochastic non-determinism across draws
            let mut chaos_game = get_test_game(2, 0);
            chaos_game.round = Round::Turn;
            chaos_game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("3", "s"),
                ExpandedCard::get_card("7", "h"),
            ];
            chaos_game.players[0].cards = vec![
                ExpandedCard::get_card("k", "h"),
                ExpandedCard::get_card("10", "s"),
            ];
            chaos_game.players[0].chips = 1000;
            chaos_game.players[0].round_bet = 20;
            chaos_game.round_pool = 100;
            chaos_game.bet = 100;
            let erratic_profile = BotProfile {
                aggression: 0.50,
                caution: 0.45,
                intelligence: 0.25,
                bluff: 0.35,
                randomness: 0.95,
            };
            let mut seen_fold = false;
            let mut seen_call = false;
            let mut seen_raise = false;
            for trial in 0..40u64 {
                chaos_game.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(300 + trial);
                let mut erratic = AI::with_profile(erratic_profile);
                match erratic.choose_next_action(0, &mut chaos_game) {
                    Action::Fold => seen_fold = true,
                    Action::Call => seen_call = true,
                    Action::Raise { .. } => seen_raise = true,
                    _ => {}
                }
            }
            assert!(
                (seen_fold as u8 + seen_call as u8 + seen_raise as u8) >= 2,
                "High-randomness bot must mix actions stochastically on borderline spots"
            );
        }

        #[test]
        fn test_smart_bot_preflop_calling_and_ante_flop_special_incentives() {
            let mut game = get_test_game(2, 0);
            game.round = Round::Preflop;
            game.bet = 20;
            game.round_pool = 30;
            game.players[0].round_bet = 10;
            game.players[0].total_bet = 10;
            game.players[0].chips = 1000;
            game.ctx.special_card_limit = 4;
            game.players[0].special_cards.clear();
            // Medium-playable suited connector should rarely fold preflop to a 10-chip complete
            game.players[0].cards = vec![
                ExpandedCard::get_card("8", "h"),
                ExpandedCard::get_card("7", "h"),
            ];

            let mut calls_or_raises = 0usize;
            for trial in 0..30u64 {
                game.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(500 + trial);
                let mut smart = AI::new(AIType::Smart);
                if !matches!(smart.choose_next_action(0, &mut game), Action::Fold) {
                    calls_or_raises += 1;
                }
            }
            assert!(
                calls_or_raises >= 24,
                "Smart bot should defend cheap preflop opens with playable hands for flop equity/special card (continued {}/30)",
                calls_or_raises
            );

            // Marginal hand folds more often without open special slot & flat ante than with rising ante + open slot
            let mut marginal = get_test_game(2, 0);
            marginal.round = Round::Preflop;
            marginal.bet = 40;
            marginal.round_pool = 60;
            marginal.players[0].round_bet = 20;
            marginal.players[0].total_bet = 20;
            marginal.players[0].chips = 1000;
            marginal.players[0].cards = vec![
                ExpandedCard::get_card("9", "c"),
                ExpandedCard::get_card("4", "d"),
            ];
            marginal.ctx.special_card_limit = 0;

            let mut folds_no_incentive = 0usize;
            for trial in 0..30u64 {
                marginal.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(700 + trial);
                let mut smart = AI::new(AIType::Smart);
                if matches!(smart.choose_next_action(0, &mut marginal), Action::Fold) {
                    folds_no_incentive += 1;
                }
            }

            marginal.ctx.special_card_limit = 4;
            marginal.special.rounds_since_ante_up = 4;
            let mut folds_with_incentive = 0usize;
            for trial in 0..30u64 {
                marginal.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(700 + trial);
                let mut smart = AI::new(AIType::Smart);
                if matches!(smart.choose_next_action(0, &mut marginal), Action::Fold) {
                    folds_with_incentive += 1;
                }
            }
            assert!(
                folds_with_incentive < folds_no_incentive,
                "Rising ante and open flop special slot should reduce folding ({} vs {})",
                folds_with_incentive,
                folds_no_incentive
            );
        }

        #[test]
        fn risky_bot_does_not_hoard_max_special_cards() {
            let mut game = get_test_game(1, 1);
            game.round = Round::Flop;
            game.community = vec![
                ExpandedCard::get_card("k", "d"),
                ExpandedCard::get_card("7", "h"),
                ExpandedCard::get_card("3", "c"),
            ];
            let bot_idx = game
                .players
                .iter()
                .position(|p| matches!(p.player_type, PlayerType::Computer(_)))
                .unwrap();
            game.ctx.special_card_limit = 4;
            game.players[bot_idx].cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("9", "c"),
            ];
            // Situational / unsupported / draw-mod cards that previously left Risky stuck at 4/4 capacity
            game.players[bot_idx].special_cards = vec![
                SpecialCard::HandSwap,
                SpecialCard::DrawCardCommunity,
                SpecialCard::ReplaceCardCommunity,
                SpecialCard::DrawHigherThanLast,
            ];

            let mut played_or_discarded = 0usize;
            for trial in 0..20u64 {
                game.ctx.rng = rand_chacha::ChaCha12Rng::seed_from_u64(900 + trial);
                let mut risky = AI::new(AIType::Risky);
                let action = risky.choose_next_action(bot_idx, &mut game);
                if matches!(action, Action::PlaySpecial { .. } | Action::DiscardSpecial { .. }) {
                    played_or_discarded += 1;
                }
            }
            assert!(
                played_or_discarded >= 16,
                "Risky bot at full capacity should actively play or clear slots instead of hoarding ({}/20)",
                played_or_discarded
            );
        }
    }

    #[cfg(test)]
    mod poker_tests {
        use crate::poker::*;

        #[test]
        fn extract_hand_does_not_underflow_when_representation_exceeds_hand_size() {
            let cards = vec![
                ExpandedCard::get_card("a", "s"),
                ExpandedCard::get_card("a", "h"),
                ExpandedCard::get_card("a", "d"),
                ExpandedCard::get_card("a", "c"),
                ExpandedCard::get_card("k", "s"),
                ExpandedCard::get_card("k", "h"),
            ];

            let result = crate::poker::get_representation(&cards, vec![3, 2], None, 4);

            assert!(result.is_none());
        }
    }
}