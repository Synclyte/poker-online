import { describe, expect, it } from 'vitest';
import {
    GLOSSARY_TERMS,
    extractGlossaryTerms,
    extractReferencedCardIds,
    parseDescriptionSegments,
    stripDescriptionMarkup,
} from '../src/pages/Game/descriptionFormatting';

describe('descriptionFormatting', () => {
    it('parses plain text, val, neg, kw (default and custom label), and all four suits', () => {
        const input =
            'Gain {val:+50} chips ({kw:effective_blind}), avoid {neg:folding}, draw {suit:heart|Hearts}, {suit:diamond}, {suit:spade}, or {suit:club}. See {kw:luck|draft luck}.';
        expect(parseDescriptionSegments(input)).toEqual([
            { kind: 'text', text: 'Gain ' },
            { kind: 'val', text: '+50' },
            { kind: 'text', text: ' chips (' },
            { kind: 'kw', id: 'effective_blind', label: 'Effective Blind' },
            { kind: 'text', text: '), avoid ' },
            { kind: 'neg', text: 'folding' },
            { kind: 'text', text: ', draw ' },
            { kind: 'suit', suit: 'heart', label: 'Hearts' },
            { kind: 'text', text: ', ' },
            { kind: 'suit', suit: 'diamond', label: 'Diamond' },
            { kind: 'text', text: ', ' },
            { kind: 'suit', suit: 'spade', label: 'Spade' },
            { kind: 'text', text: ', or ' },
            { kind: 'suit', suit: 'club', label: 'Club' },
            { kind: 'text', text: '. See ' },
            { kind: 'kw', id: 'luck', label: 'draft luck' },
            { kind: 'text', text: '.' },
        ]);
    });

    it('degrades malformed, unclosed, empty, and unknown tags safely to plain text', () => {
        expect(parseDescriptionSegments('plain text')).toEqual([{ kind: 'text', text: 'plain text' }]);
        expect(parseDescriptionSegments('')).toEqual([]);
        expect(parseDescriptionSegments('a {unclosed')).toEqual([{ kind: 'text', text: 'a {unclosed' }]);
        expect(parseDescriptionSegments('{nocolon} {val:} {foo:bar}')).toEqual([
            { kind: 'text', text: '{nocolon} {val:} {foo:bar}' },
        ]);
        expect(parseDescriptionSegments('{kw:missing_term|Fallback}')).toEqual([
            { kind: 'text', text: 'Fallback' },
        ]);
        expect(parseDescriptionSegments('{suit:star}')).toEqual([
            { kind: 'text', text: 'star' },
        ]);
    });

    it('extracts deduplicated glossary terms in order and ignores unknown IDs', () => {
        const text =
            '{kw:luck} boosts {kw:held} and {kw:luck|more luck}, ignores {kw:unknown}, and mentions {kw:consumable}.';
        expect(extractGlossaryTerms(text)).toEqual([
            GLOSSARY_TERMS.luck,
            GLOSSARY_TERMS.held,
            GLOSSARY_TERMS.consumable,
        ]);
    });

    it('strips markup tags to readable plain text', () => {
        const input = 'Pay {val:10} for a {kw:consumable} or {suit:spade}. {neg:Careful}!';
        expect(stripDescriptionMarkup(input)).toBe('Pay 10 for a Consumable or Spade. Careful!');
    });

    it('parses card references, extracts deduplicated card IDs in order, and resolves labels when stripping', () => {
        const input = 'Gives a {card:chip_boost}, then {card:draw_card_self|Extra Hole} and another {card:chip_boost}. Bad: {card: }';
        expect(parseDescriptionSegments(input)).toEqual([
            { kind: 'text', text: 'Gives a ' },
            { kind: 'card', id: 'chip_boost' },
            { kind: 'text', text: ', then ' },
            { kind: 'card', id: 'draw_card_self', label: 'Extra Hole' },
            { kind: 'text', text: ' and another ' },
            { kind: 'card', id: 'chip_boost' },
            { kind: 'text', text: '. Bad: {card: }' },
        ]);
        expect(extractReferencedCardIds(input)).toEqual(['chip_boost', 'draw_card_self']);

        const labels: Record<string, string> = { chip_boost: 'Chip Boost' };
        expect(stripDescriptionMarkup(input, id => labels[id])).toBe(
            'Gives a Chip Boost, then Extra Hole and another Chip Boost. Bad: {card: }',
        );
        expect(stripDescriptionMarkup('{card:chip_boost}')).toBe('chip_boost');
    });
});
