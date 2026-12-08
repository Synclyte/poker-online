use std::cmp::Ordering;

use crate::poker::*;
use super::cards;

fn all_hand_fns() -> Vec<(HandType, fn(&Vec<ExpandedCard>, usize) -> Option<Hand>)> {
    HAND_TYPES
        .iter()
        .map(|&ht| (ht, HandType::get_check_fn(ht)))
        .collect()
}

fn eval(specs: &[&str], invalidated: &[HandType], hand_size: usize) -> Hand {
    Hand::new(&cards(specs), &all_hand_fns(), invalidated, hand_size)
}

#[test]
fn hand_types_static_is_strictly_descending_and_full_house_beats_straight() {
    for pair in HAND_TYPES.windows(2) {
        assert!(pair[0] > pair[1], "HAND_TYPES out of order: {:?} <= {:?}", pair[0], pair[1]);
    }
    // With 8 cards holding both an 8-high straight and a Full House, FullHouse must win
    let hand = eval(&["ks", "kh", "kd", "qc", "qs", "jh", "10d", "9c"], &[], 5);
    assert_eq!(hand.hand_type, HandType::FullHouse);

    // Flush + Straight on 7 cards must resolve to Flush
    let flush_hand = eval(&["as", "9s", "7s", "6s", "2s", "8h", "5d"], &[], 5);
    assert_eq!(flush_hand.hand_type, HandType::Flush);
}

#[test]
fn detects_all_hand_tiers_including_plain_wheel_and_broadway_straights() {
    let cases: &[(&[&str], HandType)] = &[
        (&["10s", "js", "qs", "ks", "as"], HandType::RoyalFlush),
        (&["5d", "4d", "3d", "2d", "ad"], HandType::StraightFlush),
        (&["9c", "9d", "9h", "9s", "ac"], HandType::FourOfAKind),
        (&["kh", "kd", "kc", "4s", "4h"], HandType::FullHouse),
        (&["ah", "jh", "8h", "4h", "2h"], HandType::Flush),
        (&["as", "2d", "3c", "4h", "5s"], HandType::Straight), // plain off-suit wheel
        (&["10s", "jd", "qc", "kh", "as"], HandType::Straight), // plain off-suit broadway
        (&["qs", "qh", "qd", "ac", "7s"], HandType::ThreeOfAKind),
        (&["js", "jh", "4c", "4d", "9s"], HandType::TwoPair),
        (&["10s", "10d", "ac", "8h", "3s"], HandType::Pair),
        (&["as", "kd", "9c", "6h", "2s"], HandType::HighCard),
        (&["unmarked", "unmarked", "unmarked"], HandType::None),
    ];

    for (specs, expected) in cases {
        let hand = eval(specs, &[], 5);
        assert_eq!(hand.hand_type, *expected, "Failed detection for {:?}", specs);
    }
}

