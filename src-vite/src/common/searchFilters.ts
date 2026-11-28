// Canonical CLI field names for the app's structured search tokens.
export function normalizeSearchFilters(tokens: ReadonlyArray<{ type: string; value: string }>): Array<[string, string]> | null {
  const aliases: Record<string, string> = { scope: 'match', text: 'ocr', people: 'person', tags: 'tag', objects: 'object', scenes: 'scene', places: 'place' };
  const supported = new Set(['match', 'person', 'tag', 'scene', 'object', 'ocr', 'folder', 'location', 'place', 'camera', 'make', 'model', 'lens', 'after', 'before']);
  const filters: Array<[string, string]> = [];
  for (const token of tokens) {
    if (token.type === 'raw') continue;
    const kind = aliases[token.type] || token.type;
    if (!supported.has(kind)) return null;
    filters.push([kind, token.value]);
  }
  return filters;
}
