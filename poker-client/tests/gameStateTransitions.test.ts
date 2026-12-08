import { describe, it, expect } from 'vitest';
import type {
    ActiveModifierInfo,
    GameStateData,
    MoveEvent,
    PlayerLobbyInfo,
    PlayerState,
    SpecialCardInfo,
    WireActiveModifierView,
} from '../src/pages/Game/game.types';
import {
    applyAddPot,
    applyExternalChipDeltaToState,
    applyIntermediateBetDelta,
    applyStreetAdvance,
    applySwapHandsHidden,
    applySwapHandsRevealed,
    applySyncModifiers,
    applyWithdrawBetRefund,
    buildClearedNewHandState,
    buildShowdownFinalRevealState,
    buildShowdownPreFlipState,
    classifyGameUpdate,
    collectPostShowdownGains,
    computeBlindAmounts,
    computeDisplayedHands,
    getGameOverWinners,
    hideVisibleCards,
    isActiveBettingRound,
    isEndRound,
    isInactiveRound,
    mergeDisplayedModifiers,
    resolvePlayerPlaceholders,
    resolveSpecialPlayAction,
    shouldResetTurnState,
    shouldSkipDuplicateBatch,
    updateCommunityCardsInState,
    updatePlayerCardsInState,
    updatePlayerInState,
} from '../src/pages/Game/gameStateTransitions';

function makePlayer(overrides: Partial<PlayerState> = {}): PlayerState {
    return {
        id: 0,
        chips: 1000,
        totalBet: 0,
        roundBet: 0,
        folded: false,
        acted: false,
        isTurn: false,
        isDealer: false,
        holeCards: [],
        specialCards: [],
        handType: '',
        ...overrides,
    };
}

function makeState(overrides: Partial<GameStateData> = {}): GameStateData {
    return {
        roundName: 'preflop',
        communityCards: [],
        pots: [],
        roundBetSum: 0,
        overallSum: 0,
        highestBet: 0,
        deckCards: 52,
        winningHandType: '',
        players: [makePlayer({ id: 0 }), makePlayer({ id: 1 })],
        modifiers: [],
        gamesPlayed: 0,
        ...overrides,
    };
}

describe('round predicates and placeholder helpers', () => {
    it('classifies end, inactive, and active betting rounds accurately', () => {
        expect(isEndRound('showdown')).toBe(true);
        expect(isEndRound('winnerdraft')).toBe(true);
        expect(isEndRound('river')).toBe(false);

        expect(isInactiveRound('room')).toBe(true);
        expect(isInactiveRound('preround')).toBe(true);
        expect(isInactiveRound('gameover')).toBe(true);
        expect(isInactiveRound('preflop')).toBe(false);

        expect(isActiveBettingRound('preflop')).toBe(true);
        expect(isActiveBettingRound('flop')).toBe(true);
        expect(isActiveBettingRound('turn')).toBe(true);
        expect(isActiveBettingRound('river')).toBe(true);
        expect(isActiveBettingRound('showdown')).toBe(false);
    });

    it('resolves [[player:id]] placeholders with lobby names or fallback IDs', () => {
        const lobbyMap = new Map<number, PlayerLobbyInfo>([
            [0, { id: 0, name: 'Alice', isHost: true, isBot: false }],
            [2, { id: 2, name: 'Risky Bot', isHost: false, isBot: true }],
        ]);
        expect(resolvePlayerPlaceholders('[[player:0]] hit [[player:2]] and [[player:5]]', lobbyMap))
            .toBe('Alice hit Risky Bot and Player 5');
    });

    it('updates players, cards, and community immutably without unnecessary clones', () => {
        const state = makeState();
        expect(updatePlayerInState(state, 99, p => ({ ...p, folded: true }))).toBe(state);
        expect(updatePlayerInState(state, 1, p => p)).toBe(state);

        const nextCards = updatePlayerCardsInState(
            state,
            0,
            'holeCards',
            cards => [...cards, { visibility: 'hidden' }],
            51,
        );
        expect(nextCards.players[0].holeCards).toHaveLength(1);
        expect(nextCards.deckCards).toBe(51);
        expect(state.players[0].holeCards).toHaveLength(0);

        const nextCommunity = updateCommunityCardsInState(
            nextCards,
            cards => [...cards, { visibility: 'visible', value: 'a:s' }],
            50,
        );
        expect(nextCommunity.communityCards).toHaveLength(1);
        expect(nextCommunity.deckCards).toBe(50);
    });
});

