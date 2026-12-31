import type {
    ActiveModifierInfo,
    CardView,
    GameConfig,
    GameStateData,
    MoveEvent,
    PlayerAction,
    PlayerLobbyInfo,
    PlayerState,
    RoundName,
    SpecialCardInfo,
    WireActiveModifierView,
} from './game.types';

export const isEndRound = (r?: string): boolean => r === "showdown" || r === "winnerdraft";

export const isInactiveRound = (r?: string): boolean =>
    r === "preround" || r === "room" || r === "gameover";

export const isActiveBettingRound = (r?: string): boolean =>
    r === "preflop" || r === "flop" || r === "turn" || r === "river";

export const resolvePlayerPlaceholders = (
    text: string,
    playerMap: Map<number, PlayerLobbyInfo>,
): string =>
    text.replace(/\[\[player:(\d+)\]\]/g, (_match, rawId) => {
        const id = Number(rawId);
        return playerMap.get(id)?.name || `Player ${id}`;
    });

export function updatePlayerInState(
    state: GameStateData,
    playerId: number,
    updater: (player: PlayerState) => PlayerState,
): GameStateData {
    let changed = false;
    const players = state.players.map(player => {
        if (player.id !== playerId) return player;
        const updated = updater(player);
        if (updated !== player) changed = true;
        return updated;
    });
    return changed ? { ...state, players } : state;
}

export function updatePlayerCardsInState(
    state: GameStateData,
    playerId: number,
    field: "holeCards" | "specialCards",
    updater: (cards: (CardView | null)[]) => (CardView | null)[],
    deckCards?: number,
): GameStateData {
    const nextState = updatePlayerInState(state, playerId, player => ({
        ...player,
        [field]: updater(player[field]),
    }));
    if (deckCards !== undefined && nextState.deckCards !== deckCards) {
        return nextState === state ? { ...state, deckCards } : { ...nextState, deckCards };
    }
    return nextState;
}

export function updateCommunityCardsInState(
    state: GameStateData,
    updater: (cards: CardView[]) => CardView[],
    deckCards?: number,
): GameStateData {
    const communityCards = updater(state.communityCards);
    if (deckCards !== undefined) {
        return { ...state, communityCards, deckCards };
    }
    return { ...state, communityCards };
}

export function applyExternalChipDeltaToState(
    state: GameStateData,
    playerId: number,
    delta: number,
): GameStateData {
    if (delta === 0) return state;
    return updatePlayerInState(state, playerId, p => ({
        ...p,
        chips: Math.max(0, p.chips + delta),
    }));
}

export function applyIntermediateBetDelta(
    state: GameStateData,
    playerId: number,
    playerChipDelta: number,
    targetRoundBet?: number,
    targetTotalBet?: number,
): GameStateData {
    let nextHighestBet = state.highestBet || 0;
    let changed = false;
    const players = state.players.map(p => {
        if (p.id !== playerId) return p;
        changed = true;
        const nextRoundBet = targetRoundBet !== undefined
            ? targetRoundBet
            : playerChipDelta < 0
                ? (p.roundBet || 0) - playerChipDelta
                : p.roundBet;
        const nextTotalBet = targetTotalBet !== undefined
            ? targetTotalBet
            : playerChipDelta < 0
                ? (p.totalBet || 0) - playerChipDelta
                : p.totalBet;
        nextHighestBet = Math.max(nextHighestBet, nextRoundBet || 0);
        return {
            ...p,
            chips: p.chips + playerChipDelta,
            roundBet: nextRoundBet,
            totalBet: nextTotalBet,
        };
    });
    if (!changed) return state;
    return {
        ...state,
        overallSum: Math.max(state.overallSum - playerChipDelta, 0),
        highestBet: nextHighestBet,
        players,
    };
}

export interface GameUpdateClassification {
    shouldApplyImmediately: boolean;
    hasDealHoleEvent: boolean;
    isNewGame: boolean;
    advancedHand: boolean;
    startedNewHand: boolean;
    enteredPreflop: boolean;
    enteredShowdown: boolean;
    firstDealHoleIdx: number;
    preHandEvents: MoveEvent[];
    remainingEvents: MoveEvent[];
    deckCardsDealtInBatch: number;
}

