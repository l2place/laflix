/** Shared filter helpers for the catalog browser and search page. */

export const RATING_VALUES = ['9', '8', '7', '6'] as const;

/** Normalise a `minRating` URL value to one of the supported buckets. */
export function parseMinRating(raw: string | null | undefined): string {
  if (!raw) return '';
  return (RATING_VALUES as readonly string[]).includes(raw) ? raw : '';
}

export const MIN_RATING_OPTIONS: { value: string; label: string }[] = [
  { value: '', label: 'Any rating' },
  { value: '9', label: '9+ rating' },
  { value: '8', label: '8+ rating' },
  { value: '7', label: '7+ rating' },
  { value: '6', label: '6+ rating' },
];

/** "Any year" followed by the current year down to 1980. */
export function buildYearOptions(selected: string): { value: string; label: string }[] {
  const current = new Date().getFullYear();
  const options: { value: string; label: string }[] = [{ value: '', label: 'Any year' }];
  if (
    selected &&
    (!/^\d{4}$/.test(selected) || Number(selected) > current || Number(selected) < 1980)
  ) {
    options.push({ value: selected, label: selected });
  }
  for (let y = current; y >= 1980; y -= 1) {
    options.push({ value: String(y), label: String(y) });
  }
  return options;
}

/** Year-shaped catalogs expose four-digit years in their `genres` list. */
export function isYearLabel(value: string): boolean {
  return /^\d{4}$/.test(value.trim());
}
