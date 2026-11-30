import React, { useState, useEffect, useRef, useMemo } from 'react';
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
    PlayerLobbyInfo,
    Particle,
    ChipImageInfo,
    ActiveModifierInfo,
} from './game.types';
import {
    PlayingCard,
    SpecialCard,
    SpecialCardMeta,
    CardFaces,
    getSpecialCardInfo,
    buildSpecialCardInnerHTML,
    parseModifier,
} from '../../components/Card/card';
import { EndGameModal } from '../../components/EndGameModal/endgamemodal';
import { WinnerDraftModal } from '../../components/WinnerDraftModal/winnerdraftmodal';
import { ActiveModifiers } from '../../components/ActiveModifiers/activemodifiers';
import { GameHeader } from '../../components/GameHeader/gameheader';
import { Chat } from '../../components/Chat/chat';
import { CardSlotBar } from '../../components/CardSlotBar/cardslotbar';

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
    dissolve: readCssVar("--anim-dissolve-ms", 400),
    showdown: readCssVar("--anim-showdown-delay-ms", 520),
    specialMove: readCssVar("--anim-special-move-ms", 550),
    specialPause: readCssVar("--anim-special-pause-ms", 300),
    specialRevealPause: readCssVar("--anim-special-reveal-pause-ms", 350),
    check: readCssVar("--anim-check-ms", 400),
    fold: readCssVar("--anim-fold-ms", 300),
};

const computedStyles = getComputedStyle(document.documentElement);
const boxBorderColour = computedStyles.getPropertyValue('--border-colour').trim() || "#dcdcdc";

