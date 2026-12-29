import React from 'react';
import { PixelBox } from '../PixelBox/pixelbox';
import styles from '../../pages/Game/game.module.css';
import { ActiveModifierInfo, SpecialCardRarity } from '../../pages/Game/game.types';

const MODIFIER_RARITY_CLASS: Record<SpecialCardRarity, string> = {
    common: styles.tooltipCommon,
    uncommon: styles.tooltipUncommon,
    rare: styles.tooltipRare,
    legendary: styles.tooltipLegendary,
};

interface ActiveModifiersProps {
    displayedModifiers: (ActiveModifierInfo & { isRemoving?: boolean })[];
}

export const ActiveModifiers: React.FC<ActiveModifiersProps> = React.memo(({ displayedModifiers }) => {
    if (!displayedModifiers || displayedModifiers.length === 0) return null;

    return (
        <div className={styles.activeModifiersContainer}>
            {displayedModifiers.map((mod) => {
                const rarityClass = (mod.rarity && MODIFIER_RARITY_CLASS[mod.rarity]) || styles.tooltipCommon;
                return (
                    <div
                        key={mod.id}
                        className={[
                            styles.modifierItemWrapper,
                            mod.isRemoving ? styles.removingModifier : "",
                        ].filter(Boolean).join(" ")}
                    >
                        <div className={`${styles.modifierTooltip} ${rarityClass}`}>
                            <strong className={styles.specialSelectionTitle}>{mod.name}</strong>
                            <span className={styles.modifierDesc}>{mod.description}</span>
                            <span className={styles.modifierDuration}>{mod.duration}</span>
                        </div>
                        <PixelBox
                            className={styles.modifierBoxWrapper}
                            innerClassName={[
                                styles.modifierPixelBox,
                                mod.isHeld ? styles.heldModifierPixelBox : "",
                            ].filter(Boolean).join(" ")}
                            borderColour='var(--special-colour)'
                            backgroundColour="#1a1a24"
                        >
                            <img
                                src={mod.imgSrc}
                                alt={mod.name}
                                onError={(e) => {
                                    (e.target as HTMLElement).style.display = "none";
                                }}
                            />
                            <span className={styles.modifierFallbackIcon}>
                                {mod.name.charAt(0)}
                            </span>
                        </PixelBox>
                    </div>
                );
            })}
        </div>
    );
});
