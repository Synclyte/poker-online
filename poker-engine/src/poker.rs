/**
 * Contains all poker hand comparison logic and poker-related structs
 */

use std::{cmp::{Ordering::{self, Equal}}, fmt::{self, Debug}};

use serde::Serialize;

#[derive(Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Debug)]
pub(crate) enum Rank {
    None,
    Two,
    Three,
    Four,
    Five, 
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
    Ace,
}
impl std::fmt::Display for Rank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Rank::None => "0",
            Rank::Two => "2",
            Rank::Three => "3",
            Rank::Four => "4",
            Rank::Five => "5", 
            Rank::Six => "6", 
            Rank::Seven => "7", 
            Rank::Eight => "8", 
            Rank::Nine => "9", 
            Rank::Ten => "10", 
            Rank::Jack => "j", 
            Rank::Queen => "q", 
            Rank::King => "k", 
            Rank::Ace => "a", 
        };

        f.write_str(message)
    }
}
impl Rank {
    pub(crate) fn from(num: impl TryInto<u8>) -> Rank {
        let n: u8 = num.try_into().unwrap_or(u8::MAX);
        match n {
            1 => Rank::Two,
            2 => Rank::Three,
            3 => Rank::Four,
            4 => Rank::Five,
            5 => Rank::Six,
            6 => Rank::Seven,
            7 => Rank::Eight,
            8 => Rank::Nine,
            9 => Rank::Ten,
            10 => Rank::Jack,
            11 => Rank::Queen,
            12 => Rank::King,
            13 => Rank::Ace,
            _ => Rank::None,
        }
    }

    pub(crate) fn from_str(str: &str) -> Rank {
        match str {
            "2" => Rank::Two,
            "3" => Rank::Three,
            "4" => Rank::Four,
            "5" => Rank::Five,
            "6" => Rank::Six,
            "7" => Rank::Seven,
            "8" => Rank::Eight,
            "9" => Rank::Nine,
            "10" => Rank::Ten,
            "j" => Rank::Jack,
            "q" => Rank::Queen,
            "k" => Rank::King,
            "a" => Rank::Ace,
            _ => Rank::None,
        }
    }
}
pub(crate) static RANKS: [Rank; 13] = [
    Rank::Two,
    Rank::Three, 
    Rank::Four, 
    Rank::Five, 
    Rank::Six, 
    Rank::Seven, 
    Rank::Eight, 
    Rank::Nine, 
    Rank::Ten, 
    Rank::Jack, 
    Rank::Queen, 
    Rank::King, 
    Rank::Ace
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Suit {
    Spades,
    Diamonds,
    Clubs,
    Hearts,
    Suitless,
}
impl std::fmt::Display for Suit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Suit::Spades => "s",
            Suit::Clubs => "c",
            Suit::Hearts => "h",
            Suit::Diamonds => "d",
            Suit::Suitless => "n",
        };

        f.write_str(message)
    }
}
impl std::fmt::Debug for Suit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Suit::Spades => "Spades",
            Suit::Clubs => "Clubs",
            Suit::Hearts => "Hearts",
            Suit::Diamonds => "Diamonds",
            Suit::Suitless => "Suitless",
        };

        f.write_str(message)
    }    
}
impl Suit {
    pub(crate) fn from(suit: &str) -> Suit {
        match suit {
            "s" => Suit::Spades,
            "d" => Suit::Diamonds,
            "c" => Suit::Clubs,
            "h" => Suit::Hearts,
            _ => Suit::Suitless,
        }
    }
}
pub(crate) static SUITS: [Suit; 4] = [Suit::Spades, Suit::Diamonds, Suit::Clubs, Suit::Hearts];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Card {
    pub(crate) rank: Rank,
    pub(crate) suit: Suit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpandedCard {
    PlayingCard(Card),
    Joker(Card),
    Unmarked,
}
impl std::fmt::Display for ExpandedCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExpandedCard::Joker(c) => write!(f, "*{}:{}", c.rank, c.suit),
            ExpandedCard::PlayingCard(c) => write!(f, "{}:{}", c.rank, c.suit),
            ExpandedCard::Unmarked => write!(f, "Unmarked")
        }
    }
}
impl Debug for ExpandedCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExpandedCard::Joker(c) => write!(f, "Joker ({})", ExpandedCard::PlayingCard(*c).to_string()),
            ExpandedCard::PlayingCard(c) => write!(f, "{} of {}", c.rank, c.suit),
            ExpandedCard::Unmarked => write!(f, "Unmarked")
        }        
    }
}
impl PartialOrd for ExpandedCard {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ExpandedCard {
    fn cmp(&self, other: &Self) -> Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}
impl ExpandedCard {
    fn sort_key(&self) -> (Rank, u8, Suit) {
        match self {
            Self::Unmarked => (Rank::None, 0, Suit::Suitless),
            Self::PlayingCard(c) => (c.rank, 1, c.suit),
            Self::Joker(c) => (c.rank, 2, c.suit),
        }
    }