export function classifyGameUpdate(
    previousState: GameStateData | null,
    nextState: GameStateData,
    events: MoveEvent[],
): GameUpdateClassification {
    const hasDealHoleEvent = events.some(ev => ev.action.type === "dealHole");
    const shouldApplyImmediately = Boolean(
        (!previousState && (!hasDealHoleEvent || isInactiveRound(nextState.roundName))) ||
        (nextState.roundName === "preround" && events.length === 0)
    );

    const isNewGame = Boolean(
        (!previousState && hasDealHoleEvent && (nextState.gamesPlayed ?? 0) <= 1) ||
        (previousState && (
            (previousState.roundName === "gameover" && !nextState.isEndless) ||
            previousState.roundName === "room" ||
            (typeof nextState.gamesPlayed === "number" &&
                typeof previousState.gamesPlayed === "number" &&
                nextState.gamesPlayed < previousState.gamesPlayed)
        ))
    );
    const advancedHand = Boolean(
        previousState &&
        typeof nextState.gamesPlayed === "number" &&
        typeof previousState.gamesPlayed === "number" &&
        nextState.gamesPlayed > previousState.gamesPlayed
    );
    const startedNewHand = Boolean(
        (!previousState && hasDealHoleEvent && !isInactiveRound(nextState.roundName)) ||
        (previousState &&
            !isInactiveRound(nextState.roundName) && (
                isNewGame ||
                advancedHand ||
                isInactiveRound(previousState.roundName) ||
                isEndRound(previousState.roundName) ||
                (nextState.roundName === "preflop" && previousState.roundName !== "preflop")
            ) && (
                nextState.roundName === "preflop" || hasDealHoleEvent
            ))
    );
    const enteredPreflop = startedNewHand;
    const enteredShowdown = isEndRound(nextState.roundName) && (startedNewHand || !isEndRound(previousState?.roundName));

    const firstDealHoleIdx = enteredPreflop
        ? events.findIndex(ev => ev.action.type === "dealHole")
        : -1;
    const preHandEvents = firstDealHoleIdx > 0 ? events.slice(0, firstDealHoleIdx) : [];
    const remainingEvents = firstDealHoleIdx > 0 ? events.slice(firstDealHoleIdx) : events;

    let deckCardsDealtInBatch = 0;
    for (const ev of events) {
        if (ev.action.type === "dealHole" || ev.action.type === "dealCommunity") {
            deckCardsDealtInBatch += ev.action.count;
        }
    }

    return {
        shouldApplyImmediately,
        hasDealHoleEvent,
        isNewGame,
        advancedHand,
        startedNewHand,
        enteredPreflop,
        enteredShowdown,
        firstDealHoleIdx,
        preHandEvents,
        remainingEvents,
        deckCardsDealtInBatch,
    };
}

export function buildClearedNewHandState({
    currentState,
    previousState,
    nextState,
    isNewGame,
    remainingEvents,
    allBatchEvents,
    deckCardsDealtInBatch,
    config,
}: {
    currentState: GameStateData | null;
    previousState: GameStateData | null;
    nextState: GameStateData;
    isNewGame: boolean;
    remainingEvents: MoveEvent[];
    allBatchEvents?: MoveEvent[];
    deckCardsDealtInBatch: number;
    config?: Pick<GameConfig, 'startingChips' | 'specialCardLimit'> | null;
}): GameStateData {
    const baseState = currentState ?? nextState;
    const batchEvents = allBatchEvents ?? remainingEvents;

    const wasInActiveStreet = previousState ? ["preflop", "flop", "turn", "river"].includes(previousState.roundName ?? "") : false;
    const hasNewPlaySpecial = remainingEvents.some(
        ev => ev.action.type === "action" && ev.action.action.type === "playSpecial"
    );
    const carryOverModifiers = isNewGame
        ? []
        : !hasNewPlaySpecial
            ? nextState.modifiers
            : (baseState.modifiers ?? []).filter((mod: WireActiveModifierView) => !mod.clearsOnHandEnd);
    const dealtHolePlayerIds = new Set(
        remainingEvents
            .filter(ev => ev.action.type === "dealHole" && ev.actorId !== null)
            .map(ev => ev.actorId as number)
    );

    return {
        ...baseState,
        roundName: "preflop",
        gamesPlayed: nextState.gamesPlayed ?? (isNewGame ? 0 : baseState.gamesPlayed),
        winningHandType: "",
        pots: [],
        roundBetSum: 0,
        communityCards: [],
        overallSum: 0,
        highestBet: 0,
        winnerDraftOptions: null,
        winnerDraftPendingPlayers: [],
        referencedCardDescriptions: isNewGame ? undefined : nextState.referencedCardDescriptions,
        modifiers: carryOverModifiers,
        deckCards: (nextState.deckCards ?? 52) + deckCardsDealtInBatch,
        players: nextState.players.map(nextP => {
            const prevP = currentState?.players.find(p => p.id === nextP.id);
            let startingHandChips: number;
            if (isNewGame) {
                startingHandChips = config?.startingChips ?? Math.max(nextP.chips + nextP.totalBet, 1000);
            } else if (prevP) {
                startingHandChips = wasInActiveStreet ? prevP.chips + (prevP.totalBet || 0) : prevP.chips;
            } else {
                const chipDeltaInBatch = batchEvents.reduce((sum, ev) => {
                    if (ev.actorId !== nextP.id) return sum;
                    if (ev.action.type === "gainChips") return sum + ev.action.amount;
                    if (ev.action.type === "loseChips") return sum - ev.action.amount;
                    return sum;
                }, 0);
                startingHandChips = Math.max(0, nextP.chips + nextP.totalBet - chipDeltaInBatch);
            }
            return {
                ...nextP,
                chips: startingHandChips,
                holeCards: [],
                specialCards: isNewGame ? [] : [...(prevP?.specialCards ?? [])],
                specialCardLimit: isNewGame
                    ? (config?.specialCardLimit ?? nextP.specialCardLimit)
                    : (prevP?.specialCardLimit ?? nextP.specialCardLimit),
                handType: '',
                totalBet: 0,
                roundBet: 0,
                isTurn: false,
                acted: false,
                folded: dealtHolePlayerIds.has(nextP.id) ? false : (isNewGame ? false : nextP.folded),
            };
        }),
    };
}

