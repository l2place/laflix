import { Link, Route, Routes, useLocation } from 'react-router-dom';
import { CheckCircle2, XCircle } from 'lucide-react';
import clsx from 'clsx';
import { Nav } from '@/components/Nav';
import { DetailsModal } from '@/components/DetailsModal';
import { useStore } from '@/lib/store';
import HomePage from '@/pages/HomePage';
import DiscoverPage from '@/pages/DiscoverPage';
import CategoriesPage from '@/pages/CategoriesPage';
import SearchPage from '@/pages/SearchPage';
import LibraryPage from '@/pages/LibraryPage';
import AddonsPage from '@/pages/AddonsPage';
import SettingsPage from '@/pages/SettingsPage';
import PlayerPage from '@/pages/PlayerPage';

export default function App() {
  const location = useLocation();
  const { toasts, dismissToast, addons, settings } = useStore();
  const isPlayer = location.pathname === '/player';
  const onboarding = location.pathname === '/' && addons.length === 0 && !settings.onboardingDone;
  return (
    <>
      {!isPlayer && !onboarding && <Nav />}
      <main className="min-h-screen">
        <Routes>
          <Route path="/" element={<HomePage />} />
          <Route path="/discover" element={<DiscoverPage />} />
          <Route path="/categories" element={<CategoriesPage />} />
          <Route path="/search" element={<SearchPage />} />
          <Route path="/library" element={<LibraryPage />} />
          <Route path="/addons" element={<AddonsPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/player" element={<PlayerPage />} />
          <Route path="*" element={<NotFound />} />
        </Routes>
      </main>
      <DetailsModal />
      <div className="pointer-events-none fixed bottom-4 right-4 z-[80] flex w-[min(360px,calc(100vw-2rem))] flex-col gap-2">
        {toasts.map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => dismissToast(t.id)}
            className={clsx(
              'pointer-events-auto flex animate-riseIn items-center gap-2.5 rounded-[8px] border px-3.5 py-2.5 text-left text-[0.86rem] shadow-card backdrop-blur',
              t.tone === 'err' ? 'border-err/30 bg-[#2a1414]/95 text-err' : 'border-white/12 bg-[#1c1c1c]/95 text-white',
            )}
          >
            {t.tone === 'err' ? <XCircle size={16} className="shrink-0" /> : <CheckCircle2 size={16} className="shrink-0 text-green" />}
            <span className="min-w-0 flex-1">{t.message}</span>
          </button>
        ))}
      </div>
    </>
  );
}

function NotFound() {
  return (
    <div className="container-page flex min-h-[70vh] flex-col items-center justify-center pt-[68px] text-center">
      <p className="font-display text-[5rem] leading-none text-white/15">404</p>
      <h1 className="mt-4 font-display text-[2rem] text-white">This page went off-air.</h1>
      <p className="mt-2 text-[0.92rem] text-muted">The address does not match anything in the LAFLIX interface.</p>
      <Link to="/" className="btn-primary mt-6">Back to Home</Link>
    </div>
  );
}