    pub(crate) fn card(&self) -> &Card {
        match self {
            Self::PlayingCard(c) | Self::Joker(c) => c,
            Self::Unmarked => &Card { rank: Rank::None, suit: Suit::Suitless }
        }
    }
    
    pub(crate) fn get_card(rank: &str, suit: &str) -> ExpandedCard {
        ExpandedCard::PlayingCard( Card { rank: Rank::from_str(rank), suit: Suit::from(suit) } )
    }

    pub(crate) fn get_joker() -> ExpandedCard {
        ExpandedCard::Joker( Card { rank: Rank::Ace, suit: Suit::Spades } )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HandType {
    None,
    HighCard,
    Pair,
    TwoPair,
    ThreeOfAKind,
    Straight,
    Flush,
    FullHouse,
    FourOfAKind,
    StraightFlush,
    RoyalFlush,
}
impl fmt::Display for HandType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            HandType::None => "Nothing",
            HandType::HighCard => "High Card",
            HandType::Pair => "Pair",
            HandType::TwoPair => "Two Pair",
            HandType::ThreeOfAKind => "Three of a Kind",
            HandType::FullHouse => "Full House",
            HandType::Flush => "Flush",
            HandType::Straight => "Straight",
            HandType::FourOfAKind => "Four of a Kind",
            HandType::StraightFlush => "Straight Flush",
            HandType::RoyalFlush => "Royal Flush",
        };

