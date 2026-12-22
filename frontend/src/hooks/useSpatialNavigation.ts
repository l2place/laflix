import { useEffect, useRef } from 'react';
import { useUiStore } from '@/stores/uiStore';

type Direction = 'up' | 'down' | 'left' | 'right';

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
  '[data-focusable="true"]',
].join(',');

function isVisible(el: HTMLElement): boolean {
  if (el.hasAttribute('disabled') || el.getAttribute('aria-hidden') === 'true') return false;
  const rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  const style = window.getComputedStyle(el);
  if (style.visibility === 'hidden' || style.display === 'none' || Number(style.opacity) === 0) return false;
  // Elements scrolled off-screen horizontally in a row are still valid targets
  // as long as they belong to the document flow; only reject display:none above.
  return true;
}

function getFocusable(): HTMLElement[] {
  const nodes = Array.from(document.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return nodes.filter(isVisible);
}

function focusElement(el: HTMLElement) {
  document.querySelectorAll<HTMLElement>('[data-focus-active="true"]').forEach((node) => {
    if (node !== el) node.removeAttribute('data-focus-active');
  });
  el.setAttribute('data-focus-active', 'true');
  el.focus({ preventScroll: true });
  const rect = el.getBoundingClientRect();
  const inHorizontalRow = el.closest('[data-row-scroller="true"]');
  if (inHorizontalRow) {
    // Horizontal rows handle their own centering in MediaRow via scrollIntoView.
    el.scrollIntoView({ block: 'nearest', inline: 'center', behavior: 'smooth' });
  } else if (rect.top < 72 || rect.bottom > window.innerHeight - 24) {
    el.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }
}

function pickNext(current: HTMLElement, direction: Direction, candidates: HTMLElement[]): HTMLElement | null {
  const origin = current.getBoundingClientRect();
  const cx = origin.left + origin.width / 2;
  const cy = origin.top + origin.height / 2;
  let best: { el: HTMLElement; score: number } | null = null;

  for (const candidate of candidates) {
    if (candidate === current) continue;
    // Do not jump into a modal unless the current focus is already inside it.
    const candidateModal = candidate.closest('[data-modal-open="true"]');
    const currentModal = current.closest('[data-modal-open="true"]');
    if (candidateModal && candidateModal !== currentModal) continue;
    if (currentModal && candidateModal !== currentModal && candidateModal !== null) continue;
    if (currentModal && !candidateModal) continue;

    const rect = candidate.getBoundingClientRect();
    const x = rect.left + rect.width / 2;
    const y = rect.top + rect.height / 2;
    const dx = x - cx;
    const dy = y - cy;

    let primary: number;
    let perpendicular: number;
    let valid: boolean;
    switch (direction) {
      case 'right': {
        valid = dx > 4 && Math.abs(dy) < Math.max(origin.height, rect.height) * 0.85 + 24;
        primary = dx - rect.width / 2;
        perpendicular = Math.abs(dy);
        break;
      }
      case 'left': {
        valid = dx < -4 && Math.abs(dy) < Math.max(origin.height, rect.height) * 0.85 + 24;
        primary = -dx - rect.width / 2;
        perpendicular = Math.abs(dy);
        break;
      }
      case 'down': {
        valid = dy > 4 && Math.abs(dx) < Math.max(origin.width, rect.width) * 0.9 + 40;
        primary = dy - rect.height / 2;
        perpendicular = Math.abs(dx);
        break;
      }
      case 'up': {
        valid = dy < -4 && Math.abs(dx) < Math.max(origin.width, rect.width) * 0.9 + 40;
        primary = -dy - rect.height / 2;
        perpendicular = Math.abs(dx);
        break;
      }
    }
    if (!valid || primary < -2) continue;
    const score = primary + perpendicular * 2.4;
    if (!best || score < best.score) best = { el: candidate, score };
  }
  return best?.el ?? null;
}

/**
 * TV / D-pad spatial navigation. Enabled when LAFLIX is in TV mode (user agent,
 * `?tv=1`, or the Appearance setting). Arrow keys move focus geometrically
 * between visible interactive elements; Enter/Space activate natively; Back
 * (Escape/Backspace) navigates back when focus is not in a text field.
 */
export function useSpatialNavigation() {
  const tvMode = useUiStore((s) => s.tvMode);
  const tvModeRef = useRef(tvMode);
  tvModeRef.current = tvMode;

  useEffect(() => {
    if (!tvMode) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase() ?? '';
      const isTextEntry = tag === 'input' || tag === 'textarea' || tag === 'select' || target?.isContentEditable === true;
      const modalOpen = document.querySelector('[data-modal-open="true"]') !== null;
      const key = event.key;

      if (key === 'Escape' || key === 'GoBack' || key === 'BrowserBack') {
        if (modalOpen) return; // modal's own handler closes it
        if (isTextEntry && tag !== 'select') {
          (target as HTMLInputElement).blur();
          return;
        }
        event.preventDefault();
        window.history.back();
        return;
      }

      const dirMap: Record<string, Direction> = {
        ArrowUp: 'up',
        ArrowDown: 'down',
        ArrowLeft: 'left',
        ArrowRight: 'right',
      };
      const dir = dirMap[key];
      if (!dir) return;

      if (isTextEntry) {
        // In search fields, let left/right move the caret; up/down leave the field.
        if (dir === 'left' || dir === 'right') return;
        const active = document.activeElement as HTMLElement | null;
        if (active && (tag === 'textarea' || (target as HTMLInputElement).type === 'text' || (target as HTMLInputElement).type === 'search')) {
          event.preventDefault();
          active.blur();
        }
      }

      const focusables = getFocusable();
      if (focusables.length === 0) return;
      let current = document.activeElement as HTMLElement | null;
      if (!current || !focusables.includes(current)) {
        event.preventDefault();
        focusElement(focusables[0] as HTMLElement);
        return;
      }
      const next = pickNext(current, dir, focusables);
      if (next) {
        event.preventDefault();
        focusElement(next);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tvMode]);
}
