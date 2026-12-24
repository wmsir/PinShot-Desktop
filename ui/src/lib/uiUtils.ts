/**
 * Shared accessible UI helpers: reduced-motion scrolling, modal focus management
 * (initial focus + return focus to opener), and inline 2-click destructive confirmation.
 */

export function preferredScrollBehavior(): ScrollBehavior {
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      return 'auto';
    }
  }
  return 'smooth';
}

const FOCUSABLE_SELECTOR = [
  'button:not([disabled]):not([tabindex="-1"])',
  'a[href]:not([tabindex="-1"])',
  'input:not([disabled]):not([type="hidden"]):not([tabindex="-1"])',
  'select:not([disabled]):not([tabindex="-1"])',
  'textarea:not([disabled]):not([tabindex="-1"])',
  '[tabindex]:not([tabindex="-1"])',
].join(', ');

/**
 * Svelte action for modal dialogs (`role="dialog"`):
 * - Captures previously focused element before the dialog opens
 * - Moves keyboard focus inside the dialog (preferring `[data-autofocus]`, else the dialog container or first control)
 * - Restores focus back to the trigger element cleanly when the dialog unmounts
 */
export function modalFocus(node: HTMLElement) {
  const previousActive =
    typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null;

  const focusTimer = setTimeout(() => {
    if (typeof document === 'undefined' || !node.isConnected) return;
    if (node.contains(document.activeElement)) return;
    const preferred =
      node.querySelector<HTMLElement>('[data-autofocus]') ??
      node.querySelector<HTMLElement>(FOCUSABLE_SELECTOR);
    if (preferred) {
      preferred.focus({ preventScroll: true });
    } else {
      if (!node.hasAttribute('tabindex')) {
        node.setAttribute('tabindex', '-1');
      }
      node.focus({ preventScroll: true });
    }
  }, 0);

  return {
    destroy() {
      clearTimeout(focusTimer);
      if (previousActive && previousActive.isConnected) {
        try {
          previousActive.focus({ preventScroll: true });
        } catch {
          // Ignore focus restore errors if element became non-focusable
        }
      }
    },
  };
}
