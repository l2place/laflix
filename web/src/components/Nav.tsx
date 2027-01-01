import { useEffect, useRef, useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router-dom';
import { Download, History, Menu, Search, X } from 'lucide-react';
import clsx from 'clsx';
import { Logo } from './common';
import { useStore } from '@/lib/store';

const GITHUB_URL = 'https://github.com/l2place/laflix';

const LINKS = [
  { to: '/', label: 'Home' },
  { to: '/discover', label: 'Discover' },
  { to: '/categories', label: 'Categories' },
  { to: '/search', label: 'Search', search: true },
  { to: '/library', label: 'My List' },
];

export function Nav() {
  const location = useLocation();
  const navigate = useNavigate();
  const { settings, pushRecentSearch, clearRecentSearches } = useStore();
  const [scrolled, setScrolled] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [mobileOpen, setMobileOpen] = useState(false);
  const [recentOpen, setRecentOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const onHome = location.pathname === '/';
  const onSearchPage = location.pathname === '/search';

  const urlQuery = new URLSearchParams(location.search).get('q') || '';

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 24);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);

  // Keep the field mirrored to the URL so browser back/forward and direct links work.
  useEffect(() => {
    if (onSearchPage) {
      setSearchOpen(true);
      setQuery(urlQuery);
    }
  }, [onSearchPage, urlQuery]);

  useEffect(() => { setMobileOpen(false); }, [location.pathname]);

  useEffect(() => {
    if (!recentOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setRecentOpen(false);
    };
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [recentOpen]);

  const openSearch = () => {
    setSearchOpen(true);
    setRecentOpen(true);
    if (!onSearchPage) navigate('/search');
    window.setTimeout(() => inputRef.current?.focus(), 30);
  };

  const closeSearch = () => {
    setSearchOpen(false);
    setRecentOpen(false);
    setQuery('');
    if (onSearchPage) navigate('/');
  };

  const handleChange = (value: string) => {
    setQuery(value);
    if (!onSearchPage) navigate(`/search?q=${encodeURIComponent(value)}`, { replace: true });
    else navigate(`/search${value ? `?q=${encodeURIComponent(value)}` : ''}`, { replace: true });
  };

  const submit = () => {
    const q = query.trim();
    if (!q) return;
    pushRecentSearch(q);
    setRecentOpen(false);
    navigate(`/search?q=${encodeURIComponent(q)}`);
  };

  const solid = !onHome || scrolled || searchOpen;
  const recent = settings.recentSearches || [];

  return (
    <header
      className={clsx(
        'fixed inset-x-0 top-0 z-40 transition-colors duration-300',
        solid ? 'border-b border-white/[0.07] bg-ink/95 backdrop-blur-md' : 'bg-gradient-to-b from-black/80 via-black/40 to-transparent',
      )}
    >
      <div className="container-page flex h-[68px] items-center gap-4">
        <Logo onClick={() => setSearchOpen(false)} />

        <nav className="ml-3 hidden items-center gap-5 lg:flex">
          {LINKS.map((l) => {
            const active = l.search ? onSearchPage : location.pathname === l.to || (l.to !== '/' && location.pathname.startsWith(l.to));
            if (l.search) {
              return (
                <button
                  key={l.label}
                  type="button"
                  onClick={openSearch}
                  className={clsx(
                    'relative pb-1 text-[0.92rem] transition-colors',
                    active ? 'font-medium text-white' : 'text-muted hover:text-white',
                  )}
                >
                  {l.label}
                  {active && <span className="absolute inset-x-0 -bottom-[3px] h-[2px] rounded bg-accent" />}
                </button>
              );
            }
            return (
              <Link
                key={l.label}
                to={l.to}
                className={clsx(
                  'relative pb-1 text-[0.92rem] transition-colors',
                  active ? 'font-medium text-white' : 'text-muted hover:text-white',
                )}
              >
                {l.label}
                {active && <span className="absolute inset-x-0 -bottom-[3px] h-[2px] rounded bg-accent" />}
              </Link>
            );
          })}
        </nav>

        <div className="flex-1" />

        <div ref={wrapRef} className="relative hidden items-center sm:flex">
          {!searchOpen ? (
            <button
              type="button"
              onClick={openSearch}
              aria-label="Search"
              className="mr-4 flex h-9 w-9 items-center justify-center rounded-full text-muted transition hover:bg-white/10 hover:text-white"
            >
              <Search size={19} />
            </button>
          ) : (
            <div className="relative mr-4 w-[min(420px,42vw)] animate-fadeIn">
              <div className="flex h-10 items-center gap-2.5 rounded-full border border-white/20 bg-[#1d1d1d] px-4 shadow-[0_8px_28px_rgba(0,0,0,0.45)] focus-within:border-accent/80 focus-within:ring-2 focus-within:ring-accent/25">
                <Search size={16} className="shrink-0 text-muted" />
                <input
                  ref={inputRef}
                  value={query}
                  onChange={(e) => handleChange(e.target.value)}
                  onFocus={() => setRecentOpen(true)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') submit();
                    if (e.key === 'Escape') closeSearch();
                  }}
                  placeholder="Search titles…"
                  className="min-w-0 flex-1 bg-transparent text-[0.9rem] text-white placeholder:text-dim focus:outline-none"
                  aria-label="Search"
                />
                {query ? (
                  <button type="button" aria-label="Clear search" onClick={() => { handleChange(''); inputRef.current?.focus(); }} className="flex h-5 w-5 items-center justify-center rounded-full bg-white/10 text-muted hover:bg-white/20 hover:text-white">
                    <X size={12} />
                  </button>
                ) : (
                  <kbd className="hidden rounded border border-white/15 px-1.5 py-0.5 text-[0.62rem] text-dim md:inline">esc</kbd>
                )}
              </div>
              {recentOpen && !query && recent.length > 0 && (
                <div className="absolute inset-x-0 top-12 z-50 animate-slideDown overflow-hidden rounded-[10px] border border-white/10 bg-[#181818] shadow-card">
                  <div className="flex items-center justify-between px-3.5 pb-1 pt-2.5">
                    <span className="label">Recent searches</span>
                    <button type="button" onClick={() => { clearRecentSearches(); }} className="text-[0.72rem] font-medium text-muted hover:text-white">Clear</button>
                  </div>
                  {recent.map((r) => (
                    <button
                      key={r}
                      type="button"
                      onClick={() => { setQuery(r); pushRecentSearch(r); setRecentOpen(false); navigate(`/search?q=${encodeURIComponent(r)}`); }}
                      className="flex w-full items-center gap-2.5 px-3.5 py-2 text-left text-[0.86rem] text-copy hover:bg-white/[0.06]"
                    >
                      <History size={14} className="text-dim" />
                      <span className="truncate">{r}</span>
                    </button>
                  ))}
                  <div className="h-1.5" />
                </div>
              )}
            </div>
          )}
        </div>

        <div className="hidden items-center gap-4 md:flex">
          <a
            href={GITHUB_URL}
            target="_blank"
            rel="noreferrer"
            className="group inline-flex h-8 items-center gap-1.5 whitespace-nowrap rounded-[6px] border border-white/10 bg-white/[0.04] px-3.5 text-[0.82rem] font-medium text-copy transition-all duration-200 ease-out hover:-translate-y-0.5 hover:scale-[1.04] hover:border-accent-deep hover:bg-accent-deep hover:text-white hover:shadow-[0_8px_20px_rgba(158,8,16,0.45)] active:translate-y-0 active:scale-[0.98]"
          >
            <Download size={14} className="transition-transform duration-200 group-hover:translate-y-[1px]" /> Install app
          </a>
          <TopLink to="/addons" label="Add-ons" active={location.pathname === '/addons'} />
          <TopLink to="/settings" label="Settings" active={location.pathname === '/settings'} />
          <Link to="/settings" aria-label="Profile" className="flex h-8 w-8 items-center justify-center rounded-[6px] bg-accent font-display text-[0.85rem] text-white transition hover:bg-accent-hover">
            L
          </Link>
        </div>

        <button type="button" onClick={() => setMobileOpen((v) => !v)} aria-label="Menu" className="ml-1 flex h-9 w-9 items-center justify-center rounded-md text-white hover:bg-white/10 lg:hidden">
          {mobileOpen ? <X size={20} /> : <Menu size={20} />}
        </button>
      </div>

      {mobileOpen && (
        <div className="border-t border-white/[0.07] bg-ink/98 px-4 pb-4 pt-3 lg:hidden">
          <div className="mb-3 flex items-center gap-2 sm:hidden">
            <div className="flex h-9 flex-1 items-center gap-2 rounded-full border border-white/15 bg-[#1d1d1d] px-3">
              <Search size={15} className="text-muted" />
              <input
                value={query}
                onChange={(e) => handleChange(e.target.value)}
                onKeyDown={(e) => { if (e.key === 'Enter') { submit(); setMobileOpen(false); } }}
                placeholder="Search titles…"
                className="min-w-0 flex-1 bg-transparent text-sm text-white focus:outline-none"
              />
            </div>
            <button type="button" onClick={() => { submit(); setMobileOpen(false); }} className="btn-red px-3 py-1.5">Go</button>
          </div>
          <div className="grid grid-cols-2 gap-1.5">
            {[...LINKS, { to: '/addons', label: 'Add-ons' }, { to: '/settings', label: 'Settings' }].map((l) => {
              const active = l.to === '/' ? location.pathname === '/' : location.pathname.startsWith(l.to);
              return (
                <Link key={l.label} to={l.to} className={clsx('rounded-md px-3 py-2 text-[0.92rem]', active ? 'bg-white/10 text-white' : 'text-muted hover:bg-white/[0.06] hover:text-white')}>
                  {l.label}
                </Link>
              );
            })}
          </div>
          <a
            href={GITHUB_URL}
            target="_blank"
            rel="noreferrer"
            className="group mt-2 flex items-center justify-center gap-2 rounded-[6px] border border-white/10 bg-white/[0.05] px-3 py-2.5 text-[0.9rem] font-medium text-copy transition-all duration-200 hover:border-accent-deep hover:bg-accent-deep hover:text-white active:scale-[0.99]"
          >
            <Download size={15} className="transition-transform duration-200 group-hover:translate-y-[1px]" /> Install app · GitHub
          </a>
        </div>
      )}
    </header>
  );
}

function TopLink({ to, label, active }: { to: string; label: string; active: boolean }) {
  return (
    <Link to={to} className={clsx('relative pb-1 text-[0.9rem] transition-colors', active ? 'font-medium text-white' : 'text-muted hover:text-white')}>
      {label}
      {active && <span className="absolute inset-x-0 -bottom-[3px] h-[2px] rounded bg-accent" />}
    </Link>
  );
}
