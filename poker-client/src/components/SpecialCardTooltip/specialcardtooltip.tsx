import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import styles from '../../pages/Game/game.module.css';
import type { SpecialCardInfo, SpecialCardRarity } from '../../pages/Game/game.types';
import { shouldShowAdvancedDescription, shouldShowAdvancedHint } from '../../pages/Game/cardUtils';
import { useSettings } from '../../context/settingscontext';
import {
    extractGlossaryTerms,
    extractReferencedCardIds,
    parseDescriptionSegments,
} from '../../pages/Game/descriptionFormatting';
import { getSpecialCardMetadata } from '../../pages/Game/specialCardCatalog';
import { getAssetUrl } from '../../utils/assets';
import { SpecialCardMeta, getSpecialCardInfo } from '../Card/card';

type GlossaryPlacement = 'right' | 'left' | 'stacked';

const TOOLTIP_RARITY_CLASS: Record<SpecialCardRarity, string> = {
    common: styles.tooltipCommon,
    uncommon: styles.tooltipUncommon,
    rare: styles.tooltipRare,
    legendary: styles.tooltipLegendary,
};

export const RichDescription: React.FC<{ text: string }> = React.memo(({ text }) => {
    const segments = useMemo(() => parseDescriptionSegments(text), [text]);

    return (
        <>
            {segments.map((seg, idx) => {
                if (seg.kind === 'val') {
                    return <span key={idx} className={styles.descVal}>{seg.text}</span>;
                }
                if (seg.kind === 'neg') {
                    return <span key={idx} className={styles.descNeg}>{seg.text}</span>;
                }
                if (seg.kind === 'kw') {
                    return <span key={idx} className={styles.descKw}>{seg.label}</span>;
                }
                if (seg.kind === 'card') {
                    const label = seg.label || getSpecialCardMetadata(seg.id)?.label || seg.id;
                    return <span key={idx} className={styles.descCard}>{label}</span>;
                }
                if (seg.kind === 'suit') {
                    const isRed = seg.suit === 'heart' || seg.suit === 'diamond';
                    return (
                        <span
                            key={idx}
                            className={[styles.descSuit, isRed ? styles.descSuitRed : styles.descSuitBlack].join(' ')}
                        >
                            <img
                                src={getAssetUrl(`/src/assets/suits/${seg.suit}small.png`)}
                                alt=""
                                className={styles.inlineSuitIcon}
                                draggable={false}
                            />
                            {seg.label}
                        </span>
                    );
                }
                return <React.Fragment key={idx}>{seg.text}</React.Fragment>;
            })}
        </>
    );
});

interface SpecialCardTooltipProps {
    info: SpecialCardInfo;
    showAdvanced: boolean;
    variant: 'hand' | 'draft';
    instruction?: string | null;
    referencedCardDescriptions?: Record<string, string>;
}

