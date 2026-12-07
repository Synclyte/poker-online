import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { useSocket } from '../../context/socketcontext';
import { useToast } from '../../context/toastcontext';
import { PixelBox } from '../../components/PixelBox/pixelbox';
import styles from './game.module.css';
import { NumberSetting } from '../../components/NumberSetting/numbersetting';
import { soundManager } from '../../utils/sound';
import { getAssetUrl } from '../../utils/assets';

import {
    CardView,
    GameConfig,
    MoveEvent,
    GameStateData,
    MoveResult,
    PlayerAction,
    PlayerLobbyInfo,
    PlayerState,
    Particle,
    ChipImageInfo,
    ActiveModifierInfo,
    WireActiveModifierView,
} from './game.types';
import {
    PlayingCard,
    SpecialCard,
    SpecialCardMeta,
    CardFaces,
    getSpecialCardInfo,
    getSpecialCardImageUrl,
} from '../../components/Card/card';
import { EndGameModal } from '../../components/EndGameModal/endgamemodal';
import { WinnerDraftModal } from '../../components/WinnerDraftModal/winnerdraftmodal';
import { ActiveModifiers } from '../../components/ActiveModifiers/activemodifiers';
import { GameHeader } from '../../components/GameHeader/gameheader';
import { Chat } from '../../components/Chat/chat';
import { CardSlotBar } from '../../components/CardSlotBar/cardslotbar';

const HIDDEN_CARD: CardView = { visibility: "hidden" };

type SpecialUseOverlayPhase = "moveSelf" | "dissolveFaceUp" | "moveOther" | "flipReveal" | "dissolveFlipped";

interface SpecialUseOverlayState {
    id: number;
    cardValue: string;
    isSelf: boolean;
    startX: number;
    startY: number;
    endX: number;
    endY: number;
    phase: SpecialUseOverlayPhase;
}

const OVERLAY_PHASE_CLASS: Record<SpecialUseOverlayPhase, string> = {
    moveSelf: styles.animMoveSelf,
    dissolveFaceUp: styles.animDissolveFaceUp,
    moveOther: styles.animMoveOther,
    flipReveal: styles.animFlipReveal,
    dissolveFlipped: styles.animDissolveFlipped,
};

const isEndRound = (r?: string) => r === "showdown" || r === "winnerdraft";
const isInactiveRound = (r?: string) => r === "preround" || r === "room" || r === "gameover";
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const nextFrame = () => new Promise<void>(resolve => requestAnimationFrame(() => resolve()));

const resolvePlayerPlaceholders = (text: string, playerMap: Map<number, PlayerLobbyInfo>): string =>
    text.replace(/\[\[player:(\d+)\]\]/g, (_match, rawId) => {
        const id = Number(rawId);
        return playerMap.get(id)?.name || `Player ${id}`;
    });

