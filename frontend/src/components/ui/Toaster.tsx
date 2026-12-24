import { AnimatePresence, motion } from 'framer-motion';
import { CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { useUiStore } from '@/stores/uiStore';
import { cn } from '@/lib/utils';

export function Toaster({ placement = 'bottom-right' }: { placement?: 'bottom-right' | 'top-center' } = {}) {
  const toasts = useUiStore((s) => s.toasts);
  const dismiss = useUiStore((s) => s.dismissToast);

  return (
    <div
      className={
        placement === 'top-center'
          ? 'pointer-events-none fixed inset-x-0 top-20 z-[200] flex flex-col items-center gap-2 px-4'
          : 'pointer-events-none fixed inset-x-0 bottom-20 z-[200] flex flex-col items-center gap-2 px-4 sm:bottom-6 sm:items-end sm:px-6'
      }
    >
      <AnimatePresence initial={false}>
        {toasts.map((toast) => {
          const Icon = toast.tone === 'success' ? CheckCircle2 : toast.tone === 'error' ? XCircle : Info;
          return (
            <motion.div
              key={toast.id}
              layout
              initial={{ opacity: 0, y: 16, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.97 }}
              transition={{ duration: 0.2 }}
              className="glass-panel pointer-events-auto flex max-w-sm items-start gap-3 rounded-xl px-4 py-3 shadow-lift"
              role="status"
            >
              <Icon
                className={cn(
                  'mt-0.5 h-4 w-4 shrink-0',
                  toast.tone === 'success' ? 'text-success' : toast.tone === 'error' ? 'text-[#ff6b72]' : 'text-copy-secondary',
                )}
              />
              <p className="text-sm leading-snug text-white">{toast.message}</p>
              <button
                type="button"
                onClick={() => dismiss(toast.id)}
                className="-mr-1 -mt-1 rounded-full p-1 text-copy-muted transition-colors hover:bg-white/10 hover:text-white"
                aria-label="Dismiss notification"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