describe('intermediate chip and bet deltas', () => {
    it('applies external chip deltas and clamps at 0', () => {
        const state = makeState({ players: [makePlayer({ id: 0, chips: 50 })] });
        expect(applyExternalChipDeltaToState(state, 0, 0)).toBe(state);
        expect(applyExternalChipDeltaToState(state, 0, 25).players[0].chips).toBe(75);
        expect(applyExternalChipDeltaToState(state, 0, -200).players[0].chips).toBe(0);
    });

    it('updates bets, highestBet, and overallSum monotonically on bet delta', () => {
        const state = makeState({
            overallSum: 30,
            highestBet: 20,
            players: [makePlayer({ id: 0, chips: 980, roundBet: 20, totalBet: 20 })],
        });

        expect(applyIntermediateBetDelta(state, 99, -40)).toBe(state);

        const updated = applyIntermediateBetDelta(state, 0, -40);
        expect(updated.players[0].chips).toBe(940);
        expect(updated.players[0].roundBet).toBe(60);
        expect(updated.players[0].totalBet).toBe(60);
        expect(updated.highestBet).toBe(60);
        expect(updated.overallSum).toBe(70);

        const explicit = applyIntermediateBetDelta(updated, 0, 10, 0, 50);
        expect(explicit.players[0].chips).toBe(950);
        expect(explicit.players[0].roundBet).toBe(0);
        expect(explicit.players[0].totalBet).toBe(50);
        expect(explicit.overallSum).toBe(60);
    });
});

