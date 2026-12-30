export const CHIP_SOFT_CAP = 170;
export const CHIP_HARD_CAP = 250;
export const PERFORMANCE_MODE_CHIP_CAP = 50;

export type ChipCounts = Record<1 | 10 | 25 | 50 | 250 | 1000, number>;

const CHIP_DENOMS_DESC: readonly (keyof ChipCounts)[] = [1000, 250, 50, 25, 10, 1];

export function capChipCounts(counts: ChipCounts, maxParticles: number): ChipCounts {
    const safeMax = Math.max(1, Math.floor(maxParticles));
    const total = CHIP_DENOMS_DESC.reduce((sum, denom) => sum + counts[denom], 0);
    if (total <= safeMax) {
        return counts;
    }

    const scale = safeMax / total;
    const capped: ChipCounts = {
        1: Math.floor(counts[1] * scale),
        10: Math.floor(counts[10] * scale),
        25: Math.floor(counts[25] * scale),
        50: Math.floor(counts[50] * scale),
        250: Math.floor(counts[250] * scale),
        1000: Math.floor(counts[1000] * scale),
    };

    const cappedTotal = CHIP_DENOMS_DESC.reduce((sum, denom) => sum + capped[denom], 0);
    if (cappedTotal === 0) {
        const highestPresent = CHIP_DENOMS_DESC.find((denom) => counts[denom] > 0);
        if (highestPresent !== undefined) {
            capped[highestPresent] = 1;
        }
    }

    return capped;
}

export function getChipCounts(rawAmount: number): ChipCounts {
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

    const rawTotal = ones + tens + twentyFives + fifties + twoHundredFifties + thousands;

    if (rawTotal > CHIP_SOFT_CAP) {
        const excess = rawTotal - CHIP_SOFT_CAP;
        const targetTotal = Math.min(
            CHIP_HARD_CAP,
            Math.round(CHIP_SOFT_CAP + (CHIP_HARD_CAP - CHIP_SOFT_CAP) * (excess / (excess + 300)))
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
