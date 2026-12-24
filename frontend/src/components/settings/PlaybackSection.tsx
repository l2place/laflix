import { useQuery } from '@tanstack/react-query';
import { api, errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import type { Settings } from '@/types/api';
import { Button } from '@/components/ui/Button';
import { SelectInput, SettingRow } from '@/components/ui/Field';
import { Toggle } from '@/components/ui/Toggle';
import { InlineNotice, Skeleton } from '@/components/ui/States';
import { LANGUAGES, withCurrent, type LabeledOption } from './constants';
import { SectionHeading, SettingsGroup, SliderControl } from './parts';

const QUALITY_OPTIONS: LabeledOption[] = [
  { value: 'auto', label: 'Auto' },
  { value: '4k', label: '4K' },
  { value: '1080p', label: '1080p' },
  { value: '720p', label: '720p' },
  { value: '480p', label: '480p' },
];

const ENGINE_OPTIONS: LabeledOption[] = [
  { value: 'embedded', label: 'Embedded (in this window)' },
  { value: 'auto', label: 'Auto (embedded, falls back to mpv)' },
  { value: 'mpv', label: 'mpv (external window)' },
];

const RESUME_OPTIONS: LabeledOption[] = [
  { value: 'always', label: 'Always resume where I left off' },
  { value: 'ask', label: 'Ask before resuming' },
  { value: 'never', label: 'Always start from the beginning' },
];

const SKIP_OPTIONS: LabeledOption[] = [5, 10, 15, 20, 30, 45, 60].map((seconds) => ({
  value: String(seconds),
  label: `${seconds} seconds`,
}));

const LONG_SKIP_OPTIONS: LabeledOption[] = [15, 30, 45, 60, 90, 120, 180, 300].map((seconds) => ({
  value: String(seconds),
  label: `${seconds} seconds`,
}));

function EngineStatusRow({
  ok,
  label,
  detail,
  hint,
}: {
  ok: boolean;
  label: string;
  detail?: string | null;
  hint?: string | null;
}) {
  return (
    <div className="rounded-lg border border-white/[0.06] bg-white/[0.02] px-3.5 py-3">
      <div className="flex items-start gap-2.5">
        <span
          className={cn('mt-1.5 h-2 w-2 shrink-0 rounded-full', ok ? 'bg-success' : 'bg-brand')}
          aria-hidden
        />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <p className="text-sm font-medium text-white">{label}</p>
            <span className={cn('text-xs font-semibold', ok ? 'text-success' : 'text-[#ff6b72]')}>
              {ok ? 'Available' : 'Not available'}
            </span>
          </div>
          {detail ? <p className="mt-1 break-all font-mono text-xs text-copy-secondary">{detail}</p> : null}
          {hint ? <p className="mt-1.5 text-xs leading-relaxed text-copy-muted">{hint}</p> : null}
        </div>
      </div>
    </div>
  );
}

function EngineStatusCard() {
  const query = useQuery({
    queryKey: ['bootstrap'],
    queryFn: api.system.bootstrap,
    staleTime: 60_000,
  });

  return (
    <SettingsGroup
      title="Engine status"
      description="Read-only status of the local playback engines reported by the backend."
      contentClassName="pt-4"
    >
      {query.isLoading ? (
        <div className="space-y-3" aria-busy="true" aria-label="Loading engine status">
          <Skeleton className="h-14 w-full rounded-lg" />
          <Skeleton className="h-14 w-full rounded-lg" />
        </div>
      ) : query.isError || !query.data ? (
        <InlineNotice tone="warning" className="items-center justify-between gap-3">
          <span className="min-w-0">Could not read engine status: {errorMessage(query.error)}</span>
          <Button variant="ghost" size="sm" onClick={() => void query.refetch()}>
            Retry
          </Button>
        </InlineNotice>
      ) : (
        <div className="space-y-3">
          <EngineStatusRow
            ok={query.data.engine.ffmpegAvailable}
            label="FFmpeg (embedded playback)"
            detail={
              query.data.engine.ffmpegAvailable
                ? [query.data.engine.ffmpegVersion, query.data.engine.ffmpegPath].filter(Boolean).join(' — ') || null
                : null
            }
            hint={
              query.data.engine.ffmpegAvailable
                ? 'Embedded playback can read HLS, DASH, MKV/HEVC files, torrents and local media and serve them as local HLS inside the app window.'
                : 'FFmpeg/FFprobe not found. Embedded playback only handles direct MP4/WebM URLs until FFmpeg is installed and on PATH (or set LAFLIX_FFMPEG_PATH and LAFLIX_FFPROBE_PATH).'
            }
          />
          <EngineStatusRow
            ok={query.data.engine.mpvAvailable}
            label="mpv player (external engine)"
            detail={
              query.data.engine.mpvAvailable
                ? [query.data.engine.mpvVersion, query.data.engine.mpvPath].filter(Boolean).join(' · ') || null
                : null
            }
            hint={
              query.data.engine.mpvAvailable
                ? null
                : 'Install mpv and make sure `mpv` is on PATH, or set LAFLIX_MPV_PATH to the mpv executable before launching LAFLIX.'
            }
          />
          <EngineStatusRow
            ok={query.data.engine.torrentAvailable}
            label="Torrent engine"
            hint={
              query.data.engine.torrentAvailable
                ? 'Torrent streaming is ready. Uploads stay disabled at the engine level.'
                : 'Torrent streaming is unavailable in this backend build. HTTP, HLS and DASH sources still play.'
            }
          />
        </div>
      )}
    </SettingsGroup>
  );
}

export function PlaybackSection({
  value,
  onChange,
}: {
  value: Settings['playback'];
  onChange: (next: Settings['playback']) => void;
}) {
  return (
    <div className="space-y-5">
      <SectionHeading
        title="Playback"
        description="Defaults for the player, subtitles and how progress is tracked."
      />

      <SettingsGroup title="Playback defaults" contentClassName="divide-y divide-white/[0.06]">
        <div className="grid gap-5 py-4 sm:grid-cols-2">
          <SelectInput
            label="Preferred quality"
            hint="Preferred resolution when auto-selecting a source."
            value={value.preferredQuality}
            options={withCurrent(QUALITY_OPTIONS, value.preferredQuality)}
            onChange={(event) => onChange({ ...value, preferredQuality: event.target.value })}
          />
          <SelectInput
            label="Player engine"
            hint="Embedded plays in this window (FFmpeg handles HLS/MKV/torrents). Auto falls back to mpv when embedded preparation fails. mpv opens its own window."
            value={value.playerEngine}
            options={withCurrent(ENGINE_OPTIONS, value.playerEngine)}
            onChange={(event) => onChange({ ...value, playerEngine: event.target.value })}
          />
          <SelectInput
            label="Audio language"
            hint="Preferred audio track language."
            value={value.preferredAudioLanguage}
            options={withCurrent(LANGUAGES, value.preferredAudioLanguage)}
            onChange={(event) => onChange({ ...value, preferredAudioLanguage: event.target.value })}
          />
          <SelectInput
            label="Subtitle language"
            hint="Off disables automatic subtitle selection."
            value={value.subtitleLanguage}
            options={[{ value: '', label: 'Off' }, ...withCurrent(LANGUAGES, value.subtitleLanguage)]}
            onChange={(event) => onChange({ ...value, subtitleLanguage: event.target.value })}
          />
          <SelectInput
            label="Skip step (← / →)"
            hint="How far the arrow keys and the skip buttons jump."
            value={String(value.skipSeconds ?? 10)}
            options={withCurrent(SKIP_OPTIONS, String(value.skipSeconds ?? 10))}
            onChange={(event) => onChange({ ...value, skipSeconds: Number(event.target.value) })}
          />
          <SelectInput
            label="Long skip (Shift + ← / →)"
            hint="How far Shift + arrow jumps forward or back."
            value={String(value.skipLongSeconds ?? 30)}
            options={withCurrent(LONG_SKIP_OPTIONS, String(value.skipLongSeconds ?? 30))}
            onChange={(event) => onChange({ ...value, skipLongSeconds: Number(event.target.value) })}
          />
          <div className="sm:col-span-2">
            <SelectInput
              label="Resume behaviour"
              hint="What happens when you start a title with a saved position."
              value={value.resumeBehavior}
              options={withCurrent(RESUME_OPTIONS, value.resumeBehavior)}
              onChange={(event) => onChange({ ...value, resumeBehavior: event.target.value })}
              className="max-w-sm"
            />
          </div>
        </div>
        <SettingRow
          title="Auto-play next episode"
          description="Start the next episode automatically when the current one finishes."
        >
          <Toggle
            checked={value.autoPlayNext}
            onChange={(next) => onChange({ ...value, autoPlayNext: next })}
            label="Auto-play next episode"
          />
        </SettingRow>
      </SettingsGroup>

      <SettingsGroup title="Subtitles & progress" contentClassName="space-y-5 pt-5">
        <SliderControl
          label="Subtitle scale"
          hint="Scales subtitle text rendered by mpv."
          value={value.subtitleScale}
          min={75}
          max={200}
          step={5}
          format={(next) => `${next}%`}
          onChange={(next) => onChange({ ...value, subtitleScale: next })}
        />
        <SliderControl
          label="Completed threshold"
          hint="Playback counts as finished at this percentage."
          value={value.completedThreshold}
          min={80}
          max={99}
          step={1}
          format={(next) => `${next}%`}
          onChange={(next) => onChange({ ...value, completedThreshold: next })}
        />
      </SettingsGroup>

      <EngineStatusCard />
    </div>
  );
}
