import React from 'react';
import styles from '../../pages/Game/game.module.css';
import {
    CardView,
    SpecialCardInfo,
    SpecialCardRarity,
} from '../../pages/Game/game.types';
import { getSpecialCardMetadata } from '../../pages/Game/specialCardCatalog';
import { getAssetUrl } from '../../utils/assets';

const SUIT_MAP: Record<string, { symbol: string; color: string }> = {
    s: { symbol: "spade", color: "#000000" },
    c: { symbol: "club", color: "#000000" },
    h: { symbol: "heart", color: "#e53935" },
    d: { symbol: "diamond", color: "#e53935" },
};

export function parseCardString(cardStr: string) {
    if (!cardStr) {
        return { isHidden: true, rank: "", suitSymbol: "", color: "" };
    }

    const cleanStr = cardStr.startsWith("*") ? cardStr.substring(1) : cardStr;
    const parts = cleanStr.split(":");
    const rawRank = (parts[0] || "").toLowerCase();
    const rawSuit = (parts[1] || "").toLowerCase();

    const displayRank = rawRank.toUpperCase();
    const suitInfo = SUIT_MAP[rawSuit] || { symbol: "", color: "#000000" };

    return {
        isHidden: false,
        rank: displayRank,
        suitSymbol: suitInfo.symbol,
        color: suitInfo.color
    };
}

export function getSpecialCardImageUrl(iconKey: string): string {
    return getAssetUrl(`/src/assets/special/special_${iconKey}.png`);
}

const rarityDisplay: Record<SpecialCardRarity, { label: string; className: string }> = {
    common: { label: "Common", className: styles.rarityCommon },
    uncommon: { label: "Uncommon", className: styles.rarityUncommon },
    rare: { label: "Rare", className: styles.rarityRare },
    legendary: { label: "Legendary", className: styles.rarityLegendary },
};

export const SpecialCardMeta: React.FC<{ info: SpecialCardInfo }> = ({ info }) => {
    const rarity = rarityDisplay[info.rarity] ?? rarityDisplay.common;
    return (
        <span className={`${styles.specialCardMeta} ${rarity.className}`}>
            {rarity.label}
        </span>
    );
};

export function getSpecialCardInfo(
    cardStr: string,
    descriptionOverride?: string
): SpecialCardInfo {
    if (!cardStr) {
        return {
            label: "Special",
            description: descriptionOverride ?? "No description",
            target: "none",
            rarity: "common",
            isHeld: false,
            isUsableHeld: false,
            playAnimation: "center",
        };
    }

    const meta = getSpecialCardMetadata(cardStr);

    return {
        label: meta?.label ?? cardStr,
        description: descriptionOverride ?? meta?.description ?? "No description",
        imgSrc: getSpecialCardImageUrl(cardStr),
        target: meta?.target ?? "none",
        rarity: meta?.rarity ?? "common",
        isHeld: meta?.isHeld ?? false,
        isUsableHeld: meta?.isUsableHeld ?? false,
        playAnimation: meta?.playAnimation ?? "center",
    };
}

export function buildSpecialCardFrontHTML(cardValue?: string | null): string {
    const info = cardValue ? getSpecialCardInfo(cardValue) : null;
    const imgSrc = info?.imgSrc ?? "";
    const imgHtml = imgSrc
        ? `<img src="${imgSrc}" alt="${info?.label ?? ''}" class="${styles.specialImage}" draggable="false" />`
        : `<span class="${styles.specialFallbackLabel}">${info?.label ?? "Special"}</span>`;

    const smallMark = getAssetUrl("/src/assets/special/specialsmall.png");
    return `
        <img style="top: 1px; left: 1px" class="${styles.specialMark}" src="${smallMark}" draggable="false" />
        <img style="top: 1px; right: 1px" class="${styles.specialMark}" src="${smallMark}" draggable="false" />
        ${imgHtml}
        <img style="bottom: 1px; left: 1px" class="${styles.specialMark}" src="${smallMark}" draggable="false" />
        <img style="bottom: 1px; right: 1px" class="${styles.specialMark}" src="${smallMark}" draggable="false" />
    `.trim();
}

export function buildSpecialCardInnerHTML(cardValue: string, isSelf: boolean): string {
    const specialImg = getAssetUrl("/src/assets/special/special.png");
    const info = getSpecialCardInfo(cardValue);
    return `
        <div class="${styles.cardInner} ${isSelf ? styles.cardFlipped : ""}">
            <div class="${styles.cardBackFace} ${styles.specialBackFace}">
                <img src="${specialImg}" alt="" draggable="false" />
            </div>
            <div class="${styles.cardFront} ${info.isHeld ? styles.heldCardFront : ""}">
                ${buildSpecialCardFrontHTML(cardValue)}
            </div>
        </div>
    `.trim();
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

export const Card: React.FC<CardProps> = ({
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
};

interface CardFacesProps {
    card: CardView;
    cardType: "playing" | "special";
}

export const CardFaces: React.FC<CardFacesProps> = ({ card, cardType }) => {
    const cardValue = "value" in card ? card.value : null;
    const playingInfo = cardValue && cardType === "playing" ? parseCardString(cardValue) : null;
    const specialInfo = cardValue && cardType === "special" ? getSpecialCardInfo(cardValue) : null;
    const specialSmallMark = cardType === "special" ? getAssetUrl("/src/assets/special/specialsmall.png") : "";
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
                        <img style={{ top: 1, left: 1 }} className={styles.specialMark} src={specialSmallMark} alt="" draggable={false} />
                        <img style={{ top: 1, right: 1 }} className={styles.specialMark} src={specialSmallMark} alt="" draggable={false} />
                        {specialInfo?.imgSrc ? (
                            <img src={specialInfo.imgSrc} alt={specialInfo.label} className={styles.specialImage} draggable={false} />
                        ) : (
                            <span className={styles.specialFallbackLabel}>{specialInfo?.label ?? "Special"}</span>
                        )}
                        <img style={{ bottom: 1, left: 1 }} className={styles.specialMark} src={specialSmallMark} alt="" draggable={false} />
                        <img style={{ bottom: 1, right: 1 }} className={styles.specialMark} src={specialSmallMark} alt="" draggable={false} />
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
};

export const PlayingCard: React.FC<Omit<CardProps, "cardType">> = props => (<Card {...props} cardType="playing" />);
export const SpecialCard: React.FC<Omit<CardProps, "cardType">> = props => (<Card {...props} cardType="special" />);
