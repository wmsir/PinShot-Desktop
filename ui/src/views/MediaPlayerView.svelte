<script lang="ts">
  import { onMount } from 'svelte';
  import MediaHubTab from '../components/MediaHubTab.svelte';
  import { getEntitlementStatus, openPaywall, subscribeEvent } from '../lib/api';
  import { createDefaultEntitlementStatus, type EntitlementStatus } from '../lib/types';

  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());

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
      unlisten?.();
    };
  });
</script>

<MediaHubTab
  isPro={entitlement.isPro}
  standalone={true}
  onOpenProTab={() => void openPaywall('ai_subtitle_study')}
/>
