import { createRequire } from 'module';
import { beforeAll, describe, expect, it } from 'vitest';
import type { GameStateData, MoveResult, SpecialCardMetadata } from '../src/pages/Game/game.types';
import { buildSpecialCardInfo } from '../src/pages/Game/cardUtils';
import {
    GLOSSARY_TERMS,
    extractReferencedCardIds,
    parseDescriptionSegments,
} from '../src/pages/Game/descriptionFormatting';
import { getSpecialCardMetadata, setSpecialCardCatalog } from '../src/pages/Game/specialCardCatalog';
import {
    applyStreetAdvance,
    applyWithdrawBetRefund,
    buildClearedNewHandState,
    buildShowdownFinalRevealState,
    buildShowdownPreFlipState,
    classifyGameUpdate,
    computeBlindAmounts,
    computeDisplayedHands,
} from '../src/pages/Game/gameStateTransitions';

interface WasmGameAPI {
    new (): {
        update_config(configJson: string): string;
        initialise(): string;
        start(): string;
        player_move(playerId: number, actionJson: string): string;
        debug_command(callerId: number, command: string): string;
        pick_winner_draft(playerId: number, choiceIndex: number): string;
        skip_winner_draft(playerId: number): string;
        continue_endless(): string;
        get_round(): string;
        get_current_turn_player(): number;
        get_game_state(playerId: number): string;
    };
}

interface WasmEngineModule {
    GameAPI: WasmGameAPI;
    get_special_card_catalog: () => string;
}

const require = createRequire(import.meta.url);
const wasmEngine = require('../../poker-server/pkg/poker_engine.js') as WasmEngineModule;

function createGame(configOverrides: Record<string, unknown> = {}) {
    const game = new wasmEngine.GameAPI();
    const config = {
        players: [
            { type: 'human', id: 0 },
            { type: 'bot', id: 1, aiType: 'Safe' },
            { type: 'bot', id: 2, aiType: 'Smart' },
        ],
        rngSeed: 12345,
        blindSize: 20,
        minRaise: 10,
        startingChips: 1000,
        specialCardLimit: 5,
        deckType: 'standard',
        maxPlayers: 4,
        roundLimit: 10,
        maxBetMultiplier: 15,
        ...configOverrides,
    };
    const err = game.update_config(JSON.stringify(config));
    expect(err).toBe('');
    return game;
}

function parseJson<T>(raw: string): T {
    return JSON.parse(raw) as T;
}

function getStateFor(game: InstanceType<WasmGameAPI>, viewerId: number): GameStateData {
    return parseJson<MoveResult>(game.get_game_state(viewerId)).gameState;
}

