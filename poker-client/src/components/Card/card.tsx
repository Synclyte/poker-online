import React from 'react';
import styles from '../../pages/Game/game.module.css';
import {
    CardView,
    SpecialCardInfo,
    SpecialCardRarity,
} from '../../pages/Game/game.types';
import { parseCardString, buildSpecialCardInfo } from '../../pages/Game/cardUtils';

export { parseCardString };
import { getAssetUrl } from '../../utils/assets';

export function getSpecialCardImageUrl(iconKey: string): string {
    return getAssetUrl(`/src/assets/special/special_${iconKey}.png`);
}

export function getSpecialRarityPipUrl(rarity: SpecialCardRarity): string {
    return getAssetUrl(`/src/assets/special/${rarity}_pip.png`);
}

const rarityDisplay: Record<SpecialCardRarity, { label: string; className: string }> = {
    common: { label: "Common", className: styles.rarityCommon },
    uncommon: { label: "Uncommon", className: styles.rarityUncommon },
    rare: { label: "Rare", className: styles.rarityRare },
    legendary: { label: "Legendary", className: styles.rarityLegendary },
};

export const SpecialCardMeta: React.FC<{ info: SpecialCardInfo }> = React.memo(({ info }) => {
    const rarity = rarityDisplay[info.rarity] ?? rarityDisplay.common;
    const typeLabel = info.isHeld ? (info.isUsableHeld ? "Active Held" : "Held") : "Consumable";
    return (
        <span className={styles.specialCardMeta}>
            <span className={rarity.className}>{rarity.label}</span>
            <span className={styles.specialMetaSep}>·</span>
            <span className={styles.specialMetaType}>{typeLabel}</span>
            {info.tags?.map(tag => (
                <React.Fragment key={tag}>
                    <span className={styles.specialMetaSep}>·</span>
                    <span className={styles.specialMetaTag}>{tag}</span>
                </React.Fragment>
            ))}
        </span>
    );
});

export function getSpecialCardInfo(
    cardStr: string,
    descriptionOverride?: string,
    advancedDescriptionOverride?: string
): SpecialCardInfo {
    return buildSpecialCardInfo(cardStr, descriptionOverride, getSpecialCardImageUrl, advancedDescriptionOverride);
}

function areCardViewsEqual(a: CardView | null, b: CardView | null): boolean {
    if (a === b) return true;
    if (!a || !b) return false;
    if (a.visibility !== b.visibility) return false;
    const aVal = "value" in a ? a.value : undefined;
    const bVal = "value" in b ? b.value : undefined;
    const aDesc = "description" in a ? a.description : undefined;
    const bDesc = "description" in b ? b.description : undefined;
    const aAdv = "advancedDescription" in a ? a.advancedDescription : undefined;
    const bAdv = "advancedDescription" in b ? b.advancedDescription : undefined;
    return aVal === bVal && aDesc === bDesc && aAdv === bAdv;
}

export interface CardProps {
    card: CardView | null;
    cardType: "playing" | "special";
    selected?: boolean;
    hoverSound?: boolean;
    onClick?: () => void;
    innerRef?: React.Ref<HTMLDivElement>;
    slotRef?: React.Ref<HTMLDivElement>;
    slotAttribute?: string;
}

function areCardPropsEqual(prev: CardProps, next: CardProps): boolean {
    return (
        prev.cardType === next.cardType &&
        prev.selected === next.selected &&
        prev.hoverSound === next.hoverSound &&
        prev.slotAttribute === next.slotAttribute &&
        prev.onClick === next.onClick &&
        prev.innerRef === next.innerRef &&
        prev.slotRef === next.slotRef &&
        areCardViewsEqual(prev.card, next.card)
    );
}

export const Card: React.FC<CardProps> = React.memo(({
    card,
    cardType,
    selected = false,
    hoverSound = false,
    onClick,
    innerRef,
    slotRef,
    slotAttribute,
}) => {
    const hasCard = Boolean(card);
    const className = cardType === "special"
        ? [styles.specialCardSlot, hasCard ? styles.hasCard : ''].filter(Boolean).join(' ')
        : styles.cardSlot;
    const isFaceUp = card?.visibility === "visible";

    return (
        <div
            ref={slotRef}
            data-slot-attr={slotAttribute}
            data-hover-sound={hoverSound ? "true" : undefined}
            className={[className, selected ? styles.selectedSpecialCard : ""].filter(Boolean).join(" ")}
            onClick={onClick}
            role={onClick ? "button" : undefined}
            tabIndex={onClick ? 0 : undefined}
            onKeyDown={event => {
                if (onClick && (event.key === "Enter" || event.key === " ")) {
                    event.preventDefault();
                    onClick();
                }
            }}
        >
            <div
                ref={innerRef}
                className={[styles.cardInner, isFaceUp ? styles.cardFlipped : ""].filter(Boolean).join(" ")}
            >
                {card && (
                    <CardFaces
                        card={card}
                        cardType={cardType}
                    />
                )}
            </div>
        </div>
    );
}, areCardPropsEqual);