#[test]
fn hand_tier_ordering_and_tiebreakers_across_all_categories() {
    let ordered_desc = [
        eval(&["10s", "js", "qs", "ks", "as"], &[], 5),
        eval(&["9h", "8h", "7h", "6h", "5h"], &[], 5),
        eval(&["2c", "2d", "2h", "2s", "3c"], &[], 5),
        eval(&["3s", "3h", "3d", "2c", "2h"], &[], 5),
        eval(&["7c", "5c", "4c", "3c", "2c"], &[], 5),
        eval(&["5s", "4d", "3c", "2h", "as"], &[], 5),
        eval(&["2s", "2h", "2d", "4c", "3s"], &[], 5),
        eval(&["3s", "3h", "2d", "2c", "4s"], &[], 5),
        eval(&["2s", "2h", "5d", "4c", "3s"], &[], 5),
        eval(&["7s", "5d", "4c", "3h", "2s"], &[], 5),
        eval(&[], &[], 5),
    ];
    for pair in ordered_desc.windows(2) {
        assert!(pair[0] > pair[1], "Expected {} > {}", pair[0], pair[1]);
    }

    // Kicker & component tiebreakers within the same tier
    assert!(eval(&["as", "kd", "qc", "jh", "4s"], &[], 5) > eval(&["ah", "kc", "qs", "jd", "3c"], &[], 5)); // HighCard 5th
    assert!(eval(&["ks", "kh", "ac", "9d", "4s"], &[], 5) > eval(&["kd", "kc", "as", "9h", "3d"], &[], 5)); // Pair 3rd kicker
    assert!(eval(&["as", "ah", "5c", "5d", "qs"], &[], 5) > eval(&["ad", "ac", "4s", "4h", "ks"], &[], 5)); // TwoPair 2nd pair
    assert!(eval(&["as", "ah", "kc", "kd", "qs"], &[], 5) > eval(&["ad", "ac", "ks", "kh", "js"], &[], 5)); // TwoPair kicker
    assert!(eval(&["qs", "qh", "qd", "ac", "8s"], &[], 5) > eval(&["qc", "qd", "qs", "ah", "7d"], &[], 5)); // Trips 2nd kicker
    assert!(eval(&["6s", "5d", "4c", "3h", "2s"], &[], 5) > eval(&["5h", "4s", "3d", "2c", "ah"], &[], 5)); // 6-high > wheel
    assert!(eval(&["as", "ks", "qs", "js", "5s"], &[], 5) > eval(&["ah", "kh", "qh", "jh", "4h"], &[], 5)); // Flush 5th
    assert!(eval(&["4s", "4h", "4d", "2c", "2s"], &[], 5) > eval(&["3s", "3h", "3d", "ac", "as"], &[], 5)); // FH trips > pair
    assert!(eval(&["as", "ah", "ad", "kc", "ks"], &[], 5) > eval(&["ac", "ad", "ah", "qs", "qh"], &[], 5)); // FH pair tiebreak
    assert!(eval(&["8s", "8h", "8d", "8c", "ks"], &[], 5) > eval(&["8s", "8h", "8d", "8c", "qh"], &[], 5)); // Quads kicker
    assert!(eval(&["7h", "6h", "5h", "4h", "3h"], &[], 5) > eval(&["5s", "4s", "3s", "2s", "as"], &[], 5)); // SF high

    // Identical rank hands in different suits must tie cleanly
    assert_eq!(
        eval(&["ks", "kc", "9d", "5h", "2s"], &[], 5)
            .cmp(&eval(&["kh", "kd", "9c", "5s", "2h"], &[], 5)),
        Ordering::Equal
    );
    assert_eq!(
        eval(&["10s", "js", "qs", "ks", "as"], &[], 5)
            .cmp(&eval(&["10h", "jh", "qh", "kh", "ah"], &[], 5)),
        Ordering::Equal
    );
}

