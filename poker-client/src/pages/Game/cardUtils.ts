import type { SpecialCardInfo } from './game.types';
import { getSpecialCardMetadata } from './specialCardCatalog';
import { extractGlossaryTerms, extractReferencedCardIds } from './descriptionFormatting';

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
        color: suitInfo.color,
    };
}

export function buildSpecialCardInfo(
    cardStr: string,
    descriptionOverride?: string,
    resolveImageUrl?: (iconKey: string) => string,
    advancedDescriptionOverride?: string,
): SpecialCardInfo {
    if (!cardStr) {
        return {
            label: "Special",
            description: descriptionOverride ?? "No description",
            ...(advancedDescriptionOverride ? { advancedDescription: advancedDescriptionOverride } : {}),
            target: "none",
            rarity: "common",
            isHeld: false,
            isUsableHeld: false,
            playAnimation: "center",
        };
    }

    const meta = getSpecialCardMetadata(cardStr);
    const resolvedAdvanced = advancedDescriptionOverride ?? meta?.advancedDescription;

    return {
        label: meta?.label ?? cardStr,
        description: descriptionOverride ?? meta?.description ?? "No description",
        ...(resolvedAdvanced ? { advancedDescription: resolvedAdvanced } : {}),
        ...(meta?.tags?.length ? { tags: meta.tags } : {}),
        ...(resolveImageUrl ? { imgSrc: resolveImageUrl(cardStr) } : {}),
        target: meta?.target ?? "none",
        rarity: meta?.rarity ?? "common",
        isHeld: meta?.isHeld ?? false,
        isUsableHeld: meta?.isUsableHeld ?? false,
        playAnimation: meta?.playAnimation ?? "center",
    };
}

export function shouldShowAdvancedDescription(
    isShiftHeld: boolean,
    advancedDescription?: string,
): boolean {
    return isShiftHeld && typeof advancedDescription === "string" && advancedDescription.trim().length > 0;
}

export function hasAdvancedTooltipDetails(
    description: string,
    advancedDescription?: string,
): boolean {
    if (typeof advancedDescription === "string" && advancedDescription.trim().length > 0) {
        return true;
    }
    return (
        extractGlossaryTerms(description).length > 0 ||
        extractReferencedCardIds(description).length > 0
    );
}

export function shouldShowAdvancedHint(
    showAdvancedHintSetting: boolean,
    isShiftHeld: boolean,
    description: string,
    advancedDescription?: string,
): boolean {
    return (
        showAdvancedHintSetting &&
        !isShiftHeld &&
        hasAdvancedTooltipDetails(description, advancedDescription)
    );
}
