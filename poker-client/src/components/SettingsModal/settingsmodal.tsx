import React from 'react';
import { PixelBox } from '../PixelBox/pixelbox';
import { useSettings } from '../../context/settingscontext';
import { getAssetUrl } from '../../utils/assets';
import {
    ANIMATION_SPEED_OFF_SLIDER_VALUE,
    ANIMATION_SPEED_STEP,
    MIN_ANIMATION_SPEED,
    animationSpeedToSliderValue,
    formatAnimationSpeed,
    getSoundIconLevel,
    sliderValueToAnimationSpeed,
} from '../../utils/settings';
import styles from './settingsmodal.module.css';

const SOUND_ICON_PATHS: Record<0 | 1 | 2 | 3, string> = {
    0: '/src/assets/ui/sound_off.png',
    1: '/src/assets/ui/sound_low.png',
    2: '/src/assets/ui/sound_medium.png',
    3: '/src/assets/ui/sound_high.png',
};

export const SettingsModal: React.FC = () => {
    const {
        settings,
        volume,
        isMuted,
        isSettingsOpen,
        closeSettings,
        setVolume,
        toggleMute,
        updateSetting,
    } = useSettings();

    if (!isSettingsOpen) return null;

    const soundLevel = getSoundIconLevel(volume, isMuted);

    return (
        <div
            className={styles.overlay}
            onClick={(e) => {
                if (e.target === e.currentTarget) {
                    closeSettings();
                }
            }}
        >
            <PixelBox
                className={styles.modalOuter}
                innerClassName={styles.modalInner}
                borderColour="var(--border-colour, #dcdcdc)"
                backgroundColour="#1a1a24"
                role="dialog"
                aria-modal="true"
                aria-labelledby="settings-modal-title"
            >
                <div className={styles.header}>
                    <h2 id="settings-modal-title" className={styles.title}>Settings</h2>
                    <button
                        type="button"
                        className={styles.closeIconBtnWrapper}
                        onClick={closeSettings}
                        title="Close"
                        aria-label="Close settings"
                    >
                        <PixelBox
                            innerClassName={styles.closeIconBtnInner}
                            borderColour="var(--border-colour, #dcdcdc)"
                        >
                            <img
                                src={getAssetUrl('/src/assets/ui/exit.png')}
                                alt=""
                                className={styles.closeIconImg}
                                draggable={false}
                            />
                        </PixelBox>
                    </button>
                </div>

                <div className={styles.settingsList}>
                    <div className={styles.settingRow}>
                        <div className={styles.settingInfo}>
                            <span className={styles.settingLabel}>Volume</span>
                        </div>

                        <div className={styles.volumeControl}>
                            <button
                                type="button"
                                data-no-sound="true"
                                data-no-hover-sound="true"
                                className={styles.soundBtn}
                                onClick={toggleMute}
                                title={isMuted || volume <= 0 ? 'Unmute' : 'Mute'}
                                aria-label={isMuted || volume <= 0 ? 'Unmute' : 'Mute'}
                            >
                                <img
                                    src={getAssetUrl(SOUND_ICON_PATHS[soundLevel])}
                                    alt={`Sound level ${soundLevel}`}
                                    onError={(e) => {
                                        (e.target as HTMLElement).style.display = 'none';
                                    }}
                                />
                            </button>

                            <input
                                type="range"
                                min={0}
                                max={1}
                                step={0.01}
                                className={styles.volumeSlider}
                                aria-label="Volume"
                                value={isMuted ? 0 : volume}
                                onInput={(e) => setVolume(parseFloat((e.target as HTMLInputElement).value))}
                                onChange={(e) => setVolume(parseFloat(e.target.value))}
                            />

                            <span className={styles.volumeValue}>
                                {isMuted ? '0%' : `${Math.round(volume * 100)}%`}
                            </span>
                        </div>
                    </div>

                    <div className={styles.settingRow}>
                        <div className={styles.settingInfo}>
                            <span className={styles.settingLabel}>Animation Speed</span>
                            <span className={styles.settingDesc}>
                                Adjust game animation speed
                            </span>
                        </div>

                        <div className={styles.volumeControl}>
                            <input
                                type="range"
                                min={MIN_ANIMATION_SPEED}
                                max={ANIMATION_SPEED_OFF_SLIDER_VALUE}
                                step={ANIMATION_SPEED_STEP}
                                className={styles.volumeSlider}
                                aria-label="Animation Speed"
                                aria-valuetext={formatAnimationSpeed(settings.animationSpeed)}
                                value={animationSpeedToSliderValue(settings.animationSpeed)}
                                onInput={(e) =>
                                    updateSetting(
                                        'animationSpeed',
                                        sliderValueToAnimationSpeed(parseFloat((e.target as HTMLInputElement).value)),
                                    )
                                }
                                onChange={(e) =>
                                    updateSetting(
                                        'animationSpeed',
                                        sliderValueToAnimationSpeed(parseFloat(e.target.value)),
                                    )
                                }
                            />

                            <span className={styles.volumeValue}>
                                {formatAnimationSpeed(settings.animationSpeed)}
                            </span>
                        </div>
                    </div>

                    <div className={styles.settingRow}>
                        <div className={styles.settingInfo}>
                            <span className={styles.settingLabel}>Performance Mode</span>
                            <span className={styles.settingDesc}>
                                Remove performance heavy UI elements
                            </span>
                        </div>

                        <button
                            type="button"
                            role="switch"
                            aria-checked={settings.performanceMode}
                            className={[
                                styles.toggleBtn,
                                settings.performanceMode ? styles.toggleBtnOn : '',
                            ].filter(Boolean).join(' ')}
                            onClick={() => updateSetting('performanceMode', !settings.performanceMode)}
                        >
                            {settings.performanceMode ? 'ON' : 'OFF'}
                        </button>
                    </div>

                    <div className={styles.settingRow}>
                        <div className={styles.settingInfo}>
                            <span className={styles.settingLabel}>Shift Tooltip Hint</span>
                            <span className={styles.settingDesc}>
                                Display the "press Shift" hint on special cards
                            </span>
                        </div>

                        <button
                            type="button"
                            role="switch"
                            aria-checked={settings.showAdvancedHint}
                            className={[
                                styles.toggleBtn,
                                settings.showAdvancedHint ? styles.toggleBtnOn : '',
                            ].filter(Boolean).join(' ')}
                            onClick={() => updateSetting('showAdvancedHint', !settings.showAdvancedHint)}
                        >
                            {settings.showAdvancedHint ? 'ON' : 'OFF'}
                        </button>
                    </div>

                    <div className={styles.settingRow}>
                        <div className={styles.settingInfo}>
                            <span className={styles.settingLabel}>Advanced Descriptions</span>
                            <span className={styles.settingDesc}>
                                Display advanced card descriptions by default
                            </span>
                        </div>

                        <button
                            type="button"
                            role="switch"
                            aria-checked={settings.alwaysShowAdvancedDescriptions}
                            className={[
                                styles.toggleBtn,
                                settings.alwaysShowAdvancedDescriptions ? styles.toggleBtnOn : '',
                            ].filter(Boolean).join(' ')}
                            onClick={() => updateSetting('alwaysShowAdvancedDescriptions', !settings.alwaysShowAdvancedDescriptions)}
                        >
                            {settings.alwaysShowAdvancedDescriptions ? 'ON' : 'OFF'}
                        </button>
                    </div>
                </div>

                <div className={styles.footer}>
                    <span className={styles.escHint}>Press Esc to open/close</span>
                </div>
            </PixelBox>
        </div>
    );
};