interface CardFacesProps {
    card: CardView;
    cardType: "playing" | "special";
}

export const CardFaces: React.FC<CardFacesProps> = React.memo(({ card, cardType }) => {
    const cardValue = "value" in card ? card.value : null;
    const playingInfo = cardValue && cardType === "playing" ? parseCardString(cardValue) : null;
    const specialInfo = cardValue && cardType === "special" ? getSpecialCardInfo(cardValue) : null;
    const specialSmallMark = cardType === "special" ? getAssetUrl("/src/assets/special/specialsmall.png") : "";
    const rarityPipSrc = specialInfo ? getSpecialRarityPipUrl(specialInfo.rarity) : "";
    const isJoker = cardType === "playing" && cardValue && cardValue.startsWith("*");

    return (
        <>
            <div
                className={[
                    styles.cardBackFace,
                    cardType === "special" ? styles.specialBackFace : styles.playingBackFace]
                    .filter(Boolean).join(" ")}
            >
                {cardType === "special" && (
                    <img src={getAssetUrl("/src/assets/special/special.png")} alt="" draggable={false} />
                )}
            </div>

            <div
                className={[
                    styles.cardFront,
                    cardType === "playing" && isJoker ? styles.joker : "",
                    cardType === "special" && specialInfo?.isHeld ? styles.heldCardFront : "",
                ].filter(Boolean).join(" ")}
                style={cardType === "playing" ? { color: playingInfo?.color } : undefined}
            >
                {cardType === "special" && (
                    <>
                        <img style={{ top: 1, left: 0, right: 0 }} className={styles.specialRarityPip} src={rarityPipSrc} alt="" draggable={false} />
                        {specialInfo?.imgSrc ? (
                            <img src={specialInfo.imgSrc} alt={specialInfo.label} className={styles.specialImage} draggable={false} />
                        ) : (
                            <span className={styles.specialFallbackLabel}>{specialInfo?.label ?? "Special"}</span>
                        )}
                        <img style={{ bottom: 1, left: 0, right: 0 }} className={styles.specialRarityPip} src={rarityPipSrc} alt="" draggable={false} />
                    </>
                )}

                {cardType === "playing" && playingInfo && !isJoker && (
                    <>
                        <span>{playingInfo?.rank}</span>
                        {playingInfo.suitSymbol && (
                            <img
                                src={getAssetUrl(`/src/assets/suits/${playingInfo.suitSymbol}.png`)}
                                alt=""
                                draggable={false}
                            />
                        )}
                    </>
                )}

                {cardType === "playing" && isJoker && (
                    <>
                        <span style={{ transform: 'rotate(90deg)', left: '-15px', top: '16px', position: 'absolute' }}>Joker</span>
                        <span style={{ transform: 'rotate(270deg)', right: '-15px', bottom: '16px', position: 'absolute' }}>Joker</span>
                        <img src={getAssetUrl('/src/assets/suits/heartsmall.png')} />
                        <img src={getAssetUrl('/src/assets/suits/spadesmall.png')} />
                        <img src={getAssetUrl('/src/assets/suits/diamondsmall.png')} />
                        <img src={getAssetUrl('/src/assets/suits/clubsmall.png')} />
                    </>
                )}
            </div>
        </>
    );
}, (prev, next) => prev.cardType === next.cardType && areCardViewsEqual(prev.card, next.card));

type VariantCardProps = Omit<CardProps, "cardType">;

function areVariantCardPropsEqual(prev: VariantCardProps, next: VariantCardProps): boolean {
    return (
        prev.selected === next.selected &&
        prev.hoverSound === next.hoverSound &&
        prev.slotAttribute === next.slotAttribute &&
        prev.onClick === next.onClick &&
        prev.innerRef === next.innerRef &&
        prev.slotRef === next.slotRef &&
        areCardViewsEqual(prev.card, next.card)
    );
}

export const PlayingCard: React.FC<VariantCardProps> = React.memo(
    props => <Card {...props} cardType="playing" />,
    areVariantCardPropsEqual
);
export const SpecialCard: React.FC<VariantCardProps> = React.memo(
    props => <Card {...props} cardType="special" />,
    areVariantCardPropsEqual
);
