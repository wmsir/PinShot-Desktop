import { mount } from 'svelte';
import './lib/styles/tokens.css';
import App from './App.svelte';

declare global {
  interface Window {
    __pinshotWakePaint?: () => void;
  }
}

const target = document.getElementById('app');
if (!target) {
  throw new Error('Root #app element not found');
}

let remountTimestamps: number[] = [];
let wakeRafId = 0;

function mountRoot(): void {
  target!.innerHTML = '';
  mount(App, { target: target! });
}

function wakeCompositorAndVerifyRoot(): void {
  const docEl = document.documentElement;
  if (docEl && wakeRafId === 0) {
    // Force a lightweight compositor repaint commit after Windows WebView2 hide/show or GPU reset
    // without promoting <html> via willChange='transform' (which alters fixed containing blocks).
    docEl.style.opacity = '0.9999';
    wakeRafId = requestAnimationFrame(() => {
      wakeRafId = 0;
      docEl.style.opacity = '';
    });
  }

  // Self-heal if an unexpected runtime error or WebView2 recovery ever left #app unmounted/blank.
  if (target && target.childElementCount === 0) {
    const now = Date.now();
    remountTimestamps = remountTimestamps.filter((ts) => now - ts < 10_000);
    if (remountTimestamps.length < 2) {
      remountTimestamps.push(now);
      try {
        mountRoot();
      } catch {
        window.location.reload();
      }
    }
  }
}

window.__pinshotWakePaint = wakeCompositorAndVerifyRoot;

window.addEventListener('error', (ev) => {
  // Prevent transient errors during window/recording teardown from leaving a blank root.
  if (target.childElementCount === 0) {
    requestAnimationFrame(wakeCompositorAndVerifyRoot);
  }
  void ev;
});

window.addEventListener('unhandledrejection', (ev) => {
  ev.preventDefault();
});

document.addEventListener('visibilitychange', () => {
  if (!document.hidden) {
    requestAnimationFrame(wakeCompositorAndVerifyRoot);
  }
});

mountRoot();
