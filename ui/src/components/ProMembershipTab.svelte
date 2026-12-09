<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { LegalDocTab } from '../lib/legalDocs';
  import {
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
    COMMERCIAL_PLANS.find((p) => p.id === 'desktop_lifetime') ?? COMMERCIAL_PLANS[0]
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

  const heroPlan = $derived(
    COMMERCIAL_PLANS.find((p) => p.id === 'desktop_lifetime') ?? COMMERCIAL_PLANS[0]
  );
  const secondaryPlans = $derived(
    COMMERCIAL_PLANS.filter((p) => p.id !== 'desktop_lifetime')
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

  <!-- 2. Hero Recommended Plan — Single-Focus ¥48 Lifetime Card -->
  <section class="card hero-plan" aria-label="推荐购买方案：永久买断版">
    <div class="hp-top">
      <div>
        <div class="hp-badges">
          <span class="badge-pro">🔥 推荐 · 最受欢迎</span>
          <span class="hp-sub-badge">免登录直接购码 · 自动解锁本机</span>
        </div>
        <h3>{heroPlan.name}</h3>
        <p class="hp-desc">{heroPlan.desc}</p>
      </div>
      <div class="hp-price-box">
        <div class="hp-price">{heroPlan.priceLabel}</div>
        <span class="hp-price-note">一次买断 · 无自动续费</span>
      </div>
    </div>

    <div class="hp-bullets">
      <div class="hp-bullet">✓ <strong>最多支持 {heroPlan.maxDevices} 台 Windows / macOS 电脑</strong>（支持换机解绑）</div>
      <div class="hp-bullet">✓ <strong>{heroPlan.v2UpgradePolicy}</strong></div>
      <div class="hp-bullet">✓ 解锁无限置顶贴图、高清录屏、滚动长截图、离线识字与智能打码、截图美化与多图拼图</div>
    </div>

    <div class="hp-actions">
      <button
        type="button"
        class="btn btn-primary hp-cta"
        aria-label="免登录立即购买永久买断版 48 元并自动解锁"
        onclick={() => triggerBuyPlan(heroPlan)}
      >
        ⚡ 立即购买 ¥48（免登录，扫码自动解锁）
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="在官网浏览器页面查看并购买永久买断版"
        onclick={() => onOpenUrl(buildPlanCheckoutUrl(heroPlan.id))}
      >
        去官网购买 ↗
      </button>
    </div>
  </section>

  <!-- 3. Collapsible Secondary Plans & Enterprise Licensing -->
  <details class="card fold-card">
    <summary class="fold-summary">
      <span>展开其他方案（按年 ¥18/年 · 全平台 5 台 ¥68 · 企业批量与开票）</span>
      <span class="fold-hint">按需灵活选择 ▾</span>
    </summary>
    <div class="fold-body">
      <div class="secondary-grid">
        {#each secondaryPlans as plan (plan.id)}
          <div class="sec-plan">
            <div class="sec-head">
              <strong>{plan.name}</strong>
              {#if plan.badge}
                <span class="badge-soft">{plan.badge}</span>
              {/if}
            </div>
            <div class="sec-price">{plan.priceLabel}</div>
            <div class="sec-quota mono">
              {plan.planScope === 'all_platforms' ? 'Windows / macOS + 鸿蒙 PC' : 'Windows / macOS'} · 最多 {plan.maxDevices} 台
            </div>
            <p class="sec-desc">{plan.desc}</p>
            {#if plan.v2UpgradePolicy}
              <div class="sec-v2">{plan.v2UpgradePolicy}</div>
            {/if}
            <button
              type="button"
              class="btn btn-sm btn-primary full"
              aria-label={`免登录立即购买 ${plan.name} ${plan.priceLabel}`}
              onclick={() => triggerBuyPlan(plan)}
            >
              立即购买（免登录）
            </button>
          </div>
        {/each}

        <div class="sec-plan enterprise-plan">
          <div class="sec-head">
            <strong>🏢 企业 / 团队批量授权</strong>
            <span class="badge-soft">支持对公开票</span>
          </div>
          <div class="sec-price">按席位优惠</div>
          <div class="sec-quota">10 台起订 · 专属内网离线方案</div>
          <p class="sec-desc">
            支持企业采购合同、正规收据/发票协助、多席位统一管理与专网无网环境设备绑定激活。
          </p>
          <button
            type="button"
            class="btn btn-sm btn-secondary full"
            aria-label="发送邮件咨询企业团队批量授权与开票"
            onclick={() => onOpenUrl(enterpriseMailtoUrl)}
          >
            邮件咨询企业采购 ↗
          </button>
        </div>
      </div>

      <div class="iap-note">
        <strong>鸿蒙电脑版说明：</strong>鸿蒙 PC 版通过华为应用市场原生内购结算，桌面版（Windows / macOS）通过本页直接激活；按实际使用的设备平台选购即可，避免重复购买。
      </div>
    </div>
  </details>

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
        已有 <code class="mono">PS-XXXX-XXXX-XXXX-XXXX</code> 授权码？直接粘贴下方即可激活本机专业版（如已购码但换了电脑，可点下方解绑释放名额）。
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
                    <span class="status-chip" class:revoked={lic.status !== 'active'}>
                      {lic.status === 'active'
                        ? '生效中'
                        : lic.status === 'expired'
                          ? '已过期'
                          : lic.status === 'revoked'
                            ? '已退款失效'
                            : lic.status}
                    </span>
                  </div>
                  <div class="lic-quotas mono">
                    <span>已绑 {lic.activeDevicesCount}/{lic.maxDevices} 台</span>
                    <span class="quota-badge" class:low={lic.remainingUnbinds30d === 0}>
                      本月剩余换机解绑：{lic.remainingUnbinds30d} / {lic.maxUnbinds30d || 2}
                    </span>
                  </div>
                </div>

                {#if lic.devices.length === 0}
                  <p class="no-dev">尚未绑定任何电脑，点击上方「同步云端授权」即可自动绑定本机。</p>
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

  /* Hero Recommended Plan Card */
  .hero-plan {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 13px;
    border: 2px solid var(--brand-primary);
    background: var(--brand-soft);
  }

  .hp-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .hp-badges {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 6px;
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

  .hp-top h3 {
    font-size: 18px;
    font-weight: 800;
  }

  .hp-desc {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .hp-price-box {
    text-align: right;
  }

  .hp-price {
    font-size: 32px;
    font-weight: 800;
    color: var(--brand-text);
    line-height: 1.05;
  }

  .hp-price-note {
    font-size: 11px;
    color: var(--text-muted);
  }

  .hp-bullets {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .hp-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .hp-cta {
    min-height: 40px;
    padding: 0 20px;
    font-size: 13.5px;
    font-weight: 700;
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

  .secondary-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 10px;
  }

  .sec-plan {
    padding: 13px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .enterprise-plan {
    border-style: dashed;
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 13px;
  }

  .badge-soft {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 99px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .sec-price {
    font-size: 20px;
    font-weight: 800;
    color: var(--brand-text);
  }

  .sec-quota {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .sec-desc {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.45;
    flex: 1;
  }

  .sec-v2 {
    font-size: 11px;
    color: var(--status-success);
    font-weight: 600;
  }

  .full {
    width: 100%;
  }

  .iap-note {
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.5;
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
