import buttonClickSfx from '../assets/sfx/button_click.mp3';
import buttonHoverSfx from '../assets/sfx/button_hover.mp3';
import cardDraw1Sfx from '../assets/sfx/card_draw_1.mp3';
import cardDraw2Sfx from '../assets/sfx/card_draw_2.mp3';
import foldSfx from '../assets/sfx/fold.mp3';
import specialDissolveSfx from '../assets/sfx/special_card_dissolve.mp3';
import dissolveSfx from '../assets/sfx/dissolve.mp3';
import toastSuccessSfx from '../assets/sfx/toast_success.mp3';
import toastErrorSfx from '../assets/sfx/toast_warning.mp3';
import callSfx from '../assets/sfx/call.mp3';
import countdownSfx from '../assets/sfx/countdown.mp3';

export type SoundEffect =
    | "button_click"
    | "button_hover"
    | "card_draw"
    | "fold"
    | "special_dissolve"
    | "dissolve"
    | "toast"
    | "toast_success"
    | "toast_error"
    | "call"
    | "countdown";

class SoundManager {
    private audioContext: AudioContext | null = null;
    private countdownArrayBufferPromise: Promise<ArrayBuffer | null> | null = null;
    private countdownAudioBuffer: AudioBuffer | null = null;
    private countdownDecodeInFlight: boolean = false;
    private chipNoiseBuffers: AudioBuffer[] = [];
    private chipNoiseSampleRate: number | null = null;
    private soundPool: Map<string, HTMLAudioElement[]> = new Map();
    private audioSources: Map<string, string> = new Map();
    private soundVolumeMultipliers: Map<string, number> = new Map([
        ["button_click", 0.50],
        ["button_hover", 0.30],
        ["card_draw_1", 0.34],
        ["card_draw_2", 0.34],
        ["fold", 0.85],
        ["special_dissolve", 0.65],
        ["dissolve", 0.75,],
        ["toast", 0.5],
        ["toast_success", 0.5],
        ["toast_error", 0.5],
        ["call", 0.8],
        ["chips", 4.0],
        ["countdown", 0.4],
    ]);
    private toggleDrawState: boolean = false;
    private isMuted: boolean = false;
    private volume: number = 0.6;

    constructor() {
        this.audioSources.set("button_click", buttonClickSfx);
        this.audioSources.set("button_hover", buttonHoverSfx);
        this.audioSources.set("card_draw_1", cardDraw1Sfx);
        this.audioSources.set("card_draw_2", cardDraw2Sfx);
        this.audioSources.set("fold", foldSfx);
        this.audioSources.set("special_dissolve", specialDissolveSfx);
        this.audioSources.set("dissolve", dissolveSfx);
        this.audioSources.set("toast", toastSuccessSfx);
        this.audioSources.set("toast_success", toastSuccessSfx);
        this.audioSources.set("toast_error", toastErrorSfx);
        this.audioSources.set("call", callSfx);
        this.audioSources.set("countdown", countdownSfx);

        if (typeof window !== "undefined") {
            try {
                const countdownAudio = new Audio(countdownSfx);
                countdownAudio.preload = "auto";
                this.soundPool.set("countdown", [countdownAudio]);
            } catch { }
            if (typeof fetch === "function") {
                this.countdownArrayBufferPromise = fetch(countdownSfx)
                    .then(res => (res.ok ? res.arrayBuffer() : null))
                    .catch(() => null);
            }
        }

        if (typeof window !== "undefined" && window.localStorage) {
            const savedVol = localStorage.getItem("globalVolume");
            if (savedVol !== null) {
                const parsed = parseFloat(savedVol);
                if (Number.isFinite(parsed)) {
                    this.volume = Math.min(1, Math.max(0, parsed));
                }
            }
            const savedMute = localStorage.getItem("globalMuted");
            if (savedMute === "true") {
                this.isMuted = true;
            }
        }
    }

    private getAudioContext(): AudioContext | null {
        if (typeof window === "undefined") return null;
        if (!this.audioContext) {
            const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
            if (AudioCtx) {
                this.audioContext = new AudioCtx();
            }
        }
        if (this.audioContext && this.audioContext.state === "suspended") {
            this.audioContext.resume().catch(() => { });
        }
        this.ensureCountdownBufferDecoded();
        return this.audioContext;
    }

    private ensureCountdownBufferDecoded() {
        const ctx = this.audioContext;
        if (!ctx || this.countdownAudioBuffer || this.countdownDecodeInFlight || !this.countdownArrayBufferPromise) {
            return;
        }
        this.countdownDecodeInFlight = true;
        this.countdownArrayBufferPromise
            .then(async buf => {
                if (!buf || !this.audioContext) return;
                try {
                    const copy = buf.slice(0);
                    this.countdownAudioBuffer = await this.audioContext.decodeAudioData(copy);
                } catch { }
            })
            .catch(() => { })
            .finally(() => {
                this.countdownDecodeInFlight = false;
            });
    }

    public setSoundVolumeMultiplier(sound: string, multiplier: number) {
        this.soundVolumeMultipliers.set(sound, Math.min(2, Math.max(0, multiplier)));
    }

