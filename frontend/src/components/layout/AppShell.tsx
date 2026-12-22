import { useEffect } from 'react';
import { Outlet, useLocation } from 'react-router-dom';
import { TopNav } from './TopNav';
import { Toaster } from '@/components/ui/Toaster';
import { applyAppearance, useSettings } from '@/hooks/useSettings';
import { useSpatialNavigation } from '@/hooks/useSpatialNavigation';

/** Syncs server settings (theme, accent, poster size, TV mode) into the DOM. */
function AppearanceSync() {
  const { data } = useSettings();
  useEffect(() => {
    if (data) applyAppearance(data);
  }, [data]);
  return null;
}

function ScrollToTop() {
  const { pathname } = useLocation();
  useEffect(() => {
    window.scrollTo({ top: 0, behavior: 'auto' });
  }, [pathname]);
  return null;
}

export function AppShell() {
  useSpatialNavigation();

  return (
    <div className="min-h-screen bg-ink pb-[58px] lg:pb-0">
      <AppearanceSync />
      <ScrollToTop />
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[300] focus:rounded-md focus:bg-white focus:px-4 focus:py-2 focus:text-sm focus:font-semibold focus:text-ink"
      >
        Skip to content
      </a>
      <TopNav />
      <main id="main-content">
        <Outlet />
      </main>
      <Toaster />
    </div>
  );
}
