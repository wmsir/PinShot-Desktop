<script lang="ts">
  import { onMount, tick, type Component } from 'svelte';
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
    'quick-access': () => import('./views/QuickAccessView.svelte'),
    'live-assist': () => import('./views/LiveAssistView.svelte'),
    annotator: () => import('./views/AnnotatorWindowView.svelte'),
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
    'quick-access',
    'live-assist',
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
    void tick().then(() => {
      let sent = false;
      const finish = (): void => {
        if (sent) return;
        sent = true;
        void notifyWindowReady();
      };
      // Wait for 2 real compositor frames so WebView2 commits the rendered sidebar & tabs
      // into DirectComposition before uncloaking, while capping at 120ms in case
      // `document.hidden` throttles rAF on non-DWM environments.
      const rAFTimeout = window.setTimeout(finish, 120);
      requestAnimationFrame(() => {
        requestAnimationFrame(() => {
          window.clearTimeout(rAFTimeout);
          finish();
        });
      });
    });
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenLocale: (() => void) | null = null;
    let postMountCapTimer: number | null = null;

    // Apply cached theme synchronously on mount before IPC completes to avoid any light/dark flash.
    if (!DARK_ONLY_VIEWS.has(activeView)) {
      applyThemePreference(getSavedThemePreference() ?? 'system');
    }

    const loader = VIEW_LOADERS[activeView] ?? VIEW_LOADERS.main;
    const localeInitPromise = initLocaleFromHost().catch(() => undefined);

    void loader()
      .then((mod) => {
        if (disposed) return;
        ActiveViewComponent = mod.default;
        // NEVER reveal while `ActiveViewComponent` is null. Only after the real view mounts:
        // - For `main`, DashboardView calls `onInitialReady` once critical settings/consent hydrate
        //   (guarded by a 350ms post-mount cap so sidebar + tabs are already in the DOM).
        // - For secondary views, reveal right after locale hydration (capped at 180ms).
        if (activeView === 'main') {
          postMountCapTimer = window.setTimeout(() => {
            if (!disposed) signalWindowReadyAfterPaint();
          }, 350);
        } else {
          const cap = window.setTimeout(() => {
            if (!disposed) signalWindowReadyAfterPaint();
          }, 180);
          void localeInitPromise.finally(() => {
            window.clearTimeout(cap);
            if (!disposed) signalWindowReadyAfterPaint();
          });
        }
      })
      .catch(() => {
        if (!disposed) signalWindowReadyAfterPaint();
      });

    void (async () => {
      if (!DARK_ONLY_VIEWS.has(activeView) && activeView !== 'main') {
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
      if (postMountCapTimer !== null) window.clearTimeout(postMountCapTimer);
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
{:else if activeView === 'main'}
  <div class="ps-boot-shell" aria-hidden="true">
    <div class="ps-boot-aside">
      <div class="ps-boot-brand">
        <div class="ps-boot-mark">瞬</div>
        <div class="ps-boot-bar" style="width: 96px"></div>
      </div>
      <div class="ps-boot-nav-row active"></div>
      <div class="ps-boot-nav-row"></div>
      <div class="ps-boot-nav-row"></div>
      <div class="ps-boot-nav-row"></div>
      <div class="ps-boot-nav-row"></div>
      <div class="ps-boot-nav-row"></div>
    </div>
    <div class="ps-boot-main">
      <div class="ps-boot-hero"></div>
      <div class="ps-boot-grid">
        <div class="ps-boot-card"></div>
        <div class="ps-boot-card"></div>
        <div class="ps-boot-card"></div>
      </div>
    </div>
  </div>
{/if}