    public playSound(sound: SoundEffect, volumeScale: number = 1.0) {
        if (this.isMuted || this.volume <= 0) return;

        let soundKey: string = sound;
        if (sound === "card_draw") {
            this.toggleDrawState = !this.toggleDrawState;
            soundKey = this.toggleDrawState ? "card_draw_1" : "card_draw_2";
        }

        const src = this.audioSources.get(soundKey);
        if (!src) return;

        try {
            let pool = this.soundPool.get(soundKey);
            if (!pool) {
                pool = [];
                this.soundPool.set(soundKey, pool);
            }

            let audio = pool.find(a => a.paused || a.ended);
            if (!audio) {
                if (pool.length < 10) {
                    audio = new Audio(src);
                    pool.push(audio);
                } else {
                    audio = pool.shift()!;
                    pool.push(audio);
                }
            }
            try {
                audio.currentTime = 0;
            } catch { }

            const soundMultiplier = this.soundVolumeMultipliers.get(soundKey) ?? 0.5;
            audio.volume = Math.min(1, Math.max(0, this.volume * soundMultiplier * volumeScale));
            audio.play().catch(() => { });
        } catch (e) { }
    }

    public setChipVolumeMultiplier(multiplier: number) {
        this.soundVolumeMultipliers.set("chips", Math.min(3, Math.max(0, multiplier)));
    }

    public playChipStreamSFX(chipCount: number, durationMs: number) {
        if (this.isMuted || this.volume <= 0) return;

        try {
            const ctx = this.getAudioContext();
            if (!ctx) return;

            const clackDuration = 0.025;
            const totalDurationSec = Math.max(0.15, durationMs / 1000);
            const maxClacksForDuration = Math.max(2, Math.ceil(totalDurationSec * 22));
            const numClacks = Math.max(1, Math.min(Math.round(chipCount), maxClacksForDuration));
            const spanSec = Math.max(0, totalDurationSec - clackDuration);
            const intervalSec = numClacks > 1 ? spanSec / (numClacks - 1) : 0;

            const now = ctx.currentTime;
            const chipMult = this.soundVolumeMultipliers.get("chips") ?? 1.0;

            const poolSize = 6;
            const bufferSize = Math.max(1, Math.floor(ctx.sampleRate * clackDuration));
            if (
                this.chipNoiseSampleRate !== ctx.sampleRate ||
                this.chipNoiseBuffers.length === 0
            ) {
                this.chipNoiseBuffers = [];
                for (let b = 0; b < poolSize; b++) {
                    const buffer = ctx.createBuffer(1, bufferSize, ctx.sampleRate);
                    const data = buffer.getChannelData(0);
                    for (let j = 0; j < bufferSize; j++) {
                        data[j] = (Math.random() * 2 - 1) * Math.exp(-j / (bufferSize * 0.2));
                    }
                    this.chipNoiseBuffers.push(buffer);
                }
                this.chipNoiseSampleRate = ctx.sampleRate;
            }
            const noiseBuffers = this.chipNoiseBuffers;

            for (let i = 0; i < numClacks; i++) {
                const time = now + i * intervalSec;
                const baseFreq = 2600 + (Math.random() * 400 - 200);

                const noiseNode = ctx.createBufferSource();
                noiseNode.buffer = noiseBuffers[i % noiseBuffers.length];

                const filter = ctx.createBiquadFilter();
                filter.type = "bandpass";
                filter.frequency.setValueAtTime(baseFreq, time);
                filter.Q.setValueAtTime(6, time);

                const gainNode = ctx.createGain();
                const vol = Math.min(1, Math.max(0, (this.volume * (0.35 + Math.random() * 0.15)) * chipMult));
                if (isNaN(vol) || !isFinite(vol)) continue;

                gainNode.gain.setValueAtTime(vol, time);
                gainNode.gain.exponentialRampToValueAtTime(0.001, time + clackDuration);

                noiseNode.connect(filter);
                filter.connect(gainNode);
                gainNode.connect(ctx.destination);

                noiseNode.start(time);
                noiseNode.stop(time + clackDuration);
            }
        } catch (e) { }
    }

