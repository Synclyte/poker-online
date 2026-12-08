#![cfg(test)]

use crate::ai::AIType;
use crate::poker::{Card, ExpandedCard, Rank, Suit};
use crate::special::SpecialCard;
use crate::{Action, ConfigPlayer, DeckType, Game, GameConfig, GameError, MoveEvent, Round};

mod ai;
mod api_and_wasm;
mod draft_and_pools;
mod game_loop;
mod poker;
mod pots_and_betting;
mod specials;

pub(super) struct TestGameBuilder {
    humans: usize,
    bots: Vec<AIType>,
    rng_seed: u64,
    blind_size: i32,
    min_raise: i32,
    starting_chips: i32,
    special_card_limit: usize,
    deck_type: DeckType,
    max_players: Option<usize>,
    round_limit: i32,
    max_bet_multiplier: Option<u32>,
}

impl Default for TestGameBuilder {
    fn default() -> Self {
        Self {
            humans: 2,
            bots: Vec::new(),
            rng_seed: 0,
            blind_size: 20,
            min_raise: 10,
            starting_chips: 1000,
            special_card_limit: 0,
            deck_type: DeckType::Standard,
            max_players: None,
            round_limit: 30,
            max_bet_multiplier: None,
        }
    }
}

impl TestGameBuilder {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn humans(mut self, humans: usize) -> Self {
        self.humans = humans;
        self
    }

    pub(super) fn bots(mut self, bots: Vec<AIType>) -> Self {
        self.bots = bots;
        self
    }

    pub(super) fn seed(mut self, rng_seed: u64) -> Self {
        self.rng_seed = rng_seed;
        self
    }

    pub(super) fn blind_size(mut self, blind_size: i32) -> Self {
        self.blind_size = blind_size;
        self
    }

    pub(super) fn starting_chips(mut self, starting_chips: i32) -> Self {
        self.starting_chips = starting_chips;
        self
    }

    pub(super) fn special_limit(mut self, limit: usize) -> Self {
        self.special_card_limit = limit;
        self
    }

    pub(super) fn deck_type(mut self, deck_type: DeckType) -> Self {
        self.deck_type = deck_type;
        self
    }

    pub(super) fn max_players(mut self, max_players: usize) -> Self {
        self.max_players = Some(max_players);
        self
    }

    pub(super) fn round_limit(mut self, round_limit: i32) -> Self {
        self.round_limit = round_limit;
        self
    }

    pub(super) fn max_bet_multiplier(mut self, mult: Option<u32>) -> Self {
        self.max_bet_multiplier = mult;
        self
    }

    pub(super) fn build_config(&self) -> GameConfig {
        let mut players = Vec::with_capacity(self.humans + self.bots.len());
        for id in 0..self.humans {
            players.push(ConfigPlayer::Human { id });
        }
        for (offset, &ai_type) in self.bots.iter().enumerate() {
            players.push(ConfigPlayer::Bot {
                id: self.humans + offset,
                ai_type,
            });
        }
        let max_players = self.max_players.unwrap_or_else(|| players.len().max(2));
        GameConfig {
            players,
            rng_seed: self.rng_seed,
            blind_size: self.blind_size,
            min_raise: self.min_raise,
            starting_chips: self.starting_chips,
            special_card_limit: self.special_card_limit,
            deck_type: self.deck_type,
            max_players,
            round_limit: self.round_limit,
            max_bet_multiplier: self.max_bet_multiplier,
        }
    }

    pub(super) fn initialised(self) -> Game {
        let mut game = Game::new();
        game.update_config(self.build_config()).unwrap();
        game.initialise().unwrap();
        game.special.suppress_secret_drops = true;
        game
    }

    pub(super) fn started(self) -> Game {
        let mut game = self.initialised();
        game.start().unwrap();
        game
    }
}

pub(super) fn card(spec: &str) -> ExpandedCard {
    let lower = spec.trim().to_ascii_lowercase();
    match lower.as_str() {
        "joker" => ExpandedCard::get_joker(),
        "unmarked" | "null" => ExpandedCard::Unmarked,
        "rankless" => ExpandedCard::PlayingCard(Card {
            rank: Rank::None,
            suit: Suit::Suitless,
        }),
        _ => {
            let (rank_str, suit_str) = lower.split_at(lower.len() - 1);
            ExpandedCard::get_card(rank_str, suit_str)
        }
    }
}

pub(super) fn cards(specs: &[&str]) -> Vec<ExpandedCard> {
    specs.iter().map(|s| card(s)).collect()
}

pub(super) fn play_special(game: &mut Game, player_id: usize, card: SpecialCard) -> Result<Vec<MoveEvent>, GameError> {
    game.player_move(
        player_id,
        Action::PlaySpecial {
            card,
            target_id: None,
            card_index: None,
            slot_index: None,
        },
    )
}

pub(super) fn play_special_target(
    game: &mut Game,
    player_id: usize,
    card: SpecialCard,
    target_id: Option<usize>,
    card_index: Option<usize>,
) -> Result<Vec<MoveEvent>, GameError> {
    game.player_move(
        player_id,
        Action::PlaySpecial {
            card,
            target_id,
            card_index,
            slot_index: None,
        },
    )
}

pub(super) fn discard_special(
    game: &mut Game,
    player_id: usize,
    card_index: usize,
) -> Result<Vec<MoveEvent>, GameError> {
    game.player_move(player_id, Action::DiscardSpecial { card_index })
}

pub(super) fn check_down_to_showdown(game: &mut Game) -> Vec<MoveEvent> {
    let mut events = Vec::new();
    for _ in 0..40 {
        if !matches!(game.round, Round::Preflop | Round::Flop | Round::Turn | Round::River) {
            break;
        }
        let actor = game.get_current_turn_player_id();
        events.extend(game.player_move(actor, Action::Call).unwrap());
    }
    events
}