        f.write_str(message)
    }
}
impl HandType {
    /**
     Returns relevant function for checking the requested hand type, allowing a function array to be build/iterated over.
     * This is used for 2 main reasons:
     * Improving modularity (allows new hands to be added without much extra effort)
     * Improving code performance (does not attempt to find unused hand types)
     */
    pub(crate) fn get_check_fn(hand_type: HandType) -> fn(&Vec<ExpandedCard>, usize) -> Option<Hand> {
        fn build_hand(hand_info: Option<(Vec<Vec<ExpandedCard>>, Vec<ExpandedCard>)>, hand_type: HandType) -> Option<Hand> {
            if let Some(hand) = hand_info {
                return Some( Hand { hand_type: hand_type, cards: hand.0, spare: hand.1 } );
            }
            None
        }

        match hand_type {
            HandType::RoyalFlush => |cards, hand_size| {
                for i in 0..SUITS.len() {
                    if let Some((cards, spare)) = (get_straight(cards, 5, Some(SUITS[i]), hand_size)) && cards[0][0].card().rank == Rank::Ace {
                        return Some( Hand { hand_type: HandType::RoyalFlush, cards, spare } );
                    }
                }
                None
            },
            HandType::StraightFlush => |cards, hand_size| {
                return SUITS.iter()
                    .filter_map(|s| get_straight(cards, 5, Some(*s), hand_size))
                    .map(|(s_c, s_s)| Hand { hand_type: Self::StraightFlush, cards: s_c, spare: s_s } )
                    .max_by(|h_1, h_2| h_1.cmp(h_2))
            },
            HandType::FourOfAKind => |cards, hand_size| build_hand(get_representation(cards, vec![4], None, hand_size), HandType::FourOfAKind),
            HandType::FullHouse => |cards, hand_size| build_hand(get_representation(cards, vec![3, 2], None, hand_size), HandType::FullHouse),
            HandType::Straight => |cards, hand_size| build_hand(get_straight(cards, 5, None, hand_size), HandType::Straight),
            HandType::Flush => |cards, hand_size| {
                return SUITS.iter()
                    .filter_map(|s| get_representation(cards, vec![1, 1, 1, 1, 1], Some(*s), hand_size))
                    .map(|(s_c, s_s)| Hand { hand_type: Self::Flush, cards: s_c, spare: s_s } )
                    .max_by(|h_1, h_2| h_1.cmp(h_2))
            },
            HandType::ThreeOfAKind => |cards, hand_size| build_hand(get_representation(cards, vec![3], None, hand_size), HandType::ThreeOfAKind),
            HandType::TwoPair => |cards, hand_size| build_hand(get_representation(cards, vec![2, 2], None, hand_size), HandType::TwoPair),
            HandType::Pair => |cards, hand_size| build_hand(get_representation(cards, vec![2], None, hand_size), HandType::Pair),
            HandType::HighCard => |cards, hand_size| build_hand(get_representation(cards, vec![1], None, hand_size), HandType::HighCard),
            _ => |cards, hand_size|
                Some(Hand { hand_type: HandType::None, cards: vec![], spare: cards[..hand_size.min(cards.len())].to_vec()
            }),
        } 
    }
}
pub(crate) static HAND_TYPES: [HandType; 11] = [
    HandType::RoyalFlush, HandType::StraightFlush, HandType::FourOfAKind, HandType::FullHouse,
    HandType::Flush, HandType::Straight, HandType::ThreeOfAKind, HandType::TwoPair,
    HandType::Pair, HandType::HighCard, HandType::None
];

struct HandContext<'a> {
    cards: &'a Vec<ExpandedCard>,
    organised_cards: Vec<Vec<usize>>,
    joker_indices: Vec<usize>,
    jokers: usize,
    used_counts: [usize; 13],
    rank_used: [bool; 13],
    suit: Option<Suit>,
}
impl HandContext<'_> {
    fn new<'a>(cards: &'a Vec<ExpandedCard>, suit: Option<Suit>) -> HandContext<'a> {
        let mut organised_cards: Vec<Vec<usize>> = vec![vec![]; 13];
        let mut joker_indices: Vec<usize> = Vec::new();
        let mut jokers: usize = 0;

        for (i, c) in cards.iter().enumerate() {
            match c {
                ExpandedCard::Joker(_) => {
                    jokers += 1;
                    joker_indices.push(i);
                }
                ExpandedCard::PlayingCard(card)
                    if card.rank != Rank::None && suit.is_none_or(|required| card.suit == required) =>
                {
                    organised_cards[card.rank as usize - 1].push(i);
                }
                _ => {}
            }
        }

        HandContext {
            cards,
            organised_cards,
            joker_indices,
            jokers,
            used_counts: [0; 13],
            rank_used: [false; 13],
            suit,
        }
    }

    fn extract_hand(
        &self, 
        mut representation_cards: Vec<(Rank, Vec<usize>)>, 
        hand_size: usize) -> Option<(Vec<Vec<ExpandedCard>>, Vec<ExpandedCard>)> 
    {
        let mut available_cards: Vec<bool> = vec![true; self.cards.len()];
        let mut joker_iter = self.joker_indices.iter();
        let mut hand_cards: Vec<Vec<ExpandedCard>> = Vec::new();

        // populate empty joker indices
        for i in 0..representation_cards.len() {
            hand_cards.push(vec![]);
            for j in 0..representation_cards[i].1.len() {
                if representation_cards[i].1[j] == usize::MAX {
                    let joker_index = joker_iter.next().unwrap();
                    representation_cards[i].1[j] = *joker_index;
                    hand_cards[i].push(ExpandedCard::Joker( Card { rank: representation_cards[i].0, suit: self.suit.unwrap_or(Suit::Spades)} ))
                } else {
                    hand_cards[i].push(self.cards[representation_cards[i].1[j]]);
                }
                available_cards[representation_cards[i].1[j]] = false;
            }
        }

        // get spare cards to populate remainder of hand, selecting the best ranks
        let representation_card_len = representation_cards.iter().fold(0, |acc, (_, v)| acc + v.len());
        let cards_needed = hand_size - representation_card_len;
        let mut candidates: Vec<ExpandedCard> = available_cards.iter().enumerate()
            .filter_map(|(i, available)| if *available { Some(self.cards[i]) } else { None })
            .collect();
        candidates.sort_by(|a, b| b.cmp(a));
        let extra_cards: Vec<ExpandedCard> = candidates.into_iter().take(cards_needed).collect();
        
        Some((hand_cards, extra_cards))
    }
}

