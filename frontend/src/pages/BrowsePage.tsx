import { CatalogBrowser, type CatalogBrowserMode } from '@/components/discover/CatalogBrowser';

export type BrowseKind = 'movies' | 'series' | 'anime';

const COPY: Record<
  BrowseKind,
  { mode: Extract<CatalogBrowserMode, 'movies' | 'series' | 'anime'>; title: string; description: string }
> = {
  movies: {
    mode: 'movies',
    title: 'Movies',
    description:
      'Feature films from every movie catalog your add-ons expose. Pick a catalog, narrow by genre, year or rating, and load more as you go.',
  },
  series: {
    mode: 'series',
    title: 'Series',
    description:
      'Episodic storytelling from every series catalog your add-ons expose. Pick a catalog, narrow by genre, year or rating, and find your next show.',
  },
  anime: {
    mode: 'anime',
    title: 'Anime',
    description:
      'Animated films and series — pulled from dedicated anime catalogs when your add-ons provide them, or the Animation shelves of your series catalogs.',
  },
};

export default function BrowsePage({ kind }: { kind: BrowseKind }) {
  const copy = COPY[kind];
  return (
    <CatalogBrowser
      mode={copy.mode}
      eyebrow="Collection"
      title={copy.title}
      description={copy.description}
    />
  );
}
