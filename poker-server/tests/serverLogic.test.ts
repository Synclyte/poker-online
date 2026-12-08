import { describe, expect, it } from 'vitest';
import {
    BASE_ANIMATION_BUDGET_MS,
    MAX_TOTAL_ANIMATION_BUDGET_MS,
    PER_EVENT_ANIMATION_BUDGET_MS,
    buildPlayerList,
    checkLocalConsoleAllowed,
    clamp,
    clampValue,
    computeAnimationBudgetMs,
    computeNextRoundVotePayload,
    extractHostname,
    getCompleteConfig,
    isError,
    isValidPlayerActionPayload,
    normalizeEngineConfig,
    sanitizeAndValidatePlayerName,
    viewableEvents,
    type GameConfig,
    type MoveEvent,
    type SessionData,
} from '../serverLogic.js';

describe('serverLogic basic validators and math helpers', () => {
    it('validates player action payloads', () => {
        expect(isValidPlayerActionPayload({ type: 'call' })).toBe(true);
        expect(isValidPlayerActionPayload({ type: 'raise', amount: 50 })).toBe(true);
        expect(isValidPlayerActionPayload(null)).toBe(false);
        expect(isValidPlayerActionPayload([])).toBe(false);
        expect(isValidPlayerActionPayload('call')).toBe(false);
        expect(isValidPlayerActionPayload({ amount: 50 })).toBe(false);
    });

    it('discriminates engine ErrorResponse from MoveResult', () => {
        expect(isError({ responseType: 'warning', message: 'Not your turn' })).toBe(true);
        expect(isError({ events: [], gameState: {} })).toBe(false);
    });

    it('clamps values strictly within CONFIG_BOUNDS', () => {
        expect(clamp(5, 1, 10)).toBe(5);
        expect(clamp(-2, 1, 10)).toBe(1);
        expect(clamp(20, 1, 10)).toBe(10);

        expect(clampValue(1, 'maxPlayers')).toBe(2);
        expect(clampValue(99, 'maxPlayers')).toBe(8);
        expect(clampValue(5, 'turnTimeout')).toBe(10);
        expect(clampValue(200, 'turnTimeout')).toBe(120);
        expect(clampValue(-5, 'blindSize')).toBe(0);
        expect(clampValue(999, 'blindSize')).toBe(200);
        expect(clampValue(0, 'minRaise')).toBe(1);
        expect(clampValue(999, 'minRaise')).toBe(200);
        expect(clampValue(50, 'startingChips')).toBe(100);
        expect(clampValue(20000, 'startingChips')).toBe(10000);
        expect(clampValue(-1, 'specialCardLimit')).toBe(0);
        expect(clampValue(20, 'specialCardLimit')).toBe(10);
        expect(clampValue(0, 'roundLimit')).toBe(1);
        expect(clampValue(500, 'roundLimit')).toBe(100);
        expect(clampValue(1, 'maxBetMultiplier')).toBe(5);
        expect(clampValue(100, 'maxBetMultiplier')).toBe(55);

        expect(clampValue(Number.NaN, 'maxPlayers')).toBeUndefined();
        expect(clampValue('4', 'maxPlayers')).toBeUndefined();
        expect(clampValue(42, 'unknownField')).toBe(42);
    });

    it('computes bounded animation budgets', () => {
        expect(computeAnimationBudgetMs(-5)).toBe(BASE_ANIMATION_BUDGET_MS);
        expect(computeAnimationBudgetMs(0)).toBe(BASE_ANIMATION_BUDGET_MS);
        expect(computeAnimationBudgetMs(4)).toBe(
            BASE_ANIMATION_BUDGET_MS + 4 * PER_EVENT_ANIMATION_BUDGET_MS
        );
        expect(computeAnimationBudgetMs(100)).toBe(MAX_TOTAL_ANIMATION_BUDGET_MS);
    });
});