function updatePlayerInState(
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

function updatePlayerCardsInState(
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

function updateCommunityCardsInState(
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

const readCssVar = (name: string, fallback: number) => {
    const varName = name.startsWith("--") ? name : `--${name}`;
    const raw = getComputedStyle(document.documentElement).getPropertyValue(varName);
    const parsed = parseFloat(raw);
    return Number.isFinite(parsed) ? parsed : fallback;
};

// animation timings, derived from css
const timing = {
    betChipAdded: readCssVar("--anim-betchip-add-ms", 100),
    flip: readCssVar("--anim-flip-ms", 450),
    deal: readCssVar("--anim-deal-ms", 320),
    dissolve: readCssVar("--anim-dissolve-ms", 500),
    showdown: readCssVar("--anim-showdown-delay-ms", 650),
    specialMove: readCssVar("--anim-special-move-ms", 450),
    specialPause: readCssVar("--anim-special-pause-ms", 200),
    specialRevealPause: readCssVar("--anim-special-reveal-pause-ms", 450),
    check: readCssVar("--anim-check-ms", 350),
    fold: readCssVar("--anim-fold-ms", 300),
    botTurnDelay: readCssVar("--anim-bot-turn-delay-ms", 450),
    botActionDelay: readCssVar("--anim-bot-action-delay-ms", 300),
};

const computedStyles = getComputedStyle(document.documentElement);
const boxBorderColour = computedStyles.getPropertyValue('--border-colour').trim() || "#dcdcdc";

export function Game() {
    const { roomId } = useParams<{ roomId: string }>();
    const { socket, isConnected, catalogVersion } = useSocket();
    void catalogVersion;
    const { showToast } = useToast();
    const navigate = useNavigate();

    const [isAnimating, setIsAnimating] = useState(false);

    const [config, setConfig] = useState<GameConfig | null>(null);
    const configRef = useRef<GameConfig | null>(null);
    useEffect(() => {
        configRef.current = config;
    }, [config]);

    const [myId, setMyId] = useState<number | null>(null);
    const myIdRef = useRef<number | null>(null);

    useEffect(() => {
        myIdRef.current = myId;
    }, [myId]);
    const [gameState, setGameState] = useState<GameStateData | null>(null);
    const [lobbyPlayers, setLobbyPlayers] = useState<PlayerLobbyInfo[]>([]);
    const lobbyPlayersRef = useRef<PlayerLobbyInfo[]>([]);
    useEffect(() => {
        lobbyPlayersRef.current = lobbyPlayers;
    }, [lobbyPlayers]);
    const [raiseAmount, setRaiseAmount] = useState<number>(10);

    const [selectedSpecialTarget, setSelectedSpecialTarget] = useState<number | null>(null);
    const [selectedSpecialCardIndex, setSelectedSpecialCardIndex] = useState<number | null>(null);
    const selectedSpecialCardIndexRef = useRef<number | null>(null);
    useEffect(() => {
        selectedSpecialCardIndexRef.current = selectedSpecialCardIndex;
    }, [selectedSpecialCardIndex]);
    const [selectedTargetCardIndex, setSelectedTargetCardIndex] = useState<number | null>(null);
    const [hoveredSpecialIndex, setHoveredSpecialIndex] = useState<number | null>(null);
    const [specialUseOverlay, setSpecialUseOverlay] = useState<SpecialUseOverlayState | null>(null);
    const specialOverlaySeqRef = useRef(0);

    const [turnTimeRemaining, setTurnTimeRemaining] = useState<number | null>(null);
    const turnTimerIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
    const turnDeadlineRef = useRef<number | null>(null);
    const activeTurnPlayerIdRef = useRef<number | null>(null);
    const roundNameRef = useRef<string | null>(null);
    const gamesPlayedRef = useRef<number | null>(null);
    const [turnStateTick, setTurnStateTick] = useState<number>(0);

    const [draftTimeRemaining, setDraftTimeRemaining] = useState<number | null>(null);
    const draftTimerIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
    const draftDeadlineRef = useRef<number | null>(null);
    const [draftStateTick, setDraftStateTick] = useState<number>(0);
    const [nextRoundVotes, setNextRoundVotes] = useState<{
        votedPlayerIds: number[];
        required: number;
        totalHumans: number;
    }>({ votedPlayerIds: [], required: 1, totalHumans: 1 });

    const specialDeckRef = useRef<HTMLDivElement | null>(null);

    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const activeParticlesRef = useRef<Particle[]>([]);
    const animFrameRef = useRef<number | null>(null);
    const startChipLoopRef = useRef<(() => void) | null>(null);
    const chipImage1 = useRef<HTMLImageElement | null>(null);
    const chipImage10 = useRef<HTMLImageElement | null>(null);
    const chipImage25 = useRef<HTMLImageElement | null>(null);
    const chipImage50 = useRef<HTMLImageElement | null>(null);
    const chipImage250 = useRef<HTMLImageElement | null>(null);
    const chipImage1000 = useRef<HTMLImageElement | null>(null);
    const chipImageDict = useRef<{ [key: number]: ChipImageInfo }>(null);

    const seatRefs = useRef<{ [key: number]: HTMLDivElement | null }>({});

    const eventQueueRef = useRef<{ events: MoveEvent[]; nextState: GameStateData }[]>([]);
    const gameStateRef = useRef<GameStateData | null>(gameState);
    const isProcessingQueue = useRef<boolean>(false);
    const isMountedRef = useRef<boolean>(true);
    const lastPlayedSpecialSlotIndexRef = useRef<number | null>(null);
    const lastProcessedBatchIdRef = useRef<number | null>(null);

    const isBotActor = (actorId: number | null): boolean => {
        if (actorId === null) return false;
        const lobbyPlayer = lobbyPlayersRef.current.find(p => p.id === actorId);
        if (lobbyPlayer) return lobbyPlayer.isBot;
        const currentMyId = myIdRef.current ?? myId;
        return currentMyId !== null && actorId !== currentMyId;
    };

    useEffect(() => {
        isMountedRef.current = true;
        return () => {
            isMountedRef.current = false;
        };
    }, []);

    const feltRef = useRef<HTMLDivElement | null>(null);
    const centerBoardRef = useRef<HTMLDivElement | null>(null);
    const deckRef = useRef<HTMLDivElement | null>(null);
    const potRef = useRef<HTMLDivElement | null>(null);

    const meInGame = gameState?.players.find(p => p.id === myId);
    const meInLobby = lobbyPlayers.find(p => p.id === myId);
    const isHost = meInLobby?.isHost || false;

    const cardInnerRefs = useRef<Record<string, HTMLDivElement | null>>({});
    const holeSlotRefs = useRef<Record<string, HTMLDivElement | null>>({});
    const specialSlotRefs = useRef<Record<number, HTMLDivElement | null>>({});

    const cardInnerRefCallbacks = useRef<Map<string, (el: HTMLDivElement | null) => void>>(new Map());
    const holeSlotRefCallbacks = useRef<Map<string, (el: HTMLDivElement | null) => void>>(new Map());
    const specialSlotRefCallbacks = useRef<Map<number, (el: HTMLDivElement | null) => void>>(new Map());
    const seatRefCallbacks = useRef<Map<number, (el: HTMLDivElement | null) => void>>(new Map());

    const getCardInnerRef = useCallback((key: string) => {
        let cb = cardInnerRefCallbacks.current.get(key);
        if (!cb) {
            cb = (el: HTMLDivElement | null) => {
                cardInnerRefs.current[key] = el;
            };
            cardInnerRefCallbacks.current.set(key, cb);
        }
        return cb;
    }, []);

    const getHoleSlotRef = useCallback((key: string) => {
        let cb = holeSlotRefCallbacks.current.get(key);
        if (!cb) {
            cb = (el: HTMLDivElement | null) => {
                holeSlotRefs.current[key] = el;
            };
            holeSlotRefCallbacks.current.set(key, cb);
        }
        return cb;
    }, []);

    const getSpecialSlotRef = useCallback((index: number) => {
        let cb = specialSlotRefCallbacks.current.get(index);
        if (!cb) {
            cb = (el: HTMLDivElement | null) => {
                specialSlotRefs.current[index] = el;
            };
            specialSlotRefCallbacks.current.set(index, cb);
        }
        return cb;
    }, []);

    const getSeatRef = useCallback((playerId: number) => {
        let cb = seatRefCallbacks.current.get(playerId);
        if (!cb) {
            cb = (el: HTMLDivElement | null) => {
                seatRefs.current[playerId] = el;
            };
            seatRefCallbacks.current.set(playerId, cb);
        }
        return cb;
    }, []);

    const applyState = useCallback((state: GameStateData) => {
        if (!isMountedRef.current) return;
        gameStateRef.current = state;
        setGameState(state);
    }, []);

    const patchCurrentState = useCallback((updater: (prev: GameStateData) => GameStateData): GameStateData | null => {
        const current = gameStateRef.current;
        if (!current) return null;
        const next = updater(current);
        if (next !== current) {
            applyState(next);
        }
        return next;
    }, [applyState]);

    const lastCountdownSecondRef = useRef<number | null>(null);
    const [leaveGameText, setLeaveGameText] = useState<string>(() => (
        typeof window !== "undefined" && window.innerWidth >= 600 ? "Leave Game" : "Quit"
    ));

    const selectedSpecialCard = selectedSpecialCardIndex === null ? null
        : meInGame?.specialCards[selectedSpecialCardIndex] ?? null;

    const selectedSpecialCardValue = selectedSpecialCard?.visibility === "visible"
        ? selectedSpecialCard.value : null;

    // image-related structs and functions
    // structured this way such that new chip sizes do not require
    // significant modification to any other functions
    const imageDict = {
        1: { ref: chipImage1, size: 24 },
        10: { ref: chipImage10, size: 32 },
        25: { ref: chipImage25, size: 40 },
        50: { ref: chipImage50, size: 52 },
        250: { ref: chipImage250, size: 64 },
        1000: { ref: chipImage1000, size: 80 },
    }
    const getChipCounts = (rawAmount: number) => {
        const safeAmount = Math.max(0, Math.floor(rawAmount));
        let remainingChips = safeAmount;

        let thousands = Math.max(0, Math.floor((remainingChips - 10000) / Math.max(1000, 1400 - safeAmount / 250)));
        remainingChips -= thousands * 1000;

        let twoHundredFifties = Math.max(0, Math.floor((remainingChips - 1500) / Math.max(250, 320 - safeAmount / 200)));
        remainingChips -= twoHundredFifties * 250;

        let fifties = Math.max(0, Math.floor((remainingChips - 200) / Math.max(50, 70 - safeAmount / 75)));
        remainingChips -= fifties * 50;

        let twentyFives = Math.max(0, Math.floor((remainingChips - 100) / Math.max(25, 40 - safeAmount / 75)));
        remainingChips -= twentyFives * 25;

        let tens = Math.floor(remainingChips / 10);
        remainingChips -= tens * 10;

        let ones = remainingChips;

        const SOFT_CAP = 170;
        const HARD_CAP = 250;
        const rawTotal = ones + tens + twentyFives + fifties + twoHundredFifties + thousands;

        if (rawTotal > SOFT_CAP) {
            const excess = rawTotal - SOFT_CAP;
            const targetTotal = Math.min(
                HARD_CAP,
                Math.round(SOFT_CAP + (HARD_CAP - SOFT_CAP) * (excess / (excess + 300)))
            );
            const lowerTotal = ones + tens + twentyFives + fifties + twoHundredFifties;

            if (lowerTotal < targetTotal) {
                thousands = targetTotal - lowerTotal;
            } else {
                const scale = targetTotal / Math.max(1, lowerTotal);
                ones = Math.floor(ones * scale);
                tens = Math.floor(tens * scale);
                twentyFives = Math.floor(twentyFives * scale);
                fifties = Math.floor(fifties * scale);
                twoHundredFifties = Math.floor(twoHundredFifties * scale);
                thousands = Math.max(0, targetTotal - (ones + tens + twentyFives + fifties + twoHundredFifties));
            }
        }

        return {
            1: ones,
            10: tens,
            25: twentyFives,
            50: fifties,
            250: twoHundredFifties,
            1000: thousands,
        };
    }
    const loadImg = (ref: React.RefObject<HTMLImageElement | null>, src: string) => {
        const img = new Image();
        img.src = src;
        img.onload = () => {
            ref.current = img;
        }
    }
    useEffect(() => {
        loadImg(chipImage1, getAssetUrl('/src/assets/chips/chip1.png'));
        loadImg(chipImage10, getAssetUrl('/src/assets/chips/chip10.png'));
        loadImg(chipImage25, getAssetUrl('/src/assets/chips/chip25.png'));
        loadImg(chipImage50, getAssetUrl('/src/assets/chips/chip50.png'));
        loadImg(chipImage250, getAssetUrl('/src/assets/chips/chip250.png'));
        loadImg(chipImage1000, getAssetUrl('/src/assets/chips/chip1000.png'));
        chipImageDict.current = imageDict;
    }, []);

    useEffect(() => {
        gameStateRef.current = gameState;
    }, [gameState]);

    useEffect(() => {
        if (config && raiseAmount === 10) {
            setRaiseAmount(config.minRaise);
        }
    }, [config]);

    useEffect(() => {
        document.title = "Poker? - In Game";
    }, []);

    useEffect(() => {
        const updateLeaveText = () => {
            setLeaveGameText(window.innerWidth >= 600 ? "Leave Game" : "Quit");
        };
        updateLeaveText();
        window.addEventListener("resize", updateLeaveText);
        return () => window.removeEventListener("resize", updateLeaveText);
    }, []);

    // chip flying animation handler 
    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas) return;

        const ctx = canvas.getContext('2d');
        if (!ctx) return;

        const resizeCanvas = () => {
            canvas.width = canvas.clientWidth;
            canvas.height = canvas.clientHeight;
        };

        resizeCanvas();
        window.addEventListener('resize', resizeCanvas);

        const render = (timestamp: number) => {
            ctx.clearRect(0, 0, canvas.width, canvas.height);

            const particles = activeParticlesRef.current;
            const imgDict = chipImageDict.current;
            if (imgDict && particles.length > 0) {
                particles.sort((a, b) => b.type - a.type);

                for (let i = particles.length - 1; i >= 0; i--) {
                    const p = particles[i];
                    const elapsed = timestamp - p.startTime;
                    if (elapsed < 0) continue;

                    const progress = Math.min(1, elapsed / p.duration);
                    const ease = p.isCircle
                        ? progress * (1.5 - 0.5 * progress)
                        : 1 - (1 - progress) * (1 - progress);

                    const currentX = p.startX + (p.endX - p.startX) * ease;
                    const currentY = p.startY + (p.endY - p.startY) * ease;
                    const chipImg = imgDict[p.type];

                    if (chipImg) {
                        const growFraction = p.isCircle ? 0.32 : 0.2;
                        let currentScale = 1;
                        if (progress < growFraction) {
                            currentScale = progress / growFraction;
                        } else if (progress > 0.7) {
                            currentScale = 1 - (1 / 0.3) * (progress - 0.7);
                        }
                        const chipSize = chipImg.size * currentScale;

                        if (chipSize > 0.5 && chipImg.ref.current) {
                            ctx.drawImage(
                                chipImg.ref.current,
                                currentX - chipSize / 2,
                                currentY - chipSize / 2,
                                chipSize,
                                chipSize
                            );
                        }
                    }

                    if (progress >= 1) {
                        particles.splice(i, 1);
                    }
                }
            }

            if (particles.length > 0) {
                animFrameRef.current = requestAnimationFrame(render);
            } else {
                animFrameRef.current = null;
            }
        };

        const startLoop = () => {
            if (animFrameRef.current === null) {
                animFrameRef.current = requestAnimationFrame(render);
            }
        };
        startChipLoopRef.current = startLoop;
        if (activeParticlesRef.current.length > 0) {
            startLoop();
        }

        return () => {
            window.removeEventListener('resize', resizeCanvas);
            startChipLoopRef.current = null;
            if (animFrameRef.current !== null) {
                cancelAnimationFrame(animFrameRef.current);
                animFrameRef.current = null;
            }
        };
    }, []);

    useEffect(() => {
        if (selectedSpecialCardIndex !== null && meInGame?.specialCards[selectedSpecialCardIndex]?.visibility !== "visible") {
            setSelectedSpecialCardIndex(null);
            setSelectedSpecialTarget(null);
            setSelectedTargetCardIndex(null);
        }
    }, [meInGame?.specialCards, selectedSpecialCardIndex]);

    const spawnChipStream = (start: string, end: string, rawAmount: number, returnFullDuration: boolean = false) => {
        const canvas = canvasRef.current;
        if (!canvas || rawAmount <= 0) return 0;

        // string -> position lookup for relevant targets (pot + players + special slots)
        const positionMap: Record<string, HTMLElement | null> = {
            'pot': potRef.current,
            ...Object.fromEntries(
                Object.entries(seatRefs.current).map(([id, elem]) => [`player-${id}`, elem])
            ),
            ...Object.fromEntries(
                Object.entries(specialSlotRefs.current).map(([slot, elem]) => [`special-slot-${slot}`, elem])
            ),
        };

        const startElem = positionMap[start];
        const endElem = positionMap[end] ?? (
            end.startsWith("special-slot-")
                ? (document.querySelector(`[data-slot-attr="special-${end.slice("special-slot-".length)}"]`) as HTMLElement | null)
                : null
        );

        if (!startElem || !endElem) return 0;

        const canvasRect = canvas.getBoundingClientRect();
        const startRect = startElem.getBoundingClientRect();
        const endRect = endElem.getBoundingClientRect();

        const scaleX = canvas.width / (canvasRect.width || 1);
        const scaleY = canvas.height / (canvasRect.height || 1);

        const startX = ((startRect.left + startRect.width / 2) - canvasRect.left) * scaleX;
        const startY = ((startRect.top + startRect.height / 2) - canvasRect.top) * scaleY;

        const endX = ((endRect.left + endRect.width / 2) - canvasRect.left) * scaleX;
        const endY = ((endRect.top + endRect.height / 2) - canvasRect.top) * scaleY;

        const chipCounts = getChipCounts(rawAmount);
        // chip delay - calculated from total number of chips. determines animation time
        const chipDelay = Math.pow(Object.values(chipCounts).reduce((sum, val) => sum + val, 0), 0.7);
        // full formula - uses chipdelay alongside the progress fraction (0-1) to determine exact starting time of chip
        const delayFormula = (frac: number) => { return frac * chipDelay * 70 };
        const now = performance.now();
        let maxEndMs = 0;

        const addChips = (type: number, count: number) => {
            for (let i = 0; i < count; i++) {
                const jitterX = (Math.random() - 0.5) * Math.min(chipDelay ** 1.5, 80);
                const jitterY = (Math.random() - 0.5) * Math.min(chipDelay ** 1.5, 80);
                const startOffset = delayFormula((i + 0.5) / count);
                const duration = 450 + Math.random() * 150;
                maxEndMs = Math.max(maxEndMs, startOffset + duration);

                activeParticlesRef.current.push({
                    x: startX + jitterX,
                    y: startY + jitterY,
                    startX: startX + jitterX,
                    startY: startY + jitterY,
                    endX: endX + jitterX / 2,
                    endY: endY + jitterY / 2,
                    // 0.5 added to center particle spawn times
                    startTime: now + startOffset,
                    duration,
                    type
                });
            }
        }

        for (let [type, count] of Object.entries(chipCounts)) {
            addChips(+type, count);
        }
        startChipLoopRef.current?.();

        const totalChips = Object.values(chipCounts).reduce((sum, val) => sum + val, 0);
        const streamDurationMs = delayFormula(1) + 450;
        soundManager.playChipStreamSFX(totalChips, streamDurationMs);

        return returnFullDuration ? maxEndMs : delayFormula(1);
    };

    const spawnCircleChipStream = (
        playerId: number,
        rawAmount: number,
        direction: "in" | "out",
        returnFullDuration: boolean = false
    ) => {
        const canvas = canvasRef.current;
        const seatElem = seatRefs.current[playerId];
        if (!canvas || !seatElem || rawAmount <= 0) return 0;

        const canvasRect = canvas.getBoundingClientRect();
        const seatRect = seatElem.getBoundingClientRect();

        const scaleX = canvas.width / (canvasRect.width || 1);
        const scaleY = canvas.height / (canvasRect.height || 1);

        const centerX = ((seatRect.left + seatRect.width / 2) - canvasRect.left) * scaleX;
        const centerY = ((seatRect.top + seatRect.height / 2) - canvasRect.top) * scaleY;

        const chipCounts = getChipCounts(rawAmount);
        const chipTypes: number[] = [];
        for (const [type, count] of Object.entries(chipCounts)) {
            for (let i = 0; i < count; i++) {
                chipTypes.push(+type);
            }
        }

        const totalChips = chipTypes.length;
        if (totalChips === 0) return 0;

        for (let i = totalChips - 1; i > 0; i--) {
            const j = Math.floor(Math.random() * (i + 1));
            [chipTypes[i], chipTypes[j]] = [chipTypes[j], chipTypes[i]];
        }

        const chipDelay = Math.pow(totalChips, 0.7);
        const delayFormula = (frac: number) => frac * chipDelay * 56;
        const now = performance.now();

        const avgScale = (scaleX + scaleY) / 2;
        const seatHalfDiag = Math.hypot(seatRect.width / 2, seatRect.height / 2);
        const baseRadius = (seatHalfDiag + Math.max(95, seatHalfDiag * 0.65)) * avgScale;
        const startAngleOffset = Math.random() * Math.PI * 2;

        let maxEndMs = 0;

        for (let k = 0; k < totalChips; k++) {
            const angle = startAngleOffset + k * 2.39996323 + (Math.random() - 0.5) * 0.25;
            const radius = baseRadius + (Math.random() - 0.5) * 28 * avgScale;
            const outerX = centerX + Math.cos(angle) * radius;
            const outerY = centerY + Math.sin(angle) * radius;
            const innerX = centerX + (Math.random() - 0.5) * 14 * avgScale;
            const innerY = centerY + (Math.random() - 0.5) * 14 * avgScale;
            const startX = direction === "in" ? outerX : innerX;
            const startY = direction === "in" ? outerY : innerY;
            const endX = direction === "in" ? innerX : outerX;
            const endY = direction === "in" ? innerY : outerY;
            const startOffset = delayFormula((k + 0.5) / totalChips);
            const duration = 390 + Math.random() * 130;
            maxEndMs = Math.max(maxEndMs, startOffset + duration);

            activeParticlesRef.current.push({
                x: startX,
                y: startY,
                startX,
                startY,
                endX,
                endY,
                startTime: now + startOffset,
                duration,
                type: chipTypes[k],
                isCircle: true,
            });
        }
        startChipLoopRef.current?.();

        const streamDurationMs = delayFormula(1) + 420;
        soundManager.playChipStreamSFX(totalChips, streamDurationMs);

        return returnFullDuration ? maxEndMs : delayFormula(1);
    };

    const applyExternalChipDelta = (playerId: number, delta: number) => {
        if (delta === 0) return;
        patchCurrentState(prev =>
            updatePlayerInState(prev, playerId, p => ({
                ...p,
                chips: Math.max(0, p.chips + delta),
            }))
        );
    };

    // used for multi-event chains - updates the intermediate values such that animations appear to modify
    // actual values
    const updateIntermediateState = (
        playerId: number,
        playerChipDelta: number,
        targetRoundBet?: number,
        targetTotalBet?: number,
    ) => {
        patchCurrentState(prev => {
            let nextHighestBet = prev.highestBet || 0;
            let changed = false;
            const players = prev.players.map(p => {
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
            if (!changed) return prev;
            return {
                ...prev,
                overallSum: Math.max(prev.overallSum - playerChipDelta, 0),
                highestBet: nextHighestBet,
                players,
            };
        });
    };

    const resolveTargetElement = async (refKey: string, selectorFallback?: string): Promise<HTMLDivElement | null> => {
        let el: HTMLDivElement | null = cardInnerRefs.current[refKey] ?? null;
        if (!el && selectorFallback) {
            el = document.querySelector(selectorFallback) as HTMLDivElement | null;
        }
        if (!el) {
            await nextFrame();
            el = cardInnerRefs.current[refKey] ?? (selectorFallback ? (document.querySelector(selectorFallback) as HTMLDivElement | null) : null);
        }
        return el;
    };

    const resolveHoleCardElement = (playerId: number, cardIndex: number): HTMLDivElement | null =>
        cardInnerRefs.current[`hole-${playerId}-${cardIndex}`] ??
        (holeSlotRefs.current[`${playerId}:${cardIndex}`]?.querySelector(`.${styles.cardInner}`) as HTMLDivElement | null) ??
        (document.querySelector(`[data-hole-slot="${playerId}:${cardIndex}"] .${styles.cardInner}`) as HTMLDivElement | null);

    const triggerInPlaceAnimation = async (
        element: HTMLElement | null,
        source: HTMLElement | null,
        animClass: string,
        durationMs: number,
    ) => {
        if (!element) return;

        const targetRect = element.getBoundingClientRect();
        let sourceRect = source ? source.getBoundingClientRect() : null;

        if (!sourceRect || (sourceRect.left === 0 && sourceRect.top === 0 && sourceRect.width === 0)) {
            const fallbackSource = deckRef.current ?? specialDeckRef.current;
            if (fallbackSource) {
                sourceRect = fallbackSource.getBoundingClientRect();
            }
        }

        if (!sourceRect || (sourceRect.left === 0 && sourceRect.top === 0 && sourceRect.width === 0)) {
            const feltElem = feltRef.current ?? document.querySelector(`.${styles.pokerFelt}`);
            if (feltElem) {
                const feltRect = feltElem.getBoundingClientRect();
                sourceRect = new DOMRect(feltRect.left + feltRect.width / 2 - 31, feltRect.top + feltRect.height / 2 - 45, 62, 90);
            } else {
                sourceRect = new DOMRect(window.innerWidth / 2 - 31, window.innerHeight / 2 - 45, 62, 90);
            }
        }

        const dealX = Math.round((sourceRect.left + sourceRect.width / 2) - (targetRect.left + targetRect.width / 2));
        const dealY = Math.round((sourceRect.top + sourceRect.height / 2) - (targetRect.top + targetRect.height / 2));

        element.style.setProperty("--deal-x", `${dealX}px`);
        element.style.setProperty("--deal-y", `${dealY}px`);

        element.classList.remove(styles.animatingDeal, styles.animatingDissolve, styles.animatingFlip, styles.animatingFlipToBack);
        void element.offsetWidth;
        element.classList.add(animClass);

        await wait(durationMs);

        element.classList.remove(animClass);
        element.style.removeProperty("--deal-x");
        element.style.removeProperty("--deal-y");
    };

    const animateExternalChipGain = async (playerId: number, amount: number) => {
        if (amount <= 0) return;
        const delay = spawnCircleChipStream(playerId, amount, "in");
        await wait(delay + timing.betChipAdded);
        applyExternalChipDelta(playerId, amount);
    };

    const animateExternalChipLoss = async (playerId: number, amount: number, targetSlot?: number) => {
        if (amount <= 0) return;
        const waitForArrival = targetSlot !== undefined;
        const currentMyId = myIdRef.current ?? myId;
        if (playerId === currentMyId && targetSlot !== undefined) {
            const slotElem = specialSlotRefs.current[targetSlot] ??
                (document.querySelector(`[data-slot-attr="special-${targetSlot}"]`) as HTMLElement | null);
            if (slotElem && seatRefs.current[playerId]) {
                const delay = spawnChipStream(`player-${playerId}`, `special-slot-${targetSlot}`, amount, waitForArrival);
                await wait(delay + timing.betChipAdded);
                applyExternalChipDelta(playerId, -amount);
                return;
            }
        }
        const delay = spawnCircleChipStream(playerId, amount, "out", waitForArrival);
        await wait(delay + timing.betChipAdded);
        applyExternalChipDelta(playerId, -amount);
    };

    const playSpecialCardUseAnimation = async (actorId: number, cardValue: string, slotIndex?: number) => {
        const feltElem = feltRef.current ?? document.querySelector(`.${styles.pokerFelt}`);
        if (!feltElem) return;
        const feltRect = feltElem.getBoundingClientRect();
        const feltStyle = window.getComputedStyle(feltElem);
        const borderLeft = parseFloat(feltStyle.borderLeftWidth) || 0;
        const borderTop = parseFloat(feltStyle.borderTopWidth) || 0;

        const feltOriginX = feltRect.left + borderLeft;
        const feltOriginY = feltRect.top + borderTop;

        const currentMyId = myIdRef.current ?? myId;
        const isSelf = actorId === currentMyId;

        let slotElem: HTMLElement | null = null;
        let slotCardInnerElem: HTMLElement | null = null;
        let playedSlotIndex = isSelf
            ? (slotIndex ?? lastPlayedSpecialSlotIndexRef.current ?? selectedSpecialCardIndexRef.current)
            : null;
        if (isSelf) lastPlayedSpecialSlotIndexRef.current = null;

        if (isSelf && (playedSlotIndex === null || playedSlotIndex === undefined || playedSlotIndex < 0)) {
            const currentPlayer = gameStateRef.current?.players.find(p => p.id === actorId);
            if (currentPlayer) {
                const idx = currentPlayer.specialCards.findIndex(
                    c => c && c.visibility === "visible" && c.value && c.value === cardValue
                );
                if (idx !== -1) playedSlotIndex = idx;
            }
        }

        if (isSelf) {
            const targetSlotAttr = `special-${playedSlotIndex ?? 0}`;
            slotElem =
                specialSlotRefs.current[playedSlotIndex ?? 0] ??
                (document.querySelector(`[data-slot-attr="${targetSlotAttr}"]`) as HTMLElement | null) ??
                (document.querySelector(`[data-slot-attr^="special-"]`) as HTMLElement | null);
            slotCardInnerElem =
                cardInnerRefs.current[targetSlotAttr] ??
                (slotElem?.querySelector(`.${styles.cardInner}`) as HTMLElement | null) ??
                null;
        }

        const sampleElem = slotCardInnerElem ?? deckRef.current ?? specialDeckRef.current;
        const sampleRect = sampleElem?.getBoundingClientRect();
        const cardWidth = sampleRect && sampleRect.width > 0 ? sampleRect.width : 62;
        const cardHeight = sampleRect && sampleRect.height > 0 ? sampleRect.height : 90;

        const centerBoardElem = centerBoardRef.current ?? document.querySelector(`.${styles.centerBoard}`) ?? feltElem;
        const centerRect = centerBoardElem.getBoundingClientRect();

        const centerX = (centerRect.left + centerRect.width / 2) - feltOriginX;
        const centerY = (centerRect.top + centerRect.height / 2) - feltOriginY;

        const targetX = centerX - cardWidth / 2;
        const targetY = centerY - cardHeight / 2;

        let startX = targetX;
        let startY = targetY;

        if (isSelf && slotElem) {
            const slotRect = slotElem.getBoundingClientRect();
            const slotCenterX = (slotRect.left + slotRect.width / 2) - feltOriginX;
            const slotCenterY = (slotRect.top + slotRect.height / 2) - feltOriginY;

            startX = slotCenterX - cardWidth / 2;
            startY = slotCenterY - cardHeight / 2;
            if (slotCardInnerElem) {
                slotCardInnerElem.style.opacity = "0";
            }
            if (slotElem.parentElement) {
                slotElem.parentElement.style.pointerEvents = "none";
            }
            setHoveredSpecialIndex(prev => (prev === (playedSlotIndex ?? 0) ? null : prev));
        } else if (!isSelf) {
            const seatElem = seatRefs.current[actorId] ?? document.querySelector(`[data-seat-id="${actorId}"]`);
            if (seatElem) {
                const seatRect = seatElem.getBoundingClientRect();
                const seatCenterX = (seatRect.left + seatRect.width / 2) - feltOriginX;
                const seatCenterY = (seatRect.top + seatRect.height / 2) - feltOriginY;

                startX = seatCenterX - cardWidth / 2;
                startY = seatCenterY - cardHeight / 2;
            }
        }

        const overlayId = ++specialOverlaySeqRef.current;
        const setOverlayPhase = (phase: SpecialUseOverlayPhase) => {
            if (!isMountedRef.current) return;
            setSpecialUseOverlay(prev => (prev && prev.id === overlayId ? { ...prev, phase } : prev));
        };

        // controls special card use animations declaratively
        try {
            if (isMountedRef.current) {
                setSpecialUseOverlay({
                    id: overlayId,
                    cardValue,
                    isSelf,
                    startX,
                    startY,
                    endX: targetX,
                    endY: targetY,
                    phase: isSelf ? "moveSelf" : "moveOther",
                });
            }
            await nextFrame();

            if (isSelf) {
                soundManager.playSound("special_dissolve");
                await wait(timing.specialMove);
                await wait(timing.specialPause);

                setOverlayPhase("dissolveFaceUp");
                await wait(timing.dissolve);
            } else {
                soundManager.playSound("special_dissolve");
                await wait(timing.specialMove);

                setOverlayPhase("flipReveal");
                await wait(timing.flip);
                await wait(timing.specialRevealPause);

                setOverlayPhase("dissolveFlipped");
                await wait(timing.dissolve);
            }
        } finally {
            patchCurrentState(prev => {
                const targetPlayer = prev.players.find(p => p.id === actorId);
                if (!targetPlayer) return prev;
                const playedSlotCard = (isSelf &&
                    playedSlotIndex !== null &&
                    playedSlotIndex !== undefined &&
                    playedSlotIndex >= 0 &&
                    playedSlotIndex < targetPlayer.specialCards.length)
                    ? targetPlayer.specialCards[playedSlotIndex]
                    : null;
                const idx = (playedSlotCard &&
                    playedSlotCard.visibility === "visible" &&
                    playedSlotCard.value === cardValue)
                    ? playedSlotIndex!
                    : targetPlayer.specialCards.findIndex(
                        c => c && c.visibility === "visible" && c.value === cardValue
                    );
                const removeIdx = idx !== -1
                    ? idx
                    : (!isSelf && targetPlayer.specialCards.length > 0 ? targetPlayer.specialCards.length - 1 : -1);
                if (removeIdx === -1) return prev;
                return updatePlayerInState(prev, actorId, p => ({
                    ...p,
                    specialCards: p.specialCards.filter((_, cardIdx) => cardIdx !== removeIdx),
                }));
            });
            if (slotCardInnerElem) {
                slotCardInnerElem.style.opacity = "";
            }
            if (slotElem?.parentElement) {
                slotElem.parentElement.style.pointerEvents = "";
            }
            if (isMountedRef.current) {
                setSpecialUseOverlay(prev => (prev && prev.id === overlayId ? null : prev));
            }
        }
    };

    const executeCardDealAnimation = async ({
        nextCard,
        refKey,
        selectorFallback,
        source,
        pushHiddenCard,
        setFinalCard,
    }: {
        nextCard: CardView;
        refKey: string;
        selectorFallback?: string;
        source: HTMLElement | null;
        pushHiddenCard: (hiddenCard: CardView) => void;
        setFinalCard: (finalCard: CardView) => void;
    }) => {
        const needsFlip = nextCard.visibility === "visible";
        const hiddenCard: CardView = needsFlip
            ? ({ ...nextCard, visibility: "hidden" } as CardView)
            : HIDDEN_CARD;

        // start with card as face down
        pushHiddenCard(hiddenCard);
        await nextFrame();

        const target = await resolveTargetElement(refKey, selectorFallback);

        if (target) {
            soundManager.playSound("card_draw");
            // move while face down to the target
            await triggerInPlaceAnimation(target, source, styles.animatingDeal, timing.deal);

            // then flip the card (if required)
            if (needsFlip) {
                await triggerInPlaceAnimation(target, target, styles.animatingFlip, timing.flip);
                target.classList.add(styles.cardFlipped);
                setFinalCard(nextCard);
                await nextFrame();
            } else {
                setFinalCard(nextCard);
                await nextFrame();
            }
        } else {
            setFinalCard(nextCard);
            await nextFrame();
        }
    };

    const animateSingleCardDoubleFlip = async ({
        target,
        currentCard,
        nextCard,
        setHiddenCard,
        setFinalCard,
        onBeforeHide,
        onCleanup,
    }: {
        target: HTMLDivElement | null;
        currentCard: CardView | null | undefined;
        nextCard: CardView;
        setHiddenCard: (hiddenCard: CardView) => void;
        setFinalCard: () => void;
        onBeforeHide?: () => void;
        onCleanup?: () => void;
    }) => {
        const wasVisible = currentCard?.visibility === "visible";
        const willBeVisible = nextCard.visibility === "visible";

        if (!wasVisible && !willBeVisible) {
            setFinalCard();
            await nextFrame();
            return;
        }

        try {
            if (target && wasVisible) {
                onBeforeHide?.();
                soundManager.playSound("card_draw");
                target.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
                void target.offsetWidth;
                target.classList.add(styles.animatingFlipToBack);
                await wait(timing.flip);
            }

            const hiddenCard: CardView = willBeVisible
                ? ({ ...nextCard, visibility: "hidden" } as CardView)
                : HIDDEN_CARD;
            setHiddenCard(hiddenCard);
            await nextFrame();
            await nextFrame();

            if (target) {
                target.classList.remove(styles.animatingFlipToBack);
                if (willBeVisible) {
                    soundManager.playSound("card_draw");
                    void target.offsetWidth;
                    target.classList.add(styles.animatingFlip);
                    await wait(timing.flip);
                }
            }

            setFinalCard();
            await nextFrame();

            if (target) {
                target.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
            }
        } finally {
            onCleanup?.();
        }
    };

    const clearTableStateForNewHand = async ({
        previousState,
        nextState,
        isNewGame,
        remainingEvents,
        allBatchEvents,
        deckCardsDealtInBatch,
    }: {
        previousState: GameStateData | null;
        nextState: GameStateData;
        isNewGame: boolean;
        remainingEvents: MoveEvent[];
        allBatchEvents?: MoveEvent[];
        deckCardsDealtInBatch: number;
    }) => {
        const current = gameStateRef.current;
        const baseState = current ?? nextState;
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
        const clearedState: GameStateData = {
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
            modifiers: carryOverModifiers,
            deckCards: (nextState.deckCards ?? 52) + deckCardsDealtInBatch,
            players: nextState.players.map(nextP => {
                const prevP = current?.players.find(p => p.id === nextP.id);
                let startingHandChips: number;
                if (isNewGame) {
                    startingHandChips = configRef.current?.startingChips ?? Math.max(nextP.chips + nextP.totalBet, 1000);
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
                        ? (configRef.current?.specialCardLimit ?? nextP.specialCardLimit)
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

        applyState(clearedState);
        await nextFrame();
    };

    const animateInitialBlinds = async (nextState: GameStateData, blindAmounts: Map<number, number>) => {
        for (const player of nextState.players) {
            const blindAmount = blindAmounts.get(player.id) ?? 0;

            if (blindAmount <= 0) continue;

            const delay = spawnChipStream(`player-${player.id}`, "pot", blindAmount);

            await wait(delay + timing.betChipAdded);
            updateIntermediateState(player.id, -blindAmount, blindAmount, blindAmount);
        }
    };

    const animateAction = async (
        event: MoveEvent,
        nextState: GameStateData,
        remainingEvents: MoveEvent[],
        trackedBets: Map<number, number>,
    ) => {
        const actionEvent = event.action.type === "action" ? event.action : null;
        const action = actionEvent?.action ?? null;

        if (!action || !actionEvent) return;

        switch (action.type) {
            case "raise":
            case "call": {
                if (event.actorId === null) return;

                const nextPlayer = nextState.players.find((player) => player.id === event.actorId);

                if (!nextPlayer) return;

                const priorBet = trackedBets.get(event.actorId) ?? 0;
                const betDelta = actionEvent.betDelta !== undefined
                    ? Math.max(0, actionEvent.betDelta)
                    : Math.max(0, nextPlayer.totalBet - priorBet);
                const targetTotalBet = actionEvent.totalBet ?? (priorBet + betDelta);
                const targetRoundBet = actionEvent.roundBet ?? nextPlayer.roundBet;

                trackedBets.set(event.actorId, targetTotalBet);

                const playSeatCallAnimation = async () => {
                    const seatElem = seatRefs.current[event.actorId!];
                    if (seatElem) {
                        seatElem.classList.remove(styles.animatingCheck);
                        void seatElem.offsetWidth;
                        seatElem.classList.add(styles.animatingCheck);
                        await wait(timing.check);
                        seatElem.classList.remove(styles.animatingCheck);
                    }
                };

                if (betDelta <= 0) {
                    if (action.type === "call") {
                        soundManager.playSound("call");
                        await playSeatCallAnimation();
                    }
                    return;
                }

                let seatAnimPromise: Promise<void> | null = null;
                if (action.type === "call") {
                    soundManager.playSound("call");
                    seatAnimPromise = playSeatCallAnimation();
                }

                const delay = spawnChipStream(`player-${event.actorId}`, "pot", betDelta);
                await Promise.all([
                    seatAnimPromise ?? Promise.resolve(),
                    wait(delay + timing.betChipAdded)
                ]);
                updateIntermediateState(event.actorId, -betDelta, targetRoundBet, targetTotalBet);

                return;
            }

            case "fold":
            case "timeout": {
                if (event.actorId !== null) {
                    const actorId = event.actorId;
                    const hadPlayer = gameStateRef.current?.players.some(p => p.id === actorId);
                    if (hadPlayer) {
                        patchCurrentState(prev => updatePlayerInState(prev, actorId, p => ({ ...p, folded: true })));
                        soundManager.playSound("fold");
                        await wait(timing.fold ?? 300);
                    }
                }
                return;
            }

            case "playSpecial": {
                const actorId = event.actorId;
                const cardValue = action.card;
                if (actorId !== null && cardValue) {
                    const currentMyId = myIdRef.current ?? myId;
                    const playAnimation = getSpecialCardInfo(cardValue).playAnimation;
                    if (playAnimation === "none") {
                        if (actorId === currentMyId) {
                            lastPlayedSpecialSlotIndexRef.current = null;
                        }
                    } else if (playAnimation === "click") {
                        if (actorId === currentMyId) {
                            lastPlayedSpecialSlotIndexRef.current = null;
                        }
                        soundManager.playSound("button_click");
                    } else {
                        await playSpecialCardUseAnimation(actorId, cardValue, action.slotIndex);
                    }
                    if (cardValue === "withdraw_bet") {
                        const livePlayer = gameStateRef.current?.players.find(p => p.id === actorId);
                        const refund = Math.max(0, trackedBets.get(actorId) ?? livePlayer?.totalBet ?? 0);
                        if (refund > 0) {
                            trackedBets.set(actorId, 0);
                            const delay = spawnChipStream("pot", `player-${actorId}`, refund);
                            await wait(delay + timing.betChipAdded);
                            patchCurrentState(prev => ({
                                ...prev,
                                overallSum: Math.max(0, prev.overallSum - refund),
                                roundBetSum: Math.max(0, prev.roundBetSum - refund),
                                players: prev.players.map(p =>
                                    p.id === actorId
                                        ? { ...p, chips: p.chips + refund, roundBet: 0, totalBet: 0 }
                                        : p
                                ),
                            }));
                        }
                    }
                }
                return;
            }

            case "discardSpecial": {
                const actorId = event.actorId;
                const cardIndex = action.cardIndex;
                if (actorId !== null && cardIndex !== undefined) {
                    const hasReplaceForSlot = remainingEvents.some(
                        ev =>
                            ev.action.type === "replaceSpecial" &&
                            ev.actorId === actorId &&
                            ev.action.index === cardIndex
                    );
                    if (hasReplaceForSlot) {
                        return;
                    }

                    const currentMyId = myIdRef.current ?? myId;
                    const isSelf = actorId === currentMyId;
                    const refKey = isSelf ? `special-${cardIndex}` : `special-seat-${actorId}`;
                    const selectorFallback = isSelf
                        ? `[data-slot-attr="special-${cardIndex}"] .${styles.cardInner}`
                        : `[data-seat-id="${actorId}"] .${styles.seatSpecialSlot} .${styles.cardInner}`;

                    const target = await resolveTargetElement(refKey, selectorFallback);
                    const slotWrapper = isSelf
                        ? (target?.closest(`.${styles.specialSlotWrapper}`) as HTMLElement | null)
                        : null;
                    try {
                        if (slotWrapper) {
                            slotWrapper.style.pointerEvents = "none";
                            setHoveredSpecialIndex(prev => (prev === cardIndex ? null : prev));
                        }
                        if (target) {
                            soundManager.playSound("dissolve");
                            await triggerInPlaceAnimation(target, target, styles.animatingDissolve, timing.dissolve);
                            target.style.opacity = "0";
                        }

                        const currentPlayer = gameStateRef.current?.players.find(p => p.id === actorId);
                        if (currentPlayer && cardIndex >= 0 && cardIndex < currentPlayer.specialCards.length) {
                            patchCurrentState(prev =>
                                updatePlayerCardsInState(
                                    prev,
                                    actorId,
                                    "specialCards",
                                    cards => cards.filter((_, idx) => idx !== cardIndex),
                                )
                            );
                            await nextFrame();
                        }
                    } finally {
                        if (target) {
                            target.style.opacity = "";
                        }
                        if (slotWrapper) {
                            slotWrapper.style.pointerEvents = "";
                        }
                    }
                }
                return;
            }
        }
    };

    const animateStructuralEvent = async (
        event: MoveEvent,
        nextState: GameStateData,
        hideDealtHole: boolean,
        enteredShowdown: boolean,
        isNaturalStreetDeal: boolean = false,
    ): Promise<void> => {
        if (!gameStateRef.current) return;

        switch (event.action.type) {
            case "dealHole":
            case "dealSpecial": {
                if (event.actorId === null) return;
                const actorId = event.actorId;

                const isSpecial = event.action.type === "dealSpecial";
                const field = isSpecial ? "specialCards" : "holeCards";
                const player = gameStateRef.current.players.find(c => c.id === actorId);
                const nextPlayer = nextState.players.find(c => c.id === actorId);
                if (!player || !nextPlayer) return;

                const nextCards = nextPlayer[field];

                for (let i = 0; i < event.action.count; i += 1) {
                    const currentPlayer = gameStateRef.current?.players.find(c => c.id === actorId);
                    const cardIndex = currentPlayer ? currentPlayer[field].length : 0;

                    const currentMyId = myIdRef.current ?? myId;
                    const toSelf = currentMyId !== null && actorId === currentMyId;
                    const sourceSlot = event.action.type === "dealSpecial" ? event.action.sourceSlot : undefined;
                    const sourceSlotElem =
                        isSpecial && toSelf && sourceSlot !== undefined
                            ? (specialSlotRefs.current[sourceSlot] ??
                                (document.querySelector(`[data-slot-attr="special-${sourceSlot}"]`) as HTMLElement | null))
                            : null;
                    const resolvedSourceSlot =
                        (sourceSlotElem?.querySelector(`.${styles.cardInner}`) as HTMLElement | null) ??
                        sourceSlotElem;
                    const source = isSpecial
                        ? resolvedSourceSlot ?? specialDeckRef.current ?? deckRef.current
                        : deckRef.current;

                    // the special card deal animation varies depending on the target
                    // if it is to an opponent, send the card to the middle of their seat and dissolve
                    if (isSpecial && !toSelf) {
                        soundManager.playSound("card_draw");
                        patchCurrentState(prev =>
                            updatePlayerCardsInState(prev, actorId, "specialCards", cards => [...cards, HIDDEN_CARD])
                        );
                        await nextFrame();

                        const target = await resolveTargetElement(
                            `special-seat-${actorId}`,
                            `[data-seat-id="${actorId}"] .${styles.cardInner}`
                        );

                        if (target) {
                            await triggerInPlaceAnimation(target, source, styles.animatingDissolve, timing.dissolve);
                        }
                        // if to client, deal directly to the special card bar
                    } else {
                        const publicCard = event.action.type === "dealHole" ? event.action.publicCards?.[i] : undefined;
                        const nextCard = publicCard ?? nextCards[cardIndex] ?? HIDDEN_CARD;
                        const refKey = isSpecial ? `special-${cardIndex}` : `hole-${actorId}-${cardIndex}`;
                        const selectorFallback = isSpecial
                            ? `[data-slot-attr="special-${cardIndex}"] .${styles.cardInner}`
                            : `[data-hole-slot="${actorId}:${cardIndex}"] .${styles.cardInner}`;
                        const dealtCard: CardView = publicCard
                            ? publicCard
                            : (!isSpecial && !toSelf && hideDealtHole ? HIDDEN_CARD : nextCard);

                        await executeCardDealAnimation({
                            nextCard: dealtCard,
                            refKey,
                            selectorFallback,
                            source,
                            pushHiddenCard: (hiddenCard) => {
                                patchCurrentState(prev =>
                                    updatePlayerCardsInState(
                                        prev,
                                        actorId,
                                        field,
                                        cards => [...cards, hiddenCard],
                                        isSpecial ? undefined : Math.max(0, prev.deckCards - 1),
                                    )
                                );
                            },
                            setFinalCard: (finalCard) => {
                                patchCurrentState(prev =>
                                    updatePlayerCardsInState(
                                        prev,
                                        actorId,
                                        field,
                                        cards => cards.map((c, idx) => (idx === cardIndex ? finalCard : c)),
                                    )
                                );
                            },
                        });
                    }
                }

                return;
            }

            case "dealCommunity": {
                const dealStreet = event.action.street;
                if (isNaturalStreetDeal) {
                    patchCurrentState(prev => {
                        const nextStreetMap: Record<string, GameStateData["roundName"]> = {
                            preflop: "flop",
                            flop: "turn",
                            turn: "river",
                        };
                        const nextRoundName = dealStreet ?? nextStreetMap[prev.roundName] ?? prev.roundName;
                        const sweptPots = prev.roundBetSum > 0
                            ? (prev.pots.length > 0
                                ? prev.pots.map((amt, idx) => (idx === prev.pots.length - 1 ? amt + prev.roundBetSum : amt))
                                : [prev.roundBetSum])
                            : prev.pots;
                        return {
                            ...prev,
                            roundName: nextRoundName,
                            pots: sweptPots,
                            roundBetSum: 0,
                            highestBet: 0,
                            players: prev.players.map(p => ({
                                ...p,
                                roundBet: 0,
                                acted: false,
                                isTurn: false,
                            })),
                        };
                    });
                    await nextFrame();
                }

                for (let i = 0; i < event.action.count; i += 1) {
                    const cardIndex = gameStateRef.current?.communityCards.length ?? 0;
                    const nextCard = event.action.cards?.[i] ?? nextState.communityCards[cardIndex];
                    if (!nextCard) break;

                    await executeCardDealAnimation({
                        nextCard,
                        refKey: `community-${cardIndex}`,
                        selectorFallback: `[data-community-slot="${cardIndex}"] .${styles.cardInner}`,
                        source: deckRef.current,
                        pushHiddenCard: (hiddenCard) => {
                            patchCurrentState(prev =>
                                updateCommunityCardsInState(
                                    prev,
                                    cards => [...cards, hiddenCard],
                                    Math.max(0, prev.deckCards - 1),
                                )
                            );
                        },
                        setFinalCard: (finalCard) => {
                            patchCurrentState(prev =>
                                updateCommunityCardsInState(
                                    prev,
                                    cards => cards.map((c, idx) => (idx === cardIndex ? finalCard : c)),
                                )
                            );
                        },
                    });
                }

                return;
            }

            case "removeCommunity": {
                const index = event.action.index;
                const communityLen = gameStateRef.current.communityCards.length;

                if (index < 0 || index >= communityLen) return;

                const target = cardInnerRefs.current[`community-${index}`] ??
                    (document.querySelector(`[data-community-slot="${index}"] .${styles.cardInner}`) as HTMLDivElement | null);

                if (target) {
                    soundManager.playSound("dissolve");
                    await triggerInPlaceAnimation(target, target, styles.animatingDissolve, timing.dissolve);
                }

                patchCurrentState(prev =>
                    updateCommunityCardsInState(prev, cards => cards.filter((_, idx) => idx !== index))
                );
                await nextFrame();
                return;
            }

            case "replaceHole": {
                if (event.actorId === null) return;
                const actorId = event.actorId;
                const player = gameStateRef.current.players.find(c => c.id === actorId);
                const nextPlayer = nextState.players.find(c => c.id === actorId);
                const index = event.action.index;

                if (!player || !nextPlayer || index < 0 || index >= player.holeCards.length) return;

                const currentMyId = myIdRef.current ?? myId;
                const toSelf = currentMyId !== null && actorId === currentMyId;
                const rawNextCard = event.action.publicCard ?? nextPlayer.holeCards[index] ?? HIDDEN_CARD;
                const nextCard = !event.action.publicCard && !toSelf && enteredShowdown
                    ? HIDDEN_CARD
                    : rawNextCard;

                const target = resolveHoleCardElement(actorId, index);
                await animateSingleCardDoubleFlip({
                    target,
                    currentCard: player.holeCards[index],
                    nextCard,
                    setHiddenCard: (hiddenCard) => {
                        patchCurrentState(prev =>
                            updatePlayerCardsInState(
                                prev,
                                actorId,
                                "holeCards",
                                cards => cards.map((c, idx) => (idx === index ? hiddenCard : c)),
                            )
                        );
                    },
                    setFinalCard: () => {
                        patchCurrentState(prev =>
                            updatePlayerCardsInState(
                                prev,
                                actorId,
                                "holeCards",
                                cards => cards.map((c, idx) => (idx === index ? nextCard : c)),
                            )
                        );
                    },
                });
                return;
            }

            case "replaceCommunity": {
                const index = event.action.index;
                if (index < 0 || index >= gameStateRef.current.communityCards.length) return;

                const nextCard = event.action.card ?? nextState.communityCards[index];
                if (!nextCard) return;

                const target = cardInnerRefs.current[`community-${index}`] ??
                    (document.querySelector(`[data-community-slot="${index}"] .${styles.cardInner}`) as HTMLDivElement | null);

                await animateSingleCardDoubleFlip({
                    target,
                    currentCard: gameStateRef.current.communityCards[index],
                    nextCard,
                    setHiddenCard: (hiddenCard) => {
                        patchCurrentState(prev =>
                            updateCommunityCardsInState(
                                prev,
                                cards => cards.map((c, idx) => (idx === index ? hiddenCard : c)),
                            )
                        );
                    },
                    setFinalCard: () => {
                        patchCurrentState(prev =>
                            updateCommunityCardsInState(
                                prev,
                                cards => cards.map((c, idx) => (idx === index ? nextCard : c)),
                            )
                        );
                    },
                });
                return;
            }

            case "replaceSpecial": {
                if (event.actorId === null) return;
                const actorId = event.actorId;
                const currentMyId = myIdRef.current ?? myId;
                if (actorId !== currentMyId) return;

                const player = gameStateRef.current.players.find(c => c.id === actorId);
                const nextPlayer = nextState.players.find(c => c.id === actorId);
                const index = event.action.index;

                if (!player || !nextPlayer || index < 0 || index >= nextPlayer.specialCards.length) return;

                const nextCard = nextPlayer.specialCards[index];
                if (!nextCard) return;

                const target = await resolveTargetElement(
                    `special-${index}`,
                    `[data-slot-attr="special-${index}"] .${styles.cardInner}`
                );
                const slotWrapper = target?.closest(`.${styles.specialSlotWrapper}`) as HTMLElement | null;

                await animateSingleCardDoubleFlip({
                    target,
                    currentCard: player.specialCards[index],
                    nextCard,
                    onBeforeHide: () => {
                        if (slotWrapper) {
                            slotWrapper.style.pointerEvents = "none";
                            setHoveredSpecialIndex(prev => (prev === index ? null : prev));
                        }
                    },
                    setHiddenCard: (hiddenCard) => {
                        patchCurrentState(prev =>
                            updatePlayerCardsInState(
                                prev,
                                actorId,
                                "specialCards",
                                cards => cards.map((c, idx) => (idx === index ? hiddenCard : c)),
                            )
                        );
                    },
                    setFinalCard: () => {
                        patchCurrentState(prev =>
                            updatePlayerCardsInState(
                                prev,
                                actorId,
                                "specialCards",
                                cards => cards.map((c, idx) => (idx === index ? nextCard : c)),
                            )
                        );
                    },
                    onCleanup: () => {
                        if (slotWrapper) {
                            slotWrapper.style.pointerEvents = "";
                        }
                    },
                });
                return;
            }

            case "swapHands": {
                if (event.actorId === null) return;
                const actorId = event.actorId;
                const targetPlayerId = event.action.targetId;
                const current = gameStateRef.current;
                const actor = current.players.find(p => p.id === actorId);
                const targetPlayer = current.players.find(p => p.id === targetPlayerId);
                const nextActor = nextState.players.find(p => p.id === actorId);
                const nextTarget = nextState.players.find(p => p.id === targetPlayerId);

                if (!actor || !targetPlayer || !nextActor || !nextTarget) return;

                const touchedTargets = new Set<HTMLDivElement>();
                const hideTargets: HTMLDivElement[] = [];
                for (const p of [actor, targetPlayer]) {
                    p.holeCards.forEach((c, idx) => {
                        if (c?.visibility === "visible") {
                            const el = resolveHoleCardElement(p.id, idx);
                            if (el) {
                                hideTargets.push(el);
                                touchedTargets.add(el);
                            }
                        }
                    });
                }

                try {
                    if (hideTargets.length > 0) {
                        soundManager.playSound("card_draw");
                        for (const el of hideTargets) {
                            el.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
                            void el.offsetWidth;
                            el.classList.add(styles.animatingFlipToBack);
                        }
                        await wait(timing.flip);
                    }

                    const hideVisible = (cards: (CardView | null)[]): (CardView | null)[] =>
                        cards.map(c =>
                            c?.visibility === "visible"
                                ? ({ ...c, visibility: "hidden" } as CardView)
                                : c
                        );

                    patchCurrentState(prev => ({
                        ...prev,
                        players: prev.players.map(p => {
                            if (p.id === actorId) return { ...p, holeCards: hideVisible(nextActor.holeCards) };
                            if (p.id === targetPlayerId) return { ...p, holeCards: hideVisible(nextTarget.holeCards) };
                            return p;
                        }),
                    }));
                    await nextFrame();
                    await nextFrame();

                    for (const el of hideTargets) {
                        el.classList.remove(styles.animatingFlipToBack);
                    }

                    const revealTargets: HTMLDivElement[] = [];
                    for (const [vp, np] of [
                        [actor, nextActor],
                        [targetPlayer, nextTarget],
                    ] as const) {
                        np.holeCards.forEach((c, idx) => {
                            if (c?.visibility === "visible") {
                                const el = resolveHoleCardElement(vp.id, idx);
                                if (el) {
                                    revealTargets.push(el);
                                    touchedTargets.add(el);
                                }
                            }
                        });
                    }

                    if (revealTargets.length > 0) {
                        soundManager.playSound("card_draw");
                        for (const el of revealTargets) {
                            el.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
                            void el.offsetWidth;
                            el.classList.add(styles.animatingFlip);
                        }
                        await wait(timing.flip);
                    }

                    patchCurrentState(prev => ({
                        ...prev,
                        players: prev.players.map(p => {
                            if (p.id === actorId) return { ...p, holeCards: [...nextActor.holeCards] };
                            if (p.id === targetPlayerId) return { ...p, holeCards: [...nextTarget.holeCards] };
                            return p;
                        }),
                    }));
                    await nextFrame();
                } finally {
                    for (const el of touchedTargets) {
                        el.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
                    }
                }
                return;
            }

            case "revealCard": {
                const { targetId, cardIndex } = event.action;

                const player = gameStateRef.current.players.find(c => c.id === targetId);
                const nextPlayer = nextState.players.find(c => c.id === targetId);
                if (!player || !nextPlayer) return;

                const revealedCard = event.action.publicCard ?? nextPlayer.holeCards[cardIndex];
                if (!revealedCard || revealedCard.visibility !== "visible" || !player.holeCards[cardIndex]) return;
                if (player.holeCards[cardIndex]?.visibility === "visible") return;

                const hiddenRevealedCard = { ...revealedCard, visibility: "hidden" } as CardView;
                patchCurrentState(prev =>
                    updatePlayerCardsInState(
                        prev,
                        targetId,
                        "holeCards",
                        cards => cards.map((c, idx) => (idx === cardIndex ? hiddenRevealedCard : c)),
                    )
                );
                await nextFrame();
                await nextFrame();

                const target = cardInnerRefs.current[`hole-${targetId}-${cardIndex}`] ??
                    (holeSlotRefs.current[`${targetId}:${cardIndex}`]?.querySelector(`.${styles.cardInner}`) as HTMLDivElement | null) ?? null;

                if (target) {
                    soundManager.playSound("card_draw");
                    await triggerInPlaceAnimation(target, target, styles.animatingFlip, timing.flip);
                    target.classList.add(styles.cardFlipped);
                }

                patchCurrentState(prev =>
                    updatePlayerCardsInState(
                        prev,
                        targetId,
                        "holeCards",
                        cards => cards.map((c, idx) => (idx === cardIndex ? revealedCard : c)),
                    )
                );
                await nextFrame();
                return;
            }

            case "gainChips":
                if (
                    event.actorId !== null &&
                    event.action.amount > 0 &&
                    !(enteredShowdown && event.action.afterShowdown)
                ) {
                    await animateExternalChipGain(event.actorId, event.action.amount);
                }
                return;

            case "loseChips":
                if (event.actorId !== null && event.action.amount > 0) {
                    await animateExternalChipLoss(event.actorId, event.action.amount, event.action.targetSlot);
                }
                return;

            case "draftSkippedFull":
                showToast("Draft skipped: special card slots are full", "warning");
                return;

            case "handSwapFailed":
                showToast("Hand swap failed: target has better hand", "warning");
                return;

            case "playerFolded": {
                if (event.actorId !== null) {
                    const actorId = event.actorId;
                    const hadPlayer = gameStateRef.current?.players.some(p => p.id === actorId);
                    if (hadPlayer) {
                        patchCurrentState(prev => updatePlayerInState(prev, actorId, p => ({ ...p, folded: true, isTurn: false })));
                        soundManager.playSound("fold");
                        await wait(timing.fold ?? 300);
                    }
                }
                return;
            }

            case "syncModifiers": {
                const publicModifiers = event.action.modifiers;
                patchCurrentState(prev => ({
                    ...prev,
                    modifiers: [
                        ...publicModifiers,
                        ...(prev.modifiers ?? []).filter(m => m.isHeld || m.isPersonal),
                    ],
                }));
                await nextFrame();
                return;
            }

            case "addPot": {
                if (event.action.amount > 0) {
                    const bonus = event.action.amount;
                    patchCurrentState(prev => ({
                        ...prev,
                        pots: prev.pots.length > 0
                            ? prev.pots.map((amt, idx) => (idx === 0 ? amt + bonus : amt))
                            : [bonus],
                        overallSum: prev.overallSum + bonus,
                    }));
                    await nextFrame();
                }
                return;
            }

            case "swapBot":
            case "swapHuman":
            case "action":
                return;
        }
    };

    const animatePotDistribution = async (
        baseState: GameStateData,
        nextState: GameStateData,
        afterShowdownGainByPlayer: Map<number, number>,
    ) => {
        for (const nextPlayer of nextState.players) {
            const basePlayer = baseState.players.find((player) => player.id === nextPlayer.id);

            if (!basePlayer) continue;

            const potEndChips = nextPlayer.chips - (afterShowdownGainByPlayer.get(nextPlayer.id) ?? 0);
            const gain = potEndChips - basePlayer.chips;
            if (gain <= 0) continue;

            const delay = spawnChipStream("pot", `player-${nextPlayer.id}`, gain);

            await wait(delay + timing.betChipAdded);

            patchCurrentState(prev => ({
                ...prev,
                overallSum: Math.max(0, prev.overallSum - gain),
                players: prev.players.map(p => (p.id === nextPlayer.id ? { ...p, chips: p.chips + gain } : p)),
            }));
        }
    };

    // main event animation handler function
    const processEventQueue = async (): Promise<void> => {
        if (isProcessingQueue.current || eventQueueRef.current.length === 0) {
            return;
        }

        isProcessingQueue.current = true;
        setIsAnimating(true);

        try {
            while (eventQueueRef.current.length > 0) {
                const update = eventQueueRef.current.shift();
                if (!update) continue;

                const { events, nextState } = update;
                const previousState = gameStateRef.current;
                const hasDealHoleEvent = events.some(ev => ev.action.type === "dealHole");

                if (
                    (!previousState && (!hasDealHoleEvent || isInactiveRound(nextState.roundName))) ||
                    (nextState.roundName === "preround" && events.length === 0)
                ) {
                    applyState(nextState);
                    await nextFrame();
                    continue;
                }

                const isNewGame = Boolean(
                    (!previousState && hasDealHoleEvent && (nextState.gamesPlayed ?? 0) <= 1) ||
                    (previousState && (
                        previousState.roundName === "gameover" ||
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

                if (enteredPreflop) {
                    await clearTableStateForNewHand({
                        previousState,
                        nextState,
                        isNewGame,
                        remainingEvents,
                        allBatchEvents: events,
                        deckCardsDealtInBatch,
                    });
                }

                const blindAmounts = new Map<number, number>();
                if (enteredPreflop) {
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
                }

                const postShowdownGains = remainingEvents.filter(
                    (ev): ev is MoveEvent & { action: { type: "gainChips"; amount: number; afterShowdown?: boolean } } =>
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

                if (enteredPreflop) {
                    for (const ev of preHandEvents) {
                        if (ev.action.type === "gainChips" && ev.actorId !== null) {
                            await animateExternalChipGain(ev.actorId, ev.action.amount);
                        } else if (ev.action.type === "loseChips" && ev.actorId !== null) {
                            await animateExternalChipLoss(ev.actorId, ev.action.amount, ev.action.targetSlot);
                        } else if (ev.action.type === "dealSpecial") {
                            await animateStructuralEvent(ev, nextState, false, enteredShowdown);
                        }
                    }

                    await animateInitialBlinds(nextState, blindAmounts);
                }

                const trackedBets = new Map<number, number>(
                    (previousState ?? nextState).players.map((player) => {
                        const initialBet = enteredPreflop
                            ? (blindAmounts.get(player.id) ?? 0)
                            : player.totalBet;
                        return [player.id, initialBet];
                    }),
                );

                if (deckCardsDealtInBatch > 0) {
                    patchCurrentState(prev => ({
                        ...prev,
                        deckCards: (nextState.deckCards ?? 52) + deckCardsDealtInBatch,
                    }));
                }

                let sawActionInBatch = false;
                let lastActionActorId: number | null = null;
                for (const event of remainingEvents) {
                    if (event.action.type === "action") {
                        sawActionInBatch = true;
                        if (event.actorId !== null) {
                            const activeActorId = event.actorId;
                            patchCurrentState(prev => ({
                                ...prev,
                                players: prev.players.map(p => ({ ...p, isTurn: p.id === activeActorId })),
                            }));
                            if (isBotActor(activeActorId)) {
                                const delayMs = lastActionActorId === activeActorId
                                    ? timing.botActionDelay
                                    : timing.botTurnDelay;
                                if (delayMs > 0) {
                                    await wait(delayMs);
                                }
                            }
                            lastActionActorId = activeActorId;
                        }
                        await animateAction(event, nextState, remainingEvents, trackedBets);
                    } else {
                        const hideDealtHole = enteredShowdown && !sawActionInBatch;
                        const isNaturalStreetDeal =
                            event.action.type === "dealCommunity" &&
                            Boolean(event.action.street);
                        if (isNaturalStreetDeal) {
                            lastActionActorId = null;
                        }
                        await animateStructuralEvent(event, nextState, hideDealtHole, enteredShowdown, isNaturalStreetDeal);
                    }
                }

                const postEventsState = gameStateRef.current ?? nextState;

                if (enteredShowdown) {
                    // showdown has to be done in a complicated manner, as the reveal order and animations need to completely
                    // ignore all other logic surrounding animations through the rest of the file
                    // this is done by generating multiple consecutive pseudo-states to force expected animations

                    // first, card ranks/suits are given values (while not updating anything else), so cards can flip correctly
                    const currentState = postEventsState;
                    const preFlipState: GameStateData = {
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

                    applyState(preFlipState);
                    await nextFrame();

                    // then execute the flip
                    const flipPromises: Promise<void>[] = [];

                    for (const nextPlayer of nextState.players) {
                        const currPlayer = currentState.players.find(
                            player => player.id === nextPlayer.id,
                        );

                        for (let cardIndex = 0; cardIndex < nextPlayer.holeCards.length; cardIndex += 1) {
                            const nextCard = nextPlayer.holeCards[cardIndex];
                            const wasVisible =
                                currPlayer?.holeCards[cardIndex]?.visibility === "visible";

                            if (nextCard?.visibility !== "visible" || wasVisible) continue;

                            const targetElem = cardInnerRefs.current[`hole-${nextPlayer.id}-${cardIndex}`] ??
                                (holeSlotRefs.current[`${nextPlayer.id}:${cardIndex}`]?.querySelector(`.${styles.cardInner}`) as HTMLDivElement | null) ?? null;

                            if (targetElem) {
                                flipPromises.push(
                                    triggerInPlaceAnimation(targetElem, targetElem, styles.animatingFlip, timing.flip).then(() => {
                                        targetElem.classList.add(styles.cardFlipped);
                                    })
                                );
                            }
                        }
                    }

                    if (flipPromises.length > 0) {
                        await Promise.all(flipPromises);
                    }

                    // finalize state with visibility "visible" to lock cards face-up
                    const finalRevealState: GameStateData = {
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

                    applyState(finalRevealState);
                    await nextFrame();

                    await wait(timing.showdown);
                    await animatePotDistribution(postEventsState, nextState, afterShowdownGainByPlayer);

                    for (const ev of postShowdownGains) {
                        if (ev.actorId !== null && ev.action.amount > 0) {
                            await animateExternalChipGain(ev.actorId, ev.action.amount);
                        }
                    }
                }

                // always finish by always updating to the correct final state, to ensure the final state is always accurate
                applyState(nextState);
            }
        } finally {
            isProcessingQueue.current = false;
            if (!isMountedRef.current) return;
            setIsAnimating(false);

            if (eventQueueRef.current.length > 0) {
                processEventQueue();
            } else {
                const currentTurnPlayer = gameStateRef.current?.players.find(p => p.isTurn);
                const currentRound = gameStateRef.current?.roundName;
                const isRoundActive = currentRound && currentRound !== "room" && currentRound !== "preround" && currentRound !== "winnerdraft" && currentRound !== "showdown" && currentRound !== "gameover";
                if (currentTurnPlayer && currentTurnPlayer.id === myIdRef.current && isRoundActive) {
                    socket?.emit("clientReady");
                } else if (currentRound === "winnerdraft") {
                    socket?.emit("draftReady");
                }
            }
        }
    };

    const processEventQueueRef = useRef(processEventQueue);
    processEventQueueRef.current = processEventQueue;

    useEffect(() => {
        if (!socket || !isConnected) {
            showToast("Disconnected from server", "error");
            navigate('/');
            return;
        }

        socket.emit("requestGameState");
        socket.emit("getGameConfig");

        const handleClientInfo = (data: { playerId: number }) => {
            myIdRef.current = data.playerId;
            setMyId(data.playerId);
        };
        const handleLobbyUpdate = (data: { players: PlayerLobbyInfo[]; config?: GameConfig }) => {
            lobbyPlayersRef.current = data.players;
            setLobbyPlayers(data.players);
            if (data.config) {
                configRef.current = data.config;
                setConfig(data.config);
            }
        };

        const handleGameUpdate = (data: unknown) => {
            const response = (typeof data === "string" ? JSON.parse(data) : data) as MoveResult;

            if (typeof response?.batchId === "number") {
                if (lastProcessedBatchIdRef.current !== null && response.batchId <= lastProcessedBatchIdRef.current) {
                    return;
                }
                lastProcessedBatchIdRef.current = response.batchId;
            }

            if (response?.gameState) {
                const nextTurnPlayer = response.gameState.players.find(p => p.isTurn);
                const nextTurnId = nextTurnPlayer?.id ?? null;
                const nextRound = response.gameState.roundName;
                const nextGamesPlayed = response.gameState.gamesPlayed ?? null;

                if (
                    nextTurnId !== activeTurnPlayerIdRef.current ||
                    nextRound !== roundNameRef.current ||
                    nextGamesPlayed !== gamesPlayedRef.current
                ) {
                    activeTurnPlayerIdRef.current = nextTurnId;
                    roundNameRef.current = nextRound;
                    gamesPlayedRef.current = nextGamesPlayed;
                    turnDeadlineRef.current = null;
                    setTurnTimeRemaining(null);
                    setTurnStateTick(t => t + 1);

                    if (nextRound !== "winnerdraft") {
                        draftDeadlineRef.current = null;
                        setDraftTimeRemaining(null);
                        setDraftStateTick(t => t + 1);
                    }

                    if (nextRound !== "showdown" && nextRound !== "preround") {
                        setNextRoundVotes(prev =>
                            prev.votedPlayerIds.length > 0 ? { ...prev, votedPlayerIds: [] } : prev
                        );
                    }
                }
            }

            eventQueueRef.current.push({ events: response.events ?? [], nextState: response.gameState });
            processEventQueueRef.current();
        };

        const handleGameConfig = (data: GameConfig) => {
            configRef.current = data;
            setConfig(data);
        };

        const handleInfo = (msg: string) => showToast(msg, "info");
        const handleError = (msg: string) => showToast(msg, "error");
        const handleWarning = (msg: string) => showToast(msg, "warning");

        const handleTurnTimerStarted = (data: { turnPlayerId: number; duration: number; deadline: number; remainingMs?: number }) => {
            const localRemainingMs = typeof data.remainingMs === "number"
                ? Math.max(0, data.remainingMs)
                : Math.max(0, data.deadline - Date.now());
            activeTurnPlayerIdRef.current = data.turnPlayerId;
            turnDeadlineRef.current = Date.now() + localRemainingMs;
            setTurnTimeRemaining(Math.max(0, Math.ceil(localRemainingMs / 1000)));
            setTurnStateTick(t => t + 1);
        };

        const handleDraftTimerStarted = (data: { duration: number; deadline: number; remainingMs?: number }) => {
            const localRemainingMs = typeof data.remainingMs === "number"
                ? Math.max(0, data.remainingMs)
                : Math.max(0, data.deadline - Date.now());
            draftDeadlineRef.current = Date.now() + localRemainingMs;
            setDraftTimeRemaining(Math.max(0, Math.ceil(localRemainingMs / 1000)));
            setDraftStateTick(t => t + 1);
        };

        const handleNextRoundVoteUpdate = (data: {
            votedPlayerIds: number[];
            required: number;
            totalHumans: number;
        }) => {
            setNextRoundVotes(data);
        };

        socket.on("clientInfo", handleClientInfo);
        socket.on("lobbyUpdate", handleLobbyUpdate);
        socket.on("gameUpdate", handleGameUpdate);
        socket.on("turnTimerStarted", handleTurnTimerStarted);
        socket.on("draftTimerStarted", handleDraftTimerStarted);
        socket.on("nextRoundVoteUpdate", handleNextRoundVoteUpdate);
        socket.on("info", handleInfo);
        socket.on("error", handleError);
        socket.on("warning", handleWarning);
        socket.on("gameConfig", handleGameConfig);

        return () => {
            lastProcessedBatchIdRef.current = null;
            socket.off("clientInfo", handleClientInfo);
            socket.off("lobbyUpdate", handleLobbyUpdate);
            socket.off("gameUpdate", handleGameUpdate);
            socket.off("turnTimerStarted", handleTurnTimerStarted);
            socket.off("draftTimerStarted", handleDraftTimerStarted);
            socket.off("nextRoundVoteUpdate", handleNextRoundVoteUpdate);
            socket.off("info", handleInfo);
            socket.off("error", handleError);
            socket.off("warning", handleWarning);
            socket.off("gameConfig", handleGameConfig);
        };
    }, [socket, isConnected, navigate, showToast]);

    const selectedSpecialInfo = useMemo(
        () => (selectedSpecialCardValue ? getSpecialCardInfo(selectedSpecialCardValue) : null),
        [selectedSpecialCardValue],
    );

    const startNextRound = useCallback(() => {
        if (!socket || !isHost) return;
        socket.emit("startGame");
    }, [socket, isHost]);

    const voteNextRound = useCallback(() => {
        if (!socket) return;
        socket.emit("voteNextRound");
    }, [socket]);

    const leaveGame = useCallback(() => {
        if (socket) socket.emit("leaveGame");
        navigate('/');
    }, [socket, navigate]);

    const backToRoom = useCallback(() => {
        navigate(`/lobby/${roomId}`);
    }, [navigate, roomId]);

    const cancelSelectedSpecialCard = useCallback(() => {
        setSelectedSpecialCardIndex(null);
        setSelectedSpecialTarget(null);
        setSelectedTargetCardIndex(null);
        setHoveredSpecialIndex(null);
    }, []);

    const sendPlayerMove = useCallback((action: PlayerAction) => {
        if (!socket) return;
        turnDeadlineRef.current = null;
        setTurnTimeRemaining(null);
        if (turnTimerIntervalRef.current) {
            clearInterval(turnTimerIntervalRef.current);
            turnTimerIntervalRef.current = null;
        }
        socket.emit("playerMove", action);
    }, [socket]);

    const selectSpecialTarget = useCallback((playerId: number) => {
        if (!selectedSpecialInfo || playerId === myId) return;
        if (selectedSpecialInfo.target !== "opponentPlayer" && selectedSpecialInfo.target !== "opponentCard") return;

        setSelectedSpecialTarget(playerId);
        setSelectedTargetCardIndex(null);
    }, [selectedSpecialInfo, myId]);

    const selectTargetCardIndex = useCallback((cardIndex: number, targetPlayerId?: number | null) => {
        if (!selectedSpecialInfo) return;

        if (selectedSpecialInfo.target === "communityCard") {
            setSelectedSpecialTarget(null);
            setSelectedTargetCardIndex(cardIndex);
        } else if (selectedSpecialInfo.target === "selfCard") {
            if (myId != null) setSelectedSpecialTarget(myId);
            setSelectedTargetCardIndex(cardIndex);
        } else if (selectedSpecialInfo.target === "selfOrCommunityCard") {
            setSelectedSpecialTarget(targetPlayerId ?? null);
            setSelectedTargetCardIndex(cardIndex);
        } else if (selectedSpecialInfo.target === "opponentCard" && selectedSpecialTarget !== null) {
            setSelectedTargetCardIndex(cardIndex);
        }
    }, [selectedSpecialInfo, myId, selectedSpecialTarget]);

    const playSelectedSpecialCard = useCallback(() => {
        if (!socket || !selectedSpecialCardValue || !selectedSpecialInfo) return;

        if (selectedSpecialInfo.isHeld && !selectedSpecialInfo.isUsableHeld) return;
        let targetId: number | undefined;
        let cardIndex: number | undefined;

        switch (selectedSpecialInfo.target) {
            case "none":
                break;

            case "opponentPlayer":
                if (selectedSpecialTarget == null) {
                    showToast("Select an opponent.", "warning");
                    return;
                }

                targetId = selectedSpecialTarget;
                break;

            case "selfCard":
                if (myId == null || selectedTargetCardIndex == null) {
                    showToast("Select one of your hole cards.", "warning");
                    return;
                }

                targetId = myId;
                cardIndex = selectedTargetCardIndex;
                break;

            case "selfOrCommunityCard":
                if (selectedTargetCardIndex == null) {
                    showToast("Select one of your hole cards or a community card.", "warning");
                    return;
                }

                targetId = selectedSpecialTarget === myId && myId != null ? myId : undefined;
                cardIndex = selectedTargetCardIndex;
                break;

            case "opponentCard":
                if (
                    selectedSpecialTarget == null ||
                    selectedTargetCardIndex == null
                ) {
                    showToast("Select an opponent hole card.", "warning");
                    return;
                }

                targetId = selectedSpecialTarget;
                cardIndex = selectedTargetCardIndex;
                break;

            case "communityCard":
                if (selectedTargetCardIndex == null) {
                    showToast("Select a community card.", "warning");
                    return;
                }

                cardIndex = selectedTargetCardIndex;
                break;
        }

        lastPlayedSpecialSlotIndexRef.current = selectedSpecialCardIndex;

        sendPlayerMove({
            type: "playSpecial",
            card: selectedSpecialCardValue,
            ...(targetId !== undefined ? { targetId } : {}),
            ...(cardIndex !== undefined ? { cardIndex } : {}),
            ...(selectedSpecialCardIndex !== null ? { slotIndex: selectedSpecialCardIndex } : {}),
        });

        cancelSelectedSpecialCard();
    }, [
        socket,
        selectedSpecialCardValue,
        selectedSpecialInfo,
        selectedSpecialTarget,
        myId,
        selectedTargetCardIndex,
        selectedSpecialCardIndex,
        showToast,
        sendPlayerMove,
        cancelSelectedSpecialCard,
    ]);

    const discardSelectedSpecialCard = useCallback(() => {
        if (!socket || selectedSpecialCardIndex == null) return;
        sendPlayerMove({
            type: "discardSpecial",
            cardIndex: selectedSpecialCardIndex,
        });
        cancelSelectedSpecialCard();
    }, [socket, selectedSpecialCardIndex, sendPlayerMove, cancelSelectedSpecialCard]);

    const pickWinnerDraft = useCallback((choiceIndex: number) => {
        if (!socket) return;
        socket.emit("winnerDraftPick", choiceIndex);
    }, [socket]);

    const skipWinnerDraft = useCallback(() => {
        if (!socket) return;
        socket.emit("winnerDraftSkip");
    }, [socket]);

    const isMyTurn = Boolean(meInGame?.isTurn && gameState?.roundName !== "room" && gameState?.roundName !== "preround" && gameState?.roundName !== "winnerdraft" && gameState?.roundName !== "showdown" && gameState?.roundName !== "gameover");
    const turnActions = meInGame?.turnActions;
    const currentBetToCall = (gameState?.highestBet || 0) - (meInGame?.roundBet || 0);
    const actualCallCost = turnActions?.callCost ?? 0;
    const effectiveMinRaise = Math.max(1, turnActions?.effectiveMinRaise ?? config?.minRaise ?? 10);
    const maxRaisePossible = turnActions?.maxRaise ?? 0;
    const minRaisePossible = turnActions?.minRaise ?? Math.min(effectiveMinRaise, maxRaisePossible);
    const canRaise = Boolean(isMyTurn && turnActions?.canRaise && maxRaisePossible > 0);

    useEffect(() => {
        if (maxRaisePossible > 0) {
            const clamped = Math.max(minRaisePossible, Math.min(maxRaisePossible, raiseAmount || minRaisePossible));
            if (clamped !== raiseAmount) {
                setRaiseAmount(clamped);
            }
        }
    }, [minRaisePossible, maxRaisePossible]);

    const lobbyPlayerMap = useMemo(
        () => new Map(lobbyPlayers.map(lp => [lp.id, lp])),
        [lobbyPlayers],
    );

    const activeModifiers: ActiveModifierInfo[] = useMemo(() => {
        return (gameState?.modifiers ?? []).map((m: WireActiveModifierView) => ({
            id: m.id,
            name: m.name,
            description: resolvePlayerPlaceholders(m.description, lobbyPlayerMap),
            duration: m.duration,
            imgSrc: getSpecialCardImageUrl(m.icon),
            isHeld: m.isHeld,
        }));
    }, [gameState?.modifiers, lobbyPlayerMap]);

    const [displayedModifiers, setDisplayedModifiers] = useState<(ActiveModifierInfo & { isRemoving?: boolean })[]>([]);
    const modifierRemoveTimersRef = useRef<Map<string, number>>(new Map());

    useEffect(() => {
        if (!isMyTurn || turnTimeRemaining === null || turnTimeRemaining > 5 || turnTimeRemaining <= 0) {
            lastCountdownSecondRef.current = null;
            return;
        }

        if (lastCountdownSecondRef.current !== turnTimeRemaining) {
            lastCountdownSecondRef.current = turnTimeRemaining;
            soundManager.playCountdownTick(6 - turnTimeRemaining);
        }
    }, [turnTimeRemaining, isMyTurn]);
    const showTurnTimerOverlay = isMyTurn && turnTimeRemaining !== null && turnTimeRemaining <= 5 && turnTimeRemaining > 0;

    useEffect(() => {
        setDisplayedModifiers(prev => {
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
                        Boolean(m.isRemoving) === Boolean(old.isRemoving)
                    );
                })
            ) {
                return prev;
            }
            return merged;
        });
    }, [activeModifiers]);

    useEffect(() => {
        const removingIds = new Set(displayedModifiers.filter(m => m.isRemoving).map(m => m.id));

        for (const [id, timerId] of modifierRemoveTimersRef.current.entries()) {
            if (!removingIds.has(id)) {
                window.clearTimeout(timerId);
                modifierRemoveTimersRef.current.delete(id);
            }
        }

        for (const id of removingIds) {
            if (modifierRemoveTimersRef.current.has(id)) continue;
            const timerId = window.setTimeout(() => {
                modifierRemoveTimersRef.current.delete(id);
                setDisplayedModifiers(current => current.filter(item => !(item.id === id && item.isRemoving)));
            }, timing.dissolve);
            modifierRemoveTimersRef.current.set(id, timerId);
        }
    }, [displayedModifiers]);

    useEffect(() => {
        return () => {
            for (const timerId of modifierRemoveTimersRef.current.values()) {
                window.clearTimeout(timerId);
            }
            modifierRemoveTimersRef.current.clear();
        };
    }, []);

    useEffect(() => {
        if (turnTimerIntervalRef.current) {
            clearInterval(turnTimerIntervalRef.current);
            turnTimerIntervalRef.current = null;
        }

        const isRoundActive = roundNameRef.current && roundNameRef.current !== "room" && roundNameRef.current !== "preround" && roundNameRef.current !== "winnerdraft" && roundNameRef.current !== "showdown" && roundNameRef.current !== "gameover";
        const turnPlayerId = activeTurnPlayerIdRef.current;

        if (!isRoundActive || turnPlayerId === null || turnPlayerId === undefined || !config?.turnTimeout || !turnDeadlineRef.current) {
            setTurnTimeRemaining(null);
            return;
        }

        const updateTimer = () => {
            if (!turnDeadlineRef.current) {
                setTurnTimeRemaining(null);
                if (turnTimerIntervalRef.current) {
                    clearInterval(turnTimerIntervalRef.current);
                    turnTimerIntervalRef.current = null;
                }
                return;
            }

            const remainingMs = turnDeadlineRef.current - Date.now();
            const remaining = Math.max(0, Math.ceil(remainingMs / 1000));
            setTurnTimeRemaining(remaining);

            if (remaining <= 0 && turnTimerIntervalRef.current) {
                clearInterval(turnTimerIntervalRef.current);
                turnTimerIntervalRef.current = null;
            }
        };

        updateTimer();
        turnTimerIntervalRef.current = setInterval(updateTimer, 50);

        return () => {
            if (turnTimerIntervalRef.current) {
                clearInterval(turnTimerIntervalRef.current);
                turnTimerIntervalRef.current = null;
            }
        };
    }, [turnStateTick, config?.turnTimeout]);

    useEffect(() => {
        if (draftTimerIntervalRef.current) {
            clearInterval(draftTimerIntervalRef.current);
            draftTimerIntervalRef.current = null;
        }

        if (roundNameRef.current !== "winnerdraft" || !draftDeadlineRef.current) {
            setDraftTimeRemaining(null);
            return;
        }

        const updateDraftTimer = () => {
            if (!draftDeadlineRef.current) {
                setDraftTimeRemaining(null);
                if (draftTimerIntervalRef.current) {
                    clearInterval(draftTimerIntervalRef.current);
                    draftTimerIntervalRef.current = null;
                }
                return;
            }

            const remainingMs = draftDeadlineRef.current - Date.now();
            const remaining = Math.max(0, Math.ceil(remainingMs / 1000));
            setDraftTimeRemaining(remaining);

            if (remaining <= 0 && draftTimerIntervalRef.current) {
                clearInterval(draftTimerIntervalRef.current);
                draftTimerIntervalRef.current = null;
            }
        };

        updateDraftTimer();
        draftTimerIntervalRef.current = setInterval(updateDraftTimer, 50);

        return () => {
            if (draftTimerIntervalRef.current) {
                clearInterval(draftTimerIntervalRef.current);
                draftTimerIntervalRef.current = null;
            }
        };
    }, [draftStateTick]);

    useEffect(() => {
        if (!isMyTurn || gameState?.roundName === "winnerdraft" || gameState?.roundName === "showdown" || gameState?.roundName === "preround" || gameState?.roundName === "room" || gameState?.roundName === "gameover") {
            cancelSelectedSpecialCard();
        }
    }, [gameState?.roundName, isMyTurn, cancelSelectedSpecialCard]);

    const winnerDraftOptionsProp = useMemo(
        () => (!isAnimating && gameState?.winnerDraftOptions && gameState.winnerDraftOptions.length > 0 ? gameState.winnerDraftOptions : null),
        [isAnimating, gameState?.winnerDraftOptions],
    );

    const deckStackLayers = useMemo(() => {
        const remainingCards = gameState?.deckCards ?? 52;
        const layerCount = Math.max(1, Math.ceil(remainingCards / 4));
        return Array.from({ length: layerCount }, (_, i) => i);
    }, [gameState?.deckCards]);

    const specialDeckLayers = useMemo(() => {
        const layerCount = Math.ceil(config?.specialCardLimit ?? 0);
        return layerCount > 0 ? Array.from({ length: layerCount }, (_, i) => i) : [];
    }, [config?.specialCardLimit]);

    const orderedSeatLayout = useMemo(() => {
        const players = gameState?.players ?? [];
        const totalSeats = players.length;
        const myPlayerIndex = myId !== null ? players.findIndex(pl => pl.id === myId) : -1;
        const seatOffset = myPlayerIndex > 0 ? myPlayerIndex : 0;
        const orderedPlayers = seatOffset > 0
            ? [...players.slice(seatOffset), ...players.slice(0, seatOffset)]
            : players;

        return orderedPlayers.map((player, seatIndex) => {
            const baseAngle = (seatIndex / totalSeats) * 2 * Math.PI + Math.PI / 2;
            const rx = 47;
            const ry = 36.5;
            const k = (rx - ry) / (rx + ry);
            const angle = baseAngle + k * Math.sin(2 * baseAngle);
            const left = 50 + rx * Math.cos(angle);
            const top = 50 + ry * Math.sin(angle);
            return { player, left, top };
        });
    }, [gameState?.players, myId]);

    return (
        <div className={styles.gameContainer}>
            <WinnerDraftModal
                options={winnerDraftOptionsProp}
                timeRemaining={draftTimeRemaining}
                boxBorderColour={boxBorderColour}
                onPick={pickWinnerDraft}
                onSkip={skipWinnerDraft}
            />

            <EndGameModal
                gameState={gameState}
                myId={myId}
                isHost={isHost}
                lobbyPlayers={lobbyPlayers}
                boxBorderColour={boxBorderColour}
                startNextRound={startNextRound}
                backToRoom={backToRoom}
            />

            <header className={styles.gameHeader}>
                <GameHeader
                    roomId={roomId}
                    gameState={gameState}
                    config={config}
                    turnTimeRemaining={turnTimeRemaining}
                />
            </header>

            <ActiveModifiers displayedModifiers={displayedModifiers} />

            <main className={styles.gameMainArea}>
                <Chat position="top-left" roomId={roomId} myId={myId} />
                <div ref={feltRef} className={styles.pokerFelt}>
                    <canvas ref={canvasRef} className={styles.chipCanvas} />

                    {showTurnTimerOverlay && (
                        <div className={styles.timeOverlay}>
                            <div key={turnTimeRemaining} className={styles.timeText}>
                                {turnTimeRemaining}
                            </div>
                        </div>
                    )}

                    {specialUseOverlay && (
                        <div
                            key={specialUseOverlay.id}
                            className={`${styles.animatedSpecialCardOverlay} ${OVERLAY_PHASE_CLASS[specialUseOverlay.phase]}`}
                            style={{
                                "--start-x": `${specialUseOverlay.startX}px`,
                                "--start-y": `${specialUseOverlay.startY}px`,
                                "--end-x": `${specialUseOverlay.endX}px`,
                                "--end-y": `${specialUseOverlay.endY}px`,
                            } as React.CSSProperties}
                        >
                            <div className={[styles.cardInner, specialUseOverlay.isSelf ? styles.cardFlipped : ""].filter(Boolean).join(" ")}>
                                <CardFaces
                                    card={{ visibility: "visible", value: specialUseOverlay.cardValue }}
                                    cardType="special"
                                />
                            </div>
                        </div>
                    )}

                    {gameState?.roundName !== "room" && (
                        <div ref={centerBoardRef} className={styles.centerBoard}>
                            <div className={styles.communityCardsWrapper}>
                                <div className={styles.deckStack} ref={deckRef}>
                                    {deckStackLayers.map(i => (
                                        <div
                                            key={`deck-layer-${i}`}
                                            className={styles.deckCardLayer}
                                            style={{ transform: `translateY(${-i * 2}px)`, zIndex: i + 1 }}
                                        >
                                            <CardFaces card={HIDDEN_CARD} cardType="playing" />
                                        </div>
                                    ))}
                                </div>

                        <div className={styles.potDisplay} ref={potRef}>
                            Pot: <strong>{gameState?.overallSum || 0}</strong>
                        </div>

                        <div className={styles.specialDeckStack} ref={specialDeckRef}>
                            {specialDeckLayers.map(i => (
                                <div
                                    key={`special-deck-layer-${i}`}
                                    className={styles.specialDeckCard}
                                    style={{ transform: `translateY(${-i * 2}px)`, zIndex: i + 1 }}
                                >
                                    <CardFaces card={HIDDEN_CARD} cardType="special" />
                                </div>
                            ))}
                        </div>

                        <CardSlotBar
                            cards={gameState?.communityCards ?? []}
                            initialSlotLimit={5}
                            containerClassName={styles.communityCards}
                            renderCard={(card, idx) => {
                                const canTargetCommunity =
                                    (selectedSpecialInfo?.target === "communityCard" || selectedSpecialInfo?.target === "selfOrCommunityCard") &&
                                    card !== null;
                                const isSelectedCard = canTargetCommunity && selectedSpecialTarget === null && selectedTargetCardIndex === idx;

                                return (
                                    <div
                                        key={`community-slot-${idx}`}
                                        data-community-slot={idx}
                                        className={`
                                            ${styles.holeCardSlot}
                                            ${canTargetCommunity ? styles.targetableCard : ''}
                                            ${isSelectedCard ? styles.selectedTargetCard : ''}
                                        `}
                                        role={canTargetCommunity ? "button" : undefined}
                                        onClick={() => {
                                            if (canTargetCommunity) {
                                                selectTargetCardIndex(idx, null);
                                            }
                                        }}
                                    >
                                        <PlayingCard
                                            card={card}
                                            innerRef={getCardInnerRef(`community-${idx}`)}
                                        />
                                    </div>
                                );
                            }}
                        />
                            </div>
                        </div>
                    )}

                {orderedSeatLayout.map(({ player: p, left, top }) => {
                    const lobbyInfo = lobbyPlayerMap.get(p.id);
                    const isMe = p.id === myId;
                    const isSelectedTarget = selectedSpecialTarget === p.id;
                    const borderColour = isSelectedTarget
                        ? "var(--input-focus-colour)"
                        : (p.isTurn && gameState?.roundName !== "room")
                            ? "var(--input-focus-colour)"
                            : boxBorderColour;
                    const canTargetPlayer = (selectedSpecialInfo?.target === "opponentPlayer" || selectedSpecialInfo?.target === "opponentCard") && p.id !== myId && !p.folded;

                    return (
                        <div
                            key={p.id}
                            data-seat-id={p.id}
                            ref={getSeatRef(p.id)}
                            className={`
                                ${styles.playerSeat}  
                                ${p.folded || (p.chips === 0 && gameState?.roundName === "preround") ? styles.foldedSeat : ''}  
                                ${canTargetPlayer ? styles.targetableSeat : ''} 
                                ${isSelectedTarget ? styles.selectedTargetSeat : ''}
                            `}
                            style={{ left: `${left}%`, top: `${top}%` }}
                            role={canTargetPlayer ? "button" : undefined}
                            onClick={() => {
                                if (canTargetPlayer) {
                                    selectSpecialTarget(p.id);
                                }
                            }}
                        >
                            {p.isDealer && gameState?.roundName !== "room" &&
                                <div className={styles.dealerBadgeWrapper}>
                                    <PixelBox innerClassName={styles.dealerBadgeInner} borderColour={borderColour}>
                                        D
                                    </PixelBox>
                                </div>
                            }

                            <PixelBox
                                unclipped
                                innerClassName={styles.seatInner}
                                borderColour={borderColour}
                                backgroundColour={isMe ? "#2a2a38" : "#1a1a24"}
                            >
                                <div className={styles.seatName}>
                                    {lobbyInfo?.name || `Player ${p.id}`} {isMe && "(You)"}
                                </div>
                                <div className={styles.seatChips}>Chips: {p.chips}</div>

                                {gameState?.roundName !== "room" && (
                                    <>
                                        <div className={styles.seatBet}>Bet: {p.totalBet || '0'}</div>

                                        {p.handType ? (
                                            <div className={styles.handTypeTag}>{p.handType}</div>
                                        ) : (
                                            <div className={styles.handPlaceholder}></div>
                                        )}

                                        <CardSlotBar
                                            cards={p.holeCards}
                                            initialSlotLimit={2}
                                            containerClassName={styles.holeCards}
                                            renderCard={(card, cardIndex) => {
                                                const canTargetHoleCard = selectedSpecialInfo && (
                                                    (isMe && (selectedSpecialInfo.target === "selfCard" || selectedSpecialInfo.target === "selfOrCommunityCard") && card !== null) ||
                                                    (!isMe && selectedSpecialInfo.target === "opponentCard" && selectedSpecialTarget === p.id)
                                                );
                                                const isSelectedHoleCard = Boolean(
                                                    canTargetHoleCard &&
                                                    selectedTargetCardIndex === cardIndex &&
                                                    (!isMe || selectedSpecialInfo?.target !== "selfOrCommunityCard" || selectedSpecialTarget === p.id)
                                                );

                                                return (
                                                    <div
                                                        data-hole-slot={`${p.id}:${cardIndex}`}
                                                        ref={getHoleSlotRef(`${p.id}:${cardIndex}`)}
                                                        key={`player-${p.id}-hole-${cardIndex}`}
                                                        className={`
                                                            ${styles.holeCardSlot}
                                                            ${canTargetHoleCard ? styles.targetableCard : ''}
                                                            ${isSelectedHoleCard ? styles.selectedTargetCard : ''}
                                                        `}
                                                        role={canTargetHoleCard ? "button" : undefined}
                                                        onClick={(e) => {
                                                            if (canTargetHoleCard) {
                                                                e.stopPropagation();
                                                                selectTargetCardIndex(cardIndex, p.id);
                                                            }
                                                        }}
                                                    >
                                                        <PlayingCard
                                                            card={card}
                                                            innerRef={getCardInnerRef(`hole-${p.id}-${cardIndex}`)}
                                                        />
                                                    </div>
                                                );
                                            }}
                                        />

                                        {config && (config.specialCardLimit > 0 || p.specialCards.length > 0) && (
                                            <div className={styles.seatSpecialCards}>
                                                <span className={styles.specialCardCount}><span style={{ color: "var(--special-colour)" }}>Special</span> x{p.specialCards.length}</span>
                                                <div className={styles.seatSpecialSlot}>
                                                    <SpecialCard
                                                        card={HIDDEN_CARD}
                                                        innerRef={getCardInnerRef(`special-seat-${p.id}`)}
                                                    />
                                                </div>
                                            </div>
                                        )}
                                    </>
                                )}
                            </PixelBox>
                        </div>
                    );
                })}
            </div>
            </main>

            <footer className={styles.gameFooter}>
                {gameState?.roundName !== "room" && meInGame && ((meInGame.specialCardLimit ?? config?.specialCardLimit ?? 0) > 0 || meInGame.specialCards.length > 0) && (
                    <div className={styles.specialCardBar}>
                        {(() => {
                            const limit = meInGame.specialCardLimit ?? config?.specialCardLimit ?? 0;
                            const displayLimit = Math.max(limit, meInGame.specialCards.length);

                            return (
                                <PixelBox
                                    borderColour="transparent"
                                    backgroundColour="rgba(26, 26, 36, 0.75)"
                                    className={styles.specialPixelBoxBar}
                                    innerClassName={styles.specialCardBarInner}
                                    unclipped
                                >
                                    <CardSlotBar
                                        cards={meInGame.specialCards}
                                        initialSlotLimit={limit}
                                        containerClassName={styles.specialCardHand}
                                        containerStyle={{
                                            width: `calc(${displayLimit} * var(--card-slot-width) + (${displayLimit} - 1) * var(--card-gap))`
                                        }}
                                        renderCard={(card, index) => {
                                            const isSelected = selectedSpecialCardIndex === index;
                                            const canSelectCard = Boolean(card && isMyTurn && !meInGame.acted);
                                            const handleSelectCard = () => {
                                                setSelectedSpecialCardIndex(prev => (prev === index ? null : index));
                                                setSelectedSpecialTarget(null);
                                                setSelectedTargetCardIndex(null);
                                            };

                                            return (
                                                <div
                                                    key={`special-slot-wrapper-${index}`}
                                                    className={[styles.specialSlotWrapper, card ? styles.specialSlotHasCard : ""].filter(Boolean).join(" ")}
                                                    data-hover-sound={card ? "true" : undefined}
                                                    role={canSelectCard ? "button" : undefined}
                                                    tabIndex={canSelectCard ? 0 : undefined}
                                                    onClick={canSelectCard ? handleSelectCard : undefined}
                                                    onKeyDown={event => {
                                                        if (canSelectCard && (event.key === "Enter" || event.key === " ")) {
                                                            event.preventDefault();
                                                            handleSelectCard();
                                                        }
                                                    }}
                                                    onMouseEnter={() => card ? setHoveredSpecialIndex(index) : undefined}
                                                    onMouseLeave={() => setHoveredSpecialIndex(null)}
                                                >
                                                    {card && card.visibility === "visible" && card.value && hoveredSpecialIndex === index && (() => {
                                                        const cardInfo = getSpecialCardInfo(card.value, card.description);
                                                        return (
                                                            <div
                                                                className={[
                                                                    styles.specialSelectionText,
                                                                    styles.hovered,
                                                                ].join(" ")}
                                                            >
                                                                <strong>{cardInfo.label}</strong>
                                                                <span className={styles.specialSelectionDesc}>{cardInfo.description}</span>
                                                                <SpecialCardMeta info={cardInfo} />

                                                                {isSelected && (
                                                                    <>
                                                                        {cardInfo.target === "opponentPlayer" &&
                                                                            selectedSpecialTarget === null && <span className={styles.specialSelectionInstruction}>Select an opponent</span>}

                                                                        {cardInfo.target === "selfCard" &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select one of your own hole cards</span>}

                                                                        {cardInfo.target === "selfOrCommunityCard" &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select a hole or community card</span>}

                                                                        {cardInfo.target === "opponentCard" &&
                                                                            selectedSpecialTarget !== null &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select an opponent hole card</span>}

                                                                        {cardInfo.target === "communityCard" &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select a community card</span>}
                                                                    </>
                                                                )}
                                                            </div>
                                                        );
                                                    })()}

                                                    <SpecialCard
                                                        key={`special-slot-${index}`}
                                                        slotAttribute={`special-${index}`}
                                                        card={card}
                                                        slotRef={getSpecialSlotRef(index)}
                                                        innerRef={getCardInnerRef(`special-${index}`)}
                                                        selected={isSelected}
                                                    />
                                                </div>
                                            );
                                        }}
                                    />
                                </PixelBox>
                            );
                        })()}
                    </div>
                )}

                <div className={styles.actionHud}>
                    {isMyTurn && gameState?.roundName !== "room" && (
                        <>

                            {selectedSpecialCardValue ? (() => {
                                const isSelectedHeld = selectedSpecialInfo?.isHeld ?? false;
                                const isSelectedUsableHeld = selectedSpecialInfo?.isUsableHeld ?? false;
                                const canUseSelectedSpecial = selectedSpecialCardIndex !== null
                                    ? (turnActions?.specialCardsUsable[selectedSpecialCardIndex] ?? (!isSelectedHeld || isSelectedUsableHeld))
                                    : false;
                                const canRecycleSelected = selectedSpecialCardIndex !== null
                                    ? (turnActions?.specialCardsRecyclable[selectedSpecialCardIndex] ?? false)
                                    : false;

                                return (
                                <div className={styles.turnBar}>

                                    {(!isSelectedHeld || isSelectedUsableHeld) && (
                                        <button type="button" className={styles.btnWrapper} disabled={isAnimating || !canUseSelectedSpecial} onClick={playSelectedSpecialCard}>
                                            <PixelBox innerClassName={`${styles.btnInner} ${styles.btnPrimary}`} borderColour={boxBorderColour}>
                                                {isSelectedUsableHeld ? "Use" : "Play"}
                                            </PixelBox>
                                        </button>
                                    )}

                                    <button type="button" className={styles.btnWrapper} disabled={isAnimating} onClick={cancelSelectedSpecialCard}>
                                        <PixelBox innerClassName={styles.btnInner} borderColour={boxBorderColour}>
                                            Cancel
                                        </PixelBox>
                                    </button>

                                    <button type="button" className={styles.btnWrapper} disabled={isAnimating} onClick={discardSelectedSpecialCard}>
                                        <PixelBox innerClassName={`${styles.btnInner} ${styles.btnDanger}`} borderColour={boxBorderColour}>
                                            {canRecycleSelected ? "Recycle" : "Discard"}
                                        </PixelBox>
                                    </button>
                                </div>
                                );
                            })() : (
                                <div className={styles.turnBar}>
                                    <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove({ type: "call" })}>
                                        <PixelBox innerClassName={`${styles.btnInner} ${currentBetToCall > 0 ? styles.btnPrimary : ''}`} borderColour={boxBorderColour}>
                                            {currentBetToCall <= 0 ? "Check" : (actualCallCost <= 0 ? "Call" : `Call (${actualCallCost})`)}
                                        </PixelBox>
                                    </button>

                                    {canRaise && (
                                        <>
                                            <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove({ type: "raise", amount: raiseAmount })}>
                                                <PixelBox innerClassName={`${styles.btnInner} ${styles.btnPrimary}`} borderColour={boxBorderColour}>
                                                    Raise
                                                </PixelBox>
                                            </button>

                                            <NumberSetting
                                                disabled={meInGame.acted}
                                                label=''
                                                range=''
                                                min={minRaisePossible}
                                                max={maxRaisePossible}
                                                step={effectiveMinRaise}
                                                value={raiseAmount}
                                                onChange={(e) => {
                                                    if (e === "") {
                                                        setRaiseAmount(0);
                                                    } else {
                                                        const val = typeof e === 'number' ? e : parseInt(e) || 0;
                                                        setRaiseAmount(Math.min(val, maxRaisePossible));
                                                    }
                                                }}
                                                styles={styles}
                                                boxBorderColour={boxBorderColour}
                                            />
                                        </>
                                    )}

                                    <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove({ type: "fold" })}>
                                        <PixelBox innerClassName={`${styles.btnInner} ${styles.btnDanger}`} borderColour={boxBorderColour}>
                                            Fold
                                        </PixelBox>
                                    </button>
                                </div>
                            )}
                        </>
                    )}

                    {gameState?.roundName === "room" && (
                        <button type="button" className={styles.btnWrapper} onClick={() => navigate(`/lobby/${roomId}`)}>
                            <PixelBox innerClassName={`${styles.btnInner} ${styles.btnPrimary}`} borderColour={boxBorderColour}>
                                Return to Lobby
                            </PixelBox>
                        </button>
                    )}

                    {gameState?.roundName === "winnerdraft" && !(gameState.winnerDraftOptions && gameState.winnerDraftOptions.length > 0) && (
                        <div className={styles.waitingNotice}>
                            Waiting for draft{draftTimeRemaining !== null ? ` (${draftTimeRemaining}s)` : "..."}
                        </div>
                    )}

                    {(gameState?.roundName === "showdown" || gameState?.roundName === "preround") && (
                        <>
                            {isHost ? (
                                <button type="button" className={styles.btnWrapper} onClick={startNextRound}>
                                    <PixelBox innerClassName={`${styles.btnInner} ${styles.btnPrimary}`} borderColour={boxBorderColour}>
                                        {nextRoundVotes.votedPlayerIds.length > 0
                                            ? `Start Next Hand (${nextRoundVotes.votedPlayerIds.length}/${nextRoundVotes.required} voted)`
                                            : "Start Next Hand"}
                                    </PixelBox>
                                </button>
                            ) : (
                                (() => {
                                    const hasVoted = myId !== null && nextRoundVotes.votedPlayerIds.includes(myId);
                                    return (
                                        <button type="button" className={styles.btnWrapper} onClick={voteNextRound}>
                                            <PixelBox
                                                innerClassName={`${styles.btnInner} ${hasVoted ? '' : styles.btnPrimary}`}
                                                borderColour={boxBorderColour}
                                            >
                                                {hasVoted
                                                    ? `Voted (${nextRoundVotes.votedPlayerIds.length}/${nextRoundVotes.required})`
                                                    : `Start Hand (${nextRoundVotes.votedPlayerIds.length}/${nextRoundVotes.required})`}
                                            </PixelBox>
                                        </button>
                                    );
                                })()
                            )}
                        </>
                    )}
                </div>

                <button type="button" className={`${styles.btnWrapper} ${styles.leaveGameBtn}`} onClick={leaveGame}>
                    <PixelBox innerClassName={`${styles.btnInner} ${styles.btnDanger}`} borderColour={boxBorderColour}>
                        {leaveGameText}
                    </PixelBox>
                </button>
            </footer>
        </div>
    );
}