export function computeBlindAmounts(
    nextState: GameStateData,
    remainingEvents: MoveEvent[],
): Map<number, number> {
    const blindAmounts = new Map<number, number>();
    for (const player of nextState.players) {
        const postBlindBets = remainingEvents.reduce((sum, ev) => (
            ev.action.type === "action" &&
            ev.actorId === player.id &&
            (ev.action.betDelta ?? 0) > 0
                ? sum + (ev.action.betDelta ?? 0)
                : sum
        ), 0);
        const blindAmount = Math.max(0, player.totalBet - postBlindBets);
        blindAmounts.set(player.id, blindAmount);
    }
    return blindAmounts;
}

export type PostShowdownGainEvent = MoveEvent & {
    action: { type: "gainChips"; amount: number; afterShowdown?: boolean };
};

export function collectPostShowdownGains(remainingEvents: MoveEvent[]): {
    postShowdownGains: PostShowdownGainEvent[];
    afterShowdownGainByPlayer: Map<number, number>;
} {
    const postShowdownGains = remainingEvents.filter(
        (ev): ev is PostShowdownGainEvent =>
            ev.action.type === "gainChips" && Boolean(ev.action.afterShowdown) && ev.actorId !== null
    );
    const afterShowdownGainByPlayer = new Map<number, number>();
    for (const ev of postShowdownGains) {
        if (ev.actorId !== null && ev.action.amount > 0) {
            afterShowdownGainByPlayer.set(
                ev.actorId,
                (afterShowdownGainByPlayer.get(ev.actorId) ?? 0) + ev.action.amount
            );
        }
    }
    return { postShowdownGains, afterShowdownGainByPlayer };
}

const NEXT_STREET_MAP: Record<string, RoundName> = {
    preflop: "flop",
    flop: "turn",
    turn: "river",
};

export function applyStreetAdvance(
    state: GameStateData,
    dealStreet?: RoundName,
): GameStateData {
    const nextRoundName = dealStreet ?? NEXT_STREET_MAP[state.roundName] ?? state.roundName;
    const sweptPots = state.roundBetSum > 0
        ? (state.pots.length > 0
            ? state.pots.map((amt, idx) => (idx === state.pots.length - 1 ? amt + state.roundBetSum : amt))
            : [state.roundBetSum])
        : state.pots;
    return {
        ...state,
        roundName: nextRoundName,
        pots: sweptPots,
        roundBetSum: 0,
        highestBet: 0,
        players: state.players.map(p => ({
            ...p,
            roundBet: 0,
            acted: false,
            isTurn: false,
        })),
    };
}

export function applyWithdrawBetRefund(
    state: GameStateData,
    actorId: number,
    refund: number,
): GameStateData {
    if (refund <= 0) return state;
    return {
        ...state,
        overallSum: Math.max(0, state.overallSum - refund),
        roundBetSum: Math.max(0, state.roundBetSum - refund),
        players: state.players.map(p =>
            p.id === actorId
                ? { ...p, chips: p.chips + refund, roundBet: 0, totalBet: 0 }
                : p
        ),
    };
}

export function applySyncModifiers(
    state: GameStateData,
    publicModifiers: WireActiveModifierView[],
): GameStateData {
    return {
        ...state,
        modifiers: [
            ...publicModifiers,
            ...(state.modifiers ?? []).filter(m => m.isHeld || m.isPersonal),
        ],
    };
}