export function Game() {
    const { roomId } = useParams<{ roomId: string }>();
    const { socket, isConnected } = useSocket();
    const { showToast } = useToast();
    const navigate = useNavigate();

    const [isAnimating, setIsAnimating] = useState(false);

    const [config, setConfig] = useState<GameConfig | null>(null);
    const [myId, setMyId] = useState<number | null>(null);
    const myIdRef = useRef<number | null>(null);

    useEffect(() => {
        myIdRef.current = myId;
    }, [myId]);
    const [gameState, setGameState] = useState<GameStateData | null>(null);
    const [lobbyPlayers, setLobbyPlayers] = useState<PlayerLobbyInfo[]>([]);
    const [raiseAmount, setRaiseAmount] = useState<number>(10);

    const [selectedSpecialTarget, setSelectedSpecialTarget] = useState<number | null>(null);
    const [selectedSpecialCardIndex, setSelectedSpecialCardIndex] = useState<number | null>(null);
    const [selectedTargetCardIndex, setSelectedTargetCardIndex] = useState<number | null>(null);
    const [hoveredSpecialIndex, setHoveredSpecialIndex] = useState<number | null>(null);

    const [turnTimeRemaining, setTurnTimeRemaining] = useState<number | null>(null);
    const turnTimerIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
    const turnStartTimeRef = useRef<number | null>(null);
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

    useEffect(() => {
        isMountedRef.current = true;
        return () => {
            isMountedRef.current = false;
        };
    }, []);

    const deckRef = useRef<HTMLDivElement | null>(null);
    const potRef = useRef<HTMLDivElement | null>(null);

    const meInGame = gameState?.players.find(p => p.id === myId);
    const meInLobby = lobbyPlayers.find(p => p.id === myId);
    const isHost = meInLobby?.isHost || false;

    const cardInnerRefs = useRef<Record<string, HTMLDivElement | null>>({});
    const communitySlotRefs = useRef<Record<number, HTMLDivElement | null>>({});
    const holeSlotRefs = useRef<Record<string, HTMLDivElement | null>>({});
    const specialSlotRefs = useRef<Record<number, HTMLDivElement | null>>({});

    const lastCountdownSecondRef = useRef<number | null>(null);
    const leaveGameText = useRef<String>("Leave Game");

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
        if (screen.width >= 600) {
            leaveGameText.current = "Leave Game";
        } else {
            leaveGameText.current = "Quit";
        }
    }, [screen.width]);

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

            const imgDict = chipImageDict.current;
            if (imgDict) {
                activeParticlesRef.current.sort((a, b) => b.type - a.type);

                const particles = activeParticlesRef.current;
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

                        ctx.save();
                        if (chipImg.ref.current) {
                            ctx.drawImage(
                                chipImg.ref.current,
                                currentX - chipSize / 2,
                                currentY - chipSize / 2,
                                chipSize,
                                chipSize
                            );
                        }
                        ctx.restore();
                    }

                    if (progress >= 1) {
                        particles.splice(i, 1);
                    }
                }
            }

            animFrameRef.current = requestAnimationFrame(render);
        };

        animFrameRef.current = requestAnimationFrame(render);

        return () => {
            window.removeEventListener('resize', resizeCanvas);
            if (animFrameRef.current) cancelAnimationFrame(animFrameRef.current);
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

        const streamDurationMs = delayFormula(1) + 420;
        soundManager.playChipStreamSFX(totalChips, streamDurationMs);

        return returnFullDuration ? maxEndMs : delayFormula(1);
    };

    const applyExternalChipDelta = (playerId: number, delta: number) => {
        if (delta === 0 || !gameStateRef.current) return;
        const newState = JSON.parse(JSON.stringify(gameStateRef.current)) as GameStateData;
        const player = newState.players.find(p => p.id === playerId);
        if (!player) return;

        player.chips = Math.max(0, player.chips + delta);
        setGameState(newState);
        gameStateRef.current = newState;
    };

    // used for multi-event chains - updates the intermediate values such that animations appear to modify
    // actual values
    const updateIntermediateState = async (
        playerId: number,
        player_chip_delta: number,
        targetRoundBet?: number,
        targetTotalBet?: number,
    ) => {
        const newState = JSON.parse(JSON.stringify(gameStateRef.current)) as GameStateData;
        if (!newState) return;

        const player = newState.players.find(p => p.id === playerId);
        if (!player) return;

        player.chips += player_chip_delta;
        newState.overallSum = Math.max(newState.overallSum - player_chip_delta, 0);

        if (targetRoundBet !== undefined) {
            player.roundBet = targetRoundBet;
        } else if (player_chip_delta < 0) {
            player.roundBet = (player.roundBet || 0) - player_chip_delta;
        }

        if (targetTotalBet !== undefined) {
            player.totalBet = targetTotalBet;
        } else if (player_chip_delta < 0) {
            player.totalBet = (player.totalBet || 0) - player_chip_delta;
        }

        newState.highestBet = Math.max(newState.highestBet || 0, player.roundBet || 0);

        setGameState(newState);
        gameStateRef.current = newState;
    }

    const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
    const nextFrame = () => new Promise<void>(resolve => requestAnimationFrame(() => resolve()));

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

                const applyState = (state: GameStateData) => {
                    if (!isMountedRef.current) return;
                    gameStateRef.current = state;
                    setGameState(state);
                };

                if (!previousState || (nextState.roundName === "preround" && events.length === 0)) {
                    applyState(nextState);
                    await nextFrame();
                    continue;
                }

                const isEndRound = (r?: string) => r === "showdown" || r === "winnerdraft";
                const isInactiveRound = (r?: string) => r === "preround" || r === "room" || r === "gameover";
                const isNewGame = Boolean(
                    previousState && (
                        previousState.roundName === "gameover" ||
                        previousState.roundName === "room" ||
                        (typeof nextState.gamesPlayed === "number" &&
                            typeof previousState.gamesPlayed === "number" &&
                            nextState.gamesPlayed < previousState.gamesPlayed)
                    )
                );
                const advancedHand = Boolean(
                    previousState &&
                    typeof nextState.gamesPlayed === "number" &&
                    typeof previousState.gamesPlayed === "number" &&
                    nextState.gamesPlayed > previousState.gamesPlayed
                );
                const hasDealHoleEvent = events.some(ev => ev.action.type === "dealHole");
                const startedNewHand = Boolean(
                    previousState &&
                    !isInactiveRound(nextState.roundName) && (
                        isNewGame ||
                        advancedHand ||
                        isInactiveRound(previousState.roundName) ||
                        isEndRound(previousState.roundName) ||
                        (nextState.roundName === "preflop" && previousState.roundName !== "preflop")
                    ) && (
                        nextState.roundName === "preflop" || hasDealHoleEvent
                    )
                );
                const enteredPreflop = startedNewHand;
                const enteredShowdown = isEndRound(nextState.roundName) && (startedNewHand || !isEndRound(previousState?.roundName));

                const cloneCurrentState = (): GameStateData =>
                    gameStateRef.current ? (JSON.parse(JSON.stringify(gameStateRef.current)) as GameStateData) : nextState;

                const firstDealHoleIdx = enteredPreflop
                    ? events.findIndex(ev => ev.action.type === "dealHole")
                    : -1;
                const preHandEvents = firstDealHoleIdx > 0 ? events.slice(0, firstDealHoleIdx) : [];
                const remainingEvents = firstDealHoleIdx > 0 ? events.slice(firstDealHoleIdx) : events;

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

                let deckCardsDealtInBatch = 0;
                for (const ev of events) {
                    if (ev.action.type === "dealHole" || ev.action.type === "dealCommunity") {
                        deckCardsDealtInBatch += ev.action.count;
                    }
                }

                const clearTableStateForNewHand = async (nextState: GameStateData) => {
                    if (!gameStateRef.current) return;

                    const wasInActiveStreet = ["preflop", "flop", "turn", "river"].includes(previousState?.roundName ?? "");
                    const hasNewPlaySpecial = remainingEvents.some(
                        ev => ev.action.type === "action" && ev.action.action.type === "playSpecial"
                    );
                    const carryOverModifiers = isNewGame
                        ? []
                        : !hasNewPlaySpecial
                            ? nextState.modifiers
                            : (gameStateRef.current.modifiers ?? []).filter((mod: any) => {
                                if (mod?.effect && typeof mod.effect === "object" && "reveal_card" in mod.effect) {
                                    return false;
                                }
                                if (mod?.expiry && typeof mod.expiry === "object") {
                                    if ("on_hand_end" in mod.expiry && (mod.expiry.on_hand_end?.count ?? 0) <= 1) {
                                        return false;
                                    }
                                    if ("on_round_end" in mod.expiry && (mod.expiry.on_round_end?.count ?? 0) <= 1) {
                                        return false;
                                    }
                                }
                                return true;
                            });
                    const clearedState: GameStateData = {
                        ...gameStateRef.current,
                        roundName: "preflop",
                        gamesPlayed: nextState.gamesPlayed ?? (isNewGame ? 0 : gameStateRef.current.gamesPlayed),
                        winningHandType: "",
                        pots: [],
                        roundBetSum: 0,
                        communityCards: [],
                        overallSum: 0,
                        highestBet: 0,
                        winnerDraftOptions: null,
                        winnerDraftPendingPlayers: [],
                        modifiers: carryOverModifiers,
                        modifierVars: isNewGame ? nextState.modifierVars : gameStateRef.current.modifierVars,
                        deckCards: (nextState.deckCards ?? 52) + deckCardsDealtInBatch,
                        players: nextState.players.map(nextP => {
                            const prevP = gameStateRef.current?.players.find(p => p.id === nextP.id);
                            return {
                                ...nextP,
                                chips: isNewGame
                                    ? (config?.startingChips ?? 1000)
                                    : prevP
                                        ? (wasInActiveStreet ? prevP.chips + (prevP.totalBet || 0) : prevP.chips)
                                        : nextP.chips,
                                holeCards: [],
                                specialCards: isNewGame ? [] : (prevP?.specialCards ?? []),
                                specialCardLimit: isNewGame
                                    ? (config?.specialCardLimit ?? nextP.specialCardLimit)
                                    : (prevP?.specialCardLimit ?? nextP.specialCardLimit),
                                handType: '',
                                totalBet: 0,
                                roundBet: 0,
                                isTurn: false,
                                acted: false,
                                folded: nextP.folded,
                            };
                        }),
                    };

                    applyState(structuredClone(clearedState));
                    await nextFrame();
                };

                if (enteredPreflop) {
                    await clearTableStateForNewHand(nextState);
                }

                const blindAmounts = new Map<number, number>();
                if (enteredPreflop && previousState) {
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

                const animateInitialBlinds = async () => {
                    if (!enteredPreflop || !previousState) {
                        return;
                    }

                    for (const player of nextState.players) {
                        const blindAmount = blindAmounts.get(player.id) ?? 0;

                        if (blindAmount <= 0) continue;

                        const delay = spawnChipStream(`player-${player.id}`, "pot", blindAmount);

                        await wait(delay + timing.betChipAdded);
                        await updateIntermediateState(player.id, -blindAmount, blindAmount, blindAmount);
                    }
                };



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
                        const feltElem = document.querySelector(`.${styles.pokerFelt}`);
                        if (feltElem) {
                            const feltRect = feltElem.getBoundingClientRect();
                            sourceRect = new DOMRect(feltRect.left + feltRect.width / 2 - 31, feltRect.top + feltRect.height / 2 - 45, 62, 90);
                        } else {
                            sourceRect = new DOMRect(window.innerWidth / 2 - 31, window.innerHeight / 2 - 45, 62, 90);
                        }
                    }

                    const dealX = sourceRect.left - targetRect.left;
                    const dealY = sourceRect.top - targetRect.top;

                    element.style.setProperty("--deal-x", `${dealX}px`);
                    element.style.setProperty("--deal-y", `${dealY}px`);

                    element.classList.remove(styles.animatingDeal, styles.animatingDealFlipped, styles.animatingDissolve, styles.animatingFlip, styles.animatingFlipToBack);
                    void element.offsetWidth;
                    element.classList.add(animClass);

                    await wait(durationMs);

                    element.classList.remove(animClass);
                    element.style.removeProperty("--deal-x");
                    element.style.removeProperty("--deal-y");
                };

                const playSpecialCardUseAnimation = async (actorId: number, cardValue: string, slotIndex?: number) => {
                    const feltElem = document.querySelector(`.${styles.pokerFelt}`);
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
                        ? (slotIndex ?? lastPlayedSpecialSlotIndexRef.current ?? selectedSpecialCardIndex)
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
                        slotElem = document.querySelector(`[data-slot-attr="${targetSlotAttr}"]`) ?? document.querySelector(`[data-slot-attr^="special-"]`);
                    }

                    const animCard = document.createElement("div");
                    animCard.className = styles.animatedSpecialCardOverlay;
                    animCard.innerHTML = buildSpecialCardInnerHTML(cardValue, isSelf);
                    feltElem.appendChild(animCard);

                    // centering calculations
                    const animCardRect = animCard.getBoundingClientRect();
                    const cardWidth = animCardRect.width;
                    const cardHeight = animCardRect.height;

                    const centerBoardElem = document.querySelector(`.${styles.centerBoard}`) ?? feltElem;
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
                        slotCardInnerElem = slotElem.querySelector(`.${styles.cardInner}`) as HTMLElement | null;
                        if (slotCardInnerElem) {
                            slotCardInnerElem.style.opacity = "0";
                        }
                        if (slotElem.parentElement) {
                            slotElem.parentElement.style.pointerEvents = "none";
                        }
                        setHoveredSpecialIndex(prev => (prev === (playedSlotIndex ?? 0) ? null : prev));
                    } else if (!isSelf) {
                        const seatElem = document.querySelector(`[data-seat-id="${actorId}"]`);
                        if (seatElem) {
                            const seatRect = seatElem.getBoundingClientRect();
                            const seatCenterX = (seatRect.left + seatRect.width / 2) - feltOriginX;
                            const seatCenterY = (seatRect.top + seatRect.height / 2) - feltOriginY;

                            startX = seatCenterX - cardWidth / 2;
                            startY = seatCenterY - cardHeight / 2;
                        }
                    }

                    animCard.style.setProperty("--start-x", `${startX}px`);
                    animCard.style.setProperty("--start-y", `${startY}px`);
                    animCard.style.setProperty("--end-x", `${targetX}px`);
                    animCard.style.setProperty("--end-y", `${targetY}px`);

                    // controls special card use animations
                    try {
                        if (isSelf) {
                            soundManager.playSound("special_dissolve");
                            animCard.classList.add(styles.animMoveSelf);
                            await wait(timing.specialMove);
                            await wait(timing.specialPause);

                            animCard.classList.remove(styles.animMoveSelf);
                            animCard.classList.add(styles.animDissolveFaceUp);
                            await wait(timing.dissolve);
                        } else {
                            soundManager.playSound("special_dissolve");
                            animCard.classList.add(styles.animMoveOther);
                            await wait(timing.specialMove);

                            animCard.classList.remove(styles.animMoveOther);
                            animCard.classList.add(styles.animFlipReveal);
                            await wait(timing.flip);
                            await wait(timing.specialRevealPause);

                            animCard.classList.remove(styles.animFlipReveal);
                            animCard.classList.add(styles.animDissolveFlipped);
                            await wait(timing.dissolve);
                        }
                    } finally {
                        if (gameStateRef.current) {
                            const newState: GameStateData = JSON.parse(JSON.stringify(gameStateRef.current));
                            const player = newState.players.find(p => p.id === actorId);
                            if (player) {
                                const playedSlotCard = (isSelf &&
                                    playedSlotIndex !== null &&
                                    playedSlotIndex !== undefined &&
                                    playedSlotIndex >= 0 &&
                                    playedSlotIndex < player.specialCards.length)
                                    ? player.specialCards[playedSlotIndex]
                                    : null;
                                const idx = (playedSlotCard &&
                                    playedSlotCard.visibility === "visible" &&
                                    playedSlotCard.value === cardValue)
                                    ? playedSlotIndex!
                                    : player.specialCards.findIndex(
                                        c => c && c.visibility === "visible" && c.value === cardValue
                                    );
                                if (idx !== -1) {
                                    player.specialCards.splice(idx, 1);
                                    gameStateRef.current = newState;
                                    setGameState(newState);
                                }
                            }
                        }
                        if (slotCardInnerElem) {
                            slotCardInnerElem.style.opacity = "";
                        }
                        if (slotElem?.parentElement) {
                            slotElem.parentElement.style.pointerEvents = "";
                        }
                        if (animCard.parentNode) {
                            animCard.parentNode.removeChild(animCard);
                        }
                    }
                };

                const animateAction = async (event: MoveEvent, trackedBets: Map<number, number>) => {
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
                            await updateIntermediateState(event.actorId, -betDelta, targetRoundBet, targetTotalBet);

                            return;
                        }

                        case "fold":
                        case "timeout": {
                            if (event.actorId !== null) {
                                const viewState = cloneCurrentState();
                                const player = viewState.players.find(p => p.id === event.actorId);
                                if (player) {
                                    player.folded = true;
                                    applyState(structuredClone(viewState));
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
                                if (cardValue === "card_mimic") {
                                    if (actorId === currentMyId) {
                                        lastPlayedSpecialSlotIndexRef.current = null;
                                    }
                                } else if (getSpecialCardInfo(cardValue).isHeld) {
                                    if (actorId === currentMyId) {
                                        lastPlayedSpecialSlotIndexRef.current = null;
                                    }
                                    soundManager.playSound("button_click");
                                } else {
                                    await playSpecialCardUseAnimation(actorId, cardValue, action.slotIndex);
                                }
                            }
                            return;
                        }

                        case "discardSpecial": {
                            const viewState = cloneCurrentState();
                            const actorId = event.actorId;
                            const cardIndex = (action as any).cardIndex ?? (action as any).card_index ?? (action as any).index;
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
                                if (slotWrapper) {
                                    slotWrapper.style.pointerEvents = "none";
                                    setHoveredSpecialIndex(prev => (prev === cardIndex ? null : prev));
                                }
                                if (target) {
                                    soundManager.playSound("dissolve");
                                    await triggerInPlaceAnimation(target, target, styles.animatingDissolve, timing.dissolve);
                                    target.style.opacity = "0";
                                }

                                const player = viewState.players.find(p => p.id === actorId);
                                if (player && cardIndex >= 0 && cardIndex < player.specialCards.length) {
                                    player.specialCards.splice(cardIndex, 1);
                                    applyState(viewState);
                                    await nextFrame();
                                }

                                if (target) {
                                    target.style.opacity = "";
                                }
                                if (slotWrapper) {
                                    slotWrapper.style.pointerEvents = "";
                                }
                            }
                            return;
                        }
                    }
                };

                // animation target resolution fallback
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

                // card deal animation helper
                const executeCardDealAnimation = async ({
                    activeCards,
                    cardIndex,
                    nextCard,
                    refKey,
                    selectorFallback,
                    source,
                    viewState,
                    applyState,
                }: {
                    activeCards: (CardView | null)[];
                    cardIndex: number;
                    nextCard: CardView;
                    refKey: string;
                    selectorFallback?: string;
                    source: HTMLElement | null;
                    viewState: GameStateData;
                    applyState: (state: GameStateData) => void;
                }) => {
                    const needsFlip = nextCard.visibility === "visible";
                    const hiddenCard: CardView = needsFlip
                        ? ({ ...nextCard, visibility: "hidden" } as CardView)
                        : { visibility: "hidden" };

                    // start with card as face down
                    activeCards.push(hiddenCard);
                    applyState(structuredClone(viewState));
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
                            activeCards[cardIndex] = nextCard;
                            applyState(structuredClone(viewState));
                            await nextFrame();
                        } else {
                            activeCards[cardIndex] = nextCard;
                            applyState(structuredClone(viewState));
                            await nextFrame();
                        }
                    } else {
                        activeCards[cardIndex] = nextCard;
                        applyState(structuredClone(viewState));
                        await nextFrame();
                    }
                };

                const resolveHoleCardElement = (playerId: number, cardIndex: number): HTMLDivElement | null =>
                    cardInnerRefs.current[`hole-${playerId}-${cardIndex}`] ??
                    (holeSlotRefs.current[`${playerId}:${cardIndex}`]?.querySelector(`.${styles.cardInner}`) as HTMLDivElement | null) ??
                    (document.querySelector(`[data-hole-slot="${playerId}:${cardIndex}"] .${styles.cardInner}`) as HTMLDivElement | null);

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
                            : { visibility: "hidden" };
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

                const animateStructuralEvent = async (
                    event: MoveEvent,
                    nextState: GameStateData,
                    hideDealtHole: boolean,
                ): Promise<void> => {
                    if (!gameStateRef.current) return;

                    const applyState = (state: GameStateData) => {
                        gameStateRef.current = state;
                        setGameState(state);
                    };

                    const cloneCurrentState = (): GameStateData =>
                        JSON.parse(JSON.stringify(gameStateRef.current)) as GameStateData;

                    switch (event.action.type) {
                        case "dealHole":
                        case "dealSpecial": {
                            if (event.actorId === null) return;

                            const isSpecial = event.action.type === "dealSpecial";
                            const viewState = cloneCurrentState();
                            const player = viewState.players.find(c => c.id === event.actorId);
                            const nextPlayer = nextState.players.find(c => c.id === event.actorId);
                            if (!player || !nextPlayer) return;

                            const viewCards = isSpecial ? player.specialCards : player.holeCards;
                            const nextCards = isSpecial ? nextPlayer.specialCards : nextPlayer.holeCards;

                            if (nextCards.length < viewCards.length + event.action.count && viewCards.length > 0) {
                                if (isSpecial) {
                                    player.specialCards = [];
                                } else {
                                    player.holeCards = [];
                                }
                                applyState(structuredClone(viewState));
                                await nextFrame();
                            }

                            const activeCards = isSpecial ? player.specialCards : player.holeCards;

                            for (let i = 0; i < event.action.count; i += 1) {
                                const cardIndex = activeCards.length;
                                const nextCard = nextCards[cardIndex];
                                if (!nextCard) break;

                                if (!isSpecial) {
                                    viewState.deckCards = Math.max(0, viewState.deckCards - 1);
                                }

                                const currentMyId = myIdRef.current ?? myId;
                                const toSelf = event.actorId !== null && currentMyId !== null && event.actorId === currentMyId;
                                const sourceSlot = event.action.type === "dealSpecial" ? event.action.sourceSlot : undefined;
                                const sourceSlotElem =
                                    isSpecial && toSelf && sourceSlot !== undefined
                                        ? (specialSlotRefs.current[sourceSlot] ??
                                            (document.querySelector(`[data-slot-attr="special-${sourceSlot}"]`) as HTMLElement | null))
                                        : null;
                                const source = isSpecial
                                    ? sourceSlotElem ?? specialDeckRef.current ?? deckRef.current
                                    : deckRef.current;

                                // the special card deal animation varies depending on the target
                                // if it is to an opponent, send the card to the middle of their seat and dissolve
                                if (isSpecial && !toSelf) {
                                    soundManager.playSound("card_draw");
                                    activeCards.push(nextCard);
                                    applyState(structuredClone(viewState));
                                    await nextFrame();

                                    const target = await resolveTargetElement(
                                        `special-seat-${event.actorId}`,
                                        `[data-seat-id="${event.actorId}"] .${styles.cardInner}`
                                    );

                                    if (target) {
                                        await triggerInPlaceAnimation(target, source, styles.animatingDissolve, timing.dissolve);
                                    }
                                    // if to client, deal directly to the special card bar
                                } else {
                                    const refKey = isSpecial ? `special-${cardIndex}` : `hole-${event.actorId}-${cardIndex}`;
                                    const selectorFallback = isSpecial
                                        ? `[data-slot-attr="special-${cardIndex}"] .${styles.cardInner}`
                                        : `[data-hole-slot="${event.actorId}:${cardIndex}"] .${styles.cardInner}`;
                                    const dealtCard: CardView =
                                        !isSpecial && !toSelf && hideDealtHole
                                            ? { visibility: "hidden" }
                                            : nextCard;

                                    await executeCardDealAnimation({
                                        activeCards,
                                        cardIndex,
                                        nextCard: dealtCard,
                                        refKey,
                                        selectorFallback,
                                        source,
                                        viewState,
                                        applyState,
                                    });
                                }
                            }

                            return;
                        }

                        case "dealCommunity": {
                            const viewState = cloneCurrentState();

                            if (
                                nextState.communityCards.length <
                                viewState.communityCards.length + event.action.count &&
                                viewState.communityCards.length > 0
                            ) {
                                viewState.communityCards = [];
                                applyState(structuredClone(viewState));
                                await nextFrame();
                            }

                            for (let i = 0; i < event.action.count; i += 1) {
                                const cardIndex = viewState.communityCards.length;
                                const nextCard = nextState.communityCards[cardIndex];
                                if (!nextCard) break;

                                viewState.deckCards = Math.max(0, viewState.deckCards - 1);

                                await executeCardDealAnimation({
                                    activeCards: viewState.communityCards,
                                    cardIndex,
                                    nextCard,
                                    refKey: `community-${cardIndex}`,
                                    selectorFallback: `[data-community-slot="${cardIndex}"] .${styles.cardInner}`,
                                    source: deckRef.current,
                                    viewState,
                                    applyState,
                                });
                            }

                            return;
                        }

                        case "removeHole": {
                            if (event.actorId === null) return;

                            const viewState = cloneCurrentState();
                            const player = viewState.players.find(c => c.id === event.actorId);
                            const index = event.action.index;

                            if (!player || index < 0 || index >= player.holeCards.length) return;

                            const refKey = `hole-${event.actorId}-${index}`;
                            const target = cardInnerRefs.current[refKey] ??
                                (document.querySelector(`[data-hole-slot="${event.actorId}:${index}"] .${styles.cardInner}`) as HTMLDivElement | null);

                            if (target) {
                                soundManager.playSound("dissolve");
                                await triggerInPlaceAnimation(target, target, styles.animatingDissolve, timing.dissolve);
                            }

                            player.holeCards.splice(index, 1);
                            applyState(viewState);
                            await nextFrame();
                            return;
                        }

                        case "removeCommunity": {
                            const viewState = cloneCurrentState();
                            const index = event.action.index;

                            if (index < 0 || index >= viewState.communityCards.length) return;

                            const target = cardInnerRefs.current[`community-${index}`] ??
                                (document.querySelector(`[data-community-slot="${index}"] .${styles.cardInner}`) as HTMLDivElement | null);

                            if (target) {
                                soundManager.playSound("dissolve");
                                await triggerInPlaceAnimation(target, target, styles.animatingDissolve, timing.dissolve);
                            }

                            viewState.communityCards.splice(index, 1);
                            applyState(viewState);
                            await nextFrame();
                            return;
                        }

                        case "replaceHole": {
                            if (event.actorId === null) return;
                            const viewState = cloneCurrentState();
                            const player = viewState.players.find(c => c.id === event.actorId);
                            const nextPlayer = nextState.players.find(c => c.id === event.actorId);
                            const index = event.action.index;

                            if (!player || !nextPlayer || index < 0 || index >= nextPlayer.holeCards.length) return;

                            const nextCard = nextPlayer.holeCards[index];
                            if (!nextCard) return;

                            const target = resolveHoleCardElement(event.actorId, index);
                            await animateSingleCardDoubleFlip({
                                target,
                                currentCard: player.holeCards[index],
                                nextCard,
                                setHiddenCard: (hiddenCard) => {
                                    player.holeCards[index] = hiddenCard;
                                    applyState(structuredClone(viewState));
                                },
                                setFinalCard: () => {
                                    player.holeCards[index] = nextCard;
                                    applyState(structuredClone(viewState));
                                },
                            });
                            return;
                        }

                        case "replaceCommunity": {
                            const viewState = cloneCurrentState();
                            const index = event.action.index;
                            if (index < 0 || index >= nextState.communityCards.length) return;

                            const nextCard = nextState.communityCards[index];
                            if (!nextCard) return;

                            const target = cardInnerRefs.current[`community-${index}`] ??
                                (document.querySelector(`[data-community-slot="${index}"] .${styles.cardInner}`) as HTMLDivElement | null);

                            await animateSingleCardDoubleFlip({
                                target,
                                currentCard: viewState.communityCards[index],
                                nextCard,
                                setHiddenCard: (hiddenCard) => {
                                    viewState.communityCards[index] = hiddenCard;
                                    applyState(structuredClone(viewState));
                                },
                                setFinalCard: () => {
                                    viewState.communityCards[index] = nextCard;
                                    applyState(structuredClone(viewState));
                                },
                            });
                            return;
                        }

                        case "replaceSpecial": {
                            if (event.actorId === null) return;
                            const currentMyId = myIdRef.current ?? myId;
                            if (event.actorId !== currentMyId) return;

                            const viewState = cloneCurrentState();
                            const player = viewState.players.find(c => c.id === event.actorId);
                            const nextPlayer = nextState.players.find(c => c.id === event.actorId);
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
                                    player.specialCards[index] = hiddenCard;
                                    applyState(structuredClone(viewState));
                                },
                                setFinalCard: () => {
                                    player.specialCards[index] = nextCard;
                                    applyState(structuredClone(viewState));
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
                            const targetPlayerId = event.action.targetId;
                            const viewState = cloneCurrentState();
                            const actor = viewState.players.find(p => p.id === event.actorId);
                            const targetPlayer = viewState.players.find(p => p.id === targetPlayerId);
                            const nextActor = nextState.players.find(p => p.id === event.actorId);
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

                                actor.holeCards = hideVisible(nextActor.holeCards);
                                targetPlayer.holeCards = hideVisible(nextTarget.holeCards);
                                applyState(structuredClone(viewState));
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

                                actor.holeCards = nextActor.holeCards;
                                targetPlayer.holeCards = nextTarget.holeCards;
                                applyState(structuredClone(viewState));
                                await nextFrame();
                            } finally {
                                for (const el of touchedTargets) {
                                    el.classList.remove(styles.animatingFlip, styles.animatingFlipToBack);
                                }
                            }
                            return;
                        }

                        case "revealCard": {
                            const viewState = cloneCurrentState();
                            const { targetId, cardIndex } = event.action;

                            const player = viewState.players.find(c => c.id === targetId);
                            const nextPlayer = nextState.players.find(c => c.id === targetId);
                            if (!player || !nextPlayer) return;

                            const revealedCard = nextPlayer.holeCards[cardIndex];
                            if (!revealedCard || revealedCard.visibility !== "visible" || !player.holeCards[cardIndex]) return;
                            if (player.holeCards[cardIndex]?.visibility === "visible") return;

                            player.holeCards[cardIndex] = { ...revealedCard, visibility: "hidden" } as CardView;
                            applyState(structuredClone(viewState));
                            await nextFrame();
                            await nextFrame();

                            const target = cardInnerRefs.current[`hole-${targetId}-${cardIndex}`] ??
                                (holeSlotRefs.current[`${targetId}:${cardIndex}`]?.querySelector(`.${styles.cardInner}`) as HTMLDivElement | null) ?? null;

                            if (target) {
                                soundManager.playSound("card_draw");
                                await triggerInPlaceAnimation(target, target, styles.animatingFlip, timing.flip);
                                target.classList.add(styles.cardFlipped);
                            }

                            player.holeCards[cardIndex] = revealedCard;
                            applyState(structuredClone(viewState));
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

                        case "swapBot":
                        case "swapHuman":
                        case "action":
                            return;
                    }
                };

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

                const animatePotDistribution = async (baseState: GameStateData) => {
                    for (const nextPlayer of nextState.players) {
                        const basePlayer = baseState.players.find((player) => player.id === nextPlayer.id);

                        if (!basePlayer) continue;

                        const potEndChips = nextPlayer.chips - (afterShowdownGainByPlayer.get(nextPlayer.id) ?? 0);
                        const gain = potEndChips - basePlayer.chips;
                        if (gain <= 0) continue;

                        const delay = spawnChipStream("pot", `player-${nextPlayer.id}`, gain);

                        await wait(delay + timing.betChipAdded);

                        if (gameStateRef.current) {
                            const updated = JSON.parse(JSON.stringify(gameStateRef.current)) as GameStateData;
                            const player = updated.players.find(p => p.id === nextPlayer.id);
                            if (player) player.chips += gain;
                            updated.overallSum = Math.max(0, updated.overallSum - gain);
                            applyState(updated);
                        }
                    }
                };

                if (!previousState) {
                    applyState(nextState);
                    continue;
                }

                if (enteredPreflop) {
                    for (const ev of preHandEvents) {
                        if (ev.action.type === "gainChips" && ev.actorId !== null) {
                            await animateExternalChipGain(ev.actorId, ev.action.amount);
                        } else if (ev.action.type === "loseChips" && ev.actorId !== null) {
                            await animateExternalChipLoss(ev.actorId, ev.action.amount, ev.action.targetSlot);
                        } else if (ev.action.type === "dealSpecial") {
                            await animateStructuralEvent(ev, nextState, false);
                        }
                    }
                }

                await animateInitialBlinds();

                const trackedBets = new Map<number, number>(
                    previousState.players.map((player) => {
                        const initialBet = enteredPreflop
                            ? (blindAmounts.get(player.id) ?? 0)
                            : player.totalBet;
                        return [player.id, initialBet];
                    }),
                );

                if (deckCardsDealtInBatch > 0 && gameStateRef.current) {
                    gameStateRef.current.deckCards = (nextState.deckCards ?? 52) + deckCardsDealtInBatch;
                    setGameState({ ...gameStateRef.current });
                }

                let sawActionInBatch = false;
                for (const event of remainingEvents) {
                    if (event.action.type === "action") {
                        sawActionInBatch = true;
                        await animateAction(event, trackedBets);
                    } else {
                        const hideDealtHole = enteredShowdown && !sawActionInBatch;
                        await animateStructuralEvent(event, nextState, hideDealtHole);
                    }
                }

                const postEventsState = cloneCurrentState();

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

                    applyState(structuredClone(preFlipState));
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
                                    triggerInPlaceAnimation(targetElem, targetElem, styles.animatingFlip, timing.flip)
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

                    applyState(structuredClone(finalRevealState));
                    await nextFrame();

                    await wait(timing.showdown);
                    await animatePotDistribution(postEventsState);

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
        const handleLobbyUpdate = (data: { players: PlayerLobbyInfo[] }) => setLobbyPlayers(data.players);

        const handleGameUpdate = (data: unknown) => {
            const response = (typeof data === "string" ? JSON.parse(data) : data) as MoveResult;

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
                    turnStartTimeRef.current = null;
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
            processEventQueue();
        };

        const handleGameConfig = (data: GameConfig) => setConfig(data);

        const handleInfo = (msg: string) => showToast(msg, "info");
        const handleError = (msg: string) => showToast(msg, "error");
        const handleWarning = (msg: string) => showToast(msg, "warning");

        const handleTurnTimerStarted = (data: { turnPlayerId: number; duration: number; deadline: number; remainingMs?: number }) => {
            const localRemainingMs = typeof data.remainingMs === "number"
                ? Math.max(0, data.remainingMs)
                : Math.max(0, data.deadline - Date.now());
            activeTurnPlayerIdRef.current = data.turnPlayerId;
            turnDeadlineRef.current = Date.now() + localRemainingMs;
            turnStartTimeRef.current = Date.now();
            setTurnTimeRemaining(Math.max(0, Math.ceil(localRemainingMs / 1000)));
            setTurnStateTick(t => t + 1);
        };

        const handleDraftTimerStarted = (data: { duration: number; deadline: number }) => {
            draftDeadlineRef.current = data.deadline;
            setDraftTimeRemaining(data.duration);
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

    const startNextRound = () => {
        if (!socket || !isHost) return;
        socket.emit("startGame");
    };

    const voteNextRound = () => {
        if (!socket) return;
        socket.emit("voteNextRound");
    };

    const leaveGame = () => {
        if (socket) socket.emit("leaveGame");
        navigate('/');
    };

    const selectSpecialTarget = (playerId: number) => {
        if (!selectedSpecialCardValue || playerId === myId) return;

        const info = getSpecialCardInfo(selectedSpecialCardValue);
        if (info.target !== "other" && info.target !== "otherCard") return;

        setSelectedSpecialTarget(playerId);
        setSelectedTargetCardIndex(null);
    };

    const selectTargetCardIndex = (cardIndex: number, targetPlayerId?: number | null) => {
        if (!selectedSpecialCardValue) return;

        const info = getSpecialCardInfo(selectedSpecialCardValue);
        if (info.target === "communityCard") {
            setSelectedSpecialTarget(null);
            setSelectedTargetCardIndex(cardIndex);
        } else if (info.target === "selfCard") {
            if (myId != null) setSelectedSpecialTarget(myId);
            setSelectedTargetCardIndex(cardIndex);
        } else if (info.target === "selfOrCommunityCard") {
            setSelectedSpecialTarget(targetPlayerId ?? null);
            setSelectedTargetCardIndex(cardIndex);
        } else if (info.target === "otherCard" && selectedSpecialTarget !== null) {
            setSelectedTargetCardIndex(cardIndex);
        }
    };

    const playSelectedSpecialCard = () => {
        if (!socket || !selectedSpecialCardValue) return;

        const info = getSpecialCardInfo(selectedSpecialCardValue);
        if (info.isHeld && !info.isUsableHeld) return;
        let targetId: number | undefined;
        let cardIndex: number | undefined;

        switch (info.target) {
            case "none":
                break;

            case "other":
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

            case "otherCard":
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

        sendPlayerMove(`special ${selectedSpecialCardValue} ${targetId ?? "none"} ${cardIndex ?? "none"} ${selectedSpecialCardIndex ?? "none"}`);

        cancelSelectedSpecialCard();
    };

    const cancelSelectedSpecialCard = () => {
        setSelectedSpecialCardIndex(null);
        setSelectedSpecialTarget(null);
        setSelectedTargetCardIndex(null);
        setHoveredSpecialIndex(null);
    };

    const discardSelectedSpecialCard = () => {
        if (!socket || selectedSpecialCardIndex == null) return;
        sendPlayerMove(`discardspecial ${selectedSpecialCardIndex}`);
        cancelSelectedSpecialCard();
    };

    const sendPlayerMove = (moveStr: string) => {
        if (!socket) return;
        turnDeadlineRef.current = null;
        turnStartTimeRef.current = null;
        setTurnTimeRemaining(null);
        if (turnTimerIntervalRef.current) {
            clearInterval(turnTimerIntervalRef.current);
            turnTimerIntervalRef.current = null;
        }
        socket.emit("playerMove", moveStr);
    };

    const pickWinnerDraft = (choiceIndex: number) => {
        if (!socket) return;
        socket.emit("winnerDraftPick", choiceIndex);
    };

    const skipWinnerDraft = () => {
        if (!socket) return;
        socket.emit("winnerDraftSkip");
    };

    const isMyTurn = meInGame?.isTurn && gameState?.roundName !== "room" && gameState?.roundName !== "preround" && gameState?.roundName !== "winnerdraft" && gameState?.roundName !== "showdown";
    const currentBetToCall = (gameState?.highestBet || 0) - (meInGame?.roundBet || 0);

    const anteMult = gameState?.modifierVars?.anteMult ?? 1;
    const effectiveMinRaise = Math.round((config?.minRaise ?? 10) * anteMult);

    const maxBetMult = config?.maxBetMultiplier ?? 25;
    const isUncapped = maxBetMult <= 0 || maxBetMult >= 55;
    const effectiveBlind = Math.round((config?.blindSize ?? 20) * anteMult);
    const fallbackMaxBet = isUncapped ? null : effectiveBlind * maxBetMult;
    const effectiveMaxBet = gameState?.maxBet !== undefined ? gameState.maxBet : fallbackMaxBet;

    const isPlayerAtMaxBet = effectiveMaxBet !== null && (meInGame?.totalBet ?? 0) >= effectiveMaxBet;
    const remainingHandCapacity = effectiveMaxBet !== null ? Math.max(0, effectiveMaxBet - (meInGame?.totalBet ?? 0)) : Infinity;
    const callPortion = Math.min(Math.max(0, currentBetToCall), meInGame?.chips ?? 0, remainingHandCapacity);
    const maxRaiseFromCap = Math.max(0, remainingHandCapacity - callPortion);
    const maxRaiseFromChips = Math.max(0, (meInGame?.chips ?? 0) - Math.max(0, currentBetToCall));
    const maxRaisePossible = Math.max(0, Math.min(maxRaiseFromChips, maxRaiseFromCap));
    const canRaise = isMyTurn && !meInGame.acted && !isPlayerAtMaxBet && maxRaisePossible > 0;
    const actualCallCost = Math.min(Math.max(0, currentBetToCall), meInGame?.chips ?? 0, remainingHandCapacity);
    const minRaisePossible = Math.min(effectiveMinRaise, maxRaisePossible);

    useEffect(() => {
        if (maxRaisePossible > 0) {
            const clamped = Math.max(minRaisePossible, Math.min(maxRaisePossible, raiseAmount || minRaisePossible));
            if (clamped !== raiseAmount) {
                setRaiseAmount(clamped);
            }
        }
    }, [minRaisePossible, maxRaisePossible]);

    const activeModifiers: ActiveModifierInfo[] = useMemo(() => {
        const typeCounts = new Map<string, number>();
        return (gameState?.modifiers ?? []).map((m: any, idx: number) =>
            parseModifier(m, idx, config?.blindSize, gameState?.modifierVars?.anteMult, gameState?.modifierVars?.potMult, {
                myId,
                players: gameState?.players,
                lobbyPlayers,
                totalPot: gameState?.overallSum,
                typeCounts,
            })
        );
    }, [gameState?.modifiers, config?.blindSize, gameState?.modifierVars?.anteMult, gameState?.modifierVars?.potMult, gameState?.overallSum, myId, gameState?.players, lobbyPlayers]);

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

        const isRoundActive = roundNameRef.current && roundNameRef.current !== "room" && roundNameRef.current !== "preround" && roundNameRef.current !== "showdown";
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
        if (!isMyTurn || gameState?.roundName === "winnerdraft" || gameState?.roundName === "showdown" || gameState?.roundName === "preround" || gameState?.roundName === "room") {
            cancelSelectedSpecialCard();
        }
    }, [gameState?.roundName, isMyTurn]);

    return (
        <div className={styles.gameContainer}>
            <WinnerDraftModal
                options={!isAnimating && gameState?.winnerDraftOptions && gameState.winnerDraftOptions.length > 0 ? gameState.winnerDraftOptions : null}
                timeRemaining={draftTimeRemaining}
                blindSize={config?.blindSize}
                anteMult={gameState?.modifierVars?.anteMult}
                gambleSuccessChance={gameState?.modifierVars?.gambleSuccessChance}
                lastPlayedConsumable={gameState?.modifierVars?.lastPlayedConsumable}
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
                backToRoom={() => navigate(`/lobby/${roomId}`)}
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
                <div className={styles.pokerFelt}>
                    <canvas ref={canvasRef} className={styles.chipCanvas} />

                    {showTurnTimerOverlay && (
                        <div className={styles.timeOverlay}>
                            <div key={turnTimeRemaining} className={styles.timeText}>
                                {turnTimeRemaining}
                            </div>
                        </div>
                    )}

                    {gameState?.roundName !== "room" && (
                        <div className={styles.centerBoard}>
                            <div className={styles.communityCardsWrapper}>
                                <div className={styles.deckStack} ref={deckRef}>
                            {(() => {
                                const hiddenCard: CardView = { visibility: "hidden" };
                                const remainingCards = gameState?.deckCards ?? 52;
                                const layerCount = Math.max(1, Math.ceil(remainingCards / 4));

                                return Array.from({ length: layerCount }).map((_, i) => (
                                    <div
                                        key={`deck-layer-${i}`}
                                        className={styles.deckCardLayer}
                                        style={{ transform: `translateY(${-i * 2}px)`, zIndex: i + 1 }}
                                    >
                                        <CardFaces card={hiddenCard} cardType="playing" />
                                    </div>
                                ));
                            })()}
                        </div>

                        <div className={styles.potDisplay} ref={potRef}>
                            Pot: <strong>{gameState?.overallSum || 0}</strong>
                        </div>

                        <div className={styles.specialDeckStack} ref={specialDeckRef}>
                            {(() => {
                                const specialDeckLayerCount = Math.ceil(config?.specialCardLimit ?? 0);
                                if (specialDeckLayerCount <= 0) return null;
                                const hiddenSpecialCard: CardView = { visibility: "hidden" };

                                return Array.from({ length: specialDeckLayerCount }).map((_, i) => (
                                    <div
                                        key={`special-deck-layer-${i}`}
                                        className={styles.specialDeckCard}
                                        style={{ transform: `translateY(${-i * 2}px)`, zIndex: i + 1 }}
                                    >
                                        <CardFaces card={hiddenSpecialCard} cardType="special" />
                                    </div>
                                ));
                            })()}
                        </div>

                        <CardSlotBar
                            cards={gameState?.communityCards ?? []}
                            initialSlotLimit={5}
                            containerClassName={styles.communityCards}
                            renderCard={(card, idx) => {
                                const selectedSpecialInfo = selectedSpecialCardValue ? getSpecialCardInfo(selectedSpecialCardValue) : null;
                                const canTargetCommunity =
                                    (selectedSpecialInfo?.target === "communityCard" || selectedSpecialInfo?.target === "selfOrCommunityCard") &&
                                    (card !== null || selectedSpecialCardValue === "draw_card_community");
                                const isSelectedCard = canTargetCommunity && selectedSpecialTarget === null && selectedTargetCardIndex === idx;

                                return (
                                    <div
                                        key={`community-slot-${idx}`}
                                        ref={el => { communitySlotRefs.current[idx] = el; }}
                                        className={`
                                            ${styles.cardSlot}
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
                                        {card && (
                                            <PlayingCard
                                                card={card}
                                                innerRef={el => { cardInnerRefs.current[`community-${idx}`] = el; }}
                                            />
                                        )}
                                    </div>
                                );
                            }}
                        />
                            </div>
                        </div>
                    )}

                {(() => {
                    const players = gameState?.players ?? [];
                    const totalSeats = players.length;
                    const myPlayerIndex = myId !== null ? players.findIndex(pl => pl.id === myId) : -1;
                    const seatOffset = myPlayerIndex > 0 ? myPlayerIndex : 0;
                    const orderedPlayers = seatOffset > 0
                        ? [...players.slice(seatOffset), ...players.slice(0, seatOffset)]
                        : players;

                    return orderedPlayers.map((p, seatIndex) => {
                    const baseAngle = (seatIndex / totalSeats) * 2 * Math.PI + Math.PI / 2;
                    const rx = 47;
                    const ry = 36.5;

                    // deformation coefficient
                    const k = (rx - ry) / (rx + ry);
                    // correction estimation
                    const angle = baseAngle + k * Math.sin(2 * baseAngle);

                    const left = 50 + rx * Math.cos(angle);
                    const top = 50 + ry * Math.sin(angle);

                    const lobbyInfo = lobbyPlayers.find(lp => lp.id === p.id);
                    const isMe = p.id === myId;
                    const isSelectedTarget = selectedSpecialTarget === p.id;
                    const borderColour = isSelectedTarget
                        ? "var(--input-focus-colour)"
                        : (p.isTurn && gameState?.roundName !== "room")
                            ? "var(--input-focus-colour)"
                            : boxBorderColour;
                    const selectedSpecialInfo = selectedSpecialCardValue ? getSpecialCardInfo(selectedSpecialCardValue) : null;
                    const canTargetPlayer = (selectedSpecialInfo?.target === "other" || selectedSpecialInfo?.target === "otherCard") && p.id !== myId && !p.folded;

                    return (
                        <div
                            key={p.id}
                            data-seat-id={p.id}
                            ref={(el) => { seatRefs.current[p.id] = el; }}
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
                                                    (!isMe && selectedSpecialInfo.target === "otherCard" && selectedSpecialTarget === p.id)
                                                );
                                                const isSelectedHoleCard = Boolean(
                                                    canTargetHoleCard &&
                                                    selectedTargetCardIndex === cardIndex &&
                                                    (!isMe || selectedSpecialInfo?.target !== "selfOrCommunityCard" || selectedSpecialTarget === p.id)
                                                );

                                                return (
                                                    <div
                                                        data-hole-slot={`${p.id}:${cardIndex}`}
                                                        ref={element => { holeSlotRefs.current[`${p.id}:${cardIndex}`] = element; }}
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
                                                            innerRef={element => {
                                                                cardInnerRefs.current[`hole-${p.id}-${cardIndex}`] = element;
                                                            }}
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
                                                        card={{ visibility: "hidden" }}
                                                        innerRef={element => {
                                                            cardInnerRefs.current[`special-seat-${p.id}`] = element;
                                                        }}
                                                    />
                                                </div>
                                            </div>
                                        )}
                                    </>
                                )}
                            </PixelBox>
                        </div>
                    );
                });
                })()}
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
                                                    {card && (card as any).visibility === "visible" && (card as any).value && hoveredSpecialIndex === index && (() => {
                                                        const cardValue = (card as any).value as string;
                                                        let saplingPayout: number | undefined;
                                                        if (cardValue === "chip_sapling") {
                                                            let saplingIdx = 0;
                                                            for (let i = 0; i < index; i += 1) {
                                                                const prevCard = meInGame.specialCards[i];
                                                                if (prevCard?.visibility === "visible" && prevCard.value === "chip_sapling") {
                                                                    saplingIdx += 1;
                                                                }
                                                            }
                                                            saplingPayout = meInGame.saplingPayouts?.[saplingIdx];
                                                        }
                                                        const cardInfo = getSpecialCardInfo(
                                                            cardValue,
                                                            config?.blindSize,
                                                            gameState?.modifierVars?.anteMult,
                                                            gameState?.modifierVars?.gambleSuccessChance,
                                                            saplingPayout,
                                                            meInGame.vendingStock,
                                                            gameState?.modifierVars?.lastPlayedConsumable,
                                                            meInGame.recyclesRemaining
                                                        );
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
                                                                        {cardInfo.target === "other" &&
                                                                            selectedSpecialTarget === null && <span className={styles.specialSelectionInstruction}>Select an opponent</span>}

                                                                        {cardInfo.target === "selfCard" &&
                                                                            cardInfo.requiresTargetIndex &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select one of your own hole cards</span>}

                                                                        {cardInfo.target === "selfOrCommunityCard" &&
                                                                            cardInfo.requiresTargetIndex &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select a hole or community card</span>}

                                                                        {cardInfo.target === "otherCard" &&
                                                                            cardInfo.requiresTargetIndex &&
                                                                            selectedSpecialTarget !== null &&
                                                                            selectedTargetCardIndex === null && <span className={styles.specialSelectionInstruction}>Select an opponent hole card</span>}

                                                                        {cardInfo.target === "communityCard" &&
                                                                            cardInfo.requiresTargetIndex &&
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
                                                        slotRef={element => {
                                                            specialSlotRefs.current[index] = element;
                                                        }}
                                                        innerRef={element => {
                                                            cardInnerRefs.current[`special-${index}`] = element;
                                                        }}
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
                                const selectedInfo = getSpecialCardInfo(
                                    selectedSpecialCardValue,
                                    config?.blindSize,
                                    gameState?.modifierVars?.anteMult,
                                    gameState?.modifierVars?.gambleSuccessChance,
                                    undefined,
                                    meInGame.vendingStock,
                                    gameState?.modifierVars?.lastPlayedConsumable,
                                    meInGame.recyclesRemaining
                                );
                                const isSelectedHeld = Boolean(selectedInfo.isHeld);
                                const isSelectedUsableHeld = Boolean(selectedInfo.isUsableHeld);
                                const vendingCost = (config?.blindSize ?? 20) <= 0
                                    ? 0
                                    : Math.max(1, Math.round((config?.blindSize ?? 20) * (gameState?.modifierVars?.anteMult ?? 1) * 0.5));
                                const vendingBlocked =
                                    selectedSpecialCardValue === "vending_machine" &&
                                    ((meInGame.vendingStock ?? 0) <= 0 ||
                                        meInGame.chips < vendingCost ||
                                        meInGame.specialCards.length >= (meInGame.specialCardLimit ?? config?.specialCardLimit ?? 0));
                                const draftStarBlocked =
                                    selectedSpecialCardValue === "draft_star" &&
                                    gameState?.roundName !== "preflop";
                                const cardMimicBlocked =
                                    selectedSpecialCardValue === "card_mimic" &&
                                    !gameState?.modifierVars?.lastPlayedConsumable;
                                const canUseSelectedSpecial = (!isSelectedHeld || isSelectedUsableHeld) && !vendingBlocked && !draftStarBlocked && !cardMimicBlocked;
                                const canRecycleSelected =
                                    !isSelectedHeld &&
                                    (meInGame.recyclesRemaining ?? 0) > 0 &&
                                    meInGame.specialCards.length <= (meInGame.specialCardLimit ?? config?.specialCardLimit ?? 0);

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
                                    <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove("call")}>
                                        <PixelBox innerClassName={`${styles.btnInner} ${currentBetToCall > 0 ? styles.btnPrimary : ''}`} borderColour={boxBorderColour}>
                                            {currentBetToCall <= 0 ? "Check" : (actualCallCost <= 0 ? "Call" : `Call (${actualCallCost})`)}
                                        </PixelBox>
                                    </button>

                                    {canRaise && (
                                        <>
                                            <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove(`raise ${raiseAmount}`)}>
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

                                    <button type="button" className={styles.btnWrapper} disabled={meInGame.acted || isAnimating} onClick={() => sendPlayerMove("fold")}>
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
                        {leaveGameText.current}
                    </PixelBox>
                </button>
            </footer>
        </div>
    );
}