#[derive(Eq)]
pub(crate) struct Hand {
    pub(crate) hand_type: HandType,
    pub(crate) cards: Vec<Vec<ExpandedCard>>,
    pub(crate) spare: Vec<ExpandedCard>,
}
impl fmt::Display for Hand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {:?}: {:?}", self.hand_type, self.cards, self.spare)
    }
}
impl Hand {
    pub(crate) fn new(cards: &Vec<ExpandedCard>, hand_fns: &Vec<(HandType, fn(&Vec<ExpandedCard>, usize) -> Option<Hand>)>, invalidated_hands: &[HandType], hand_size: usize) -> Self {
        if cards.len() <= 0 {
            return Hand { hand_type: HandType::None, cards: vec![], spare: vec![] };
        }
        for (hand_type, hand_fn) in hand_fns {
            if invalidated_hands.iter().all(|invalid_hand| invalid_hand != hand_type) && let Some(hand) = hand_fn(cards, hand_size) {
                return hand;
            }
        }
        Hand { hand_type: HandType::None, cards: vec![], spare: cards.clone() }
    }

    fn compare(&self, other: &Self) -> Ordering {
        if self.hand_type != other.hand_type {
            return self.hand_type.cmp(&other.hand_type);
        }

        for i in 0..self.cards.len().min(other.cards.len()) {
            let cmp = self.cards[i][0].card().rank.cmp(&other.cards[i][0].card().rank);
            if cmp != Equal {
                return cmp;
            }
        }

        for i in 0..self.spare.len().min(other.spare.len()) {
            let cmp = self.spare[i].card().rank.cmp(&other.spare[i].card().rank);
            if cmp != Equal {
                return cmp;
            }
        }

        Equal
    }
}
impl PartialEq for Hand {
    fn eq(&self, other: &Self) -> bool {
        Hand::compare(&self, other) == Equal
    }
}
impl PartialOrd for Hand {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(Hand::compare(&self, other))
    }
}
impl Ord for Hand {
    fn cmp(&self, other: &Self) -> Ordering {
        Hand::compare(&self, other)
    }
}

/**
 * Takes an unordered list of cards, a Vec<usize> containing a representation of a hand (i.e. (3, 2) is a full house), and a suit
 * Returns the cards which match the given representation and suit and the best remaining cards in hand, otherwise returns None
 * Works greedily - will always select the highest ranked cards matching a representation first
 */
