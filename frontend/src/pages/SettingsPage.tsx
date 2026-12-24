import { useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import {
  Database,
  Layers,
  PlayCircle,
  Puzzle,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  type LucideIcon,
} from 'lucide-react';
import { errorMessage } from '@/lib/api';
import { applyAppearance, useSaveSettings, useSettings } from '@/hooks/useSettings';
import { toast, useUiStore } from '@/stores/uiStore';
import type { Settings } from '@/types/api';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/Button';
import { ErrorState, Skeleton } from '@/components/ui/States';
import { Tabs, type TabItem } from '@/components/ui/Tabs';
import { GeneralSection } from '@/components/settings/GeneralSection';
import { PlaybackSection } from '@/components/settings/PlaybackSection';
import { StreamingSection } from '@/components/settings/StreamingSection';
import { AddonsSection } from '@/components/settings/AddonsSection';
import { AppearanceSection } from '@/components/settings/AppearanceSection';
import { StorageSection } from '@/components/settings/StorageSection';
import { PrivacySection } from '@/components/settings/PrivacySection';

const SECTION_VALUES = [
  'general',
  'playback',
  'streaming',
  'addons',
  'appearance',
  'storage',
  'privacy',
] as const;
type SettingsSection = (typeof SECTION_VALUES)[number];

function isSettingsSection(value: string | null): value is SettingsSection {
  return value !== null && (SECTION_VALUES as readonly string[]).includes(value);
}

const SECTION_DEFS: { value: SettingsSection; label: string; icon: LucideIcon }[] = [
  { value: 'general', label: 'General', icon: SlidersHorizontal },
  { value: 'playback', label: 'Playback', icon: PlayCircle },
  { value: 'streaming', label: 'Streaming', icon: Layers },
  { value: 'addons', label: 'Add-ons', icon: Puzzle },
  { value: 'appearance', label: 'Appearance', icon: Sparkles },
  { value: 'storage', label: 'Storage', icon: Database },
  { value: 'privacy', label: 'Privacy', icon: ShieldCheck },
];

function validateSettings(settings: Settings): string | null {
  const streaming = settings.streaming;
  if (
    streaming.torrentMaxDownloadKbps !== null &&
    (!Number.isFinite(streaming.torrentMaxDownloadKbps) || streaming.torrentMaxDownloadKbps < 64)
  ) {
    return 'Max download speed must be at least 64 KiB/s, or empty for unlimited.';
  }
  if (
    streaming.torrentListenPort !== null &&
    (!Number.isInteger(streaming.torrentListenPort) ||
      streaming.torrentListenPort < 1024 ||
      streaming.torrentListenPort > 65535)
  ) {
    return 'Listen port must be between 1024 and 65535, or empty for automatic.';
  }
  if (!Number.isFinite(streaming.addonTimeoutSeconds) || streaming.addonTimeoutSeconds < 5) {
    return 'Add-on timeout must be at least 5 seconds.';
  }
  if (
    !Number.isFinite(settings.playback.subtitleScale) ||
    settings.playback.subtitleScale < 75 ||
    settings.playback.subtitleScale > 200
  ) {
    return 'Subtitle scale must be between 75% and 200%.';
  }
  if (
    !Number.isFinite(settings.playback.completedThreshold) ||
    settings.playback.completedThreshold < 80 ||
    settings.playback.completedThreshold > 99
  ) {
    return 'Completed threshold must be between 80% and 99%.';
  }
  const skipSeconds = settings.playback.skipSeconds ?? 10;
  if (!Number.isFinite(skipSeconds) || skipSeconds < 1 || skipSeconds > 120) {
    return 'Skip step must be between 1 and 120 seconds.';
  }
  const skipLongSeconds = settings.playback.skipLongSeconds ?? 30;
  if (!Number.isFinite(skipLongSeconds) || skipLongSeconds < 5 || skipLongSeconds > 600) {
    return 'Long skip must be between 5 and 600 seconds.';
  }
  const languages = streaming.preferredLanguages;
  if (languages.some((lang) => lang.trim() === '')) {
    return 'Preferred languages cannot be empty.';
  }
  const unique = new Set(languages.map((lang) => lang.trim().toLowerCase()));
  if (unique.size !== languages.length) {
    return 'Preferred languages must be unique.';
  }
  return null;
}

function SettingsSkeleton() {
  return (
    <div className="container-page pb-28 pt-28 sm:pt-32" aria-busy="true" aria-label="Loading settings">
      <div className="space-y-3">
        <Skeleton className="h-3 w-24" />
        <Skeleton className="h-10 w-56" />
        <Skeleton className="h-4 w-80 max-w-full" />
      </div>
      <div className="mt-8 grid gap-8 lg:grid-cols-[220px_minmax(0,1fr)] lg:gap-10">
        <div className="hidden space-y-2 lg:block">
          {Array.from({ length: 7 }).map((_, index) => (
            <Skeleton key={index} className="h-10 w-full rounded-lg" />
          ))}
        </div>
        <div className="max-w-3xl space-y-5">
          <Skeleton className="h-7 w-40" />
          <Skeleton className="h-4 w-72 max-w-full" />
          {[0, 1].map((card) => (
            <div key={card} className="rounded-xl border border-white/[0.06] bg-ink-card/70 p-5 sm:p-6">
              <Skeleton className="h-4 w-36" />
              <Skeleton className="mt-2 h-3 w-64 max-w-full" />
              <div className="mt-5 space-y-3 border-t border-white/[0.06] pt-4">
                <Skeleton className="h-10 w-full max-w-sm rounded-md" />
                <Skeleton className="h-10 w-full max-w-sm rounded-md" />
                <Skeleton className="h-4 w-48" />
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function SettingsError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="container-page pb-24 pt-28 sm:pt-32">
      <div>
        <p className="eyebrow">Preferences</p>
        <h1 className="mt-2 font-display text-[2.4rem] font-extrabold leading-[1] tracking-[-0.03em] text-white sm:text-5xl">
          Settings
        </h1>
      </div>
      <ErrorState
        className="mx-auto mt-8 max-w-xl"
        title="Couldn't load settings"
        message={message}
        onRetry={onRetry}
      />
    </div>
  );
}

export default function SettingsPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const sectionParam = searchParams.get('section');
  const section: SettingsSection = isSettingsSection(sectionParam) ? sectionParam : 'general';

  const settingsQuery = useSettings();
  const saveMutation = useSaveSettings();

  const [draft, setDraft] = useState<Settings | null>(null);
  const previousDataRef = useRef<Settings | null>(null);
  const savedRef = useRef<Settings | undefined>(settingsQuery.data);

  useEffect(() => {
    savedRef.current = settingsQuery.data;
  }, [settingsQuery.data]);

  // Adopt server data on load and whenever the server changes while we are clean.
  useEffect(() => {
    const data = settingsQuery.data;
    if (!data) return;
    const previous = previousDataRef.current;
    previousDataRef.current = data;
    setDraft((current) => {
      if (!current) return data;
      if (previous === null) return data;
      if (JSON.stringify(current) === JSON.stringify(previous)) return data;
      return current;
    });
  }, [settingsQuery.data]);

  // Live preview for appearance edits; Discard/Save/unmount restore saved values.
  useEffect(() => {
    if (!draft) return;
    const appearance = draft.appearance;
    if (/^#[0-9a-fA-F]{6}$/.test(appearance.accentColor)) {
      document.documentElement.style.setProperty('--accent', appearance.accentColor);
    }
    document.body.dataset.theme = appearance.theme === 'black' ? 'black' : 'dark';
    const posterSize =
      appearance.posterSize === 'sm' || appearance.posterSize === 'lg' ? appearance.posterSize : 'md';
    document.body.dataset.posterSize = posterSize;
    const ui = useUiStore.getState();
    ui.setPosterSize(posterSize);
    ui.setShowTitlesOnCards(appearance.showTitlesOnCards !== false);
    ui.setReduceMotion(Boolean(appearance.reduceMotion));
  }, [draft]);

  useEffect(() => {
    return () => {
      const saved = savedRef.current;
      if (saved) applyAppearance(saved);
    };
  }, []);

  const dirty = Boolean(
    settingsQuery.data && draft && JSON.stringify(draft) !== JSON.stringify(settingsQuery.data),
  );

  useEffect(() => {
    if (!dirty) return;
    const onBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = '';
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, [dirty]);

  const setSection = (next: SettingsSection) => {
    const params = new URLSearchParams(searchParams);
    params.set('section', next);
    setSearchParams(params, { replace: true });
    window.scrollTo({ top: 0, behavior: 'auto' });
  };

  const handleDiscard = () => {
    const server = settingsQuery.data;
    if (!server) return;
    setDraft(server);
    applyAppearance(server);
  };

  const handleSave = async () => {
    if (!draft) return;
    const validationError = validateSettings(draft);
    if (validationError) {
      toast(validationError, 'error');
      return;
    }
    try {
      const saved = await saveMutation.mutateAsync(draft);
      previousDataRef.current = saved;
      savedRef.current = saved;
      setDraft(saved);
    } catch {
      // useSaveSettings already surfaced the error toast.
    }
  };

  if (settingsQuery.isLoading) return <SettingsSkeleton />;

  if (settingsQuery.isError || !settingsQuery.data) {
    return (
      <SettingsError
        message={errorMessage(settingsQuery.error)}
        onRetry={() => void settingsQuery.refetch()}
      />
    );
  }

  if (!draft) return <SettingsSkeleton />;

  const sectionItems: TabItem<SettingsSection>[] = SECTION_DEFS.map((def) => {
    const Icon = def.icon;
    return {
      value: def.value,
      label: def.label,
      icon: <Icon className="h-4 w-4" aria-hidden />,
    };
  });

  return (
    <div className="container-page pb-36 pt-28 sm:pt-32">
      <header>
        <p className="eyebrow">Preferences</p>
        <h1 className="mt-2 font-display text-[2.4rem] font-extrabold leading-[1] tracking-[-0.03em] text-white sm:text-5xl">
          Settings
        </h1>
        <p className="mt-3 max-w-2xl text-sm leading-relaxed text-copy-secondary sm:text-[0.95rem]">
          Tune playback, streaming, appearance and local data. Everything is stored in the local LAFLIX
          database on this device.
        </p>
      </header>

      <div className="mt-8 grid gap-8 lg:grid-cols-[220px_minmax(0,1fr)] lg:gap-10">
        <nav aria-label="Settings sections" className="hidden lg:block">
          <div className="sticky top-24 space-y-1">
            {SECTION_DEFS.map((def) => {
              const Icon = def.icon;
              const active = def.value === section;
              return (
                <button
                  key={def.value}
                  type="button"
                  aria-current={active ? 'page' : undefined}
                  onClick={() => setSection(def.value)}
                  className={cn(
                    'flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm font-medium transition-colors',
                    active
                      ? 'bg-white/[0.08] text-white shadow-sm ring-1 ring-white/[0.06]'
                      : 'text-copy-secondary hover:bg-white/[0.04] hover:text-white',
                  )}
                >
                  <Icon
                    className={cn('h-4 w-4 shrink-0', active ? 'text-brand' : 'text-copy-muted')}
                    aria-hidden
                  />
                  {def.label}
                </button>
              );
            })}
          </div>
        </nav>

        <div className="min-w-0 w-full max-w-3xl">
          <Tabs
            variant="pill"
            items={sectionItems}
            value={section}
            onChange={setSection}
            className="mb-6 w-full lg:hidden"
          />

          {section === 'general' ? (
            <GeneralSection
              value={draft.general}
              onChange={(general) => setDraft((cur) => (cur ? { ...cur, general } : cur))}
            />
          ) : null}

          {section === 'playback' ? (
            <PlaybackSection
              value={draft.playback}
              onChange={(playback) => setDraft((cur) => (cur ? { ...cur, playback } : cur))}
            />
          ) : null}

          {section === 'streaming' ? (
            <StreamingSection
              value={draft.streaming}
              onChange={(streaming) => setDraft((cur) => (cur ? { ...cur, streaming } : cur))}
            />
          ) : null}

          {section === 'addons' ? (
            <AddonsSection
              value={draft.addons}
              onChange={(addons) => setDraft((cur) => (cur ? { ...cur, addons } : cur))}
            />
          ) : null}

          {section === 'appearance' ? (
            <AppearanceSection
              value={draft.appearance}
              onChange={(appearance) => setDraft((cur) => (cur ? { ...cur, appearance } : cur))}
            />
          ) : null}

          {section === 'storage' ? <StorageSection /> : null}

          {section === 'privacy' ? (
            <PrivacySection
              value={draft.privacy}
              onChange={(privacy) => setDraft((cur) => (cur ? { ...cur, privacy } : cur))}
            />
          ) : null}
        </div>
      </div>

      {dirty ? (
        <div className="fixed inset-x-0 bottom-[58px] z-40 lg:bottom-0">
          <div
            className="glass border-t border-white/[0.1] shadow-[0_-18px_50px_-18px_rgba(0,0,0,0.9)]"
            style={{ paddingBottom: 'env(safe-area-inset-bottom, 0px)' }}
          >
            <div className="container-page-tight flex flex-wrap items-center justify-between gap-3 py-3">
              <div className="flex items-center gap-2.5">
                <span className="flex h-2 w-2 rounded-full bg-warning" aria-hidden />
                <p className="text-sm font-medium text-white">Unsaved changes</p>
              </div>
              <div className="flex items-center gap-2">
                <Button variant="ghost" onClick={handleDiscard} disabled={saveMutation.isPending}>
                  Discard
                </Button>
                <Button
                  variant="primary"
                  loading={saveMutation.isPending}
                  onClick={() => void handleSave()}
                >
                  Save changes
                </Button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