export function applyAddPot(
    state: GameStateData,
    amount: number,
): GameStateData {
    if (amount <= 0) return state;
    return {
        ...state,
        pots: state.pots.length > 0
            ? state.pots.map((amt, idx) => (idx === 0 ? amt + amount : amt))
            : [amount],
        overallSum: state.overallSum + amount,
    };
}

export function hideVisibleCards(cards: (CardView | null)[]): (CardView | null)[] {
    return cards.map(c =>
        c?.visibility === "visible"
            ? ({ ...c, visibility: "hidden" } as CardView)
            : c
    );
}

export function applySwapHandsHidden(
    state: GameStateData,
    actorId: number,
    targetPlayerId: number,
    nextActorCards: (CardView | null)[],
    nextTargetCards: (CardView | null)[],
): GameStateData {
    return {
        ...state,
        players: state.players.map(p => {
            if (p.id === actorId) return { ...p, holeCards: hideVisibleCards(nextActorCards) };
            if (p.id === targetPlayerId) return { ...p, holeCards: hideVisibleCards(nextTargetCards) };
            return p;
        }),
    };
}

export function applySwapHandsRevealed(
    state: GameStateData,
    actorId: number,
    targetPlayerId: number,
    nextActorCards: (CardView | null)[],
    nextTargetCards: (CardView | null)[],
): GameStateData {
    return {
        ...state,
        players: state.players.map(p => {
            if (p.id === actorId) return { ...p, holeCards: [...nextActorCards] };
            if (p.id === targetPlayerId) return { ...p, holeCards: [...nextTargetCards] };
            return p;
        }),
    };
}

export function buildShowdownPreFlipState(
    currentState: GameStateData,
    nextState: GameStateData,
): GameStateData {
    return {
        ...nextState,
        overallSum: currentState.overallSum,
        pots: currentState.pots,
        players: nextState.players.map(nextPlayer => {
            const currPlayer = currentState.players.find(p => p.id === nextPlayer.id);

            return {
                ...nextPlayer,
                chips: currPlayer?.chips ?? nextPlayer.chips,
                holeCards: nextPlayer.holeCards.map((nextCard, cardIndex) => {
                    const prevCard = currPlayer?.holeCards[cardIndex];
                    const wasVisible = prevCard?.visibility === "visible";
                    if (nextCard?.visibility === "visible" && !wasVisible) {
                        return { ...nextCard, visibility: "hidden" as const };
                    }
                    return prevCard ?? nextCard;
                }),
            };
        }),
    };
}

export function buildShowdownFinalRevealState(
    postEventsState: GameStateData,
    nextState: GameStateData,
): GameStateData {
    return {
        ...nextState,
        overallSum: postEventsState.overallSum,
        pots: postEventsState.pots,
        players: nextState.players.map(nextPlayer => {
            const postEventsPlayer = postEventsState.players.find(p => p.id === nextPlayer.id);

            return {
                ...nextPlayer,
                chips: postEventsPlayer?.chips ?? nextPlayer.chips,
            };
        }),
    };
}

export function shouldSkipDuplicateBatch(
    batchId: unknown,
    lastProcessedBatchId: number | null,
): { skip: boolean; nextLastBatchId: number | null } {
    if (typeof batchId !== "number") {
        return { skip: false, nextLastBatchId: lastProcessedBatchId };
    }
    if (lastProcessedBatchId !== null && batchId <= lastProcessedBatchId) {
        return { skip: true, nextLastBatchId: lastProcessedBatchId };
    }
    return { skip: false, nextLastBatchId: batchId };
}

export function shouldResetTurnState(
    prev: { turnId: number | null; roundName: string | null; gamesPlayed: number | null },
    nextState: GameStateData,
): {
    changed: boolean;
    nextTurnId: number | null;
    nextRound: string;
    nextGamesPlayed: number | null;
} {
    const nextTurnPlayer = nextState.players.find(p => p.isTurn);
    const nextTurnId = nextTurnPlayer?.id ?? null;
    const nextRound = nextState.roundName;
    const nextGamesPlayed = nextState.gamesPlayed ?? null;
    const changed =
        nextTurnId !== prev.turnId ||
        nextRound !== prev.roundName ||
        nextGamesPlayed !== prev.gamesPlayed;

    return { changed, nextTurnId, nextRound, nextGamesPlayed };
}

