import { SelectInput, SettingRow } from '@/components/ui/Field';
import { Toggle } from '@/components/ui/Toggle';
import type { Settings } from '@/types/api';
import { LANGUAGES, withCurrent, type LabeledOption } from './constants';
import { SectionHeading, SettingsGroup } from './parts';

const DEFAULT_PAGE_OPTIONS: LabeledOption[] = [
  { value: 'home', label: 'Home (/)' },
  { value: 'discover', label: 'Discover (/discover)' },
  { value: 'library', label: 'Library (/library)' },
];

const STARTUP_OPTIONS: LabeledOption[] = [
  { value: 'home', label: 'Open Home' },
  { value: 'restore_last', label: 'Restore last session' },
];

export function GeneralSection({
  value,
  onChange,
}: {
  value: Settings['general'];
  onChange: (next: Settings['general']) => void;
}) {
  return (
    <div className="space-y-5">
      <SectionHeading title="General" description="Language, start screen and session behaviour." />

      <SettingsGroup
        title="Language"
        description="Used for metadata requests where the backend supports it."
        contentClassName="pt-4"
      >
        <SelectInput
          label="Interface language"
          hint="Used for metadata requests where supported; interface copy ships in English."
          value={value.language}
          options={withCurrent(LANGUAGES, value.language)}
          onChange={(event) => onChange({ ...value, language: event.target.value })}
          className="max-w-sm"
        />
      </SettingsGroup>

      <SettingsGroup
        title="Startup & navigation"
        description="Choose where LAFLIX lands when it opens and whether to pick up where you left off."
        contentClassName="divide-y divide-white/[0.06]"
      >
        <div className="py-3.5">
          <SelectInput
            label="Default page"
            hint="Applies to the app's Home button and when startup opens the default page."
            value={value.defaultPage}
            options={withCurrent(DEFAULT_PAGE_OPTIONS, value.defaultPage)}
            onChange={(event) => onChange({ ...value, defaultPage: event.target.value })}
            className="max-w-sm"
          />
        </div>
        <div className="py-3.5">
          <SelectInput
            label="On startup"
            hint="Restore last session reopens the last page or title you had open."
            value={value.startupBehavior}
            options={withCurrent(STARTUP_OPTIONS, value.startupBehavior)}
            onChange={(event) => onChange({ ...value, startupBehavior: event.target.value })}
            className="max-w-sm"
          />
        </div>
        <SettingRow
          title="Resume last session"
          description="Reopen the last screen and playback position when LAFLIX starts."
        >
          <Toggle
            checked={value.resumeLastSession}
            onChange={(next) => onChange({ ...value, resumeLastSession: next })}
            label="Resume last session"
          />
        </SettingRow>
      </SettingsGroup>
    </div>
  );
}