pub(crate) fn get_representation(
    cards: &Vec<ExpandedCard>, 
    representation: Vec<usize>, 
    suit: Option<Suit>, 
    hand_size: usize
    ) -> Option<(Vec<Vec<ExpandedCard>>, Vec<ExpandedCard>)> 
{
    let cards_required = representation.iter().sum::<usize>();
    if hand_size < cards_required || cards.len() < cards_required {
        return None;
    }

    let mut ctx = HandContext::new(&cards, suit);
    if ctx.cards.len() < cards_required {
        return None;
    }

    let distinct_ranks = representation.iter().any(|&n| n > 1);

    // recursive backtracking matcher - guaranteed to find best representation with jokers if one exists
    fn match_group(
        group: usize, 
        rep_index: usize, 
        representation: &Vec<usize>, 
        distinct_ranks: bool,
        matched_group: &mut Vec<(Rank, Vec<usize>)>, 
        ctx: &mut HandContext<'_>) 
        -> bool 
    {
        // termination cases - exit when representation is populated or all groups have been explored
        if rep_index == representation.len() {
            return true;
        }

        let cards_required = representation[rep_index];
        let matching_cards = ctx.organised_cards[group].len();
        let rank_uses = ctx.used_counts[group];
        let available = matching_cards - rank_uses;
        let rank_blocked = if distinct_ranks {
            ctx.rank_used[group]
        } else {
            available == 0 && ctx.rank_used[group]
        };

        // checks whether the card requirement can be met for the given rank
        if !rank_blocked && available + ctx.jokers >= cards_required {
            let cards_taken = available.min(cards_required);
            let jokers_taken = cards_required - cards_taken;

            let mut matched_cards = ctx.organised_cards[group][rank_uses..rank_uses + cards_taken].to_vec();
            matched_cards.extend(vec![usize::MAX; jokers_taken]);

            let prev_rank_used = ctx.rank_used[group];
            ctx.used_counts[group] += cards_taken;
            ctx.jokers -= jokers_taken;
            ctx.rank_used[group] = true;
            matched_group.push((Rank::from(group + 1), matched_cards));

            let same_next_group = representation.get(rep_index + 1) == Some(&cards_required);
            let can_recurse = !same_next_group || !distinct_ranks || group > 0;
            if can_recurse {
                let next_start = if !same_next_group {
                    12
                } else if distinct_ranks {
                    group - 1
                } else {
                    group
                };
                if match_group(next_start, rep_index + 1, representation, distinct_ranks, matched_group, ctx) {
                    return true;
                }
            }

            matched_group.pop();
            ctx.rank_used[group] = prev_rank_used;
            ctx.jokers += jokers_taken;
            ctx.used_counts[group] -= cards_taken;            
        }

        // no match failure - if this was the final group, no match can be found
        if group == 0 {
            return false;
        }

        // no match recursion - if there are not enough cards in the current group to reach the representation, try the next group 
        match_group(group - 1, rep_index, representation, distinct_ranks, matched_group, ctx)
    }

    let mut representation_cards: Vec<(Rank, Vec<usize>)> = Vec::new();
    if match_group(12, 0, &representation, distinct_ranks, &mut representation_cards, &mut ctx) {
        ctx.extract_hand(representation_cards, hand_size)
    } else {
        None
    }
}

/**
 * Takes an unordered list of cards, a length, and a suit
 * Returns a straight of the specified length and suit
 * Greedily chooses the straight made of the highest ranked cards, considering straights possible with jokers
 */
fn get_straight(cards: &Vec<ExpandedCard>, size: usize, suit: Option<Suit>, hand_size: usize) -> Option<(Vec<Vec<ExpandedCard>>, Vec<ExpandedCard>)> {
    if hand_size < size || cards.len() < size {
        return None;
    }

    let mut ctx = HandContext::new(&cards, suit);

    fn find_straight(size: usize, straight: &mut Vec<(Rank, Vec<usize>)>, ctx: &mut HandContext<'_>) -> bool {
        let size_i32 = size as i32;
        for i in (size_i32 - 2..=12).rev() {
            let mut matches = 0;

            // check for matches
            for n in (i - size_i32 + 1..=i).rev() {
                // loops - ensures ace low straights are checked
                let index = n.rem_euclid(13) as usize;
                if ctx.organised_cards[index].len() >= 1 {
                    matches += 1;
                }
            }

            // if there are sufficient matches, build the straight
            if matches + ctx.jokers >= size {
                for n in (i - size_i32 + 1..=i).rev() {
                    let index = n.rem_euclid(13) as usize;
                    straight.push((Rank::from(index + 1), if ctx.organised_cards[index].len() >= 1 {
                        vec![ctx.organised_cards[index][ctx.used_counts[index]]]
                    } else {
                        vec![usize::MAX]
                    }));
                }
                return true;
            }
        }
        false
    }

    let mut straight = Vec::with_capacity(size);
    if find_straight(size, &mut straight, &mut ctx) {
        ctx.extract_hand(straight, hand_size)
    } else {
        None
    }
}