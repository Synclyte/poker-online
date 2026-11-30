import React from 'react';

export type CardView =
    | { visibility: "hidden" }
    | { visibility: "visible"; value: string };

export type PlayerAction =
    | { type: "raise"; amount: number }
    | { type: "fold" }
    | { type: "call" }
    | { type: "timeout" }
    | {
        type: "playSpecial";
        card: string;
        targetId?: number;
        cardIndex?: number;
        slotIndex?: number;
    }
    | {
        type: "discardSpecial";
        cardIndex: number;
    };

export type MoveAction =
    | { type: "action"; action: PlayerAction; betDelta?: number; roundBet?: number; totalBet?: number }
    | { type: "dealHole"; count: number }
    | { type: "removeHole"; index: number }
    | { type: "dealCommunity"; count: number }
    | { type: "removeCommunity"; index: number }
    | { type: "dealSpecial"; count: number; sourceSlot?: number }
    | {
        type: "revealCard";
        targetId: number;
        cardIndex: number;
    }
    | { type: "gainChips"; amount: number; afterShowdown?: boolean }
    | { type: "loseChips"; amount: number; targetSlot?: number }
    | { type: "swapBot" }
    | { type: "swapHuman" }
    | { type: "replaceCommunity"; index: number }
    | { type: "replaceHole"; index: number }
    | { type: "replaceSpecial"; index: number }
    | { type: "swapHands"; targetId: number }
    | { type: "draftSkippedFull" }
    | { type: "handSwapFailed" };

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
    maxBetMultiplier?: number;
}

export interface MoveEvent {
    actorId: number | null;
    action: MoveAction;
    private: boolean;
}

export interface PlayerState {
    id: number;
    chips: number;
    totalBet: number;
    roundBet: number;
    folded: boolean;
    acted: boolean;
    isTurn: boolean;
    isDealer: boolean;
    holeCards: (CardView | null)[];
    specialCards: (CardView | null)[];
    specialCardLimit?: number;
    saplingPayouts?: number[];
    vendingStock?: number;
    recyclesRemaining?: number;
    handType: string;
}

export interface GameStateData {
    roundName: string;
    communityCards: CardView[];
    pots: number[];
    roundBetSum: number;
    overallSum: number;
    highestBet: number;
    deckCards: number;
    winningHandType: string;
    players: PlayerState[];
    modifiers: unknown[];
    modifierVars: {
        potMult: number;
        anteMult: number;
        gambleSuccessChance?: number;
        lastPlayedConsumable?: string | null;
    };
    gamesPlayed?: number;
    maxBet?: number | null;
    winnerDraftOptions?: string[] | null;
    winnerDraftPendingPlayers?: number[];
}

export interface MoveResult {
    events: MoveEvent[];
    gameState: GameStateData;
}

export interface PlayerLobbyInfo {
    id: number;
    name: string;
    isHost: boolean;
    isBot: boolean;
}

export interface Particle {
    x: number;
    y: number;
    startX: number;
    startY: number;
    endX: number;
    endY: number;
    startTime: number;
    duration: number;
    type: number;
    isCircle?: boolean;
}

export interface ChipImageInfo {
    ref: React.RefObject<HTMLImageElement | null>;
    size: number;
}

export type SpecialCardRarity = "common" | "uncommon" | "rare" | "legendary";

export interface SpecialCardInfo {
    label: string;
    description: string;
    target: "none" | "selfCard" | "selfOrCommunityCard" | "other" | "otherCard" | "communityCard";
    rarity: SpecialCardRarity;
    imgSrc?: string;
    requiresTargetIndex?: boolean;
    isHeld?: boolean;
    isUsableHeld?: boolean;
}

export interface ActiveModifierInfo {
    id: string;
    name: string;
    description: string;
    duration: string;
    imgSrc: string;
    isHeld?: boolean;
}
