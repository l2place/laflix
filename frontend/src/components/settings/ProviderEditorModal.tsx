import { useId, useState, type FormEvent } from 'react';
import { Plus, Trash2, X } from 'lucide-react';
import type { ProviderRecord, ProviderUpsert } from '@/types/api';
import { Button } from '@/components/ui/Button';
import { Field, SelectInput, TextInput } from '@/components/ui/Field';
import { Modal } from '@/components/ui/Modal';
import { Toggle } from '@/components/ui/Toggle';
import { InlineNotice } from '@/components/ui/States';
import {
  MEDIA_TYPE_OPTIONS,
  QUALITY_OPTIONS,
  withCurrent,
  type LabeledOption,
} from './constants';
import {
  buildProviderUpsert,
  emptyEntry,
  initialProviderForm,
  type EntryDraft,
  type ProviderFormState,
} from './providerConfig';

const KIND_OPTIONS: LabeledOption[] = [
  { value: 'directUrl', label: 'Direct URL' },
  { value: 'localLibrary', label: 'Local library' },
];

const MODE_OPTIONS: LabeledOption[] = [
  { value: 'auto', label: 'Auto detect' },
  { value: 'http', label: 'HTTP' },
  { value: 'hls', label: 'HLS' },
  { value: 'dash', label: 'MPEG-DASH' },
];