export const SpecialCardTooltip: React.FC<SpecialCardTooltipProps> = React.memo(({
    info,
    showAdvanced,
    variant,
    instruction,
    referencedCardDescriptions,
}) => {
    const anchorRef = useRef<HTMLDivElement | null>(null);
    const [glossaryPlacement, setGlossaryPlacement] = useState<GlossaryPlacement>('right');
    const { settings } = useSettings();

    const effectiveShowAdvanced = settings.alwaysShowAdvancedDescriptions || showAdvanced;
    const showingAdvanced = shouldShowAdvancedDescription(effectiveShowAdvanced, info.advancedDescription);
    const displayAdvancedHint = shouldShowAdvancedHint(
        settings.showAdvancedHint,
        effectiveShowAdvanced,
        info.description,
        info.advancedDescription,
    );
    const activeText = showingAdvanced ? info.advancedDescription! : info.description;
    const glossaryEntries = useMemo(
        () => (effectiveShowAdvanced ? extractGlossaryTerms(activeText) : []),
        [effectiveShowAdvanced, activeText],
    );
    const referencedCards = useMemo(() => {
        if (!effectiveShowAdvanced) return [];
        return extractReferencedCardIds(activeText)
            .filter(id => Boolean(getSpecialCardMetadata(id)))
            .map(id => ({
                id,
                info: getSpecialCardInfo(id, undefined, referencedCardDescriptions?.[id]),
            }))
            .filter(ref => ref.info.label !== info.label);
    }, [effectiveShowAdvanced, activeText, info.label, referencedCardDescriptions]);
    const hasSideCards = referencedCards.length > 0 || glossaryEntries.length > 0;

    useLayoutEffect(() => {
        const el = anchorRef.current;
        if (!el) return;

        el.style.setProperty('--tooltip-shift-x', '0px');
        const rect = el.getBoundingClientRect();
        const edgePad = 12;
        let delta = 0;

        if (rect.left < edgePad) {
            delta = edgePad - rect.left;
        } else if (rect.right > window.innerWidth - edgePad) {
            delta = window.innerWidth - edgePad - rect.right;
        }

        el.style.setProperty('--tooltip-shift-x', `${Math.round(delta)}px`);

        if (hasSideCards) {
            const adjLeft = rect.left + delta;
            const adjRight = rect.right + delta;
            const rightSpace = window.innerWidth - adjRight - 20;
            const leftSpace = adjLeft - 20;
            const minSideWidth = 376;

            if (window.innerWidth < 900 || (rightSpace < minSideWidth && leftSpace < minSideWidth)) {
                setGlossaryPlacement('stacked');
            } else if (rightSpace >= minSideWidth) {
                setGlossaryPlacement('right');
            } else {
                setGlossaryPlacement('left');
            }
        }
    }, [activeText, showingAdvanced, hasSideCards, referencedCards.length, glossaryEntries.length, instruction, displayAdvancedHint]);

    const rarityBorderClass = TOOLTIP_RARITY_CLASS[info.rarity] ?? styles.tooltipCommon;
    const placementClass =
        glossaryPlacement === 'left'
            ? styles.glossaryLeft
            : glossaryPlacement === 'stacked'
                ? styles.glossaryStacked
                : styles.glossaryRight;

    return (
        <div
            ref={anchorRef}
            className={[
                styles.tooltipAnchor,
                variant === 'draft' ? styles.tooltipAnchorDraft : styles.tooltipAnchorHand,
            ].join(' ')}
        >
            <div
                className={[
                    styles.specialSelectionText,
                    styles.hovered,
                    rarityBorderClass,
                    showingAdvanced ? styles.tooltipExpanded : '',
                ].filter(Boolean).join(' ')}
            >
                <strong className={styles.specialSelectionTitle}>{info.label}</strong>
                <span className={styles.specialSelectionDesc}>
                    <RichDescription text={activeText} />
                </span>
                <SpecialCardMeta info={info} />
                {instruction && (
                    <span className={styles.specialSelectionInstruction}>{instruction}</span>
                )}
                {displayAdvancedHint && (
                    <span className={styles.specialAdvancedHint}>Hold Shift for more info</span>
                )}
            </div>

            {hasSideCards && (
                <div className={[styles.glossaryStack, placementClass].join(' ')}>
                    {referencedCards.map(({ id, info: refInfo }) => (
                        <div
                            key={id}
                            className={[
                                styles.referencedCardTooltip,
                                TOOLTIP_RARITY_CLASS[refInfo.rarity] ?? styles.tooltipCommon,
                            ].join(' ')}
                        >
                            <strong className={styles.specialSelectionTitle}>{refInfo.label}</strong>
                            <span className={styles.glossaryTermDesc}>
                                <RichDescription text={refInfo.advancedDescription ?? refInfo.description} />
                            </span>
                            <SpecialCardMeta info={refInfo} />
                        </div>
                    ))}
                    {glossaryEntries.map(entry => (
                        <div key={entry.id} className={styles.glossaryCard}>
                            <strong className={styles.glossaryTermTitle}>{entry.label}</strong>
                            <span className={styles.glossaryTermDesc}>{entry.description}</span>
                        </div>
                    ))}
                </div>
            )}
        </div>
    );
});
