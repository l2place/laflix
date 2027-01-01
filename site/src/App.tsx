import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  ArchiveRestore,
  ArrowRight,
  Captions,
  Check,
  CheckCircle2,
  ChevronDown,
  CircleDot,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  Eye,
  Film,
  Gauge,
  GitFork,
  Github,
  HardDrive,
  Heart,
  Layers,
  LayoutGrid,
  Magnet,
  Menu,
  MonitorPlay,
  Package,
  Play,
  Puzzle,
  ShieldCheck,
  Sparkles,
  Star,
  Terminal,
  X,
  Zap,
} from 'lucide-react';
import clsx from 'clsx';

const REPO_URL = 'https://github.com/l2place/laflix';
const RELEASES_URL = `${REPO_URL}/releases`;
const RELEASE_URL = `${REPO_URL}/releases/tag/v0.10.0`;
const DOWNLOAD_URL = `${REPO_URL}/releases/download/v0.10.0/laflix-0.10.0-windows-x64.zip`;
const ISSUES_URL = `${REPO_URL}/issues`;
const CHANGELOG_URL = `${REPO_URL}/blob/main/CHANGELOG.md`;

/**
 * Support / donation destinations. Fill in whichever accounts you open — empty
 * entries are hidden automatically, so the section never shows a dead button.
 *   githubSponsors: enroll at https://github.com/sponsors (payouts via Stripe)
 *   kofi / bmc:     paste your page URL (https://ko-fi.com/yourname)
 *   crypto:         paste an address, e.g. "USDT · TRC20 — TXyz..."
 */
const SUPPORT = {
  githubSponsors: 'https://github.com/sponsors/l2place',
  kofi: '',
  bmc: '',
  crypto: '',
};

const LINKS = [
  { id: 'features', label: 'Features' },
  { id: 'screenshots', label: 'Screenshots' },
  { id: 'install', label: 'Install' },
  { id: 'about', label: 'About' },
  { id: 'support', label: 'Support' },
  { id: 'github', label: 'GitHub' },
];

const FEATURES = [
  {
    icon: Cpu,
    title: 'Native Rust core',
    body: 'eframe / egui with wgpu rendering, compiled to one executable. No webview, no Electron, no browser runtime under the hood.',
  },
  {
    icon: Puzzle,
    title: 'Stremio-compatible add-ons',
    body: 'Install catalogs, metadata, streams and subtitles by manifest URL or from the community browser. LAFLIX only reads their JSON — add-on code never runs.',
  },
  {
    icon: Magnet,
    title: 'Torrent streaming built in',
    body: 'Info-hash sources play progressively through the bundled librqbit engine — DHT and trackers, sequential pieces, uploads disabled.',
  },
  {
    icon: MonitorPlay,
    title: 'Cinematic in-window player',
    body: 'FFmpeg decodes video and audio inside the app with cpal output. Auto-hiding controls, seek preview, resume and a live stats mini-window.',
  },
  {
    icon: Captions,
    title: 'Subtitles that line up',
    body: 'SRT and WebVTT from subtitle add-ons with ±0.5s sync controls and automatic silencedetect alignment for tracks that drift.',
  },
  {
    icon: Gauge,
    title: 'Speed from 0.25× to 100×',
    body: 'Pitch-preserved audio through atempo and video through setpts. Watch at 1× on the couch or 2× through the backlog.',
  },
  {
    icon: HardDrive,
    title: 'Local-first library',
    body: 'SQLite plus config.json and library.json in your user profile. My List, favorites, history and resume points never leave your machine.',
  },
  {
    icon: LayoutGrid,
    title: 'Categories & Discover',
    body: 'Every catalog, genre and year from your enabled add-ons — type pills, filters, sorting, pagination and instant top-bar search.',
  },
  {
    icon: ArchiveRestore,
    title: 'Backup & restore',
    body: 'Export add-ons, settings, lists, watched titles and progress as one JSON file. Import on another machine and carry on where you left off.',
  },
];

const SHOTS = [
  {
    id: 'home',
    label: 'Home',
    title: 'A billboard that feels like the couch',
    path: '/screenshots/home.png',
    body: 'Rotating featured hero, Continue Watching with resume bars and catalog rows from every enabled add-on.',
  },
  {
    id: 'player',
    label: 'Player',
    title: 'Playback with the numbers on screen',
    path: '/screenshots/player.png',
    body: 'Embedded FFmpeg video, auto-hiding controls, subtitles, speed presets and a stats mini-window for stream, speed and position.',
  },
  {
    id: 'settings',
    label: 'Settings',
    title: 'Everything local, nothing hidden',
    path: '/screenshots/settings.png',
    body: 'Storage paths, playback, appearance, clear history and a full JSON backup — all managed in one place.',
  },
];

const PIPELINE = [
  { icon: Puzzle, step: '01', title: 'Add-ons', body: 'Catalogs, metadata, streams and subtitles arrive as plain Stremio JSON from the add-ons you install.' },
  { icon: Layers, step: '02', title: 'Sources', body: 'Direct HTTP / HLS links or Torrentio-style info-hashes resolved across every enabled add-on.' },
  { icon: MonitorPlay, step: '03', title: 'Playback', body: 'librqbit streams torrents sequentially; FFmpeg decodes video and audio inside the app window.' },
  { icon: Sparkles, step: '04', title: 'Your screen', body: 'wgpu presents frames, cpal sends sound, and your progress is saved locally every few seconds.' },
];

const CODE_BUILD = `git clone https://github.com/l2place/laflix.git
cd laflix
cargo build --release -p laflix-app
# Windows: target/release/laflix.exe`;

const CODE_SHELL = `cargo run -p laflix-app`;

const CODE_WINDOWS = 'powershell -NoProfile -ExecutionPolicy Bypass -File scripts\\install-windows.ps1';

interface RepoStats {
  stars: number;
  forks: number;
  issues: number;
}

function useRepoStats(): RepoStats | null {
  const [stats, setStats] = useState<RepoStats | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetch('https://api.github.com/repos/l2place/laflix', { headers: { Accept: 'application/vnd.github+json' } })
      .then((r) => (r.ok ? r.json() : null))
      .then((d) => {
        if (cancelled || !d) return;
        setStats({ stars: d.stargazers_count ?? 0, forks: d.forks_count ?? 0, issues: d.open_issues_count ?? 0 });
      })
      .catch(() => undefined);
    return () => { cancelled = true; };
  }, []);
  return stats;
}

