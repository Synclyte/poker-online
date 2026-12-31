/**
 * Main game logic file, handles game flow and server input
 */

pub mod poker;
pub mod ai;
pub mod special;
mod tests;
pub mod wasm;
pub(crate) mod api;

use poker::*;
use special::*;
use ai::*;

use std::collections::HashSet;
use std::fmt::{self, Debug};
use serde::{Serialize, Deserialize};
use rand::{SeedableRng, seq::{SliceRandom}};
use rand_chacha::ChaCha12Rng;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    InvalidConfig(String),
    ConfigLocked,
    InvalidRound,
    InvalidTurn,
    NoActiveTurnPlayer,
    UnknownPlayer,
    RoomFull,
    GameAlreadyStarted,
    InvalidPlayerType,
    InvalidAction,
    RaiseBelowMin,
    RaiseBlocked,
    SpecialCardsBlocked,
    SpecialCardNotOwned,
    InvalidTargetPlayer,
    CardIndexInvalid,
    TurnEndedBeforeAction,
    SpecialCardsFull,
    DuplicateConfigID,
    PrimaryMoveAlreadyMade,
    CardAlreadyVisible,
    HeldCardNotUsable,
    PreflopOnly,
    VendingOutOfStock,
    AppraiserNoUses,
    NotEnoughChips,
    NoCardToMimic,
}
impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidConfig(reason) => return write!(f, "Failed to parse given config: {}", reason),
            Self::ConfigLocked => "Failed to apply config: round has already started",
            Self::InvalidRound => "Invalid action",
            Self::InvalidTurn => "Invalid turn order",
            Self::NoActiveTurnPlayer => "No active turn player",
            Self::UnknownPlayer => "Could not find player with specified id",
            Self::RoomFull => "Room already at max capacity",
            Self::GameAlreadyStarted => "Game already started",
            Self::InvalidPlayerType => "Specified player type is invalid",
            Self::InvalidAction => "Invalid move",
            Self::RaiseBelowMin => "Raise below minimum threshold",
            Self::RaiseBlocked => "Raising is currently disabled",
            Self::SpecialCardsBlocked => "Special cards are currently disabled",
            Self::SpecialCardNotOwned => "Cannot play non-owned special card",
            Self::InvalidTargetPlayer => "Invalid target player",
            Self::CardIndexInvalid => "Card index is out of range",
            Self::TurnEndedBeforeAction => "Must act before ending move",
            Self::SpecialCardsFull => "Could not deal special card: already full",
            Self::DuplicateConfigID => "Provided configuration contained duplicate user IDs",
            Self::PrimaryMoveAlreadyMade => "Already performed primary action",
            Self::CardAlreadyVisible => "Target card is already revealed to you",
            Self::HeldCardNotUsable => "Held special cards cannot be played directly",
            Self::PreflopOnly => "This special card can only be played during preflop",
            Self::VendingOutOfStock => "The vending machine is out of stock",
            Self::AppraiserNoUses => "Appraiser has no uses remaining",
            Self::NotEnoughChips => "Not enough chips",
            Self::NoCardToMimic => "No consumable special card has been played yet",
        };

        f.write_str(message)
    }
}
impl GameError {
    pub fn error_type(&self) -> ErrorType {
        match self {
            Self::RaiseBlocked
            | Self::SpecialCardsBlocked
            | Self::SpecialCardsFull
            | Self::CardAlreadyVisible
            | Self::HeldCardNotUsable
            | Self::PreflopOnly
            | Self::VendingOutOfStock
            | Self::AppraiserNoUses
            | Self::NotEnoughChips
            | Self::NoCardToMimic => ErrorType::Warning,
            _ => ErrorType::Error
        }
    }
}

pub enum ErrorType {
    Error,
    Warning,
}

#[derive(Clone)]
enum PlayerType {
    Human,
    Computer(AI),
}
impl PlayerType {
    fn from_str(player_type: &str) -> Option<Self> {
        match player_type.to_lowercase().as_str() {
            "human" => Some(PlayerType::Human),
            "ai_risky" => Some(PlayerType::Computer(AI::new(AIType::Risky))),
            "ai_safe" => Some(PlayerType::Computer(AI::new(AIType::Safe))),
            "ai_smart" => Some(PlayerType::Computer(AI::new(AIType::Smart))),
            "ai_random" => Some(PlayerType::Computer(AI::new(AIType::Random))),
            _ => None
        }
    }
}

#[derive(Clone)]
pub(crate) struct Player {
    player_type: PlayerType,
    chips: i32,
    total_bet: i32,
    round_bet: i32,
    cards: Vec<ExpandedCard>,
    card_visibility: Vec<Vec<usize>>,
    special_cards: Vec<SpecialCard>,
    id: usize,
    acted: bool,
    turn_ended: bool,
    folded: bool,
    remove: bool,
}
impl Player {
    fn new(player_type: PlayerType, id: usize) -> Self {
        Player { 
            player_type, 
            chips: 0, 
            total_bet: 0, 
            round_bet: 0, 
            cards: Vec::new(), 
            card_visibility: Vec::new(), 
            special_cards: Vec::new(), 
            id, 
            acted: false, 
            turn_ended: false, 
            folded: false, 
            remove: false 
        }
    }

