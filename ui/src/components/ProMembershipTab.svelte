<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import AccountLoginModal from './AccountLoginModal.svelte';
  import { preferredScrollBehavior } from '../lib/uiUtils';
  import type { LegalDocTab } from '../lib/legalDocs';
  import {
    AUTO_UPGRADE_LIFETIME_YEARS,
    COMMERCIAL_PLANS,
    FEATURE_TIER_MATRIX,
    SUPPORT_EMAIL,
    TRIAL_DURATION_DAYS,
    buildPlanCheckoutUrl,
    formatEpochDate,
    formatTrialRemainingText,
    type AccountEntitlementsSnapshot,
    type CommercialPlanSpec,
    type EntitlementStatus,
    type FwptAccountProfile,
    type InAppOrderSnapshot,
    type InAppOrderStatusResult,
    type LocalFunnelMetrics,
  } from '../lib/types';

  interface Props {
    entitlement: EntitlementStatus;
    metrics: LocalFunnelMetrics;
    accountProfile?: FwptAccountProfile | null;
    accountSnapshot?: AccountEntitlementsSnapshot | null;
    activating?: boolean;
    syncingAccount?: boolean;
    loggingInAccount?: boolean;
    refreshingLease?: boolean;
    onStartTrial: () => void;
    onActivateLicense: (licenseKey: string) => void;
    onActivateLicenseOnline?: (licenseKey: string) => void;
    onDeactivateLicense: () => void;
    onLoginAccount?: () => void;
    onLoginAccountDirect?: (account: string, password: string) => Promise<AccountEntitlementsSnapshot>;
    onRegisterAccountDirect?: (
      username: string,
      password: string,
      email?: string,
      phone?: string
    ) => Promise<AccountEntitlementsSnapshot>;
    openLoginModalSignal?: number;
    focusLicenseSignal?: number;
    onCancelLoginAccount?: () => void;
    onLogoutAccount?: () => void;
    onSyncAccount?: () => void;
    onClaimLicenseCode?: (licenseCode: string) => void;
    onUnbindDevice?: (licenseId: string, deviceIdHash: string) => void;
    onRefreshLease?: () => void;
    onCreateInAppOrder?: (
      planId: string,
      payChannel: 'wechat' | 'alipay',
      contactEmail?: string
    ) => Promise<InAppOrderSnapshot>;
    onPollInAppOrderStatus?: (
      orderId: string,
      guestToken?: string
    ) => Promise<InAppOrderStatusResult>;
    onGetDeviceRequestCode?: () => Promise<string>;
    onCopyText?: (text: string) => Promise<void> | void;
    onOrderPaidUnlocked?: (res: InAppOrderStatusResult) => void;
    onPaidDone?: (res: InAppOrderStatusResult) => void;
    onModalStateChange?: (state: { hasModal: boolean; hasPaidCode: boolean }) => void;
    onOpenLegalDoc: (tab: LegalDocTab) => void;
    onOpenUrl: (url: string) => void;
  }

  let {
    entitlement,
    metrics,
    accountProfile = null,
    accountSnapshot = null,
    activating = false,
    syncingAccount = false,
    loggingInAccount = false,
    refreshingLease = false,
    onStartTrial,
    onActivateLicense,
    onActivateLicenseOnline,
    onDeactivateLicense,
    onLoginAccount,
    onLoginAccountDirect,
    onRegisterAccountDirect,
    openLoginModalSignal = 0,
    focusLicenseSignal = 0,
    onCancelLoginAccount,
    onLogoutAccount,
    onSyncAccount,
    onClaimLicenseCode,
    onUnbindDevice,
    onRefreshLease,
    onCreateInAppOrder,
    onPollInAppOrderStatus,
    onGetDeviceRequestCode,
    onCopyText,
    onOrderPaidUnlocked,
    onPaidDone,
    onModalStateChange,
    onOpenLegalDoc,
    onOpenUrl,
  }: Props = $props();

  let licenseInput = $state('');
  let offlineVoucherInput = $state('');
  let claimInput = $state('');
  let deviceRequestCode = $state('');
  let loadingDeviceCode = $state(false);
  let copyFeedback = $state('');
  let confirmUnbindKey = $state<string | null>(null);
  let confirmDeactivateSelf = $state(false);
  let showDoubleBillingModal = $state(false);
  let pendingPlanForUpgrade = $state<CommercialPlanSpec | null>(null);
  let loginModalOpen = $state(false);
  let lastLoginSignal = 0;
  let licenseFoldOpen = $state(true);
  let licenseSectionEl = $state<HTMLDetailsElement | null>(null);
  let licenseInputEl = $state<HTMLInputElement | null>(null);
  let lastFocusLicenseSignal = 0;

  $effect(() => {
    if (openLoginModalSignal > 0 && openLoginModalSignal !== lastLoginSignal) {
      lastLoginSignal = openLoginModalSignal;
      if (!isAccountLoggedIn && onLoginAccountDirect) {
        loginModalOpen = true;
      }
    }
  });

  $effect(() => {
    if (focusLicenseSignal > 0 && focusLicenseSignal !== lastFocusLicenseSignal) {
      lastFocusLicenseSignal = focusLicenseSignal;
      licenseFoldOpen = true;
      requestAnimationFrame(() => {
        licenseSectionEl?.scrollIntoView({ behavior: preferredScrollBehavior(), block: 'center' });
        licenseInputEl?.focus();
      });
    }
  });

  function handleTriggerLogin(): void {
    if (onLoginAccountDirect) {
      loginModalOpen = true;
    } else if (onLoginAccount) {
      onLoginAccount();
    }
  }

  // In-App Quick Purchase Modal State (guest-friendly, zero login wall)
  let checkoutOpen = $state(false);
  let checkoutPlan = $state<CommercialPlanSpec>(
    COMMERCIAL_PLANS.find((p) => p.id === 'pro_lifetime') ?? COMMERCIAL_PLANS[0]
  );
  let checkoutChannel = $state<'wechat' | 'alipay'>('wechat');
  let checkoutOrder = $state<InAppOrderSnapshot | null>(null);
  let checkoutCreating = $state(false);
  let checkoutPolling = $state(false);
  let checkoutPaidResult = $state<InAppOrderStatusResult | null>(null);
  let checkoutError = $state('');
  let checkoutNotice = $state('');
  let pollInterval: ReturnType<typeof setInterval> | null = null;
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let destroyed = false;

  const lifetimePlan = $derived(
    COMMERCIAL_PLANS.find((p) => p.id === 'pro_lifetime') ?? COMMERCIAL_PLANS[0]
  );
  const yearlyPlan = $derived(
    COMMERCIAL_PLANS.find((p) => p.id === 'pro_yearly') ?? COMMERCIAL_PLANS[1] ?? COMMERCIAL_PLANS[0]
  );
  const yearlyPriceShort = $derived(yearlyPlan.priceLabel.replace(/\s*\/\s*年$/, '').trim());
  const lifetimeSavingsYuan = $derived(
    Math.max(
      0,
      Math.round((yearlyPlan.priceFen * AUTO_UPGRADE_LIFETIME_YEARS - lifetimePlan.priceFen) / 100)
    )
  );
  const upgradeThreshold = $derived(
    Math.max(1, entitlement.autoUpgradeThresholdYears || AUTO_UPGRADE_LIFETIME_YEARS)
  );
  const cumYears = $derived(
    entitlement.tier === 'pro_yearly'
      ? Math.max(1, entitlement.cumulativeYears || entitlement.durationYears || 1)
      : entitlement.cumulativeYears || 0
  );
  const remainingUpgradeYears = $derived(Math.max(0, upgradeThreshold - cumYears));
  const upgradeProgressPct = $derived(
    Math.min(100, Math.round((cumYears / upgradeThreshold) * 100))
  );

  const isAccountLoggedIn = $derived(
    Boolean(accountProfile?.loggedIn || accountSnapshot?.profile?.loggedIn || entitlement.accountLoggedIn)
  );
  const displayAccountName = $derived(
    accountProfile?.name || accountSnapshot?.profile?.name || entitlement.accountName || 'FWPT 用户'
  );
  const displayAccountEmail = $derived(
    accountProfile?.email || accountSnapshot?.profile?.email || entitlement.accountEmail || ''
  );
  const accountLicenses = $derived(accountSnapshot?.licenses ?? []);

  const tierTitle = $derived.by(() => {
    const scopeTag = entitlement.planScope === 'all_platforms' ? '全平台' : '桌面版';
    switch (entitlement.tier) {
      case 'pro_lifetime':
        return `专业版 · ${scopeTag}永久买断已激活`;
      case 'pro_yearly':
        return `专业版 · ${scopeTag}按年订阅生效中`;
      case 'pro_trial':
        return `专业版 · ${TRIAL_DURATION_DAYS} 天全功能免费体验中`;
      default:
        return '免费版（基础截图、打码与同时 5 张贴图永久免费）';
    }
  });

  const remainingTrialLabel = $derived(
    formatTrialRemainingText(entitlement.trial?.remainingMs ?? 0)
  );

  const trialEligible = $derived(
    !entitlement.isPro && !entitlement.trial.used && !entitlement.trial.clockTampered
  );

  const enterpriseMailtoUrl = `mailto:${SUPPORT_EMAIL}?subject=${encodeURIComponent(
    '瞬贴 PinShot 企业批量授权与开票咨询'
  )}`;

  function stopCheckoutPolling(): void {
    if (pollInterval) {
      clearInterval(pollInterval);
      pollInterval = null;
    }
  }

  onDestroy(() => {
    destroyed = true;
    stopCheckoutPolling();
    if (copyTimer) clearTimeout(copyTimer);
  });

  async function copyWithFeedback(text: string, label: string): Promise<void> {
    if (!text) return;
    try {
      if (onCopyText) {
        await onCopyText(text);
      } else if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(text);
      }
      copyFeedback = `已复制${label}`;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copyFeedback = '';
      }, 2400);
    } catch {
      copyFeedback = `请手动选中复制${label}`;
    }
  }

  function submitLicense(): void {
    const trimmed = licenseInput.trim();
    if (!trimmed) return;
    if (onActivateLicenseOnline) {
      onActivateLicenseOnline(trimmed);
    } else {
      onActivateLicense(trimmed);
    }
  }

  function submitOfflineVoucher(): void {
    const trimmed = offlineVoucherInput.trim();
    if (!trimmed) return;
    onActivateLicense(trimmed);
  }

  function submitClaimCode(): void {
    const trimmed = claimInput.trim();
    if (!trimmed || !onClaimLicenseCode) return;
    onClaimLicenseCode(trimmed);
    claimInput = '';
  }

  async function handleFetchDeviceCode(): Promise<void> {
    if (!onGetDeviceRequestCode || loadingDeviceCode) return;
    loadingDeviceCode = true;
    try {
      deviceRequestCode = await onGetDeviceRequestCode();
    } catch (err) {
      copyFeedback = `获取本机申请码失败：${String(err)}`;
    } finally {
      loadingDeviceCode = false;
    }
  }

  function formatLicenseTierName(tier: string, scope: string): string {
    const scopeLabel = scope === 'all_platforms' ? '全平台' : '桌面版';
    if (tier === 'pro_lifetime') return `${scopeLabel} · 永久买断版`;
    if (tier === 'pro_yearly') return `${scopeLabel} · 按年订阅`;
    return `${scopeLabel} · 专业版`;
  }

  function triggerBuyPlan(plan: CommercialPlanSpec): void {
    if (entitlement.tier === 'pro_yearly' && plan.tier === 'pro_lifetime') {
      pendingPlanForUpgrade = plan;
      showDoubleBillingModal = true;
      return;
    }
    if (onCreateInAppOrder) {
      void startInAppCheckout(plan);
    } else {
      onOpenUrl(buildPlanCheckoutUrl(plan.id));
    }
  }

  let checkoutCreateSeq = 0;

  onMount(() => {
    const onVis = () => {
      if (typeof document !== 'undefined' && !document.hidden && checkoutOpen && checkoutOrder && !checkoutPaidResult) {
        void checkOrderNow(false);
      }
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVis);
    }
    return () => {
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVis);
      }
    };
  });

  async function createOrderNow(plan: CommercialPlanSpec, channel: 'wechat' | 'alipay'): Promise<void> {
    if (!onCreateInAppOrder) return;
    const seq = ++checkoutCreateSeq;
    stopCheckoutPolling();
    checkoutCreating = true;
    checkoutError = '';
    checkoutNotice = '';
    checkoutPaidResult = null;
    checkoutOrder = null;
    try {
      const order = await onCreateInAppOrder(plan.id, channel, undefined);
      if (destroyed || !checkoutOpen || seq !== checkoutCreateSeq) return;
      checkoutOrder = order;
      if (onPollInAppOrderStatus) {
        pollInterval = setInterval(() => {
          if (typeof document !== 'undefined' && document.hidden) return;
          void checkOrderNow(false);
        }, 3000);
      }
    } catch (err) {
      if (!destroyed && seq === checkoutCreateSeq) {
        checkoutError = `创建订单失败：${String(err)}`;
      }
    } finally {
      if (!destroyed && seq === checkoutCreateSeq) {
        checkoutCreating = false;
      }
    }
  }

  async function startInAppCheckout(plan: CommercialPlanSpec): Promise<void> {
    checkoutPlan = plan;
    checkoutOpen = true;
    checkoutError = '';
    checkoutNotice = '';
    checkoutPaidResult = null;
    await createOrderNow(plan, checkoutChannel);
  }

  async function checkOrderNow(manual: boolean): Promise<void> {
    if (!onPollInAppOrderStatus || !checkoutOrder || checkoutPolling || checkoutPaidResult) return;
    if (checkoutOrder.expiresAt > 0 && Date.now() > checkoutOrder.expiresAt) {
      stopCheckoutPolling();
      checkoutOrder = null;
      checkoutNotice = '';
      checkoutError = '当前订单已超时失效（超过 30 分钟未支付），请点击下方「重试下单」重新生成订单。';
      return;
    }
    const pollOrderId = checkoutOrder.orderId;
    checkoutPolling = true;
    if (manual) {
      checkoutError = '';
      checkoutNotice = '正在查询订单支付状态…';
    }
    try {
      const res = await onPollInAppOrderStatus(
        pollOrderId,
        checkoutOrder.guestAccessToken || undefined
      );
      if (destroyed || checkoutOrder?.orderId !== pollOrderId) return;
      if (res.paid) {
        stopCheckoutPolling();
        checkoutPaidResult = res;
        checkoutNotice =
          res.message ||
          (res.autoActivated
            ? '支付已确认，本机已自动解锁专业版！'
            : '支付已确认！请复制下方专属授权码完成激活。');
        onOrderPaidUnlocked?.(res);
      } else if (res.status === 'refunded' || res.status === 'cancelled') {
        stopCheckoutPolling();
        checkoutOrder = null;
        checkoutNotice = '';
        checkoutError =
          res.message ||
          (res.status === 'refunded'
            ? '该订单已办理退款，对应授权已收回。'
            : '该订单已取消，如需购买请点击下方「重试下单」。');
      } else if (manual) {
        checkoutNotice =
          res.message ||
          '暂未检测到入账：若您已完成扫码转账并备注订单号，请稍候片刻再点查询，或联系 admin@fwpt.cn。';
      }
    } catch (err) {
      if (manual && !destroyed) {
        checkoutError = `查询状态失败：${String(err)}`;
      }
    } finally {
      if (!destroyed) {
        checkoutPolling = false;
      }
    }
  }

  function closeCheckoutModal(): void {
    stopCheckoutPolling();
    checkoutOpen = false;
  }

  function finishCheckoutPaid(): void {
    const paidRes = checkoutPaidResult;
    closeCheckoutModal();
    if (paidRes) {
      onPaidDone?.(paidRes);
    }
  }

  function switchCheckoutChannel(channel: 'wechat' | 'alipay'): void {
    checkoutChannel = channel;
    checkoutNotice =
      channel === 'wechat'
        ? '已切换为微信收款码，转账备注请粘贴上方订单号。'
        : '已切换为支付宝收款码，转账备注请粘贴上方订单号。';
  }

  $effect(() => {
    const hasModal = showDoubleBillingModal || checkoutOpen || loginModalOpen;
    const hasPaidCode = Boolean(checkoutOpen && checkoutPaidResult?.licenseCode);
    onModalStateChange?.({ hasModal, hasPaidCode });
  });

  function handleModalKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key !== 'Escape') return;
    if (loginModalOpen) {
      e.preventDefault();
      e.stopPropagation();
      if (!loggingInAccount) {
        loginModalOpen = false;
      }
      return;
    }
    if (showDoubleBillingModal) {
      e.preventDefault();
      e.stopPropagation();
      showDoubleBillingModal = false;
      pendingPlanForUpgrade = null;
      return;
    }
    if (checkoutOpen) {
      e.preventDefault();
      e.stopPropagation();
      if (checkoutPaidResult?.licenseCode) {
        return;
      }
      closeCheckoutModal();
      return;
    }
    if (confirmUnbindKey !== null || confirmDeactivateSelf) {
      confirmUnbindKey = null;
      confirmDeactivateSelf = false;
    }
  }
