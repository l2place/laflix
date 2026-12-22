import { Route, Routes } from 'react-router-dom';
import { AppShell } from '@/components/layout/AppShell';
import HomePage from '@/pages/HomePage';
import DiscoverPage from '@/pages/DiscoverPage';
import BrowsePage from '@/pages/BrowsePage';
import SearchPage from '@/pages/SearchPage';
import DetailsPage from '@/pages/DetailsPage';
import LibraryPage from '@/pages/LibraryPage';
import AddonsPage from '@/pages/AddonsPage';
import SettingsPage from '@/pages/SettingsPage';
import PlayerPage from '@/pages/PlayerPage';
import NotFoundPage from '@/pages/NotFoundPage';

export default function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route path="/" element={<HomePage />} />
        <Route path="/discover" element={<DiscoverPage />} />
        <Route path="/movies" element={<BrowsePage kind="movies" />} />
        <Route path="/series" element={<BrowsePage kind="series" />} />
        <Route path="/anime" element={<BrowsePage kind="anime" />} />
        <Route path="/search" element={<SearchPage />} />
        <Route path="/details/:type/:id" element={<DetailsPage />} />
        <Route path="/library" element={<LibraryPage />} />
        <Route path="/addons" element={<AddonsPage />} />
        <Route path="/settings" element={<SettingsPage />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
      <Route path="/player" element={<PlayerPage />} />
    </Routes>
  );
}