describe('classifyGameUpdate & buildClearedNewHandState', () => {
    it('treats initial preround or empty batch with no previous state as immediate apply', () => {
        const res = classifyGameUpdate(null, makeState({ roundName: 'preround' }), []);
        expect(res.shouldApplyImmediately).toBe(true);
    });

    it('detects first hand start vs endless continuation from gameover', () => {
        const dealEvents: MoveEvent[] = [
            { actorId: null, private: false, action: { type: 'gainChips', amount: 100 } },
            { actorId: 0, private: true, action: { type: 'dealHole', count: 2 } },
            { actorId: 1, private: false, action: { type: 'dealCommunity', count: 3 } },
        ];

        const firstHand = classifyGameUpdate(
            makeState({ roundName: 'preround', gamesPlayed: 0 }),
            makeState({ roundName: 'preflop', gamesPlayed: 0 }),
            dealEvents,
        );
        expect(firstHand.shouldApplyImmediately).toBe(false);
        expect(firstHand.isNewGame).toBe(false);
        expect(firstHand.startedNewHand).toBe(true);
        expect(firstHand.firstDealHoleIdx).toBe(1);
        expect(firstHand.preHandEvents).toHaveLength(1);
        expect(firstHand.remainingEvents).toHaveLength(2);
        expect(firstHand.deckCardsDealtInBatch).toBe(5);

        const normalRestart = classifyGameUpdate(
            makeState({ roundName: 'gameover', gamesPlayed: 5 }),
            makeState({ roundName: 'preflop', gamesPlayed: 0, isEndless: false }),
            dealEvents,
        );
        expect(normalRestart.isNewGame).toBe(true);
        expect(normalRestart.startedNewHand).toBe(true);

        const endlessContinuation = classifyGameUpdate(
            makeState({ roundName: 'gameover', gamesPlayed: 5 }),
            makeState({ roundName: 'preflop', gamesPlayed: 5, isEndless: true }),
            dealEvents,
        );
        expect(endlessContinuation.isNewGame).toBe(false);
        expect(endlessContinuation.startedNewHand).toBe(true);
    });

    it('sets enteredShowdown only once when transitioning into end-of-hand rounds', () => {
        const toShowdown = classifyGameUpdate(
            makeState({ roundName: 'river', gamesPlayed: 1 }),
            makeState({ roundName: 'showdown', gamesPlayed: 1 }),
            [],
        );
        expect(toShowdown.enteredShowdown).toBe(true);

        const toDraft = classifyGameUpdate(
            makeState({ roundName: 'showdown', gamesPlayed: 1 }),
            makeState({ roundName: 'winnerdraft', gamesPlayed: 1 }),
            [],
        );
        expect(toDraft.enteredShowdown).toBe(false);
    });

    it('never pre-marks dealt players as folded when a bot folds later in the same batch', () => {
        const tempMod: WireActiveModifierView = {
            id: 'ante',
            name: 'Ante Up',
            description: 'Temp',
            duration: 'Hand',
            icon: 'ante_up',
            isHeld: false,
            clearsOnHandEnd: true,
        };
        const heldMod: WireActiveModifierView = {
            id: 'magnet',
            name: 'Magnet',
            description: 'Held',
            duration: 'Permanent',
            icon: 'permanent_magnet',
            isHeld: true,
            clearsOnHandEnd: false,
        };
        const currentState = makeState({
            roundName: 'showdown',
            gamesPlayed: 1,
            modifiers: [tempMod, heldMod],
            players: [
                makePlayer({ id: 0, chips: 900, specialCards: [{ visibility: 'visible', value: 'joker' }] }),
                makePlayer({ id: 1, chips: 1100 }),
                makePlayer({ id: 2, chips: 0, folded: true }),
            ],
        });
        const nextState = makeState({
            roundName: 'preflop',
            gamesPlayed: 1,
            deckCards: 46,
            modifiers: [heldMod],
            players: [
                makePlayer({ id: 0, chips: 880, totalBet: 20, roundBet: 20, folded: false }),
                makePlayer({ id: 1, chips: 1080, totalBet: 20, roundBet: 20, folded: true }), // folded later in batch
                makePlayer({ id: 2, chips: 0, folded: true }), // busted, not dealt hole cards
            ],
        });
        const remainingEvents: MoveEvent[] = [
            { actorId: 0, private: true, action: { type: 'dealHole', count: 2 } },
            { actorId: 1, private: false, action: { type: 'dealHole', count: 2 } },
            { actorId: 1, private: false, action: { type: 'action', action: { type: 'playSpecial', card: 'chip_boost' } } },
            { actorId: 1, private: false, action: { type: 'action', action: { type: 'fold' } } },
        ];

        const cleared = buildClearedNewHandState({
            currentState,
            previousState: currentState,
            nextState,
            isNewGame: false,
            remainingEvents,
            deckCardsDealtInBatch: 4,
            config: { startingChips: 1000, specialCardLimit: 5 },
        });

        expect(cleared.roundName).toBe('preflop');
        expect(cleared.deckCards).toBe(50);
        expect(cleared.modifiers).toEqual([heldMod]);
        expect(cleared.players[0].folded).toBe(false);
        expect(cleared.players[0].specialCards).toHaveLength(1);
        expect(cleared.players[1].folded).toBe(false);
        expect(cleared.players[2].folded).toBe(true);
    });
});