describe('WASM engine-contract replay', () => {
    let catalog: SpecialCardMetadata[] = [];

    beforeAll(() => {
        catalog = parseJson<SpecialCardMetadata[]>(wasmEngine.get_special_card_catalog());
        setSpecialCardCatalog(catalog);
    });

    it('loads the engine special card catalog and resolves metadata for every entry', () => {
        expect(catalog.length).toBeGreaterThan(20);
        for (const entry of catalog) {
            const info = buildSpecialCardInfo(entry.id);
            expect(info.label).toBe(entry.label);
            expect(info.description).toBe(entry.description);
            expect(info.advancedDescription).toBe(entry.advancedDescription);
            expect(info.tags).toEqual(entry.tags);
            expect(info.target).toBe(entry.target);
            expect(info.rarity).toBe(entry.rarity);

            for (const text of [entry.description, entry.advancedDescription ?? '']) {
                for (const seg of parseDescriptionSegments(text)) {
                    if (seg.kind === 'kw') {
                        expect(seg.id in GLOSSARY_TERMS, `unknown glossary id '${seg.id}' in ${entry.id}`).toBe(true);
                    } else if (seg.kind === 'card') {
                        expect(
                            Boolean(getSpecialCardMetadata(seg.id)),
                            `unknown card ref '${seg.id}' in ${entry.id}`,
                        ).toBe(true);
                    }
                }
            }
        }

        const anteUp = catalog.find(c => c.id === 'ante_up');
        expect(extractReferencedCardIds(anteUp?.description ?? '')).toEqual(['chip_boost']);
        expect(extractReferencedCardIds(anteUp?.advancedDescription ?? '')).toEqual(['chip_boost']);
        const blackjack = catalog.find(c => c.id === 'blackjack');
        expect(extractReferencedCardIds(blackjack?.description ?? '')).toEqual(['draw_card_self']);
        expect(extractReferencedCardIds(blackjack?.advancedDescription ?? '')).toEqual(['draw_card_self']);

        for (const [id, expectedTag] of [
            ['blackjack', 'Preflop Only'],
            ['draft_star', 'Preflop Only'],
            ['special_spread', 'Draft Only'],
            ['special', 'Secret'],
            ['discard', 'Secret'],
            ['draw', 'Secret'],
        ] as const) {
            expect(catalog.find(c => c.id === id)?.tags).toEqual([expectedTag]);
        }
        expect(catalog.find(c => c.id === 'chip_boost')?.tags).toBeUndefined();

        for (const id of ['five_leaf_clover', 'photocopier', 'ante_up', 'income_boost']) {
            const entry = catalog.find(c => c.id === id);
            expect(entry?.advancedDescription?.trim().length ?? 0).toBeGreaterThan(0);
        }
        const removeEntry = catalog.find(c => c.id === 'remove_card_community');
        expect(removeEntry?.advancedDescription).toBeUndefined();
    });

    it('replays a real hand start without pre-folding dealt players and recovers blind amounts', () => {
        const game = createGame({
            players: [
                { type: 'human', id: 0 },
                { type: 'human', id: 1 },
            ],
        });

        const initRes = parseJson<MoveResult>(game.initialise());
        const preroundClass = classifyGameUpdate(null, initRes.gameState, initRes.events);
        expect(preroundClass.shouldApplyImmediately).toBe(true);

        const startRes = parseJson<MoveResult>(game.start());
        const startClass = classifyGameUpdate(initRes.gameState, startRes.gameState, startRes.events);
        expect(startClass.startedNewHand).toBe(true);
        expect(startClass.enteredPreflop).toBe(true);
        expect(computeDisplayedHands(startRes.gameState)).toBe(1);

        const cleared = buildClearedNewHandState({
            currentState: initRes.gameState,
            previousState: initRes.gameState,
            nextState: startRes.gameState,
            isNewGame: startClass.isNewGame,
            remainingEvents: startClass.remainingEvents,
            allBatchEvents: startRes.events,
            deckCardsDealtInBatch: startClass.deckCardsDealtInBatch,
            config: { startingChips: 1000, specialCardLimit: 5 },
        });
        expect(cleared.players.every(p => !p.folded)).toBe(true);
        expect(cleared.deckCards).toBe(startRes.gameState.deckCards + startClass.deckCardsDealtInBatch);

        const blinds = computeBlindAmounts(startRes.gameState, startClass.remainingEvents);
        const blindSum = Array.from(blinds.values()).reduce((sum, amt) => sum + amt, 0);
        expect(blindSum).toBe(30); // SB 10 + BB 20 (blindSize = 20)
    });

    it('replays street progression, point-in-time community cards, and showdown preFlip/finalReveal states', () => {
        const game = createGame({
            players: [
                { type: 'human', id: 0 },
                { type: 'human', id: 1 },
            ],
        });
        parseJson<MoveResult>(game.initialise());
        const startRes = parseJson<MoveResult>(game.start());
        let currentState = getStateFor(game, 0);

        // Preflop -> Flop
        const firstActor = game.get_current_turn_player();
        parseJson<MoveResult>(game.player_move(firstActor, JSON.stringify({ type: 'call' })));
        const secondActor = game.get_current_turn_player();
        const toFlop = parseJson<MoveResult>(game.player_move(secondActor, JSON.stringify({ type: 'call' })));

        const flopDeals = toFlop.events.filter(ev => ev.action.type === 'dealCommunity');
        expect(flopDeals).toHaveLength(1);
        const flopAction = flopDeals[0].action;
        expect(flopAction.type).toBe('dealCommunity');
        if (flopAction.type === 'dealCommunity') {
            expect(flopAction.street).toBe('flop');
            expect(flopAction.cards).toHaveLength(3);
            expect(flopAction.cards?.every(c => c.visibility === 'visible')).toBe(true);
        }

        const sweptState = applyStreetAdvance(
            {
                ...currentState,
                roundBetSum: 80,
                pots: [],
            },
            'flop',
        );
        expect(sweptState.roundName).toBe('flop');
        expect(sweptState.pots).toEqual([80]);

        // Advance through flop, turn, river to showdown by checking down
        while (['flop', 'turn', 'river'].includes(game.get_round())) {
            const turnId = game.get_current_turn_player();
            const res = parseJson<MoveResult>(game.player_move(turnId, JSON.stringify({ type: 'call' })));
            currentState = res.gameState;
            if (game.get_round() === 'showdown' || game.get_round() === 'winnerdraft') {
                const viewer0Before = getStateFor(game, 0);
                // Simulate pre-payout table state where opponent still has hidden cards and pot chips not yet awarded
                const prePayoutState: GameStateData = {
                    ...viewer0Before,
                    overallSum: 80,
                    pots: [80],
                    players: viewer0Before.players.map(p =>
                        p.id === 1
                            ? { ...p, chips: 960, holeCards: [{ visibility: 'hidden' }, { visibility: 'hidden' }] }
                            : { ...p, chips: 960 }
                    ),
                };
                const preFlip = buildShowdownPreFlipState(prePayoutState, res.gameState);
                expect(preFlip.overallSum).toBe(80);
                expect(preFlip.players.find(p => p.id === 1)?.holeCards.every(c => c?.visibility === 'hidden')).toBe(true);

                const finalReveal = buildShowdownFinalRevealState(prePayoutState, res.gameState);
                expect(finalReveal.overallSum).toBe(80);
                expect(finalReveal.players.find(p => p.id === 1)?.holeCards.every(c => c?.visibility === 'visible')).toBe(true);
                break;
            }
        }
    });

    it('replays debug joker community replacement and withdraw_bet refund against real WASM events', () => {
        const game = createGame({
            players: [
                { type: 'human', id: 0 },
                { type: 'human', id: 1 },
            ],
        });
        parseJson<MoveResult>(game.initialise());
        parseJson<MoveResult>(game.start());

        // Advance to flop so community cards exist
        const a1 = game.get_current_turn_player();
        parseJson<MoveResult>(game.player_move(a1, JSON.stringify({ type: 'call' })));
        const a2 = game.get_current_turn_player();
        const flopRes = parseJson<MoveResult>(game.player_move(a2, JSON.stringify({ type: 'call' })));
        expect(game.get_round()).toBe('flop');

        // Give joker + withdraw_bet + chip_boost via debug_command and verify dynamic advancedDescription
        const flopActor = game.get_current_turn_player();
        const giveChipBoost = JSON.parse(game.debug_command(flopActor, `/give_special ${flopActor} chip_boost`)) as { ok: boolean };
        expect(giveChipBoost.ok).toBe(true);
        const stateWithChipBoost = getStateFor(game, flopActor);
        const chipBoostCard = stateWithChipBoost.players
            .find(p => p.id === flopActor)
            ?.specialCards.find(c => c?.visibility === 'visible' && c.value === 'chip_boost');
        expect(chipBoostCard?.visibility).toBe('visible');
        if (chipBoostCard?.visibility === 'visible') {
            expect(chipBoostCard.advancedDescription).toContain('effective_blind');
        }
        const giveJoker = JSON.parse(game.debug_command(flopActor, `/give_special ${flopActor} joker`)) as { ok: boolean };
        expect(giveJoker.ok).toBe(true);
        const jokerRes = parseJson<MoveResult>(
            game.player_move(flopActor, JSON.stringify({ type: 'playSpecial', card: 'joker', cardIndex: 0 }))
        );
        const replaceEvent = jokerRes.events.find(ev => ev.action.type === 'replaceCommunity');
        expect(replaceEvent).toBeDefined();
        if (replaceEvent?.action.type === 'replaceCommunity') {
            expect(replaceEvent.action.index).toBe(0);
            expect(replaceEvent.action.card?.visibility).toBe('visible');
            if (replaceEvent.action.card?.visibility === 'visible') {
                expect(replaceEvent.action.card.value.startsWith('*')).toBe(true);
            }
        }

        // Now raise on flop and use withdraw_bet on a subsequent action
        parseJson<MoveResult>(game.player_move(flopActor, JSON.stringify({ type: 'raise', amount: 40 })));
        const responder = game.get_current_turn_player();
        const stateAfterRaise = getStateFor(game, responder);
        const raiseTurnRes = parseJson<MoveResult>(
            game.player_move(responder, JSON.stringify({ type: 'raise', amount: 40 }))
        );
        expect(flopRes.gameState.communityCards.length).toBe(3);

        const giveWithdraw = JSON.parse(game.debug_command(flopActor, `/give_special ${flopActor} withdraw_bet`)) as { ok: boolean };
        expect(giveWithdraw.ok).toBe(true);
        const prevViewerState = getStateFor(game, flopActor);
        const actorBefore = prevViewerState.players.find(p => p.id === flopActor)!;
        const withdrawRes = parseJson<MoveResult>(
            game.player_move(flopActor, JSON.stringify({ type: 'playSpecial', card: 'withdraw_bet' }))
        );
        const refunded = applyWithdrawBetRefund(prevViewerState, flopActor, actorBefore.totalBet);
        const actorAfterClient = refunded.players.find(p => p.id === flopActor)!;
        const actorAfterEngine = withdrawRes.gameState.players.find(p => p.id === flopActor)!;
        expect(actorAfterClient.chips).toBe(actorAfterEngine.chips);
        expect(stateAfterRaise.roundName).toBe('flop');
        expect(raiseTurnRes.events.length).toBeGreaterThan(0);
    });

    it('replays roundLimit gameover into endless continuation without resetting as a new game', () => {
        const game = createGame({
            players: [
                { type: 'human', id: 0 },
                { type: 'human', id: 1 },
            ],
            roundLimit: 1,
        });
        parseJson<MoveResult>(game.initialise());
        parseJson<MoveResult>(game.start());

        const actor = game.get_current_turn_player();
        const foldRes = parseJson<MoveResult>(game.player_move(actor, JSON.stringify({ type: 'fold' })));
        if (game.get_round() === 'winnerdraft') {
            parseJson<MoveResult>(game.skip_winner_draft(foldRes.gameState.winnerDraftPendingPlayers?.[0] ?? 0));
        }
        parseJson<MoveResult>(game.start());

        const gameOverState = getStateFor(game, 0);
        expect(gameOverState.roundName).toBe('gameover');
        expect(gameOverState.canContinueEndless).toBe(true);

        const endlessRes = parseJson<MoveResult>(game.continue_endless());
        const endlessClass = classifyGameUpdate(gameOverState, endlessRes.gameState, endlessRes.events);
        expect(endlessRes.gameState.roundName).toBe('preflop');
        expect(endlessRes.gameState.isEndless).toBe(true);
        expect(endlessClass.isNewGame).toBe(false);
        expect(endlessClass.startedNewHand).toBe(true);
        expect(computeDisplayedHands(endlessRes.gameState)).toBe(2);
    });

    it('populates live referencedCardDescriptions for hand cards referencing dynamic cards', () => {
        const game = createGame({
            players: [
                { type: 'human', id: 0 },
                { type: 'human', id: 1 },
            ],
            blindSize: 20,
        });
        parseJson<MoveResult>(game.initialise());
        parseJson<MoveResult>(game.start());

        const actor = game.get_current_turn_player();
        const other = actor === 0 ? 1 : 0;
        expect(getStateFor(game, actor).referencedCardDescriptions).toBeUndefined();

        expect((JSON.parse(game.debug_command(actor, `/give_special ${actor} ante_up`)) as { ok: boolean }).ok).toBe(true);
        const stateWithAnteUp = getStateFor(game, actor);
        const liveChipBoost = stateWithAnteUp.referencedCardDescriptions?.chip_boost;
        expect(liveChipBoost).toContain('+50');
        expect(liveChipBoost).toContain('effective_blind');
        expect(
            buildSpecialCardInfo('chip_boost', undefined, undefined, liveChipBoost).advancedDescription,
        ).toBe(liveChipBoost);
        expect(getStateFor(game, other).referencedCardDescriptions).toBeUndefined();

        // Play ante_up (effective blind 20 -> 30), then chip_boost so card_mimic targets chip_boost at the raised blind
        parseJson<MoveResult>(game.player_move(actor, JSON.stringify({ type: 'playSpecial', card: 'ante_up' })));
        expect((JSON.parse(game.debug_command(actor, `/give_special ${actor} chip_boost`)) as { ok: boolean }).ok).toBe(true);
        parseJson<MoveResult>(game.player_move(actor, JSON.stringify({ type: 'playSpecial', card: 'chip_boost' })));
        expect((JSON.parse(game.debug_command(actor, `/give_special ${actor} card_mimic`)) as { ok: boolean }).ok).toBe(true);

        const stateWithMimic = getStateFor(game, actor);
        const mimicCard = stateWithMimic.players
            .find(p => p.id === actor)
            ?.specialCards.find(c => c?.visibility === 'visible' && c.value === 'card_mimic');
        expect(mimicCard?.visibility).toBe('visible');
        if (mimicCard?.visibility === 'visible') {
            expect(mimicCard.advancedDescription).toContain('{card:chip_boost}');
        }
        expect(stateWithMimic.referencedCardDescriptions?.chip_boost).toContain('+75');
    });
});
