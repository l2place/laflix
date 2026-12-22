import { CatalogBrowser } from '@/components/discover/CatalogBrowser';

export default function DiscoverPage() {
  return (
    <CatalogBrowser
      mode="all"
      eyebrow="Explore"
      title="Discover"
      description="Browse every catalog from the add-ons you've installed."
    />
  );
}