describe('street sweeps, refunds, modifiers, swaps, and showdown state transforms', () => {
    it('computes initial blind amounts by subtracting post-blind bet deltas', () => {
        const nextState = makeState({
            players: [
                makePlayer({ id: 0, totalBet: 70 }),
                makePlayer({ id: 1, totalBet: 40 }),
            ],
        });
        const events: MoveEvent[] = [
            { actorId: 0, private: false, action: { type: 'action', action: { type: 'raise', amount: 50 }, betDelta: 50 } },
            { actorId: 1, private: false, action: { type: 'action', action: { type: 'call' }, betDelta: 20 } },
        ];
        const blinds = computeBlindAmounts(nextState, events);
        expect(blinds.get(0)).toBe(20);
        expect(blinds.get(1)).toBe(20);
    });

    it('collects post-showdown chip gains per player', () => {
        const events: MoveEvent[] = [
            { actorId: 0, private: false, action: { type: 'gainChips', amount: 50 } },
            { actorId: 1, private: false, action: { type: 'gainChips', amount: 25, afterShowdown: true } },
            { actorId: 1, private: false, action: { type: 'gainChips', amount: 15, afterShowdown: true } },
        ];
        const { postShowdownGains, afterShowdownGainByPlayer } = collectPostShowdownGains(events);
        expect(postShowdownGains).toHaveLength(2);
        expect(afterShowdownGainByPlayer.get(0)).toBeUndefined();
        expect(afterShowdownGainByPlayer.get(1)).toBe(40);
    });

    it('sweeps round bets into the pot and resets street state on advance', () => {
        const state = makeState({
            roundName: 'preflop',
            pots: [],
            roundBetSum: 120,
            highestBet: 60,
            players: [
                makePlayer({ id: 0, roundBet: 60, acted: true, isTurn: true }),
                makePlayer({ id: 1, roundBet: 60, acted: true, isTurn: false }),
            ],
        });
        const flop = applyStreetAdvance(state, 'flop');
        expect(flop.roundName).toBe('flop');
        expect(flop.pots).toEqual([120]);
        expect(flop.roundBetSum).toBe(0);
        expect(flop.highestBet).toBe(0);
        expect(flop.players.every(p => p.roundBet === 0 && !p.acted && !p.isTurn)).toBe(true);

        const turn = applyStreetAdvance({ ...flop, roundBetSum: 80 });
        expect(turn.roundName).toBe('turn');
        expect(turn.pots).toEqual([200]);
    });

    it('refunds withdrawn bets and applies pot additions accurately', () => {
        const state = makeState({
            overallSum: 150,
            roundBetSum: 100,
            pots: [50],
            players: [makePlayer({ id: 0, chips: 900, roundBet: 60, totalBet: 100 })],
        });
        const refunded = applyWithdrawBetRefund(state, 0, 60);
        expect(refunded.overallSum).toBe(90);
        expect(refunded.roundBetSum).toBe(40);
        expect(refunded.players[0].chips).toBe(960);
        expect(refunded.players[0].roundBet).toBe(0);
        expect(refunded.players[0].totalBet).toBe(0);

        const boosted = applyAddPot(refunded, 75);
        expect(boosted.pots).toEqual([125]);
        expect(boosted.overallSum).toBe(165);
    });

    it('preserves held and personal modifiers across syncModifiers', () => {
        const held: WireActiveModifierView = {
            id: 'magnet', name: 'Magnet', description: '', duration: 'Held', icon: 'magnet', isHeld: true, clearsOnHandEnd: false,
        };
        const personal: WireActiveModifierView = {
            id: 'luck', name: 'Luck', description: '', duration: 'Hand', icon: 'luck', isHeld: false, isPersonal: true, clearsOnHandEnd: true,
        };
        const oldPublic: WireActiveModifierView = {
            id: 'old_pub', name: 'Old', description: '', duration: 'Hand', icon: 'old', isHeld: false, clearsOnHandEnd: true,
        };
        const newPublic: WireActiveModifierView = {
            id: 'new_pub', name: 'New', description: '', duration: 'Hand', icon: 'new', isHeld: false, clearsOnHandEnd: true,
        };
        const synced = applySyncModifiers(makeState({ modifiers: [oldPublic, held, personal] }), [newPublic]);
        expect(synced.modifiers).toEqual([newPublic, held, personal]);
    });

    it('handles hand swap hide/reveal phases and showdown preFlip/finalReveal states', () => {
        const cardsA = [{ visibility: 'visible' as const, value: 'a:s' }, { visibility: 'hidden' as const }];
        const cardsB = [{ visibility: 'visible' as const, value: 'k:h' }, { visibility: 'visible' as const, value: 'k:d' }];
        expect(hideVisibleCards(cardsA)).toEqual([{ visibility: 'hidden', value: 'a:s' }, { visibility: 'hidden' }]);

        const state = makeState();
        const hiddenSwap = applySwapHandsHidden(state, 0, 1, cardsA, cardsB);
        expect(hiddenSwap.players[0].holeCards[0]?.visibility).toBe('hidden');
        expect(hiddenSwap.players[1].holeCards.every(c => c?.visibility === 'hidden')).toBe(true);

        const revealedSwap = applySwapHandsRevealed(hiddenSwap, 0, 1, cardsA, cardsB);
        expect(revealedSwap.players[0].holeCards[0]).toEqual({ visibility: 'visible', value: 'a:s' });
        expect(revealedSwap.players[1].holeCards).toEqual(cardsB);

        const currentShowdown = makeState({
            roundName: 'river',
            overallSum: 200,
            pots: [200],
            players: [
                makePlayer({ id: 0, chips: 900, holeCards: [{ visibility: 'visible', value: 'a:s' }] }),
                makePlayer({ id: 1, chips: 900, holeCards: [{ visibility: 'hidden' }] }),
            ],
        });
        const finalNextState = makeState({
            roundName: 'showdown',
            overallSum: 0,
            pots: [200],
            players: [
                makePlayer({ id: 0, chips: 1100, holeCards: [{ visibility: 'visible', value: 'a:s' }] }),
                makePlayer({ id: 1, chips: 900, holeCards: [{ visibility: 'visible', value: '7:c' }] }),
            ],
        });

        const preFlip = buildShowdownPreFlipState(currentShowdown, finalNextState);
        expect(preFlip.overallSum).toBe(200);
        expect(preFlip.players[0].chips).toBe(900);
        expect(preFlip.players[0].holeCards[0]?.visibility).toBe('visible');
        expect(preFlip.players[1].holeCards[0]).toEqual({ visibility: 'hidden', value: '7:c' });

        const finalReveal = buildShowdownFinalRevealState(currentShowdown, finalNextState);
        expect(finalReveal.overallSum).toBe(200);
        expect(finalReveal.players[0].chips).toBe(900);
        expect(finalReveal.players[1].holeCards[0]).toEqual({ visibility: 'visible', value: '7:c' });
    });
});