function useActiveSection(): string {
  const [active, setActive] = useState('home');
  useEffect(() => {
    const ids = ['home', ...LINKS.map((l) => l.id)];
    const onScroll = () => {
      const mid = window.innerHeight * 0.38;
      let current = 'home';
      for (const id of ids) {
        const el = document.getElementById(id);
        if (el && el.getBoundingClientRect().top <= mid) current = id;
      }
      setActive(current);
    };
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);
  return active;
}

function Logo({ size = 32 }: { size?: number }) {
  return (
    <a href="#home" className="flex shrink-0 items-center gap-2.5" aria-label="LAFLIX home">
      <svg width={size} height={size} viewBox="0 0 250 250" aria-hidden="true">
        <rect width="250" height="250" rx="55" fill="#E50914" />
        <path d="M177.5 0 250 72.5H177.5Z" fill="#9E0810" />
        <path d="M177.5 0 250 72.5" fill="none" stroke="#7D060C" strokeWidth="2.2" />
        <path d="M52.5 57.5H132.5V137.5H195V195H52.5Z" fill="#FFFFFF" />
      </svg>
      <span className="font-display text-[1.45rem] leading-none tracking-[0.01em] text-white">LAFLIX</span>
    </a>
  );
}

function Reveal({ children, className, delay = 0 }: { children: ReactNode; className?: string; delay?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver((entries) => {
      if (entries[0]?.isIntersecting) { setVisible(true); io.disconnect(); }
    }, { threshold: 0.05, rootMargin: '0px 0px -20px 0px' });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return (
    <div ref={ref} className={clsx('reveal', visible && 'is-visible', className)} style={{ transitionDelay: `${delay}ms` }}>
      {children}
    </div>
  );
}

function GitHubIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.55 0-.27-.01-1.17-.02-2.12-3.2.7-3.88-1.36-3.88-1.36-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.23-1.28-5.23-5.68 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.41-2.69 5.38-5.25 5.67.41.36.78 1.06.78 2.14 0 1.54-.01 2.79-.01 3.17 0 .3.2.67.8.55A11.5 11.5 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
    </svg>
  );
}

function Nav() {
  const [scrolled, setScrolled] = useState(false);
  const [open, setOpen] = useState(false);
  const active = useActiveSection();

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 24);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);

  return (
    <header className={clsx('fixed inset-x-0 top-0 z-50 transition-all duration-300', scrolled || open ? 'border-b border-white/[0.07] bg-ink/92 backdrop-blur-xl' : 'bg-gradient-to-b from-black/70 to-transparent')}>
      <div className="wrap flex h-[70px] items-center justify-between gap-4">
        <Logo />
        <nav className="hidden items-center gap-5 lg:gap-6 md:flex">
          {LINKS.map((l) => (
            <a key={l.id} href={`#${l.id}`} className={clsx('nav-link', active === l.id && 'is-active')}>{l.label}</a>
          ))}
        </nav>
        <div className="hidden items-center gap-3 md:flex">
          <a href={REPO_URL} target="_blank" rel="noreferrer" aria-label="LAFLIX on GitHub" className="flex h-9 w-9 items-center justify-center rounded-full text-muted transition-all duration-200 hover:scale-110 hover:bg-white/10 hover:text-white">
            <Github size={19} />
          </a>
          <a href="#install" className="group inline-flex h-9 items-center gap-2 whitespace-nowrap rounded-[7px] border border-white/10 bg-white/[0.04] px-4 text-[0.85rem] font-semibold text-copy transition-all duration-200 hover:-translate-y-0.5 hover:scale-[1.04] hover:border-accent-deep hover:bg-accent-deep hover:text-white hover:shadow-[0_8px_22px_rgba(158,8,16,0.5)] active:translate-y-0 active:scale-[0.97]">
            <Download size={15} className="transition-transform duration-200 group-hover:translate-y-[1px]" /> Install app
          </a>
        </div>
        <button type="button" aria-label="Menu" onClick={() => setOpen((v) => !v)} className="flex h-10 w-10 items-center justify-center rounded-lg text-white transition hover:bg-white/10 md:hidden">
          {open ? <X size={22} /> : <Menu size={22} />}
        </button>
      </div>
      {open && (
        <div className="border-t border-white/[0.07] bg-ink/98 px-5 pb-5 pt-3 animate-slideDown md:hidden">
          <div className="flex flex-col">
            {LINKS.map((l) => (
              <a key={l.id} href={`#${l.id}`} onClick={() => setOpen(false)} className="rounded-md px-3 py-2.5 text-[0.95rem] text-copy transition hover:bg-white/[0.06] hover:text-white">
                {l.label}
              </a>
            ))}
            <a href={REPO_URL} target="_blank" rel="noreferrer" className="mt-1 flex items-center gap-2 rounded-md px-3 py-2.5 text-[0.95rem] text-copy hover:bg-white/[0.06]">
              <Github size={17} /> GitHub repository
            </a>
            <a href="#install" onClick={() => setOpen(false)} className="mt-2 flex items-center justify-center gap-2 rounded-[7px] border border-white/10 bg-white/[0.05] px-4 py-3 text-[0.95rem] font-semibold text-white transition hover:border-accent-deep hover:bg-accent-deep">
              <Download size={16} /> Install app
            </a>
          </div>
        </div>
      )}
    </header>
  );
}

function useInstallCount(): number | null {
  const [installs, setInstalls] = useState<number | null>(null);
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const res = await fetch('https://api.github.com/repos/l2place/laflix/releases?per_page=100', { cache: 'no-store' });
        if (!res.ok) throw new Error('rate limited');
        const releases = await res.json();
        const total = Array.isArray(releases)
          ? releases.reduce((sum: number, r: { assets?: Array<{ download_count?: number }> }) => sum + (Array.isArray(r.assets) ? r.assets.reduce((n: number, a: { download_count?: number }) => n + (Number(a.download_count) || 0), 0) : 0), 0)
          : NaN;
        if (!Number.isFinite(total)) throw new Error('bad payload');
        if (!cancelled) setInstalls(total);
      } catch {
        try {
          const res = await fetch('https://img.shields.io/github/downloads/l2place/laflix/total.json', { cache: 'no-store' });
          const d = await res.json();
          const n = Number(String(d?.value ?? '').replace(/[^0-9]/g, ''));
          if (!cancelled && Number.isFinite(n)) setInstalls(n);
        } catch { /* leave placeholder */ }
      }
    })();
    return () => { cancelled = true; };
  }, []);
  return installs;
}

