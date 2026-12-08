import { Server } from 'socket.io';
import { type RoomData, type RoomDraftTimer, type RoomTurnTimer, type SessionData } from './serverLogic.js';
export interface CreatePokerServerOptions {
    disconnectGraceMs?: number | undefined;
    earlyLeaveTimeoutMs?: number | undefined;
    playerLeaveTimeoutMs?: number | undefined;
    draftTimeoutMs?: number | undefined;
    turnTimeoutMsOverride?: number | undefined;
    animationBudgetMsOverride?: number | undefined;
    generateRoomId?: (() => string) | undefined;
    rngSeed?: (() => number) | undefined;
    quiet?: boolean | undefined;
}
export declare function createPokerServer(options?: CreatePokerServerOptions): {
    app: import("express-serve-static-core").Express;
    httpServer: import("node:http").Server<typeof import("node:http").IncomingMessage, typeof import("node:http").ServerResponse>;
    io: Server<import("socket.io").DefaultEventsMap, import("socket.io").DefaultEventsMap, import("socket.io").DefaultEventsMap, any>;
    close: () => Promise<void>;
    getState: () => {
        roomMap: Map<string, RoomData>;
        sessionMap: Map<string, SessionData>;
        socketSessionMap: Map<string, string>;
        roomTurnTimers: Map<string, RoomTurnTimer>;
        roomDraftTimers: Map<string, RoomDraftTimer>;
    };
};
//# sourceMappingURL=server.d.ts.map