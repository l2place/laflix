import { useRef, useState } from 'react';
import { Download, RotateCcw, Trash2, Upload, ExternalLink } from 'lucide-react';
import clsx from 'clsx';
import { useStore } from '@/lib/store';
import { Toggle } from '@/components/common';

export default function SettingsPage() {
  const { settings, updateSettings, exportData, importData, resetAll, clearHistory, toast, addons, watchlist, favorites, history } = useStore();
  const fileRef = useRef<HTMLInputElement>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  const setNumber = (key: 'skipBack' | 'skipForward' | 'longSkip', raw: string) => {
    const n = parseInt(raw.replace(/[^0-9]/g, ''), 10);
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
          <h2 className="text-[1.22rem] font-semibold text-white">Playback</h2>
          <div className="mt-4 divide-y divide-white/[0.07]">
            <div className="grid gap-4 pb-4 md:grid-cols-3">
              <NumberRow label="Skip back" value={settings.skipBack} onChange={(v) => setNumber('skipBack', v)} suffix="s" />
              <NumberRow label="Skip forward" value={settings.skipForward} onChange={(v) => setNumber('skipForward', v)} suffix="s" />
              <NumberRow label="Long skip" value={settings.longSkip} onChange={(v) => setNumber('longSkip', v)} suffix="s" />
            </div>
            <div className="flex items-center justify-between gap-4 py-4">
              <div>
                <p className="text-[0.95rem] font-medium text-white">Autoplay next episode</p>
                <p className="mt-0.5 text-[0.82rem] text-muted">When an episode ends, count down from 5 seconds and start the next one when a playable source is found.</p>
              </div>
              <Toggle checked={settings.autoplayNext} onChange={(v) => updateSettings({ autoplayNext: v })} label="Autoplay next episode" />
            </div>
            <p className="pt-3 text-[0.78rem] text-dim">Skip intervals are clamped to 1–60 seconds and saved automatically in this browser.</p>
          </div>
        </section>

        {/* Appearance */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Appearance</h2>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-4">
            <div>
              <p className="text-[0.95rem] font-medium text-white">Poster size</p>
              <p className="mt-0.5 text-[0.82rem] text-muted">Scale cards in catalog rows across Home.</p>
            </div>
            <div className="flex overflow-hidden rounded-[7px] border border-white/12">
              {(['sm', 'md', 'lg'] as const).map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => updateSettings({ posterSize: s })}
                  className={clsx(
                    'px-4 py-1.5 text-[0.82rem] font-semibold transition',
                    settings.posterSize === s ? 'bg-white text-[#141414]' : 'bg-white/[0.04] text-muted hover:bg-white/[0.09] hover:text-white',
                  )}
                >
                  {s === 'sm' ? 'Small' : s === 'md' ? 'Medium' : 'Large'}
                </button>
              ))}
            </div>
          </div>
        </section>

        {/* Storage */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Storage</h2>
          <p className="mt-1 text-[0.84rem] text-muted">Everything lives in this browser's local storage. Nothing is uploaded to a server.</p>
          <div className="mt-4 space-y-2">
            <StorageRow label="Profile" value={`Browser localStorage · ${addons.length} add-ons · ${stats.list} in My List · ${stats.favorites} favorites · ${stats.history} history entries`} />
          </div>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.07] pt-4">
            <div>
              <p className="text-[0.95rem] font-medium text-white">Clear watch history</p>
              <p className="mt-0.5 text-[0.82rem] text-muted">Removes history and resume points. Your list, favorites and add-ons stay untouched.</p>
            </div>
            <button type="button" onClick={() => { clearHistory(); toast('Watch history cleared'); }} className="btn-ghost px-4 py-2 text-[0.84rem]">
              <Trash2 size={15} /> Clear history
            </button>
          </div>
        </section>

        {/* Backup & reset */}
        <section className="card p-5 sm:p-6">
          <h2 className="text-[1.22rem] font-semibold text-white">Backup & reset</h2>
          <div className="mt-4 divide-y divide-white/[0.07]">
            <div className="flex flex-wrap items-center justify-between gap-3 pb-4">
              <div className="max-w-[640px]">
                <p className="text-[0.95rem] font-medium text-white">Export or import profile</p>
                <p className="mt-0.5 text-[0.82rem] text-muted">Export settings, add-ons, My List, favorites, resume points and history as one JSON backup. Import restores a backup from any browser.</p>
              </div>
              <div className="flex gap-2">
                <button type="button" onClick={doExport} className="btn-ghost px-4 py-2 text-[0.84rem]"><Download size={15} /> Export</button>
                <button type="button" onClick={() => fileRef.current?.click()} className="btn-ghost px-4 py-2 text-[0.84rem]"><Upload size={15} /> Import</button>
                <input ref={fileRef} type="file" accept="application/json,.json" className="hidden" onChange={(e) => { const f = e.target.files?.[0]; if (f) void doImport(f); e.target.value = ''; }} />
              </div>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-3 py-4">
              <div className="max-w-[640px]">
                <p className="text-[0.95rem] font-medium text-white">Reset to fresh profile</p>
                <p className="mt-0.5 text-[0.82rem] text-muted">Clears add-ons, lists, watched titles, history, resume points and settings. The onboarding screen returns.</p>
              </div>
              <button type="button" onClick={() => setConfirmReset(true)} className="btn-red px-4 py-2 text-[0.84rem]">
                <RotateCcw size={15} /> Reset everything
              </button>
            </div>
          </div>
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
            <div className="mt-5 flex justify-end gap-2">
              <button type="button" onClick={() => setConfirmReset(false)} className="btn-ghost px-4 py-2 text-[0.86rem]">Cancel</button>
              <button type="button" onClick={() => { resetAll(); setConfirmReset(false); toast('Profile reset'); }} className="btn-red px-4 py-2 text-[0.86rem]">Reset everything</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function StorageRow({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <p className="label mb-1.5">{label}</p>
      <div className="truncate rounded-[6px] border border-white/10 bg-[#1b1b1b] px-3 py-2 text-[0.84rem] text-copy" title={value}>{value}</div>
    </div>
  );
}

function NumberRow({ label, value, onChange, suffix }: { label: string; value: number; onChange: (raw: string) => void; suffix: string }) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? String(value);
  return (
    <div>
      <p className="label mb-2">{label}</p>
      <div className="flex items-center gap-3">
        <input
          type="range"
          min={1}
          max={60}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className="lf-range min-w-0 flex-1"
          aria-label={`${label} slider`}
        />
        <div className="relative w-[84px] shrink-0">
          <input
            type="text"
            inputMode="numeric"
            value={shown}
            onChange={(e) => { setDraft(e.target.value); onChange(e.target.value); }}
            onBlur={() => setDraft(null)}
            onKeyDown={(e) => { if (e.key === 'Enter') { setDraft(null); (e.target as HTMLInputElement).blur(); } }}
            className="input py-1.5 pl-2.5 pr-7 text-center text-[0.88rem]"
            aria-label={`${label} seconds`}
          />
          <span className="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-[0.8rem] text-dim">{suffix}</span>
        </div>
      </div>
      <div className="mt-1 flex justify-between text-[0.68rem] text-dim"><span>1 s</span><span>60 s</span></div>
    </div>
  );
}