#[test]
fn jokers_form_optimal_hands_including_backtracking_and_wheels() {
    assert_eq!(eval(&["as", "ks", "qs", "10s", "joker"], &[], 5).hand_type, HandType::RoyalFlush);
    assert_eq!(eval(&["9h", "8h", "6h", "5h", "joker"], &[], 5).hand_type, HandType::StraightFlush);
    assert_eq!(eval(&["7s", "7h", "7d", "2c", "joker"], &[], 5).hand_type, HandType::FourOfAKind);
    assert_eq!(eval(&["7s", "7h", "joker", "joker", "2c"], &[], 5).hand_type, HandType::FourOfAKind);

    // Best unrestricted hand with 2 or 3 jokers + pair uses Quads when FourOfAKind is allowed
    assert_eq!(eval(&["joker", "joker", "as", "ks", "kh"], &[], 5).hand_type, HandType::FourOfAKind);
    assert_eq!(eval(&["joker", "joker", "joker", "5s", "2d"], &[], 5).hand_type, HandType::FourOfAKind);

    // FullHouse backtracking when FourOfAKind is invalidated: [Joker, Joker, As, Ks, Kh] -> AAA-KK (not KKK-AA)
    let fh_backtrack = eval(&["joker", "joker", "as", "ks", "kh"], &[HandType::FourOfAKind], 5);
    assert_eq!(fh_backtrack.hand_type, HandType::FullHouse);
    assert_eq!(fh_backtrack.cards[0][0].card().rank, Rank::Ace);
    assert_eq!(fh_backtrack.cards[1][0].card().rank, Rank::King);

    // Three jokers + 5 + 2 picks 555-22 Full House when FourOfAKind is invalidated
    let three_joker_fh = eval(&["joker", "joker", "joker", "5s", "2d"], &[HandType::FourOfAKind], 5);
    assert_eq!(three_joker_fh.hand_type, HandType::FullHouse);
    assert_eq!(three_joker_fh.cards[0][0].card().rank, Rank::Five);
    assert_eq!(three_joker_fh.cards[1][0].card().rank, Rank::Two);

    // [Joker, As, 5s, 5h, 2d] has no pair+trips split without duplicating -> ThreeOfAKind (not FullHouse)
    assert_eq!(eval(&["joker", "as", "5s", "5h", "2d"], &[], 5).hand_type, HandType::ThreeOfAKind);

    // Straight joker picks 6-5-4-3-2 over 5-4-3-2-A and completes A-2-3-4-*5
    let six_high = eval(&["joker", "5s", "4d", "3c", "2h"], &[], 5);
    assert_eq!(six_high.hand_type, HandType::Straight);
    assert_eq!(six_high.cards[0][0].card().rank, Rank::Six);
    assert!(six_high > eval(&["joker", "4d", "3c", "2h", "as"], &[], 5));

    // Four natural Kings + Joker -> FourOfAKind(KKKK) with Ace spare
    let quads_plus_joker = eval(&["ks", "kh", "kd", "kc", "joker"], &[], 5);
    assert_eq!(quads_plus_joker.hand_type, HandType::FourOfAKind);
    assert_eq!(quads_plus_joker.spare[0].card().rank, Rank::Ace);
}

#[test]
fn invalidations_downgrade_hands_and_fallback_cleanly() {
    let royal = &["10s", "js", "qs", "ks", "as"];
    assert_eq!(eval(royal, &[HandType::RoyalFlush], 5).hand_type, HandType::StraightFlush);
    assert_eq!(eval(royal, &[HandType::RoyalFlush, HandType::StraightFlush], 5).hand_type, HandType::Flush);

    let full_house = &["ks", "kh", "kd", "4c", "4s"];
    assert_eq!(eval(full_house, &[HandType::FullHouse], 5).hand_type, HandType::ThreeOfAKind);
    assert_eq!(
        eval(full_house, &[HandType::FullHouse, HandType::ThreeOfAKind], 5).hand_type,
        HandType::TwoPair
    );

    // Invalidating all non-None hand types falls back to HandType::None without panic
    let all_invalidated = &HAND_TYPES[..HAND_TYPES.len() - 1];
    assert_eq!(eval(&["as", "kd", "qc", "jh", "9s"], all_invalidated, 5).hand_type, HandType::None);
}

#[test]
fn get_representation_prevents_invalid_rank_reuse_while_allowing_natural_suited_duplicates() {
    // 4 Aces + Joker with FourOfAKind invalidated -> ThreeOfAKind (never FullHouse AAA-AA)
    assert_eq!(
        eval(&["as", "ah", "ad", "ac", "joker"], &[HandType::FourOfAKind], 5).hand_type,
        HandType::ThreeOfAKind
    );

    // Adding a King allows genuine FullHouse AAA-KK
    let fh = eval(&["as", "ah", "ad", "ac", "joker", "ks"], &[HandType::FourOfAKind], 5);
    assert_eq!(fh.hand_type, HandType::FullHouse);
    assert_eq!(fh.cards[1][0].card().rank, Rank::King);

    // 4 Aces + 7 with 4OAK + 3OAK invalidated -> Pair (never TwoPair AA-AA)
    assert_eq!(
        eval(
            &["as", "ah", "ad", "ac", "7s"],
            &[HandType::FourOfAKind, HandType::ThreeOfAKind],
            5
        )
        .hand_type,
        HandType::Pair
    );

    // Flush with Joker fills *J (highest unused Spade) instead of cloning A♠
    let joker_flush = eval(&["as", "ks", "qs", "8s", "joker"], &[], 5);
    assert_eq!(joker_flush.hand_type, HandType::Flush);
    assert_eq!(joker_flush.cards[3][0].card().rank, Rank::Jack);
    assert!(eval(&["as", "ks", "qs", "js", "9s"], &[], 5) > joker_flush);

    // Natural duplicate suited cards (e.g. Double deck / SuitMatch) remain a valid Flush
    assert_eq!(eval(&["as", "as", "ks", "qs", "9s"], &[], 5).hand_type, HandType::Flush);
}