export function ProviderEditorModal({
  provider,
  pending,
  onClose,
  onSubmit,
}: {
  provider: ProviderRecord | null;
  pending: boolean;
  onClose: () => void;
  onSubmit: (body: ProviderUpsert) => void;
}) {
  const formId = useId();
  const rootInputId = useId();
  const [form, setForm] = useState<ProviderFormState>(() => initialProviderForm(provider));
  const [error, setError] = useState<string | null>(null);
  const [rootInput, setRootInput] = useState('');
  const [rootError, setRootError] = useState<string | null>(null);

  const patch = (next: Partial<ProviderFormState>) => setForm((prev) => ({ ...prev, ...next }));

  const updateEntry = (index: number, next: Partial<EntryDraft>) => {
    setForm((prev) => ({
      ...prev,
      entries: prev.entries.map((entry, entryIndex) =>
        entryIndex === index ? { ...entry, ...next } : entry,
      ),
    }));
  };

  const addEntry = () => setForm((prev) => ({ ...prev, entries: [...prev.entries, emptyEntry()] }));

  const removeEntry = (index: number) => {
    setForm((prev) => ({ ...prev, entries: prev.entries.filter((_, entryIndex) => entryIndex !== index) }));
  };

  const addRoot = () => {
    const trimmed = rootInput.trim();
    if (!trimmed) {
      setRootError('Enter a folder path first.');
      return;
    }
    if (form.roots.some((root) => root.toLowerCase() === trimmed.toLowerCase())) {
      setRootError('That folder is already listed.');
      return;
    }
    patch({ roots: [...form.roots, trimmed] });
    setRootInput('');
    setRootError(null);
  };

  const removeRoot = (root: string) => {
    patch({ roots: form.roots.filter((item) => item !== root) });
    setRootError(null);
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const result = buildProviderUpsert(form, provider);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    setError(null);
    onSubmit(result.body);
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={provider ? 'Edit provider' : 'Add provider'}
      description="Providers resolve stream URLs or local media files directly, outside of add-ons."
      size="lg"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={pending}>
            Cancel
          </Button>
          <Button type="submit" form={formId} variant="primary" loading={pending}>
            {provider ? 'Save changes' : 'Add provider'}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-5" noValidate>
        {error ? <InlineNotice tone="error">{error}</InlineNotice> : null}

        <div className="grid gap-4 sm:grid-cols-2">
          <div className="sm:col-span-2">
            <TextInput
              label="Name"
              value={form.name}
              onChange={(event) => patch({ name: event.target.value })}
              placeholder="Living room media server"
            />
          </div>
          <SelectInput
            label="Type"
            value={form.kind}
            options={KIND_OPTIONS}
            onChange={(event) =>
              patch({ kind: event.target.value === 'localLibrary' ? 'localLibrary' : 'directUrl' })
            }
          />
          <TextInput
            label="Priority"
            type="number"
            step={1}
            inputMode="numeric"
            value={form.priority}
            onChange={(event) => patch({ priority: event.target.value })}
            hint="Higher values are tried first."
          />
          <div className="flex items-center justify-between gap-4 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3.5 py-2.5 sm:col-span-2">
            <div className="min-w-0">
              <p className="text-sm font-medium text-white">Enabled</p>
              <p className="mt-0.5 text-xs text-copy-muted">
                Disabled providers stay configured but are skipped when resolving sources.
              </p>
            </div>
            <Toggle
              checked={form.enabled}
              onChange={(next) => patch({ enabled: next })}
              label="Enabled"
            />
          </div>
        </div>

        {form.kind === 'directUrl' ? (
          <div className="space-y-4 border-t border-white/[0.07] pt-5">
            <TextInput
              label="URL template"
              value={form.urlTemplate}
              onChange={(event) => patch({ urlTemplate: event.target.value })}
              placeholder="https://example.test/movie/{imdb_id}.mp4"
              hint="Placeholders: {id}, {imdb_id}, {type}, {season}, {episode}, {title}"
            />
            <div className="grid gap-4 sm:grid-cols-3">
              <SelectInput
                label="Mode"
                value={form.mode}
                options={withCurrent(MODE_OPTIONS, form.mode)}
                onChange={(event) => patch({ mode: event.target.value })}
              />
              <SelectInput
                label="Quality"
                value={form.quality}
                options={withCurrent(QUALITY_OPTIONS, form.quality)}
                onChange={(event) => patch({ quality: event.target.value })}
              />
              <TextInput
                label="Language (optional)"
                value={form.language}
                onChange={(event) => patch({ language: event.target.value })}
                placeholder="en"
              />
            </div>

            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 className="text-sm font-semibold text-white">Per-title entries</h3>
                  <p className="mt-0.5 text-xs text-copy-muted">
                    Optional overrides for specific titles. Season and episode target series episodes.
                  </p>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  icon={<Plus className="h-3.5 w-3.5" aria-hidden />}
                  onClick={addEntry}
                >
                  Add entry
                </Button>
              </div>

              {form.entries.length === 0 ? (
                <p className="rounded-lg border border-dashed border-white/10 bg-white/[0.02] px-3.5 py-3 text-xs text-copy-muted">
                  No entries yet. The URL template above handles every title that matches its placeholders.
                </p>
              ) : (
                <div className="space-y-3">
                  {form.entries.map((entry, index) => (
                    <div
                      key={index}
                      className="rounded-lg border border-white/[0.07] bg-white/[0.02] p-3.5"
                    >
                      <div className="mb-3 flex items-center justify-between gap-3">
                        <p className="text-xs font-semibold uppercase tracking-[0.1em] text-copy-muted">
                          Entry {index + 1}
                        </p>
                        <button
                          type="button"
                          aria-label={`Remove entry ${index + 1}`}
                          onClick={() => removeEntry(index)}
                          className="inline-flex h-7 w-7 items-center justify-center rounded-full text-copy-muted transition-colors hover:bg-brand/15 hover:text-[#ff6b72]"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden />
                        </button>
                      </div>
                      <div className="grid gap-3 sm:grid-cols-2">
                        <TextInput
                          label="Match ID"
                          value={entry.matchId}
                          onChange={(event) => updateEntry(index, { matchId: event.target.value })}
                          placeholder="tt0816692"
                        />
                        <SelectInput
                          label="Media type"
                          value={entry.mediaType}
                          options={withCurrent(MEDIA_TYPE_OPTIONS, entry.mediaType)}
                          onChange={(event) => updateEntry(index, { mediaType: event.target.value })}
                        />
                        <TextInput
                          label="Season"
                          type="number"
                          min={0}
                          step={1}
                          value={entry.season}
                          onChange={(event) => updateEntry(index, { season: event.target.value })}
                          placeholder="Any"
                        />
                        <TextInput
                          label="Episode"
                          type="number"
                          min={0}
                          step={1}
                          value={entry.episode}
                          onChange={(event) => updateEntry(index, { episode: event.target.value })}
                          placeholder="Any"
                        />
                        <div className="sm:col-span-2">
                          <TextInput
                            label="URL"
                            value={entry.url}
                            onChange={(event) => updateEntry(index, { url: event.target.value })}
                            placeholder="https://example.test/movie/tt0816692.mp4"
                          />
                        </div>
                        <SelectInput
                          label="Quality"
                          value={entry.quality}
                          options={withCurrent(QUALITY_OPTIONS, entry.quality)}
                          onChange={(event) => updateEntry(index, { quality: event.target.value })}
                        />
                        <TextInput
                          label="Language"
                          value={entry.language}
                          onChange={(event) => updateEntry(index, { language: event.target.value })}
                          placeholder="en"
                        />
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        ) : (
          <div className="space-y-4 border-t border-white/[0.07] pt-5">
            <Field
              label="Library folders"
              htmlFor={rootInputId}
              hint="Use absolute folder paths. Missing folders are skipped when sources resolve."
            >
              <div className="space-y-3">
                {form.roots.length > 0 ? (
                  <div className="flex flex-wrap gap-2">
                    {form.roots.map((root) => (
                      <span
                        key={root}
                        className="inline-flex max-w-full items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.06] py-1 pl-3 pr-1 text-xs font-medium text-white"
                      >
                        <span className="max-w-[280px] truncate font-mono">{root}</span>
                        <button
                          type="button"
                          aria-label={`Remove folder ${root}`}
                          onClick={() => removeRoot(root)}
                          className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-copy-secondary transition-colors hover:bg-white/15 hover:text-white"
                        >
                          <X className="h-3 w-3" aria-hidden />
                        </button>
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="rounded-lg border border-dashed border-white/10 bg-white/[0.02] px-3.5 py-3 text-xs text-copy-muted">
                    No folders added yet. Add at least one absolute path to scan for media files.
                  </p>
                )}
                <div className="flex flex-col gap-2 sm:flex-row">
                  <input
                    id={rootInputId}
                    type="text"
                    value={rootInput}
                    onChange={(event) => {
                      setRootInput(event.target.value);
                      if (rootError) setRootError(null);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') {
                        event.preventDefault();
                        addRoot();
                      }
                    }}
                    placeholder="C:\Users\you\Movies or /media/movies"
                    aria-label="Add library folder"
                    className="input-base h-10 min-w-0 flex-1"
                  />
                  <Button
                    variant="secondary"
                    icon={<Plus className="h-3.5 w-3.5" aria-hidden />}
                    onClick={addRoot}
                  >
                    Add folder
                  </Button>
                </div>
                {rootError ? <p className="text-xs text-[#ff6b72]">{rootError}</p> : null}
              </div>
            </Field>
            <div className="flex items-center justify-between gap-4 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3.5 py-2.5">
              <div className="min-w-0">
                <p className="text-sm font-medium text-white">Scan subfolders</p>
                <p className="mt-0.5 text-xs text-copy-muted">
                  Recursively include media files inside nested folders.
                </p>
              </div>
              <Toggle
                checked={form.recursive}
                onChange={(next) => patch({ recursive: next })}
                label="Scan subfolders"
              />
            </div>
          </div>
        )}
      </form>
    </Modal>
  );
}
