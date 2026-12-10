<script lang="ts">
  import { onDestroy } from 'svelte';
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
    refreshingLease?: boolean;
    onStartTrial: () => void;
    onActivateLicense: (licenseKey: string) => void;
    onActivateLicenseOnline?: (licenseKey: string) => void;
    onDeactivateLicense: () => void;
    onLoginAccount?: () => void;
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
    refreshingLease = false,
    onStartTrial,
    onActivateLicense,
    onActivateLicenseOnline,
    onDeactivateLicense,
    onLoginAccount,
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
  let showDoubleBillingModal = $state(false);
  let pendingPlanForUpgrade = $state<CommercialPlanSpec | null>(null);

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

  async function createOrderNow(plan: CommercialPlanSpec, channel: 'wechat' | 'alipay'): Promise<void> {
    if (!onCreateInAppOrder) return;
    stopCheckoutPolling();
    checkoutCreating = true;
    checkoutError = '';
    checkoutNotice = '';
    checkoutPaidResult = null;
    checkoutOrder = null;
    try {
      const order = await onCreateInAppOrder(plan.id, channel, undefined);
      if (destroyed || !checkoutOpen) return;
      checkoutOrder = order;
      if (onPollInAppOrderStatus) {
        pollInterval = setInterval(() => {
          void checkOrderNow(false);
        }, 3000);
      }
    } catch (err) {
      if (!destroyed) {
        checkoutError = `创建订单失败：${String(err)}`;
      }
    } finally {
      if (!destroyed) {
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
    checkoutPolling = true;
    if (manual) {
      checkoutError = '';
      checkoutNotice = '正在查询订单支付状态…';
    }
    try {
      const res = await onPollInAppOrderStatus(
        checkoutOrder.orderId,
        checkoutOrder.guestAccessToken || undefined
      );
      if (destroyed) return;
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
    const hasModal = showDoubleBillingModal || checkoutOpen;
    const hasPaidCode = Boolean(checkoutOpen && checkoutPaidResult?.licenseCode);
    onModalStateChange?.({ hasModal, hasPaidCode });
  });

  function handleModalKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key !== 'Escape') return;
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
      // Protect paid guest license code from accidental Escape dismissal before the user copies it
      if (checkoutPaidResult?.licenseCode) {
        return;
      }
      closeCheckoutModal();
    }
  }
</script>

<svelte:window onkeydown={handleModalKeyDown} />