function InstallPill({ value }: { value: number | null }) {
  return (
    <span
      title="Total downloads of LAFLIX release assets on GitHub."
      className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.04] px-3.5 py-2 text-[0.8rem] text-muted transition-colors duration-200 hover:border-white/20 hover:bg-white/[0.07]"
    >
      <Download size={14} className="text-[#ff6b73]" />
      <span className="font-semibold tabular-nums text-white">{value === null ? '···' : value.toLocaleString('en-US')}</span>
      {value === 1 ? 'install' : 'installs'}
    </span>
  );
}

function Hero() {
  const installs = useInstallCount();
  return (
    <section id="home" className="relative overflow-hidden pb-16 pt-[118px] sm:pt-[140px] lg:pb-24">
      <div className="pointer-events-none absolute inset-0 -z-10">
        <div className="absolute inset-0 grain opacity-60" />
        <div className="absolute -left-40 -top-48 h-[620px] w-[620px] animate-glow rounded-full bg-[radial-gradient(circle,rgba(229,9,20,0.34),transparent_65%)] blur-2xl" />
        <div className="absolute -right-52 top-10 h-[560px] w-[560px] animate-glow rounded-full bg-[radial-gradient(circle,rgba(158,8,16,0.32),transparent_65%)] blur-2xl [animation-delay:2s]" />
        <div className="absolute inset-x-0 bottom-0 h-64 bg-gradient-to-t from-ink to-transparent" />
      </div>

      <div className="wrap grid items-center gap-12 lg:grid-cols-[1.02fr_1fr] lg:gap-10">
        <div className="animate-fadeUp">
          <div className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.04] px-3 py-1.5 text-[0.76rem] font-medium text-copy">
            <span className="relative flex h-2 w-2">
              <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-accent opacity-70" />
              <span className="relative inline-flex h-2 w-2 rounded-full bg-accent" />
            </span>
            Open source · Version 0.10.0 · Native Rust
          </div>
          <h1 className="mt-5 font-display text-[2.55rem] leading-[1.04] text-white sm:text-[3.5rem] lg:text-[4.15rem]">
            Unlimited films, series and more.
            <span className="mt-1 block bg-gradient-to-r from-[#ff4d57] via-[#e50914] to-[#ff8a8a] bg-clip-text text-transparent">From your sources.</span>
          </h1>
          <p className="mt-5 max-w-[560px] text-[1rem] leading-relaxed text-muted">
            LAFLIX is a local-first streaming shell for your desktop. Install Stremio-compatible add-ons, stream torrents
            with the built-in engine and watch in a native FFmpeg player — built in Rust, with no accounts and no telemetry.
          </p>
          <div className="mt-8 flex flex-wrap items-center gap-3">
            <a href="#install" className="fab-white">
              <Download size={18} /> Install LAFLIX
            </a>
            <a href={REPO_URL} target="_blank" rel="noreferrer" className="fab-ghost">
              <Github size={18} /> View on GitHub
            </a>
          </div>
          <div className="mt-7 flex flex-wrap items-center gap-x-5 gap-y-2 text-[0.82rem] text-dim">
            {['Windows · macOS · Linux', 'MIT License', 'No accounts', 'No telemetry'].map((t) => (
              <span key={t} className="inline-flex items-center gap-1.5"><Check size={14} className="text-accent" /> {t}</span>
            ))}
          </div>
          <div className="mt-6 flex flex-wrap items-center gap-2.5">
            <InstallPill value={installs} />
            <span className="ml-1 hidden items-center gap-1.5 text-[0.72rem] text-dim sm:inline-flex">
              <span className="h-1.5 w-1.5 rounded-full bg-accent" /> live from GitHub
            </span>
          </div>
        </div>

        <div className="relative animate-fadeUp [animation-delay:140ms]">
          <div className="absolute -inset-6 -z-10 rounded-[32px] bg-[radial-gradient(circle_at_50%_35%,rgba(229,9,20,0.28),transparent_68%)] blur-2xl" />
          <div className="group relative overflow-hidden rounded-[14px] border border-white/10 bg-[#1a1a1a] shadow-shot transition-transform duration-500 hover:-translate-y-1 hover:scale-[1.012]">
            <div className="flex h-8 items-center gap-2 border-b border-white/[0.07] bg-[#151515] px-3.5">
              <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f57]/80" />
              <span className="h-2.5 w-2.5 rounded-full bg-[#febc2e]/80" />
              <span className="h-2.5 w-2.5 rounded-full bg-[#28c840]/80" />
              <span className="ml-2 text-[0.68rem] font-medium tracking-[0.12em] text-dim">LAFLIX · NATIVE</span>
            </div>
            <img src="/screenshots/home.png" alt="LAFLIX home screen with featured billboard and catalog rows" className="block w-full" loading="eager" decoding="async" />
          </div>
          <div className="absolute -left-3 top-16 hidden animate-float items-center gap-2 rounded-[10px] border border-white/10 bg-[#191919]/95 px-3 py-2 text-[0.76rem] font-medium text-white shadow-card backdrop-blur sm:flex [animation-delay:1s]">
            <Cpu size={15} className="text-[#ff6b73]" /> Pure Rust · wgpu
          </div>
          <div className="absolute -right-3 bottom-14 hidden animate-float items-center gap-2 rounded-[10px] border border-white/10 bg-[#191919]/95 px-3 py-2 text-[0.76rem] font-medium text-white shadow-card backdrop-blur sm:flex">
            <Magnet size={15} className="text-[#ff6b73]" /> Torrent + FFmpeg
          </div>
          <div className="absolute -bottom-4 left-10 hidden animate-float items-center gap-2 rounded-[10px] border border-white/10 bg-[#191919]/95 px-3 py-2 text-[0.76rem] font-medium text-white shadow-card backdrop-blur md:flex [animation-delay:2s]">
            <HardDrive size={15} className="text-[#ff6b73]" /> 100% local library
          </div>
        </div>
      </div>
    </section>
  );
}

function Stats() {
  const items = [
    { value: '0', label: 'accounts or telemetry' },
    { value: '100%', label: 'local SQLite library' },
    { value: '100×', label: 'max playback speed' },
    { value: 'MIT', label: 'open-source license' },
  ];
  return (
    <section className="border-y border-white/[0.07] bg-[#101010]/80">
      <div className="wrap grid grid-cols-2 gap-y-6 py-8 md:grid-cols-4">
        {items.map((it) => (
          <div key={it.label} className="text-center md:border-l md:border-white/[0.07] md:first:border-l-0">
            <p className="font-display text-[1.9rem] leading-none text-white">{it.value}</p>
            <p className="mt-2 text-[0.78rem] uppercase tracking-[0.16em] text-dim">{it.label}</p>
          </div>
        ))}
      </div>
    </section>
  );
}