describe('serverLogic config, names, player list, and event privacy', () => {
    it('sanitizes and validates player names cleanly', () => {
        expect(sanitizeAndValidatePlayerName('   Alice   B  ')).toBe('Alice B');
        expect(sanitizeAndValidatePlayerName('Bob')).toBe('Bob');
        expect(sanitizeAndValidatePlayerName('ab')).toBeNull();
        expect(sanitizeAndValidatePlayerName('a'.repeat(13))).toBeNull();
        expect(sanitizeAndValidatePlayerName('bad\x01name')).toBeNull();
        expect(sanitizeAndValidatePlayerName('bad\x7fname')).toBeNull();
        expect(sanitizeAndValidatePlayerName('hi😎')).toBeNull();
        expect(sanitizeAndValidatePlayerName(42)).toBeNull();
    });

    it('parses complete configs while preserving explicit zeros and rejecting invalid JSON', () => {
        const defaultCfg = getCompleteConfig({});
        expect(defaultCfg).toEqual({
            maxPlayers: 4,
            blindSize: 20,
            minRaise: 10,
            startingChips: 1000,
            specialCardLimit: 5,
            deckType: 'standard',
            turnTimeout: 40,
            isPrivate: false,
            roundLimit: 30,
            maxBetMultiplier: 15,
        });

        const zeroCfg = getCompleteConfig(
            JSON.stringify({
                blindSize: 0,
                specialCardLimit: 0,
                maxBetMultiplier: 0,
                isPrivate: true,
                deckType: 'double',
            })
        );
        expect(zeroCfg?.blindSize).toBe(0);
        expect(zeroCfg?.specialCardLimit).toBe(0);
        expect(zeroCfg?.maxBetMultiplier).toBe(0);
        expect(zeroCfg?.isPrivate).toBe(true);
        expect(zeroCfg?.deckType).toBe('double');

        expect(getCompleteConfig('{not-json')).toBeUndefined();
        expect(getCompleteConfig('null')).toBeUndefined();
    });

    it('normalizes engine configs including uncapped maxBetMultiplier >= 55', () => {
        const baseConfig: GameConfig = {
            maxPlayers: 4,
            blindSize: 500,
            minRaise: 0,
            startingChips: 50,
            specialCardLimit: 5,
            deckType: 'standard',
            turnTimeout: 30,
            isPrivate: false,
            roundLimit: 20,
            maxBetMultiplier: 55,
        };
        const players = buildPlayerList([
            { id: 0, name: 'Host', isHost: true, isBot: false },
            { id: 1, name: 'Bot', isHost: false, isBot: true, botType: 'Risky' },
        ]);
        expect(players).toEqual([
            { type: 'human', id: 0 },
            { type: 'bot', id: 1, aiType: 'Risky' },
        ]);

        const engineCfg = normalizeEngineConfig(baseConfig, players, 999);
        expect(engineCfg.blindSize).toBe(200);
        expect(engineCfg.minRaise).toBe(1);
        expect(engineCfg.startingChips).toBe(100);
        expect(engineCfg.maxBetMultiplier).toBe(0);
        expect(engineCfg.rngSeed).toBe(999);
    });

    it('filters private MoveEvents strictly by viewerId', () => {
        const events: MoveEvent[] = [
            { actorId: null, private: false, action: { type: 'dealCommunity' } },
            { actorId: 0, private: true, action: { type: 'dealHole' } },
            { actorId: 1, private: true, action: { type: 'dealHole' } },
            { actorId: null, private: true, action: { type: 'secretSystem' } },
        ];
        expect(viewableEvents(0, events).map(e => e.actorId)).toEqual([null, 0]);
        expect(viewableEvents(1, events).map(e => e.actorId)).toEqual([null, 1]);
    });
});

describe('serverLogic local console security and vote reconciliation', () => {
    it('extracts hostnames including IPv6 bracketed hosts and ports', () => {
        expect(extractHostname('localhost:3000')).toBe('localhost');
        expect(extractHostname('127.0.0.1:8080')).toBe('127.0.0.1');
        expect(extractHostname('[::1]:3000')).toBe('[::1]');
        expect(extractHostname('POKER.SYNCLYTE.ONLINE:443')).toBe('poker.synclyte.online');
    });

    it('enforces local-only console access strictly across env, proxy headers, remote IP, host, and origin', () => {
        const valid = {
            nodeEnv: 'development',
            headers: { host: 'localhost:3000', origin: 'http://localhost:5173' },
            remoteAddress: '::ffff:127.0.0.1',
        };
        expect(checkLocalConsoleAllowed(valid)).toBe(true);

        expect(checkLocalConsoleAllowed({ ...valid, nodeEnv: 'production' })).toBe(false);
        expect(checkLocalConsoleAllowed({ ...valid, remoteAddress: '192.168.1.50' })).toBe(false);
        expect(checkLocalConsoleAllowed({
            ...valid,
            headers: { host: 'poker.synclyte.online' },
        })).toBe(false);
        expect(checkLocalConsoleAllowed({
            ...valid,
            headers: { host: 'localhost:3000', origin: 'https://evil.example' },
        })).toBe(false);
        expect(checkLocalConsoleAllowed({
            ...valid,
            headers: { host: 'localhost:3000', origin: 'not a valid url' },
        })).toBe(false);

        for (const proxyHeader of [
            'x-forwarded-for',
            'x-forwarded-host',
            'x-forwarded-proto',
            'x-real-ip',
            'cf-connecting-ip',
        ]) {
            expect(checkLocalConsoleAllowed({
                ...valid,
                headers: { ...valid.headers, [proxyHeader]: '1.2.3.4' },
            })).toBe(false);
        }
    });

    it('prunes stale votes and computes majority threshold accurately', () => {
        const sessionMap = new Map<string, SessionData>([
            ['tok0', { roomId: 'abc', playerId: 0, socketId: 's0' }],
            ['tok1', { roomId: 'abc', playerId: 1, socketId: 's1' }],
            ['tok2', { roomId: 'abc', playerId: 2, socketId: 's2' }],
        ]);
        const room = {
            sessionTokens: ['tok0', 'tok1', 'tok2'],
            players: [
                { id: 0, name: 'P0', isHost: true, isBot: false },
                { id: 1, name: 'P1', isHost: false, isBot: false },
                { id: 2, name: 'P2', isHost: false, isBot: false },
                { id: 3, name: 'Bot', isHost: false, isBot: true },
            ],
            nextRoundVotes: new Set([1, 3, 99]),
        };

        const payload = computeNextRoundVotePayload(room, sessionMap);
        expect(payload).toEqual({
            votedPlayerIds: [1],
            required: 2,
            totalHumans: 3,
        });
        expect(room.nextRoundVotes.has(3)).toBe(false);
        expect(room.nextRoundVotes.has(99)).toBe(false);
    });
});