<div class="tab-wrap">
  <!-- 1. Clean Status Hero Card + 7-Day Free Experience CTA -->
  <section class="card hero">
    <div class="hero-left">
      <div class="pill-row">
        <span class="tier-pill" class:pro={entitlement.isPro}>
          {entitlement.isPro ? '专业版已解锁' : '免费版'}
        </span>
        {#if entitlement.tier === 'pro_trial'}
          <span class="trial-pill mono">体验剩余 {remainingTrialLabel}</span>
        {:else if entitlement.isPro && entitlement.maxDevices > 0}
          <span class="scope-pill mono">
            {entitlement.planScope === 'all_platforms' ? '全平台' : '桌面版'} · 已绑定 {entitlement.boundDevicesCount}/{entitlement.maxDevices} 台电脑
          </span>
        {/if}
        {#if entitlement.tier === 'pro_lifetime' && entitlement.autoUpgradedToLifetime}
          <span class="gold-upgrade-pill">🎉 累计满 {upgradeThreshold} 年 · 已自动升级永久专业版</span>
        {/if}
      </div>
      <h2>{tierTitle}</h2>
      <p>
        {#if entitlement.tier === 'pro_lifetime'}
          授权编号 <span class="mono">{entitlement.licenseId}</span> · 已覆盖 v1.x 全系列桌面端功能更新，本地离线可流畅使用。
        {:else if entitlement.tier === 'pro_yearly'}
          授权编号 <span class="mono">{entitlement.licenseId}</span> · 有效期至
          <span class="mono">{formatEpochDate(entitlement.expiresAt)}</span>。
        {:else if entitlement.tier === 'pro_trial'}
          您正在体验全部专业功能（剩余 {remainingTrialLabel}）。体验结束后自动恢复免费版，绝不自动扣费。
        {:else}
          基础截图、手动马赛克与模糊、多图导出 PDF、取色扫码与同时 5 张置顶贴图永久免费；专业版支持 {TRIAL_DURATION_DAYS} 天零门槛免费体验。
        {/if}
      </p>

      {#if entitlement.tier === 'pro_yearly'}
        <div class="upgrade-progress-box" aria-label="满 3 年自动升级永久专业版进度">
          <div class="up-head">
            <strong>✨ 满 {upgradeThreshold} 年自动升级永久进度</strong>
            <span class="mono up-count">已累计 {cumYears} / {upgradeThreshold} 年</span>
          </div>
          <div class="up-track" role="progressbar" aria-valuenow={cumYears} aria-valuemin={0} aria-valuemax={upgradeThreshold}>
            <div class="up-fill" style:width={`${upgradeProgressPct}%`}></div>
          </div>
          <div class="up-note">
            {#if remainingUpgradeYears > 0}
              再续费或叠加 <strong>{remainingUpgradeYears} 年</strong> 激活码即自动升级为永久专业版（无需补差价）
            {:else}
              已达到 {upgradeThreshold} 年升级门槛，联网刷新即可同步永久专业版状态
            {/if}
          </div>
        </div>
      {/if}

      {#if entitlement.isPro && entitlement.tier !== 'pro_trial' && entitlement.leaseExpiresAt > 0}
        <div class="offline-strip">
          <span class="mono">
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
              {refreshingLease ? '刷新中…' : '🔄 立即刷新状态'}
            </button>
          {/if}
        </div>
      {/if}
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
          🎁 开启 {TRIAL_DURATION_DAYS} 天免费体验
        </button>
        <span class="hero-cta-note">免注册免绑卡 · 到期自动恢复免费版，绝不自动扣费</span>
      </div>
    {:else if entitlement.trial.clockTampered}
      <div class="warn-chip">检测到系统时间异常，请校准系统时钟后继续</div>
    {/if}
  </section>

  <!-- 2. Clean Unified 2-Card Pricing Grid (¥30 Lifetime & ¥11/yr with 3-Year Auto-Lifetime) -->
  <section class="pricing-grid-two" aria-label="专业版统一授权方案">
    <!-- Card 1 (Featured): ¥30 Lifetime -->
    <div class="card plan-card featured-plan">
      <div class="pc-head">
        <div class="hp-badges">
          <span class="badge-pro">🔥 推荐 · 最划算</span>
          <span class="hp-sub-badge">比连买 3 年立省 ¥3</span>
        </div>
        <div class="pc-title-row">
          <div>
            <h3>{lifetimePlan.name}</h3>
            <p class="hp-desc">{lifetimePlan.desc}</p>
          </div>
          <div class="hp-price-box">
            <div class="hp-price">{lifetimePlan.priceLabel}</div>
            <span class="hp-price-note">一次买断 · 永久使用</span>
          </div>
        </div>
      </div>

      <div class="hp-bullets">
        <div class="hp-bullet">✓ <strong>最多支持 {lifetimePlan.maxDevices} 台 Windows / macOS 电脑</strong>（支持换机解绑）</div>
        <div class="hp-bullet">✓ <strong>{lifetimePlan.v2UpgradePolicy}</strong></div>
        <div class="hp-bullet">✓ 解锁全部专业功能：无限贴图、长截图、录屏 GIF、离线识字、图床上传与截图美化</div>
      </div>

      <div class="hp-actions">
        <button
          type="button"
          class="btn btn-primary hp-cta"
          aria-label="免登录立即买断永久版 30 元并自动解锁"
          onclick={() => triggerBuyPlan(lifetimePlan)}
        >
          ⚡ 立即买断 ¥30（免登录，扫码自动解锁）
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="在官网浏览器页面查看并购买永久买断版"
          onclick={() => onOpenUrl(buildPlanCheckoutUrl(lifetimePlan.id))}
        >
          去官网购买 ↗
        </button>
      </div>
    </div>

    <!-- Card 2: ¥11/year with 3-Year Auto-Upgrade to Permanent -->
    <div class="card plan-card yearly-plan">
      <div class="pc-head">
        <div class="hp-badges">
          <span class="badge-soft">✨ 满 3 年自动升级永久</span>
          <span class="hp-sub-badge">绝不自动续扣</span>
        </div>
        <div class="pc-title-row">
          <div>
            <h3>{yearlyPlan.name}</h3>
            <p class="hp-desc">{yearlyPlan.desc}</p>
          </div>
          <div class="hp-price-box">
            <div class="hp-price">{yearlyPlan.priceLabel}</div>
            <span class="hp-price-note">365 天 · 可逐年叠加</span>
          </div>
        </div>
      </div>

      <div class="auto-upgrade-steps">
        <span>第 1 年 ¥11</span>
        <span class="arrow">→</span>
        <span>第 2 年 ¥11</span>
        <span class="arrow">→</span>
        <span class="step-final">第 3 年满 3 年即刻自动升级永久</span>
      </div>

      <div class="hp-bullets">
        <div class="hp-bullet">✓ <strong>最多支持 {yearlyPlan.maxDevices} 台 Windows / macOS 电脑</strong>（断网可用 30 天）</div>
        <div class="hp-bullet">✓ 支持续费或叠加 1 年 / 2 年 / 3 年激活码，累计满 3 年即自动转为永久版</div>
        <div class="hp-bullet">✓ 到期平滑回退免费版，绝不静默扣费，所有本地截图与历史零丢失</div>
      </div>

      <div class="hp-actions">
        <button
          type="button"
          class="btn btn-soft hp-cta"
          aria-label="免登录立即购买按年订阅版 11 元每年"
          onclick={() => triggerBuyPlan(yearlyPlan)}
        >
          立即购买 ¥11 / 年（免登录）
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="在官网浏览器页面查看并购买按年订阅版"
          onclick={() => onOpenUrl(buildPlanCheckoutUrl(yearlyPlan.id))}
        >
          去官网购买 ↗
        </button>
      </div>
    </div>
  </section>

  <!-- 3. Compact Enterprise / Team & HarmonyOS IAP Info Strip -->
  <section class="card enterprise-strip" aria-label="企业团队批量授权与鸿蒙电脑版说明">
    <div class="ent-copy">
      <div>
        <strong>🏢 企业 / 团队批量授权（10 台起订）</strong>
        <span class="muted">支持按年/永久阶梯报价、批量签发 1/2/3 年或永久激活码、正规收据/对公开票及内网离线授权。</span>
      </div>
      <div class="iap-inline muted">
        <strong>鸿蒙电脑版说明：</strong>HarmonyOS PC 版通过华为应用市场原生内购结算，Windows / macOS 桌面版通过本页统一方案激活，请按需选购避免重复购买。
      </div>
    </div>
    <button
      type="button"
      class="btn btn-sm btn-secondary"
      aria-label="发送邮件咨询企业团队批量授权与开票"
      onclick={() => onOpenUrl(enterpriseMailtoUrl)}
    >
      邮件咨询企业采购 ↗
    </button>
  </section>

  <!-- 4. Trust & 7-Day Refund Guarantee Strip -->
  <section class="card trust-strip" aria-label="退款保障与服务承诺">
    <div class="trust-main">
      <strong>🛡 7 天无理由退款 · 24 小时内处理 · 支持开具收据 / 企业对公授权</strong>
      <span>所有截图、录屏与识字均 100% 本机离线完成，绝不上传您的个人内容；如有任何问题随时联系 <span class="mono selectable">{SUPPORT_EMAIL}</span>。</span>
    </div>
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
  </section>

  <!-- 5. Collapsible Activation Code & Air-Gapped Offline Activation (Collapsed by Default) -->
  <details class="card fold-card">
    <summary class="fold-summary">
      <span>已有授权码 / 离线激活</span>
      <span class="fold-hint">输入 PS- 授权码或解绑当前电脑 ▾</span>
    </summary>
    <div class="fold-body">
      <p class="muted">
        支持 <strong>1 年 / 2 年 / 3 年或永久激活码</strong>（<code class="mono">PS-XXXX-XXXX-XXXX-XXXX</code>）：有效期激活码从<strong>客户端首次激活起算</strong>；在本机继续输入新的按年激活码将自动累加顺延有效期，<strong>累计满 3 年即自动升级为永久专业版</strong>（换机可点下方解绑释放名额）。
      </p>
      <div class="license-row">
        <input
          type="text"
          class="license-input mono"
          bind:value={licenseInput}
          placeholder="粘贴 PS-XXXX-XXXX-XXXX-XXXX 授权码…"
          aria-label="输入专业版授权码"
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
          <button
            type="button"
            class="btn btn-danger"
            disabled={activating}
            aria-label="解绑当前电脑授权以便转移到新电脑"
            onclick={onDeactivateLicense}
          >
            解绑当前电脑
          </button>
        {/if}
      </div>

      <!-- Nested Enterprise Air-Gapped Offline Activation -->
      <details class="sub-fold">
        <summary>内网无网环境离线激活（获取本机申请码）</summary>
        <div class="sub-fold-body">
          <p class="muted">
            专网 / 断网电脑可先点击获取「本机申请码」发给客服或管理员签发绑定本机的离线凭证，再粘贴下方完成本地离线激活。
          </p>
          <div class="device-code-row">
            <input
              type="text"
              class="license-input mono"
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
                📋 复制
              </button>
            {/if}
          </div>
          <div class="license-row">
            <input
              type="text"
              class="license-input mono"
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

  <!-- 6. Collapsible Official Account & Multi-Device Management (Auto-Open ONLY if Logged In) -->
  <details class="card fold-card" open={isAccountLoggedIn}>
    <summary class="fold-summary">
      <span>
        官方账号登录与多台设备管理
        {#if isAccountLoggedIn}
          <span class="acct-pill-inline">● {displayAccountName}</span>
        {/if}
      </span>
      <span class="fold-hint">{isAccountLoggedIn ? '管理已绑电脑与换机解绑 ▾' : '选填 · 用于多机同步与远程换机 ▾'}</span>
    </summary>
    <div class="fold-body">
      {#if !isAccountLoggedIn}
        <div class="acct-logged-out">
          <p class="muted">
            购买与使用均<strong>无需强制登录</strong>。如果您有多台电脑需要统一同步授权、查看全部已绑电脑或一键远程换机，可随时登录 FWPT 官方账号。
          </p>
          {#if onLoginAccount}
            <button
              type="button"
              class="btn btn-primary"
              disabled={syncingAccount}
              aria-label="登录 FWPT 官方账号以同步多台设备授权"
              onclick={onLoginAccount}
            >
              {syncingAccount ? '等待浏览器完成登录…' : '🔑 登录 FWPT 官方账号'}
            </button>
          {/if}
        </div>
      {:else}
        <div class="acct-header">
          <div class="acct-profile">
            <div class="acct-avatar">{displayAccountName.slice(0, 1).toUpperCase()}</div>
            <div class="acct-meta">
              <strong>{displayAccountName}</strong>
              <span class="mono">{displayAccountEmail || entitlement.accountId || '已登录官方账号'}</span>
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
                {syncingAccount ? '同步中…' : '🔄 同步云端授权'}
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
                退出账号
              </button>
            {/if}
          </div>
        </div>

        {#if onClaimLicenseCode}
          <div class="claim-row">
            <input
              type="text"
              class="license-input mono"
              bind:value={claimInput}
              placeholder="将已购买的 PS-XXXX-... 授权码归集到当前账号统一管理"
              aria-label="输入独立授权码以归集到当前官方账号"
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
          <div class="empty-licenses">
            <span>当前账号下暂无已归集的专业版授权；免登录购买后也可在上方输入 <code class="mono">PS-</code> 授权码归集到账号。</span>
          </div>
        {:else}
          <div class="licenses-list">
            {#each accountLicenses as lic (lic.licenseId)}
              <div class="lic-box">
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
                      <span class="gold-chip">★ 满 3 年自动永久</span>
                    {:else if lic.tier === 'pro_yearly' && lic.status !== 'merged' && lic.status !== 'revoked'}
                      {#if (lic.cumulativeYears ?? 0) > 0 || (lic.durationYears ?? 0) > 0}
                        <span class="cum-chip mono">
                          累计 {lic.cumulativeYears || lic.durationYears}/{AUTO_UPGRADE_LIFETIME_YEARS} 年
                        </span>
                      {:else if (lic.durationDays ?? 0) > 0}
                        <span class="cum-chip mono">
                          自定义 {lic.durationDays} 天
                        </span>
                      {/if}
                    {/if}
                  </div>
                  <div class="lic-quotas mono">
                    <span>已绑 {lic.activeDevicesCount}/{lic.maxDevices} 台</span>
                    <span class="quota-badge" class:low={lic.remainingUnbinds30d === 0}>
                      本月剩余换机解绑：{lic.remainingUnbinds30d} / {lic.maxUnbinds30d || 2}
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
                  <div class="device-table">
                    {#each lic.devices as dev (dev.deviceIdHash)}
                      <div class="device-row">
                        <div class="dev-main">
                          <div class="dev-name-row">
                            <strong>{dev.deviceLabel || '未命名电脑'}</strong>
                            {#if dev.isCurrentDevice}
                              <span class="curr-badge">当前电脑</span>
                            {/if}
                            <span class="plat-tag mono">{dev.platform || 'desktop'}</span>
                          </div>
                          <div class="dev-sub mono">
                            标识：{dev.deviceIdMasked} · 最近使用：{formatEpochDate(dev.lastSeenAt || dev.activatedAt)}
                          </div>
                        </div>
                        {#if onUnbindDevice}
                          <button
                            type="button"
                            class="btn btn-sm btn-secondary"
                            disabled={syncingAccount || lic.remainingUnbinds30d <= 0}
                            title={lic.remainingUnbinds30d <= 0
                              ? '30 天内换机解绑次数已达上限（2 次），请稍后再试或联系客服'
                              : '远程解绑此电脑并释放名额'}
                            aria-label={`远程解绑设备 ${dev.deviceLabel || dev.deviceIdMasked}`}
                            onclick={() => onUnbindDevice(lic.licenseId, dev.deviceIdHash)}
                          >
                            远程解绑
                          </button>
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
    </div>
  </details>

  <!-- 7. Clean Free vs Pro Matrix -->
  <section class="card block">
    <h3>免费版 vs 专业版权益对比（所有专业功能支持 {TRIAL_DURATION_DAYS} 天免费体验）</h3>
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
  <section class="card foot-meta">
    <span>本地使用统计（仅存本机不上传）：浏览 {metrics.paywallViews} · 体验 {metrics.trialStarts} · 激活 {metrics.purchaseSuccesses}</span>
    {#if copyFeedback}
      <span class="copy-toast">{copyFeedback}</span>
    {/if}
  </section>
</div>

<!-- Double-Billing Prevention Modal for Yearly -> Lifetime Upgrade -->
{#if showDoubleBillingModal && pendingPlanForUpgrade}
  {@const targetPlan = pendingPlanForUpgrade}
  <div class="modal-scrim" role="dialog" aria-modal="true" aria-label="按年订阅升级永久版提示">
    <div class="modal-box card">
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
  <div class="modal-scrim" role="dialog" aria-modal="true" aria-label="应用内快速购买专业版">
    <div class="checkout-modal card">
      <div class="cm-head">
        <div>
          <h3>快速购买 · {checkoutPlan.name}</h3>
          <p class="muted">免登录直接下单 · 扫码付款核验后本机自动解锁 · 7 天无理由退款（24 小时内处理）</p>
        </div>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="关闭购买弹窗"
          onclick={() => (checkoutPaidResult ? finishCheckoutPaid() : closeCheckoutModal())}
        >
          ✕
        </button>
      </div>

      {#if checkoutError}
        <div class="cm-alert err" role="alert">{checkoutError}</div>
      {/if}

      {#if copyFeedback}
        <div class="cm-alert ok" role="status">✓ {copyFeedback}</div>
      {/if}

      {#if checkoutPaidResult}
        <div class="cm-paid">
          <div class="paid-emoji">🎉</div>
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
                  📋 复制激活码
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
            ✓ 完成并继续使用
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
              📋 复制单号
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
            💚 微信扫码支付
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
            💙 支付宝扫码支付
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
          <span class="muted">每 3 秒自动检测入账状态 · 客服：{SUPPORT_EMAIL}</span>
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
                {checkoutPolling ? '查询中…' : '🔄 我已支付，立即查询'}
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="在浏览器官网打开购买页"
              onclick={() => onOpenUrl(buildPlanCheckoutUrl(checkoutPlan.id))}
            >
              官网打开 ↗
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 13px;
  }

  h2,
  h3,
  h4 {
    margin: 0;
  }

  h2 {
    font-size: 17px;
    font-weight: 800;
  }

  h3 {
    font-size: 14.5px;
    font-weight: 700;
  }

  .hero {
    padding: 16px 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
    border-color: var(--brand-primary);
  }

  .hero-left {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 660px;
  }

  .hero-left p {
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
  }

  .tier-pill {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .tier-pill.pro {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .trial-pill,
  .scope-pill {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .offline-strip {
    margin-top: 2px;
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .hero-cta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }

  .hero-cta-note {
    font-size: 11px;
    color: var(--text-muted);
  }

  .warn-chip {
    padding: 6px 10px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 600;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .gold-upgrade-pill {
    padding: 2px 10px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 800;
    background: rgba(245, 158, 11, 0.18);
    color: #d97706;
    border: 1px solid rgba(245, 158, 11, 0.36);
  }

  .upgrade-progress-box {
    margin-top: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .up-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }

  .up-count {
    font-weight: 800;
    color: var(--brand-text);
  }

  .up-track {
    height: 7px;
    border-radius: 99px;
    background: var(--border-subtle);
    overflow: hidden;
  }

  .up-fill {
    height: 100%;
    border-radius: 99px;
    background: linear-gradient(90deg, var(--brand-primary), #f59e0b);
    transition: width 0.25s ease;
  }

  .up-note {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  /* Unified 2-Card Pricing Grid */
  .pricing-grid-two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    gap: 12px;
  }

  .plan-card {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .featured-plan {
    border: 2px solid var(--brand-primary);
    background: var(--brand-soft);
  }

  .yearly-plan {
    border: 1px solid var(--border-subtle);
  }

  .pc-head {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pc-title-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .hp-badges {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 4px;
  }

  .hp-sub-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--bg-card);
    color: var(--brand-text);
    border: 1px solid var(--border-subtle);
  }

  .pc-title-row h3 {
    font-size: 17px;
    font-weight: 800;
  }

  .hp-desc {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .hp-price-box {
    text-align: right;
    flex-shrink: 0;
  }

  .hp-price {
    font-size: 28px;
    font-weight: 800;
    color: var(--brand-text);
    line-height: 1.08;
  }

  .hp-price-note {
    font-size: 11px;
    color: var(--text-muted);
  }

  .auto-upgrade-steps {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background: rgba(245, 158, 11, 0.12);
    border: 1px dashed rgba(245, 158, 11, 0.4);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .auto-upgrade-steps .arrow {
    color: var(--text-muted);
  }

  .auto-upgrade-steps .step-final {
    color: #d97706;
    font-weight: 800;
  }

  .hp-bullets {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
    color: var(--text-primary);
    flex: 1;
  }

  .hp-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .hp-cta {
    min-height: 38px;
    padding: 0 16px;
    font-size: 13px;
    font-weight: 700;
  }

  .enterprise-strip {
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    border-style: dashed;
  }

  .ent-copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-width: 260px;
    font-size: 12.5px;
  }

  .ent-copy strong {
    margin-right: 6px;
  }

  .iap-inline {
    font-size: 11.5px;
  }

  /* Trust & Refund Strip */
  .trust-strip {
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    background: var(--status-success-bg);
    border-color: transparent;
  }

  .trust-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .trust-main span {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .trust-links {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  /* Collapsible Details Cards */
  .fold-card {
    padding: 0;
    overflow: hidden;
  }

  .fold-summary {
    padding: 13px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    cursor: pointer;
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
    list-style: none;
    user-select: none;
  }

  .fold-summary::-webkit-details-marker {
    display: none;
  }

  .fold-hint {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .acct-pill-inline {
    margin-left: 8px;
    font-size: 11px;
    font-weight: 600;
    padding: 1px 8px;
    border-radius: 99px;
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .fold-body {
    padding: 0 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-top: 1px solid var(--border-subtle);
    padding-top: 13px;
  }

  .badge-soft {
    font-size: 10.5px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .muted {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .license-row,
  .claim-row,
  .device-code-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }

  .license-input {
    flex: 1;
    min-width: 240px;
    height: 34px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .sub-fold {
    padding: 9px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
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

  .acct-logged-out {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .acct-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .acct-profile {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .acct-avatar {
    width: 34px;
    height: 34px;
    border-radius: 99px;
    background: var(--brand-primary);
    color: #ffffff;
    font-weight: 800;
    font-size: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .acct-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: 12px;
  }

  .acct-meta span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .acct-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .empty-licenses {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .licenses-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .lic-box {
    padding: 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 9px;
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
    padding: 1px 7px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .status-chip {
    font-size: 10.5px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 99px;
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

  .gold-chip {
    font-size: 10.5px;
    font-weight: 800;
    padding: 1px 8px;
    border-radius: 99px;
    background: rgba(245, 158, 11, 0.18);
    color: #d97706;
  }

  .cum-chip {
    font-size: 10.5px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 99px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .lic-quotas {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-secondary);
    flex-wrap: wrap;
  }

  .quota-badge {
    padding: 2px 7px;
    border-radius: 99px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .quota-badge.low {
    background: var(--status-warning-bg);
    color: var(--status-warning);
    border-color: transparent;
  }

  .no-dev {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .device-table {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .device-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-wrap: wrap;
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
    border-radius: 99px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .plat-tag {
    font-size: 10px;
    color: var(--text-muted);
  }

  .dev-sub {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .block {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 11px;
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
    grid-template-columns: 2.2fr 1fr 1.3fr;
    gap: 10px;
    padding: 9px 12px;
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
    padding: 10px 14px;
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
    font-weight: 700;
  }

  /* Modals */
  .modal-scrim {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(5px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .modal-box {
    width: 100%;
    max-width: 440px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: var(--shadow-lg);
  }

  .modal-box p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .checkout-modal {
    width: 100%;
    max-width: 490px;
    max-height: 92vh;
    overflow-y: auto;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: var(--shadow-lg);
  }

  .cm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .cm-summary {
    padding: 11px 13px;
    border-radius: var(--radius-md);
    background: var(--brand-soft);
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
    padding: 9px 12px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--brand-primary);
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
    height: 34px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
  }

  .cm-tab.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .cm-qr-stage {
    padding: 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 9px;
    text-align: center;
  }

  .cm-qr-img {
    width: 186px;
    height: 186px;
    object-fit: contain;
    background: #ffffff;
    padding: 6px;
    border-radius: 8px;
    border: 1px solid rgba(0, 0, 0, 0.08);
  }

  .cm-qr-tip {
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .cm-alert {
    padding: 8px 11px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    line-height: 1.45;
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
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  .cm-foot-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .cm-paid {
    padding: 16px;
    border-radius: var(--radius-md);
    background: var(--status-success-bg);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .paid-emoji {
    font-size: 32px;
  }

  .cm-paid h4 {
    font-size: 15.5px;
    font-weight: 800;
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
