import { Check, Play } from 'lucide-react';
import type { Settings } from '@/types/api';
import { cn } from '@/lib/utils';
import { SelectInput, SettingRow } from '@/components/ui/Field';
import { Toggle } from '@/components/ui/Toggle';
import { withCurrent, type LabeledOption } from './constants';
import { SectionHeading, SettingsGroup } from './parts';

const ACCENT_PRESETS = ['#E50914', '#F6121D', '#F5A524', '#8B5CF6', '#3B82F6', '#10B981', '#EC4899'];
const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

const THEMES = [
  {
    value: 'dark',
    name: 'Dark',
    description: 'Default charcoal ink (#080808) with soft cards.',
    background: '#080808',
    card: '#181818',
  },
  {
    value: 'black',
    name: 'Midnight black',
    description: 'True black OLED background for dark rooms.',
    background: '#000000',
    card: '#151515',
  },
];

const POSTER_SIZES = [
  { value: 'sm', label: 'Small', sample: 'h-12 w-8' },
  { value: 'md', label: 'Medium', sample: 'h-16 w-11' },
  { value: 'lg', label: 'Large', sample: 'h-20 w-14' },
];

const TV_MODE_OPTIONS: LabeledOption[] = [
  { value: 'auto', label: 'Auto (detect TV devices)' },
  { value: 'on', label: 'On' },
  { value: 'off', label: 'Off' },
];

