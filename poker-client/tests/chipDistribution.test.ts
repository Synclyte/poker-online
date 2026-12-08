import { describe, it, expect } from 'vitest';
import { CHIP_HARD_CAP, CHIP_SOFT_CAP, getChipCounts } from '../src/pages/Game/chipDistribution';

function totalCount(counts: ReturnType<typeof getChipCounts>): number {
    return counts[1] + counts[10] + counts[25] + counts[50] + counts[250] + counts[1000];
}

function totalValue(counts: ReturnType<typeof getChipCounts>): number {
    return (
        counts[1] * 1 +
        counts[10] * 10 +
        counts[25] * 25 +
        counts[50] * 50 +
        counts[250] * 250 +
        counts[1000] * 1000
    );
}

describe('getChipCounts', () => {
    it('returns all zeros for 0, negative, and fractional values below 1', () => {
        for (const amount of [0, -1, -500, 0.9]) {
            const counts = getChipCounts(amount);
            expect(counts).toEqual({ 1: 0, 10: 0, 25: 0, 50: 0, 250: 0, 1000: 0 });
            expect(totalCount(counts)).toBe(0);
        }
    });

    it('floors non-integer amounts and preserves exact denomination value below the soft cap', () => {
        for (const amount of [1, 7, 19.8, 43, 125, 275, 1500, 3420]) {
            const counts = getChipCounts(amount);
            expect(totalValue(counts)).toBe(Math.floor(amount));
            expect(totalCount(counts)).toBeLessThanOrEqual(CHIP_SOFT_CAP);
        }
    });

    it('uses larger denominations cleanly as totals climb', () => {
        const small = getChipCounts(25);
        expect(small[10]).toBe(2);
        expect(small[1]).toBe(5);

        const large = getChipCounts(25000);
        expect(large[1000]).toBeGreaterThan(0);
        expect(large[250]).toBeGreaterThanOrEqual(0);
    });

    it('caps total chip particles smoothly between soft and hard caps for massive amounts', () => {
        for (const amount of [25000, 250000, 1_000_000, 100_000_000]) {
            const counts = getChipCounts(amount);
            const total = totalCount(counts);
            expect(total).toBeLessThanOrEqual(CHIP_HARD_CAP);
            for (const denom of [1, 10, 25, 50, 250, 1000] as const) {
                expect(Number.isInteger(counts[denom])).toBe(true);
                expect(counts[denom]).toBeGreaterThanOrEqual(0);
            }
        }
    });
});
