import { useEffect, useRef, useState } from 'react';
import { Link, NavLink, useLocation } from 'react-router-dom';
import {
  Check,
  Compass,
  Film,
  Home,
  Library,
  Search,
  Settings as SettingsIcon,
  SlidersHorizontal,
  Tv,
  User,
  Users,
} from 'lucide-react';
import { Logo } from '@/components/brand/Logo';
import { cn } from '@/lib/utils';
import { useScrolled } from '@/hooks/useScrolled';
import { useSettings } from '@/hooks/useSettings';
import { resolveTvMode, useUiStore } from '@/stores/uiStore';

const NAV_LINKS = [
  { to: '/', label: 'Home', end: true },
  { to: '/discover', label: 'Discover' },
  { to: '/movies', label: 'Movies' },
  { to: '/series', label: 'Series' },
  { to: '/anime', label: 'Anime' },
  { to: '/library', label: 'Library' },
  { to: '/addons', label: 'Add-ons' },
];

const MOBILE_TABS = [
  { to: '/', label: 'Home', icon: Home, end: true },
  { to: '/discover', label: 'Discover', icon: Compass },
  { to: '/search', label: 'Search', icon: Search },
  { to: '/library', label: 'Library', icon: Library },
  { to: '/addons', label: 'Add-ons', icon: SlidersHorizontal },
];