export function AppearanceSection({
  value,
  onChange,
}: {
  value: Settings['appearance'];
  onChange: (next: Settings['appearance']) => void;
}) {
  const accent = HEX_COLOR.test(value.accentColor) ? value.accentColor : '#E50914';

  return (
    <div className="space-y-5">
      <SectionHeading
        title="Appearance"
        description="Theme, accent color, poster density and motion. Changes preview live before you save."
      />

      <SettingsGroup
        title="Theme"
        description="Pick the backdrop behind every row and panel."
        contentClassName="pt-4"
      >
        <div role="radiogroup" aria-label="Theme" className="grid gap-3 sm:grid-cols-2">
          {THEMES.map((theme) => {
            const active = value.theme === theme.value;
            return (
              <button
                key={theme.value}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => onChange({ ...value, theme: theme.value })}
                className={cn(
                  'flex items-center gap-3.5 rounded-xl border p-3 text-left transition-all duration-200',
                  active
                    ? 'border-brand/70 bg-brand/[0.06] ring-1 ring-brand/40'
                    : 'border-white/[0.08] bg-white/[0.02] hover:border-white/20 hover:bg-white/[0.04]',
                )}
              >
                <span
                  className="relative block h-16 w-24 shrink-0 overflow-hidden rounded-lg border border-white/10"
                  style={{ backgroundColor: theme.background }}
                  aria-hidden="true"
                >
                  <span className="absolute inset-x-2 top-2 h-1.5 rounded-sm bg-white/20" />
                  <span className="absolute inset-x-2 bottom-2 top-5 flex gap-1">
                    <span className="flex-1 rounded-sm" style={{ backgroundColor: theme.card }} />
                    <span className="flex-1 rounded-sm" style={{ backgroundColor: theme.card }} />
                  </span>
                  <span
                    className="absolute bottom-2.5 left-2.5 h-1.5 w-7 rounded-full"
                    style={{ backgroundColor: accent }}
                  />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center justify-between gap-2">
                    <span className="font-display text-sm font-bold text-white">{theme.name}</span>
                    {active ? (
                      <span className="inline-flex h-4 w-4 items-center justify-center rounded-full bg-brand text-white">
                        <Check className="h-2.5 w-2.5" strokeWidth={3} aria-hidden />
                      </span>
                    ) : null}
                  </span>
                  <span className="mt-1 block text-xs leading-relaxed text-copy-secondary">
                    {theme.description}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Accent color"
        description="Used for primary actions, focus rings and progress bars."
        contentClassName="space-y-4 pt-4"
      >
        <div className="flex flex-wrap items-center gap-2.5">
          {ACCENT_PRESETS.map((color) => {
            const selected = color.toLowerCase() === accent.toLowerCase();
            return (
              <button
                key={color}
                type="button"
                aria-label={`Accent color ${color}`}
                aria-pressed={selected}
                title={color}
                onClick={() => onChange({ ...value, accentColor: color })}
                className={cn(
                  'inline-flex h-9 w-9 items-center justify-center rounded-full border transition-transform duration-200 hover:scale-105',
                  selected
                    ? 'border-white ring-2 ring-white/80 ring-offset-2 ring-offset-ink-card'
                    : 'border-white/15',
                )}
                style={{ backgroundColor: color }}
              >
                {selected ? (
                  <Check
                    className="h-4 w-4 text-white drop-shadow-[0_1px_2px_rgba(0,0,0,0.65)]"
                    strokeWidth={3}
                    aria-hidden
                  />
                ) : null}
              </button>
            );
          })}
          <label className="inline-flex items-center gap-2.5 rounded-full border border-white/[0.1] bg-white/[0.03] py-1 pl-1.5 pr-3.5">
            <input
              type="color"
              value={accent}
              onChange={(event) => onChange({ ...value, accentColor: event.target.value })}
              aria-label="Custom accent color"
              className="h-7 w-8 cursor-pointer rounded-full border-0 bg-transparent p-0"
            />
            <span className="font-mono text-xs uppercase text-copy-secondary">{accent}</span>
          </label>
        </div>

        <div className="rounded-lg border border-white/[0.07] bg-black/30 p-3.5">
          <p className="text-[0.66rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">
            Live preview
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <span
              className="inline-flex h-9 items-center gap-2 rounded-md px-3.5 text-sm font-semibold text-white shadow-[0_10px_30px_-12px_rgba(0,0,0,0.8)]"
              style={{ backgroundColor: accent }}
            >
              <Play className="h-3.5 w-3.5 fill-current" aria-hidden />
              Play
            </span>
            <div className="h-1.5 min-w-[120px] flex-1 overflow-hidden rounded-full bg-white/15">
              <div className="h-full w-2/3 rounded-full" style={{ backgroundColor: accent }} />
            </div>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Poster size"
        description="Scales the minimum poster width across rows and grids."
        contentClassName="pt-4"
      >
        <div role="radiogroup" aria-label="Poster size" className="grid grid-cols-3 gap-2">
          {POSTER_SIZES.map((size) => {
            const active = value.posterSize === size.value;
            return (
              <button
                key={size.value}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => onChange({ ...value, posterSize: size.value })}
                className={cn(
                  'flex flex-col items-center gap-2 rounded-lg border px-3 pb-3 pt-4 transition-all duration-200',
                  active
                    ? 'border-brand/70 bg-brand/[0.06] text-white ring-1 ring-brand/40'
                    : 'border-white/[0.08] bg-white/[0.02] text-copy-secondary hover:border-white/20 hover:bg-white/[0.04]',
                )}
              >
                <span className="flex h-20 items-end justify-center" aria-hidden="true">
                  <span
                    className={cn(
                      'rounded-md border border-white/15 bg-gradient-to-b from-white/25 to-white/[0.04] shadow-sm',
                      size.sample,
                    )}
                  />
                </span>
                <span className="text-xs font-semibold">{size.label}</span>
              </button>
            );
          })}
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Motion, TV & cards"
        contentClassName="divide-y divide-white/[0.06]"
      >
        <SettingRow
          title="Reduce motion"
          description="Minimise hover scaling, parallax and animated transitions."
        >
          <Toggle
            checked={value.reduceMotion}
            onChange={(next) => onChange({ ...value, reduceMotion: next })}
            label="Reduce motion"
          />
        </SettingRow>
        <div className="py-3.5">
          <SelectInput
            label="TV mode"
            hint="Auto follows TV user agents and respects ?tv=1 in the URL. On forces the 10-foot layout and D-pad navigation everywhere."
            value={value.tvMode}
            options={withCurrent(TV_MODE_OPTIONS, value.tvMode)}
            onChange={(event) => onChange({ ...value, tvMode: event.target.value })}
            className="max-w-xs"
          />
        </div>
        <SettingRow
          title="Show titles on cards"
          description="Display the title and metadata under posters. Turn off for artwork-only rows."
        >
          <Toggle
            checked={value.showTitlesOnCards}
            onChange={(next) => onChange({ ...value, showTitlesOnCards: next })}
            label="Show titles on cards"
          />
        </SettingRow>
      </SettingsGroup>
    </div>
  );
}