export function mergeDisplayedModifiers(
    prev: (ActiveModifierInfo & { isRemoving?: boolean })[],
    activeModifiers: ActiveModifierInfo[],
): (ActiveModifierInfo & { isRemoving?: boolean })[] {
    const activeMap = new Map(activeModifiers.map(m => [m.id, m]));
    const merged: (ActiveModifierInfo & { isRemoving?: boolean })[] = [];

    for (const p of prev) {
        if (activeMap.has(p.id)) {
            merged.push(activeMap.get(p.id)!);
            activeMap.delete(p.id);
        } else if (p.isRemoving) {
            merged.push(p);
        } else {
            merged.push({ ...p, isRemoving: true });
        }
    }
    for (const newMod of activeMap.values()) {
        merged.push(newMod);
    }
    if (
        merged.length === prev.length &&
        merged.every((m, idx) => {
            const old = prev[idx];
            return (
                m.id === old.id &&
                m.name === old.name &&
                m.description === old.description &&
                m.duration === old.duration &&
                m.imgSrc === old.imgSrc &&
                m.isHeld === old.isHeld &&
                m.rarity === old.rarity &&
                Boolean(m.isRemoving) === Boolean(old.isRemoving)
            );
        })
    ) {
        return prev;
    }
    return merged;
}

export function resolveSpecialPlayAction({
    cardValue,
    info,
    myId,
    selectedSlotIndex,
    selectedTargetPlayerId,
    selectedTargetCardIndex,
}: {
    cardValue: string;
    info: SpecialCardInfo;
    myId: number | null;
    selectedSlotIndex: number | null;
    selectedTargetPlayerId: number | null;
    selectedTargetCardIndex: number | null;
}): { ok: true; action: PlayerAction; warning?: undefined } | { ok: false; action?: undefined; warning: string | null } {
    if (info.isHeld && !info.isUsableHeld) {
        return { ok: false, warning: null };
    }

    let targetId: number | undefined;
    let cardIndex: number | undefined;

    switch (info.target) {
        case "none":
            break;

        case "opponentPlayer":
            if (selectedTargetPlayerId == null) {
                return { ok: false, warning: "Select an opponent." };
            }
            targetId = selectedTargetPlayerId;
            break;

        case "selfCard":
            if (myId == null || selectedTargetCardIndex == null) {
                return { ok: false, warning: "Select one of your hole cards." };
            }
            targetId = myId;
            cardIndex = selectedTargetCardIndex;
            break;

        case "selfOrCommunityCard":
            if (selectedTargetCardIndex == null) {
                return { ok: false, warning: "Select one of your hole cards or a community card." };
            }
            targetId = selectedTargetPlayerId === myId && myId != null ? myId : undefined;
            cardIndex = selectedTargetCardIndex;
            break;

        case "opponentCard":
            if (selectedTargetPlayerId == null || selectedTargetCardIndex == null) {
                return { ok: false, warning: "Select an opponent hole card." };
            }
            targetId = selectedTargetPlayerId;
            cardIndex = selectedTargetCardIndex;
            break;

        case "communityCard":
            if (selectedTargetCardIndex == null) {
                return { ok: false, warning: "Select a community card." };
            }
            cardIndex = selectedTargetCardIndex;
            break;
    }

    return {
        ok: true,
        action: {
            type: "playSpecial",
            card: cardValue,
            ...(targetId !== undefined ? { targetId } : {}),
            ...(cardIndex !== undefined ? { cardIndex } : {}),
            ...(selectedSlotIndex !== null ? { slotIndex: selectedSlotIndex } : {}),
        },
    };
}

export function computeDisplayedHands(gameState: GameStateData | null): number {
    const isHandInProgress =
        gameState?.roundName === "preflop" ||
        gameState?.roundName === "flop" ||
        gameState?.roundName === "turn" ||
        gameState?.roundName === "river" ||
        gameState?.roundName === "winnerdraft" ||
        gameState?.roundName === "showdown";
    return (gameState?.gamesPlayed ?? 0) + (isHandInProgress ? 1 : 0);
}

export function getGameOverWinners(gameState: GameStateData | null): {
    isGameOver: boolean;
    maxChips: number;
    winners: PlayerState[];
} {
    const isGameOver = Boolean(
        (gameState?.roundName === "room" || gameState?.roundName === "gameover") &&
        (gameState?.gamesPlayed ?? 0) > 0
    );
    if (!isGameOver || !gameState) {
        return { isGameOver: false, maxChips: 0, winners: [] };
    }
    const maxChips = Math.max(...(gameState.players.map(p => p.chips) ?? [0]));
    const winners = gameState.players.filter(p => p.chips === maxChips && maxChips > 0);
    return { isGameOver, maxChips, winners };
}
