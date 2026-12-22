import { useState } from 'react';
import {
  ChevronDown,
  ChevronUp,
  GripVertical,
  LockKeyhole,
  Plus,
  RotateCcw,
  X,
} from 'lucide-react';
import type { Settings, SourceType } from '@/types/api';
import { SOURCE_TYPE_LABEL } from '@/lib/utils';
import { Button } from '@/components/ui/Button';
import { SelectInput, SettingRow, TextInput } from '@/components/ui/Field';
import { Toggle } from '@/components/ui/Toggle';
import { DEFAULT_SOURCE_PREFERENCES, withCurrent, type LabeledOption } from './constants';
import { SectionHeading, SettingsGroup } from './parts';
import { ProvidersPanel } from './ProvidersPanel';

const MAX_QUALITY_OPTIONS: LabeledOption[] = [
  { value: 'auto', label: 'Auto (no cap)' },
  { value: '2160p', label: '2160p (4K)' },
  { value: '1080p', label: '1080p' },
  { value: '720p', label: '720p' },
  { value: '480p', label: '480p' },
];

function sameOrder(a: SourceType[], b: SourceType[]): boolean {
  return a.length === b.length && a.every((item, index) => item === b[index]);
}

export function StreamingSection({
  value,
  onChange,
}: {
  value: Settings['streaming'];
  onChange: (next: Settings['streaming']) => void;
}) {
  const [languageInput, setLanguageInput] = useState('');
  const [languageError, setLanguageError] = useState<string | null>(null);

  const addLanguage = () => {
    const trimmed = languageInput.trim();
    if (!trimmed) {
      setLanguageError('Type a language code first.');
      return;
    }
    if (value.preferredLanguages.some((lang) => lang.toLowerCase() === trimmed.toLowerCase())) {
      setLanguageError('That language is already in the list.');
      return;
    }
    onChange({ ...value, preferredLanguages: [...value.preferredLanguages, trimmed] });
    setLanguageInput('');
    setLanguageError(null);
  };

  const removeLanguage = (lang: string) => {
    onChange({
      ...value,
      preferredLanguages: value.preferredLanguages.filter((item) => item !== lang),
    });
    setLanguageError(null);
  };

  const moveSource = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    const current = value.sourcePreferences[index];
    const swap = value.sourcePreferences[target];
    if (!current || !swap) return;
    const next = [...value.sourcePreferences];
    next[index] = swap;
    next[target] = current;
    onChange({ ...value, sourcePreferences: next });
  };

  const resetSources = () => {
    onChange({ ...value, sourcePreferences: [...DEFAULT_SOURCE_PREFERENCES] });
  };

  return (
    <div className="space-y-5">
      <SectionHeading
        title="Streaming"
        description="How LAFLIX picks sources, torrent limits and custom stream providers."
      />

      <SettingsGroup title="Source selection" contentClassName="divide-y divide-white/[0.06]">
        <SettingRow
          title="Auto-select source"
          description="Pick the highest-scoring source automatically when playback starts."
        >
          <Toggle
            checked={value.autoSelectSource}
            onChange={(next) => onChange({ ...value, autoSelectSource: next })}
            label="Auto-select source"
          />
        </SettingRow>
        <div className="py-3.5">
          <SelectInput
            label="Maximum quality"
            hint="Caps automatic selection. Manual source picks still show everything."
            value={value.maxQuality}
            options={withCurrent(MAX_QUALITY_OPTIONS, value.maxQuality)}
            onChange={(event) => onChange({ ...value, maxQuality: event.target.value })}
            className="max-w-sm"
          />
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Preferred languages"
        description="Ordered by priority for automatic audio and subtitle matching."
        contentClassName="space-y-3 pt-4"
      >
        {value.preferredLanguages.length === 0 ? (
          <p className="text-xs text-copy-muted">
            No preferred languages yet — add a language code such as en, es or ja.
          </p>
        ) : (
          <div className="flex flex-wrap gap-2">
            {value.preferredLanguages.map((lang) => (
              <span
                key={lang}
                className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.06] py-1 pl-3 pr-1 text-xs font-medium text-white"
              >
                {lang}
                <button
                  type="button"
                  aria-label={`Remove ${lang}`}
                  onClick={() => removeLanguage(lang)}
                  className="inline-flex h-5 w-5 items-center justify-center rounded-full text-copy-secondary transition-colors hover:bg-white/15 hover:text-white"
                >
                  <X className="h-3 w-3" aria-hidden />
                </button>
              </span>
            ))}
          </div>
        )}
        <div className="flex flex-col gap-2 sm:flex-row">
          <input
            type="text"
            value={languageInput}
            onChange={(event) => {
              setLanguageInput(event.target.value);
              if (languageError) setLanguageError(null);
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                addLanguage();
              }
            }}
            placeholder="Language code (en, es, ja…)"
            aria-label="Add preferred language"
            className="input-base h-10 min-w-0 flex-1 sm:max-w-xs"
          />
          <Button
            variant="secondary"
            icon={<Plus className="h-3.5 w-3.5" aria-hidden />}
            onClick={addLanguage}
          >
            Add
          </Button>
        </div>
        {languageError ? <p className="text-xs text-[#ff6b72]">{languageError}</p> : null}
      </SettingsGroup>

      <SettingsGroup
        title="Source priority"
        description="Highest first. Automatic selection prefers source types near the top."
        contentClassName="pt-4"
      >
        <ol className="space-y-1.5">
          {value.sourcePreferences.map((type, index) => {
            const isFirst = index === 0;
            const isLast = index === value.sourcePreferences.length - 1;
            return (
              <li
                key={type}
                className="flex items-center gap-2.5 rounded-lg border border-white/[0.06] bg-white/[0.02] px-2.5 py-2"
              >
                <GripVertical className="h-4 w-4 shrink-0 text-copy-muted" aria-hidden />
                <span className="w-5 shrink-0 font-mono text-[0.7rem] text-copy-muted">{index + 1}</span>
                <span className="min-w-0 flex-1 truncate text-sm font-medium text-white">
                  {SOURCE_TYPE_LABEL[type]}
                </span>
                <button
                  type="button"
                  aria-label={`Move ${SOURCE_TYPE_LABEL[type]} up`}
                  disabled={isFirst}
                  onClick={() => moveSource(index, -1)}
                  className="inline-flex h-7 w-7 items-center justify-center rounded-full border border-white/10 bg-white/[0.03] text-copy-secondary transition-colors hover:border-white/25 hover:bg-white/10 hover:text-white disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:border-white/10 disabled:hover:bg-white/[0.03] disabled:hover:text-copy-secondary"
                >
                  <ChevronUp className="h-4 w-4" aria-hidden />
                </button>
                <button
                  type="button"
                  aria-label={`Move ${SOURCE_TYPE_LABEL[type]} down`}
                  disabled={isLast}
                  onClick={() => moveSource(index, 1)}
                  className="inline-flex h-7 w-7 items-center justify-center rounded-full border border-white/10 bg-white/[0.03] text-copy-secondary transition-colors hover:border-white/25 hover:bg-white/10 hover:text-white disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:border-white/10 disabled:hover:bg-white/[0.03] disabled:hover:text-copy-secondary"
                >
                  <ChevronDown className="h-4 w-4" aria-hidden />
                </button>
              </li>
            );
          })}
        </ol>
        <div className="mt-3">
          <Button
            variant="ghost"
            size="sm"
            icon={<RotateCcw className="h-3.5 w-3.5" aria-hidden />}
            disabled={sameOrder(value.sourcePreferences, DEFAULT_SOURCE_PREFERENCES)}
            onClick={resetSources}
          >
            Reset to default order
          </Button>
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Torrent streaming"
        description="Local limits for the embedded torrent engine. Uploads are disabled by design."
        contentClassName="pt-4"
      >
        <div className="grid gap-5 sm:grid-cols-2">
          <div className="sm:col-span-2">
            <TextInput
              label="Download directory"
              value={value.torrentDownloadDir}
              onChange={(event) => onChange({ ...value, torrentDownloadDir: event.target.value })}
              placeholder="Default downloads folder"
              hint="Leave empty to use the default downloads directory."
            />
          </div>
          <TextInput
            label="Max download speed"
            type="number"
            min={0}
            step={64}
            inputMode="numeric"
            value={value.torrentMaxDownloadKbps ?? ''}
            onChange={(event) => {
              const raw = event.target.value;
              if (raw === '') {
                onChange({ ...value, torrentMaxDownloadKbps: null });
                return;
              }
              const parsed = Number(raw);
              if (Number.isFinite(parsed)) onChange({ ...value, torrentMaxDownloadKbps: parsed });
            }}
            placeholder="Unlimited"
            trailing={<span className="pointer-events-none whitespace-nowrap text-xs text-copy-muted">KiB/s</span>}
            className="pr-16"
            hint="Empty means unlimited. Minimum enforced cap is 64 KiB/s."
          />
          <TextInput
            label="Listen port"
            type="number"
            min={1024}
            max={65535}
            step={1}
            inputMode="numeric"
            value={value.torrentListenPort ?? ''}
            onChange={(event) => {
              const raw = event.target.value;
              if (raw === '') {
                onChange({ ...value, torrentListenPort: null });
                return;
              }
              const parsed = Number(raw);
              if (Number.isFinite(parsed)) onChange({ ...value, torrentListenPort: parsed });
            }}
            placeholder="Automatic"
            hint="1024–65535, or empty to let the OS pick a free port."
          />
          <TextInput
            label="Piece deadline"
            type="number"
            min={0}
            step={500}
            inputMode="numeric"
            value={value.torrentPieceDeadlineMs}
            onChange={(event) => {
              const raw = event.target.value;
              if (raw === '') return;
              const parsed = Number(raw);
              if (Number.isFinite(parsed)) onChange({ ...value, torrentPieceDeadlineMs: parsed });
            }}
            trailing={<span className="pointer-events-none text-xs text-copy-muted">ms</span>}
            className="pr-12"
            hint="How long to wait for a piece before asking another peer."
          />
          <TextInput
            label="Add-on timeout"
            type="number"
            min={5}
            step={1}
            inputMode="numeric"
            value={value.addonTimeoutSeconds}
            onChange={(event) => {
              const raw = event.target.value;
              if (raw === '') return;
              const parsed = Number(raw);
              if (Number.isFinite(parsed)) onChange({ ...value, addonTimeoutSeconds: parsed });
            }}
            trailing={<span className="pointer-events-none text-xs text-copy-muted">sec</span>}
            className="pr-12"
            hint="How long to wait for stream add-ons before giving up. Minimum 5 seconds."
          />
        </div>

        <div className="mt-5 flex items-start gap-3 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3.5 py-3">
          <LockKeyhole className="mt-0.5 h-4 w-4 shrink-0 text-copy-muted" aria-hidden />
          <div className="min-w-0">
            <p className="text-sm font-medium text-white">
              Uploads disabled — LAFLIX never seeds or uploads
            </p>
            <p className="mt-1 text-xs leading-relaxed text-copy-secondary">
              The upload cap is fixed at 0 KiB/s (torrentMaxUploadKbps = 0). Other peers cannot download from
              you.
            </p>
          </div>
        </div>

        <div className="mt-4 border-t border-white/[0.06]">
          <SettingRow
            title="Stop torrent after playback"
            description="Stop downloading and remove partial torrent data when playback ends."
          >
            <Toggle
              checked={value.torrentStopAfterPlayback}
              onChange={(next) => onChange({ ...value, torrentStopAfterPlayback: next })}
              label="Stop torrent after playback"
            />
          </SettingRow>
        </div>
      </SettingsGroup>

      <ProvidersPanel />
    </div>
  );
}