function ProfileMenu() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const location = useLocation();
  const tvMode = useUiStore((s) => s.tvMode);
  const setTvMode = useUiStore((s) => s.setTvMode);
  const { data: settings } = useSettings();

  useEffect(() => {
    setOpen(false);
  }, [location.pathname]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (ref.current && !ref.current.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('mousedown', onPointerDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const toggleTv = () => {
    const next = tvMode ? 'off' : 'on';
    const resolved = resolveTvMode(next);
    setTvMode(resolved);
    document.body.dataset.tv = String(resolved);
    // Persist through the settings API only when settings are loaded.
    if (settings) {
      void import('@/lib/api').then(({ api }) =>
        api.settings.save({ ...settings, appearance: { ...settings.appearance, tvMode: next } }).catch(() => undefined),
      );
    }
  };

  return (
    <div className="relative" ref={ref}>
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="Profile menu"
        onClick={() => setOpen((v) => !v)}
        className="inline-flex h-9 w-9 items-center justify-center overflow-hidden rounded-lg bg-gradient-to-br from-[#2a2a2e] to-[#131316] text-white ring-1 ring-white/15 transition-all hover:ring-white/35"
      >
        <span className="absolute h-9 w-9 bg-brand/0" aria-hidden />
        <User className="h-[18px] w-[18px]" aria-hidden />
      </button>
      {open ? (
        <div
          role="menu"
          className="glass-panel absolute right-0 top-full z-50 mt-2.5 w-60 overflow-hidden rounded-xl p-1.5 shadow-lift"
        >
          <div className="flex items-center gap-3 rounded-lg px-2.5 py-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-md bg-brand text-sm font-extrabold text-white">
              L
            </div>
            <div className="min-w-0">
              <p className="truncate text-sm font-semibold text-white">Local profile</p>
              <p className="text-[0.7rem] text-copy-muted">Stored on this device only</p>
            </div>
          </div>
          <div className="my-1 h-px bg-white/[0.07]" />
          <Link
            role="menuitem"
            to="/library"
            className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm text-copy-secondary transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <Library className="h-4 w-4" /> My Library
          </Link>
          <Link
            role="menuitem"
            to="/addons"
            className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm text-copy-secondary transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <SlidersHorizontal className="h-4 w-4" /> Manage Add-ons
          </Link>
          <Link
            role="menuitem"
            to="/settings"
            className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm text-copy-secondary transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <SettingsIcon className="h-4 w-4" /> Settings
          </Link>
          <div className="my-1 h-px bg-white/[0.07]" />
          <button
            role="menuitemcheckbox"
            aria-checked={tvMode}
            type="button"
            onClick={toggleTv}
            className="flex w-full items-center justify-between gap-2.5 rounded-lg px-2.5 py-2 text-sm text-copy-secondary transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <span className="inline-flex items-center gap-2.5">
              <Tv className="h-4 w-4" /> TV mode
            </span>
            {tvMode ? <Check className="h-4 w-4 text-success" /> : <span className="text-[0.68rem] text-copy-muted">Off</span>}
          </button>
        </div>
      ) : null}
    </div>
  );
}

export function TopNav() {
  const location = useLocation();
  const scrolled = useScrolled(36);
  const transparentRoutes = location.pathname === '/' || location.pathname.startsWith('/details/');
  const solid = scrolled || !transparentRoutes;

  return (
    <>
      <header
        className={cn(
          'fixed inset-x-0 top-0 z-50 transition-[background-color,border-color,backdrop-filter] duration-300',
          solid
            ? 'border-b border-white/[0.07] bg-[#080808]/92 backdrop-blur-xl supports-[backdrop-filter]:bg-[#080808]/80'
            : 'border-b border-transparent bg-gradient-to-b from-black/70 via-black/25 to-transparent',
        )}
      >
        <div className="container-page flex h-[64px] items-center gap-4 sm:h-[68px] lg:gap-8">
          <Link
            to="/"
            aria-label="LAFLIX home"
            className="group inline-flex shrink-0 items-center gap-2.5 rounded-md"
          >
            <Logo markClassName="h-8 w-8 transition-transform duration-300 group-hover:scale-105" wordmarkClassName="h-[18px]" />
          </Link>

          <nav className="hidden min-w-0 flex-1 items-center gap-0.5 lg:flex xl:gap-1" aria-label="Primary">
            {NAV_LINKS.map((link) => (
              <NavLink
                key={link.to}
                to={link.to}
                end={link.end}
                className={({ isActive }) =>
                  cn(
                    'tv-nav-link relative rounded-md px-3 py-2 text-[0.865rem] font-medium tracking-[-0.005em] transition-colors duration-200',
                    isActive ? 'text-white' : 'text-[#b8b8c0] hover:text-white',
                  )
                }
              >
                {({ isActive }) => (
                  <>
                    {link.label}
                    {isActive ? (
                      <span
                        className="absolute inset-x-3 -bottom-[3px] h-[2px] rounded-full bg-brand"
                        aria-hidden="true"
                      />
                    ) : null}
                  </>
                )}
              </NavLink>
            ))}
          </nav>

          <div className="ml-auto flex items-center gap-1 sm:gap-1.5 lg:ml-0">
            <Link
              to="/search"
              aria-label="Search"
              className="inline-flex h-9 w-9 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
            >
              <Search className="h-[19px] w-[19px]" />
            </Link>
            <Link
              to="/settings"
              aria-label="Settings"
              className="hidden h-9 w-9 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white sm:inline-flex"
            >
              <SettingsIcon className="h-[19px] w-[19px]" />
            </Link>
            <span className="mx-1 hidden h-6 w-px bg-white/15 sm:block" aria-hidden="true" />
            <ProfileMenu />
          </div>
        </div>
      </header>

      {/* Mobile bottom navigation */}
      <nav
        className="safe-bottom fixed inset-x-0 bottom-0 z-50 border-t border-white/[0.08] bg-[#0b0b0c]/95 backdrop-blur-xl lg:hidden"
        aria-label="Mobile"
      >
        <div className="grid h-[58px] grid-cols-5">
          {MOBILE_TABS.map((tab) => {
            const Icon = tab.icon;
            return (
              <NavLink
                key={tab.to}
                to={tab.to}
                end={tab.end}
                className={({ isActive }) =>
                  cn(
                    'relative flex flex-col items-center justify-center gap-1 text-[0.62rem] font-medium transition-colors',
                    isActive ? 'text-white' : 'text-copy-muted hover:text-copy-secondary',
                  )
                }
              >
                {({ isActive }) => (
                  <>
                    {isActive ? (
                      <span className="absolute top-0 h-[2px] w-8 rounded-full bg-brand" aria-hidden="true" />
                    ) : null}
                    <Icon className="h-[19px] w-[19px]" strokeWidth={isActive ? 2.4 : 2} />
                    {tab.label}
                  </>
                )}
              </NavLink>
            );
          })}
        </div>
      </nav>
    </>
  );
}

export const NAV_ICONS = { Film, Users };
