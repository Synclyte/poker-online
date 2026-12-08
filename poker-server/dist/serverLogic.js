export const BASE_ANIMATION_BUDGET_MS = 4000;
export const PER_EVENT_ANIMATION_BUDGET_MS = 750;
export const MAX_TOTAL_ANIMATION_BUDGET_MS = 16000;
export const DRAFT_TIMEOUT_MS = 10000;
export const LOOPBACK_HOSTS = new Set(["localhost", "127.0.0.1", "::1", "[::1]"]);
export const LOOPBACK_IPS = new Set(["127.0.0.1", "::1", "::ffff:127.0.0.1"]);
export const PROXY_HEADERS = [
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-real-ip",
    "cf-connecting-ip",
];
export const CONFIG_BOUNDS = {
    maxPlayers: [2, 8],
    turnTimeout: [10, 120],
    blindSize: [0, 200],
    minRaise: [1, 200],
    startingChips: [100, 10000],
    specialCardLimit: [0, 10],
    roundLimit: [1, 100],
    maxBetMultiplier: [5, 55],
};
export function isValidPlayerActionPayload(data) {
    return (typeof data === "object" &&
        data !== null &&
        !Array.isArray(data) &&
        typeof data.type === "string");
}
export function isError(value) {
    return "responseType" in value;
}
export function clamp(value, min, max) {
    return Math.min(Math.max(value, min), max);
}
export function clampValue(value, boundName) {
    if (typeof value !== "number" || Number.isNaN(value))
        return undefined;
    const bounds = CONFIG_BOUNDS[boundName];
    if (!bounds)
        return value;
    return clamp(value, bounds[0], bounds[1]);
}
export function computeAnimationBudgetMs(eventCount = 0) {
    return Math.min(MAX_TOTAL_ANIMATION_BUDGET_MS, BASE_ANIMATION_BUDGET_MS + Math.max(0, eventCount) * PER_EVENT_ANIMATION_BUDGET_MS);
}
export function sanitizeAndValidatePlayerName(inputName) {
    if (typeof inputName !== "string")
        return null;
    for (let i = 0; i < inputName.length; i++) {
        const code = inputName.charCodeAt(i);
        if (code < 32 || code > 255 || code === 127) {
            return null;
        }
    }
    const sanitized = inputName.trim().replace(/ +/g, ' ');
    if (sanitized.length < 3 || sanitized.length > 12) {
        return null;
    }
    return sanitized;
}
export function getCompleteConfig(config) {
    try {
        const parsedConfig = (typeof config === "string" ? JSON.parse(config) : config);
        if (!parsedConfig || typeof parsedConfig !== "object")
            return undefined;
        const gameConfig = {
            maxPlayers: typeof parsedConfig.maxPlayers === "number" ? parsedConfig.maxPlayers : 4,
            blindSize: typeof parsedConfig.blindSize === "number" ? parsedConfig.blindSize : 20,
            minRaise: typeof parsedConfig.minRaise === "number" ? parsedConfig.minRaise : 10,
            startingChips: typeof parsedConfig.startingChips === "number" ? parsedConfig.startingChips : 1000,
            specialCardLimit: typeof parsedConfig.specialCardLimit === "number" ? parsedConfig.specialCardLimit : 5,
            deckType: typeof parsedConfig.deckType === "string" ? parsedConfig.deckType : "standard",
            turnTimeout: typeof parsedConfig.turnTimeout === "number" ? parsedConfig.turnTimeout : 40,
            isPrivate: typeof parsedConfig.isPrivate === "boolean" ? parsedConfig.isPrivate : false,
            roundLimit: typeof parsedConfig.roundLimit === "number" ? parsedConfig.roundLimit : 30,
            maxBetMultiplier: typeof parsedConfig.maxBetMultiplier === "number" ? parsedConfig.maxBetMultiplier : 15,
        };
        return gameConfig;
    }
    catch {
        return undefined;
    }
}
export function buildPlayerList(players) {
    return players.map((player) => {
        if (player.isBot) {
            return { type: "bot", id: player.id, aiType: player.botType || "Smart" };
        }
        return { type: "human", id: player.id };
    });
}
export function normalizeEngineConfig(roomConfig, players, rngSeed) {
    const blindSize = clampValue(roomConfig.blindSize, "blindSize") ?? roomConfig.blindSize;
    const minRaise = clampValue(roomConfig.minRaise, "minRaise") ?? roomConfig.minRaise;
    const startingChips = clampValue(roomConfig.startingChips, "startingChips") ?? roomConfig.startingChips;
    const rawMaxBetMultiplier = clampValue(roomConfig.maxBetMultiplier, "maxBetMultiplier") ?? roomConfig.maxBetMultiplier;
    const maxBetBound = CONFIG_BOUNDS.maxBetMultiplier?.[1] ?? 55;
    const maxBetMultiplier = (rawMaxBetMultiplier >= maxBetBound || rawMaxBetMultiplier === 0) ? 0 : rawMaxBetMultiplier;
    return {
        players,
        rngSeed,
        blindSize,
        minRaise,
        startingChips,
        specialCardLimit: roomConfig.specialCardLimit,
        deckType: roomConfig.deckType,
        maxPlayers: roomConfig.maxPlayers,
        roundLimit: roomConfig.roundLimit,
        maxBetMultiplier,
    };
}
export function viewableEvents(viewerId, events = []) {
    return events.filter((event) => !event.private || event.actorId === viewerId);
}
export function extractHostname(hostHeader) {
    const trimmed = hostHeader.trim().toLowerCase();
    if (trimmed.startsWith("[")) {
        const closeIdx = trimmed.indexOf("]");
        return closeIdx !== -1 ? trimmed.slice(0, closeIdx + 1) : trimmed;
    }
    return trimmed.split(":")[0] || "";
}
export function checkLocalConsoleAllowed({ nodeEnv, headers, remoteAddress, }) {
    if (nodeEnv === "production") {
        return false;
    }
    for (const proxyHeader of PROXY_HEADERS) {
        if (headers[proxyHeader]) {
            return false;
        }
    }
    const normalizedAddr = (remoteAddress || "").trim().toLowerCase();
    if (!LOOPBACK_IPS.has(normalizedAddr)) {
        return false;
    }
    const hostHeader = typeof headers.host === "string" ? extractHostname(headers.host) : "";
    if (!LOOPBACK_HOSTS.has(hostHeader)) {
        return false;
    }
    if (typeof headers.origin === "string" && headers.origin.trim() !== "") {
        try {
            const originHostname = new URL(headers.origin).hostname.toLowerCase();
            if (!LOOPBACK_HOSTS.has(originHostname)) {
                return false;
            }
        }
        catch {
            return false;
        }
    }
    return true;
}
export function getActiveHumanIds(room, sessionMap) {
    const activeIds = new Set();
    for (const token of room.sessionTokens) {
        const session = sessionMap.get(token);
        if (!session)
            continue;
        const player = room.players.find(p => p.id === session.playerId);
        if (player && !player.isBot) {
            activeIds.add(player.id);
        }
    }
    return activeIds;
}
export function computeNextRoundVotePayload(room, sessionMap) {
    const activeHumanIds = getActiveHumanIds(room, sessionMap);
    for (const voterId of Array.from(room.nextRoundVotes)) {
        if (!activeHumanIds.has(voterId)) {
            room.nextRoundVotes.delete(voterId);
        }
    }
    const totalHumans = activeHumanIds.size;
    const required = Math.floor(totalHumans / 2) + 1;
    return {
        votedPlayerIds: Array.from(room.nextRoundVotes),
        required,
        totalHumans,
    };
}
//# sourceMappingURL=serverLogic.js.map