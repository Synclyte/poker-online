import React, { createContext, useCallback, useContext, useEffect, useState } from 'react';
import { SettingsModal } from '../components/SettingsModal/settingsmodal';
import { soundManager } from '../utils/sound';
import {
    DEFAULT_VOLUME,
    UserSettings,
    clampVolume,
    loadAudioSettings,
    loadUserSettings,
    saveUserSettings,
} from '../utils/settings';

interface SettingsContextType {
    settings: UserSettings;
    volume: number;
    isMuted: boolean;
    isSettingsOpen: boolean;
    openSettings: () => void;
    closeSettings: () => void;
    toggleSettings: () => void;
    setVolume: (vol: number) => void;
    toggleMute: () => void;
    updateSetting: <K extends keyof UserSettings>(key: K, value: UserSettings[K]) => void;
}

const SettingsContext = createContext<SettingsContextType | null>(null);

function getBrowserStorage(): Storage | null {
    if (typeof window === 'undefined') return null;
    try {
        return window.localStorage;
    } catch {
        return null;
    }
}

function blurBackgroundInput(): void {
    if (typeof document === 'undefined') return;
    const active = document.activeElement;
    if (active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement) {
        active.blur();
    }
}

export const SettingsProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
    const [settings, setSettings] = useState<UserSettings>(() =>
        loadUserSettings(getBrowserStorage()),
    );
    const [volume, setVolumeState] = useState<number>(() =>
        loadAudioSettings(getBrowserStorage(), soundManager.getVolume(), soundManager.getMuted()).volume,
    );
    const [isMuted, setIsMutedState] = useState<boolean>(() =>
        loadAudioSettings(getBrowserStorage(), soundManager.getVolume(), soundManager.getMuted()).isMuted,
    );
    const [isSettingsOpen, setIsSettingsOpen] = useState<boolean>(false);

    useEffect(() => {
        soundManager.setVolume(volume);
        soundManager.setMuted(isMuted);
    }, [volume, isMuted]);

    useEffect(() => {
        if (typeof document === 'undefined') return;
        const root = document.documentElement;
        root.dataset.performanceMode = settings.performanceMode ? 'true' : 'false';
        root.dataset.animationsOff = settings.animationSpeed === 0 ? 'true' : 'false';
        root.style.setProperty(
            '--anim-speed-scale',
            settings.animationSpeed === 0 ? '0' : String(1 / settings.animationSpeed),
        );
    }, [settings.performanceMode, settings.animationSpeed]);

    const openSettings = useCallback(() => {
        blurBackgroundInput();
        setIsSettingsOpen(true);
    }, []);

    const closeSettings = useCallback(() => {
        setIsSettingsOpen(false);
    }, []);

    const toggleSettings = useCallback(() => {
        setIsSettingsOpen((prev) => {
            if (!prev) blurBackgroundInput();
            return !prev;
        });
    }, []);

    useEffect(() => {
        const handleKeyDown = (event: KeyboardEvent) => {
            if (
                event.key !== 'Escape' ||
                event.repeat ||
                event.isComposing ||
                event.defaultPrevented
            ) {
                return;
            }
            event.preventDefault();
            setIsSettingsOpen((prev) => {
                if (!prev) blurBackgroundInput();
                return !prev;
            });
        };

        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, []);

    const setVolume = useCallback((newVol: number) => {
        const clamped = clampVolume(newVol);
        setVolumeState(clamped);
        soundManager.setVolume(clamped);

        if (clamped === 0) {
            setIsMutedState(true);
            soundManager.setMuted(true);
        } else {
            setIsMutedState((prevMuted) => {
                if (prevMuted) {
                    soundManager.setMuted(false);
                    return false;
                }
                return prevMuted;
            });
        }
    }, []);

    const toggleMute = useCallback(() => {
        if (isMuted && volume === 0) {
            setVolumeState(DEFAULT_VOLUME);
            setIsMutedState(false);
            soundManager.setVolume(DEFAULT_VOLUME);
            soundManager.setMuted(false);
            return;
        }
        const nextMute = !isMuted;
        setIsMutedState(nextMute);
        soundManager.setMuted(nextMute);
    }, [isMuted, volume]);

    const updateSetting = useCallback(<K extends keyof UserSettings>(key: K, value: UserSettings[K]) => {
        setSettings((prev) => {
            const next = { ...prev, [key]: value };
            saveUserSettings(next, getBrowserStorage());
            return next;
        });
    }, []);

    return (
        <SettingsContext.Provider
            value={{
                settings,
                volume,
                isMuted,
                isSettingsOpen,
                openSettings,
                closeSettings,
                toggleSettings,
                setVolume,
                toggleMute,
                updateSetting,
            }}
        >
            {children}
            <SettingsModal />
        </SettingsContext.Provider>
    );
};

export const useSettings = (): SettingsContextType => {
    const context = useContext(SettingsContext);
    if (!context) {
        throw new Error('useSettings must be used within a SettingsProvider');
    }
    return context;
};
