<script lang="ts">
  import { onMount } from 'svelte';
  import { getAppSettings, subscribeEvent } from './lib/api';
  import { initLocaleFromHost, setLocale } from './lib/i18n';
  import { applyThemePreference } from './lib/theme';
  import type { AppSettings } from './lib/types';

  import DashboardView from './views/DashboardView.svelte';
  import CaptureOverlayView from './views/CaptureOverlayView.svelte';
  import PinWindowView from './views/PinWindowView.svelte';
  import RecorderBarView from './views/RecorderBarView.svelte';
  import GifBarView from './views/GifBarView.svelte';
  import ScrollHudView from './views/ScrollHudView.svelte';
  import VideoPreviewView from './views/VideoPreviewView.svelte';
  import OcrResultView from './views/OcrResultView.svelte';
  import PaywallView from './views/PaywallView.svelte';
  import ToastView from './views/ToastView.svelte';
  import RecordingBorderView from './views/RecordingBorderView.svelte';
  import ClipboardPopupView from './views/ClipboardPopupView.svelte';
  import TeleprompterView from './views/TeleprompterView.svelte';
  import SopBarView from './views/SopBarView.svelte';
  import SplitDockView from './views/SplitDockView.svelte';
  import SplitCompareView from './views/SplitCompareView.svelte';
  import CameraBubbleView from './views/CameraBubbleView.svelte';
  import PhotoEditorView from './views/PhotoEditorView.svelte';
  import MediaPlayerView from './views/MediaPlayerView.svelte';

  const params =
    typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const activeView = params.get('view') || 'main';
  const pinIdParam = params.get('pinId') || '';

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenLocale: (() => void) | null = null;

    void initLocaleFromHost();

    void (async () => {
      try {
        const settings = await getAppSettings();
        if (!disposed) applyThemePreference(settings.themeMode);
      } catch {
        if (!disposed) applyThemePreference('system');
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
        if (disposed) return;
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
      if (unlisten) unlisten();
      if (unlistenLocale) unlistenLocale();
    };
  });
</script>

{#if activeView === 'overlay'}
  <CaptureOverlayView />
{:else if activeView === 'pin'}
  <PinWindowView pinId={pinIdParam} />
{:else if activeView === 'recorder'}
  <RecorderBarView />
{:else if activeView === 'gif'}
  <GifBarView />
{:else if activeView === 'scroll'}
  <ScrollHudView />
{:else if activeView === 'video'}
  <VideoPreviewView />
{:else if activeView === 'ocr'}
  <OcrResultView />
{:else if activeView === 'paywall'}
  <PaywallView />
{:else if activeView === 'toast'}
  <ToastView />
{:else if activeView === 'recording-border'}
  <RecordingBorderView />
{:else if activeView === 'clipboard'}
  <ClipboardPopupView />
{:else if activeView === 'teleprompter'}
  <TeleprompterView />
{:else if activeView === 'sop'}
  <SopBarView />
{:else if activeView === 'split-dock'}
  <SplitDockView />
{:else if activeView === 'split-compare'}
  <SplitCompareView />
{:else if activeView === 'camera-bubble'}
  <CameraBubbleView />
{:else if activeView === 'photo-editor'}
  <PhotoEditorView />
{:else if activeView === 'media-player'}
  <MediaPlayerView />
{:else}
  <DashboardView />
{/if}
