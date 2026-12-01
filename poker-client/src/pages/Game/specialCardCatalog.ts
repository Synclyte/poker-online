import type { SpecialCardMetadata } from './game.types';

const specialCardMetadataMap = new Map<string, SpecialCardMetadata>();

export function setSpecialCardCatalog(entries: SpecialCardMetadata[]): void {
    specialCardMetadataMap.clear();
    for (const entry of entries) {
        specialCardMetadataMap.set(entry.id, entry);
    }
}

export function hasSpecialCardCatalog(): boolean {
    return specialCardMetadataMap.size > 0;
}

export function getSpecialCardMetadata(cardId: string): SpecialCardMetadata | undefined {
    return specialCardMetadataMap.get(cardId);
}
