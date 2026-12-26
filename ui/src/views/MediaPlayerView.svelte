<script lang="ts">
  import { onMount } from 'svelte';
  import MediaHubTab from '../components/MediaHubTab.svelte';
  import { getEntitlementStatus, openPaywall, subscribeEvent } from '../lib/api';
  import { createDefaultEntitlementStatus, type EntitlementStatus } from '../lib/types';

  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let toastNotice = $state('');
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  function handlePlayerNotify(msg: string): void {
    toastNotice = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastNotice = '';
    }, 3600);
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      try {
        const ent = await getEntitlementStatus();
        if (!disposed) entitlement = ent;
      } catch {
        // Keep free default
      }
      const fn = await subscribeEvent<EntitlementStatus>('entitlement-updated', (next) => {
        if (!disposed && next) entitlement = next;
      });
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    })();
    return () => {
      disposed = true;
      if (toastTimer) clearTimeout(toastTimer);
      unlisten?.();
    };
  });
</script>

<div class="media-player-standalone-root">
  {#if toastNotice}
    <div class="mp-standalone-toast" role="status" aria-live="polite">
      <span>{toastNotice}</span>
      <button
        type="button"
        class="mp-toast-close"
        aria-label="关闭通知提示"
        onclick={() => (toastNotice = '')}
      >
        ×
      </button>
    </div>
  {/if}
  <MediaHubTab
    isPro={entitlement.isPro}
    standalone={true}
    onNotify={handlePlayerNotify}
    onOpenProTab={() => void openPaywall('ai_subtitle_study')}
  />
</div>

<style>
  .media-player-standalone-root {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .mp-standalone-toast {
    position: fixed;
    right: 18px;
    bottom: 18px;
    z-index: 95;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    border-radius: 10px;
    background: var(--hud-surface, rgba(15, 23, 42, 0.92));
    color: var(--text-on-hud, #f8fafc);
    border: 1px solid rgba(148, 163, 184, 0.25);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    font-size: 12.5px;
    max-width: min(440px, 84vw);
  }

  .mp-toast-close {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
    font-size: 15px;
    line-height: 1;
    padding: 0 2px;
    opacity: 0.78;
  }

  .mp-toast-close:hover {
    opacity: 1;
  }
</style>
