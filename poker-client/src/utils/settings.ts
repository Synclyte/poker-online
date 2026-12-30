export type StorageLike = Pick<Storage, 'getItem' | 'setItem'>;

export interface UserSettings {
    showAdvancedHint: boolean;
    alwaysShowAdvancedDescriptions: boolean;
    performanceMode: boolean;
    animationSpeed: number;
}

export const USER_SETTINGS_STORAGE_KEY = 'pokerSettings';
export const VOLUME_STORAGE_KEY = 'globalVolume';
export const MUTED_STORAGE_KEY = 'globalMuted';
export const DEFAULT_VOLUME = 0.6;
export const MIN_ANIMATION_SPEED = 0.5;
export const MAX_ANIMATION_SPEED = 2;
export const ANIMATION_SPEED_STEP = 0.25;
export const ANIMATION_SPEED_OFF_SLIDER_VALUE = MAX_ANIMATION_SPEED + ANIMATION_SPEED_STEP;
export const DEFAULT_ANIMATION_SPEED = 1;

export const DEFAULT_USER_SETTINGS: UserSettings = {
    showAdvancedHint: true,
    alwaysShowAdvancedDescriptions: false,
    performanceMode: false,
    animationSpeed: DEFAULT_ANIMATION_SPEED,
};

export function clampVolume(value: number): number {
    if (!Number.isFinite(value)) return DEFAULT_VOLUME;
    return Math.min(1, Math.max(0, value));
}

export function normalizeAnimationSpeed(value: number): number {
    if (!Number.isFinite(value)) return DEFAULT_ANIMATION_SPEED;
    if (value <= 0) return 0;
    const clamped = Math.min(MAX_ANIMATION_SPEED, Math.max(MIN_ANIMATION_SPEED, value));
    return Math.round(clamped / ANIMATION_SPEED_STEP) * ANIMATION_SPEED_STEP;
}

export function animationSpeedToSliderValue(speed: number): number {
    return speed === 0 ? ANIMATION_SPEED_OFF_SLIDER_VALUE : normalizeAnimationSpeed(speed);
}

export function sliderValueToAnimationSpeed(sliderValue: number): number {
    return sliderValue > MAX_ANIMATION_SPEED ? 0 : normalizeAnimationSpeed(sliderValue);
}

export function formatAnimationSpeed(speed: number): string {
    return speed === 0 ? 'OFF' : `${speed}x`;
}

export function loadUserSettings(storage?: StorageLike | null): UserSettings {
    if (!storage) return { ...DEFAULT_USER_SETTINGS };
    try {
        const raw = storage.getItem(USER_SETTINGS_STORAGE_KEY);
        if (!raw) return { ...DEFAULT_USER_SETTINGS };
        const parsed: unknown = JSON.parse(raw);
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            return { ...DEFAULT_USER_SETTINGS };
        }
        const record = parsed as Record<string, unknown>;
        return {
            showAdvancedHint:
                typeof record.showAdvancedHint === 'boolean'
                    ? record.showAdvancedHint
                    : DEFAULT_USER_SETTINGS.showAdvancedHint,
            alwaysShowAdvancedDescriptions:
                typeof record.alwaysShowAdvancedDescriptions === 'boolean'
                    ? record.alwaysShowAdvancedDescriptions
                    : DEFAULT_USER_SETTINGS.alwaysShowAdvancedDescriptions,
            performanceMode:
                typeof record.performanceMode === 'boolean'
                    ? record.performanceMode
                    : DEFAULT_USER_SETTINGS.performanceMode,
            animationSpeed:
                typeof record.animationSpeed === 'number' && Number.isFinite(record.animationSpeed)
                    ? normalizeAnimationSpeed(record.animationSpeed)
                    : DEFAULT_USER_SETTINGS.animationSpeed,
        };
    } catch {
        return { ...DEFAULT_USER_SETTINGS };
    }
}

export function saveUserSettings(settings: UserSettings, storage?: StorageLike | null): void {
    if (!storage) return;
    try {
        storage.setItem(USER_SETTINGS_STORAGE_KEY, JSON.stringify(settings));
    } catch { }
}

export function loadAudioSettings(
    storage?: StorageLike | null,
    fallbackVolume: number = DEFAULT_VOLUME,
    fallbackMuted: boolean = false,
): { volume: number; isMuted: boolean } {
    const safeFallbackVolume = clampVolume(fallbackVolume);
    if (!storage) {
        return { volume: safeFallbackVolume, isMuted: fallbackMuted };
    }
    try {
        const savedVolume = storage.getItem(VOLUME_STORAGE_KEY);
        const parsedVolume = savedVolume !== null ? parseFloat(savedVolume) : safeFallbackVolume;
        const volume = Number.isFinite(parsedVolume) ? clampVolume(parsedVolume) : safeFallbackVolume;

        const savedMuted = storage.getItem(MUTED_STORAGE_KEY);
        const isMuted = savedMuted !== null ? savedMuted === 'true' : fallbackMuted;

        return { volume, isMuted };
    } catch {
        return { volume: safeFallbackVolume, isMuted: fallbackMuted };
    }
}

export function getSoundIconLevel(volume: number, isMuted: boolean): 0 | 1 | 2 | 3 {
    if (isMuted || volume <= 0) return 0;
    if (volume <= 0.33) return 1;
    if (volume <= 0.66) return 2;
    return 3;
}
