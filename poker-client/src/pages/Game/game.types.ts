import type React from 'react';

export type SpecialCardRarity = "common" | "uncommon" | "rare" | "legendary";

export type SpecialCardTarget =
    | "none"
    | "selfCard"
    | "communityCard"
    | "selfOrCommunityCard"
    | "opponentCard"
    | "opponentPlayer";

export type PlayAnimation = "center" | "click" | "none";

export type RoundName =
    | "room"
    | "preround"
    | "preflop"
    | "flop"
    | "turn"
    | "river"
    | "winnerdraft"
    | "showdown"
    | "gameover";

export interface SpecialCardMetadata {
    id: string;
    label: string;
    description: string;
    advancedDescription?: string;
    tags?: string[];
    rarity: SpecialCardRarity;
    target: SpecialCardTarget;
    isHeld: boolean;
    isUsableHeld: boolean;
    playAnimation: PlayAnimation;
}

export interface WinnerDraftOption {
    id: string;
    description?: string;
    advancedDescription?: string;
}

export interface WireActiveModifierView {
    id: string;
    name: string;
    description: string;
    duration: string;
    icon: string;
    isHeld: boolean;
    clearsOnHandEnd: boolean;
    isPersonal?: boolean;
}

export interface ViewerTurnActions {
    canRaise: boolean;
    callCost: number;
    minRaise: number;
    maxRaise: number;
    effectiveMinRaise: number;
    specialCardsUsable: boolean[];
    specialCardsRecyclable: boolean[];
}

export type CardView =
    | { visibility: "hidden" }
    | { visibility: "visible"; value: string; description?: string; advancedDescription?: string };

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
    | { type: "dealHole"; count: number; publicCards?: CardView[] }
    | { type: "dealCommunity"; count: number; cards?: CardView[]; street?: RoundName }
    | { type: "removeCommunity"; index: number }
    | { type: "dealSpecial"; count: number; sourceSlot?: number }
    | {
        type: "revealCard";
        targetId: number;
        cardIndex: number;
        publicCard?: CardView;
    }
    | { type: "gainChips"; amount: number; afterShowdown?: boolean }
    | { type: "loseChips"; amount: number; targetSlot?: number }
    | { type: "swapBot" }
    | { type: "swapHuman" }
    | { type: "replaceCommunity"; index: number; card?: CardView }
    | { type: "replaceHole"; index: number; publicCard?: CardView }
    | { type: "replaceSpecial"; index: number }
    | { type: "swapHands"; targetId: number }
    | { type: "draftSkippedFull" }
    | { type: "handSwapFailed" }
    | { type: "playerFolded" }
    | { type: "syncModifiers"; modifiers: WireActiveModifierView[] }
    | { type: "addPot"; amount: number };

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
    handType: string;
    turnActions?: ViewerTurnActions;
}

export interface GameStateData {
    roundName: RoundName;
    communityCards: CardView[];
    pots: number[];
    roundBetSum: number;
    overallSum: number;
    highestBet: number;
    deckCards: number;
    winningHandType: string;
    players: PlayerState[];
    modifiers: WireActiveModifierView[];
    gamesPlayed?: number;
    isEndless?: boolean;
    canContinueEndless?: boolean;
    maxBet?: number | null;
    winnerDraftOptions?: WinnerDraftOption[] | null;
    winnerDraftPendingPlayers?: number[];
    referencedCardDescriptions?: Record<string, string>;
}

export interface MoveResult {
    batchId?: number;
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

export interface SpecialCardInfo {
    label: string;
    description: string;
    advancedDescription?: string;
    tags?: string[];
    target: SpecialCardTarget;
    rarity: SpecialCardRarity;
    imgSrc?: string;
    isHeld: boolean;
    isUsableHeld: boolean;
    playAnimation: PlayAnimation;
}

export interface ActiveModifierInfo {
    id: string;
    name: string;
    description: string;
    duration: string;
    imgSrc: string;
    isHeld?: boolean;
    rarity?: SpecialCardRarity;
}
