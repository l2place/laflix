import { useMemo, useState } from 'react';
import { AlertTriangle, Check, Plus, X } from 'lucide-react';
import { errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/Button';
import { SelectInput, TextInput } from '@/components/ui/Field';
import { Modal } from '@/components/ui/Modal';
import { InlineNotice } from '@/components/ui/States';
import { Toggle } from '@/components/ui/Toggle';
import type { InstalledAddon } from '@/types/api';
import {
  coerceFieldValue,
  manifestResourceNames,
  normalizeConfigFields,
  stringifyConfigValue,
  type NormalizedConfigField,
} from './addonUtils';
import { useUpdateAddon } from './useAddonActions';

interface ExtraConfigRow {
  key: string;
  value: string;
}

type ResourceMode = 'all' | 'selected';

function textValue(value: string | boolean | undefined): string {
  return typeof value === 'string' ? value : value === undefined ? '' : String(value);
}

function buildInitialValues(
  fields: NormalizedConfigField[],
  config: Record<string, unknown>,
): Record<string, string | boolean> {
  const out: Record<string, string | boolean> = {};
  for (const field of fields) {
    const hasStored = Object.prototype.hasOwnProperty.call(config, field.key);
    const raw = hasStored ? config[field.key] : undefined;
    out[field.key] = raw === undefined || raw === null ? field.defaultValue : coerceFieldValue(field, raw);
  }
  return out;
}

function selectOptionsFor(field: NormalizedConfigField, current: string): { value: string; label: string }[] {
  const values = [...field.options];
  if (current && !values.includes(current)) values.unshift(current);
  if (values.length === 0) return [{ value: '', label: 'Default' }];
  return values.map((value) => ({ value, label: value }));
}

/**
 * Permissions + configuration editor for one installed add-on. Mounted with a
 * `key` per add-on so opening the dialog always starts from fresh server state.
 */
export function ConfigureAddonModal({
  addon,
  open,
  onClose,
}: {
  addon: InstalledAddon;
  open: boolean;
  onClose: () => void;
}) {
  const resourceNames = useMemo(
    () => manifestResourceNames(addon.manifest),
    [addon.manifest],
  );
  const fields = useMemo(() => normalizeConfigFields(addon.manifest?.config), [addon.manifest]);
  const fieldKeys = useMemo(() => new Set(fields.map((field) => field.key)), [fields]);

  const initialAllowed = addon.permissions?.allowedResources ?? [];
  const initialSelected = useMemo(
    () => resourceNames.filter((name) => initialAllowed.includes(name)),
    [resourceNames, initialAllowed],
  );

  const [network, setNetwork] = useState(addon.permissions?.network !== false);
  const [resourceMode, setResourceMode] = useState<ResourceMode>(() =>
    initialAllowed.length > 0 && initialSelected.length > 0 ? 'selected' : 'all',
  );
  const [selectedResources, setSelectedResources] = useState<string[]>(initialSelected);
  const [values, setValues] = useState<Record<string, string | boolean>>(() =>
    buildInitialValues(fields, addon.config ?? {}),
  );
  const [extraRows, setExtraRows] = useState<ExtraConfigRow[]>(() =>
    Object.entries(addon.config ?? {})
      .filter(([key]) => !fieldKeys.has(key))
      .map(([key, value]) => ({ key, value: stringifyConfigValue(value) })),
  );
  const [formError, setFormError] = useState<string | null>(null);

  const update = useUpdateAddon({
    silentError: true,
    onSuccess: () => onClose(),
    onError: (err) => setFormError(errorMessage(err)),
  });

  const toggleResource = (name: string) => {
    setSelectedResources((prev) =>
      prev.includes(name) ? prev.filter((entry) => entry !== name) : [...prev, name],
    );
    setFormError(null);
  };

  const chooseMode = (mode: ResourceMode) => {
    setResourceMode(mode);
    setFormError(null);
    if (mode === 'selected' && selectedResources.length === 0 && resourceNames.length > 0) {
      // Starting from "all" → preselect every declared resource so the user
      // only has to untick what should be blocked.
      setSelectedResources([...resourceNames]);
    }
  };

  const updateExtraRow = (index: number, patch: Partial<ExtraConfigRow>) => {
    setExtraRows((prev) =>
      prev.map((row, rowIndex) => (rowIndex === index ? { ...row, ...patch } : row)),
    );
    setFormError(null);
  };

  const removeExtraRow = (index: number) => {
    setExtraRows((prev) => prev.filter((_, rowIndex) => rowIndex !== index));
  };

  const addExtraRow = () => {
    setExtraRows((prev) => [...prev, { key: '', value: '' }]);
  };

  const handleSave = () => {
    if (resourceMode === 'selected' && resourceNames.length > 0 && selectedResources.length === 0) {
      setFormError('Select at least one resource, or allow all declared resources.');
      return;
    }

    const config: Record<string, unknown> = {};
    for (const field of fields) {
      const value = values[field.key];
      if (field.type === 'boolean') {
        config[field.key] = Boolean(value);
      } else {
        config[field.key] = textValue(value ?? field.defaultValue);
      }
    }

    const seenKeys = new Set(fieldKeys);
    for (const row of extraRows) {
      const key = row.key.trim();
      if (!key && row.value.trim() === '') continue;
      if (!key) {
        setFormError('Every custom config field needs a key.');
        return;
      }
      if (seenKeys.has(key)) {
        setFormError(`Duplicate config key "${key}".`);
        return;
      }
      seenKeys.add(key);
      config[key] = row.value;
    }

    setFormError(null);
    const allowedResources =
      resourceMode === 'all' || resourceNames.length === 0
        ? []
        : resourceNames.filter((name) => selectedResources.includes(name));

    update.mutate({
      id: addon.id,
      patch: {
        permissions: { network, allowedResources },
        config,
      },
      successMessage: `${addon.name} saved`,
    });
  };

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!update.isPending) onClose();
      }}
      title={`Configure ${addon.name}`}
      description="Choose what this add-on may reach and edit the settings LAFLIX stores for it."
      size="lg"
      footer={
        <>
          <Button variant="secondary" disabled={update.isPending} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            loading={update.isPending}
            icon={<Check className="h-4 w-4" aria-hidden="true" />}
            onClick={handleSave}
          >
            Save changes
          </Button>
        </>
      }
    >
      <div className="space-y-5 pb-1">
        {/* Permissions */}
        <section className="rounded-xl border border-white/[0.07] bg-white/[0.02] p-4 sm:p-5">
          <h3 className="text-[0.7rem] font-semibold uppercase tracking-[0.18em] text-copy-muted">
            Permissions
          </h3>

          <div className="mt-3 flex items-start justify-between gap-4">
            <div className="min-w-0">
              <p className="text-sm font-medium text-white">Network access</p>
              <p className="mt-0.5 text-xs leading-relaxed text-copy-secondary">
                Allow LAFLIX to fetch manifests and resources from this add-on over HTTP.
              </p>
            </div>
            <Toggle
              checked={network}
              onChange={(next) => setNetwork(next)}
              label="Network access"
              className="mt-0.5"
            />
          </div>
          {!network ? (
            <InlineNotice tone="warning" className="mt-3 py-2 text-xs">
              <AlertTriangle className="mt-px h-4 w-4 shrink-0" aria-hidden="true" />
              <span className="min-w-0 leading-relaxed">
                Turning network access off prevents all requests to this add-on and disables it.
              </span>
            </InlineNotice>
          ) : null}

          <div className="my-4 h-px bg-white/[0.06]" />

          <div>
            <p className="text-sm font-medium text-white">Allowed resources</p>
            <p className="mt-0.5 text-xs leading-relaxed text-copy-secondary">
              Restrict which Stremio resource endpoints LAFLIX may call on this add-on.
            </p>

            {resourceNames.length === 0 ? (
              <p className="mt-3 text-xs text-copy-muted">
                This add-on does not declare any resources in its manifest.
              </p>
            ) : (
              <div className="mt-3 space-y-2">
                <label
                  className={cn(
                    'flex cursor-pointer items-start gap-3 rounded-lg border px-3.5 py-3 transition-colors',
                    resourceMode === 'all'
                      ? 'border-white/20 bg-white/[0.05]'
                      : 'border-white/[0.06] bg-black/20 hover:border-white/[0.14]',
                  )}
                >
                  <input
                    type="radio"
                    name="addon-resource-mode"
                    className="mt-0.5 h-4 w-4 accent-brand"
                    checked={resourceMode === 'all'}
                    onChange={() => chooseMode('all')}
                  />
                  <span className="min-w-0">
                    <span className="block text-sm font-medium text-white">
                      All declared resources
                    </span>
                    <span className="mt-0.5 block break-words text-xs text-copy-muted">
                      Currently allows: {resourceNames.join(', ')}
                    </span>
                  </span>
                </label>

                <label
                  className={cn(
                    'flex cursor-pointer items-start gap-3 rounded-lg border px-3.5 py-3 transition-colors',
                    resourceMode === 'selected'
                      ? 'border-white/20 bg-white/[0.05]'
                      : 'border-white/[0.06] bg-black/20 hover:border-white/[0.14]',
                  )}
                >
                  <input
                    type="radio"
                    name="addon-resource-mode"
                    className="mt-0.5 h-4 w-4 accent-brand"
                    checked={resourceMode === 'selected'}
                    onChange={() => chooseMode('selected')}
                  />
                  <span className="min-w-0">
                    <span className="block text-sm font-medium text-white">Selected resources</span>
                    <span className="mt-0.5 block text-xs text-copy-muted">
                      Pick at least one resource to permit.
                    </span>
                  </span>
                </label>

                {resourceMode === 'selected' ? (
                  <div className="grid gap-2 pt-1 sm:grid-cols-2">
                    {resourceNames.map((name) => {
                      const checked = selectedResources.includes(name);
                      return (
                        <label
                          key={name}
                          className={cn(
                            'flex cursor-pointer items-center gap-2.5 rounded-lg border px-3 py-2.5 text-sm transition-colors',
                            checked
                              ? 'border-white/20 bg-white/[0.06] text-white'
                              : 'border-white/[0.06] bg-black/20 text-copy-secondary hover:border-white/[0.14]',
                          )}
                        >
                          <input
                            type="checkbox"
                            className="h-4 w-4 accent-brand"
                            checked={checked}
                            onChange={() => toggleResource(name)}
                          />
                          <span className="font-mono text-xs">{name}</span>
                        </label>
                      );
                    })}
                  </div>
                ) : null}
              </div>
            )}
          </div>
        </section>

        {/* Configuration */}
        <section className="rounded-xl border border-white/[0.07] bg-white/[0.02] p-4 sm:p-5">
          <div className="flex items-center justify-between gap-3">
            <h3 className="text-[0.7rem] font-semibold uppercase tracking-[0.18em] text-copy-muted">
              Configuration
            </h3>
            <Button
              variant="ghost"
              size="sm"
              icon={<Plus className="h-3.5 w-3.5" aria-hidden="true" />}
              onClick={addExtraRow}
            >
              Add field
            </Button>
          </div>

          {fields.length === 0 && extraRows.length === 0 ? (
            <p className="mt-2 text-xs leading-relaxed text-copy-secondary">
              This add-on did not declare configuration fields. If its manifest expects settings,
              add key/value entries with Add field.
            </p>
          ) : null}

          {fields.length > 0 ? (
            <div className="mt-3 space-y-3.5">
              {fields.map((field) => {
                if (field.type === 'boolean') {
                  return (
                    <div
                      key={field.key}
                      className="flex items-center justify-between gap-4 rounded-lg border border-white/[0.06] bg-black/20 px-3.5 py-3"
                    >
                      <div className="min-w-0">
                        <p className="text-sm font-medium text-white">{field.title}</p>
                        <p className="mt-0.5 font-mono text-[0.68rem] text-copy-muted">{field.key}</p>
                      </div>
                      <Toggle
                        checked={Boolean(values[field.key])}
                        onChange={(next) => {
                          setValues((prev) => ({ ...prev, [field.key]: next }));
                          setFormError(null);
                        }}
                        label={field.title}
                      />
                    </div>
                  );
                }

                const current = textValue(values[field.key]);

                if (field.type === 'select') {
                  return (
                    <SelectInput
                      key={field.key}
                      label={field.title}
                      hint={`Manifest key: ${field.key}`}
                      options={selectOptionsFor(field, current)}
                      value={current}
                      onChange={(event) => {
                        const next = event.target.value;
                        setValues((prev) => ({ ...prev, [field.key]: next }));
                        setFormError(null);
                      }}
                    />
                  );
                }

                return (
                  <TextInput
                    key={field.key}
                    label={field.title}
                    hint={`Manifest key: ${field.key}`}
                    value={current}
                    placeholder={typeof field.defaultValue === 'string' ? field.defaultValue : undefined}
                    onChange={(event) => {
                      const next = event.target.value;
                      setValues((prev) => ({ ...prev, [field.key]: next }));
                      setFormError(null);
                    }}
                  />
                );
              })}
            </div>
          ) : null}

          {extraRows.length > 0 ? (
            <div className={cn('space-y-2', fields.length > 0 ? 'mt-4' : 'mt-3')}>
              {fields.length > 0 ? (
                <p className="text-xs font-medium text-copy-secondary">Stored custom fields</p>
              ) : null}
              {extraRows.map((row, index) => (
                <div key={index} className="flex items-center gap-2">
                  <TextInput
                    value={row.key}
                    placeholder="key"
                    aria-label={`Config key ${index + 1}`}
                    className="min-w-0 flex-1 font-mono text-xs"
                    onChange={(event) => updateExtraRow(index, { key: event.target.value })}
                  />
                  <TextInput
                    value={row.value}
                    placeholder="value"
                    aria-label={`Config value ${index + 1}`}
                    className="min-w-0 flex-[1.4]"
                    onChange={(event) => updateExtraRow(index, { value: event.target.value })}
                  />
                  <Button
                    variant="ghost"
                    size="sm"
                    className="shrink-0 px-2"
                    aria-label={`Remove config field ${row.key || index + 1}`}
                    icon={<X className="h-3.5 w-3.5" aria-hidden="true" />}
                    onClick={() => removeExtraRow(index)}
                  />
                </div>
              ))}
            </div>
          ) : null}
        </section>

        {formError ? (
          <InlineNotice tone="error" className="py-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
            <span className="min-w-0 break-words">{formError}</span>
          </InlineNotice>
        ) : null}
      </div>
    </Modal>
  );
}