describe('batch dedupe, turn reset, modifier merging, special targeting, and modal helpers', () => {
    it('deduplicates stale batchIds and tracks turn resets', () => {
        expect(shouldSkipDuplicateBatch(undefined, 5)).toEqual({ skip: false, nextLastBatchId: 5 });
        expect(shouldSkipDuplicateBatch(5, 5)).toEqual({ skip: true, nextLastBatchId: 5 });
        expect(shouldSkipDuplicateBatch(4, 5)).toEqual({ skip: true, nextLastBatchId: 5 });
        expect(shouldSkipDuplicateBatch(6, 5)).toEqual({ skip: false, nextLastBatchId: 6 });

        const unchanged = shouldResetTurnState(
            { turnId: 0, roundName: 'preflop', gamesPlayed: 1 },
            makeState({ roundName: 'preflop', gamesPlayed: 1, players: [makePlayer({ id: 0, isTurn: true })] }),
        );
        expect(unchanged.changed).toBe(false);

        const changed = shouldResetTurnState(
            { turnId: 0, roundName: 'preflop', gamesPlayed: 1 },
            makeState({ roundName: 'flop', gamesPlayed: 1, players: [makePlayer({ id: 0, isTurn: false })] }),
        );
        expect(changed).toEqual({ changed: true, nextTurnId: null, nextRound: 'flop', nextGamesPlayed: 1 });
    });

    it('merges displayed modifiers smoothly with removal flags and referential stability', () => {
        const modA: ActiveModifierInfo = { id: 'a', name: 'A', description: 'desc', duration: '1', imgSrc: '/a.png' };
        const modB: ActiveModifierInfo = { id: 'b', name: 'B', description: 'desc', duration: '1', imgSrc: '/b.png' };

        const first = mergeDisplayedModifiers([], [modA]);
        expect(first).toEqual([modA]);
        expect(mergeDisplayedModifiers(first, [modA])).toBe(first);

        const removing = mergeDisplayedModifiers(first, [modB]);
        expect(removing).toEqual([{ ...modA, isRemoving: true }, modB]);
    });

    it('validates and constructs special play actions for all targeting modes', () => {
        const baseInfo: SpecialCardInfo = {
            label: 'Test',
            description: 'Test',
            target: 'none',
            rarity: 'common',
            isHeld: false,
            isUsableHeld: false,
            playAnimation: 'center',
        };

        expect(resolveSpecialPlayAction({
            cardValue: 'passive',
            info: { ...baseInfo, isHeld: true, isUsableHeld: false },
            myId: 0,
            selectedSlotIndex: 0,
            selectedTargetPlayerId: null,
            selectedTargetCardIndex: null,
        })).toEqual({ ok: false, warning: null });

        expect(resolveSpecialPlayAction({
            cardValue: 'opponent_card',
            info: { ...baseInfo, target: 'opponentPlayer' },
            myId: 0,
            selectedSlotIndex: 1,
            selectedTargetPlayerId: null,
            selectedTargetCardIndex: null,
        })).toEqual({ ok: false, warning: 'Select an opponent.' });

        expect(resolveSpecialPlayAction({
            cardValue: 'joker',
            info: { ...baseInfo, target: 'selfOrCommunityCard' },
            myId: 0,
            selectedSlotIndex: 2,
            selectedTargetPlayerId: 0,
            selectedTargetCardIndex: 1,
        })).toEqual({
            ok: true,
            action: { type: 'playSpecial', card: 'joker', targetId: 0, cardIndex: 1, slotIndex: 2 },
        });

        expect(resolveSpecialPlayAction({
            cardValue: 'joker',
            info: { ...baseInfo, target: 'selfOrCommunityCard' },
            myId: 0,
            selectedSlotIndex: 2,
            selectedTargetPlayerId: null,
            selectedTargetCardIndex: 3,
        })).toEqual({
            ok: true,
            action: { type: 'playSpecial', card: 'joker', cardIndex: 3, slotIndex: 2 },
        });
    });

    it('computes displayed hands (including endless 31/30) and game-over winners cleanly', () => {
        expect(computeDisplayedHands(makeState({ roundName: 'preflop', gamesPlayed: 30, isEndless: true }))).toBe(31);
        expect(computeDisplayedHands(makeState({ roundName: 'gameover', gamesPlayed: 30 }))).toBe(30);

        const tied = getGameOverWinners(makeState({
            roundName: 'gameover',
            gamesPlayed: 5,
            players: [
                makePlayer({ id: 0, chips: 1500 }),
                makePlayer({ id: 1, chips: 1500 }),
                makePlayer({ id: 2, chips: 200 }),
            ],
        }));
        expect(tied.isGameOver).toBe(true);
        expect(tied.maxChips).toBe(1500);
        expect(tied.winners.map(w => w.id)).toEqual([0, 1]);

        expect(getGameOverWinners(makeState({ roundName: 'river', gamesPlayed: 5 })).isGameOver).toBe(false);
    });
});
