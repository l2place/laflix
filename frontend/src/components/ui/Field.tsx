import { forwardRef, useId, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export function Field({
  label,
  hint,
  htmlFor,
  children,
  className,
}: {
  label: ReactNode;
  hint?: ReactNode;
  htmlFor?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn('space-y-1.5', className)}>
      <label htmlFor={htmlFor} className="block text-[0.82rem] font-medium text-copy-secondary">
        {label}
      </label>
      {children}
      {hint ? <p className="text-xs leading-relaxed text-copy-muted">{hint}</p> : null}
    </div>
  );
}

export interface TextInputProps extends InputHTMLAttributes<HTMLInputElement> {
  label?: string;
  hint?: string;
  error?: string | null;
  leading?: ReactNode;
  trailing?: ReactNode;
}

export const TextInput = forwardRef<HTMLInputElement, TextInputProps>(function TextInput(
  { label, hint, error, leading, trailing, className, id, ...props },
  ref,
) {
  const autoId = useId();
  const inputId = id ?? autoId;
  return (
    <Field label={label ?? ''} hint={hint} htmlFor={inputId} className={label ? undefined : '[&>label]:hidden'}>
      <div className="relative">
        {leading ? (
          <span className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-copy-muted">{leading}</span>
        ) : null}
        <input
          ref={ref}
          id={inputId}
          className={cn(
            'input-base h-10',
            leading && 'pl-9',
            trailing && 'pr-10',
            error && 'border-brand/60 focus:border-brand',
            className,
          )}
          aria-invalid={error ? true : undefined}
          {...props}
        />
        {trailing ? <span className="absolute right-2.5 top-1/2 -translate-y-1/2">{trailing}</span> : null}
      </div>
      {error ? <p className="text-xs text-[#ff6b72]">{error}</p> : null}
    </Field>
  );
});

export interface SelectInputProps extends SelectHTMLAttributes<HTMLSelectElement> {
  label?: string;
  hint?: string;
  options: { value: string; label: string; disabled?: boolean }[];
}

export function SelectInput({ label, hint, options, className, id, ...props }: SelectInputProps) {
  const autoId = useId();
  const selectId = id ?? autoId;
  return (
    <Field label={label ?? ''} hint={hint} htmlFor={selectId} className={label ? undefined : '[&>label]:hidden'}>
      <select
        id={selectId}
        className={cn(
          'input-base h-10 appearance-none bg-[length:14px] bg-[right_0.75rem_center] bg-no-repeat pr-9',
          "bg-[url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23A1A1AA' stroke-width='2'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E\")]",
          className,
        )}
        {...props}
      >
        {options.map((opt) => (
          <option key={opt.value} value={opt.value} disabled={opt.disabled} className="bg-ink-soft text-white">
            {opt.label}
          </option>
        ))}
      </select>
    </Field>
  );
}

/** Settings row: label + description on the left, control on the right. */
export function SettingRow({
  title,
  description,
  children,
  className,
}: {
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn('flex items-center justify-between gap-4 py-3.5', className)}>
      <div className="min-w-0">
        <p className="text-sm font-medium text-white">{title}</p>
        {description ? <p className="mt-0.5 text-xs leading-relaxed text-copy-secondary">{description}</p> : null}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}
