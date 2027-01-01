import { useRef, useState } from 'react';
import { Download, ExternalLink, Minus, Plus, RotateCcw, Trash2, Upload } from 'lucide-react';
import clsx from 'clsx';
import { useStore } from '@/lib/store';
import { Toggle } from '@/components/common';

type SkipKey = 'skipBack' | 'skipForward' | 'longSkip';

export default function SettingsPage() {
  const { settings, updateSettings, exportData, importData, resetAll, clearHistory, toast, addons, watchlist, favorites, history } = useStore();
  const fileRef = useRef<HTMLInputElement>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  const setSkip = (key: SkipKey, raw: string | number) => {
    const n = typeof raw === 'number' ? raw : parseInt(String(raw).replace(/[^0-9]/g, ''), 10);
    if (!isFinite(n)) return;
    updateSettings({ [key]: Math.min(60, Math.max(1, n)) } as Partial<typeof settings>);
  };

  const doExport = () => {
    const blob = new Blob([exportData()], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    const d = new Date();
    const stamp = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}`;
    a.href = url;
    a.download = `laflix-backup-${stamp}.json`;
    a.click();
    URL.revokeObjectURL(url);
    toast('Backup exported');
  };

  const doImport = async (file: File) => {
    const text = await file.text();
    if (importData(text)) toast('Backup restored');
    else toast('That file is not a valid LAFLIX backup', 'err');
  };

  const stats = {
    addons: addons.length,
    list: Object.keys(watchlist).length,
    favorites: Object.keys(favorites).length,
    history: history.length,
  };

  return (
    <div className="container-tight pb-24 pt-[92px]">
      <h1 className="page-title">Settings</h1>
      <p className="page-sub">Playback, appearance and your local data.</p>

      <div className="mt-7 space-y-4">
        {/* Playback */}
        <section className="card p-5 sm:p-6">
          <div className="flex items-baseline justify-between gap-3">
            <h2 className="text-[1.22rem] font-semibold text-white">Playback</h2>
            <span className="hidden text-[0.74rem] text-dim sm:inline">Changes save automatically</span>
          </div>

          <div className="mt-4 divide-y divide-white/[0.07]">
            <SettingRow
              title="Skip back"
              hint="How far the rewind button and ← arrow jump."
              control={<SkipStepper label="Skip back" value={settings.skipBack} onChange={(v) => setSkip('skipBack', v)} />}
            />
            <SettingRow
              title="Skip forward"
              hint="How far the forward button and → arrow jump."
              control={<SkipStepper label="Skip forward" value={settings.skipForward} onChange={(v) => setSkip('skipForward', v)} />}
            />
            <SettingRow
              title="Long skip"
              hint="Bigger jump used by the J / L keys and long-skip buttons in the player."
              control={<SkipStepper label="Long skip" value={settings.longSkip} onChange={(v) => setSkip('longSkip', v)} />}
            />
            <SettingRow
              title="Autoplay next episode"
              hint="When an episode ends, count down from 5 seconds and start the next one when a playable source is found."
              control={<Toggle checked={settings.autoplayNext} onChange={(v) => updateSettings({ autoplayNext: v })} label="Autoplay next episode" />}
            />
          </div>
          <p className="mt-4 rounded-[7px] border border-white/[0.06] bg-white/[0.025] px-3 py-2 text-[0.78rem] text-dim">
            Skip intervals are clamped to 1–60 seconds. Use − / + for quick 5-second steps, or click the number and type an exact value.
          </p>
        </section>

        {/* Appearance */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Appearance</h2>
          <div className="mt-3">
            <SettingRow
              title="Poster size"
              hint="Scale cards in catalog rows across Home."
              last
              control={
                <div className="inline-flex h-10 items-center gap-1 rounded-[9px] border border-white/12 bg-white/[0.04] p-1">
                  {(['sm', 'md', 'lg'] as const).map((s) => {
                    const active = settings.posterSize === s;
                    return (
                      <button
                        key={s}
                        type="button"
                        aria-pressed={active}
                        onClick={() => updateSettings({ posterSize: s })}
                        className={clsx(
                          'h-8 min-w-[76px] rounded-[6px] px-4 text-[0.83rem] font-semibold transition-colors duration-150',
                          active ? 'bg-white text-[#141414] shadow-sm' : 'text-muted hover:bg-white/[0.07] hover:text-white',
                        )}
                      >
                        {s === 'sm' ? 'Small' : s === 'md' ? 'Medium' : 'Large'}
                      </button>
                    );
                  })}
                </div>
              }
            />
          </div>
        </section>

        {/* Storage */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Storage</h2>
          <p className="mt-1 text-[0.84rem] text-muted">Everything lives in this browser's local storage. Nothing is uploaded to a server.</p>
          <div className="mt-4">
            <p className="label mb-1.5">Profile</p>
            <div className="truncate rounded-[8px] border border-white/10 bg-[#1b1b1b] px-3.5 py-2.5 text-[0.84rem] text-copy" title={`${stats.addons} add-ons · ${stats.list} in My List · ${stats.favorites} favorites · ${stats.history} history entries`}>
              Browser localStorage · {stats.addons} add-ons · {stats.list} in My List · {stats.favorites} favorites · {stats.history} history entries
            </div>
          </div>
          <div className="mt-4 border-t border-white/[0.07] pt-4">
            <SettingRow
              title="Clear watch history"
              hint="Removes history and resume points. Your list, favorites and add-ons stay untouched."
              last
              control={
                <ActionButton tone="danger" icon={<Trash2 size={16} />} onClick={() => { clearHistory(); toast('Watch history cleared'); }}>
                  Clear history
                </ActionButton>
              }
            />
          </div>
        </section>

        {/* Backup & reset */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Backup & reset</h2>
          <div className="mt-2 divide-y divide-white/[0.07]">
            <SettingRow
              title="Export profile"
              hint="Download settings, add-ons, My List, favorites, resume points and history as one JSON backup."
              control={
                <ActionButton icon={<Download size={16} />} onClick={doExport}>
                  Export
                </ActionButton>
              }
            />
            <SettingRow
              title="Import profile"
              hint="Restore a LAFLIX backup from any browser, replacing the current profile after import."
              control={
                <ActionButton icon={<Upload size={16} />} onClick={() => fileRef.current?.click()}>
                  Import
                </ActionButton>
              }
            />
            <SettingRow
              title="Reset to fresh profile"
              hint="Clears add-ons, lists, watched titles, history, resume points and settings. The onboarding screen returns."
              last
              control={
                <ActionButton tone="solidDanger" icon={<RotateCcw size={16} />} onClick={() => setConfirmReset(true)}>
                  Reset everything
                </ActionButton>
              }
            />
          </div>
          <input ref={fileRef} type="file" accept="application/json,.json" className="hidden" onChange={(e) => { const f = e.target.files?.[0]; if (f) void doImport(f); e.target.value = ''; }} />
        </section>

        {/* About */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">About</h2>
          <p className="mt-3 text-[0.92rem] font-semibold text-white">LAFLIX 0.10.0 · Web</p>
          <p className="mt-1 text-[0.84rem] text-muted">Browser interface · HTML5 / HLS.js playback · localStorage library · Stremio-compatible add-ons · subtitles · up to 16× speed</p>
          <p className="mt-2 text-[0.8rem] text-dim">No accounts, no telemetry. Torrent sources need the native desktop app; direct HTTP and HLS streams play right here.</p>
          <a href="https://github.com/l2place/laflix" target="_blank" rel="noreferrer" className="mt-3 inline-flex items-center gap-1.5 text-[0.84rem] font-medium text-white underline-offset-4 hover:text-accent hover:underline">
            github.com/l2place/laflix <ExternalLink size={13} />
          </a>
        </section>
      </div>

      {confirmReset && (
        <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm" onMouseDown={(e) => { if (e.target === e.currentTarget) setConfirmReset(false); }}>
          <div className="w-full max-w-[440px] animate-riseIn rounded-[12px] border border-white/10 bg-[#1c1c1c] p-6 shadow-card">
            <h3 className="text-[1.15rem] font-semibold text-white">Reset everything?</h3>
            <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">This clears all LAFLIX data stored in this browser: add-ons, My List, favorites, history, resume points and settings. This cannot be undone.</p>
            <div className="mt-5 flex flex-wrap justify-end gap-2">
              <ActionButton onClick={() => setConfirmReset(false)}>Cancel</ActionButton>
              <ActionButton tone="solidDanger" onClick={() => { resetAll(); setConfirmReset(false); toast('Profile reset'); }}>Reset everything</ActionButton>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function SettingRow({ title, hint, control, last }: { title: string; hint: string; control: React.ReactNode; last?: boolean }) {
  return (
    <div className={clsx('flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between sm:gap-6', last ? 'py-4 pt-4 pb-0' : 'py-4 first:pt-0 first:pb-4')}>
      <div className="min-w-0 max-w-[640px]">
        <p className="text-[0.95rem] font-medium text-white">{title}</p>
        <p className="mt-0.5 text-[0.82rem] leading-snug text-muted">{hint}</p>
      </div>
      <div className="flex shrink-0 items-center gap-2 sm:justify-end">{control}</div>
    </div>
  );
}

function ActionButton({ children, icon, onClick, tone = 'neutral' }: { children: React.ReactNode; icon?: React.ReactNode; onClick: () => void; tone?: 'neutral' | 'danger' | 'solidDanger' }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={clsx(
        'inline-flex h-10 shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-[8px] border px-4 text-[0.86rem] font-semibold transition-colors duration-150 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent',
        tone === 'danger' && 'border-accent/40 bg-accent/[0.08] text-[#ff7a80] hover:border-accent hover:bg-accent hover:text-white',
        tone === 'solidDanger' && 'border-accent bg-accent text-white hover:border-accent-hover hover:bg-accent-hover',
        tone === 'neutral' && 'border-white/12 bg-white/[0.07] text-white hover:border-white/25 hover:bg-white/[0.13]',
      )}
    >
      {icon && <span className="flex shrink-0 items-center">{icon}</span>}
      {children}
    </button>
  );
}

function SkipStepper({ label, value, onChange }: { label: string; value: number; onChange: (raw: string | number) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? String(value);
  const step = (delta: number) => onChange(Math.min(60, Math.max(1, value + delta)));
  return (
    <div className="inline-flex h-10 items-stretch overflow-hidden rounded-[9px] border border-white/12 bg-[#1b1b1b]">
      <button
        type="button"
        aria-label={`Decrease ${label}`}
        disabled={value <= 1}
        onClick={() => step(-5)}
        className="flex w-10 items-center justify-center text-muted transition-colors hover:bg-white/[0.09] hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
      >
        <Minus size={16} />
      </button>
      <div className="relative flex w-[86px] items-center border-x border-white/10">
        <input
          type="text"
          inputMode="numeric"
          value={shown}
          aria-label={`${label} seconds`}
          onChange={(e) => { setDraft(e.target.value); onChange(e.target.value); }}
          onFocus={(e) => e.target.select()}
          onBlur={() => setDraft(null)}
          onKeyDown={(e) => { if (e.key === 'Enter') { setDraft(null); (e.target as HTMLInputElement).blur(); } }}
          className="h-full w-full bg-transparent pl-2 pr-6 text-center text-[0.95rem] font-semibold text-white focus:outline-none"
        />
        <span className="pointer-events-none absolute right-2.5 text-[0.8rem] text-dim">s</span>
      </div>
      <button
        type="button"
        aria-label={`Increase ${label}`}
        disabled={value >= 60}
        onClick={() => step(5)}
        className="flex w-10 items-center justify-center text-muted transition-colors hover:bg-white/[0.09] hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
      >
        <Plus size={16} />
      </button>
    </div>
  );
}
