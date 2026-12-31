use std::collections::HashSet;

use crate::api::*;
use crate::poker::{ExpandedCard, HAND_TYPES};
use crate::special::*;
use crate::wasm::{GameAPI, get_special_card_catalog};
use crate::{Action, Game, GameError, MoveAction, Round};
use super::{TestGameBuilder, play_special, play_special_target};

#[test]
fn parse_action_and_enum_serde_wire_contracts_cover_valid_and_invalid_inputs() {
    assert_eq!(parse_action(r#"{"type":"call"}"#).unwrap(), Action::Call);
    assert_eq!(parse_action(r#"{"type":"fold"}"#).unwrap(), Action::Fold);
    assert_eq!(parse_action(r#"{"type":"timeout"}"#).unwrap(), Action::Timeout);
    assert_eq!(parse_action(r#"{"type":"raise","amount":50}"#).unwrap(), Action::Raise { amount: 50 });
    assert_eq!(
        parse_action(r#"{"type":"discardSpecial","cardIndex":2}"#).unwrap(),
        Action::DiscardSpecial { card_index: 2 }
    );
    assert_eq!(
        parse_action(r#"{"type":"playSpecial","card":"rank_boost","targetId":1,"cardIndex":0,"slotIndex":3}"#).unwrap(),
        Action::PlaySpecial {
            card: SpecialCard::RankBoost,
            target_id: Some(1),
            card_index: Some(0),
            slot_index: Some(3),
        }
    );

    // Invalid payloads rejected
    for bad in [
        "",
        "{",
        r#"{"type":"raise","amount":0}"#,
        r#"{"type":"raise","amount":-5}"#,
        r#"{"type":"raise","amount":12.5}"#,
        r#"{"type":"playSpecial","card":"unknown_card"}"#,
        r#"{"type":"playSpecial","card":"chip_boost","slotIndex":-1}"#,
        r#"{"type":"discardSpecial"}"#,
    ] {
        assert_eq!(parse_action(bad).unwrap_err(), GameError::InvalidAction, "Should reject {}", bad);
    }

    // PlayAnimation, SpecialCardRarity, HandType, and key MoveAction wire contracts
    assert_eq!(serde_json::to_string(&PlayAnimation::Center).unwrap(), "\"center\"");
    assert_eq!(serde_json::to_string(&PlayAnimation::Click).unwrap(), "\"click\"");
    assert_eq!(serde_json::to_string(&PlayAnimation::None).unwrap(), "\"none\"");
    assert_eq!(serde_json::to_string(&SpecialCardRarity::Common).unwrap(), "\"common\"");
    assert_eq!(serde_json::to_string(&SpecialCardRarity::Uncommon).unwrap(), "\"uncommon\"");
    assert_eq!(serde_json::to_string(&SpecialCardRarity::Rare).unwrap(), "\"rare\"");
    assert_eq!(serde_json::to_string(&SpecialCardRarity::Legendary).unwrap(), "\"legendary\"");
    for ht in HAND_TYPES {
        assert!(!serde_json::to_string(&ht).unwrap().is_empty());
    }

    assert_eq!(
        serde_json::to_value(&MoveAction::LoseChips { amount: 25, target_slot: Some(1) }).unwrap(),
        serde_json::json!({ "type": "loseChips", "amount": 25, "targetSlot": 1 })
    );
    assert_eq!(
        serde_json::to_value(&MoveAction::DealSpecial { count: 1, source_slot: Some(2) }).unwrap(),
        serde_json::json!({ "type": "dealSpecial", "count": 1, "sourceSlot": 2 })
    );
    assert_eq!(
        serde_json::to_value(&MoveAction::ReplaceSpecial { index: 2 }).unwrap(),
        serde_json::json!({ "type": "replaceSpecial", "index": 2 })
    );
    assert_eq!(
        serde_json::to_value(&MoveAction::SwapHands { target_id: 1 }).unwrap(),
        serde_json::json!({ "type": "swapHands", "targetId": 1 })
    );
    assert_eq!(
        serde_json::to_value(&MoveAction::HandSwapFailed).unwrap(),
        serde_json::json!({ "type": "handSwapFailed" })
    );

    assert_eq!(ModifierDuration::from_expiry(ModifierExpiry::OnGameEnd), ModifierDuration::Game);
    assert_eq!(ModifierDuration::from_expiry(ModifierExpiry::OnCardDraw { count: 1 }), ModifierDuration::Draws(1));
    assert_eq!(ModifierDuration::from_expiry(ModifierExpiry::OnPlayerTurn { count: 2, player_id: 0 }), ModifierDuration::TurnRotations(2));
    assert_eq!(ModifierDuration::from_expiry(ModifierExpiry::OnHandStart { count: 3 }), ModifierDuration::Hands(3));
    assert_eq!(ModifierDuration::from_expiry(ModifierExpiry::OnHandEnd { count: 1 }), ModifierDuration::Hands(1));
    for (duration, expected) in [
        (ModifierDuration::WhileHeld, "Duration: While Held"),
        (ModifierDuration::Game, "Duration: Game"),
        (ModifierDuration::Draws(1), "Duration: 1 Draw"),
        (ModifierDuration::Draws(2), "Duration: 2 Draws"),
        (ModifierDuration::TurnRotations(1), "Duration: 1 Turn Rotation"),
        (ModifierDuration::TurnRotations(2), "Duration: 2 Turn Rotations"),
        (ModifierDuration::Hands(1), "Duration: 1 Hand"),
        (ModifierDuration::Hands(3), "Duration: 3 Hands"),
    ] {
        assert_eq!(serde_json::to_value(duration).unwrap(), serde_json::json!(expected));
    }
}

#[test]
fn special_card_catalog_json_is_complete_unique_and_roundtrips_through_parse_action() {
    let raw = special_card_catalog_json();
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let entries = parsed.as_array().unwrap();
    assert_eq!(entries.len(), ALL_SPECIAL_CARDS.len());

    let mut ids = HashSet::new();
    let mut labels = HashSet::new();
    for entry in entries {
        let id = entry["id"].as_str().unwrap();
        let label = entry["label"].as_str().unwrap();
        let desc = entry["description"].as_str().unwrap();
        assert!(!id.is_empty() && ids.insert(id));
        assert!(!label.is_empty() && labels.insert(label));
        assert!(!desc.is_empty());
        let card = SpecialCard::from_str(id).unwrap();
        assert_eq!(entry["isHeld"].as_bool(), Some(card.is_held()));
        assert_eq!(entry["isUsableHeld"].as_bool(), Some(card.is_usable_held()));

        let expected_anim = if card.is_held() {
            if card.is_usable_held() { "click" } else { "none" }
        } else if card == SpecialCard::CardMimic {
            "none"
        } else {
            "center"
        };
        assert_eq!(entry["playAnimation"].as_str(), Some(expected_anim));

        // Roundtrip every catalog ID through parse_action
        let action_json = format!(r#"{{"type":"playSpecial","card":"{}"}}"#, id);
        assert!(matches!(parse_action(&action_json), Ok(Action::PlaySpecial { card: c, .. }) if c == card));
    }

    assert!(serde_json::from_str::<SpecialCard>("\"chipBoost\"").is_err());
    assert!(SpecialCard::VendingMachine.def().description.catalogue().contains("consumable"));
    assert!(SpecialCard::SpecialSpread.def().description.catalogue().contains("consumable"));

    for id in ["five_leaf_clover", "photocopier", "ante_up", "income_boost", "special_refunder"] {
        let entry = entries.iter().find(|e| e["id"].as_str() == Some(id)).unwrap();
        let adv = entry["advancedDescription"].as_str().expect("expected advancedDescription");
        assert!(!adv.trim().is_empty(), "empty advancedDescription for {}", id);
    }
    let remove_entry = entries.iter().find(|e| e["id"].as_str() == Some("remove_card_community")).unwrap();
    assert!(remove_entry.get("advancedDescription").is_none());

    for (id, expected_tag) in [
        ("blackjack", "Preflop Only"),
        ("draft_star", "Preflop Only"),
        ("special_spread", "Draft Only"),
        ("special", "Secret"),
        ("discard", "Secret"),
        ("draw", "Secret"),
    ] {
        let entry = entries.iter().find(|e| e["id"].as_str() == Some(id)).unwrap();
        assert_eq!(entry["tags"], serde_json::json!([expected_tag]), "unexpected tags for {}", id);
    }
    let chip_boost_entry = entries.iter().find(|e| e["id"].as_str() == Some("chip_boost")).unwrap();
    assert!(chip_boost_entry.get("tags").is_none());
}

#[test]
fn view_game_state_enforces_privacy_is_turn_modifiers_and_all_turn_actions() {
    // 1. Room -> Preround -> Preflop -> WinnerDraft -> Showdown -> GameEnd is_turn & privacy checks
    let mut game = Game::new();
    game.update_config(TestGameBuilder::new().humans(2).special_limit(4).max_bet_multiplier(Some(25)).build_config()).unwrap();
    assert!(view_game_state(&game, 0).players.iter().all(|p| !p.is_turn));

    game.initialise().unwrap();
    assert!(view_game_state(&game, 0).players.iter().all(|p| !p.is_turn));

    game.start().unwrap();
    let active = game.get_current_turn_player_id();
    let other = game.players.iter().find(|p| p.id != active).unwrap().id;
    let active_idx = game.get_player_index(active).unwrap();
    let other_idx = game.get_player_index(other).unwrap();

    game.players[active_idx].special_cards = vec![SpecialCard::Recycler, SpecialCard::ChipBoost, SpecialCard::CowboyHat];
    game.players[other_idx].special_cards = vec![SpecialCard::ChipBoost];

    let active_view = view_game_state(&game, active);
    let active_json = serde_json::to_value(&active_view).unwrap();
    let special_cards_json = active_json["players"][active_idx]["specialCards"].as_array().unwrap();
    assert!(special_cards_json[0].get("advancedDescription").and_then(|v| v.as_str()).is_some());
    assert!(special_cards_json[1].get("advancedDescription").and_then(|v| v.as_str()).is_some());
    assert!(special_cards_json[2].get("advancedDescription").and_then(|v| v.as_str()).is_some());
    assert!(active_view.players[active_idx].is_turn);
    assert!(!active_view.players[other_idx].is_turn);
    assert!(active_view.players[active_idx].hole_cards.iter().all(|c| matches!(c, CardView::Visible { .. })));
    assert!(active_view.players[other_idx].hole_cards.iter().all(|c| matches!(c, CardView::Hidden)));
    assert!(active_view.players[other_idx].special_cards.iter().all(|c| matches!(c, CardView::Hidden)));
    assert!(active_view.players[other_idx].turn_actions.is_none());

    // All 7 ViewerTurnActions fields checked accurately
    let ta = active_view.players[active_idx].turn_actions.as_ref().unwrap();
    assert!(ta.can_raise);
    assert_eq!(ta.call_cost, 10);
    assert_eq!(ta.min_raise, 10);
    assert_eq!(ta.max_raise, 480); // max_bet = 25*20 = 500 -> minus BB 20 = 480
    assert_eq!(ta.effective_min_raise, 10);
    assert_eq!(ta.special_cards_usable, vec![false, true, false]);
    assert_eq!(ta.special_cards_recyclable, vec![false, true, false]);

    // RaiseBlock disables can_raise; SpecialBlock disables special_cards_usable while leaving recycling enabled
    let mut blk = TestGameBuilder::new().humans(2).special_limit(4).started();
    let b0 = blk.get_current_turn_player_id();
    let b1 = blk.players.iter().find(|p| p.id != b0).unwrap().id;
    let b0_idx = blk.get_player_index(b0).unwrap();
    let b1_idx = blk.get_player_index(b1).unwrap();
    blk.players[b0_idx].special_cards = vec![SpecialCard::RaiseBlock];
    play_special(&mut blk, b0, SpecialCard::RaiseBlock).unwrap();
    assert!(!view_game_state(&blk, b0).players[b0_idx].turn_actions.as_ref().unwrap().can_raise);
    blk.player_move(b0, Action::Call).unwrap();
    blk.players[b1_idx].special_cards = vec![SpecialCard::SpecialBlock];
    play_special(&mut blk, b1, SpecialCard::SpecialBlock).unwrap();
    blk.player_move(b1, Action::Call).unwrap();
    let fl_actor = blk.get_current_turn_player_id();
    let fl_idx = blk.get_player_index(fl_actor).unwrap();
    blk.players[fl_idx].special_cards = vec![SpecialCard::Recycler, SpecialCard::ChipBoost];
    let fl_view = view_game_state(&blk, fl_actor);
    let fl_ta = fl_view.players[fl_idx].turn_actions.as_ref().unwrap();
    assert!(fl_ta.special_cards_usable.iter().all(|&u| !u));
    assert_eq!(fl_ta.special_cards_recyclable, vec![false, true]);

    // Held modifier views stay private to holder and excluded from public_modifier_views
    assert!(active_view.modifiers.iter().any(|m| m.is_held && m.is_personal && m.icon == "cowboy_hat" && m.duration == ModifierDuration::WhileHeld));
    assert!(view_game_state(&game, other).modifiers.iter().all(|m| !m.is_held));
    assert!(public_modifier_views(&game).iter().all(|m| !m.is_held && !m.is_personal));

    // RevealCard placeholder & Joker/Unmarked formatting
    game.players[active_idx].special_cards.clear();
    game.players[active_idx].special_cards.push(SpecialCard::RevealCard);
    game.players[other_idx].cards[0] = ExpandedCard::get_joker();
    play_special_target(&mut game, active, SpecialCard::RevealCard, Some(other), Some(0)).unwrap();
    assert!(view_game_state(&game, active).modifiers.iter().any(|m| m.icon == "reveal_card" && m.description.contains("Joker")));

    // WinnerDraft, Showdown, GameEnd all set is_turn == false and Showdown reveals real cards (keeping Unmarked Hidden)
    game.players[other_idx].cards[1] = ExpandedCard::Unmarked;
    game.player_move(active, Action::Raise { amount: 100 }).unwrap();
    game.player_move(other, Action::Fold).unwrap();
    assert_eq!(game.round, Round::WinnerDraft);
    assert!(view_game_state(&game, active).players.iter().all(|p| !p.is_turn));

    game.skip_winner_draft(active).unwrap();
    let sd_view = view_game_state(&game, active);
    assert!(sd_view.players.iter().all(|p| !p.is_turn));
    assert!(matches!(sd_view.players[other_idx].hole_cards[0], CardView::Visible { .. }));
    assert!(matches!(sd_view.players[other_idx].hole_cards[1], CardView::Hidden));

    game.end_game();
    assert!(view_game_state(&game, active).players.iter().all(|p| !p.is_turn));
}

#[test]
fn console_command_parser_execution_and_errors_work_end_to_end() {
    // 1. parse_compact_card valid + invalid + single-char
    assert_eq!(parse_compact_card("as").unwrap(), ExpandedCard::get_card("a", "s"));
    assert_eq!(parse_compact_card("10H").unwrap(), ExpandedCard::get_card("10", "h"));
    assert_eq!(parse_compact_card("joker").unwrap(), ExpandedCard::get_joker());
    assert_eq!(parse_compact_card("unmarked").unwrap(), ExpandedCard::Unmarked);
    assert_eq!(parse_compact_card("null").unwrap(), ExpandedCard::Unmarked);
    assert!(matches!(parse_compact_card("a"), Err(ConsoleCommandError::InvalidCard(_))));
    assert!(matches!(parse_compact_card("a:s"), Err(ConsoleCommandError::InvalidCard(_))));
    assert!(matches!(parse_compact_card("1s"), Err(ConsoleCommandError::InvalidCard(_))));

    // 2. Command parsing edge cases & Display formatting across outcomes and errors
    assert_eq!(parse_console_command(0, "/help").unwrap(), ConsoleCommand::Help);
    assert_eq!(parse_console_command(0, "/set_chips 1 250").unwrap(), ConsoleCommand::SetChips { player_id: 1, chips: 250 });
    assert_eq!(parse_console_command(0, "/give_card ah").unwrap(), ConsoleCommand::GiveCard { target: CardTarget::Player(0), card: ExpandedCard::get_card("a", "h"), count: 1 });
    assert_eq!(parse_console_command(0, "/give_card as 2").unwrap(), ConsoleCommand::GiveCard { target: CardTarget::Player(0), card: ExpandedCard::get_card("a", "s"), count: 2 });
    assert_eq!(parse_console_command(0, "/give_card 1 ks").unwrap(), ConsoleCommand::GiveCard { target: CardTarget::Player(1), card: ExpandedCard::get_card("k", "s"), count: 1 });
    assert_eq!(parse_console_command(0, "/give_card community kd 2").unwrap(), ConsoleCommand::GiveCard { target: CardTarget::Board, card: ExpandedCard::get_card("k", "d"), count: 2 });
    assert_eq!(parse_console_command(0, "/give_special chip_boost").unwrap(), ConsoleCommand::GiveSpecial { player_id: 0, card: SpecialCard::ChipBoost, count: 1 });
    assert_eq!(parse_console_command(0, "/give_special 1 chip_boost").unwrap(), ConsoleCommand::GiveSpecial { player_id: 1, card: SpecialCard::ChipBoost, count: 1 });
    assert_eq!(parse_console_command(0, "/deal_special").unwrap(), ConsoleCommand::DealSpecial { player_id: 0, count: 1 });
    assert_eq!(parse_console_command(0, "deal_special 1 2").unwrap(), ConsoleCommand::DealSpecial { player_id: 1, count: 2 });
    assert_eq!(parse_console_command(0, "/skip_street").unwrap(), ConsoleCommand::SkipStreet { count: 1 });
    assert_eq!(parse_console_command(0, "/skip_hand").unwrap(), ConsoleCommand::SkipHand { count: 1 });
    assert_eq!(parse_console_command(0, "/card_draft").unwrap(), ConsoleCommand::CardDraft { player_id: 0, simulated_chips: None });
    assert_eq!(parse_console_command(0, "/card_draft 1 200").unwrap(), ConsoleCommand::CardDraft { player_id: 1, simulated_chips: Some(200) });

    for bad_cmd in [
        "   ",
        "/bogus",
        "/set_chips -10",
        "/set_chips",
        "/give_card nope as",
        "/give_card nope nope",
        "/give_card",
        "/give_special nope chip_boost",
        "/give_special nope nope",
        "/give_special",
        "/deal_special 1 2 3",
        "/skip_street 0",
        "/skip_street abc",
        "/skip_street 1 2",
        "/skip_hand 0",
        "/skip_hand abc",
        "/skip_hand 1 2",
        "/card_draft -5",
        "/card_draft 0 1 2",
    ] {
        let err = parse_console_command(0, bad_cmd).unwrap_err();
        assert!(!err.to_string().is_empty());
    }

    for outcome in [
        ConsoleCommandOutcome::Help,
        ConsoleCommandOutcome::ChipsSet { player_id: 0, chips: 500 },
        ConsoleCommandOutcome::CardGiven { target: CardTarget::Board, card: ExpandedCard::get_card("a", "s"), count: 1 },
        ConsoleCommandOutcome::CardGiven { target: CardTarget::Player(0), card: ExpandedCard::get_card("a", "s"), count: 1 },
        ConsoleCommandOutcome::SpecialGiven { player_id: 0, card: SpecialCard::ChipBoost, count: 1 },
        ConsoleCommandOutcome::SpecialDealt { player_id: 0, cards: vec![SpecialCard::ChipBoost] },
        ConsoleCommandOutcome::SpecialDealt { player_id: 0, cards: vec![SpecialCard::ChipBoost, SpecialCard::AnteUp] },
        ConsoleCommandOutcome::StreetsSkipped { skipped: 1, round: Round::Flop },
        ConsoleCommandOutcome::HandsSkipped { skipped: 2, games_played: 2 },
        ConsoleCommandOutcome::BotCardDrafted { player_id: 1, simulated_chips: 200, card: SpecialCard::ChipBoost },
        ConsoleCommandOutcome::HumanCardDraftStarted { player_id: 0, simulated_chips: 200, pot_ratio: 0.2 },
    ] {
        assert!(!outcome.to_string().is_empty());
    }

    for eng_err in [
        ConsoleCommandError::Engine { command: None, round: Round::Room, error: GameError::InvalidRound },
        ConsoleCommandError::Engine {
            command: Some(ConsoleCommand::GiveCard { target: CardTarget::Board, card: ExpandedCard::Unmarked, count: 1 }),
            round: Round::Preround,
            error: GameError::InvalidRound,
        },
        ConsoleCommandError::Engine {
            command: Some(ConsoleCommand::SkipStreet { count: 1 }),
            round: Round::Showdown,
            error: GameError::InvalidRound,
        },
        ConsoleCommandError::Engine { command: None, round: Round::Preround, error: GameError::InvalidRound },
        ConsoleCommandError::Engine { command: None, round: Round::Preflop, error: GameError::UnknownPlayer },
    ] {
        assert!(!eng_err.to_string().is_empty());
    }

    // 3. Execution inside Game: Room/Preround errors, /set_chips 0 advancing loop, /give_card, /give_special, /deal_special, /skip_street, /skip_hand, /card_draft
    let mut game = TestGameBuilder::new().humans(2).special_limit(6).round_limit(5).started();
    let p0 = game.get_current_turn_player_id();
    let p1 = game.players.iter().find(|p| p.id != p0).unwrap().id;

    let (h_out, _) = game.execute_console_command(ConsoleCommand::Help).unwrap();
    assert_eq!(h_out, ConsoleCommandOutcome::Help);

    let (gc_out, _) = game.execute_console_command(parse_console_command(p0, "/give_card board joker 1").unwrap()).unwrap();
    assert!(matches!(gc_out, ConsoleCommandOutcome::CardGiven { target: CardTarget::Board, .. }));
    assert_eq!(game.community.len(), 1);

    let (_, gs_ev) = game.execute_console_command(parse_console_command(p0, "/give_special chip_boost 2").unwrap()).unwrap();
    assert_eq!(gs_ev.len(), 1);
    let (_, ds_ev) = game.execute_console_command(parse_console_command(p0, "/deal_special 1").unwrap()).unwrap();
    assert_eq!(ds_ev.len(), 1);

    // /skip_street sweeps bets & advances street
    game.player_move(p0, Action::Raise { amount: 80 }).unwrap();
    game.player_move(p1, Action::Raise { amount: 100 }).unwrap();
    let (ss_out, _) = game.execute_console_command(ConsoleCommand::SkipStreet { count: 4 }).unwrap();
    assert!(matches!(ss_out, ConsoleCommandOutcome::StreetsSkipped { round: Round::WinnerDraft, .. }));

    // /skip_hand refunds active bets, resets round, ticks modifiers
    let (sh_out, _) = game.execute_console_command(ConsoleCommand::SkipHand { count: 1 }).unwrap();
    assert!(matches!(sh_out, ConsoleCommandOutcome::HandsSkipped { skipped: 1, .. }));
    assert_eq!(game.round, Round::Preflop);

    // /card_draft queues a pending draft for human without altering active round
    let (cd_out, _) = game.execute_console_command(parse_console_command(p0, "/card_draft 500").unwrap()).unwrap();
    assert!(matches!(cd_out, ConsoleCommandOutcome::HumanCardDraftStarted { .. }));
    assert_eq!(game.round, Round::Preflop);
    assert_eq!(game.pending_drafts.len(), 1);
    game.skip_winner_draft(p0).unwrap();
    assert!(game.pending_drafts.is_empty());
    assert_eq!(game.round, Round::Preflop);

    // /set_chips 0 on active player triggers advance_game_loop cleanly
    let active = game.get_current_turn_player_id();
    game.execute_console_command(ConsoleCommand::SetChips { player_id: active, chips: 0 }).unwrap();
    assert_eq!(game.players[game.get_player_index(active).unwrap()].chips, 0);
}

#[test]
fn wasm_game_api_json_ffi_roundtrips_full_lifecycle_and_error_paths() {
    let catalog: serde_json::Value = serde_json::from_str(&get_special_card_catalog()).unwrap();
    assert_eq!(catalog.as_array().unwrap().len(), ALL_SPECIAL_CARDS.len());

    let mut api = GameAPI::new();
    api.init_panic_hook();
    assert_eq!(api.get_round(), "room");

    // Bad JSON config returns structured error response
    let bad_cfg: serde_json::Value = serde_json::from_str(&api.update_config("{bad".to_string())).unwrap();
    assert_eq!(bad_cfg["responseType"], "error");

    let cfg = r#"{
        "players":[{"type":"human","id":0},{"type":"human","id":1}],
        "rngSeed":0,"blindSize":20,"minRaise":10,"startingChips":1000,
        "specialCardLimit":3,"deckType":"standard","maxPlayers":4,"roundLimit":2
    }"#;
    assert_eq!(api.update_config(cfg.to_string()), "");

    // try_add_player valid + invalid type
    let bad_pt: serde_json::Value = serde_json::from_str(&api.try_add_player("alien".to_string())).unwrap();
    assert_eq!(bad_pt["responseType"], "error");
    let added: serde_json::Value = serde_json::from_str(&api.try_add_player("ai_safe".to_string())).unwrap();
    assert_eq!(added["id"], 2);

    let pinfo: serde_json::Value = serde_json::from_str(&api.get_player_info()).unwrap();
    assert_eq!(pinfo["humans"], 2);
    assert_eq!(pinfo["bots"], 1);

    let init_state: serde_json::Value = serde_json::from_str(&api.initialise()).unwrap();
    assert_eq!(init_state["gameState"]["roundName"], "preround");

    let start_res: serde_json::Value = serde_json::from_str(&api.start()).unwrap();
    assert_eq!(start_res["gameState"]["roundName"], "preflop");
    assert_eq!(api.get_round(), "preflop");

    // Negative player ID error handling + valid state query
    let neg_state: serde_json::Value = serde_json::from_str(&api.get_game_state(-1)).unwrap();
    assert_eq!(neg_state["responseType"], "error");
    assert!(serde_json::from_str::<serde_json::Value>(&api.get_game_state(0)).is_ok());

    // Execute player_move -> raise -> fold bots -> WinnerDraft -> skip_winner_draft -> timeout_winner_draft
    let turn_id = api.get_current_turn_player();
    let raise_res: serde_json::Value = serde_json::from_str(
        &api.player_move(turn_id, r#"{"type":"raise","amount":100}"#.to_string()),
    )
    .unwrap();
    assert!(raise_res["gameState"]["highestBet"].as_i64().unwrap() >= 120);

    // Negative choice_index rejected cleanly
    let bad_pick: serde_json::Value = serde_json::from_str(&api.pick_winner_draft(0, -1)).unwrap();
    assert_eq!(bad_pick["responseType"], "error");

    // Toggle bot, queue_remove_player, debug_command ok/err, and Endless flow
    let swap: serde_json::Value = serde_json::from_str(&api.toggle_id_with_bot(1, true)).unwrap();
    assert!(swap["events"].as_array().unwrap().iter().any(|e| e["action"]["type"] == "swapBot"));
    assert_eq!(api.queue_remove_player(2), "");
    assert!(serde_json::from_str::<serde_json::Value>(&api.force_remove_player(999)).unwrap().get("responseType").is_some());

    let dbg_ok: serde_json::Value = serde_json::from_str(&api.debug_command(0, "/help".to_string())).unwrap();
    assert_eq!(dbg_ok["ok"], true);
    let dbg_err: serde_json::Value = serde_json::from_str(&api.debug_command(-1, "/help".to_string())).unwrap();
    assert_eq!(dbg_err["ok"], false);

    // Trigger Showdown via timeout_winner_draft / next hand -> reach roundLimit=2 -> continue_endless
    let skip_err: serde_json::Value = serde_json::from_str(&api.skip_winner_draft(-1)).unwrap();
    assert_eq!(skip_err["responseType"], "error");
    let to_res: serde_json::Value = serde_json::from_str(&api.timeout_winner_draft()).unwrap();
    assert!(to_res.get("gameState").is_some());
    let skip_hands: serde_json::Value = serde_json::from_str(&api.debug_command(0, "/skip_hand 2".to_string())).unwrap();
    assert_eq!(skip_hands["ok"], true);
    assert_eq!(api.get_round(), "gameover");
    let endless: serde_json::Value = serde_json::from_str(&api.continue_endless()).unwrap();
    assert_eq!(endless["gameState"]["isEndless"], true);
    assert_eq!(endless["gameState"]["roundName"], "preflop");
}

#[test]
fn wasm_error_paths_winner_draft_and_warning_responses_serialize_cleanly() {
    let mut api = GameAPI::new();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.start()).unwrap()["responseType"], "error");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.continue_endless()).unwrap()["responseType"], "error");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.player_move(0, r#"{"type":"call"}"#.to_string())).unwrap()["responseType"], "error");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.queue_remove_player(-1)).unwrap()["responseType"], "error");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.toggle_id_with_bot(-1, true)).unwrap()["responseType"], "error");
    let eng_err: serde_json::Value = serde_json::from_str(&api.debug_command(0, "/skip_street 1".to_string())).unwrap();
    assert_eq!(eng_err["ok"], false);

    let cfg = r#"{
        "players":[{"type":"human","id":0},{"type":"human","id":1}],
        "rngSeed":0,"blindSize":20,"minRaise":10,"startingChips":1000,
        "specialCardLimit":3,"deckType":"standard","maxPlayers":2,"roundLimit":5
    }"#;
    assert_eq!(api.update_config(cfg.to_string()), "");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.try_add_player("human".to_string())).unwrap()["responseType"], "error");
    assert_ne!(api.initialise(), "");
    assert_ne!(api.start(), "");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.initialise()).unwrap()["responseType"], "error");

    // Pick and skip WinnerDraft via WASM FFI + warning-level responseType check
    let actor = api.get_current_turn_player();
    let other = if actor == 0 { 1 } else { 0 };
    assert_eq!(serde_json::from_str::<serde_json::Value>(&api.player_move(actor, r#"{"type":"raise","amount":100}"#.to_string())).unwrap()["gameState"]["highestBet"], 120);
    let draft_state: serde_json::Value = serde_json::from_str(&api.player_move(other, r#"{"type":"fold"}"#.to_string())).unwrap();
    assert_eq!(draft_state["gameState"]["roundName"], "winnerdraft");
    let picked: serde_json::Value = serde_json::from_str(&api.pick_winner_draft(actor, 0)).unwrap();
    assert_eq!(picked["gameState"]["roundName"], "showdown");

    let draft2: serde_json::Value = serde_json::from_str(&api.debug_command(actor, "/card_draft 300".to_string())).unwrap();
    assert_eq!(draft2["ok"], true);
    let skipped: serde_json::Value = serde_json::from_str(&api.skip_winner_draft(actor)).unwrap();
    assert!(skipped.get("gameState").is_some());

    // Remove remaining player cleanly via force_remove_player -> returns ""
    assert_eq!(api.force_remove_player(0), "");

    // Warning error_json + Blackjack hand_type formatting in view_game_state
    let warn: serde_json::Value = serde_json::from_str(&error_json(&GameError::PreflopOnly)).unwrap();
    assert_eq!(warn["responseType"], "warning");

    let mut bj = TestGameBuilder::new().humans(2).special_limit(3).started();
    let p0 = bj.get_current_turn_player_id();
    let p0_idx = bj.get_player_index(p0).unwrap();
    bj.players[p0_idx].special_cards = vec![SpecialCard::Blackjack];
    play_special(&mut bj, p0, SpecialCard::Blackjack).unwrap();
    bj.players[p0_idx].cards = super::cards(&["as", "kh"]);
    assert_eq!(view_game_state(&bj, p0).players[p0_idx].hand_type, "21");
    bj.players[p0_idx].cards = super::cards(&["ks", "qh", "5d"]);
    assert_eq!(view_game_state(&bj, p0).players[p0_idx].hand_type, "Bust");
}
