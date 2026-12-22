import { cn } from '@/lib/utils';

/**
 * LAFLIX brand mark + custom-drawn wordmark.
 *
 * The mark is a red tile holding a heavy custom "L" with a forward play-cut in
 * the upper corner. The wordmark is a set of hand-built geometric glyphs (not
 * a font) with a leaning "I" that carries the brand red in the white variant.
 */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 56 56" className={cn('h-8 w-8 shrink-0', className)} role="img" aria-label="LAFLIX mark">
      <rect width="56" height="56" rx="13" fill="#E50914" />
      <path d="M15 11h12v22h17v12H15V11Z" fill="#fff" />
      <path d="M34.5 11H46v11.5L34.5 11Z" fill="#fff" fillOpacity="0.92" />
      <rect x="15" y="11" width="12" height="3.2" fill="#fff" fillOpacity="0.35" />
    </svg>
  );
}

export function LogoWordmark({
  tone = 'white',
  className,
}: {
  tone?: 'white' | 'red';
  className?: string;
}) {
  const letterFill = 'currentColor';
  const accentFill = tone === 'white' ? 'var(--accent)' : 'currentColor';
  return (
    <svg
      viewBox="0 0 187 40"
      className={cn('h-5 w-auto shrink-0', tone === 'red' ? 'text-brand' : 'text-white', className)}
      role="img"
      aria-label="LAFLIX"
    >
      {/* L */}
      <path d="M0 2h11v26h15v10H0V2Z" fill={letterFill} />
      {/* A — custom apex, tight aperture, no floating crossbar */}
      <path
        d="M32 38 42 2h10l10 36H50.9l-1.5-5.6h-4.8L43.1 38H32Zm14.6-13.4h1.6L47 13.5l-1.4 11.1Z"
        fill={letterFill}
        fillRule="evenodd"
      />
      {/* F */}
      <path d="M68 2h25v10H79v5h12v9H79v12H68V2Z" fill={letterFill} />
      {/* L */}
      <path d="M99 2h11v26h15v10H99V2Z" fill={letterFill} />
      {/* I — leaning bar carrying the brand red */}
      <path d="M132.5 2H144l-3 36h-11.5l3-36Z" fill={accentFill} />
      {/* X */}
      <path
        d="M149.5 2H162l5.5 10.5L173 2h13l-10 18.2L186.5 38H173.5l-5.5-10.2L162.5 38H149l10.8-17.8L149.5 2Z"
        fill={letterFill}
      />
    </svg>
  );
}

export function Logo({
  variant = 'full',
  tone = 'white',
  className,
  markClassName,
  wordmarkClassName,
}: {
  variant?: 'full' | 'mark';
  tone?: 'white' | 'red';
  className?: string;
  markClassName?: string;
  wordmarkClassName?: string;
}) {
  return (
    <span className={cn('inline-flex select-none items-center gap-2.5', className)} aria-label="LAFLIX">
      <LogoMark className={markClassName} />
      {variant === 'full' ? <LogoWordmark tone={tone} className={wordmarkClassName} /> : null}
    </span>
  );
}