</script>

<svelte:window onkeydown={handleModalKeyDown} />

<div class="tab-wrap">
  <!-- 1. Refined Status Hero Surface (Zero Double-Bordered Nested Boxes) -->
  <section class="card hero" class:is-pro={entitlement.isPro}>
    <div class="hero-top">
      <div class="hero-main">
        <div class="pill-row">
          <span class="tier-pill" class:pro={entitlement.isPro}>
            <Icon name={entitlement.isPro ? 'shield-check' : 'sparkles'} size={12} />
            {entitlement.isPro ? '专业版已解锁' : '免费版'}
          </span>
          {#if entitlement.tier === 'pro_trial'}
            <span class="meta-pill mono">体验剩余 {remainingTrialLabel}</span>
          {:else if entitlement.isPro && entitlement.maxDevices > 0}
            <span class="meta-pill mono">
              {entitlement.planScope === 'all_platforms' ? '全平台' : '桌面版'} · 已绑 {entitlement.boundDevicesCount}/{entitlement.maxDevices} 台电脑
            </span>
          {/if}
          {#if entitlement.tier === 'pro_lifetime' && entitlement.autoUpgradedToLifetime}
            <span class="gold-pill">
              <Icon name="crown" size={12} />
              累计满 {upgradeThreshold} 年 · 已自动升级永久
            </span>
          {/if}
        </div>

        <h2>{tierTitle}</h2>
        <p class="hero-sub">
          {#if entitlement.tier === 'pro_lifetime'}
            授权编号 <span class="mono">{entitlement.licenseId}</span> · 覆盖 v1.x 全系列桌面端功能更新，本地离线可流畅使用。
          {:else if entitlement.tier === 'pro_yearly'}
            授权编号 <span class="mono">{entitlement.licenseId}</span> · 有效期至
            <span class="mono">{formatEpochDate(entitlement.expiresAt)}</span>
          {:else if entitlement.tier === 'pro_trial'}
            正在体验全部专业功能（剩余 {remainingTrialLabel}）。体验结束后自动恢复免费版，绝不自动扣费。
          {:else}
            基础截图、手动马赛克与模糊、多图导出 PDF、取色扫码与同时 5 张置顶贴图永久免费；专业版支持 {TRIAL_DURATION_DAYS} 天零门槛免费体验。
          {/if}
        </p>
      </div>

      {#if trialEligible}
        <div class="hero-cta">
          <button
            type="button"
            class="btn btn-primary"
            disabled={activating}
            aria-label={`免费开启 ${TRIAL_DURATION_DAYS} 天专业版全功能体验`}
            onclick={onStartTrial}
          >
            <Icon name="gift" size={15} />
            {activating ? '激活中…' : `开启 ${TRIAL_DURATION_DAYS} 天免费体验`}
          </button>
          <span class="hero-cta-note">免注册免绑卡 · 到期绝不自动扣费</span>
        </div>
      {:else if entitlement.trial.clockTampered}
        <div class="warn-chip">检测到系统时间异常，请校准系统时钟后继续</div>
      {/if}
    </div>

    {#if entitlement.tier === 'pro_yearly'}
      <div class="hero-milestone" aria-label="满 3 年自动升级永久专业版进度">
        <div class="milestone-row">
          <span class="milestone-label">
            <Icon name="sparkles" size={14} />
            满 {upgradeThreshold} 年自动升级永久进度
          </span>
          <span class="mono milestone-count">已累计 {cumYears} / {upgradeThreshold} 年</span>
        </div>
        <div
          class="milestone-track"
          role="progressbar"
          aria-valuenow={cumYears}
          aria-valuemin={0}
          aria-valuemax={upgradeThreshold}
        >
          <div class="milestone-fill" style:width={`${upgradeProgressPct}%`}></div>
        </div>
        <div class="milestone-note">
          {#if remainingUpgradeYears > 0}
            再续费或叠加 <strong>{remainingUpgradeYears} 年</strong> 激活码即自动升级为永久专业版，无需补差价。
          {:else}
            已达到 {upgradeThreshold} 年升级门槛，联网刷新即可同步永久专业版状态。
          {/if}
        </div>
      </div>
    {/if}

    {#if entitlement.isPro && entitlement.tier !== 'pro_trial' && entitlement.leaseExpiresAt > 0}
      <div class="hero-footer">
        <span class="offline-meta mono">
          <Icon name="shield-check" size={13} />
          离线可用保护至 <strong>{formatEpochDate(entitlement.leaseExpiresAt)}</strong> · 联网自动静默续期
        </span>
        {#if onRefreshLease}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={refreshingLease}
            aria-label="联网同步刷新当前电脑离线保护有效期"
            onclick={onRefreshLease}
          >
            <Icon name={refreshingLease ? 'loader' : 'refresh'} size={13} />
            {refreshingLease ? '刷新中…' : '立即刷新状态'}
          </button>
        {/if}
      </div>
    {/if}
  </section>

  <!-- 2. Prominent Always-Visible FWPT Official Account Bar -->
  <section class="card account-panel" aria-label="FWPT 官方账号与多端授权同步">
    {#if !isAccountLoggedIn}
      <div class="acct-bar">
        <div class="acct-identity">
          <div class="acct-icon-tile">
            <Icon name={loggingInAccount ? 'loader' : 'user'} size={18} />
          </div>
          <div class="acct-copy">
            <div class="acct-title-row">
              <h3>FWPT 官方账号</h3>
              {#if loggingInAccount}
                <span class="status-tag waiting">正在登录同步…</span>
              {:else}
                <span class="status-tag neutral">选填 · 多机同步</span>
              {/if}
            </div>
            <p class="muted">
              {#if loggingInAccount}
                正在校验账号并同步多端专业版权益，请稍候…
              {:else}
                应用内直接登录 FWPT 账号即可跨 Windows / macOS / 鸿蒙自动同步专业版授权、查看已绑电脑与一键远程换机。
              {/if}
            </p>
          </div>
        </div>

        <div class="acct-actions">
          {#if loggingInAccount && onCancelLoginAccount && !onLoginAccountDirect}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="取消正在进行的 FWPT 账号登录"
              onclick={onCancelLoginAccount}
            >
              取消登录
            </button>
          {/if}
          {#if onLoginAccountDirect || onLoginAccount}
            <button
              type="button"
              class="btn btn-primary"
              disabled={syncingAccount || loggingInAccount}
              aria-label="登录 FWPT 官方账号以同步多台设备授权"
              onclick={handleTriggerLogin}
            >
              <Icon name={loggingInAccount ? 'loader' : 'log-in'} size={14} />
              {loggingInAccount ? '登录中…' : '登录 FWPT 账号'}
            </button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="acct-bar">
        <div class="acct-identity">
          <div class="acct-avatar">{displayAccountName.slice(0, 1).toUpperCase()}</div>
          <div class="acct-copy">
            <div class="acct-title-row">
              <h3>{displayAccountName}</h3>
              <span class="status-tag ok">
                <Icon name="check" size={11} />
                已登录 FWPT 账号
              </span>
            </div>
            <p class="muted mono">{displayAccountEmail || entitlement.accountId || '多端授权同步已启用'}</p>
          </div>
        </div>

        <div class="acct-actions">
          {#if onSyncAccount}
            <button
              type="button"
              class="btn btn-sm btn-primary"
              disabled={syncingAccount}
              aria-label="同步账号下的专业版授权到本机"
              onclick={onSyncAccount}
            >
              <Icon name={syncingAccount ? 'loader' : 'refresh'} size={13} />
              {syncingAccount ? '同步中…' : '同步云端授权'}
            </button>
          {/if}
          {#if onLogoutAccount}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={syncingAccount}
              aria-label="退出当前 FWPT 官方账号"
              onclick={onLogoutAccount}
            >
              <Icon name="log-out" size={13} />
              退出账号
            </button>
          {/if}
        </div>
      </div>

      {#if onClaimLicenseCode}
        <div class="acct-divider"></div>
        <div class="claim-row">
          <input
            type="text"
            class="field-input mono"
            bind:value={claimInput}
            placeholder="输入已购买的 PS- / FWP- 全家桶通票授权码，归集到当前 FWPT 账号统一管理"
            aria-label="输入独立授权码或 FWPT 全家桶通票以归集到当前官方账号"
            onkeydown={(e) => !e.isComposing && e.keyCode !== 229 && e.key === 'Enter' && submitClaimCode()}
          />
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={syncingAccount || !claimInput.trim()}
            aria-label="将此授权码归集绑定到当前账号"
            onclick={submitClaimCode}
          >
            归集到账号
          </button>
        </div>
      {/if}

      {#if accountLicenses.length === 0}
        <div class="acct-empty-note">
          当前账号下暂无已归集的专业版授权；免登录购买后也可在上方输入 <code class="mono">PS-</code> 或 <code class="mono">FWP-</code> 全家桶通票归集到账号。
        </div>
      {:else}
        <div class="licenses-list">
          {#each accountLicenses as lic (lic.licenseId)}
            <div class="lic-item">
              <div class="lic-head">
                <div class="lic-title">
                  <strong>{formatLicenseTierName(lic.tier, lic.planScope)}</strong>
                  <span class="mono code-chip">{lic.codeMasked || lic.licenseId}</span>
                  <span
                    class="status-chip"
                    class:revoked={lic.status === 'revoked' || lic.status === 'expired'}
                    class:pending={lic.status === 'unactivated'}
                    class:merged={lic.status === 'merged'}
                  >
                    {lic.status === 'active'
                      ? '生效中'
                      : lic.status === 'unactivated'
                        ? `待首次激活（激活起算 ${(lic.durationYears ?? 0) > 0 ? `${lic.durationYears} 年` : `${lic.durationDays || 365} 天`}）`
                        : lic.status === 'merged'
                          ? '已合并叠加'
                          : lic.status === 'expired'
                            ? '已过期'
                            : lic.status === 'revoked'
                              ? '已退款失效'
                              : lic.status}
                  </span>
                  {#if lic.autoUpgradedToLifetime}
                    <span class="gold-pill">满 3 年自动永久</span>
                  {:else if lic.tier === 'pro_yearly' && lic.status !== 'merged' && lic.status !== 'revoked'}
                    {#if (lic.cumulativeYears ?? 0) > 0 || (lic.durationYears ?? 0) > 0}
                      <span class="meta-pill mono">
                        累计 {lic.cumulativeYears || lic.durationYears}/{AUTO_UPGRADE_LIFETIME_YEARS} 年
                      </span>
                    {:else if (lic.durationDays ?? 0) > 0}
                      <span class="meta-pill mono">自定义 {lic.durationDays} 天</span>
                    {/if}
                  {/if}
                </div>
                <div class="lic-quotas mono">
                  <span>已绑 {lic.activeDevicesCount}/{lic.maxDevices} 台</span>
                  <span class="quota-pill" class:low={lic.remainingUnbinds30d === 0}>
                    本月剩余换机解绑 {lic.remainingUnbinds30d}/{lic.maxUnbinds30d || 2}
                  </span>
                </div>
              </div>

              {#if lic.devices.length === 0}
                <p class="no-dev">
                  {#if lic.status === 'merged'}
                    该激活码已合并叠加至主授权{lic.mergedIntoLicenseId ? `（${lic.mergedIntoLicenseId}）` : ''}，无需单独绑定设备。
                  {:else if lic.status === 'unactivated'}
                    尚未激活计时，点击上方「同步云端授权」即可激活本机并开始计算有效期。
                  {:else}
                    尚未绑定任何电脑，点击上方「同步云端授权」即可自动绑定本机。
                  {/if}
                </p>
              {:else}
                <div class="device-list">
                  {#each lic.devices as dev (dev.deviceIdHash)}
                    <div class="device-row">
                      <div class="dev-main">
                        <div class="dev-name-row">
                          <Icon name="monitor" size={14} />
                          <strong>{dev.deviceLabel || '未命名电脑'}</strong>
                          {#if dev.isCurrentDevice}
                            <span class="curr-badge">当前电脑</span>
                          {/if}
                          <span class="plat-tag mono">{dev.platform || 'desktop'}</span>
                        </div>
                        <div class="dev-sub mono">
                          标识 {dev.deviceIdMasked} · 最近活跃 {formatEpochDate(dev.lastSeenAt || dev.activatedAt)}
                        </div>
                      </div>
                      {#if onUnbindDevice}
                        {@const unbindKey = `${lic.licenseId}:${dev.deviceIdHash}`}
                        {#if confirmUnbindKey === unbindKey}
                          <div class="inline-confirm-group">
                            <button
                              type="button"
                              class="btn btn-sm btn-danger"
                              disabled={syncingAccount || lic.remainingUnbinds30d <= 0}
                              aria-label={`确认远程解绑设备 ${dev.deviceLabel || dev.deviceIdMasked}`}
                              onclick={() => {
                                confirmUnbindKey = null;
                                onUnbindDevice(lic.licenseId, dev.deviceIdHash);
                              }}
                            >
                              确认解绑
                            </button>
                            <button
                              type="button"
                              class="btn btn-sm btn-secondary"
                              aria-label="取消远程解绑"
                              onclick={() => (confirmUnbindKey = null)}
                            >
                              取消
                            </button>
                          </div>
                        {:else}
                          <button
                            type="button"
                            class="btn btn-sm btn-secondary"
                            disabled={syncingAccount || lic.remainingUnbinds30d <= 0}
                            title={lic.remainingUnbinds30d <= 0
                              ? '30 天内换机解绑次数已达上限（2 次），请稍后再试或联系客服'
                              : '远程解绑此电脑并释放名额'}
                            aria-label={`远程解绑设备 ${dev.deviceLabel || dev.deviceIdMasked}`}
                            onclick={() => (confirmUnbindKey = unbindKey)}
                          >
                            远程解绑
                          </button>
                        {/if}
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </section>

  <!-- 3. Balanced 2-Column Pricing Grid (Clean Typography, Zero Nested Cards) -->
  <section class="pricing-grid" aria-label="专业版统一授权方案">
    <!-- Card 1 (Featured): ¥30 Lifetime -->
    <article class="card plan-card featured-plan">
      <div class="plan-top">
        <div class="plan-badges">
          <span class="badge-pro">
            <Icon name="crown" size={11} />
            推荐 · 最划算
          </span>
          {#if lifetimeSavingsYuan > 0}
            <span class="plan-tag">比连买 {AUTO_UPGRADE_LIFETIME_YEARS} 年立省 ¥{lifetimeSavingsYuan}</span>
          {/if}
        </div>
        <h3>{lifetimePlan.name}</h3>
        <p class="plan-desc">{lifetimePlan.desc}</p>
      </div>

      <div class="plan-price-row">
        <span class="plan-price mono">{lifetimePlan.priceLabel}</span>
        <span class="plan-price-note">一次买断 · 永久使用</span>
      </div>

      <ul class="plan-features">
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span><strong>最多支持 {lifetimePlan.maxDevices} 台 Windows / macOS 电脑</strong>（支持换机解绑）</span>
        </li>
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span><strong>{lifetimePlan.v2UpgradePolicy}</strong></span>
        </li>
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span>解锁全部专业功能：无限贴图、长截图、录屏 GIF、离线识字、图床上传与截图美化</span>
        </li>
      </ul>

      <div class="plan-actions">
        <button
          type="button"
          class="btn btn-primary plan-cta"
          aria-label={`免登录立即买断永久版 ${lifetimePlan.priceLabel} 并自动解锁`}
          onclick={() => triggerBuyPlan(lifetimePlan)}
        >
          <Icon name="zap" size={14} />
          立即买断 {lifetimePlan.priceLabel}（免登录扫码解锁）
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="在官网浏览器页面查看并购买永久买断版"
          onclick={() => onOpenUrl(buildPlanCheckoutUrl(lifetimePlan.id))}
        >
          官网查看
          <Icon name="external-link" size={13} />
        </button>
      </div>
    </article>

    <!-- Card 2: ¥11/year with 3-Year Auto-Upgrade to Permanent -->
    <article class="card plan-card">
      <div class="plan-top">
        <div class="plan-badges">
          <span class="meta-pill">
            <Icon name="sparkles" size={11} />
            满 3 年自动升级永久
          </span>
          <span class="plan-tag">绝不自动续扣</span>
        </div>
        <h3>{yearlyPlan.name}</h3>
        <p class="plan-desc">{yearlyPlan.desc}</p>
      </div>

      <div class="plan-price-row">
        <span class="plan-price mono">{yearlyPlan.priceLabel}</span>
        <span class="plan-price-note">365 天 · 可逐年叠加</span>
      </div>

      <div class="yearly-ladder">
        <span>第 1 年 {yearlyPriceShort}</span>
        <Icon name="chevron-right" size={12} />
        <span>第 2 年 {yearlyPriceShort}</span>
        <Icon name="chevron-right" size={12} />
        <strong class="ladder-goal">第 {AUTO_UPGRADE_LIFETIME_YEARS} 年即刻自动永久</strong>
      </div>

      <ul class="plan-features">
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span><strong>最多支持 {yearlyPlan.maxDevices} 台 Windows / macOS 电脑</strong>（断网可用 30 天）</span>
        </li>
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span>支持续费或叠加 1 年 / 2 年 / 3 年激活码，累计满 3 年自动转为永久版</span>
        </li>
        <li>
          <Icon name="check" size={14} class="feat-check" />
          <span>到期平滑回退免费版，绝不静默扣费，所有本地截图与历史零丢失</span>
        </li>
      </ul>

      <div class="plan-actions">
        <button
          type="button"
          class="btn btn-soft plan-cta"
          aria-label={`免登录立即购买按年订阅版 ${yearlyPlan.priceLabel}`}
          onclick={() => triggerBuyPlan(yearlyPlan)}
        >
          立即购买 {yearlyPlan.priceLabel}（免登录）
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="在官网浏览器页面查看并购买按年订阅版"
          onclick={() => onOpenUrl(buildPlanCheckoutUrl(yearlyPlan.id))}
        >
          官网查看
          <Icon name="external-link" size={13} />
        </button>
      </div>
    </article>
  </section>

  <!-- 4. Collapsible Activation Code & Offline Activation -->
  <details class="card fold-card" bind:open={licenseFoldOpen} bind:this={licenseSectionEl}>
    <summary class="fold-summary">
      <span class="fold-title">
        <Icon name="key" size={15} />
        已有授权码 / 离线激活
      </span>
      <span class="fold-hint">
        输入 PS- / FWP- 授权码或解绑当前电脑
        <Icon name="chevron-down" size={14} />
      </span>
    </summary>
    <div class="fold-body">
      <p class="muted">
        支持 <strong>1 年 / 2 年 / 3 年或永久激活码</strong>（<code class="mono">PS-XXXX-XXXX-XXXX-XXXX</code>）及 <strong>FWPT 全家桶通票</strong>（<code class="mono">FWP-XXXX-XXXX-XXXX-XXXX</code>）：有效期激活码从<strong>客户端首次激活起算</strong>；在本机继续输入新的按年激活码将自动累加顺延有效期，<strong>累计满 3 年即自动升级为永久专业版</strong>（换机可点下方解绑释放名额）。
      </p>
      <div class="license-row">
        <input
          type="text"
          class="field-input mono"
          bind:this={licenseInputEl}
          bind:value={licenseInput}
          placeholder="粘贴 PS- 或 FWP- 全家桶通票授权码…"
          aria-label="输入专业版授权码或 FWPT 全家桶通票"
          onkeydown={(e) => !e.isComposing && e.keyCode !== 229 && e.key === 'Enter' && submitLicense()}
        />
        <button
          type="button"
          class="btn btn-primary"
          disabled={activating || !licenseInput.trim()}
          aria-label="验证并激活专业版授权码"
          onclick={submitLicense}
        >
          {activating ? '激活中…' : '立即激活'}
        </button>
        {#if entitlement.isPro && entitlement.tier !== 'pro_trial'}
          {#if confirmDeactivateSelf}
            <button
              type="button"
              class="btn btn-danger"
              disabled={activating}
              aria-label="确认解绑当前电脑授权"
              onclick={() => {
                confirmDeactivateSelf = false;
                onDeactivateLicense();
              }}
            >
              确认解绑本机
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              disabled={activating}
              aria-label="取消解绑当前电脑"
              onclick={() => (confirmDeactivateSelf = false)}
            >
              取消
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-danger"
              disabled={activating}
              aria-label="解绑当前电脑授权以便转移到新电脑"
              onclick={() => (confirmDeactivateSelf = true)}
            >
              解绑当前电脑
            </button>
          {/if}
        {/if}
      </div>

      <details class="sub-fold">
        <summary>内网无网环境离线激活（获取本机申请码）</summary>
        <div class="sub-fold-body">
          <p class="muted">
            专网 / 断网电脑可先点击获取「本机申请码」发给客服或管理员签发绑定本机的离线凭证，再粘贴下方完成本地离线激活。
          </p>
          <div class="device-code-row">
            <input
              type="text"
              class="field-input mono"
              readonly
              value={deviceRequestCode || '点击右侧按钮读取本机申请码'}
              aria-label="当前电脑的离线授权申请码"
            />
            {#if onGetDeviceRequestCode}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={loadingDeviceCode}
                aria-label="获取当前电脑的离线授权申请码"
                onclick={handleFetchDeviceCode}
              >
                {loadingDeviceCode ? '读取中…' : '获取本机申请码'}
              </button>
            {/if}
            {#if deviceRequestCode}
              <button
                type="button"
                class="btn btn-sm btn-soft"
                aria-label="复制本机申请码"
                onclick={() => copyWithFeedback(deviceRequestCode, '本机申请码')}
              >
                <Icon name="copy" size={13} />
                复制
              </button>
            {/if}
          </div>
          <div class="license-row">
            <input
              type="text"
              class="field-input mono"
              bind:value={offlineVoucherInput}
              placeholder="粘贴客服签发的离线授权凭证…"
              aria-label="粘贴企业或无网环境的离线授权凭证"
            />
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={activating || !offlineVoucherInput.trim()}
              aria-label="使用离线授权凭证激活专业版"
              onclick={submitOfflineVoucher}
            >
              本地离线激活
            </button>
          </div>
        </div>
      </details>
    </div>
  </details>

  <!-- 5. Enterprise / Team & Trust Info Rows -->
  <section class="info-grid" aria-label="企业采购与服务承诺">
    <div class="card info-strip">
      <div class="info-head">
        <Icon name="building" size={16} />
        <strong>企业 / 团队批量授权（10 台起订）</strong>
      </div>
      <p class="muted">
        支持按年/永久阶梯报价、批量签发 1/2/3 年或永久激活码、正规收据/对公开票及内网离线授权。HarmonyOS PC 版通过华为应用市场原生内购结算，请按需选购避免重复购买。
      </p>
      <div>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="发送邮件咨询企业团队批量授权与开票"
          onclick={() => onOpenUrl(enterpriseMailtoUrl)}
        >
          邮件咨询企业采购
          <Icon name="external-link" size={12} />
        </button>
      </div>
    </div>

    <div class="card info-strip trust-card">
      <div class="info-head trust-head">
        <Icon name="shield-check" size={16} />
        <strong>7 天无理由退款 · 24 小时内处理</strong>
      </div>
      <p class="muted">
        所有截图、录屏与识字均 100% 本机离线完成，绝不上传个人内容；支持收据与企业对公授权，联系
        <span class="mono selectable">{SUPPORT_EMAIL}</span>。
      </p>
      <div class="trust-links">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="在软件内查看用户服务协议"
          onclick={() => onOpenLegalDoc('terms')}
        >
          用户协议
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="在软件内查看隐私政策与双清单"
          onclick={() => onOpenLegalDoc('privacy')}
        >
          隐私政策
        </button>
      </div>
    </div>
  </section>

  <!-- 6. Clean Free vs Pro Matrix -->
  <section class="card block">
    <div class="block-head">
      <h3>免费版 vs 专业版权益对比</h3>
      <span class="muted">全部专业功能支持 {TRIAL_DURATION_DAYS} 天零门槛免费体验</span>
    </div>
    <div class="matrix">
      <div class="m-head">
        <span>功能模块</span>
        <span>免费版</span>
        <span>专业版 Pro</span>
      </div>
      {#each FEATURE_TIER_MATRIX as row (row.featureId)}
        <div class="m-row">
          <span class="m-label">{row.label}</span>
          <span class={row.isFree ? 'free-ok' : 'free-dim'}>{row.freeText}</span>
          <span class="pro-ok">{row.proText}</span>
        </div>
      {/each}
    </div>
  </section>

  <!-- Local Usage Summary -->
  <section class="foot-meta">
    <span>本地使用统计（仅存本机不上传）：浏览 {metrics.paywallViews} · 体验 {metrics.trialStarts} · 激活 {metrics.purchaseSuccesses}</span>
    {#if copyFeedback}
      <span class="copy-toast">{copyFeedback}</span>
    {/if}
  </section>
</div>

<!-- Double-Billing Prevention Modal for Yearly -> Lifetime Upgrade -->
{#if showDoubleBillingModal && pendingPlanForUpgrade}
  {@const targetPlan = pendingPlanForUpgrade}
  <div
    class="modal-scrim studio-modal-scrim"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label="按年订阅升级永久版提示"
    onmousedown={(e) => {
      if (e.target === e.currentTarget) {
        showDoubleBillingModal = false;
        pendingPlanForUpgrade = null;
      }
    }}
  >
    <div class="modal-box studio-modal-card">
      <h3>按年订阅升级永久买断提示</h3>
      <p>
        您当前已有生效中的按年订阅。升级为永久买断版前，建议先确认是否已取消其他应用商店的自动续费，避免重复扣费。
      </p>
      <div class="modal-actions">
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="取消升级"
          onclick={() => {
            showDoubleBillingModal = false;
            pendingPlanForUpgrade = null;
          }}
        >
          取消
        </button>
        <button
          type="button"
          class="btn btn-primary"
          aria-label="我已知晓并继续购买永久买断版"
          onclick={() => {
            showDoubleBillingModal = false;
            pendingPlanForUpgrade = null;
            if (onCreateInAppOrder) {
              void startInAppCheckout(targetPlan);
            } else {
              onOpenUrl(buildPlanCheckoutUrl(targetPlan.id));
            }
          }}
        >
          我已知晓，继续购买
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- In-App Quick Purchase Modal (Zero Login Wall, Strict-CSP Local QR Images, 3s Auto-Poll) -->
{#if checkoutOpen}
  <div
    class="modal-scrim studio-modal-scrim"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label="应用内快速购买专业版"
    onmousedown={(e) => {
      if (e.target === e.currentTarget) {
        // Protect uncopied paid guest license codes from accidental scrim clicks (matches Esc guard).
        if (checkoutPaidResult?.licenseCode) {
          return;
        }
        if (checkoutPaidResult) {
          finishCheckoutPaid();
        } else {
          closeCheckoutModal();
        }
      }
    }}
  >
    <div class="checkout-modal studio-modal-card">
      <div class="cm-head">
        <div>
          <h3>快速购买 · {checkoutPlan.name}</h3>
          <p class="muted">免登录直接下单 · 扫码付款核验后本机自动解锁 · 7 天无理由退款</p>
        </div>
        <button
          type="button"
          class="btn btn-sm btn-secondary icon-only"
          aria-label="关闭购买弹窗"
          onclick={() => (checkoutPaidResult ? finishCheckoutPaid() : closeCheckoutModal())}
        >
          <Icon name="x" size={14} />
        </button>
      </div>

      {#if checkoutError}
        <div class="cm-alert err" role="alert">{checkoutError}</div>
      {/if}

      {#if copyFeedback}
        <div class="cm-alert ok" role="status">
          <Icon name="check" size={13} />
          {copyFeedback}
        </div>
      {/if}

      {#if checkoutPaidResult}
        <div class="cm-paid">
          <div class="paid-icon">
            <Icon name="check" size={24} strokeWidth={2.4} />
          </div>
          <h4>
            {checkoutPaidResult.autoActivated
              ? '支付已确认，本机已自动解锁专业版！'
              : '支付已确认！请复制下方专属授权码完成激活'}
          </h4>
          <p>{checkoutPaidResult.message || '所有专业功能现已生效，您可以立即继续使用。'}</p>
          {#if checkoutPaidResult.licenseCode}
            <div class="paid-code-box">
              <span class="muted">请妥善保存您的专属授权码（换机或重装可随时复用）：</span>
              <div class="paid-code-row">
                <code class="mono paid-code selectable">{checkoutPaidResult.licenseCode}</code>
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  aria-label="复制专属激活码"
                  onclick={() => copyWithFeedback(checkoutPaidResult?.licenseCode ?? '', '专属激活码')}
                >
                  <Icon name="copy" size={13} />
                  复制激活码
                </button>
              </div>
            </div>
          {/if}
          <button
            type="button"
            class="btn btn-primary"
            aria-label="完成购买并关闭弹窗"
            onclick={finishCheckoutPaid}
          >
            <Icon name="check" size={14} />
            完成并继续使用
          </button>
        </div>
      {:else}
        <div class="cm-summary">
          <div>
            <strong>{checkoutPlan.name}</strong>
            <span class="muted">最多 {checkoutPlan.maxDevices} 台电脑 · {checkoutPlan.v2UpgradePolicy || '全功能解锁'}</span>
          </div>
          <div class="cm-amount mono">¥{checkoutOrder?.amountYuan || (checkoutPlan.priceFen / 100).toFixed(2)}</div>
        </div>

        <div class="cm-order-box">
          <div>
            <span class="muted">订单号（转账时请务必备注此单号，核验后秒级自动解锁）</span>
            <strong class="mono selectable cm-order-id">
              {checkoutCreating ? '正在生成订单…' : checkoutOrder?.orderId || '生成失败'}
            </strong>
          </div>
          {#if checkoutOrder?.orderId}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="复制订单号到剪贴板"
              onclick={() => copyWithFeedback(checkoutOrder?.orderId ?? '', '订单号')}
            >
              <Icon name="copy" size={13} />
              复制单号
            </button>
          {/if}
        </div>

        <div class="cm-tabs" role="tablist" aria-label="选择扫码支付方式">
          <button
            type="button"
            class="cm-tab"
            class:active={checkoutChannel === 'wechat'}
            role="tab"
            aria-selected={checkoutChannel === 'wechat'}
            aria-label="切换到微信扫码支付"
            onclick={() => switchCheckoutChannel('wechat')}
          >
            <span class="pay-dot wx"></span>
            微信扫码支付
          </button>
          <button
            type="button"
            class="cm-tab"
            class:active={checkoutChannel === 'alipay'}
            role="tab"
            aria-selected={checkoutChannel === 'alipay'}
            aria-label="切换到支付宝扫码支付"
            onclick={() => switchCheckoutChannel('alipay')}
          >
            <span class="pay-dot ali"></span>
            支付宝扫码支付
          </button>
        </div>

        <div class="cm-qr-stage">
          <img
            src={checkoutChannel === 'alipay' ? '/qr/alipay.png' : '/qr/wechat.png'}
            alt={checkoutChannel === 'alipay' ? '支付宝收款二维码' : '微信支付收款二维码'}
            class="cm-qr-img"
            width="186"
            height="186"
          />
          <div class="cm-qr-tip">
            请使用 <strong>{checkoutChannel === 'alipay' ? '支付宝' : '微信'}</strong> 扫码支付
            <strong>¥{checkoutOrder?.amountYuan || (checkoutPlan.priceFen / 100).toFixed(2)}</strong>，并在转账备注中粘贴订单号
            <code class="mono">{checkoutOrder?.orderId || '—'}</code>。
          </div>
        </div>

        {#if checkoutNotice}
          <div class="cm-alert info" role="status">{checkoutNotice}</div>
        {/if}

        <div class="cm-footer">
          <span class="muted">每 3 秒自动检测入账 · 客服：{SUPPORT_EMAIL}</span>
          <div class="cm-foot-btns">
            {#if !checkoutOrder && !checkoutCreating}
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label="重试生成订单"
                onclick={() => createOrderNow(checkoutPlan, checkoutChannel)}
              >
                重试下单
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-sm btn-primary"
                disabled={checkoutPolling || checkoutCreating}
                aria-label="立即查询订单支付状态"
                onclick={() => checkOrderNow(true)}
              >
                <Icon name={checkoutPolling ? 'loader' : 'refresh'} size={13} />
                {checkoutPolling ? '查询中…' : '我已支付，立即查询'}
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="在浏览器官网打开购买页"
              onclick={() => onOpenUrl(buildPlanCheckoutUrl(checkoutPlan.id))}
            >
              官网打开
              <Icon name="external-link" size={12} />
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#if onLoginAccountDirect}
  <AccountLoginModal
    open={loginModalOpen}
    onClose={() => (loginModalOpen = false)}
    onLoginSubmit={onLoginAccountDirect}
    onRegisterSubmit={onRegisterAccountDirect}
  />
{/if}

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  h2,
  h3,
  h4 {
    margin: 0;
    letter-spacing: -0.015em;
  }

  h2 {
    font-size: 18px;
    font-weight: 700;
    line-height: 1.3;
  }

  h3 {
    font-size: 14.5px;
    font-weight: 700;
    line-height: 1.35;
  }

  /* 1. Status Hero — Clean Studio Surface with Subtle Ambient Glow */
  .hero {
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    position: relative;
    overflow: hidden;
  }

  .hero.is-pro {
    background:
      radial-gradient(460px 180px at 0% 0%, color-mix(in srgb, var(--brand-primary) 7%, transparent), transparent 72%),
      var(--bg-card);
  }

  .hero-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .hero-main {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    flex: 1;
  }

  .hero-sub {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .pill-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 2px;
  }

  .tier-pill,
  .meta-pill,
  .gold-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
  }

  .tier-pill {
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .tier-pill.pro {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .meta-pill {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .gold-pill {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
    border: 1px solid var(--pro-badge-border);
  }

  .hero-cta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 5px;
    flex-shrink: 0;
  }

  .hero-cta-note {
    font-size: 11px;
    color: var(--text-muted);
  }

  .warn-chip {
    padding: 6px 11px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 600;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  /* 3-Year Milestone integrated cleanly without a nested card box */
  .hero-milestone {
    padding-top: 14px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .milestone-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
  }

  .milestone-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .milestone-count {
    font-size: 12px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .milestone-track {
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    overflow: hidden;
  }

  .milestone-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    background: linear-gradient(90deg, var(--brand-primary), #3b82f6);
    transition: width 260ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .milestone-note {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .hero-footer {
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .offline-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .offline-meta strong {
    color: var(--text-primary);
  }

  /* 2. Prominent Always-Visible FWPT Account Panel */
  .account-panel {
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .acct-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .acct-identity {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 1;
  }

  .acct-icon-tile {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    background: var(--brand-soft);
    color: var(--brand-text);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .acct-avatar {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    background: linear-gradient(135deg, var(--brand-primary), #3b82f6);
    color: #ffffff;
    font-weight: 700;
    font-size: 15px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .acct-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .acct-title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .status-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
  }

  .status-tag.neutral {
    background: var(--bg-input);
    color: var(--text-muted);
  }

  .status-tag.ok {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .status-tag.waiting {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .acct-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  .acct-divider {
    height: 1px;
    background: var(--border-subtle);
  }

  .acct-empty-note {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .claim-row,
  .license-row,
  .device-code-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }

  .field-input {
    flex: 1;
    min-width: 240px;
    height: 34px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .field-input:focus {
    outline: none;
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 3px var(--brand-soft);
  }

  .licenses-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .lic-item {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .lic-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .lic-title {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .code-chip {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .status-chip {
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .status-chip.revoked {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .status-chip.pending {
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .status-chip.merged {
    background: var(--bg-card);
    color: var(--text-muted);
    border: 1px solid var(--border-subtle);
  }

  .lic-quotas {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-secondary);
    flex-wrap: wrap;
  }

  .quota-pill {
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .quota-pill.low {
    background: var(--status-warning-bg);
    color: var(--status-warning);
    border-color: transparent;
  }

  .no-dev {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .device-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .device-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .inline-confirm-group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .dev-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .dev-name-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }

  .curr-badge {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .plat-tag {
    font-size: 10px;
    color: var(--text-muted);
  }

  .dev-sub {
    font-size: 11px;
    color: var(--text-muted);
  }

  /* 3. Balanced 2-Column Pricing Grid — Crisp Alignment & Zero Nested Boxes */
  .pricing-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  @media (max-width: 720px) {
    .pricing-grid {
      grid-template-columns: 1fr;
    }
  }

  .plan-card {
    padding: 22px 22px 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    position: relative;
    overflow: hidden;
  }

  .featured-plan {
    border-color: color-mix(in srgb, var(--brand-primary) 42%, var(--border-subtle));
    box-shadow: var(--shadow-md);
    background:
      linear-gradient(180deg, color-mix(in srgb, var(--brand-primary) 5.5%, transparent) 0%, transparent 110px),
      var(--bg-card);
  }

  .plan-top {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .plan-badges {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
    margin-bottom: 2px;
  }

  .plan-tag {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .plan-top h3 {
    font-size: 17px;
    font-weight: 750;
  }

  .plan-desc {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.55;
    min-height: 38px;
  }

  /* Perfectly baseline-aligned price row across both cards */
  .plan-price-row {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
    padding: 2px 0;
  }

  .plan-price {
    font-size: 30px;
    font-weight: 800;
    letter-spacing: -0.025em;
    color: var(--text-primary);
    line-height: 1;
  }

  .featured-plan .plan-price {
    color: var(--brand-text);
  }

  .plan-price-note {
    font-size: 12px;
    color: var(--text-muted);
    font-weight: 500;
  }

  .yearly-ladder {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 8px 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .ladder-goal {
    color: var(--brand-text);
    font-weight: 700;
  }

  .plan-features {
    margin: 0;
    padding: 14px 0 0;
    border-top: 1px solid var(--border-subtle);
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 9px;
    flex: 1;
    font-size: 12.2px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .plan-features li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .plan-features li strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .plan-features :global(.feat-check) {
    color: var(--status-success);
    margin-top: 2px;
  }

  .plan-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 4px;
  }

  .plan-cta {
    flex: 1;
    min-height: 38px;
    font-size: 12.5px;
  }

  /* 4. Activation Code Accordion */
  .fold-card {
    padding: 0;
    overflow: hidden;
  }

  .fold-summary {
    padding: 14px 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    cursor: pointer;
    font-size: 13.5px;
    font-weight: 650;
    color: var(--text-primary);
    list-style: none;
    user-select: none;
  }

  .fold-summary::-webkit-details-marker {
    display: none;
  }

  .fold-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .fold-hint {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .fold-body {
    padding: 14px 18px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-top: 1px solid var(--border-subtle);
  }

  .sub-fold {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
  }

  .sub-fold summary {
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .sub-fold-body {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* 5. Enterprise & Trust 2-Column Info Grid */
  .info-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  @media (max-width: 720px) {
    .info-grid {
      grid-template-columns: 1fr;
    }
  }

  .info-strip {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .info-head {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--text-primary);
  }

  .trust-card {
    background:
      linear-gradient(180deg, color-mix(in srgb, var(--status-success) 5%, transparent) 0%, transparent 90px),
      var(--bg-card);
  }

  .trust-head {
    color: var(--status-success);
  }

  .trust-links {
    display: flex;
    gap: 7px;
    flex-wrap: wrap;
    margin-top: auto;
  }

  .muted {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.55;
  }

  /* 6. Comparison Matrix */
  .block {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .block-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .matrix {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    overflow: hidden;
  }

  .m-head,
  .m-row {
    display: grid;
    grid-template-columns: 2.1fr 1fr 1.3fr;
    gap: 10px;
    padding: 10px 14px;
    font-size: 12px;
    align-items: center;
  }

  .m-head {
    background: var(--bg-input);
    font-weight: 700;
    color: var(--text-secondary);
  }

  .m-row {
    border-top: 1px solid var(--border-subtle);
    transition: background-color 120ms ease;
  }

  .m-row:hover {
    background: var(--bg-card-hover);
  }

  .m-label {
    font-weight: 500;
    color: var(--text-primary);
  }

  .free-ok {
    color: var(--status-success);
    font-weight: 600;
  }

  .free-dim {
    color: var(--text-muted);
  }

  .pro-ok {
    color: var(--brand-text);
    font-weight: 600;
  }

  .foot-meta {
    padding: 2px 4px 8px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .copy-toast {
    color: var(--status-success);
    font-weight: 600;
  }

  /* Modals */
  .modal-scrim {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .modal-box {
    width: 100%;
    max-width: 440px;
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-shadow: var(--shadow-lg);
  }

  .modal-box p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.6;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .checkout-modal {
    width: 100%;
    max-width: 486px;
    max-height: 92vh;
    overflow-y: auto;
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 13px;
    box-shadow: var(--shadow-lg);
  }

  .cm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .icon-only {
    width: 28px;
    padding: 0;
  }

  .cm-summary {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .cm-summary > div:first-child {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 13px;
  }

  .cm-amount {
    font-size: 24px;
    font-weight: 800;
    color: var(--brand-text);
  }

  .cm-order-box {
    padding: 10px 13px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-strong);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .cm-order-box > div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .cm-order-id {
    font-size: 13.5px;
    color: var(--text-primary);
  }

  .cm-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .cm-tab {
    height: 36px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
  }

  .cm-tab.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .pay-dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
  }

  .pay-dot.wx {
    background: #16a34a;
  }

  .pay-dot.ali {
    background: #1677ff;
  }

  .cm-qr-stage {
    padding: 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
  }

  .cm-qr-img {
    width: 186px;
    height: 186px;
    object-fit: contain;
    background: #ffffff;
    padding: 6px;
    border-radius: 10px;
    border: 1px solid rgba(15, 23, 42, 0.08);
  }

  .cm-qr-tip {
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .cm-alert {
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    line-height: 1.45;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .cm-alert.err {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .cm-alert.info {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .cm-alert.ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    font-weight: 600;
  }

  .cm-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .cm-foot-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .cm-paid {
    padding: 18px;
    border-radius: var(--radius-md);
    background: var(--status-success-bg);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .paid-icon {
    width: 46px;
    height: 46px;
    border-radius: 99px;
    background: var(--status-success);
    color: #ffffff;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .cm-paid h4 {
    font-size: 15.5px;
    font-weight: 750;
    color: var(--status-success);
  }

  .cm-paid p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .paid-code-box {
    width: 100%;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .paid-code-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .paid-code {
    font-size: 14px;
    font-weight: 700;
    color: var(--brand-text);
  }
</style>