    public initGlobalListeners() {
        if (typeof window === "undefined") return;
        if ((window as unknown as { _soundListenersInit?: boolean })._soundListenersInit) return;
        (window as unknown as { _soundListenersInit?: boolean })._soundListenersInit = true;

        const isClickSoundDisabled = (el: Element): boolean =>
            el.hasAttribute("data-no-sound") ||
            Boolean(el.closest("[data-no-sound='true']")) ||
            el.hasAttribute("data-no-click-sound") ||
            Boolean(el.closest("[data-no-click-sound='true']"));

        const isActiveRangeInput = (target: EventTarget | null): target is HTMLInputElement =>
            target instanceof HTMLInputElement && target.type === "range" && !target.disabled;

        let activeRangeInput: HTMLInputElement | null = null;

        const onPointerDown = (e: PointerEvent) => {
            this.getAudioContext();
            if (isActiveRangeInput(e.target) && !isClickSoundDisabled(e.target)) {
                activeRangeInput = e.target;
            }
        };

        const primeCountdown = () => {
            this.getAudioContext();
        };

        const clearActiveRange = () => {
            activeRangeInput = null;
        };

        document.addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
        document.addEventListener("keydown", primeCountdown, { capture: true, passive: true });

        window.addEventListener("pointerup", () => {
            if (!activeRangeInput) return;
            activeRangeInput = null;
            window.setTimeout(() => {
                this.playSound("button_click");
            }, 0);
        }, true);
        window.addEventListener("pointercancel", clearActiveRange, true);
        window.addEventListener("blur", clearActiveRange);

        const rangeKeys = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"]);
        document.addEventListener("keyup", (e) => {
            if (rangeKeys.has(e.key) && isActiveRangeInput(e.target) && !isClickSoundDisabled(e.target)) {
                this.playSound("button_click");
            }
        }, true);

        document.addEventListener("click", (e) => {
            this.getAudioContext();
            const target = e.target as HTMLElement | null;
            const btn = target?.closest("button, .btnWrapper, [role='button'], input[type='submit'], input[type='button']");
            if (btn && !isClickSoundDisabled(btn)) {
                this.playSound("button_click");
            }
        }, true);

        const hoverSelector = "button, .btnWrapper, [role='button'], [data-hover-sound='true'], input[type='submit'], input[type='button'], input[type='range']";
        let lastHoveredBtn: Element | null = null;

        document.addEventListener("mouseover", (e) => {
            const target = e.target as HTMLElement | null;
            const btn = target?.closest(hoverSelector) ?? null;
            if (btn === lastHoveredBtn) return;
            lastHoveredBtn = btn;
            if (btn && !btn.hasAttribute("data-no-hover-sound") && !btn.closest("[data-no-hover-sound='true']")) {
                this.playSound("button_hover", 0.5);
            }
        }, true);

        document.addEventListener("mouseout", (e) => {
            if (!lastHoveredBtn) return;
            const related = e.relatedTarget as Node | null;
            if (!related || !lastHoveredBtn.contains(related)) {
                lastHoveredBtn = null;
            }
        }, true);
    }

    public toggleMute(): boolean {
        this.isMuted = !this.isMuted;
        if (typeof window !== "undefined" && window.localStorage) {
            localStorage.setItem("globalMuted", this.isMuted.toString());
        }
        this.updateAllAudioVolumes();
        return this.isMuted;
    }

    public setVolume(vol: number) {
        this.volume = Math.min(1, Math.max(0, vol));
        if (typeof window !== "undefined" && window.localStorage) {
            localStorage.setItem("globalVolume", this.volume.toString());
        }
        if (this.volume > 0 && this.isMuted) {
            this.isMuted = false;
            if (typeof window !== "undefined" && window.localStorage) {
                localStorage.setItem("globalMuted", "false");
            }
        }
        this.updateAllAudioVolumes();
    }

    public getVolume(): number {
        return this.volume;
    }

    public getMuted(): boolean {
        return this.isMuted;
    }

    public setMuted(muted: boolean) {
        this.isMuted = muted;
        if (typeof window !== "undefined" && window.localStorage) {
            localStorage.setItem("globalMuted", muted.toString());
        }
        this.updateAllAudioVolumes();
    }

    private updateAllAudioVolumes() {
        for (const [soundKey, pool] of this.soundPool.entries()) {
            const soundMultiplier = this.soundVolumeMultipliers.get(soundKey) ?? 0.5;
            const vol = (this.isMuted || this.volume <= 0) ? 0 : Math.min(1, Math.max(0, this.volume * soundMultiplier));
            for (const audio of pool) {
                audio.volume = vol;
            }
        }
    }

    public playCountdownTick(_step: number) {
        if (this.isMuted || this.volume <= 0) return;

        const multiplier = this.soundVolumeMultipliers.get("countdown") ?? 0.5;
        const vol = Math.min(1, Math.max(0, this.volume * multiplier));

        const ctx = this.getAudioContext();
        if (ctx && this.countdownAudioBuffer) {
            try {
                const source = ctx.createBufferSource();
                source.buffer = this.countdownAudioBuffer;
                const gainNode = ctx.createGain();
                gainNode.gain.setValueAtTime(vol, ctx.currentTime);
                source.connect(gainNode);
                gainNode.connect(ctx.destination);
                source.start(ctx.currentTime);
                return;
            } catch { }
        }

        const src = this.audioSources.get("countdown");
        if (!src) return;

        try {
            let pool = this.soundPool.get("countdown");
            if (!pool) {
                pool = [];
                this.soundPool.set("countdown", pool);
            }

            let audio = pool.find(a => a.paused || a.ended);
            if (!audio) {
                audio = new Audio(src);
                audio.preload = "auto";
                if (pool.length < 5) {
                    pool.push(audio);
                }
            }

            audio.volume = vol;
            audio.currentTime = 0;
            audio.play().catch(() => {});
        } catch {}
    }
}

export const soundManager = new SoundManager();