    pub(crate) fn count_special(&self, card: SpecialCard) -> usize {
        self.special_cards.iter().filter(|&&c| c == card).count()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum Action {
    Raise { amount: i32 },
    Fold,
    Call,
    Timeout,
    PlaySpecial { 
        card: SpecialCard, 
        #[serde(default)]
        target_id: Option<usize>, 
        #[serde(default)]
        card_index: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot_index: Option<usize>,
    },
    DiscardSpecial { card_index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub(crate) enum Round {
    Room,
    Preround,
    Preflop,
    Flop,
    Turn,
    River,
    WinnerDraft,
    Showdown,
    GameEnd,
}
impl fmt::Display for Round {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Round::Room => "room",
            Round::Preround => "preround",
            Round::Preflop => "preflop",
            Round::Flop => "flop",
            Round::Turn => "turn",
            Round::River => "river",
            Round::WinnerDraft => "winnerdraft",
            Round::Showdown => "showdown",
            Round::GameEnd => "gameover",
        };

        f.write_str(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeckType {
    Standard,
    Half,
    Double,
    Restricted,
    JokerStandard,
    TwoJokerStandard,
}
impl DeckType {
    /**
     * Gets a custom deck, with contents depending on the provided string
     */
    pub(crate) fn get_associated_deck(self) -> Vec<ExpandedCard> {
        match self {
            DeckType::Restricted => Self::get_deck(0, Some(
                |c| c.card().rank as usize >= 5
            )),
            DeckType::Double => { 
                let mut deck = Self::get_deck(0, None);
                deck.extend(Self::get_deck(0, None));
                deck
            },
            DeckType::Half => Self::get_deck(0,Some(
                |c| c.card().suit == Suit::Spades || c.card().suit == Suit::Hearts
            )),
            DeckType::JokerStandard => Self::get_deck(1, None),
            DeckType::TwoJokerStandard => Self::get_deck(2, None),
            _ => Self::get_deck(0, None),
        }
    }

    /**
     Produces a Vec<ExpandedCard> deck, given a number of jokers to be added to the standard deck and rules to filter cards out
    */
    fn get_deck(jokers: usize, rule: Option<fn(&ExpandedCard) -> bool>) -> Vec<ExpandedCard> {
        let card_rule = rule.unwrap_or(|_| true);
        let mut deck: Vec<ExpandedCard> = Vec::new();
        for suit in poker::SUITS {
            for rank in poker::RANKS {
                let card = ExpandedCard::PlayingCard(Card {suit, rank});
                if card_rule(&card) {
                    deck.push(card);
                }
            }
        }
        deck.extend((0..jokers).into_iter().map(|_| ExpandedCard::Joker(Card {suit: Suit::Spades, rank: Rank::Ace})));
        deck
    }
}

struct GameContext {
    hand_size: usize,
    rng: ChaCha12Rng,
    hand_fns: Vec<(HandType, fn(&Vec<ExpandedCard>, usize) -> Option<Hand>)>,
    blind_size: i32,
    min_raise: i32,
    starting_chips: i32,
    special_card_limit: usize,
    deck_type: DeckType,
    max_players: usize,
    round_limit: i32,
    max_bet_multiplier: Option<u32>,
    id: usize,
}
impl GameContext {
    fn new(
        hand_size: usize, 
        rng: ChaCha12Rng, 
        mut permitted_hands: Vec<HandType>, 
        blind_size: i32, 
        min_raise: i32, 
        starting_chips: i32,
        special_card_limit: usize,
        deck_type: DeckType, 
        max_players: usize,
        round_limit: i32,
        max_bet_multiplier: Option<u32>,
    ) -> Self {
        permitted_hands.sort_by(|a, b| b.cmp(a));
        let hand_fns: Vec<(HandType, fn(&Vec<ExpandedCard>, usize) -> Option<Hand>)> = permitted_hands
            .iter()
            .map(|h| (*h, HandType::get_check_fn(*h))).collect();

        GameContext { 
            hand_size, 
            rng, 
            hand_fns, 
            blind_size, 
            min_raise, 
            starting_chips, 
            special_card_limit, 
            deck_type, 
            max_players, 
            round_limit,
            max_bet_multiplier,
            id: 0 
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum ConfigPlayer {
    Human { id: usize },
    Bot { id: usize, ai_type: AIType }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GameConfig {
    pub players: Vec<ConfigPlayer>,
    pub rng_seed: u64,
    pub blind_size: i32,
    pub min_raise: i32,
    pub starting_chips: i32,
    pub special_card_limit: usize,
    pub deck_type: DeckType,
    pub max_players: usize,
    pub round_limit: i32,
    #[serde(default)]
    pub max_bet_multiplier: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pot {
    pub amount: i32,
    pub players: Vec<usize>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoveEvent {
    pub actor_id: Option<usize>,
    pub action: MoveAction,
    pub private: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum MoveAction {
    Action {
        action: Action,
        #[serde(skip_serializing_if = "Option::is_none")]
        bet_delta: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        round_bet: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total_bet: Option<i32>,
    },
    DealHole {
        count: usize,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        public_cards: Vec<api::CardView>,
    },
    DealCommunity {
        count: usize,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        cards: Vec<api::CardView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        street: Option<String>,
    },
    DealSpecial {
        count: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_slot: Option<usize>,
    },
    RemoveCommunity { index: usize },
    ReplaceHole {
        index: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        public_card: Option<api::CardView>,
    },
    ReplaceCommunity {
        index: usize,
        card: api::CardView,
    },
    ReplaceSpecial { index: usize },
    SwapHands { target_id: usize },
    RevealCard {
        target_id: usize,
        card_index: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        public_card: Option<api::CardView>,
    },
    GainChips {
        amount: i32,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        after_showdown: bool,
    },
    LoseChips {
        amount: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        target_slot: Option<usize>,
    },
    SwapBot,
    SwapHuman,
    DraftSkippedFull,
    HandSwapFailed,
    PlayerFolded,
    SyncModifiers { modifiers: Vec<special::ActiveModifierView> },
    AddPot { amount: i32 },
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PlayerBetLimits {
    pub can_raise: bool,
    pub call_cost: i32,
    pub min_raise: i32,
    pub max_raise: i32,
    pub effective_min_raise: i32,
}

pub struct Game {
    pub(crate) ctx: GameContext,
    pub(crate) round: Round,
    pub(crate) games_played: i32,
    pub(crate) endless_mode: bool,
    pub(crate) players: Vec<Player>,
    pub(crate) turn_index: usize,
    pub(crate) dealer_index: usize,
    pub(crate) bet: i32,
    pub(crate) round_pool: i32,
    pub(crate) pots: Vec<Pot>,
    pub(crate) deck: Vec<ExpandedCard>,
    pub(crate) community: Vec<ExpandedCard>,
    pub(crate) winning_hand_type: String,
    pub(crate) special: SpecialState,
    pub(crate) winner_ids: Vec<usize>,
    pub(crate) pending_drafts: Vec<WinnerDraft>,
}
impl Game {
    /**
     * Creates a game, given a valid JSON config string. Config is expected to be formed as a valid GameConfig struct
     */
    pub fn new() -> Self {
        let ctx = GameContext::new(
            5, 
            ChaCha12Rng::seed_from_u64(0), 
            HAND_TYPES.to_vec(), 
            20, 
            10, 
            1000, 
            4, 
            DeckType::Standard,  
            4, 
            30,
            Some(25),
        );
        let deck = DeckType::Standard.get_associated_deck();

        Game { 
            ctx, 
            round: Round::Room, 
            games_played: 0,
            endless_mode: false,
            players: Vec::new(), 
            turn_index: 0,
            dealer_index: 0,
            bet: 0,
            round_pool: 0,
            pots: Vec::new(),
            deck, 
            community: Vec::new(),
            winning_hand_type: String::new(),
            special: SpecialState::default(),
            winner_ids: Vec::new(),
            pending_drafts: Vec::new(),
        }
    }

    /**
     * Updates the current game config with a newly provided one
     * Returns a JSON string containing an error if not possible
     */
    pub(crate) fn update_config(&mut self, config: GameConfig) -> Result<(), GameError> {
        if !matches!(self.round, Round::Room | Round::Preround | Round::GameEnd) {
            return Err(GameError::ConfigLocked); 
        }

        if config.players.len() > config.max_players {
            return Err(GameError::RoomFull);
        }

        let mut ctx = GameContext::new(
            5, 
            ChaCha12Rng::seed_from_u64(config.rng_seed), 
            HAND_TYPES.to_vec(), 
            config.blind_size, 
            config.min_raise, 
            config.starting_chips, 
            config.special_card_limit, 
            config.deck_type, 
            config.max_players, 
            config.round_limit,
            config.max_bet_multiplier,
        );
        let deck = config.deck_type.get_associated_deck();

        let mut ids: HashSet<usize> = HashSet::new();

        let mut players: Vec<Player> = Vec::with_capacity(config.players.len());
        for config_player in config.players {
            let (player_type, id) = match config_player {
                ConfigPlayer::Human { id } => (PlayerType::Human, id),
                ConfigPlayer::Bot { id, ai_type } => (PlayerType::Computer(AI::new(ai_type)), id),
            };

            if ids.contains(&id) {
                return Err(GameError::DuplicateConfigID);
            }

            ctx.id = ctx.id.max(id.saturating_add(1));
            ids.insert(id);
            players.push(Player::new(player_type, id));
        }
    
        self.ctx = ctx;
        self.deck = deck;
        self.players = players;

        Ok(())
    }

    pub(crate) fn effective_blind_f64(&self) -> f64 {
        self.ctx.blind_size as f64 * self.special.ante_multiplier()
    }

    pub(crate) fn effective_blind(&self) -> i32 {
        self.effective_blind_f64() as i32
    }

    pub(crate) fn effective_min_raise(&self) -> i32 {
        (self.ctx.min_raise as f64 * self.special.ante_multiplier()) as i32
    }

    pub(crate) fn get_current_max_bet(&self) -> Option<i32> {
        let mult = self.ctx.max_bet_multiplier?;
        if mult == 0 {
            return None;
        }
        let effective_blind = self.effective_blind().max(1);
        Some(effective_blind * mult as i32)
    }

    pub(crate) fn player_bet_limits(&self, player_idx: usize) -> PlayerBetLimits {
        let effective_min_raise = self.effective_min_raise();
        let Some(p) = self.players.get(player_idx) else {
            return PlayerBetLimits {
                effective_min_raise,
                ..PlayerBetLimits::default()
            };
        };

        let is_active_betting_round = matches!(
            self.round,
            Round::Preflop | Round::Flop | Round::Turn | Round::River
        );
        let maybe_max_bet = self.get_current_max_bet();
        let max_hand_capacity = maybe_max_bet.map_or(i32::MAX, |max_bet| (max_bet - p.total_bet).max(0));
        let call_cost = (self.bet - p.round_bet).max(0).min(p.chips).min(max_hand_capacity);
        let remaining_raise_cap = (max_hand_capacity - call_cost).max(0);
        let remaining_chips_for_raise = (p.chips - (self.bet - p.round_bet).max(0)).max(0);
        let max_raise = remaining_chips_for_raise.min(remaining_raise_cap);
        let min_raise = effective_min_raise.min(max_raise);
        let can_raise = is_active_betting_round
            && self.turn_index == player_idx
            && !p.folded
            && !p.acted
            && !p.turn_ended
            && !self.special.raises_blocked()
            && !self.is_player_at_max_bet(p)
            && max_raise > 0;

        PlayerBetLimits {
            can_raise,
            call_cost,
            min_raise,
            max_raise,
            effective_min_raise,
        }
    }

    pub(crate) fn is_player_at_max_bet(&self, player: &Player) -> bool {
        if let Some(max_bet) = self.get_current_max_bet() {
            player.total_bet >= max_bet
        } else {
            false
        }
    }

    pub(crate) fn is_player_all_in(&self, player: &Player) -> bool {
        player.chips == 0 || self.is_player_at_max_bet(player)
    }

    /**
     * Attempts to add a player to the room
     * Returns a JSON string containing either the ID of the new player or an error
     */
    pub(crate) fn try_add_player(&mut self, player_type: PlayerType) -> Result<usize, GameError> {
        if self.players.len() >= self.ctx.max_players {
            return Err(GameError::RoomFull);
        } else if self.round >= Round::Preflop {
            return Err(GameError::GameAlreadyStarted);
        }

        let mut new_player = Player::new(player_type, self.ctx.id);
        new_player.chips = self.ctx.starting_chips;
        self.players.push(new_player);
        self.ctx.id += 1;
        
        Ok(self.ctx.id - 1)
    }

    /**
     * Resets all player and game related data, progressing the round from Room to Preround
     */
    pub fn initialise(&mut self) -> Result<(), GameError> {
        if self.round != Round::Room && self.round != Round::GameEnd {
            return Err(GameError::InvalidRound);
        }

        self.games_played = 0;
        self.endless_mode = false;
        self.winner_ids.clear();
        self.players.retain(|p| !p.remove);

        let start_chips = if self.ctx.starting_chips > 0 { self.ctx.starting_chips } else { 1000 };
        self.players.iter_mut().for_each(|p| {
            p.chips = start_chips;
            p.total_bet = 0;
            p.round_bet = 0;
            p.folded = false;
            p.acted = false;
            p.turn_ended = false;
            p.cards = Vec::new();
            p.card_visibility.clear();
            p.special_cards = Vec::new();
        });

        self.deck = self.ctx.deck_type.get_associated_deck();
        self.community = Vec::new();
        self.bet = 0;
        self.round = Round::Preround;
        self.pots = Vec::new();
        self.round_pool = 0;
        self.winning_hand_type.clear();
        self.dealer_index = 0;
        self.special = SpecialState::default();
        self.pending_drafts.clear();

        Ok(())
    }

    /**
     * Progresses the round from the intermission to the Preflop
     */
    pub(crate) fn start(&mut self) -> Result<Vec<MoveEvent>, GameError> {
        let mut events = Vec::new();
        match self.round {
            Round::Preround => self.start_new_hand(&mut events),
            Round::WinnerDraft => {
                events.extend(self.timeout_winner_draft());
                self.end_hand(&mut events);
                if self.round != Round::GameEnd && self.round != Round::Room {
                    self.start_new_hand(&mut events);
                }
            }
            Round::Showdown => {
                self.end_hand(&mut events);
                if self.round != Round::GameEnd && self.round != Round::Room {
                    self.start_new_hand(&mut events);
                }
            },
            _ => return Err(GameError::InvalidRound),
        }

        if self.round == Round::Room || self.round == Round::GameEnd {
            return Ok(events);
        }

        self.advance_game_loop(&mut events);
        Ok(events)
    }

    fn has_eligible_endless_players(&self) -> bool {
        let active_players = self
            .players
            .iter()
            .filter(|p| !p.remove && p.chips > 0)
            .count();
        let active_humans = self
            .players
            .iter()
            .filter(|p| !p.remove && matches!(p.player_type, PlayerType::Human) && p.chips > 0)
            .count();
        active_players > 1 && active_humans > 0
    }

    pub(crate) fn can_continue_endless(&self) -> bool {
        self.round == Round::GameEnd && !self.endless_mode && self.has_eligible_endless_players()
    }

    pub(crate) fn continue_endless(&mut self) -> Result<Vec<MoveEvent>, GameError> {
        if !self.can_continue_endless() {
            return Err(GameError::InvalidRound);
        }

        self.endless_mode = true;
        self.winner_ids.clear();
        self.round = Round::Preround;

        let mut events = Vec::new();
        self.start_new_hand(&mut events);
        if self.round != Round::Room && self.round != Round::GameEnd {
            self.advance_game_loop(&mut events);
        }
        Ok(events)
    }

    /**
     * Public API allowing players to make moves to modify the internal game state
     * Given a player id and action, handles the full process of validating, executing, and advancing the game loop
     * Returns a JSON string containing either an error or a response indicating the events which occurred and the complete new game state
     */
    pub(crate) fn player_move(&mut self, player_id: usize, action: Action) -> Result<Vec<MoveEvent>, GameError> {
        if !matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
            return Err(GameError::InvalidRound);
        }

        let current_turn_id = self.players
            .get(self.turn_index)
            .map(|player| player.id)
            .ok_or(GameError::NoActiveTurnPlayer)?;

        if current_turn_id != player_id {
            return Err(GameError::InvalidTurn);
        }

        let mut events = Vec::new();
        self.apply_action(self.turn_index, action, &mut events)?;
        self.advance_game_loop(&mut events);

        Ok(events)
    }

    /**
     * Queues a player for removal at the end of the current round
     * Returns a GameError if not possible
     */
    pub fn queue_remove_player(&mut self, player_id: usize) -> Result<(), GameError> {
        if let Ok(player_index) = self.get_player_index(player_id) {
            self.players[player_index].remove = true;
            Ok(())
        } else {
            Err(GameError::InvalidTargetPlayer)
        }
    }

    /**
     * Immediately removes a player from the game
     * Returns a GameError if not possible
     */
    pub fn force_remove_player(&mut self, player_id: usize) -> Result<(), GameError> {
        if let Ok(player_index) = self.get_player_index(player_id) {
            self.players.remove(player_index);
            special::remove_player(player_id, self);
            if self.players.is_empty() {
                self.turn_index = 0;
                self.dealer_index = 0;
                self.round = Round::Room;
                return Ok(());
            }

            if player_index < self.turn_index {
                self.turn_index -= 1;
            }
            if player_index < self.dealer_index {
                self.dealer_index -= 1;
            }

            self.turn_index %= self.players.len();
            self.dealer_index %= self.players.len();

            self.pending_drafts.retain(|draft| draft.player_id != player_id);
            if self.round == Round::WinnerDraft && self.pending_drafts.is_empty() {
                self.round = Round::Showdown;
            }
            Ok(())
        } else {
            Err(GameError::UnknownPlayer)
        }
    }

    /**
     * Swaps a player with a given ID's type with a bot or human
     * Returns a JSON string including events and the new game state after swapping
     */
    pub(crate) fn toggle_id_with_bot(&mut self, player_id: usize, bot: bool) -> Result<Vec<MoveEvent>, GameError> {
        let index = match self.get_player_index(player_id) {
            Ok(index) => index,
            Err(err) => return Err(err),
        };

        let mut event_log = Vec::new();
        
        if bot {
            let pid = self.players[index].id;

            event_log.push(MoveEvent { 
                actor_id: Some(pid), 
                action: MoveAction::SwapBot, 
                private: false 
            });

            let new_ai = AI::new(AIType::Safe);
            self.players[index].player_type = PlayerType::Computer(new_ai);

            if !self.pending_drafts.is_empty() {
                if let Some(pos) = self.pending_drafts.iter().position(|d| d.player_id == pid) {
                    let draft = self.pending_drafts.remove(pos);
                    let chosen_card = match &self.players[index].player_type {
                        PlayerType::Computer(ai) => {
                            let choice_idx = ai.choose_draft_option(&draft.options, index, self);
                            draft.options.get(choice_idx).copied().or_else(|| draft.options.first().copied())
                        }
                        PlayerType::Human => draft.options.first().copied(),
                    };
                    if let Some(card) = chosen_card {
                        self.grant_drafted_card(pid, card, draft.bypass_limit, &mut event_log);
                    }
                    if self.round == Round::WinnerDraft && self.pending_drafts.is_empty() {
                        self.round = Round::Showdown;
                    }
                }
            }
            if self.turn_index == index && !self.players[index].folded && self.round >= Round::Preflop && self.round < Round::Showdown {
                self.advance_game_loop(&mut event_log);
            }
        } else {
            let pid = self.players[index].id;

            event_log.push(MoveEvent { 
                actor_id: Some(pid), 
                action: MoveAction::SwapHuman, 
                private: false 
            });

            self.players[index].player_type = PlayerType::Human;
        }

        Ok(event_log)
    }

    pub fn get_current_turn_player_id(&self) -> usize {
        self.players[self.turn_index].id
    }

    /**
     * Determines how the game should advance after a turn is completed
     */
    fn advance_game_loop(&mut self, events: &mut Vec<MoveEvent>) {
        loop {
            if matches!(
                self.round,
                Round::Room | Round::Preround | Round::WinnerDraft | Round::Showdown | Round::GameEnd
            ) {
                break;
            }

            // if all other players have folded, end the hand
            let mut unfolded_count = 0usize;
            let mut sole_winner_id = None;
            for p in &self.players {
                if !p.folded {
                    unfolded_count += 1;
                    sole_winner_id = Some(p.id);
                    if unfolded_count > 1 {
                        break;
                    }
                }
            }
            if unfolded_count <= 1 {
                if let Some(winner_id) = sole_winner_id {
                    self.award_pot_to_single_winner(winner_id, events);
                }
                break;
            }

            // otherwise, if the current round is now complete, advance the round
            if self.is_round_complete() {
                self.advance_to_next_round(events);
                if matches!(self.round, Round::Preround | Round::WinnerDraft | Round::Showdown) {
                    break;
                }
                continue;
            }

            let turn_complete = self.current_turn_complete();

            if !turn_complete {
                let turn_idx = self.turn_index;
                if matches!(self.players[turn_idx].player_type, PlayerType::Computer(_)) {
                    let PlayerType::Computer(mut ai) = std::mem::replace(
                        &mut self.players[turn_idx].player_type,
                        PlayerType::Human,
                    ) else {
                        unreachable!();
                    };

                    let ai_action = ai.choose_next_action(turn_idx, self);
                    self.players[turn_idx].player_type = PlayerType::Computer(ai);

                    let res = self.apply_action(turn_idx, ai_action, events);
                    if res.is_err() {
                        if self.apply_action(turn_idx, Action::Call, events).is_err() {
                            let _ = self.apply_action(turn_idx, Action::Fold, events);
                        }
                    }

                    if self.current_turn_complete() {
                        if let PlayerType::Computer(ref mut ai) = self.players[turn_idx].player_type {
                            ai.on_turn_end();
                        }
                    }
                    continue;
                } else {
                    break;
                }
            } else {
                self.advance_turn_index(events);
            }          
        }
    }

    /**
     * Given an action from a player at a given .players() index, executes that action
     * Modifies the internal game state and an event log, including additional intermediate bot moves
     * Returns an error if applicable
     */
    fn apply_action(&mut self, player_index: usize, action: Action, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        let player = self.players.get(player_index).ok_or(GameError::NoActiveTurnPlayer)?;
        if player.folded {
            return Err(GameError::InvalidAction);
        }

        if player.acted || player.turn_ended {
            return Err(GameError::PrimaryMoveAlreadyMade);
        }

        let player_id = self.players[player_index].id;
        let mut action_events: Vec<MoveEvent> = Vec::new();
        let mut logged_action = action.clone();
        let mut bet_delta: Option<i32> = None;
        let mut round_bet_after: Option<i32> = None;
        let mut total_bet_after: Option<i32> = None;

        match action {
            Action::Fold => {
                self.force_fold_player(player_index, &mut action_events);
            }
            Action::Call => {
                let call_amount = self.player_bet_limits(player_index).call_cost;
                let mod_before = (call_amount > 0 && self.special.pot_multiplier() != 1.0)
                    .then(|| special::public_modifier_views(self));
                {
                    let p = &mut self.players[player_index];
                    p.chips -= call_amount;
                    p.round_bet += call_amount;
                    p.total_bet += call_amount;
                    self.round_pool += call_amount;
                    p.acted = true;
                    p.turn_ended = true;

                    bet_delta = Some(call_amount);
                    round_bet_after = Some(p.round_bet);
                    total_bet_after = Some(p.total_bet);
                }
                if call_amount > 0 {
                    special::on_event(
                        GameEvent::PlayerBet {
                            player_id,
                            amount: call_amount,
                        },
                        self,
                        &mut action_events,
                    );
                }
                if let Some(before) = mod_before {
                    self.emit_public_modifiers_if_changed(&before, &mut action_events);
                }
            }
            Action::Raise { amount } => {
                if self.special.raises_blocked() {
                    return Err(GameError::RaiseBlocked);
                }

                let limits = self.player_bet_limits(player_index);
                if self.is_player_at_max_bet(&self.players[player_index]) || limits.max_raise == 0 {
                    return Err(GameError::InvalidAction);
                }

                let true_raise = amount.min(limits.max_raise);
                if true_raise <= 0 {
                    return Err(GameError::InvalidAction);
                }

                let maybe_max_bet = self.get_current_max_bet();
                let max_hand_capacity = maybe_max_bet.map_or(i32::MAX, |max_bet| {
                    (max_bet - self.players[player_index].total_bet).max(0)
                });
                let p = &self.players[player_index];
                let raise_cost = ((self.bet + true_raise) - p.round_bet).min(p.chips).min(max_hand_capacity);
                let new_total_bet = p.total_bet + raise_cost;
                let reached_cap = maybe_max_bet.map(|m| new_total_bet >= m).unwrap_or(false);

                if amount < limits.effective_min_raise && p.chips > raise_cost && !reached_cap {
                    return Err(GameError::RaiseBelowMin);
                }

                let mod_before = (raise_cost > 0 && self.special.pot_multiplier() != 1.0)
                    .then(|| special::public_modifier_views(self));
                let p = &mut self.players[player_index];
                p.chips -= raise_cost;
                p.round_bet += raise_cost;
                p.total_bet += raise_cost;
                self.round_pool += raise_cost;
                self.bet = p.round_bet.max(self.bet);

                logged_action = Action::Raise { amount: true_raise };
                bet_delta = Some(raise_cost);
                round_bet_after = Some(p.round_bet);
                total_bet_after = Some(p.total_bet);

                if true_raise > 0 {
                    for i in 0..self.players.len() {
                        if i != player_index && !self.players[i].folded {
                            let can_play_specials = self.player_has_usable_specials(&self.players[i]);
                            let can_bet = !self.is_player_all_in(&self.players[i]);
                            if can_bet || can_play_specials {
                                self.players[i].acted = false;
                                self.players[i].turn_ended = false;
                            }
                        }
                    }
                }
                self.players[player_index].acted = true;
                self.players[player_index].turn_ended = true;

                if raise_cost > 0 {
                    special::on_event(
                        GameEvent::PlayerBet {
                            player_id,
                            amount: raise_cost,
                        },
                        self,
                        &mut action_events,
                    );
                }
                if let Some(before) = mod_before {
                    self.emit_public_modifiers_if_changed(&before, &mut action_events);
                }
            }
            Action::Timeout => {
                self.force_fold_player(player_index, &mut action_events);
            }
            Action::PlaySpecial { card, target_id, card_index, slot_index } => {
                if self.special.specials_blocked() {
                    return Err(GameError::SpecialCardsBlocked);
                }

                let before = special::public_modifier_views(self);
                // special card usage should be visible before its effects
                let used_slot = card.use_card(player_id, target_id, card_index, slot_index, self, &mut action_events)?;
                if let Action::PlaySpecial { slot_index: ref mut logged_slot, .. } = logged_action {
                    *logged_slot = Some(used_slot);
                }
                self.emit_public_modifiers_if_changed(&before, &mut action_events);
            },
            Action::DiscardSpecial { card_index } => {
                if card_index >= self.players[player_index].special_cards.len() {
                    return Err(GameError::CardIndexInvalid);
                }

                let before = special::public_modifier_views(self);
                let card = self.players[player_index].special_cards[card_index];
                let copy_ordinal = self.players[player_index].special_cards[..card_index]
                    .iter()
                    .filter(|&&c| c == card)
                    .count();
                self.players[player_index].special_cards.remove(card_index);
                card.discard_card(player_id, card_index, copy_ordinal, self, &mut action_events)?;
                self.emit_public_modifiers_if_changed(&before, &mut action_events);
            }
        }

        let is_private_action = matches!(
            &logged_action,
            Action::PlaySpecial { card, .. } if card.is_private_play()
        ) || action_events
            .iter()
            .any(|e| matches!(e.action, MoveAction::ReplaceSpecial { .. }));
        events.push(MoveEvent { 
            actor_id: Some(player_id), 
            action: MoveAction::Action {
                action: logged_action,
                bet_delta,
                round_bet: round_bet_after,
                total_bet: total_bet_after,
            }, 
            private: is_private_action 
        });

        // ensures events caused by an action are always queued after the action itself
        events.extend(action_events);

        Ok(())
    }

    pub(crate) fn force_fold_player(&mut self, player_index: usize, events: &mut Vec<MoveEvent>) {
        let (player_id, total_bet) = {
            let p = &mut self.players[player_index];
            p.folded = true;
            p.acted = true;
            p.turn_ended = true;
            (p.id, p.total_bet)
        };
        special::on_event(GameEvent::PlayerFolded { player_id, total_bet }, self, events);
    }

    fn current_turn_complete(&self) -> bool {
        let current_player = &self.players[self.turn_index];
        let can_play_specials = self.player_has_usable_specials(current_player);

        current_player.folded || current_player.acted || current_player.turn_ended || (self.is_player_all_in(current_player) && !can_play_specials)
    }

    fn emit_public_modifiers_if_changed(
        &self,
        before: &[special::ActiveModifierView],
        events: &mut Vec<MoveEvent>,
    ) {
        let after = special::public_modifier_views(self);
        let baseline = events
            .iter()
            .rev()
            .find_map(|e| match &e.action {
                MoveAction::SyncModifiers { modifiers } => Some(modifiers.as_slice()),
                _ => None,
            })
            .unwrap_or(before);
        if after != baseline {
            events.push(MoveEvent {
                actor_id: None,
                action: MoveAction::SyncModifiers { modifiers: after },
                private: false,
            });
        }
    }

    fn advance_turn_index(&mut self, events: &mut Vec<MoveEvent>) {
        self.turn_index = (self.turn_index + 1) % self.players.len();

        let before = special::public_modifier_views(self);
        let next_player_id = self.players[self.turn_index].id;
        // clear expired blocks
        special::on_event(
            GameEvent::TurnAdvanced { player_id: next_player_id },
            self,
            events,
        );
        self.emit_public_modifiers_if_changed(&before, events);
    }

    /**
     * Gets .players() array index from player id
     */
    fn get_player_index(&self, player_id: usize) -> Result<usize, GameError> {
        if let Some(pos) = self.players.iter().position(|p| p.id == player_id) {
            Ok(pos)
        } else {
            Err(GameError::UnknownPlayer)
        }
    }

    fn process_pots(&mut self) {
        loop {
            let min_active_bet = self
                .players
                .iter()
                .filter(|p| !p.folded && p.round_bet > 0)
                .map(|p| p.round_bet)
                .min();

            let Some(slice_bet) = min_active_bet else {
                let mut dead_money = 0;
                for player in &mut self.players {
                    if player.round_bet > 0 {
                        dead_money += player.round_bet;
                        player.round_bet = 0;
                    }
                }
                if dead_money > 0 {
                    if let Some(last_pot) = self.pots.last_mut() {
                        last_pot.amount += dead_money;
                    } else {
                        let non_folded_ids: Vec<usize> = self
                            .players
                            .iter()
                            .filter(|p| !p.folded)
                            .map(|p| p.id)
                            .collect();
                        self.pots.push(Pot {
                            amount: dead_money,
                            players: non_folded_ids,
                        });
                    }
                }
                break;
            };

            let slice_eligible: Vec<usize> = self
                .players
                .iter()
                .filter(|p| !p.folded && p.round_bet > 0)
                .map(|p| p.id)
                .collect();

            let can_merge_into_last = self.pots.last().is_some_and(|last_pot| {
                let last_active_eligible: Vec<usize> = self
                    .players
                    .iter()
                    .filter(|p| !p.folded && last_pot.players.contains(&p.id))
                    .map(|p| p.id)
                    .collect();
                last_active_eligible.is_empty() || last_active_eligible == slice_eligible
            });

            if !can_merge_into_last {
                self.pots.push(Pot {
                    amount: 0,
                    players: Vec::new(),
                });
            }

            let pot_i = self.pots.len() - 1;
            for player in &mut self.players {
                if player.round_bet > 0 {
                    let contribution = player.round_bet.min(slice_bet);
                    player.round_bet -= contribution;
                    self.pots[pot_i].amount += contribution;
                    if !player.folded && !self.pots[pot_i].players.contains(&player.id) {
                        self.pots[pot_i].players.push(player.id);
                    }
                }
            }
        }

        self.round_pool = 0;
    }

    fn is_round_complete(&self) -> bool {
        let mut active_count = 0usize;
        let mut all_done = true;
        for p in &self.players {
            if p.folded {
                continue;
            }
            active_count += 1;
            let can_play_specials = self.player_has_usable_specials(p);
            let player_done = (self.is_player_all_in(p) && (!can_play_specials || p.acted || p.turn_ended))
                || (p.acted && p.round_bet == self.bet);
            if !player_done {
                all_done = false;
            }
        }
        active_count <= 1 || all_done
    }

    fn advance_to_next_round(&mut self, events: &mut Vec<MoveEvent>) {
        self.process_pots();

        special::on_event(GameEvent::StreetEnded, self, events);

        let old_turn_index = self.turn_index;
        let any_acted_this_street = self.players.iter().any(|p| !p.folded && p.acted);
        let all_unfolded_auto_skipped = !any_acted_this_street
            && self.players.iter().all(|p| {
                p.folded || (self.is_player_all_in(p) && !self.player_has_usable_specials(p))
            });

        for p in self.players.iter_mut() {
            p.round_bet = 0;
            p.acted = false;
            p.turn_ended = false;
            if let PlayerType::Computer(ref mut ai) = p.player_type {
                ai.on_new_street();
            }
        }
        self.bet = 0;
        self.round_pool = 0;

        let len = self.players.len();

        let start_index = if len == 2 { 
            self.dealer_index 
        } else { 
            (self.dealer_index + 1) % len 
        };
        
        let mut first_turn = start_index;
        for _ in 0..len {
            if !self.players[first_turn].folded && self.players[first_turn].chips > 0 {
                break;
            }
            first_turn = (first_turn + 1) % len;
        }
        self.turn_index = first_turn;

        match self.round {
            Round::Preflop => {
                self.deal_community_cards(3, Some(Round::Flop), events);
                self.deal_special_cards(1, events);
                self.round = Round::Flop;
            }
            Round::Flop => {
                self.deal_community_cards(1, Some(Round::Turn), events);
                self.round = Round::Turn;
            }
            Round::Turn => {
                self.deal_community_cards(1, Some(Round::River), events);
                self.round = Round::River;
            }
            Round::River => {
                self.round = Round::Showdown;
                self.resolve_showdown(events);
            }
            _ => {}
        }

        if matches!(self.round, Round::Flop | Round::Turn | Round::River) && len > 0 {
            self.tick_turn_modifiers_for_new_street(
                old_turn_index,
                start_index,
                first_turn,
                all_unfolded_auto_skipped,
                events,
            );
        }
    }

    fn tick_turn_modifiers_for_new_street(
        &mut self,
        old_turn_index: usize,
        start_index: usize,
        first_turn: usize,
        all_unfolded_auto_skipped: bool,
        events: &mut Vec<MoveEvent>,
    ) {
        let len = self.players.len();
        let before = special::public_modifier_views(self);

        if all_unfolded_auto_skipped {
            for offset in 0..len {
                let idx = (start_index + offset) % len;
                let player_id = self.players[idx].id;
                special::on_event(GameEvent::TurnAdvanced { player_id }, self, events);
            }
        } else if old_turn_index != first_turn {
            let mut idx = (old_turn_index + 1) % len;
            while idx != first_turn {
                let p = &self.players[idx];
                let is_inactive = p.folded || (self.is_player_all_in(p) && !self.player_has_usable_specials(p));
                if is_inactive {
                    let player_id = p.id;
                    special::on_event(GameEvent::TurnAdvanced { player_id }, self, events);
                }
                idx = (idx + 1) % len;
            }
            let first_player_id = self.players[first_turn].id;
            special::on_event(GameEvent::TurnAdvanced { player_id: first_player_id }, self, events);
        } else {
            let mut idx = start_index;
            while idx != first_turn {
                let p = &self.players[idx];
                let is_inactive = p.folded || (self.is_player_all_in(p) && !self.player_has_usable_specials(p));
                if is_inactive {
                    let player_id = p.id;
                    special::on_event(GameEvent::TurnAdvanced { player_id }, self, events);
                }
                idx = (idx + 1) % len;
            }
        }

        self.emit_public_modifiers_if_changed(&before, events);
    }

    fn get_next_active_player_index(&self, from_idx: usize) -> usize {
        let len = self.players.len();
        if len == 0 { return 0; }
        let mut curr = (from_idx + 1) % len;
        for _ in 0..len {
            if self.players[curr].chips > 0 && !self.players[curr].folded {
                return curr;
            }
            curr = (curr + 1) % len;
        }
        from_idx
    }

    fn get_next_player_with_chips(&self, from_idx: usize) -> usize {
        let len = self.players.len();
        if len == 0 {
            return 0;
        }
        for offset in 1..=len {
            let idx = (from_idx + offset) % len;
            if self.players[idx].chips > 0 {
                return idx;
            }
        }
        from_idx % len
    }

    fn make_player_pay_blind(&mut self, player_index: usize, blind_size: i32, events: &mut Vec<MoveEvent>) -> i32 {
        let actual_blind = blind_size.min(self.players[player_index].chips);
        self.players[player_index].chips -= actual_blind;
        self.players[player_index].total_bet = actual_blind;
        self.players[player_index].round_bet = actual_blind;
        if actual_blind > 0 {
            let player_id = self.players[player_index].id;
            special::on_event(
                GameEvent::PlayerBet {
                    player_id,
                    amount: actual_blind,
                },
                self,
                events,
            );
        }
        actual_blind
    }

    fn pay_blinds(&mut self, sb_index: usize, end_index: usize, events: &mut Vec<MoveEvent>) {
        let bb_index = self.get_next_active_player_index(sb_index);
        let blind_size = self.effective_blind();

        let sb = self.make_player_pay_blind(sb_index, blind_size / 2, events);
        let bb = self.make_player_pay_blind(bb_index, blind_size, events);

        self.round_pool = sb + bb;
        self.bet = sb.max(bb);
        self.turn_index = end_index;
    }

    fn start_new_hand(&mut self, events: &mut Vec<MoveEvent>) {
        let active_human_count = self.players.iter()
            .filter(|p| matches!(p.player_type, PlayerType::Human) && p.chips > 0)
            .count();

        let active_indices: Vec<usize> = self.players.iter().enumerate()
            .filter(|(_, p)| p.chips > 0)
            .map(|(i, _)| i)
            .collect();

        if active_indices.len() <= 1 || active_human_count == 0 {
            self.round = Round::Room;
            self.pots.clear();
            self.community.clear();
            self.round_pool = 0;
            self.bet = 0;
            return;
        }

        if self.dealer_index >= self.players.len() {
            self.dealer_index = 0;
        }
        if self.players[self.dealer_index].chips == 0 {
            self.dealer_index = self.get_next_player_with_chips(self.dealer_index);
        }

        self.round = Round::Preflop;
        self.bet = 0;
        self.round_pool = 0;
        self.pots.clear();
        self.community.clear();
        self.winning_hand_type.clear();
        self.pending_drafts.clear();

        self.deck = self.ctx.deck_type.get_associated_deck();
        self.deck.shuffle(&mut self.ctx.rng);

        for p in self.players.iter_mut() {
            // reset player params
            p.cards.clear();
            p.card_visibility.clear();
            p.round_bet = 0;
            p.total_bet = 0;
            if p.chips == 0 {
                p.acted = true;
                p.turn_ended = true;
                p.folded = true;
            } else {
                p.acted = false;
                p.turn_ended = false;
                p.folded = false;
            }

            // reset ai params
            if let PlayerType::Computer(ref mut ai) = p.player_type {
                ai.on_new_hand();
            }
        }

        special::on_event(GameEvent::HandStarted, self, events);

        self.deal_hole_cards(2, events);

        // heads up rules if 2 active players
        if active_indices.len() == 2 {
            self.pay_blinds(self.dealer_index, self.dealer_index, events);
        // otherwise typical rules
        } else {
            let sb_idx = self.get_next_active_player_index(self.dealer_index);
            let bb_idx = self.get_next_active_player_index(sb_idx);
            let first_turn = self.get_next_active_player_index(bb_idx);
            self.pay_blinds(sb_idx, first_turn, events);
        }
    }

    fn deal_hole_cards(&mut self, count: usize, events: &mut Vec<MoveEvent>) {
        for _ in 0..count {
            for i in 0..self.players.len() {
                self.deal_hole_card(self.players[i].id, events);
            }
        }
    }

    pub(crate) fn deal_hole_card(&mut self, player_id: usize, events: &mut Vec<MoveEvent>) {
        self.deal_hole_card_inner(player_id, false, events);
    }

    pub(crate) fn deal_public_hole_card(&mut self, player_id: usize, events: &mut Vec<MoveEvent>) {
        self.deal_hole_card_inner(player_id, true, events);
    }

    fn deal_hole_card_inner(&mut self, player_id: usize, is_public: bool, events: &mut Vec<MoveEvent>) {
        let player_index = self.get_player_index(player_id).unwrap();
        if self.players[player_index].folded {
            return;
        }

        let before = special::public_modifier_views(self);
        let reference_card = self.players[player_index]
            .cards
            .last()
            .copied()
            .or_else(|| self.community.last().copied());
        let next_card = special::draw_deck_card(
            self,
            DrawTarget::Hole { player_id },
            reference_card,
            events,
        );
        let visibility = if is_public {
            self.players.iter().map(|p| p.id).collect::<Vec<usize>>()
        } else {
            Vec::new()
        };
        let player_index = self.get_player_index(player_id).unwrap();
        self.players[player_index].cards.push(next_card);
        self.players[player_index].card_visibility.push(visibility);

        let public_cards = if is_public {
            vec![api::convert_to_cardview(&next_card)]
        } else {
            Vec::new()
        };
        events.push(MoveEvent {
            actor_id: Some(player_id),
            action: MoveAction::DealHole {
                count: 1,
                public_cards,
            },
            private: false,
        });
        self.emit_public_modifiers_if_changed(&before, events);
    }

    /**
     * Replaces a specified hole card of a specified player with a new hole card, populating an event Vector
     */
    fn replace_hole_card(&mut self, player_id: usize, card_idx: usize, replacement: ExpandedCard, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        let player_index = self.get_player_index(player_id).unwrap();
        if self.players[player_index].cards.get(card_idx).is_none() {
            return Err(GameError::CardIndexInvalid);
        }

        self.players[player_index].cards[card_idx] = replacement;

        events.push(MoveEvent {
            actor_id: Some(player_id),
            action: MoveAction::ReplaceHole {
                index: card_idx,
                public_card: None,
            },
            private: false,
        });

        Ok(())
    }

    /**
     * Replaces a specified community card with a provided replacement
     */
    fn replace_community_card(&mut self, card_idx: usize, replacement: ExpandedCard, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        if self.community.get(card_idx).is_none() {
            return Err(GameError::CardIndexInvalid);
        }

        self.community[card_idx] = replacement;

        events.push(MoveEvent {
            actor_id: None,
            action: MoveAction::ReplaceCommunity {
                index: card_idx,
                card: api::convert_to_cardview(&replacement),
            },
            private: false,
        });

        Ok(())
    }

    /**
     * Generic pot distribution function. Returns the winner IDs and total chip payouts of all winning players
     */
    fn distribute_pots<T: Ord>(&mut self, mut entries: Vec<(usize, T)>) -> (Vec<usize>, Vec<(usize, i32)>) {
        // sort in descending order
        entries.sort_by(|(_, a), (_, b)| b.cmp(a));

        // apply pot mult
        let pot_mult = self.special.pot_multiplier();
        for pot in &mut self.pots {
            pot.amount = (pot.amount as f64 * pot_mult).round() as i32;
        }

        let mut main_pot_winners = Vec::new();
        let mut payouts: std::collections::HashMap<usize, i32> = std::collections::HashMap::new();

        // iterates through all pots, finding winners for each and individually distributing chips
        for (pot_idx, pot) in self.pots.iter().enumerate() {
            let mut winners = Vec::new();
            if let Some(winning_entry) = entries.iter().find(|(id, _)| pot.players.contains(id)) {
                let winning_hand = &winning_entry.1;
                for (id, hand) in entries.iter() {
                    if pot.players.contains(id) && hand >= winning_hand {
                        winners.push(*id);
                    }
                }
            }

            if pot_idx == 0 {
                main_pot_winners = winners.clone();
            }

            if !winners.is_empty() {
                let split = pot.amount / winners.len() as i32;
                let mut remainder = pot.amount % winners.len() as i32;
                for winner_id in winners {
                    if let Ok(index) = self.get_player_index(winner_id) {
                        let base_payout = split + if remainder > 0 { remainder -= 1; 1 } else { 0 };
                        let payout = special::apply_chip_gain_multiplier(self, index, base_payout);
                        self.players[index].chips += payout;
                        *payouts.entry(winner_id).or_insert(0) += payout;
                    }
                }
            }
        }

        let payout_list: Vec<(usize, i32)> = payouts.into_iter().collect();
        (main_pot_winners, payout_list)
    }

    fn resolve_showdown(&mut self, events: &mut Vec<MoveEvent>) {
        self.process_pots();
        let total_chips: i32 = self.players.iter().map(|p| p.chips).sum::<i32>()
            + self.pots.iter().map(|p| p.amount).sum::<i32>();
        let main_pot_amount = self.pots.first().map(|p| p.amount).unwrap_or(0);

        // this function structure allows for modifiers to overwrite the default scoring
        // so long as they can produce a Vec of Ord elements to sort players by
        let (main_pot_winners, payouts) = if self.special.blackjack_active() {
            let scores: Vec<(usize, i32)> = self.players.iter()
                .filter(|p| !p.folded)
                .map(|p| (p.id, special::evaluate_blackjack_hand(&p.cards)))
                .collect();

            if let Some((_, best_score)) = scores.iter().max_by_key(|(_, score)| score) {
                self.winning_hand_type = if *best_score == -1 {
                    "Bust".to_string()
                } else {
                    best_score.to_string()
                };
            }

            self.distribute_pots(scores)
        } else {
            let invalid_hands = self.special.invalidated_hands();
            let hands: Vec<(usize, Hand)> = self.players.iter()
                .filter(|p| !p.folded)
                .map(|p| {
                    let cards = [&self.community[..], &p.cards[..]].concat();
                    (p.id, Hand::new(&cards, &self.ctx.hand_fns, invalid_hands, self.ctx.hand_size))
                }).collect();

            if let Some((_, winning_hand)) = hands.iter().max_by(|(_, a), (_, b)| a.cmp(b)) {
                self.winning_hand_type = winning_hand.hand_type.to_string();
            }

            self.distribute_pots(hands)
        };

        self.pots.clear();
        self.round_pool = 0;

        special::on_event(
            GameEvent::ShowdownResolved {
                payouts,
                reached_showdown: true,
            },
            self,
            events,
        );

        self.prepare_winner_drafts(&main_pot_winners, main_pot_amount, total_chips, true, events);
    }

    fn award_pot_to_single_winner(&mut self, winner_id: usize, events: &mut Vec<MoveEvent>) {
        self.process_pots();
        let total_chips: i32 = self.players.iter().map(|p| p.chips).sum::<i32>()
            + self.pots.iter().map(|p| p.amount).sum::<i32>();
        let raw_pot: i32 = self.pots.iter().map(|p| p.amount).sum::<i32>();
        let base_pot = (raw_pot as f64 * self.special.pot_multiplier()).round() as i32;
        let total_pot = if let Ok(index) = self.get_player_index(winner_id) {
            let boosted = special::apply_chip_gain_multiplier(self, index, base_pot);
            self.players[index].chips += boosted;
            self.turn_index = index;
            boosted
        } else {
            base_pot
        };
        self.pots.clear();
        self.round_pool = 0;

        special::on_event(
            GameEvent::ShowdownResolved {
                payouts: vec![(winner_id, total_pot)],
                reached_showdown: false,
            },
            self,
            events,
        );

        self.prepare_winner_drafts(&[winner_id], raw_pot, total_chips, false, events);
    }

    pub(crate) fn grant_chips(
        &mut self,
        player_idx: usize,
        base_amount: i32,
        after_showdown: bool,
        events: &mut Vec<MoveEvent>,
    ) -> i32 {
        let amount = special::apply_chip_gain_multiplier(self, player_idx, base_amount);
        if amount > 0 {
            let player_id = self.players[player_idx].id;
            self.players[player_idx].chips += amount;
            events.push(MoveEvent {
                actor_id: Some(player_id),
                action: MoveAction::GainChips {
                    amount,
                    after_showdown,
                },
                private: false,
            });
        }
        amount
    }

    pub(crate) fn add_pot_bonus(&mut self, bonus: i32) {
        if bonus <= 0 {
            return;
        }
        if self.pots.is_empty() {
            let active_players: Vec<usize> = self
                .players
                .iter()
                .filter(|p| !p.folded)
                .map(|p| p.id)
                .collect();
            self.pots.push(Pot {
                amount: bonus,
                players: active_players,
            });
        } else {
            self.pots[0].amount += bonus;
        }
    }

    pub(crate) fn player_has_usable_specials(&self, player: &Player) -> bool {
        if self.special.specials_blocked() {
            return false;
        }
        self.get_player_index(player.id)
            .is_ok_and(|idx| player.special_cards.iter().any(|&c| special::can_play_card(self, idx, c)))
    }

    pub(crate) fn progress_luck(&self) -> f64 {
        let progress = if self.endless_mode {
            1.0
        } else if self.ctx.round_limit <= 0 {
            0.0
        } else {
            (self.games_played as f64 / self.ctx.round_limit as f64).clamp(0.0, 1.0)
        };
        1.0 + progress
    }

    pub(crate) fn average_surviving_wealth(&self) -> f64 {
        let (total, count) = self
            .players
            .iter()
            .filter(|p| !p.remove && (p.chips + p.total_bet) > 0)
            .fold((0i64, 0usize), |(sum, n), p| {
                (sum + (p.chips + p.total_bet) as i64, n + 1)
            });
        if count > 0 && total > 0 {
            total as f64 / count as f64
        } else {
            self.ctx.starting_chips.max(1) as f64
        }
    }

    pub(crate) fn player_wealth_standing(&self, player_id: usize) -> f64 {
        let Ok(idx) = self.get_player_index(player_id) else {
            return 0.0;
        };
        let avg_wealth = self.average_surviving_wealth().max(1.0);
        let p = &self.players[idx];
        let wealth = (p.chips + p.total_bet).max(0) as f64;
        let ratio = (wealth / avg_wealth).max(0.25);
        ratio.log2().clamp(-1.0, 1.0)
    }

    pub(crate) fn player_comeback_luck_multiplier(&self, player_id: usize) -> f64 {
        let standing = self.player_wealth_standing(player_id);
        1.0 + special::COMEBACK_LUCK_BONUS * (-standing).max(0.0)
    }

    pub(crate) fn player_economy_role_multiplier(&self, player_id: usize) -> f64 {
        let standing = self.player_wealth_standing(player_id);
        special::WEALTH_ECONOMY_MAX_FACTOR.powf(-standing)
    }

    pub(crate) fn draft_pot_factor(&self, pot_amount: i32) -> f64 {
        let two_stacks = (2.0 * self.average_surviving_wealth()).max(1.0);
        (pot_amount.max(0) as f64 / two_stacks).clamp(0.0, 1.0)
    }

    pub(crate) fn player_special_card_limit(&self, player_index: usize) -> usize {
        if self.ctx.special_card_limit == 0 {
            0
        } else {
            self.ctx
                .special_card_limit
                .saturating_add(self.special.extra_special_capacity(self.players[player_index].id))
        }
    }

    fn grant_drafted_card(&mut self, player_id: usize, card: SpecialCard, bypass_limit: bool, events: &mut Vec<MoveEvent>) {
        if let Ok(idx) = self.get_player_index(player_id) {
            if bypass_limit || self.players[idx].special_cards.len() < self.player_special_card_limit(idx) {
                self.players[idx].special_cards.push(card);
                special::on_event(GameEvent::SpecialReceived { player_id, card }, self, events);
                special::on_event(GameEvent::DraftPicked { player_id }, self, events);
                events.push(MoveEvent {
                    actor_id: Some(player_id),
                    action: MoveAction::DealSpecial {
                        count: 1,
                        source_slot: None,
                    },
                    private: false,
                });
            } else {
                special::on_event(GameEvent::DraftSkipped { player_id }, self, events);
                events.push(MoveEvent {
                    actor_id: Some(player_id),
                    action: MoveAction::DraftSkippedFull,
                    private: true,
                });
            }
        }
    }

    fn prepare_winner_drafts(
        &mut self,
        main_pot_winners: &[usize],
        pot_amount: i32,
        total_chips: i32,
        reached_showdown: bool,
        events: &mut Vec<MoveEvent>,
    ) {
        self.pending_drafts.clear();

        if self.ctx.special_card_limit == 0 || main_pot_winners.is_empty() || total_chips <= 0 {
            self.round = Round::Showdown;
            return;
        }

        let effective_blind = self.effective_blind().max(1);
        let min_contested_pot = effective_blind + (effective_blind / 2);
        let pot_ratio = (pot_amount as f64 / total_chips as f64).clamp(0.0, 1.0);
        let pot_factor = self.draft_pot_factor(pot_amount);

        // disables winner drafts if the pot is too small relative to the overall wealth of all players
        if pot_amount <= min_contested_pot || pot_ratio < 0.03 {
            self.round = Round::Showdown;
            return;
        }

        let draft_targets = special::showdown_draft_targets(self, main_pot_winners, reached_showdown);

        for (player_id, draft_size, luck_scale) in draft_targets {
            let Ok(idx) = self.get_player_index(player_id) else {
                continue;
            };
            if self.players[idx].remove {
                continue;
            }

            if self.players[idx].special_cards.len() >= self.player_special_card_limit(idx) {
                special::on_event(GameEvent::DraftSkipped { player_id }, self, events);
                events.push(MoveEvent {
                    actor_id: Some(player_id),
                    action: MoveAction::DraftSkippedFull,
                    private: true,
                });
                continue;
            }

            let options = SpecialCard::draw_draft_options(draft_size, pot_factor, luck_scale, Some(player_id), self);
            if options.is_empty() {
                continue;
            }

            let chosen_draft_card = match &self.players[idx].player_type {
                PlayerType::Computer(ai) => {
                    let choice_idx = ai.choose_draft_option(&options, idx, self);
                    options.get(choice_idx).copied().or_else(|| options.first().copied())
                }
                PlayerType::Human => None,
            };
            if let Some(auto_card) = chosen_draft_card {
                self.grant_drafted_card(player_id, auto_card, false, events);
            } else if matches!(self.players[idx].player_type, PlayerType::Human) {
                self.pending_drafts.push(WinnerDraft {
                    player_id,
                    options,
                    bypass_limit: false,
                });
            }
        }

        self.round = if self.pending_drafts.is_empty() {
            Round::Showdown
        } else {
            Round::WinnerDraft
        };
    }

    pub(crate) fn pick_winner_draft(&mut self, player_id: usize, choice_index: usize) -> Result<Vec<MoveEvent>, GameError> {
        if self.round != Round::WinnerDraft && self.pending_drafts.is_empty() {
            return Err(GameError::InvalidRound);
        }

        let pos = self
            .pending_drafts
            .iter()
            .position(|draft| draft.player_id == player_id)
            .ok_or(GameError::InvalidAction)?;

        if choice_index >= self.pending_drafts[pos].options.len() {
            return Err(GameError::CardIndexInvalid);
        }

        let draft = self.pending_drafts.remove(pos);
        let chosen_card = draft.options[choice_index];

        let mut events = Vec::new();
        self.grant_drafted_card(player_id, chosen_card, draft.bypass_limit, &mut events);

        if self.round == Round::WinnerDraft && self.pending_drafts.is_empty() {
            self.round = Round::Showdown;
        }

        Ok(events)
    }

    pub(crate) fn skip_winner_draft(&mut self, player_id: usize) -> Result<Vec<MoveEvent>, GameError> {
        if self.round != Round::WinnerDraft && self.pending_drafts.is_empty() {
            return Err(GameError::InvalidRound);
        }

        let pos = self
            .pending_drafts
            .iter()
            .position(|draft| draft.player_id == player_id)
            .ok_or(GameError::InvalidAction)?;

        self.pending_drafts.remove(pos);

        let mut events = Vec::new();
        special::on_event(GameEvent::DraftSkipped { player_id }, self, &mut events);

        if self.round == Round::WinnerDraft && self.pending_drafts.is_empty() {
            self.round = Round::Showdown;
        }

        Ok(events)
    }

    pub(crate) fn timeout_winner_draft(&mut self) -> Vec<MoveEvent> {
        if self.round != Round::WinnerDraft {
            return Vec::new();
        }

        let drafts = std::mem::take(&mut self.pending_drafts);
        let mut events = Vec::new();

        for draft in drafts {
            if let Some(&auto_card) = draft.options.first() {
                self.grant_drafted_card(draft.player_id, auto_card, draft.bypass_limit, &mut events);
            }
        }

        self.round = Round::Showdown;
        events
    }

    fn end_hand(&mut self, events: &mut Vec<MoveEvent>) {
        self.games_played += 1;
        let removed_before_dealer = self
            .players
            .iter()
            .take(self.dealer_index)
            .filter(|p| p.remove)
            .count();
        let dealer_removed = self
            .players
            .get(self.dealer_index)
            .map_or(false, |p| p.remove);
        self.players.retain(|p| !p.remove);

        special::on_event(GameEvent::HandEnded, self, events);

        if self.players.is_empty() {
            self.dealer_index = 0;
            self.round = Round::Room;
            return;
        }

        let adjusted_dealer = self.dealer_index.saturating_sub(removed_before_dealer) % self.players.len();
        self.dealer_index = if dealer_removed {
            if self.players[adjusted_dealer].chips > 0 {
                adjusted_dealer
            } else {
                self.get_next_player_with_chips(adjusted_dealer)
            }
        } else {
            self.get_next_player_with_chips(adjusted_dealer)
        };

        if !self.endless_mode && self.games_played >= self.ctx.round_limit {
            if self.has_eligible_endless_players() {
                self.record_winners();
                self.round = Round::GameEnd;
            } else {
                self.end_game();
            }
            return;
        }

        self.round = Round::Preround;
    }

    /**
     * Handles the full process of dealing n community cards to the board, consuming a use of active
       draw rules and populating a given event Vector
     */
    fn deal_community_cards(&mut self, count: usize, street: Option<Round>, events: &mut Vec<MoveEvent>) {
        let before = special::public_modifier_views(self);
        let mut dealt_cards = Vec::with_capacity(count);
        for _ in 0..count {
            let reference_card = self.community.last().copied();
            let card = special::draw_deck_card(self, DrawTarget::Community, reference_card, events);
            self.community.push(card);
            dealt_cards.push(api::convert_to_cardview(&card));
        }

        events.push(MoveEvent {
            actor_id: None,
            action: MoveAction::DealCommunity {
                count,
                cards: dealt_cards,
                street: street.map(|r| r.to_string()),
            },
            private: false,
        });
        self.emit_public_modifiers_if_changed(&before, events);
    }

    fn remove_community_card(&mut self, index: usize, events: &mut Vec<MoveEvent>) -> Result<(), GameError> {
        if index >= self.community.len() {
            return Err(GameError::CardIndexInvalid);
        }

        self.community.remove(index);
        events.push(MoveEvent { 
            actor_id: None, 
            action: MoveAction::RemoveCommunity { index }, 
            private: false 
        });
        
        Ok(())
    }

    pub(crate) fn deal_drawn_special_cards(
        &mut self,
        player_idx: usize,
        cards: Vec<SpecialCard>,
        source_slot: Option<usize>,
        events: &mut Vec<MoveEvent>,
    ) {
        let dealt_count = cards.len();
        if dealt_count == 0 {
            return;
        }
        let player_id = self.players[player_idx].id;
        self.players[player_idx].special_cards.extend(cards.iter().copied());
        for card in cards {
            special::on_event(
                GameEvent::SpecialReceived {
                    player_id,
                    card,
                },
                self,
                events,
            );
        }
        events.push(MoveEvent {
            actor_id: Some(player_id),
            action: MoveAction::DealSpecial {
                count: dealt_count,
                source_slot,
            },
            private: false,
        });
    }

    fn deal_special_cards(&mut self, count: usize, events: &mut Vec<MoveEvent>) {
        let len = self.players.len();
        if len == 0 {
            return;
        }

        for offset in 0..len {
            let p_index = (self.dealer_index + 1 + offset) % len;
            let special_card_count = self.players[p_index].special_cards.len();
            let player_limit = self.player_special_card_limit(p_index);
            if self.players[p_index].folded || special_card_count >= player_limit {
                continue;
            }

            let special_capacity = player_limit.saturating_sub(special_card_count);

            let p_id = self.players[p_index].id;
            let drawn_count = count.min(special_capacity);
            let drawn_cards = SpecialCard::draw_special_cards(drawn_count, p_id, self);
            self.deal_drawn_special_cards(p_index, drawn_cards, None, events);
        }
    }

    fn record_winners(&mut self) {
        let max_chips = self.players.iter().map(|p| p.chips).max().unwrap_or(0);
        self.winner_ids = self
            .players
            .iter()
            .filter_map(|p| (p.chips == max_chips).then_some(p.id))
            .collect();
    }

    fn end_game(&mut self) {
        self.record_winners();

        special::on_event(GameEvent::GameEnded, self, &mut Vec::new());

        self.round = Round::GameEnd;
    }

    pub(crate) fn execute_console_command(
        &mut self,
        command: api::ConsoleCommand,
    ) -> Result<(api::ConsoleCommandOutcome, Vec<MoveEvent>), GameError> {
        if matches!(command, api::ConsoleCommand::Help) {
            return Ok((api::ConsoleCommandOutcome::Help, Vec::new()));
        }

        if matches!(self.round, Round::Room | Round::GameEnd) {
            return Err(GameError::InvalidRound);
        }

        let mut events = Vec::new();

        match command {
            api::ConsoleCommand::Help => unreachable!(),
            api::ConsoleCommand::SetChips { player_id, chips } => {
                if chips < 0 {
                    return Err(GameError::InvalidAction);
                }

                let idx = self.get_player_index(player_id)?;
                self.players[idx].chips = chips;

                if matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River)
                    && self.current_turn_complete()
                {
                    self.advance_game_loop(&mut events);
                }

                Ok((api::ConsoleCommandOutcome::ChipsSet { player_id, chips }, events))
            }
            api::ConsoleCommand::GiveCard { target, card, count } => {
                if count == 0 {
                    return Err(GameError::InvalidAction);
                }
                if self.round == Round::Preround {
                    return Err(GameError::InvalidRound);
                }

                match target {
                    api::CardTarget::Board => {
                        let mut dealt_cards = Vec::with_capacity(count);
                        for _ in 0..count {
                            self.community.push(card);
                            dealt_cards.push(api::convert_to_cardview(&card));
                        }
                        events.push(MoveEvent {
                            actor_id: None,
                            action: MoveAction::DealCommunity {
                                count,
                                cards: dealt_cards,
                                street: None,
                            },
                            private: false,
                        });
                    }
                    api::CardTarget::Player(player_id) => {
                        let idx = self.get_player_index(player_id)?;
                        for _ in 0..count {
                            self.players[idx].cards.push(card);
                            self.players[idx].card_visibility.push(Vec::new());
                        }
                        events.push(MoveEvent {
                            actor_id: Some(player_id),
                            action: MoveAction::DealHole {
                                count,
                                public_cards: Vec::new(),
                            },
                            private: false,
                        });
                    }
                }

                Ok((api::ConsoleCommandOutcome::CardGiven { target, card, count }, events))
            }
            api::ConsoleCommand::GiveSpecial { player_id, card, count } => {
                if count == 0 {
                    return Err(GameError::InvalidAction);
                }
                let idx = self.get_player_index(player_id)?;
                for _ in 0..count {
                    self.players[idx].special_cards.push(card);
                    special::on_event(GameEvent::SpecialReceived { player_id, card }, self, &mut events);
                }
                events.push(MoveEvent {
                    actor_id: Some(player_id),
                    action: MoveAction::DealSpecial {
                        count,
                        source_slot: None,
                    },
                    private: false,
                });

                Ok((api::ConsoleCommandOutcome::SpecialGiven { player_id, card, count }, events))
            }
            api::ConsoleCommand::DealSpecial { player_id, count } => {
                if count == 0 {
                    return Err(GameError::InvalidAction);
                }
                let idx = self.get_player_index(player_id)?;
                let cards = SpecialCard::draw_special_cards(count, player_id, self);
                if cards.is_empty() {
                    return Err(GameError::InvalidAction);
                }

                self.deal_drawn_special_cards(idx, cards.clone(), None, &mut events);

                Ok((api::ConsoleCommandOutcome::SpecialDealt { player_id, cards }, events))
            }
            api::ConsoleCommand::SkipStreet { count } => {
                if count == 0 {
                    return Err(GameError::InvalidAction);
                }
                if !matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                    return Err(GameError::InvalidRound);
                }

                let mut skipped = 0usize;
                for _ in 0..count {
                    if !matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                        break;
                    }

                    // Sweep active street bets into a single pot without creating 1-player side-pots on unmatched bets
                    let street_bets: i32 = self.players.iter().map(|p| p.round_bet).sum();
                    if street_bets > 0 {
                        let eligible_ids: Vec<usize> = {
                            let unfolded: Vec<usize> = self
                                .players
                                .iter()
                                .filter(|p| !p.folded)
                                .map(|p| p.id)
                                .collect();
                            if unfolded.is_empty() {
                                self.players.iter().filter(|p| p.round_bet > 0).map(|p| p.id).collect()
                            } else {
                                unfolded
                            }
                        };

                        if self.pots.is_empty() {
                            self.pots.push(Pot {
                                amount: 0,
                                players: eligible_ids.clone(),
                            });
                        }
                        if let Some(last_pot) = self.pots.last_mut() {
                            last_pot.amount += street_bets;
                            for pid in &eligible_ids {
                                if !last_pot.players.contains(pid) {
                                    last_pot.players.push(*pid);
                                }
                            }
                        }
                        for p in &mut self.players {
                            p.round_bet = 0;
                        }
                        self.round_pool = 0;
                    }

                    self.advance_to_next_round(&mut events);
                    skipped += 1;
                }

                if matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                    self.advance_game_loop(&mut events);
                }

                Ok((
                    api::ConsoleCommandOutcome::StreetsSkipped {
                        skipped,
                        round: self.round,
                    },
                    events,
                ))
            }
            api::ConsoleCommand::SkipHand { count } => {
                if count == 0 {
                    return Err(GameError::InvalidAction);
                }

                if matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                    let refunds: Vec<(usize, i32)> = self
                        .players
                        .iter_mut()
                        .filter_map(|p| {
                            let refunded = p.total_bet;
                            if refunded > 0 {
                                p.chips += refunded;
                            }
                            p.total_bet = 0;
                            p.round_bet = 0;
                            if refunded > 0 { Some((p.id, refunded)) } else { None }
                        })
                        .collect();

                    for (player_id, amount) in refunds {
                        special::on_event(GameEvent::BetWithdrawn { player_id, amount }, self, &mut events);
                    }
                    special::on_event(GameEvent::StreetEnded, self, &mut events);
                    self.pots.clear();
                    self.round_pool = 0;
                    self.bet = 0;
                }

                self.pending_drafts.clear();

                let mut skipped = 0usize;
                for step in 0..count {
                    self.end_hand(&mut events);
                    skipped += 1;
                    if matches!(self.round, Round::GameEnd | Round::Room) {
                        break;
                    }
                    if step + 1 < count && self.round == Round::Preround {
                        for p in self.players.iter_mut() {
                            p.folded = p.chips == 0;
                        }
                        special::on_event(GameEvent::HandStarted, self, &mut events);
                    }
                }

                if self.round == Round::Preround {
                    self.start_new_hand(&mut events);
                    if matches!(self.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
                        self.advance_game_loop(&mut events);
                    }
                }

                Ok((
                    api::ConsoleCommandOutcome::HandsSkipped {
                        skipped,
                        games_played: self.games_played,
                    },
                    events,
                ))
            }
            api::ConsoleCommand::CardDraft {
                player_id,
                simulated_chips,
            } => {
                let current_pot: i32 = self.pots.iter().map(|p| p.amount).sum::<i32>() + self.round_pool;
                let chips = simulated_chips.unwrap_or_else(|| {
                    if current_pot > 0 {
                        current_pot
                    } else {
                        (self.ctx.starting_chips / 2)
                            .max(self.ctx.blind_size.saturating_mul(5))
                            .max(1)
                    }
                });
                if chips < 0 {
                    return Err(GameError::InvalidAction);
                }

                let idx = self.get_player_index(player_id)?;

                let total_chips = {
                    let sum = self.players.iter().map(|p| p.chips).sum::<i32>() + current_pot;
                    if sum > 0 {
                        sum
                    } else {
                        (self.ctx.starting_chips * self.players.len().max(1) as i32).max(1)
                    }
                };

                let pot_ratio = (chips as f64 / total_chips as f64).clamp(0.0, 1.0);
                let pot_factor = self.draft_pot_factor(chips);
                let draft_size = special::player_winner_draft_size(self, player_id);
                let options = SpecialCard::draw_winner_draft_options(draft_size, pot_factor, Some(player_id), self);
                if options.is_empty() {
                    return Err(GameError::InvalidAction);
                }

                let chosen_bot_card = match &self.players[idx].player_type {
                    PlayerType::Computer(ai) => {
                        let choice_idx = ai.choose_draft_option(&options, idx, self);
                        Some(options[choice_idx])
                    }
                    PlayerType::Human => None,
                };
                if let Some(card) = chosen_bot_card {
                    self.grant_drafted_card(player_id, card, true, &mut events);
                    Ok((
                        api::ConsoleCommandOutcome::BotCardDrafted {
                            player_id,
                            simulated_chips: chips,
                            card,
                        },
                        events,
                    ))
                } else {
                    self.pending_drafts.retain(|d| d.player_id != player_id);
                    self.pending_drafts.push(WinnerDraft {
                        player_id,
                        options,
                        bypass_limit: true,
                    });
                    Ok((
                        api::ConsoleCommandOutcome::HumanCardDraftStarted {
                            player_id,
                            simulated_chips: chips,
                            pot_ratio,
                        },
                        events,
                    ))
                }
            }
        }
    }
}