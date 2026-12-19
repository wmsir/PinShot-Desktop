<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { getAppSettings, notifyWindowReady, subscribeEvent } from './lib/api';
  import { initLocaleFromHost, setLocale } from './lib/i18n';
  import { applyThemePreference, getSavedThemePreference } from './lib/theme';
  import type { AppSettings } from './lib/types';

  type AnyViewComponent = Component<any, any, any>;

  const VIEW_LOADERS: Record<string, () => Promise<{ default: AnyViewComponent }>> = {
    main: () => import('./views/DashboardView.svelte'),
    overlay: () => import('./views/CaptureOverlayView.svelte'),
    pin: () => import('./views/PinWindowView.svelte'),
    recorder: () => import('./views/RecorderBarView.svelte'),
    gif: () => import('./views/GifBarView.svelte'),
    scroll: () => import('./views/ScrollHudView.svelte'),
    video: () => import('./views/VideoPreviewView.svelte'),
    ocr: () => import('./views/OcrResultView.svelte'),
    paywall: () => import('./views/PaywallView.svelte'),
    toast: () => import('./views/ToastView.svelte'),
    'recording-border': () => import('./views/RecordingBorderView.svelte'),
    clipboard: () => import('./views/ClipboardPopupView.svelte'),
    teleprompter: () => import('./views/TeleprompterView.svelte'),
    sop: () => import('./views/SopBarView.svelte'),
    'split-dock': () => import('./views/SplitDockView.svelte'),
    'split-compare': () => import('./views/SplitCompareView.svelte'),
    'camera-bubble': () => import('./views/CameraBubbleView.svelte'),
    'photo-editor': () => import('./views/PhotoEditorView.svelte'),
    'media-player': () => import('./views/MediaPlayerView.svelte'),
  };

  const DARK_ONLY_VIEWS = new Set([
    'recorder',
    'gif',
    'video',
    'scroll',
    'sop',
    'teleprompter',
    'camera-bubble',
    'toast',
    'photo-editor',
    'media-player',
  ]);

  const params =
    typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const activeView = params.get('view') || 'main';
  const pinIdParam = params.get('pinId') || '';

  let ActiveViewComponent = $state<AnyViewComponent | null>(null);
  let readySignaled = false;

  function signalWindowReadyAfterPaint(): void {
    if (readySignaled) return;
    readySignaled = true;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        void notifyWindowReady();
      });
    });
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenLocale: (() => void) | null = null;

    // Apply cached theme synchronously on mount before IPC completes to avoid any light/dark flash.
    if (!DARK_ONLY_VIEWS.has(activeView)) {
      applyThemePreference(getSavedThemePreference() ?? 'system');
    }

    const loader = VIEW_LOADERS[activeView] ?? VIEW_LOADERS.main;
    const readyCapTimer = window.setTimeout(() => {
      if (!disposed) signalWindowReadyAfterPaint();
    }, activeView === 'main' ? 380 : 220);

    const localeInitPromise = initLocaleFromHost().catch(() => undefined);

    void loader()
      .then((mod) => {
        if (disposed) return;
        ActiveViewComponent = mod.default;
        // For non-main windows, reveal immediately after the view mounts & commits a painted frame.
        // For `main`, DashboardView calls `onInitialReady` once Tier-1 settings/consent hydrate
        // (capped at 380ms above so cold startup is always instantaneous and zero-white-flash).
        if (activeView !== 'main') {
          void localeInitPromise.finally(() => {
            if (!disposed) signalWindowReadyAfterPaint();
          });
        }
      })
      .catch(() => {
        if (!disposed) signalWindowReadyAfterPaint();
      });

    void (async () => {
      if (!DARK_ONLY_VIEWS.has(activeView)) {
        try {
          const settings = await getAppSettings();
          if (!disposed) applyThemePreference(settings.themeMode);
        } catch {
          if (!disposed) applyThemePreference('system');
        }
      }

      const fnLocale = await subscribeEvent<string>('locale-changed', (nextLocale) => {
        if (disposed || typeof nextLocale !== 'string') return;
        void setLocale(nextLocale, { persist: false, broadcast: false });
      });
      if (disposed) {
        fnLocale();
      } else {
        unlistenLocale = fnLocale;
      }

      const fn = await subscribeEvent<AppSettings | boolean>('settings-updated', async (payload) => {
        if (disposed || DARK_ONLY_VIEWS.has(activeView)) return;
        if (payload && typeof payload === 'object' && 'themeMode' in payload) {
          applyThemePreference(payload.themeMode);
        } else {
          try {
            const fresh = await getAppSettings();
            if (!disposed) applyThemePreference(fresh.themeMode);
          } catch {
            // Keep active theme
          }
        }
      });
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    })();

    return () => {
      disposed = true;
      window.clearTimeout(readyCapTimer);
      if (unlisten) unlisten();
      if (unlistenLocale) unlistenLocale();
    };
  });
</script>

{#if ActiveViewComponent}
  {#if activeView === 'pin'}
    <ActiveViewComponent pinId={pinIdParam} />
  {:else if activeView === 'main'}
    <ActiveViewComponent onInitialReady={signalWindowReadyAfterPaint} />
  {:else}
    <ActiveViewComponent />
  {/if}
{/if}
