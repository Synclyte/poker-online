export type GlossaryId =
    | 'effective_blind'
    | 'income_boost'
    | 'unmarked'
    | 'joker'
    | 'forced_draw'
    | 'luck'
    | 'held'
    | 'consumable'
    | 'called_chips'
    | 'showdown'
    | 'secret'
    | 'slot_limit'
    | 'burst_pool'
    | 'blackjack'
    | 'draft';

export interface GlossaryEntry {
    id: GlossaryId;
    label: string;
    description: string;
}

export const GLOSSARY_TERMS: Record<GlossaryId, GlossaryEntry> = {
    effective_blind: {
        id: 'effective_blind',
        label: 'Effective Blind',
        description: 'Base blind after applied modifiers. Determines blind size, minimum raise, and maximum bet',
    },
    income_boost: {
        id: 'income_boost',
        label: 'Income Boost',
        description: 'Percentage bonus applied to chip gains',
    },
    unmarked: {
        id: 'unmarked',
        label: 'Unmarked',
        description: 'A rankless, suitless card. Cannot form pairs, but can still be affected by special cards',
    },
    joker: {
        id: 'joker',
        label: 'Joker',
        description: 'Wild card matching any rank or suit in poker hands. Always acts as the best possible card in a given hand',
    },
    forced_draw: {
        id: 'forced_draw',
        label: 'Forced Draw',
        description: 'A rule constraining the next hole or community card drawn. Always draws the first card matching the conditions from the top of the deck',
    },
    luck: {
        id: 'luck',
        label: 'Luck',
        description: 'Impacts the rarity of special cards drawn. Higher luck draws rarer cards',
    },
    held: {
        id: 'held',
        label: 'Held',
        description: 'Persistent special card which cannot be expended through use',
    },
    consumable: {
        id: 'consumable',
        label: 'Consumable',
        description: 'Single use special card, destroyed after use',
    },
    called_chips: {
        id: 'called_chips',
        label: 'Called Chips',
        description: 'Chips matched by an opponent (excludes uncalled raises and withdrawn bets)',
    },
    showdown: {
        id: 'showdown',
        label: 'Showdown',
        description: 'Final hand reveal when 2+ players remain unfolded',
    },
    secret: {
        id: 'secret',
        label: 'Secret',
        description: 'Hidden card earned rarely from taking certain actions in the game',
    },
    slot_limit: {
        id: 'slot_limit',
        label: 'Slot Limit',
        description: 'Maximum number of special cards you can hold simultaneously',
    },
    burst_pool: {
        id: 'burst_pool',
        label: 'Burst Pool',
        description: 'Unique pool of consumable cards granted by Special (excludes held and Draft Only cards)',
    },
    blackjack: {
        id: 'blackjack',
        label: 'Blackjack',
        description: 'Closest hand total to 21 without busting (Aces 1 or 11, face cards 10, Jokers 0-11)',
    },
    draft: {
        id: 'draft',
        label: 'Draft',
        description: 'Choice of special cards offered to pot winners post showdown. Only granted given a large enough pot proportional to blind size',
    },
};

export type SuitKey = 'heart' | 'diamond' | 'spade' | 'club';

const SUIT_LABELS: Record<SuitKey, string> = {
    heart: 'Heart',
    diamond: 'Diamond',
    spade: 'Spade',
    club: 'Club',
};

export type DescriptionSegment =
    | { kind: 'text'; text: string }
    | { kind: 'val'; text: string }
    | { kind: 'neg'; text: string }
    | { kind: 'kw'; id: string; label: string }
    | { kind: 'suit'; suit: SuitKey; label: string }
    | { kind: 'card'; id: string; label?: string };

function isGlossaryId(id: string): id is GlossaryId {
    return Object.prototype.hasOwnProperty.call(GLOSSARY_TERMS, id);
}

function isSuitKey(suit: string): suit is SuitKey {
    return Object.prototype.hasOwnProperty.call(SUIT_LABELS, suit);
}