#[test]
fn seven_plus_card_selection_picks_best_five_cards() {
    // 3 pairs -> highest 2 pairs + best kicker (KK-QQ-9, not 44)
    let three_pairs = eval(&["ks", "kh", "qd", "qc", "4s", "4h", "9d"], &[], 5);
    assert_eq!(three_pairs.hand_type, HandType::TwoPair);
    assert_eq!(three_pairs.cards[0][0].card().rank, Rank::King);
    assert_eq!(three_pairs.cards[1][0].card().rank, Rank::Queen);
    assert_eq!(three_pairs.spare[0].card().rank, Rank::Nine);

    // 2 trips -> best Full House (QQQ-99, not 999-QQ)
    let two_trips = eval(&["qs", "qh", "qd", "9c", "9s", "9h", "2d"], &[], 5);
    assert_eq!(two_trips.hand_type, HandType::FullHouse);
    assert_eq!(two_trips.cards[0][0].card().rank, Rank::Queen);
    assert_eq!(two_trips.cards[1][0].card().rank, Rank::Nine);

    // Two competing 5-card flushes in 10 cards -> picks Ace-high flush over King-high flush
    let two_flushes = eval(
        &["ah", "jh", "8h", "5h", "2h", "ks", "qs", "9s", "7s", "3s"],
        &[],
        5,
    );
    assert_eq!(two_flushes.hand_type, HandType::Flush);
    assert_eq!(two_flushes.cards[0][0].card().rank, Rank::Ace);
}

#[test]
fn edge_inputs_clamp_and_card_eq_ord_contracts_hold() {
    // 0 cards, 1-4 cards, and Rank::None do not underflow or panic
    assert_eq!(eval(&[], &[], 5).hand_type, HandType::None);
    assert_eq!(eval(&["as", "ah", "ad"], &[], 5).hand_type, HandType::ThreeOfAKind);
    assert_eq!(eval(&["rankless", "ah", "kd", "7c", "3s"], &[], 5).hand_type, HandType::HighCard);
    assert!(get_representation(&cards(&["as", "ah", "ad", "ac", "ks", "kh"]), vec![3, 2], None, 4).is_none());

    // Hand::clamp returns middle value cleanly instead of max
    let low = eval(&["as", "kd", "9c", "6h", "3s"], &[], 5);
    let pair_cards = cards(&["8s", "8h", "kd", "6c", "3s"]);
    let mid = Hand::new(&pair_cards, &all_hand_fns(), &[], 5);
    let high = eval(&["ks", "kh", "kd", "qc", "qs"], &[], 5);
    assert!(low < mid && mid < high);
    assert_eq!(mid.clamp(low, high).hand_type, HandType::Pair);

    // ExpandedCard Eq/Ord distinguish Joker and Unmarked from PlayingCard while Display/Debug remain sound
    let joker = ExpandedCard::get_joker();
    let ace_spades = ExpandedCard::get_card("a", "s");
    let unmarked = ExpandedCard::Unmarked;
    let rankless = ExpandedCard::PlayingCard(Card {
        rank: Rank::None,
        suit: Suit::Suitless,
    });
    assert_ne!(joker, ace_spades);
    assert_ne!(unmarked, rankless);
    assert!(unmarked < rankless && ace_spades < joker);
    assert_eq!(joker.to_string(), "*a:s");
    assert_eq!(unmarked.to_string(), "Unmarked");
    assert!(format!("{:?}", joker).contains("Joker"));
    assert_eq!(Suit::from("invalid"), Suit::Suitless);
    assert_eq!(Rank::from(99u8), Rank::None);
    assert_eq!(Rank::from_str("invalid"), Rank::None);
}
