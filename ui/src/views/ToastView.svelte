<script lang="ts">
  import { onMount } from 'svelte';
  import Icon, { type IconName } from '../components/Icon.svelte';
  import { subscribeEvent } from '../lib/api';
  import type { CornerToastPayload } from '../lib/types';

  let toast = $state<CornerToastPayload>({
    title: '瞬贴 PinShot',
    subtitle: '操作已完成',
    kind: 'success',
  });
  let visible = $state(false);
  let hideTimer: ReturnType<typeof setTimeout> | null = null;

  function showPayload(payload: CornerToastPayload): void {
    toast = {
      title: payload?.title || '瞬贴 PinShot',
      subtitle: payload?.subtitle || '',
      kind: payload?.kind || 'success',
    };
    visible = true;
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      visible = false;
    }, 2100);
  }

  const badgeIconName = $derived<IconName>(
    toast.kind === 'warning' ? 'alert-triangle' : toast.kind === 'info' ? 'info' : 'check'
  );

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    // Immediately render cold-boot toast passed via URL query params before event subscription finishes
    if (typeof window !== 'undefined') {
      const qs = new URLSearchParams(window.location.search);
      const initTitle = qs.get('title')?.trim() ?? '';
      if (initTitle.length > 0) {
        showPayload({
          title: initTitle,
          subtitle: qs.get('subtitle') ?? '',
          kind: qs.get('kind') ?? 'info',
        });
      }
    }

    void (async () => {
      const fn = await subscribeEvent<CornerToastPayload>('toast-show', (payload) => {
        if (!disposed && payload) {
          showPayload(payload);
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
      if (hideTimer) clearTimeout(hideTimer);
    };
  });
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} />

<div class="toast-stage" role="status" aria-live="polite" aria-label="瞬贴 PinShot 操作反馈提示">
  <div class="toast-card hud-glass" class:visible class:warn={toast.kind === 'warning'} class:info={toast.kind === 'info'}>
    <span class="icon-badge" aria-hidden="true"><Icon name={badgeIconName} size={14} /></span>
    <div class="text-col">
      <div class="title">{toast.title}</div>
      {#if toast.subtitle}
        <div class="sub">{toast.subtitle}</div>
      {/if}
    </div>
  </div>
</div>

<style>
  .toast-stage {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    pointer-events: none;
  }

  .toast-card {
    width: 100%;
    padding: 10px 14px;
    border-radius: 12px;
    display: flex;
    align-items: center;
    gap: 11px;
    opacity: 0;
    transform: translateY(8px) scale(0.98);
    transition: opacity 180ms ease, transform 180ms ease;
  }

  .toast-card.visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .icon-badge {
    width: 26px;
    height: 26px;
    border-radius: 99px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    font-weight: 800;
    flex-shrink: 0;
    background: rgba(16, 185, 129, 0.24);
    color: #34d399;
    border: 1px solid rgba(52, 211, 153, 0.45);
  }

  .toast-card.info .icon-badge {
    background: rgba(56, 189, 248, 0.22);
    color: #38bdf8;
    border-color: rgba(56, 189, 248, 0.45);
  }

  .toast-card.warn .icon-badge {
    background: rgba(245, 158, 11, 0.24);
    color: #fbbf24;
    border-color: rgba(251, 191, 36, 0.45);
  }

  .text-col {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .title {
    font-size: 13px;
    font-weight: 700;
    color: #f8fafc;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub {
    font-size: 11.5px;
    color: #cbd5e1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