function SectionHead({ eyebrow, title, sub, center }: { eyebrow: string; title: ReactNode; sub?: string; center?: boolean }) {
  return (
    <Reveal className={clsx('max-w-[720px]', center && 'mx-auto text-center')}>
      <p className={clsx('eyebrow', center && 'justify-center')}>{eyebrow}</p>
      <h2 className="mt-3 font-display text-[1.95rem] leading-[1.1] text-white sm:text-[2.55rem]">{title}</h2>
      {sub && <p className={clsx('mt-4 text-[0.96rem] leading-relaxed text-muted', center && 'mx-auto max-w-[620px]')}>{sub}</p>}
    </Reveal>
  );
}

function Features() {
  return (
    <section id="features" className="py-20 sm:py-24">
      <div className="wrap">
        <SectionHead
          eyebrow="Built like a native app"
          title={<>Everything a streaming shell should be.</>}
          sub="No webview, no bundled content, no accounts. LAFLIX connects the add-ons you trust to a fast native player and a library that stays on your machine."
        />
        <div className="mt-10 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {FEATURES.map((f, i) => (
            <Reveal key={f.title} delay={(i % 3) * 70}>
              <div className="card card-lift group h-full p-5 sm:p-6">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-accent/20 bg-accent/10 text-[#ff6b73] transition-all duration-300 group-hover:scale-110 group-hover:border-accent/40 group-hover:bg-accent group-hover:text-white">
                  <f.icon size={20} />
                </span>
                <h3 className="mt-4 text-[1.05rem] font-semibold text-white">{f.title}</h3>
                <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">{f.body}</p>
              </div>
            </Reveal>
          ))}
        </div>
      </div>
    </section>
  );
}

