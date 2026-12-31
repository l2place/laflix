import { useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Upload } from 'lucide-react';
import { LogoMark, Spinner } from '@/components/common';
import { useStore } from '@/lib/store';

export function Onboarding() {
  const { installAddon, importData, toast, updateSettings } = useStore();
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);

  const startCinemeta = async () => {
    setBusy(true);
    try {
      await installAddon('https://v3-cinemeta.strem.io/manifest.json');
      toast('Cinemeta installed');
    } catch (err) {
      toast(err instanceof Error ? err.message : 'Could not install Cinemeta', 'err');
    } finally {
      setBusy(false);
    }
  };

  const restore = async (file: File) => {
    const text = await file.text();
    if (importData(text)) toast('Backup restored');
    else toast('That file is not a valid LAFLIX backup', 'err');
    updateSettings({ onboardingDone: true });
  };

  return (
    <div className="relative flex min-h-screen flex-col items-center justify-center overflow-hidden bg-[#0c0707] px-5 py-20 text-center">
      <div className="pointer-events-none absolute inset-0" style={{ background: 'radial-gradient(ellipse 62% 55% at 50% 30%, rgba(120, 12, 16, 0.72), rgba(40, 8, 10, 0.35) 55%, rgba(12, 7, 7, 0) 78%)' }} />
      <div className="relative w-full max-w-[1040px]">
        <div className="flex items-center justify-center gap-3">
          <LogoMark size={46} />
          <span className="font-display text-[2.1rem] leading-none text-white">LAFLIX</span>
        </div>
        <h1 className="mx-auto mt-8 max-w-[930px] font-display text-[2.2rem] leading-[1.12] text-white sm:text-[3.2rem] lg:text-[4.1rem]">
          Unlimited films, series and more. From your sources.
        </h1>
        <p className="mx-auto mt-7 max-w-[650px] text-[0.98rem] leading-relaxed text-muted">
          LAFLIX is a private, first-party streaming shell for your browser. Install Stremio-compatible add-ons and
          bring the catalogs, metadata and streams you already use — no bundled content, no accounts, no telemetry.
        </p>
        <div className="mt-9 flex flex-wrap items-center justify-center gap-3">
          <button type="button" disabled={busy} onClick={startCinemeta} className="btn whitespace-nowrap bg-white px-6 py-3 text-[0.95rem] font-semibold text-[#141414] hover:bg-white/85">
            {busy && <Spinner size={16} className="text-black" />}
            Get started with Cinemeta
          </button>
          <button type="button" onClick={() => navigate('/addons')} className="btn-ghost whitespace-nowrap px-6 py-3 text-[0.95rem]">Browse add-ons</button>
          <button type="button" onClick={() => fileRef.current?.click()} className="btn-ghost whitespace-nowrap px-6 py-3 text-[0.95rem]">
            <Upload size={16} /> Restore backup
          </button>
          <input
            ref={fileRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(e) => { const f = e.target.files?.[0]; if (f) void restore(f); e.target.value = ''; }}
          />
        </div>
        <div className="mx-auto mt-12 h-px w-full max-w-[860px] bg-white/[0.08]" />
        <div className="mt-6 flex flex-wrap items-center justify-center gap-x-7 gap-y-2 text-[0.82rem] text-muted">
          {['Stremio add-ons', 'Browser video player', 'Local storage · no tracking'].map((f) => (
            <span key={f} className="inline-flex items-center gap-2">
              <span className="h-1.5 w-1.5 rounded-full bg-accent" /> {f}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}
