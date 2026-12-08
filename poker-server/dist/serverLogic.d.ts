export interface GameConfig {
    maxPlayers: number;
    blindSize: number;
    minRaise: number;
    startingChips: number;
    specialCardLimit: number;
    deckType: string;
    turnTimeout: number;
    isPrivate: boolean;
    roundLimit: number;
    maxBetMultiplier: number;
}
export type AIType = "Risky" | "Safe" | "Smart" | "Random";
export type ConfigPlayer = {
    type: "human";
    id: number;
} | {
    type: "bot";
    id: number;
    aiType: AIType;
};
export interface EngineConfig {
    players: ConfigPlayer[];
    rngSeed: number;
    blindSize: number;
    minRaise: number;
    startingChips: number;
    specialCardLimit: number;
    deckType: string;
    maxPlayers: number;
    roundLimit: number;
    maxBetMultiplier: number;
}
export interface Player {
    id: number;
    name: string;
    isHost: boolean;
    isBot: boolean;
    botType?: string | undefined;
}
export type PlayerAction = {
    type: "raise";
    amount: number;
} | {
    type: "fold";
} | {
    type: "call";
} | {
    type: "timeout";
} | {
    type: "playSpecial";
    card: string;
    targetId?: number | undefined;
    cardIndex?: number | undefined;
    slotIndex?: number | undefined;
} | {
    type: "discardSpecial";
    cardIndex: number;
};
export interface MoveEvent {
    actorId: number | null;
    private: boolean;
    action: unknown;
}
export interface ErrorResponse {
    responseType: "warning" | "error";
    message: string;
}
export interface MoveResult {
    events: MoveEvent[];
    gameState: unknown;
}
export interface ChatMessage {
    id: string;
    senderId: number | null;
    senderName: string;
    text: string;
    timestamp: number;
    isSystem?: boolean | undefined;
    isError?: boolean | undefined;
}
export interface ConsoleCommandResult {
    ok: boolean;
    message: string;
    events: MoveEvent[];
}
export type GameAPIInstance = any;
export interface RoomData {
    game: GameAPIInstance;
    config: GameConfig;
    players: Player[];
    activeConnections: number;
    roomHostSession: string;
    sessionTokens: string[];
    roomId: string;
    chatMessages: ChatMessage[];
    nextRoundVotes: Set<number>;
    roomCloseTimer?: NodeJS.Timeout | undefined;
    updateSeq: number;
    pendingStartReplay?: {
        batchId: number;
        events: MoveEvent[];
    } | undefined;
}
export interface SessionData {
    roomId: string;
    playerId: number;
    socketId: string;
    reconnectTimer?: NodeJS.Timeout | undefined;
    disconnectTimer?: NodeJS.Timeout | undefined;
}
export interface RoomTurnTimer {
    turnPlayerId: number;
    turnSeq: number;
    status: "waiting" | "running";
    safetyTimer?: NodeJS.Timeout | undefined;
    timeoutTimer?: NodeJS.Timeout | undefined;
    deadline?: number | undefined;
    limit: number;
}
export interface RoomDraftTimer {
    status: "waiting" | "running";
    safetyTimer?: NodeJS.Timeout | undefined;
    timeoutTimer?: NodeJS.Timeout | undefined;
    deadline?: number | undefined;
    limit: number;
}
export declare const BASE_ANIMATION_BUDGET_MS = 4000;
export declare const PER_EVENT_ANIMATION_BUDGET_MS = 750;
export declare const MAX_TOTAL_ANIMATION_BUDGET_MS = 16000;
export declare const DRAFT_TIMEOUT_MS = 10000;
export declare const LOOPBACK_HOSTS: Set<string>;
export declare const LOOPBACK_IPS: Set<string>;
export declare const PROXY_HEADERS: readonly ["x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "x-real-ip", "cf-connecting-ip"];
export declare const CONFIG_BOUNDS: Record<string, [number, number]>;
export declare function isValidPlayerActionPayload(data: unknown): data is PlayerAction;
export declare function isError(value: ErrorResponse | MoveResult): value is ErrorResponse;
export declare function clamp(value: number, min: number, max: number): number;
export declare function clampValue(value: unknown, boundName: string): number | undefined;
export declare function computeAnimationBudgetMs(eventCount?: number): number;
export declare function sanitizeAndValidatePlayerName(inputName: unknown): string | null;
export declare function getCompleteConfig(config: unknown): GameConfig | undefined;
export declare function buildPlayerList(players: Player[]): ConfigPlayer[];
export declare function normalizeEngineConfig(roomConfig: GameConfig, players: ConfigPlayer[], rngSeed: number): EngineConfig;
export declare function viewableEvents(viewerId: number, events?: MoveEvent[]): MoveEvent[];
export declare function extractHostname(hostHeader: string): string;
export declare function checkLocalConsoleAllowed({ nodeEnv, headers, remoteAddress, }: {
    nodeEnv: string | undefined;
    headers: Record<string, string | string[] | undefined>;
    remoteAddress: string | undefined;
}): boolean;
export declare function getActiveHumanIds(room: Pick<RoomData, "sessionTokens" | "players">, sessionMap: Map<string, SessionData>): Set<number>;
export declare function computeNextRoundVotePayload(room: Pick<RoomData, "sessionTokens" | "players" | "nextRoundVotes">, sessionMap: Map<string, SessionData>): {
    votedPlayerIds: number[];
    required: number;
    totalHumans: number;
};
//# sourceMappingURL=serverLogic.d.ts.map