function Pipeline() {
  return (
    <section className="pb-6 pt-2 sm:pb-10">
      <div className="wrap">
        <div className="card relative overflow-hidden p-6 sm:p-8">
          <div className="pointer-events-none absolute -right-24 -top-24 h-64 w-64 rounded-full bg-[radial-gradient(circle,rgba(229,9,20,0.22),transparent_65%)] blur-2xl" />
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <p className="eyebrow">Under the hood</p>
              <h2 className="mt-2 font-display text-[1.55rem] leading-tight text-white sm:text-[1.9rem]">From add-on JSON to your screen.</h2>
            </div>
            <span className="inline-flex items-center gap-2 rounded-full border border-white/10 px-3 py-1 text-[0.74rem] text-dim"><Zap size={13} className="text-accent" /> One native binary</span>
          </div>
          <div className="mt-7 grid gap-4 md:grid-cols-4">
            {PIPELINE.map((s, i) => (
              <div key={s.step} className="relative">
                <div className="flex items-center gap-3">
                  <span className="flex h-9 w-9 items-center justify-center rounded-[9px] bg-white/[0.06] text-[#ff6b73]"><s.icon size={17} /></span>
                  <span className="font-display text-[0.9rem] text-accent">{s.step}</span>
                </div>
                <h3 className="mt-3 text-[0.98rem] font-semibold text-white">{s.title}</h3>
                <p className="mt-1.5 text-[0.84rem] leading-relaxed text-muted">{s.body}</p>
                {i < PIPELINE.length - 1 && (
                  <ArrowRight size={16} className="absolute -right-3 top-2 hidden text-white/20 md:block" />
                )}
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}

function Screenshots() {
  const [index, setIndex] = useState(0);
  const shot = SHOTS[index];
  return (
    <section id="screenshots" className="py-20 sm:py-24">
      <div className="wrap">
        <SectionHead
          eyebrow="Inside the app"
          title={<>Dark, dense and built for the couch.</>}
          sub="Netflix-inspired palette and typography, drawn natively. Pick a view — every screen is the real app."
        />
        <div className="mt-10 grid gap-5 lg:grid-cols-[1.6fr_1fr] lg:items-start">
          <Reveal className="min-w-0">
            <div className="group relative overflow-hidden rounded-[14px] border border-white/10 bg-[#1a1a1a] shadow-shot">
              <div className="flex h-8 items-center justify-between border-b border-white/[0.07] bg-[#151515] px-3.5">
                <div className="flex items-center gap-2">
                  <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f57]/80" />
                  <span className="h-2.5 w-2.5 rounded-full bg-[#febc2e]/80" />
                  <span className="h-2.5 w-2.5 rounded-full bg-[#28c840]/80" />
                </div>
                <span className="text-[0.68rem] font-medium tracking-[0.14em] text-dim">LAFLIX · {shot.label.toUpperCase()}</span>
              </div>
              <img key={shot.id} src={shot.path} alt={`LAFLIX ${shot.label} screen`} className="block w-full animate-fadeUp" loading="lazy" decoding="async" />
            </div>
            <div className="mt-3 flex items-center justify-between gap-3 text-[0.78rem] text-dim">
              <span className="inline-flex items-center gap-1.5"><Film size={13} className="text-accent" /> LAFLIX 0.10.0 · native build</span>
              <span>{index + 1} / {SHOTS.length}</span>
            </div>
          </Reveal>

          <div className="flex flex-col gap-3">
            {SHOTS.map((s, i) => {
              const active = i === index;
              return (
                <Reveal key={s.id} delay={i * 80}>
                  <button
                    type="button"
                    onClick={() => setIndex(i)}
                    className={clsx(
                      'group w-full rounded-[12px] border p-4 text-left transition-all duration-200 sm:p-5',
                      active
                        ? 'border-accent/50 bg-[#1d1414] shadow-[0_10px_34px_rgba(229,9,20,0.16)]'
                        : 'border-white/[0.08] bg-surface hover:-translate-y-0.5 hover:border-white/20 hover:bg-[#1c1c1c]',
                    )}
                  >
                    <div className="flex items-center justify-between gap-3">
                      <span className={clsx('font-display text-[1.02rem]', active ? 'text-white' : 'text-copy')}>{s.label}</span>
                      <span className={clsx('flex h-7 w-7 items-center justify-center rounded-full border text-[0.7rem] font-semibold', active ? 'border-accent bg-accent text-white' : 'border-white/15 text-dim group-hover:border-white/30 group-hover:text-white')}>
                        {String(i + 1).padStart(2, '0')}
                      </span>
                    </div>
                    <p className={clsx('mt-1.5 text-[0.88rem] font-medium', active ? 'text-white' : 'text-copy')}>{s.title}</p>
                    <p className="mt-1.5 text-[0.82rem] leading-relaxed text-muted">{s.body}</p>
                  </button>
                </Reveal>
              );
            })}
            <Reveal delay={260}>
              <div className="flex items-center gap-3 rounded-[12px] border border-white/[0.08] bg-[#111] px-4 py-3 text-[0.8rem] text-muted">
                <Play size={14} className="shrink-0 text-accent" fill="currentColor" />
                Screenshots from the Windows build. Same UI on every desktop.
              </div>
            </Reveal>
          </div>
        </div>
      </div>
    </section>
  );
}

function CopyBlock({ code, language, label }: { code: string; language: string; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch { /* clipboard blocked */ }
  };
  return (
    <div className="relative overflow-hidden rounded-[10px] border border-white/10 bg-[#101010]">
      <div className="flex items-center justify-between border-b border-white/[0.07] px-4 py-2">
        <span className="text-[0.7rem] font-semibold uppercase tracking-[0.16em] text-dim">{label}</span>
        <button type="button" onClick={copy} className="inline-flex items-center gap-1.5 rounded-[5px] px-2 py-1 text-[0.74rem] font-medium text-muted transition hover:bg-white/10 hover:text-white" aria-label={`Copy ${label}`}>
          {copied ? <Check size={13} className="text-green" /> : <Copy size={13} />} {copied ? 'Copied' : 'Copy'}
        </button>
      </div>
      <pre className="overflow-x-auto whitespace-pre-wrap break-words p-4 font-mono text-[0.79rem] leading-relaxed text-[#d8d8d8]"><code className={`language-${language}`}>{code}</code></pre>
    </div>
  );
}

function Install() {
  return (
    <section id="install" className="relative py-20 sm:py-24">
      <div className="pointer-events-none absolute inset-x-0 top-1/3 -z-10 h-[420px] bg-[radial-gradient(ellipse_at_center,rgba(158,8,16,0.14),transparent_65%)]" />
      <div className="wrap">
        <SectionHead
          eyebrow="Install"
          title={<>Pick a lane. You're watching in minutes.</>}
          sub="LAFLIX is a desktop app, not a website. Download the 0.10.0 native Windows build, or compile it straight from source."
        />

        <div className="mt-10 grid gap-5 lg:grid-cols-3">
          {/* Download */}
          <Reveal>
            <div className="card card-lift relative flex h-full flex-col overflow-hidden p-6">
              <div className="pointer-events-none absolute -right-16 -top-16 h-48 w-48 rounded-full bg-[radial-gradient(circle,rgba(229,9,20,0.28),transparent_65%)] blur-2xl" />
              <div className="flex items-center justify-between gap-3">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-accent/25 bg-accent/15 text-[#ff6b73]"><Download size={20} /></span>
                <span className="rounded-full border border-accent/40 bg-accent/10 px-2.5 py-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-[#ff8a8f]">Easiest</span>
              </div>
              <h3 className="mt-4 text-[1.2rem] font-semibold text-white">Download LAFLIX 0.10.0</h3>
              <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">
                Pure Rust native Windows x64 build. Download the zip, extract it and run the install script — or grab
                <span className="text-copy"> laflix.exe</span> directly. Includes anime catalogs, torrent streaming and subtitles.
              </p>
              <div className="mt-4 flex flex-wrap gap-1.5">
                {['laflix-0.10.0-windows-x64.zip', 'laflix.exe', 'install-windows.ps1', 'SHA256SUMS.txt'].map((t) => (
                  <span key={t} className="rounded-[5px] bg-white/[0.07] px-2 py-1 text-[0.72rem] text-copy">{t}</span>
                ))}
              </div>
              <p className="mt-2 text-[0.76rem] text-dim">Windows x64 · 8.5 MB zip · SHA-256 checksums included</p>
              <div className="mt-auto flex flex-wrap gap-2 pt-6">
                <a href={DOWNLOAD_URL} target="_blank" rel="noreferrer" className="fab-white h-11 px-5 text-[0.88rem]">
                  <Download size={16} /> Download for Windows
                </a>
                <a href={RELEASE_URL} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-4 text-[0.88rem]">
                  Release notes
                </a>
              </div>
            </div>
          </Reveal>

          {/* Build from source */}
          <Reveal delay={90}>
            <div className="card card-lift flex h-full flex-col p-6">
              <div className="flex items-center justify-between gap-3">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-white/10 bg-white/[0.06] text-white"><Terminal size={20} /></span>
                <span className="rounded-full border border-white/10 px-2.5 py-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-dim">0.10.0 native</span>
              </div>
              <h3 className="mt-4 text-[1.2rem] font-semibold text-white">Build from source</h3>
              <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">
                Needs Rust stable and FFmpeg + FFprobe on your PATH. One command produces the standalone executable.
              </p>
              <div className="mt-4">
                <CopyBlock language="bash" label="Terminal" code={CODE_BUILD} />
              </div>
              <p className="mt-3 text-[0.78rem] text-dim">
                FFmpeg not installed? <code className="rounded bg-white/[0.07] px-1.5 py-0.5 font-mono text-[0.74rem] text-copy">winget install Gyan.FFmpeg</code>
              </p>
            </div>
          </Reveal>

          {/* Windows registration */}
          <Reveal delay={180}>
            <div className="card card-lift flex h-full flex-col p-6">
              <div className="flex items-center justify-between gap-3">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-white/10 bg-white/[0.06] text-white"><Package size={20} /></span>
                <span className="rounded-full border border-white/10 px-2.5 py-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-dim">Windows</span>
              </div>
              <h3 className="mt-4 text-[1.2rem] font-semibold text-white">Register as a Windows app</h3>
              <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">
                Give LAFLIX a Start Menu entry, Windows Search result, <code className="rounded bg-white/[0.07] px-1.5 py-0.5 font-mono text-[0.76rem] text-copy">Win+R laflix</code> and a proper uninstall entry. Run it from the extracted release folder (or the repo root when building from source).
              </p>
              <div className="mt-4">
                <CopyBlock language="powershell" label="PowerShell" code={CODE_WINDOWS} />
              </div>
              <p className="mt-3 text-[0.78rem] text-dim">Uninstall from Settings → Apps → Installed apps, or run <code className="font-mono text-[0.74rem] text-muted">scripts\uninstall-windows.ps1</code>. Your data in <code className="font-mono text-[0.74rem] text-muted">%APPDATA%\LAFLIX</code> is kept.</p>
            </div>
          </Reveal>
        </div>

        {/* First run */}
        <Reveal className="mt-6">
          <div className="card p-6 sm:p-7">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <p className="eyebrow">First run</p>
                <h3 className="mt-2 font-display text-[1.45rem] leading-tight text-white sm:text-[1.7rem]">From install to playback in three steps.</h3>
              </div>
              <span className="inline-flex items-center gap-2 text-[0.8rem] text-dim"><ShieldCheck size={15} className="text-green" /> No bundled content · bring your own add-ons</span>
            </div>
            <div className="mt-6 grid gap-4 md:grid-cols-3">
              {[
                { n: '1', title: 'Install add-ons', body: 'Onboarding offers Cinemeta in one click. Add catalogs, metadata, streams and subtitles from the Add-ons browser or paste any manifest URL.' },
                { n: '2', title: 'Pick a title', body: 'Browse Home, Discover or Categories, open Details and let LAFLIX query every enabled add-on for sources in the background.' },
                { n: '3', title: 'Press Play', body: 'Direct and torrent sources open in the native player. Resume points save every five seconds; subtitles live behind the CC menu.' },
              ].map((s) => (
                <div key={s.n} className="rounded-[11px] border border-white/[0.07] bg-[#141414] p-4">
                  <span className="flex h-8 w-8 items-center justify-center rounded-full bg-accent font-display text-[0.82rem] text-white">{s.n}</span>
                  <h4 className="mt-3 text-[0.96rem] font-semibold text-white">{s.title}</h4>
                  <p className="mt-1.5 text-[0.84rem] leading-relaxed text-muted">{s.body}</p>
                </div>
              ))}
            </div>
            <p className="mt-5 text-[0.78rem] text-dim">
              LAFLIX ships with no movies, series, channels, links or credentials. Add-ons and sources you use are your responsibility to provide and entitled to use.
            </p>
          </div>
        </Reveal>
      </div>
    </section>
  );
}

function About() {
  const facts = [
    'Version 0.10.0 — native Rust rewrite (eframe / egui + wgpu)',
    'Stremio-compatible add-ons for catalogs, metadata, streams and subtitles',
    'Bundled librqbit torrent engine + FFmpeg player + cpal audio',
    'Local SQLite database, JSON config and library, JSON profile backup',
    'MIT License — free to use, fork and contribute',
  ];
  return (
    <section id="about" className="py-20 sm:py-24">
      <div className="wrap">
        <SectionHead
          eyebrow="About"
          title={<>The app, and the website that talks about it.</>}
          sub="Two separate things under one roof: a native desktop app you install, and this static page that introduces it."
        />
        <div className="mt-10 grid gap-5 lg:grid-cols-2">
          <Reveal>
            <div className="card h-full p-6 sm:p-8">
              <div className="flex items-center gap-3">
                <Logo size={30} />
                <span className="rounded-full border border-white/10 px-2.5 py-1 text-[0.7rem] font-semibold uppercase tracking-[0.14em] text-dim">The app</span>
              </div>
              <h3 className="mt-5 text-[1.25rem] font-semibold text-white">Local-first streaming shell</h3>
              <p className="mt-2 text-[0.9rem] leading-relaxed text-muted">
                LAFLIX is an open-source media shell for people with their own sources. It installs as one native executable,
                reads Stremio-compatible add-ons as plain JSON, streams torrent or direct sources and keeps your library in
                local files. Onboarding starts you with Cinemeta; everything else is opt-in.
              </p>
              <ul className="mt-5 space-y-2.5">
                {facts.map((f) => (
                  <li key={f} className="flex gap-2.5 text-[0.86rem] leading-snug text-copy">
                    <CheckCircle2 size={16} className="mt-0.5 shrink-0 text-green" />
                    <span>{f}</span>
                  </li>
                ))}
              </ul>
              <div className="mt-6 flex flex-wrap gap-2">
                <a href={REPO_URL} target="_blank" rel="noreferrer" className="btn-chip"><Github size={14} /> l2place/laflix</a>
                <a href={`${REPO_URL}/blob/main/README.md`} target="_blank" rel="noreferrer" className="btn-chip"><ExternalLink size={14} /> README</a>
                <a href={CHANGELOG_URL} target="_blank" rel="noreferrer" className="btn-chip"><ExternalLink size={14} /> Changelog</a>
              </div>
            </div>
          </Reveal>

          <Reveal delay={90}>
            <div className="card h-full p-6 sm:p-8">
              <div className="flex items-center gap-3">
                <span className="flex h-8 w-8 items-center justify-center rounded-[7px] bg-white/[0.07] text-[#ff6b73]"><Eye size={17} /></span>
                <span className="rounded-full border border-white/10 px-2.5 py-1 text-[0.7rem] font-semibold uppercase tracking-[0.14em] text-dim">About this website</span>
              </div>
              <h3 className="mt-5 text-[1.25rem] font-semibold text-white">A showcase, not a player</h3>
              <p className="mt-2 text-[0.9rem] leading-relaxed text-muted">
                This site is a static landing page for LAFLIX. It doesn't stream media, run add-ons or store profiles — it
                points you to the app, the releases and the source code. Earlier in its life this space hosted a browser
                player experiment; the desktop app is now the product.
              </p>
              <div className="mt-5 grid grid-cols-2 gap-3">
                {[
                  { k: 'Palette', v: '#141414 · #181818 · #E50914' },
                  { k: 'Type', v: 'Archivo Black · Inter' },
                  { k: 'Stack', v: 'React · Vite · Tailwind' },
                  { k: 'Tracking', v: 'None · no cookies · no analytics' },
                ].map((row) => (
                  <div key={row.k} className="rounded-[10px] border border-white/[0.07] bg-[#141414] p-3.5">
                    <p className="label text-[0.64rem] font-semibold uppercase tracking-[0.16em] text-dim">{row.k}</p>
                    <p className="mt-1.5 text-[0.84rem] font-medium text-copy">{row.v}</p>
                  </div>
                ))}
              </div>
              <p className="mt-5 text-[0.86rem] leading-relaxed text-muted">
                Design cues are lifted from the app itself: the folded-L mark, signal red accent, dark surfaces and condensed
                display headlines. The site carries no accounts, forms or backend — just the route to the app.
              </p>
              <a href={REPO_URL} target="_blank" rel="noreferrer" className="mt-5 inline-flex items-center gap-1.5 text-[0.86rem] font-medium text-white underline-offset-4 transition hover:text-accent hover:underline">
                Read the source on GitHub <ExternalLink size={14} />
              </a>
            </div>
          </Reveal>
        </div>
      </div>
    </section>
  );
}

function Support() {
  const extraWays = [
    SUPPORT.kofi ? { icon: Heart, title: 'Ko-fi', body: 'One-time tip or monthly membership through Ko-fi.', cta: 'Open Ko-fi', href: SUPPORT.kofi } : null,
    SUPPORT.bmc ? { icon: Heart, title: 'Buy Me a Coffee', body: 'Quick one-off tip through Buy Me a Coffee.', cta: 'Buy a coffee', href: SUPPORT.bmc } : null,
    SUPPORT.crypto ? { icon: Zap, title: 'Crypto', body: SUPPORT.crypto, cta: 'Copy address', href: '' } : null,
  ].filter(Boolean) as Array<{ icon: typeof Heart; title: string; body: string; cta: string; href: string }>;

  return (
    <section id="support" className="py-20 sm:py-24">
      <div className="wrap">
        <SectionHead
          eyebrow="Support LAFLIX"
          title={<>Keep the bench lit.</>}
          sub="LAFLIX is free, MIT-licensed and has no bundled content or telemetry. If it earns a spot on your home screen, sponsorship keeps the builds — and the late nights — coming."
        />
        <div className="mt-10 grid gap-5 lg:grid-cols-2">
          <Reveal>
            <div className="card relative flex h-full flex-col overflow-hidden p-6 sm:p-8">
              <div className="pointer-events-none absolute -right-20 -top-20 h-56 w-56 rounded-full bg-[radial-gradient(circle,rgba(229,9,20,0.3),transparent_65%)] blur-2xl" />
              <div className="flex items-center justify-between gap-3">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-accent/30 bg-accent/15 text-[#ff6b73]"><Heart size={20} /></span>
                <span className="rounded-full border border-accent/40 bg-accent/10 px-2.5 py-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-[#ff8a8f]">Recommended</span>
              </div>
              <h3 className="mt-4 text-[1.3rem] font-semibold text-white">GitHub Sponsors</h3>
              <p className="mt-2 max-w-[520px] text-[0.9rem] leading-relaxed text-muted">
                The cleanest way to back an open-source project: one-time or monthly sponsorship straight through GitHub,
                right beside the code it supports.
              </p>
              <ul className="mt-4 space-y-2 text-[0.86rem] text-copy">
                {['One-time or monthly tiers', 'No GitHub platform fee for personal sponsors', 'Receipt and history managed by GitHub'].map((t) => (
                  <li key={t} className="flex items-start gap-2.5"><CheckCircle2 size={16} className="mt-0.5 shrink-0 text-green" /><span>{t}</span></li>
                ))}
              </ul>
              <div className="mt-auto flex flex-wrap items-center gap-2.5 pt-6">
                <a href={SUPPORT.githubSponsors} target="_blank" rel="noreferrer" className="fab-white h-11 px-5 text-[0.88rem]">
                  <Heart size={16} /> Sponsor on GitHub
                </a>
                {extraWays.map((w) => w.href ? (
                  <a key={w.title} href={w.href} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-5 text-[0.88rem]">
                    <w.icon size={16} /> {w.cta}
                  </a>
                ) : null)}
              </div>
              {extraWays.some((w) => !w.href) && (
                <p className="mt-3 text-[0.8rem] text-muted">
                  Crypto: <span className="break-all font-mono text-[0.76rem] text-copy">{extraWays.find((w) => !w.href)?.body}</span>
                </p>
              )}
            </div>
          </Reveal>

          <Reveal delay={90}>
            <div className="card card-lift flex h-full flex-col p-6 sm:p-8">
              <div className="flex items-center justify-between gap-3">
                <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-white/10 bg-white/[0.06] text-white"><Star size={20} /></span>
                <span className="rounded-full border border-white/10 px-2.5 py-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-dim">Free</span>
              </div>
              <h3 className="mt-4 text-[1.3rem] font-semibold text-white">Help without spending a cent</h3>
              <p className="mt-2 text-[0.9rem] leading-relaxed text-muted">
                Sponsorship is optional. LAFLIX stays MIT-licensed and fully functional either way — attention and bug reports count too.
              </p>
              <ul className="mt-4 space-y-2 text-[0.86rem] text-copy">
                {['Star the repo so other people find it', 'Share your setup with a friend', 'Report bugs and request features on GitHub'].map((t) => (
                  <li key={t} className="flex items-start gap-2.5"><Check size={16} className="mt-0.5 shrink-0 text-accent" /><span>{t}</span></li>
                ))}
              </ul>
              <div className="mt-auto flex flex-wrap gap-2.5 pt-6">
                <a href={REPO_URL} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-5 text-[0.88rem]"><Star size={16} /> Star on GitHub</a>
                <a href={ISSUES_URL} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-5 text-[0.88rem]"><CircleDot size={16} /> Report an issue</a>
              </div>
            </div>
          </Reveal>
        </div>
        <Reveal>
          <p className="mt-5 text-center text-[0.78rem] text-dim">No subscriptions required · No locked features · Sponsorship never changes what you can play.</p>
        </Reveal>
      </div>
    </section>
  );
}

function GithubCta() {
  const stats = useRepoStats();
  return (
    <section id="github" className="pb-20 pt-4 sm:pb-24">
      <div className="wrap">
        <Reveal>
          <div className="relative overflow-hidden rounded-[18px] border border-white/10 bg-[#151515] p-6 sm:p-10">
            <div className="pointer-events-none absolute -left-24 -top-24 h-[420px] w-[420px] rounded-full bg-[radial-gradient(circle,rgba(229,9,20,0.35),transparent_65%)] blur-2xl" />
            <div className="pointer-events-none absolute -bottom-32 right-0 h-[340px] w-[340px] rounded-full bg-[radial-gradient(circle,rgba(158,8,16,0.25),transparent_65%)] blur-2xl" />
            <div className="relative grid items-center gap-8 lg:grid-cols-[1.1fr_1fr]">
              <div>
                <p className="eyebrow">GitHub</p>
                <h2 className="mt-3 font-display text-[1.95rem] leading-[1.08] text-white sm:text-[2.5rem]">Open source from the first line.</h2>
                <p className="mt-4 max-w-[520px] text-[0.94rem] leading-relaxed text-muted">
                  LAFLIX lives at <span className="font-medium text-copy">l2place/laflix</span>. Star it, open an issue, read the architecture notes or send a pull request — everything from the Rust core to this page is in the open.
                </p>
                <div className="mt-6 flex flex-wrap gap-2.5">
                  <a href={REPO_URL} target="_blank" rel="noreferrer" className="fab-white h-11 px-5 text-[0.88rem]"><Github size={16} /> View repository</a>
                  <a href={RELEASES_URL} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-5 text-[0.88rem]"><Download size={16} /> Releases</a>
                  <a href={ISSUES_URL} target="_blank" rel="noreferrer" className="fab-ghost h-11 px-5 text-[0.88rem]"><CircleDot size={16} /> Issues</a>
                </div>
              </div>
              <a href={REPO_URL} target="_blank" rel="noreferrer" className="group block rounded-[14px] border border-white/10 bg-[#101010]/90 p-5 transition-all duration-300 hover:-translate-y-1 hover:border-accent/40 hover:shadow-card">
                <div className="flex items-center gap-3">
                  <span className="flex h-11 w-11 items-center justify-center rounded-[10px] bg-white/[0.08] text-white"><Github size={22} /></span>
                  <div className="min-w-0">
                    <p className="truncate text-[0.98rem] font-semibold text-white">l2place/laflix</p>
                    <p className="flex items-center gap-1.5 text-[0.78rem] text-dim"><span className="h-2 w-2 rounded-full bg-accent" /> Rust · MIT License</p>
                  </div>
                  <ArrowRight size={18} className="ml-auto text-dim transition-transform duration-200 group-hover:translate-x-1 group-hover:text-white" />
                </div>
                <p className="mt-4 text-[0.86rem] leading-relaxed text-muted">
                  LAFLIX — open-source local-first cinematic streaming shell, pure Rust native desktop app.
                </p>
                <div className="mt-4 flex flex-wrap gap-1.5">
                  {['Rust', 'eframe', 'wgpu', 'FFmpeg', 'librqbit', 'SQLite'].map((t) => (
                    <span key={t} className="rounded-[5px] border border-white/[0.08] bg-white/[0.05] px-2 py-1 text-[0.72rem] text-copy">{t}</span>
                  ))}
                </div>
                <div className="mt-5 grid grid-cols-3 divide-x divide-white/[0.08] border-t border-white/[0.08] pt-4 text-center">
                  <div>
                    <p className="flex items-center justify-center gap-1.5 text-[0.95rem] font-semibold text-white"><Star size={14} className="text-[#f5c451]" /> {stats ? stats.stars : '—'}</p>
                    <p className="mt-1 text-[0.68rem] uppercase tracking-[0.14em] text-dim">Stars</p>
                  </div>
                  <div>
                    <p className="flex items-center justify-center gap-1.5 text-[0.95rem] font-semibold text-white"><GitFork size={14} className="text-[#ff6b73]" /> {stats ? stats.forks : '—'}</p>
                    <p className="mt-1 text-[0.68rem] uppercase tracking-[0.14em] text-dim">Forks</p>
                  </div>
                  <div>
                    <p className="flex items-center justify-center gap-1.5 text-[0.95rem] font-semibold text-white"><CircleDot size={14} className="text-[#7cc4ff]" /> {stats ? stats.issues : '—'}</p>
                    <p className="mt-1 text-[0.68rem] uppercase tracking-[0.14em] text-dim">Issues</p>
                  </div>
                </div>
              </a>
            </div>
          </div>
        </Reveal>
      </div>
    </section>
  );
}

function Footer() {
  const year = new Date().getFullYear();
  return (
    <footer className="border-t border-white/[0.07] bg-[#101010]">
      <div className="wrap py-12">
        <div className="grid gap-10 md:grid-cols-[1.4fr_1fr_1fr_1fr]">
          <div>
            <Logo size={30} />
            <p className="mt-4 max-w-[300px] text-[0.86rem] leading-relaxed text-muted">
              Open-source, local-first cinematic streaming shell. Bring your own add-ons and sources — no accounts, no telemetry, no bundled content.
            </p>
            <p className="mt-4 inline-flex items-center gap-2 text-[0.78rem] text-dim"><ShieldCheck size={14} className="text-green" /> MIT License · {year}</p>
          </div>
          <FooterCol
            title="App"
            links={[
              { label: 'Features', href: '#features' },
              { label: 'Screenshots', href: '#screenshots' },
              { label: 'Install', href: '#install' },
              { label: 'About', href: '#about' },
              { label: 'Support LAFLIX', href: '#support' },
            ]}
          />
          <FooterCol
            title="Project"
            links={[
              { label: 'GitHub repository', href: REPO_URL, external: true },
              { label: 'Releases', href: RELEASES_URL, external: true },
              { label: 'Issues', href: ISSUES_URL, external: true },
              { label: 'Changelog', href: CHANGELOG_URL, external: true },
            ]}
          />
          <FooterCol
            title="More"
            links={[
              { label: 'README', href: `${REPO_URL}/blob/main/README.md`, external: true },
              { label: 'Contributing', href: `${REPO_URL}/blob/main/CONTRIBUTING.md`, external: true },
              { label: 'Security', href: `${REPO_URL}/blob/main/SECURITY.md`, external: true },
              { label: 'This website', href: '#top', external: false },
            ]}
          />
        </div>
        <div className="mt-10 flex flex-col items-start justify-between gap-3 border-t border-white/[0.07] pt-6 text-[0.78rem] text-dim sm:flex-row sm:items-center">
          <p>© {year} LAFLIX · Open-source project · Not affiliated with any streaming service.</p>
          <p className="inline-flex items-center gap-2"><span className="h-2 w-2 rounded-full bg-accent" /> Website: static showcase, no player, no trackers.</p>
        </div>
      </div>
    </footer>
  );
}

function FooterCol({ title, links }: { title: string; links: Array<{ label: string; href: string; external?: boolean }> }) {
  return (
    <div>
      <h4 className="text-[0.72rem] font-semibold uppercase tracking-[0.18em] text-dim">{title}</h4>
      <ul className="mt-4 space-y-2.5">
        {links.map((l) => (
          <li key={l.label}>
            <a
              href={l.href}
              {...(l.external ? { target: '_blank', rel: 'noreferrer' } : {})}
              className="inline-flex items-center gap-1.5 text-[0.86rem] text-muted transition-colors hover:text-white"
            >
              {l.label}
              {l.external && <ExternalLink size={12} className="opacity-50" />}
            </a>
          </li>
        ))}
      </ul>
    </div>
  );
}

export default function App() {
  return (
    <div id="top" className="min-h-screen bg-ink">
      <Nav />
      <main>
        <Hero />
        <Stats />
        <Features />
        <Pipeline />
        <Screenshots />
        <Install />
        <About />
        <Support />
        <GithubCta />
      </main>
      <Footer />
    </div>
  );
}
