import { describe, it, expect, beforeEach } from 'vitest';
import { buildSpecialCardInfo, parseCardString } from '../src/pages/Game/cardUtils';
import {
    getSpecialCardMetadata,
    hasSpecialCardCatalog,
    setSpecialCardCatalog,
} from '../src/pages/Game/specialCardCatalog';
import { isValidPlayerName } from '../src/utils/validation';

describe('parseCardString', () => {
    it('marks empty card strings as hidden', () => {
        expect(parseCardString('')).toEqual({
            isHidden: true,
            rank: '',
            suitSymbol: '',
            color: '',
        });
    });

    it('parses all four suits, ranks, case-insensitivity, and colors', () => {
        expect(parseCardString('a:s')).toEqual({
            isHidden: false,
            rank: 'A',
            suitSymbol: 'spade',
            color: '#000000',
        });
        expect(parseCardString('10:C')).toEqual({
            isHidden: false,
            rank: '10',
            suitSymbol: 'club',
            color: '#000000',
        });
        expect(parseCardString('k:h')).toEqual({
            isHidden: false,
            rank: 'K',
            suitSymbol: 'heart',
            color: '#e53935',
        });
        expect(parseCardString('q:D')).toEqual({
            isHidden: false,
            rank: 'Q',
            suitSymbol: 'diamond',
            color: '#e53935',
        });
    });

    it('strips leading * wildcard prefix used by joker cards', () => {
        expect(parseCardString('*joker:s')).toEqual({
            isHidden: false,
            rank: 'JOKER',
            suitSymbol: 'spade',
            color: '#000000',
        });
    });

    it('falls back safely on unknown suits', () => {
        expect(parseCardString('7:x')).toEqual({
            isHidden: false,
            rank: '7',
            suitSymbol: '',
            color: '#000000',
        });
    });
});

describe('specialCardCatalog & buildSpecialCardInfo', () => {
    beforeEach(() => {
        setSpecialCardCatalog([]);
    });

    it('tracks population, replacement, and lookup misses', () => {
        expect(hasSpecialCardCatalog()).toBe(false);
        expect(getSpecialCardMetadata('joker')).toBeUndefined();

        setSpecialCardCatalog([
            {
                id: 'joker',
                label: 'Joker',
                description: 'Turns target card into a Joker.',
                rarity: 'rare',
                target: 'selfOrCommunityCard',
                isHeld: false,
                isUsableHeld: false,
                playAnimation: 'center',
            },
        ]);

        expect(hasSpecialCardCatalog()).toBe(true);
        expect(getSpecialCardMetadata('joker')?.label).toBe('Joker');

        setSpecialCardCatalog([
            {
                id: 'magnet',
                label: 'Magnet',
                description: 'Passive magnet.',
                rarity: 'uncommon',
                target: 'none',
                isHeld: true,
                isUsableHeld: false,
                playAnimation: 'none',
            },
        ]);

        expect(getSpecialCardMetadata('joker')).toBeUndefined();
        expect(getSpecialCardMetadata('magnet')?.isHeld).toBe(true);
    });

    it('builds default info for empty or unknown cards and respects overrides', () => {
        expect(buildSpecialCardInfo('')).toEqual({
            label: 'Special',
            description: 'No description',
            target: 'none',
            rarity: 'common',
            isHeld: false,
            isUsableHeld: false,
            playAnimation: 'center',
        });

        setSpecialCardCatalog([
            {
                id: 'chip_boost',
                label: 'Chip Boost',
                description: 'Catalog description',
                rarity: 'uncommon',
                target: 'none',
                isHeld: false,
                isUsableHeld: false,
                playAnimation: 'click',
            },
        ]);

        expect(
            buildSpecialCardInfo('chip_boost', 'Dynamic server description', (id) => `/assets/${id}.png`)
        ).toEqual({
            label: 'Chip Boost',
            description: 'Dynamic server description',
            imgSrc: '/assets/chip_boost.png',
            target: 'none',
            rarity: 'uncommon',
            isHeld: false,
            isUsableHeld: false,
            playAnimation: 'click',
        });

        expect(buildSpecialCardInfo('unknown_card')).toEqual({
            label: 'unknown_card',
            description: 'No description',
            target: 'none',
            rarity: 'common',
            isHeld: false,
            isUsableHeld: false,
            playAnimation: 'center',
        });
    });
});

describe('isValidPlayerName', () => {
    it('accepts valid 3-12 char trimmed extended ASCII names', () => {
        expect(isValidPlayerName('Ace')).toBe(true);
        expect(isValidPlayerName('  Player   1  ')).toBe(true);
        expect(isValidPlayerName('José_99')).toBe(true);
        expect(isValidPlayerName('123456789012')).toBe(true);
    });

    it('rejects names too short, too long, non-string, or containing control/non-Latin1 chars', () => {
        expect(isValidPlayerName('ab')).toBe(false);
        expect(isValidPlayerName('   ab   ')).toBe(false);
        expect(isValidPlayerName('1234567890123')).toBe(false);
        expect(isValidPlayerName('bad\nname')).toBe(false);
        expect(isValidPlayerName('del\x7fname')).toBe(false);
        expect(isValidPlayerName('poker🔥')).toBe(false);
        expect(isValidPlayerName(123 as unknown as string)).toBe(false);
    });
});