function pushText(segments: DescriptionSegment[], text: string): void {
    if (!text) return;
    const last = segments[segments.length - 1];
    if (last?.kind === 'text') {
        last.text += text;
    } else {
        segments.push({ kind: 'text', text });
    }
}

export function parseDescriptionSegments(text: string): DescriptionSegment[] {
    if (!text) return [];

    const segments: DescriptionSegment[] = [];
    let cursor = 0;

    while (cursor < text.length) {
        const open = text.indexOf('{', cursor);
        if (open === -1) {
            pushText(segments, text.slice(cursor));
            break;
        }

        if (open > cursor) {
            pushText(segments, text.slice(cursor, open));
        }

        const close = text.indexOf('}', open + 1);
        if (close === -1) {
            pushText(segments, text.slice(open));
            break;
        }

        const rawToken = text.slice(open + 1, close);
        const colon = rawToken.indexOf(':');
        if (colon === -1) {
            pushText(segments, text.slice(open, close + 1));
            cursor = close + 1;
            continue;
        }

        const tag = rawToken.slice(0, colon);
        const body = rawToken.slice(colon + 1);
        if (!body) {
            pushText(segments, text.slice(open, close + 1));
            cursor = close + 1;
            continue;
        }

        if (tag === 'val') {
            segments.push({ kind: 'val', text: body });
        } else if (tag === 'neg') {
            segments.push({ kind: 'neg', text: body });
        } else if (tag === 'kw') {
            const pipe = body.indexOf('|');
            const id = pipe === -1 ? body : body.slice(0, pipe);
            const customLabel = pipe === -1 ? '' : body.slice(pipe + 1);
            if (isGlossaryId(id)) {
                segments.push({
                    kind: 'kw',
                    id,
                    label: customLabel || GLOSSARY_TERMS[id].label,
                });
            } else {
                pushText(segments, customLabel || id);
            }
        } else if (tag === 'suit') {
            const pipe = body.indexOf('|');
            const suit = (pipe === -1 ? body : body.slice(0, pipe)).toLowerCase();
            const customLabel = pipe === -1 ? '' : body.slice(pipe + 1);
            if (isSuitKey(suit)) {
                segments.push({
                    kind: 'suit',
                    suit,
                    label: customLabel || SUIT_LABELS[suit],
                });
            } else {
                pushText(segments, customLabel || body);
            }
        } else if (tag === 'card') {
            const pipe = body.indexOf('|');
            const id = (pipe === -1 ? body : body.slice(0, pipe)).trim();
            const customLabel = pipe === -1 ? '' : body.slice(pipe + 1);
            if (id) {
                segments.push({
                    kind: 'card',
                    id,
                    ...(customLabel ? { label: customLabel } : {}),
                });
            } else {
                pushText(segments, text.slice(open, close + 1));
            }
        } else {
            pushText(segments, text.slice(open, close + 1));
        }

        cursor = close + 1;
    }

    return segments;
}

export function extractGlossaryTerms(text: string): GlossaryEntry[] {
    const seen = new Set<GlossaryId>();
    const entries: GlossaryEntry[] = [];

    for (const seg of parseDescriptionSegments(text)) {
        if (seg.kind === 'kw' && isGlossaryId(seg.id) && !seen.has(seg.id)) {
            seen.add(seg.id);
            entries.push(GLOSSARY_TERMS[seg.id]);
        }
    }

    return entries;
}

export function extractReferencedCardIds(text: string): string[] {
    const seen = new Set<string>();
    const ids: string[] = [];

    for (const seg of parseDescriptionSegments(text)) {
        if (seg.kind === 'card' && !seen.has(seg.id)) {
            seen.add(seg.id);
            ids.push(seg.id);
        }
    }

    return ids;
}

export function stripDescriptionMarkup(
    text: string,
    resolveCardLabel?: (id: string) => string | undefined,
): string {
    return parseDescriptionSegments(text)
        .map(seg => {
            if (seg.kind === 'kw' || seg.kind === 'suit') return seg.label;
            if (seg.kind === 'card') return seg.label || resolveCardLabel?.(seg.id) || seg.id;
            return seg.text;
        })
        .join('');
}
