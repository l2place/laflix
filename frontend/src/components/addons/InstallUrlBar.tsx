import { useState, type FormEvent } from 'react';
import { AlertTriangle, Link as LinkIcon, Puzzle } from 'lucide-react';
import { errorMessage } from '@/lib/api';
import { cn, isValidHttpUrl } from '@/lib/utils';
import { Button } from '@/components/ui/Button';
import { TextInput } from '@/components/ui/Field';
import { InlineNotice } from '@/components/ui/States';
import { useInstallAddon } from './useAddonActions';

/**
 * Manifest URL installer. Accepts a full manifest URL or an add-on root —
 * the backend normalises both and appends `/manifest.json` when missing.
 */
export function InstallUrlBar({
  className,
  autoFocus = false,
}: {
  className?: string;
  autoFocus?: boolean;
}) {
  const [url, setUrl] = useState('');
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [apiError, setApiError] = useState<string | null>(null);

  const install = useInstallAddon({
    silentError: true,
    onSuccess: () => {
      setUrl('');
      setFieldError(null);
      setApiError(null);
    },
    onError: (err) => setApiError(errorMessage(err)),
  });

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const trimmed = url.trim();
    if (!isValidHttpUrl(trimmed)) {
      setFieldError('Enter a valid http(s) manifest URL');
      setApiError(null);
      return;
    }
    setFieldError(null);
    setApiError(null);
    install.mutate(trimmed);
  };

  return (
    <div className={cn('space-y-2.5', className)}>
      <form
        onSubmit={handleSubmit}
        noValidate
        className="rounded-xl border border-white/[0.07] bg-ink-card/80 p-3 sm:p-4"
      >
        <div className="flex flex-col gap-2.5 sm:flex-row sm:items-start">
          <div className="min-w-0 flex-1">
            <TextInput
              leading={<LinkIcon className="h-4 w-4" aria-hidden="true" />}
              placeholder="https://example.com/manifest.json"
              value={url}
              onChange={(event) => {
                setUrl(event.target.value);
                if (fieldError) setFieldError(null);
                if (apiError) setApiError(null);
              }}
              error={fieldError}
              aria-label="Add-on manifest URL"
              autoFocus={autoFocus}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              inputMode="url"
              disabled={install.isPending}
            />
          </div>
          <Button
            type="submit"
            variant="primary"
            loading={install.isPending}
            icon={<Puzzle className="h-4 w-4" aria-hidden="true" />}
            className="shrink-0"
          >
            Install add-on
          </Button>
        </div>
        <p className="mt-2 text-xs leading-relaxed text-copy-muted">
          Paste a manifest URL or an add-on root URL — if{' '}
          <span className="font-mono text-copy-secondary">/manifest.json</span> is missing, LAFLIX
          appends it automatically.
        </p>
      </form>
      {apiError ? (
        <InlineNotice tone="error" className="py-2">
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
          <span className="min-w-0 break-words">{apiError}</span>
        </InlineNotice>
      ) : null}
    </div>
  );
}
