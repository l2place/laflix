import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { Loader2 } from 'lucide-react';
import { cn } from '@/lib/utils';

type Variant = 'primary' | 'light' | 'secondary' | 'ghost' | 'outline' | 'danger';
type Size = 'sm' | 'md' | 'lg' | 'icon';

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  loading?: boolean;
  icon?: ReactNode;
}

const VARIANTS: Record<Variant, string> = {
  primary:
    'bg-brand text-white hover:bg-brand-hover shadow-[0_10px_30px_-12px_rgba(229,9,20,0.8)] active:scale-[0.98]',
  light: 'bg-white text-ink hover:bg-white/85 active:scale-[0.98]',
  secondary: 'bg-white/10 text-white hover:bg-white/[0.16] border border-white/10 active:scale-[0.98]',
  ghost: 'text-copy-secondary hover:text-white hover:bg-white/[0.07]',
  outline: 'border border-ink-line bg-transparent text-white hover:border-white/25 hover:bg-white/5',
  danger: 'bg-brand/15 text-[#ff6b72] border border-brand/30 hover:bg-brand/25',
};

const SIZES: Record<Size, string> = {
  sm: 'h-8 px-3 text-[0.8rem] gap-1.5 rounded-md',
  md: 'h-10 px-4 text-sm gap-2 rounded-md',
  lg: 'h-12 px-6 text-[0.95rem] gap-2.5 rounded-md',
  icon: 'h-10 w-10 p-0 rounded-full',
};

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { className, variant = 'secondary', size = 'md', loading = false, icon, children, disabled, type = 'button', ...props },
  ref,
) {
  return (
    <button
      ref={ref}
      type={type}
      disabled={disabled || loading}
      className={cn(
        'inline-flex select-none items-center justify-center whitespace-nowrap font-semibold tracking-[-0.005em] transition-all duration-200 disabled:pointer-events-none disabled:opacity-50',
        VARIANTS[variant],
        SIZES[size],
        className,
      )}
      {...props}
    >
      {loading ? <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> : icon}
      {children}
    </button>
  );
});
