import { afterEach, describe, expect, it } from 'vitest';
import { io as createClient, type Socket as ClientSocket } from 'socket.io-client';
import type { GameConfig, MoveResult } from '../serverLogic.js';
import { createPokerServer, type CreatePokerServerOptions } from '../server.js';

interface JoinedClient {
    socket: ClientSocket;
    roomId: string;
    sessionToken: string;
    playerId?: number;
}

describe('poker-server Socket.IO + WASM integration', () => {
    const activeClients: ClientSocket[] = [];
    let activeServer: ReturnType<typeof createPokerServer> | null = null;

    afterEach(async () => {
        for (const client of activeClients.splice(0)) {
            client.removeAllListeners();
            client.disconnect();
        }
        if (activeServer) {
            await activeServer.close();
            activeServer = null;
        }
    });

    async function bootServer(options: CreatePokerServerOptions = {}) {
        const server = createPokerServer({
            rngSeed: () => 42,
            quiet: true,
            ...options,
        });
        activeServer = server;
        await new Promise<void>((resolve) => {
            server.httpServer.listen(0, '127.0.0.1', () => resolve());
        });
        const addr = server.httpServer.address();
        if (!addr || typeof addr === 'string') {
            throw new Error('Expected ephemeral TCP port address');
        }
        return { server, baseUrl: `http://127.0.0.1:${addr.port}` };
    }

    function waitForEvent<T = unknown>(
        socket: ClientSocket,
        eventName: string,
        predicate?: (payload: T) => boolean,
        timeoutMs = 3000,
    ): Promise<T> {
        return new Promise<T>((resolve, reject) => {
            const timer = setTimeout(() => {
                socket.off(eventName, handler);
                reject(new Error(`Timed out waiting for socket event "${eventName}"`));
            }, timeoutMs);

            const handler = (payload: T) => {
                if (!predicate || predicate(payload)) {
                    clearTimeout(timer);
                    socket.off(eventName, handler);
                    resolve(payload);
                }
            };
            socket.on(eventName, handler);
        });
    }

    async function connectClient(
        baseUrl: string,
        extraHeaders?: Record<string, string>,
    ): Promise<ClientSocket> {
        const client = createClient(baseUrl, {
            transports: ['websocket'],
            reconnection: false,
            forceNew: true,
            ...(extraHeaders ? { extraHeaders } : {}),
        });
        activeClients.push(client);
        await waitForEvent(client, 'connect');
        return client;
    }

    async function createHostedRoom(
        baseUrl: string,
        configOverrides: Partial<GameConfig> & { playerName?: string } = {},
    ): Promise<JoinedClient> {
        const socket = await connectClient(baseUrl);
        const createdPromise = waitForEvent<{ roomId: string; sessionToken: string }>(socket, 'gameCreated');
        socket.emit('createGame', JSON.stringify(configOverrides));
        const { roomId, sessionToken } = await createdPromise;
        return { socket, roomId, sessionToken, playerId: 0 };
    }

    function waitForAnyErrorOrWarning(
        socket: ClientSocket,
        timeoutMs = 3000,
    ): Promise<{ type: 'error' | 'warning'; message: string }> {
        return new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                socket.off('error', onError);
                socket.off('warning', onWarning);
                reject(new Error('Timed out waiting for error or warning'));
            }, timeoutMs);
            const onError = (message: string) => {
                clearTimeout(timer);
                socket.off('warning', onWarning);
                resolve({ type: 'error', message });
            };
            const onWarning = (message: string) => {
                clearTimeout(timer);
                socket.off('error', onError);
                resolve({ type: 'warning', message });
            };
            socket.once('error', onError);
            socket.once('warning', onWarning);
        });
    }

    function waitUntil(predicate: () => boolean, timeoutMs = 1500): Promise<void> {
        if (predicate()) return Promise.resolve();
        return new Promise<void>((resolve, reject) => {
            const deadline = Date.now() + timeoutMs;
            const interval = setInterval(() => {
                if (predicate()) {
                    clearInterval(interval);
                    resolve();
                } else if (Date.now() >= deadline) {
                    clearInterval(interval);
                    reject(new Error('Timed out waiting for condition'));
                }
            }, 10);
        });
    }

    async function joinRoom(
        baseUrl: string,
        roomId: string,
        playerName?: string,
    ): Promise<JoinedClient> {
        const socket = await connectClient(baseUrl);
        const joinedPromise = waitForEvent<{ roomId: string; sessionToken: string }>(socket, 'joinSuccess');
        socket.emit('joinGame', playerName ? { roomId, playerName } : { roomId });
        const result = await joinedPromise;
        return { socket, roomId: result.roomId, sessionToken: result.sessionToken };
    }

    async function reachWinnerDraft(baseUrl: string, roundLimit = 2) {
        const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, roundLimit, blindSize: 20 });
        const p1 = await joinRoom(baseUrl, p0.roomId, 'DraftGuest');

        p0.socket.emit('initialiseGame');
        await waitForEvent(p0.socket, 'gameStart');
        const startUpdate = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        p0.socket.emit('startGame');
        const startState = await startUpdate;

        const turnId = startState.gameState.players.find(p => p.isTurn)?.id ?? 0;
        const turnClient = turnId === 0 ? p0 : p1;
        const otherClient = turnId === 0 ? p1 : p0;

        const cmdOk = waitForEvent<{ isError?: boolean }>(
            turnClient.socket,
            'chatMessage',
            m => !m.isError,
        );
        turnClient.socket.emit('consoleCommand', `/give_special ${turnId} draft_star`);
        await cmdOk;

        const afterSpecial = waitForEvent(turnClient.socket, 'gameUpdate');
        turnClient.socket.emit('playerMove', { type: 'playSpecial', card: 'draft_star' });
        await afterSpecial;

        const afterRaise = waitForEvent(otherClient.socket, 'gameUpdate');
        turnClient.socket.emit('playerMove', { type: 'raise', amount: 200 });
        await afterRaise;

        const draftStartedPromise = waitForEvent<{ duration: number; remainingMs: number; deadline: number }>(
            p0.socket,
            'draftTimerStarted',
        );
        const draftPromise = waitForEvent<{ gameState: { roundName: string; winnerDraftPendingPlayers?: number[] } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'winnerdraft',
        );
        otherClient.socket.emit('playerMove', { type: 'fold' });
        const draftState = await draftPromise;

        const draftOwnerId = draftState.gameState.winnerDraftPendingPlayers?.[0] ?? turnId;
        const draftClient = draftOwnerId === 0 ? p0 : p1;
        const nonDraftClient = draftOwnerId === 0 ? p1 : p0;
        return { p0, p1, turnId, draftOwnerId, draftClient, nonDraftClient, draftStartedPromise };
    }

    it('emits non-empty specialCardCatalog on connect and on explicit request', async () => {
        const { baseUrl } = await bootServer();
        const client = createClient(baseUrl, {
            transports: ['websocket'],
            reconnection: false,
            forceNew: true,
        });
        activeClients.push(client);

        const initialCatalog = await waitForEvent<unknown[]>(client, 'specialCardCatalog');
        expect(Array.isArray(initialCatalog)).toBe(true);
        expect(initialCatalog.length).toBeGreaterThan(20);

        const requestedCatalogPromise = waitForEvent<unknown[]>(client, 'specialCardCatalog');
        client.emit('getSpecialCardCatalog');
        const requestedCatalog = await requestedCatalogPromise;
        expect(requestedCatalog.length).toBe(initialCatalog.length);
    });

    it('creates public/private rooms, lists public lobbies accurately, and rejects malformed configs', async () => {
        const { baseUrl } = await bootServer();

        const badClient = await connectClient(baseUrl);
        const badErrPromise = waitForEvent<string>(badClient, 'error');
        badClient.emit('createGame', '{broken-json');
        expect(await badErrPromise).toContain('could not parse config');

        const pubHost = await createHostedRoom(baseUrl, { isPrivate: false, playerName: 'HostPub' });
        const privHost = await createHostedRoom(baseUrl, { isPrivate: true, playerName: 'HostPriv' });

        const observer = await connectClient(baseUrl);
        const lobbiesPromise = waitForEvent<Array<{ roomId: string }>>(observer, 'publicLobbies');
        observer.emit('getPublicLobbies');
        const lobbies = await lobbiesPromise;

        expect(privHost.roomId).not.toBe(pubHost.roomId);
        expect(pubHost.roomId).toMatch(/^[a-z0-9]{3}$/);
        expect(lobbies.some(l => l.roomId === pubHost.roomId)).toBe(true);
        expect(lobbies.some(l => l.roomId === privHost.roomId)).toBe(false);
    });

    it('retries room ID generation when createGame encounters an existing roomId', async () => {
        const sequence = ['dup', 'dup', 'nxt'];
        let seqIndex = 0;
        const { baseUrl } = await bootServer({
            generateRoomId: () => sequence[seqIndex++] ?? 'fallback',
        });

        const pubHost = await createHostedRoom(baseUrl, { isPrivate: false, playerName: 'FirstHost' });
        const privHost = await createHostedRoom(baseUrl, { isPrivate: true, playerName: 'SecondHost' });

        expect(pubHost.roomId).toBe('dup');
        expect(privHost.roomId).toBe('nxt');

        const observer = await connectClient(baseUrl);
        const lobbiesPromise = waitForEvent<Array<{ roomId: string }>>(observer, 'publicLobbies');
        observer.emit('getPublicLobbies');
        const lobbies = await lobbiesPromise;

        expect(lobbies.some(l => l.roomId === 'dup')).toBe(true);
        expect(lobbies.some(l => l.roomId === 'nxt')).toBe(false);
    });

    it('handles joinGame normally and rejects joining when full of humans', async () => {
        const { baseUrl } = await bootServer();
        const host = await createHostedRoom(baseUrl, { maxPlayers: 2, playerName: 'Alpha' });
        const guest = await joinRoom(baseUrl, host.roomId, 'Bravo');
        expect(guest.roomId).toBe(host.roomId);

        const third = await connectClient(baseUrl);
        const errPromise = waitForEvent<string>(third, 'error');
        third.emit('joinGame', { roomId: host.roomId, playerName: 'Charlie' });
        expect(await errPromise).toBe('Lobby is full');
    });

    it('replaces exactly one bot on full lobby joinGame without double-joining (Bug 1 regression)', async () => {
        const { server, baseUrl } = await bootServer();

        // Case A: maxPlayers = 2 (Host + 1 Bot)
        const hostA = await createHostedRoom(baseUrl, { maxPlayers: 2, playerName: 'HostA' });
        const botAddedA = waitForEvent<{ players: Array<{ isBot: boolean }> }>(
            hostA.socket,
            'lobbyUpdate',
            payload => payload.players.some(p => p.isBot),
        );
        hostA.socket.emit('addBot', { roomId: hostA.roomId, botType: 'Safe' });
        await botAddedA;

        const joinerA = await connectClient(baseUrl);
        let joinSuccessCountA = 0;
        joinerA.on('joinSuccess', () => {
            joinSuccessCountA += 1;
        });

        const lobbyUpdatedA = waitForEvent<{ players: Array<{ id: number; name: string; isBot: boolean }> }>(
            joinerA,
            'lobbyUpdate',
        );
        joinerA.emit('joinGame', { roomId: hostA.roomId, playerName: 'Alice' });
        const lobbyA = await lobbyUpdatedA;
        // Synchronize via getGameConfig roundtrip to ensure all synchronous emissions from joinGame have flushed
        const cfgPromiseA = waitForEvent<GameConfig>(joinerA, 'gameConfig');
        joinerA.emit('getGameConfig');
        await cfgPromiseA;

        expect(joinSuccessCountA).toBe(1);
        expect(lobbyA.players.map(p => ({ name: p.name, isBot: p.isBot }))).toEqual([
            { name: 'HostA', isBot: false },
            { name: 'Alice', isBot: false },
        ]);
        const roomA = server.getState().roomMap.get(hostA.roomId)!;
        expect(roomA.activeConnections).toBe(2);
        expect(roomA.sessionTokens).toHaveLength(2);

        // Case B: maxPlayers = 3 (Host + 2 Bots) -> replacing only 1 bot keeps the remaining bot
        const hostB = await createHostedRoom(baseUrl, { maxPlayers: 3, playerName: 'HostB' });
        for (const botType of ['Safe', 'Risky'] as const) {
            const updated = waitForEvent<{ players: Array<{ isBot: boolean }> }>(
                hostB.socket,
                'lobbyUpdate',
                payload => payload.players.filter(p => p.isBot).length === (botType === 'Safe' ? 1 : 2),
            );
            hostB.socket.emit('addBot', { roomId: hostB.roomId, botType });
            await updated;
        }

        const joinerB = await connectClient(baseUrl);
        let joinSuccessCountB = 0;
        joinerB.on('joinSuccess', () => {
            joinSuccessCountB += 1;
        });
        const lobbyUpdatedB = waitForEvent<{ players: Array<{ name: string; isBot: boolean }> }>(
            joinerB,
            'lobbyUpdate',
        );
        joinerB.emit('joinGame', { roomId: hostB.roomId, playerName: 'BobJoin' });
        const lobbyB = await lobbyUpdatedB;
        const cfgPromiseB = waitForEvent<GameConfig>(joinerB, 'gameConfig');
        joinerB.emit('getGameConfig');
        await cfgPromiseB;

        expect(joinSuccessCountB).toBe(1);
        expect(lobbyB.players).toHaveLength(3);
        expect(lobbyB.players.filter(p => p.isBot)).toHaveLength(1);
        expect(lobbyB.players.some(p => p.name === 'BobJoin' && !p.isBot)).toBe(true);
        const roomB = server.getState().roomMap.get(hostB.roomId)!;
        expect(roomB.activeConnections).toBe(2);
        expect(roomB.sessionTokens).toHaveLength(2);
    });

    it('enforces host-only guards and handles kick, promote, name validation, config clamping, and leave', async () => {
        const { server, baseUrl } = await bootServer();
        const host = await createHostedRoom(baseUrl, { maxPlayers: 4, playerName: 'Host0' });
        const guest1 = await joinRoom(baseUrl, host.roomId, 'GuestOne');
        const guest2 = await joinRoom(baseUrl, host.roomId, 'GuestTwo');

        // Non-host host-only actions rejected with warning
        const warnPromise = waitForEvent<string>(guest1.socket, 'warning');
        guest1.socket.emit('addBot', { roomId: host.roomId, botType: 'Safe' });
        expect(await warnPromise).toContain('non-host');

        // Config clamping
        const clampedUpdate = waitForEvent<{ config: GameConfig }>(host.socket, 'lobbyUpdate');
        host.socket.emit('updateConfig', {
            roomId: host.roomId,
            config: JSON.stringify({ maxPlayers: 99, blindSize: 500, roundLimit: 1 }),
        });
        const { config } = await clampedUpdate;
        expect(config.maxPlayers).toBe(8);
        expect(config.blindSize).toBe(200);
        expect(config.roundLimit).toBe(1);

        // Name validation
        const badNameErr = waitForEvent<string>(guest1.socket, 'error');
        guest1.socket.emit('updatePlayerName', 'x');
        expect(await badNameErr).toContain('3-12');

        // Kick guest2
        const kickedPromise = waitForEvent(guest2.socket, 'kicked');
        host.socket.emit('kickPlayer', { roomId: host.roomId, playerId: '2' });
        await kickedPromise;

        // Promote guest1, then host leaves -> guest1 remains host; add second player & promote/leave check
        const promotedPromise = waitForEvent<{ playerId: number }>(guest1.socket, 'hostPromote');
        host.socket.emit('promoteHost', { roomId: host.roomId, playerId: '1' });
        expect((await promotedPromise).playerId).toBe(1);

        const guest3 = await joinRoom(baseUrl, host.roomId, 'GuestThree');
        const newHostPromoted = waitForEvent<{ playerId: number }>(guest3.socket, 'hostPromote');
        guest1.socket.emit('leaveGame');
        const reassigned = await newHostPromoted;
        expect([0, 3]).toContain(reassigned.playerId);
        expect(server.getState().roomMap.get(host.roomId)?.players.some(p => p.id === 1)).toBe(false);
    });

    it('runs a real game hand with per-viewer private state filtering and move validation', async () => {
        const { baseUrl } = await bootServer();
        const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, blindSize: 20, startingChips: 1000 });
        const p1 = await joinRoom(baseUrl, p0.roomId, 'PlayerOne');

        p0.socket.emit('initialiseGame');
        await waitForEvent(p0.socket, 'gameStart');

        const update0Promise = waitForEvent<MoveResult & { gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean; holeCards: Array<{ visibility: string }> }> } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        const update1Promise = waitForEvent<MoveResult & { gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean; holeCards: Array<{ visibility: string }> }> } }>(
            p1.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        p0.socket.emit('startGame');
        const [u0, u1] = await Promise.all([update0Promise, update1Promise]);

        // Viewer 0 sees own cards visible & viewer 1 hidden; reverse for viewer 1
        expect(u0.gameState.players.find(p => p.id === 0)?.holeCards.every(c => c.visibility === 'visible')).toBe(true);
        expect(u0.gameState.players.find(p => p.id === 1)?.holeCards.every(c => c.visibility === 'hidden')).toBe(true);
        expect(u1.gameState.players.find(p => p.id === 1)?.holeCards.every(c => c.visibility === 'visible')).toBe(true);
        expect(u1.gameState.players.find(p => p.id === 0)?.holeCards.every(c => c.visibility === 'hidden')).toBe(true);

        // Private dealHole events are filtered to each actor
        expect(u0.events.some(ev => ev.private && ev.actorId === 1)).toBe(false);
        expect(u1.events.some(ev => ev.private && ev.actorId === 0)).toBe(false);

        // Invalid payload rejected
        const invalidErr = waitForEvent<string>(p0.socket, 'error');
        p0.socket.emit('playerMove', 'not-an-object');
        expect(await invalidErr).toBe('Invalid move');

        const turnId = u0.gameState.players.find(p => p.isTurn)?.id;
        expect(turnId).toBeDefined();
        const turnClient = turnId === 0 ? p0 : p1;
        const offTurnClient = turnId === 0 ? p1 : p0;

        // Out-of-turn move rejected
        const offTurnErr = waitForEvent<string>(offTurnClient.socket, 'error');
        offTurnClient.socket.emit('playerMove', { type: 'fold' });
        expect(await offTurnErr).toBeTruthy();

        // Folding ends the hand into showdown or winnerdraft
        const endUpdate = waitForEvent<{ gameState: { roundName: string } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'showdown' || data.gameState.roundName === 'winnerdraft',
        );
        turnClient.socket.emit('playerMove', { type: 'fold' });
        const endState = await endUpdate;
        expect(['showdown', 'winnerdraft']).toContain(endState.gameState.roundName);
    });

    it('reconciles voteNextRound majority (toggle on/off, auto-start on majority)', async () => {
        const { baseUrl } = await bootServer();
        const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, roundLimit: 10 });
        const p1 = await joinRoom(baseUrl, p0.roomId, 'VoterOne');

        p0.socket.emit('initialiseGame');
        await waitForEvent(p0.socket, 'gameStart');
        const preflopPromise = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        p0.socket.emit('startGame');
        const preflop = await preflopPromise;

        const turnId = preflop.gameState.players.find(p => p.isTurn)?.id;
        const endPromise = waitForEvent<{ gameState: { roundName: string } }>(
            p0.socket,
            'gameUpdate',
            data => ['showdown', 'winnerdraft'].includes(data.gameState.roundName),
        );
        (turnId === 0 ? p0 : p1).socket.emit('playerMove', { type: 'fold' });
        const ended = await endPromise;
        if (ended.gameState.roundName === 'winnerdraft') {
            const showdownPromise = waitForEvent<{ gameState: { roundName: string } }>(
                p0.socket,
                'gameUpdate',
                data => data.gameState.roundName === 'showdown',
            );
            p0.socket.emit('winnerDraftSkip');
            p1.socket.emit('winnerDraftSkip');
            await showdownPromise;
        }

        // Single vote adds voter; voting again removes voter; two votes trigger next hand
        const voteOn = waitForEvent<{ votedPlayerIds: number[]; required: number; totalHumans: number }>(
            p0.socket,
            'nextRoundVoteUpdate',
            payload => payload.votedPlayerIds.length === 1,
        );
        p1.socket.emit('voteNextRound');
        const v1 = await voteOn;
        expect(v1).toEqual({ votedPlayerIds: [1], required: 2, totalHumans: 2 });

        const voteOff = waitForEvent<{ votedPlayerIds: number[] }>(
            p0.socket,
            'nextRoundVoteUpdate',
            payload => payload.votedPlayerIds.length === 0,
        );
        p1.socket.emit('voteNextRound');
        expect((await voteOff).votedPlayerIds).toEqual([]);

        const vReOn = waitForEvent<{ votedPlayerIds: number[] }>(
            p0.socket,
            'nextRoundVoteUpdate',
            payload => payload.votedPlayerIds.length === 1,
        );
        p1.socket.emit('voteNextRound');
        await vReOn;

        const nextHandStarted = waitForEvent(p0.socket, 'gameStarted');
        const nextPreflop = waitForEvent<{ gameState: { roundName: string; gamesPlayed: number } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop' && data.gameState.gamesPlayed === 1,
        );
        p0.socket.emit('voteNextRound');
        await Promise.all([nextHandStarted, nextPreflop]);
    });

    it('handles winnerDraft validation/skip/pick and host-gated gameover continueEndless flow', async () => {
        const { baseUrl } = await bootServer();
        const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, roundLimit: 1, blindSize: 20 });
        const p1 = await joinRoom(baseUrl, p0.roomId, 'Challenger');

        p0.socket.emit('initialiseGame');
        await waitForEvent(p0.socket, 'gameStart');
        const startUpdate = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        p0.socket.emit('startGame');
        const startState = await startUpdate;

        // Give turn player draft_star via consoleCommand to guarantee winnerdraft trigger
        const turnId = startState.gameState.players.find(p => p.isTurn)?.id ?? 0;
        const turnClient = turnId === 0 ? p0 : p1;
        const otherClient = turnId === 0 ? p1 : p0;

        const cmdOk = waitForEvent<{ ok?: boolean; isError?: boolean }>(
            turnClient.socket,
            'chatMessage',
            m => !m.isError,
        );
        turnClient.socket.emit('consoleCommand', `/give_special ${turnId} draft_star`);
        await cmdOk;

        const afterSpecial = waitForEvent(turnClient.socket, 'gameUpdate');
        turnClient.socket.emit('playerMove', { type: 'playSpecial', card: 'draft_star' });
        await afterSpecial;

        // Raise large pot & call to winnerdraft or showdown
        const afterRaise = waitForEvent(otherClient.socket, 'gameUpdate');
        turnClient.socket.emit('playerMove', { type: 'raise', amount: 200 });
        await afterRaise;

        const draftOrShowdown = waitForEvent<{ gameState: { roundName: string; winnerDraftPendingPlayers?: number[] } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'winnerdraft' || data.gameState.roundName === 'showdown',
        );
        otherClient.socket.emit('playerMove', { type: 'fold' });
        const endHand = await draftOrShowdown;
        expect(endHand.gameState.roundName).toBe('winnerdraft');

        const draftOwnerId = endHand.gameState.winnerDraftPendingPlayers?.[0] ?? turnId;
        const draftClient = draftOwnerId === 0 ? p0 : p1;

        const invalidPickErr = waitForEvent<string>(draftClient.socket, 'error');
        draftClient.socket.emit('winnerDraftPick', 1.5);
        expect(await invalidPickErr).toBe('Invalid draft selection');

        const toShowdown = waitForEvent<{ gameState: { roundName: string } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'showdown',
        );
        draftClient.socket.emit('winnerDraftPick', 0);
        await toShowdown;

        const toGameOver = waitForEvent<{ gameState: { roundName: string; canContinueEndless: boolean } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'gameover',
        );
        p0.socket.emit('startGame');
        const gameOver = await toGameOver;
        expect(gameOver.gameState.canContinueEndless).toBe(true);

        // Non-host continueEndless rejected; host succeeds
        const nonHostWarn = waitForEvent<string>(p1.socket, 'warning');
        p1.socket.emit('continueEndless');
        expect(await nonHostWarn).toContain('non-host');

        const endlessUpdate = waitForEvent<{ gameState: { roundName: string; isEndless: boolean; gamesPlayed: number } }>(
            p0.socket,
            'gameUpdate',
            data => data.gameState.roundName === 'preflop',
        );
        p0.socket.emit('continueEndless');
        const endless = await endlessUpdate;
        expect(endless.gameState.isEndless).toBe(true);
        expect(endless.gameState.gamesPlayed).toBe(1);
    });

    it('broadcasts chat history and enforces local-only console command gate', async () => {
        const { baseUrl } = await bootServer();
        const host = await createHostedRoom(baseUrl, { maxPlayers: 3, playerName: 'ChatHost' });
        const proxiedClient = await connectClient(baseUrl, { 'x-forwarded-for': '203.0.113.10' });
        const joinPromise = waitForEvent<{ roomId: string; sessionToken: string }>(proxiedClient, 'joinSuccess');
        proxiedClient.emit('joinGame', { roomId: host.roomId, playerName: 'ProxiedUser' });
        await joinPromise;

        const msgPromise = waitForEvent<{ text: string; senderName: string }>(proxiedClient, 'chatMessage');
        host.socket.emit('sendChatMessage', 'Hello table');
        expect((await msgPromise).text).toBe('Hello table');

        const historyPromise = waitForEvent<Array<{ text: string }>>(proxiedClient, 'chatHistory');
        proxiedClient.emit('getChatHistory');
        expect((await historyPromise).some(m => m.text === 'Hello table')).toBe(true);

        // Local direct client /help succeeds
        const localHelpPromise = waitForEvent<{ isSystem: boolean; isError: boolean; text: string }>(
            host.socket,
            'chatMessage',
            m => Boolean(m.isSystem),
        );
        host.socket.emit('sendChatMessage', '/help');
        const localHelp = await localHelpPromise;
        expect(localHelp.isSystem).toBe(true);
        expect(localHelp.isError).toBe(false);

        // Proxied client console command rejected
        const proxiedErrPromise = waitForEvent<{ isSystem: boolean; isError: boolean; text: string }>(
            proxiedClient,
            'chatMessage',
            m => Boolean(m.isSystem),
        );
        proxiedClient.emit('consoleCommand', '/help');
        const proxiedErr = await proxiedErrPromise;
        expect(proxiedErr.isSystem).toBe(true);
        expect(proxiedErr.isError).toBe(true);
        expect(proxiedErr.text).toContain('Console commands not supported');
    });

    it('handles disconnect and reconnectGame both within and after the grace window (Bug 2 regression)', async () => {
        // Case A: Reconnect within disconnectGraceMs -> no duplicate sessionToken, single gameUpdate delivered
        {
            const { server, baseUrl } = await bootServer({ disconnectGraceMs: 400 });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2 });
            const p1 = await joinRoom(baseUrl, p0.roomId, 'GraceUser');

            p0.socket.emit('initialiseGame');
            await waitForEvent(p0.socket, 'gameStart');
            const p0Preflop = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
                p0.socket,
                'gameUpdate',
                d => d.gameState.roundName === 'preflop',
            );
            p0.socket.emit('startGame');
            const state = await p0Preflop;

            p1.socket.disconnect();
            await waitUntil(() => server.getState().sessionMap.get(p1.sessionToken)?.disconnectTimer !== undefined);
            const reconnectedSocket = await connectClient(baseUrl);
            const reconnPromise = waitForEvent<{ roomId: string; playerId: number }>(reconnectedSocket, 'playerReconnect');
            reconnectedSocket.emit('reconnectGame', p1.sessionToken);
            const reconn = await reconnPromise;
            expect(reconn.playerId).toBe(1);

            const room = server.getState().roomMap.get(p0.roomId)!;
            expect(room.sessionTokens.filter(t => t === p1.sessionToken)).toHaveLength(1);
            expect(room.activeConnections).toBe(2);

            let updateCount = 0;
            reconnectedSocket.on('gameUpdate', () => {
                updateCount += 1;
            });
            const turnId = state.gameState.players.find(p => p.isTurn)?.id ?? 0;
            const afterMove = waitForEvent(reconnectedSocket, 'gameUpdate');
            (turnId === 0 ? p0.socket : reconnectedSocket).emit('playerMove', { type: 'fold' });
            await afterMove;
            const cfgRoundtrip = waitForEvent(reconnectedSocket, 'gameConfig');
            reconnectedSocket.emit('getGameConfig');
            await cfgRoundtrip;
            expect(updateCount).toBe(1);

            // Reset before Case B
            for (const c of activeClients.splice(0)) {
                c.removeAllListeners();
                c.disconnect();
            }
            await server.close();
            activeServer = null;
        }

        // Case B: Disconnect mid-hand past grace window -> bot swap fires, reconnectGame restores token & cancels removal
        {
            const { server, baseUrl } = await bootServer({
                disconnectGraceMs: 40,
                playerLeaveTimeoutMs: 120,
            });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2 });
            const p1 = await joinRoom(baseUrl, p0.roomId, 'LateReconn');

            p0.socket.emit('initialiseGame');
            await waitForEvent(p0.socket, 'gameStart');
            const p0Preflop = waitForEvent<{ gameState: { roundName: string } }>(
                p0.socket,
                'gameUpdate',
                d => d.gameState.roundName === 'preflop',
            );
            p0.socket.emit('startGame');
            await p0Preflop;

            const discInfo = waitForEvent<string>(
                p0.socket,
                'info',
                msg => msg.includes('disconnected'),
            );
            p1.socket.disconnect();
            await discInfo;

            const roomBeforeReconn = server.getState().roomMap.get(p0.roomId)!;
            expect(roomBeforeReconn.sessionTokens).not.toContain(p1.sessionToken);

            const lateSocket = await connectClient(baseUrl);
            const lateReconn = waitForEvent<{ roomId: string; playerId: number }>(lateSocket, 'playerReconnect');
            lateSocket.emit('reconnectGame', p1.sessionToken);
            const reconnPayload = await lateReconn;
            expect(reconnPayload.playerId).toBe(1);

            expect(roomBeforeReconn.sessionTokens.filter(t => t === p1.sessionToken)).toHaveLength(1);
            expect(server.getState().sessionMap.get(p1.sessionToken)?.reconnectTimer).toBeUndefined();

            // Wait past playerLeaveTimeoutMs to verify scheduled removal was cancelled by reconnectGame
            await new Promise(resolve => setTimeout(resolve, 160));
            expect(server.getState().sessionMap.has(p1.sessionToken)).toBe(true);
            expect(roomBeforeReconn.sessionTokens).toContain(p1.sessionToken);
        }
    });

    it('handles turn timers via clientReady, safety ceiling, requestGameState re-hydration, and timeout execution', async () => {
        // Subcase A: clientReady from active turn starts countdown, requestGameState re-hydrates it, and expiration executes timeout
        {
            const { server, baseUrl } = await bootServer({
                turnTimeoutMsOverride: 150,
                animationBudgetMsOverride: 400,
            });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2 });
            const p1 = await joinRoom(baseUrl, p0.roomId, 'TimerGuest');

            p0.socket.emit('initialiseGame');
            await waitForEvent(p0.socket, 'gameStart');
            const preflopPromise = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
                p0.socket,
                'gameUpdate',
                d => d.gameState.roundName === 'preflop',
            );
            p0.socket.emit('startGame');
            const preflop = await preflopPromise;

            const turnId = preflop.gameState.players.find(p => p.isTurn)?.id ?? 0;
            const turnClient = turnId === 0 ? p0 : p1;
            const offTurnClient = turnId === 0 ? p1 : p0;

            // Off-turn clientReady must not start the countdown
            offTurnClient.socket.emit('clientReady');
            const cfgCheck = waitForEvent(offTurnClient.socket, 'gameConfig');
            offTurnClient.socket.emit('getGameConfig');
            await cfgCheck;
            expect(server.getState().roomTurnTimers.get(p0.roomId)?.status).toBe('waiting');

            const timerStartedPromise = waitForEvent<{ turnPlayerId: number; remainingMs: number; deadline: number }>(
                p0.socket,
                'turnTimerStarted',
            );
            turnClient.socket.emit('clientReady');
            const started = await timerStartedPromise;
            expect(started.turnPlayerId).toBe(turnId);
            expect(started.remainingMs).toBe(150);

            const moveTimeoutPromise = waitForEvent(p0.socket, 'moveTimeout');
            const afterTimeoutUpdate = waitForEvent(p0.socket, 'gameUpdate');
            const rehydratedPromise = waitForEvent<{ turnPlayerId: number; remainingMs: number }>(
                offTurnClient.socket,
                'turnTimerStarted',
            );
            offTurnClient.socket.emit('requestGameState');
            const rehydrated = await rehydratedPromise;
            expect(rehydrated.turnPlayerId).toBe(turnId);
            expect(rehydrated.remainingMs).toBeGreaterThan(0);

            await Promise.all([moveTimeoutPromise, afterTimeoutUpdate]);

            for (const c of activeClients.splice(0)) {
                c.removeAllListeners();
                c.disconnect();
            }
            await server.close();
            activeServer = null;
        }

        // Subcase B: Safety ceiling triggers turn countdown when clientReady is never sent
        {
            const { baseUrl } = await bootServer({
                animationBudgetMsOverride: 35,
                turnTimeoutMsOverride: 80,
            });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2 });
            await joinRoom(baseUrl, p0.roomId, 'CeilGuest');

            p0.socket.emit('initialiseGame');
            await waitForEvent(p0.socket, 'gameStart');

            const timerStarted = waitForEvent<{ turnPlayerId: number; deadline: number }>(p0.socket, 'turnTimerStarted');
            const timeoutFired = waitForEvent(p0.socket, 'moveTimeout');
            p0.socket.emit('startGame');

            const started = await timerStarted;
            expect(started.deadline).toBeGreaterThan(0);
            await timeoutFired;
        }
    });

    it('handles draft timers via draftReady, safety ceiling, re-hydration, executeDraftTimeout, and winnerDraftSkip', async () => {
        // Subcase A: draftReady starts countdown, requestGameState re-hydrates it, and timeout advances to showdown
        {
            const { server, baseUrl } = await bootServer({
                draftTimeoutMs: 140,
                animationBudgetMsOverride: 400,
            });
            const { p0, p1, draftStartedPromise } = await reachWinnerDraft(baseUrl);

            p0.socket.emit('draftReady');
            const started = await draftStartedPromise;
            expect(started.remainingMs).toBe(140);

            const rehydratedDraft = waitForEvent<{ remainingMs: number; deadline: number }>(
                p1.socket,
                'draftTimerStarted',
            );
            p1.socket.emit('requestGameState');
            const rehydrated = await rehydratedDraft;
            expect(rehydrated.remainingMs).toBeGreaterThan(0);

            const showdownAfterTimeout = waitForEvent<{ gameState: { roundName: string } }>(
                p0.socket,
                'gameUpdate',
                d => d.gameState.roundName === 'showdown',
            );
            await showdownAfterTimeout;
            expect(server.getState().roomDraftTimers.has(p0.roomId)).toBe(false);

            for (const c of activeClients.splice(0)) {
                c.removeAllListeners();
                c.disconnect();
            }
            await server.close();
            activeServer = null;
        }

        // Subcase B: safety ceiling starts draft countdown and winnerDraftSkip rejects non-owner then resolves for owner
        {
            const { server, baseUrl } = await bootServer({
                draftTimeoutMs: 500,
                animationBudgetMsOverride: 35,
            });
            const { p0, draftClient, nonDraftClient, draftStartedPromise } = await reachWinnerDraft(baseUrl);

            await draftStartedPromise;

            const badSkip = waitForAnyErrorOrWarning(nonDraftClient.socket);
            nonDraftClient.socket.emit('winnerDraftSkip');
            expect((await badSkip).message).toBeTruthy();

            const showdownAfterSkip = waitForEvent<{ gameState: { roundName: string } }>(
                p0.socket,
                'gameUpdate',
                d => d.gameState.roundName === 'showdown',
            );
            draftClient.socket.emit('winnerDraftSkip');
            await showdownAfterSkip;
            expect(server.getState().roomDraftTimers.has(p0.roomId)).toBe(false);
        }
    });

    it('serves requestLobbyInfo and requestGameState with pendingStartReplay and post-move empty events', async () => {
        const { server, baseUrl } = await bootServer();
        const outsider = await connectClient(baseUrl);
        let leakedLobbyUpdate = false;
        outsider.on('lobbyUpdate', () => {
            leakedLobbyUpdate = true;
        });
        outsider.emit('requestLobbyInfo');
        const pubCheck = waitForEvent(outsider, 'publicLobbies');
        outsider.emit('getPublicLobbies');
        await pubCheck;
        expect(leakedLobbyUpdate).toBe(false);

        const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, playerName: 'SyncHost' });
        const p1 = await joinRoom(baseUrl, p0.roomId, 'SyncGuest');

        const lobbyInfoP = waitForEvent<{ players: Array<{ id: number }>; round: string }>(p1.socket, 'lobbyUpdate');
        const clientInfoP = waitForEvent<{ playerId: number }>(p1.socket, 'clientInfo');
        p1.socket.emit('requestLobbyInfo');
        expect((await lobbyInfoP).round).toBe('room');
        expect((await clientInfoP).playerId).toBe(1);

        p0.socket.emit('initialiseGame');
        await waitForEvent(p0.socket, 'gameStart');
        const startedP = waitForEvent<{ gameState: { roundName: string; players: Array<{ id: number; isTurn: boolean }> } }>(
            p0.socket,
            'gameUpdate',
            d => d.gameState.roundName === 'preflop',
        );
        p0.socket.emit('startGame');
        const preflop = await startedP;

        // With pendingStartReplay active, requestGameState replays filtered start events
        const replayCatalogP = waitForEvent<unknown[]>(p0.socket, 'specialCardCatalog');
        const replayClientP = waitForEvent<{ playerId: number }>(p0.socket, 'clientInfo');
        const replayVoteP = waitForEvent<{ totalHumans: number }>(p0.socket, 'nextRoundVoteUpdate');
        const replayUpdateP = waitForEvent<MoveResult & { batchId: number }>(p0.socket, 'gameUpdate');
        p0.socket.emit('requestGameState');
        const [catalog, info, votes, replayUpdate] = await Promise.all([
            replayCatalogP,
            replayClientP,
            replayVoteP,
            replayUpdateP,
        ]);
        expect(catalog.length).toBeGreaterThan(0);
        expect(info.playerId).toBe(0);
        expect(votes.totalHumans).toBe(2);
        expect(replayUpdate.events.length).toBeGreaterThan(0);
        expect(replayUpdate.events.some(ev => ev.private && ev.actorId === 1)).toBe(false);

        // Execute a move to clear pendingStartReplay; subsequent requestGameState uses room.updateSeq & live get_game_state events
        const turnId = preflop.gameState.players.find(p => p.isTurn)?.id ?? 0;
        const moveDone = waitForEvent(p0.socket, 'gameUpdate');
        (turnId === 0 ? p0 : p1).socket.emit('playerMove', { type: 'call' });
        await moveDone;

        const steadyUpdateP = waitForEvent<MoveResult & { batchId: number }>(p1.socket, 'gameUpdate');
        p1.socket.emit('requestGameState');
        const steady = await steadyUpdateP;
        const room = server.getState().roomMap.get(p0.roomId)!;
        expect(steady.batchId).toBe(room.updateSeq);
        expect(steady.events.some(ev => (ev.action as { type?: string }).type === 'dealHole')).toBe(false);
        expect(steady.events.some(ev => (ev.action as { type?: string }).type === 'action')).toBe(true);
    });

    it('handles roomCloseTimer cancellation on rejoin, lobby disconnects, and room/session expiry', async () => {
        // Subcase A: leaving last player schedules roomCloseTimer; joining before expiry cancels it and grants host
        {
            const { server, baseUrl } = await bootServer({ earlyLeaveTimeoutMs: 120 });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 2, playerName: 'TempHost' });
            const room = server.getState().roomMap.get(p0.roomId)!;

            p0.socket.emit('leaveGame');
            await waitUntil(() => room.activeConnections === 0 && room.roomCloseTimer !== undefined);

            const rejoiner = await joinRoom(baseUrl, p0.roomId, 'NewHost');
            expect(room.roomCloseTimer).toBeUndefined();
            expect(room.activeConnections).toBe(1);
            expect(room.roomHostSession).toBe(rejoiner.sessionToken);

            await new Promise(resolve => setTimeout(resolve, 150));
            expect(server.getState().roomMap.has(p0.roomId)).toBe(true);

            for (const c of activeClients.splice(0)) {
                c.removeAllListeners();
                c.disconnect();
            }
            await server.close();
            activeServer = null;
        }

        // Subcase B: disconnecting in 'room' removes player (not bot-swapped) & reassigns host; last disconnect expires room & session
        {
            const { server, baseUrl } = await bootServer({
                disconnectGraceMs: 35,
                earlyLeaveTimeoutMs: 65,
            });
            const p0 = await createHostedRoom(baseUrl, { maxPlayers: 3, playerName: 'LobbyHost' });
            const p1 = await joinRoom(baseUrl, p0.roomId, 'LobbyGuest');

            const hostPromotedP = waitForEvent<{ hostId?: number; playerId: number }>(p1.socket, 'hostPromote');
            p0.socket.disconnect();
            const promoted = await hostPromotedP;
            expect(promoted.playerId).toBe(1);

            const room = server.getState().roomMap.get(p0.roomId)!;
            expect(room.players.map(p => p.id)).toEqual([1]);

            p1.socket.disconnect();
            await waitUntil(() =>
                !server.getState().roomMap.has(p0.roomId) &&
                !server.getState().sessionMap.has(p1.sessionToken)
            );
        }
    });

    it('covers secondary lobby/chat guards, console round skips, and restarting from gameover', async () => {
        const { baseUrl } = await bootServer();

        // Missing session context & nonexistent room
        const rawSocket = await connectClient(baseUrl);
        const noSessErr = waitForEvent<string>(rawSocket, 'error');
        rawSocket.emit('getGameConfig');
        expect(await noSessErr).toBe('Socket has no session');

        const noRoomErr = waitForEvent<string>(rawSocket, 'error');
        rawSocket.emit('joinGame', 'zzz');
        expect(await noRoomErr).toBe('Room does not exist');

        // addBot invalid type / full lobby, kickPlayer bot, promoteHost missing target, valid rename, chat cap > 100
        const host = await createHostedRoom(baseUrl, { maxPlayers: 2, roundLimit: 1, blindSize: 20 });

        const invalidBotErr = waitForEvent<string>(host.socket, 'error');
        host.socket.emit('addBot', { roomId: host.roomId, botType: '' });
        expect(await invalidBotErr).toBe('Invalid bot');

        const botAdded = waitForEvent<{ players: Array<{ id: number; isBot: boolean }> }>(
            host.socket,
            'lobbyUpdate',
            d => d.players.some(p => p.isBot),
        );
        host.socket.emit('addBot', { roomId: host.roomId, botType: 'Safe' });
        const withBot = await botAdded;
        const botId = withBot.players.find(p => p.isBot)!.id;

        const fullBotWarn = waitForEvent<string>(host.socket, 'warning');
        host.socket.emit('addBot', { roomId: host.roomId, botType: 'Safe' });
        expect(await fullBotWarn).toContain('already full');

        const botRemovedInfo = waitForEvent<string>(host.socket, 'info', msg => msg.includes('removed'));
        host.socket.emit('kickPlayer', { roomId: host.roomId, playerId: String(botId) });
        await botRemovedInfo;

        const badPromoteErr = waitForEvent<string>(host.socket, 'error');
        host.socket.emit('promoteHost', { roomId: host.roomId, playerId: '99' });
        expect(await badPromoteErr).toContain('could not be given host');

        const renameUpdate = waitForEvent<{ players: Array<{ id: number; name: string }> }>(
            host.socket,
            'lobbyUpdate',
            d => d.players[0]?.name === 'Ace One',
        );
        host.socket.emit('updatePlayerName', '  Ace   One  ');
        await renameUpdate;

        const guest = await joinRoom(baseUrl, host.roomId, 'ChatTwo');
        const lastChatP = waitForEvent<{ text: string }>(
            guest.socket,
            'chatMessage',
            m => m.text === 'msg-104',
        );
        for (let i = 0; i < 105; i += 1) {
            host.socket.emit('sendChatMessage', `msg-${i}`);
        }
        await lastChatP;
        const historyP = waitForEvent<Array<{ text: string }>>(guest.socket, 'chatHistory');
        guest.socket.emit('getChatHistory');
        const history = await historyP;
        expect(history).toHaveLength(100);
        expect(history[0]?.text).toBe('msg-5');

        // Start round 1, test invalid console cmd, /skip_street (turn & lobby update), /skip_hand, gameover restart via startGame
        host.socket.emit('initialiseGame');
        await waitForEvent(host.socket, 'gameStart');
        const hand1Preflop = waitForEvent<{ gameState: { roundName: string } }>(
            host.socket,
            'gameUpdate',
            d => d.gameState.roundName === 'preflop',
        );
        host.socket.emit('startGame');
        await hand1Preflop;

        const invalidCmdErr = waitForEvent<{ isSystem: boolean; isError: boolean }>(
            host.socket,
            'chatMessage',
            m => Boolean(m.isSystem && m.isError),
        );
        host.socket.emit('consoleCommand', '/not_a_real_command');
        expect((await invalidCmdErr).isError).toBe(true);

        const skipStreetLobbyP = waitForEvent<{ round: string }>(
            host.socket,
            'lobbyUpdate',
            d => d.round === 'flop',
        );
        const skipStreetStateP = waitForEvent<{ gameState: { roundName: string } }>(
            host.socket,
            'gameUpdate',
            d => d.gameState.roundName === 'flop',
        );
        host.socket.emit('consoleCommand', '/skip_street');
        await Promise.all([skipStreetLobbyP, skipStreetStateP]);

        const skipHandGameOverP = waitForEvent<{ gameState: { roundName: string } }>(
            host.socket,
            'gameUpdate',
            d => d.gameState.roundName === 'gameover',
        );
        host.socket.emit('consoleCommand', '/skip_hand');
        await skipHandGameOverP;

        // From gameover, startGame resets into a fresh game
        const restartedStartedP = waitForEvent(host.socket, 'gameStarted');
        const restartedPreflopP = waitForEvent<{ gameState: { roundName: string; gamesPlayed: number; isEndless?: boolean } }>(
            host.socket,
            'gameUpdate',
            d => d.gameState.roundName === 'preflop',
        );
        host.socket.emit('startGame');
        const [, restarted] = await Promise.all([restartedStartedP, restartedPreflopP]);
        expect(restarted.gameState.gamesPlayed).toBe(0);
        expect(Boolean(restarted.gameState.isEndless)).toBe(false);
    });
});
