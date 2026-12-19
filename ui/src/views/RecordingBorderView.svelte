<script lang="ts">
  import { onMount } from 'svelte';
  import { getRecordingState, subscribeEvent } from '../lib/api';

  type RecordingBorderMode = 'mp4' | 'gif' | 'scroll';

  interface RecordingBorderPayload {
    active?: boolean;
    paused?: boolean;
    mode?: RecordingBorderMode | '';
    width?: number;
    height?: number;
    borderPx?: number;
  }

  let active = $state(true);
  let paused = $state(false);
  let mode = $state<RecordingBorderMode>('mp4');

  const borderAriaLabel = $derived(
    mode === 'scroll'
      ? '滚动长截图选区外部高亮边框'
      : mode === 'gif'
        ? '区域 GIF 录制外部高亮边框'
        : '录屏区域外部高亮边框'
  );

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    if (typeof window !== 'undefined') {
      const qs = new URLSearchParams(window.location.search);
      const qMode = qs.get('mode');
      if (qMode === 'gif' || qMode === 'scroll' || qMode === 'mp4') {
        mode = qMode;
      }
      if (qs.get('paused') === 'true') paused = true;
    }

    const syncRecState = async (): Promise<void> => {
      if (disposed || mode !== 'mp4') return;
      try {
        const st = await getRecordingState();
        if (!disposed && mode === 'mp4' && st.status !== 'idle') {
          paused = st.status === 'paused';
        }
      } catch {
        // Non-fatal in GIF / scroll / standalone preview mode
      }
    };

    void (async () => {
      if (mode === 'mp4') {
        await syncRecState();
      }
      if (disposed) return;
      const subs = await Promise.all([
        subscribeEvent<RecordingBorderPayload>('recording-border-updated', (payload) => {
          if (disposed || !payload || typeof payload !== 'object') return;
          if (typeof payload.active === 'boolean') active = payload.active;
          if (payload.mode === 'gif' || payload.mode === 'mp4' || payload.mode === 'scroll') {
            mode = payload.mode;
          }
          if (typeof payload.paused === 'boolean') paused = payload.paused;
        }),
        subscribeEvent('recorder-bar-updated', () => {
          if (!disposed && mode === 'mp4') void syncRecState();
        }),
        subscribeEvent('gif-bar-updated', () => {
          if (!disposed && mode === 'gif') {
            paused = false;
          }
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  });
</script>

<!--
  Exterior Click-Through Recording Frame:
  Window is outset by 4 logical CSS px on all 4 sides (`compute_exterior_border_outset_px`),
  so this strictly 3px `box-sizing: border-box` perimeter and 3px corner brackets stay 100%
  outside the recorded video/GIF pixels across 100%/125%/150%/200% DPI.
-->
<div
  class="border-shell"
  class:inactive={!active}
  class:paused
  class:gif={mode === 'gif'}
  class:scroll={mode === 'scroll'}
  role="presentation"
  aria-label={borderAriaLabel}
>
  <div class="perimeter"></div>
  <span class="corner nw"></span>
  <span class="corner ne"></span>
  <span class="corner sw"></span>
  <span class="corner se"></span>
</div>

<style>
  .border-shell {
    position: fixed;
    inset: 0;
    pointer-events: none;
    background: transparent;
    overflow: hidden;
    box-sizing: border-box;
  }

  .perimeter {
    position: absolute;
    inset: 0;
    box-sizing: border-box;
    border: 3px dashed rgba(239, 68, 68, 0.94);
    animation: borderPulse 1.8s ease-in-out infinite;
  }

  .border-shell.gif .perimeter {
    border-color: rgba(14, 165, 233, 0.94);
  }

  .border-shell.scroll .perimeter {
    border-color: rgba(56, 189, 248, 0.94);
  }

  .border-shell.inactive .perimeter {
    animation: none;
  }

  .border-shell.paused .perimeter {
    border-color: rgba(245, 158, 11, 0.94);
    animation: none;
  }

  .corner {
    position: absolute;
    width: 14px;
    height: 14px;
    box-sizing: border-box;
    border-color: #ef4444;
    border-style: solid;
    border-width: 0;
  }

  .border-shell.gif .corner {
    border-color: #0ea5e9;
  }

  .border-shell.scroll .corner {
    border-color: #38bdf8;
  }

  .border-shell.paused .corner {
    border-color: #f59e0b;
  }

  .corner.nw {
    top: 0;
    left: 0;
    border-top-width: 3px;
    border-left-width: 3px;
  }

  .corner.ne {
    top: 0;
    right: 0;
    border-top-width: 3px;
    border-right-width: 3px;
  }

  .corner.sw {
    bottom: 0;
    left: 0;
    border-bottom-width: 3px;
    border-left-width: 3px;
  }

  .corner.se {
    bottom: 0;
    right: 0;
    border-bottom-width: 3px;
    border-right-width: 3px;
  }

  @keyframes borderPulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.52;
    }
  }
</style>
