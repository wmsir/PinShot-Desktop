<script lang="ts">
  import { onMount } from 'svelte';
  import {
    activateLicenseKey,
    activateLicenseOnline,
    claimLicenseCodeToAccount,
    closePaywall,
    deactivateDeviceLicense,
    getEntitlementStatus,
    getFwptAccountProfile,
    getLocalFunnelMetrics,
    getPaywallTrigger,
    heartbeatRefreshLease,
    loginFwptAccount,
    logoutFwptAccount,
    openExternalUrl,
    startFreeTrial,
    subscribeEvent,
    syncFwptAccountLicense,
    unbindAccountDevice,
  } from '../lib/api';
  import {
    createDefaultEntitlementStatus,
    createDefaultFwptAccountProfile,
    type AccountEntitlementsSnapshot,
    type EntitlementStatus,
    type FwptAccountProfile,
    type LocalFunnelMetrics,
    type ProFeatureKey,
  } from '../lib/types';
  import ProMembershipTab from '../components/ProMembershipTab.svelte';

  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let metrics = $state<LocalFunnelMetrics>({
    paywallViews: 0,
    trialStarts: 0,
    trialConversions: 0,
    purchaseAttempts: 0,
    purchaseSuccesses: 0,
    featureGateHits: {},
    updatedAt: 0,
  });
  let trigger = $state<ProFeatureKey | null>(null);
  let accountProfile = $state<FwptAccountProfile>(createDefaultFwptAccountProfile());
  let accountSnapshot = $state<AccountEntitlementsSnapshot | null>(null);
  let activating = $state(false);
  let syncingAccount = $state(false);
  let refreshingLease = $state(false);
  let notice = $state('');
  let autoCloseTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleAutoClose(): void {
    if (autoCloseTimer) clearTimeout(autoCloseTimer);
    autoCloseTimer = setTimeout(() => {
      void closePaywall();
    }, 450);
  }

  const TRIGGER_LABELS: Record<ProFeatureKey, string> = {
    unlimited_pin: '无限桌面置顶贴图',
    long_screenshot: '滚动长截图拼接',
    advanced_annotation: '高级标注 / 截图美化',
    offline_ocr: '0 MB 系统离线 OCR 与智能脱敏',
    screen_record: '原生硬件录屏、转码与区域 GIF',
  };

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const refresh = async (): Promise<void> => {
      if (disposed) return;
      try {
        const [ent, m, trig, prof] = await Promise.all([
          getEntitlementStatus(),
          getLocalFunnelMetrics(),
          getPaywallTrigger(),
          getFwptAccountProfile().catch(() => createDefaultFwptAccountProfile()),
        ]);
        if (disposed) return;
        entitlement = ent;
        metrics = m;
        trigger = trig;
        accountProfile = prof;
      } catch {
        // Fallback defaults
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const subs = await Promise.all([
        subscribeEvent('paywall-updated', () => {
          if (!disposed) void refresh();
        }),
        subscribeEvent('entitlement-updated', () => {
          if (!disposed) void refresh();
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
      if (autoCloseTimer) clearTimeout(autoCloseTimer);
    };
  });

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.stopPropagation();
      void closePaywall();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="paywall-page">
  <header class="top-bar">
    <div>
      <h1>升级 瞬贴 PinShot 专业版 Pro</h1>
      {#if trigger}
        <p class="preserve-note">
          当前触发功能：<strong>{TRIGGER_LABELS[trigger]}</strong> · 激活或关闭此页后，您的截图选区与标注将完整保留！
        </p>
      {/if}
    </div>

    <button
      type="button"
      class="btn btn-secondary"
      aria-label="关闭专业版升级窗口并返回"
      onclick={() => closePaywall()}
    >
      ✕ 返回 (Esc)
    </button>
  </header>

  {#if notice}
    <div class="notice card">{notice}</div>
  {/if}

  <div class="body">
    <ProMembershipTab
      {entitlement}
      {metrics}
      {accountProfile}
      {accountSnapshot}
      {activating}
      {syncingAccount}
      {refreshingLease}
      onStartTrial={async () => {
        activating = true;
        try {
          entitlement = await startFreeTrial();
          metrics = await getLocalFunnelMetrics();
          notice = '已成功开启 3 天免费全功能试用！正在自动返回继续刚才的操作…';
          scheduleAutoClose();
        } catch (err) {
          notice = String(err);
        } finally {
          activating = false;
        }
      }}
      onActivateLicense={async (key) => {
        activating = true;
        try {
          entitlement = await activateLicenseKey(key);
          metrics = await getLocalFunnelMetrics();
          notice = '离线 Ed25519 授权码激活成功！正在自动返回继续刚才的操作…';
          if (entitlement.isPro) scheduleAutoClose();
        } catch (err) {
          notice = `验签失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onActivateLicenseOnline={async (code) => {
        activating = true;
        try {
          entitlement = await activateLicenseOnline(code);
          metrics = await getLocalFunnelMetrics();
          notice = '专业版授权激活成功！正在自动返回继续刚才的操作…';
          if (entitlement.isPro) scheduleAutoClose();
        } catch (err) {
          notice = `激活失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onDeactivateLicense={async () => {
        activating = true;
        try {
          entitlement = await deactivateDeviceLicense();
          if (accountProfile.loggedIn) {
            accountSnapshot = null;
          }
          notice = '已解绑当前设备授权（可用于换机转移）。';
        } catch (err) {
          notice = `解绑失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onLoginAccount={async () => {
        syncingAccount = true;
        try {
          const snap = await loginFwptAccount();
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          if (snap.entitlement.isPro) {
            notice = 'FWPT 账号专业版授权已自动同步并解锁！正在自动返回继续刚才的操作…';
            scheduleAutoClose();
          } else {
            notice =
              snap.message ||
              `已登录 ${snap.profile.name || 'FWPT 账号'}，当前账号暂无生效中的专业版授权，可直接在线购买或认领激活码。`;
          }
        } catch (err) {
          notice = `登录失败：${String(err)}`;
        } finally {
          syncingAccount = false;
        }
      }}
      onLogoutAccount={async () => {
        syncingAccount = true;
        try {
          entitlement = await logoutFwptAccount();
          accountProfile = createDefaultFwptAccountProfile();
          accountSnapshot = null;
          notice = '已退出 FWPT 账号。';
        } catch (err) {
          notice = `退出账号失败：${String(err)}`;
        } finally {
          syncingAccount = false;
        }
      }}
      onSyncAccount={async () => {
        syncingAccount = true;
        try {
          const snap = await syncFwptAccountLicense();
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          if (snap.entitlement.isPro) {
            notice = '已同步 FWPT 账号专业版授权！正在自动返回继续刚才的操作…';
            scheduleAutoClose();
          } else {
            notice = snap.message || '账号授权已刷新（当前暂无生效中的专业版授权）。';
          }
        } catch (err) {
          notice = `同步失败：${String(err)}`;
        } finally {
          syncingAccount = false;
        }
      }}
      onClaimLicenseCode={async (code) => {
        syncingAccount = true;
        try {
          const snap = await claimLicenseCodeToAccount(code);
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          if (snap.entitlement.isPro) {
            notice = '激活码已成功认领并解锁专业版！正在自动返回继续刚才的操作…';
            scheduleAutoClose();
          } else {
            notice = snap.message || '激活码已认领至您的 FWPT 账号。';
          }
        } catch (err) {
          notice = `认领激活码失败：${String(err)}`;
        } finally {
          syncingAccount = false;
        }
      }}
      onUnbindDevice={async (licenseId, deviceIdHash) => {
        syncingAccount = true;
        try {
          const snap = await unbindAccountDevice(licenseId, deviceIdHash);
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          notice = snap.message || '已远程解绑该设备授权。';
        } catch (err) {
          notice = `远程解绑失败：${String(err)}`;
        } finally {
          syncingAccount = false;
        }
      }}
      onRefreshLease={async () => {
        refreshingLease = true;
        try {
          const res = await heartbeatRefreshLease();
          entitlement = res.entitlement;
          notice = res.message || '已静默刷新 30 天离线授权租约。';
        } catch (err) {
          notice = `刷新离线租约失败：${String(err)}`;
        } finally {
          refreshingLease = false;
        }
      }}
      onOpenUrl={openExternalUrl}
    />
  </div>
</div>

<style>
  .paywall-page {
    width: 100%;
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    padding: 18px 22px;
    gap: 12px;
    overflow-y: auto;
  }

  .top-bar {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  h1 {
    margin: 0;
    font-size: 18px;
    font-weight: 800;
  }

  .preserve-note {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--brand-text);
  }

  .notice {
    padding: 10px 14px;
    font-size: 12.5px;
    color: var(--status-success);
    border-color: var(--status-success);
  }

  .body {
    flex: 1;
  }
</style>
