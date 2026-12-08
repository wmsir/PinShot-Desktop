<script lang="ts">
  import {
    COMMERCIAL_PLANS,
    FEATURE_TIER_MATRIX,
    PRICING_PAGE_URL,
    PRIVACY_POLICY_URL,
    SUPPORT_EMAIL,
    buildPlanCheckoutUrl,
    formatEpochDate,
    formatTrialRemainingText,
    type AccountEntitlementsSnapshot,
    type CommercialPlanSpec,
    type EntitlementStatus,
    type FwptAccountProfile,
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
    onOpenUrl,
  }: Props = $props();

  let licenseInput = $state('');
  let claimInput = $state('');
  let showDoubleBillingModal = $state(false);
  let pendingUpgradeUrl = $state(PRICING_PAGE_URL);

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
    const scopeTag = entitlement.planScope === 'all_platforms' ? '全平台' : '桌面端';
    switch (entitlement.tier) {
      case 'pro_lifetime':
        return `专业版 · ${scopeTag} v1.x 永久买断已激活`;
      case 'pro_yearly':
        return `专业版 · ${scopeTag}按年订阅生效中`;
      case 'pro_trial':
        return '专业版 · 3 天免费试用中';
      default:
        return '免费版（基础截图与打码永久免费）';
    }
  });

  const remainingTrialLabel = $derived(
    formatTrialRemainingText(entitlement.trial?.remainingMs ?? 0)
  );

  const trialEligible = $derived(
    !entitlement.isPro && !entitlement.trial.used && !entitlement.trial.clockTampered
  );

  function submitLicense(): void {
    const trimmed = licenseInput.trim();
    if (!trimmed) return;
    if (onActivateLicenseOnline) {
      onActivateLicenseOnline(trimmed);
    } else {
      onActivateLicense(trimmed);
    }
  }

  function submitOfflineLicense(): void {
    const trimmed = licenseInput.trim();
    if (!trimmed) return;
    onActivateLicense(trimmed);
  }

  function submitClaimCode(): void {
    const trimmed = claimInput.trim();
    if (!trimmed || !onClaimLicenseCode) return;
    onClaimLicenseCode(trimmed);
    claimInput = '';
  }

  function openPlanCheckout(plan: CommercialPlanSpec): void {
    const url = buildPlanCheckoutUrl(plan.id);
    if (entitlement.tier === 'pro_yearly' && plan.tier === 'pro_lifetime') {
      pendingUpgradeUrl = url;
      showDoubleBillingModal = true;
      return;
    }
    onOpenUrl(url);
  }

  function formatLicenseTierName(tier: string, scope: string): string {
    const scopeLabel = scope === 'all_platforms' ? '全平台' : '桌面端';
    if (tier === 'pro_lifetime') return `${scopeLabel} · v1.x 永久买断`;
    if (tier === 'pro_yearly') return `${scopeLabel} · 按年订阅`;
    return `${scopeLabel} · 授权`;
  }
</script>

<div class="tab-wrap">
  <!-- Status Hero -->
  <section class="card hero">
    <div class="hero-left">
      <div class="pill-row">
        <span class="tier-pill" class:pro={entitlement.isPro}>
          {entitlement.isPro ? 'PRO 已解锁' : 'FREE 免费版'}
        </span>
        {#if entitlement.isPro && entitlement.planScope === 'all_platforms'}
          <span class="scope-pill">全平台 5 台通行证</span>
        {:else if entitlement.isPro && entitlement.maxDevices > 0}
          <span class="scope-pill mono">已绑 {entitlement.boundDevicesCount || 1}/{entitlement.maxDevices} 台</span>
        {/if}
      </div>
      <h2>{tierTitle}</h2>
      <p class="subtitle">
        {#if entitlement.tier === 'pro_trial'}
          剩余 {remainingTrialLabel} · 全部 Pro 功能已解锁，到期自动恢复免费版，绝不自动扣费。
        {:else if entitlement.tier === 'pro_lifetime'}
          支持硬件指纹 + Ed25519 本地签名校验 · 覆盖 v1.x 全系列桌面端功能更新。
        {:else if entitlement.tier === 'pro_yearly'}
          当前为按年订阅{entitlement.expiresAt > 0 ? `（有效期至 ${formatEpochDate(entitlement.expiresAt)}）` : ''}；升级永久买断可随时在官网下单叠加。
        {:else if entitlement.clockTampered}
          检测到系统时间异常回拨，请校正系统时钟或登录 FWPT 账号同步云端授权。
        {:else}
          基础截图、手动马赛克/模糊、多图导出 PDF 与离线扫码永久免费；全部 Pro 功能支持 3 天零门槛试用。
        {/if}
      </p>

      {#if entitlement.isPro && entitlement.leaseExpiresAt > 0}
        <div class="lease-strip">
          <span class="mono">
            离线租约有效至 <strong>{formatEpochDate(entitlement.leaseExpiresAt)}</strong> · 联网自动续期
          </span>
          {#if onRefreshLease}
            <button
              type="button"
              class="btn btn-sm btn-soft"
              disabled={refreshingLease}
              aria-label="立即联网刷新 30 天离线租约"
              onclick={onRefreshLease}
            >
              {refreshingLease ? '刷新中…' : '🔄 立即刷新租约'}
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="hero-actions">
      {#if trialEligible}
        <button
          type="button"
          class="btn btn-primary"
          disabled={activating}
          aria-label="免费开启 3 天专业版全功能试用"
          onclick={onStartTrial}
        >
          🎁 开启 3 天免费试用
        </button>
      {/if}

      {#if entitlement.tier === 'pro_yearly' || entitlement.tier === 'pro_lifetime'}
        <button
          type="button"
          class="btn btn-secondary"
          disabled={activating}
          aria-label="解绑当前设备授权以换机转移"
          onclick={onDeactivateLicense}
        >
          解绑当前设备（换机转移）
        </button>
      {/if}
    </div>
  </section>

  <!-- FWPT OneID 2.0 Account Binding & Bound Devices Management -->
  <section class="card block account-card">
    <div class="section-head">
      <div>
        <h3>FWPT 官方账号与多端授权绑定</h3>
        <p class="subtitle">
          使用 FWPT OneID 2.0 登录，官网购买后自动同步至本机并管理全部已绑定设备（无需手动抄录长串授权码）。
        </p>
      </div>
      {#if isAccountLoggedIn}
        <div class="head-btns">
          {#if onSyncAccount}
            <button
              type="button"
              class="btn btn-sm btn-primary"
              disabled={syncingAccount}
              aria-label="同步 FWPT 云端账号授权与设备列表"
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
      {/if}
    </div>

    {#if !isAccountLoggedIn}
      <div class="account-cta-bar">
        <div class="account-cta-info">
          <strong>未登录 FWPT 账号</strong>
          <span>登录后可一键激活官网订单、跨电脑自动恢复 Pro 权限，并支持远程解绑旧电脑。</span>
        </div>
        <div class="head-btns">
          {#if onLoginAccount}
            <button
              type="button"
              class="btn btn-primary"
              disabled={syncingAccount}
              aria-label="在浏览器中使用 FWPT 官方账号登录或注册"
              onclick={onLoginAccount}
            >
              {syncingAccount ? '等待浏览器授权…' : '🔑 使用 FWPT 账号登录 / 注册'}
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-secondary"
            aria-label="打开官网定价与在线购买页面"
            onclick={() => onOpenUrl(PRICING_PAGE_URL)}
          >
            去官网在线购买 ↗
          </button>
        </div>
      </div>
    {:else}
      <div class="account-user-bar">
        <div class="avatar">{displayAccountName.slice(0, 1).toUpperCase()}</div>
        <div class="user-meta">
          <strong>{displayAccountName}</strong>
          <span class="mono">{displayAccountEmail || entitlement.accountId || '已通过 OneID 2.0 安全验证'}</span>
        </div>
        {#if accountSnapshot?.syncedAt}
          <span class="sync-time mono">已同步 · {formatEpochDate(accountSnapshot.syncedAt)}</span>
        {/if}
      </div>

      {#if onClaimLicenseCode}
        <div class="claim-row">
          <input
            type="text"
            class="license-input mono"
            bind:value={claimInput}
            placeholder="将已有独立授权码（PS-XXXX-...）归集绑定到当前 FWPT 账号"
            aria-label="输入待归集到账号的独立授权码"
            onkeydown={(e) => e.key === 'Enter' && submitClaimCode()}
          />
          <button
            type="button"
            class="btn btn-soft"
            disabled={syncingAccount || !claimInput.trim()}
            aria-label="将独立授权码归集到当前 FWPT 账号"
            onclick={submitClaimCode}
          >
            归集授权码到账号
          </button>
        </div>
      {/if}

      {#if accountLicenses.length === 0}
        <div class="empty-licenses">
          <span>当前账号下暂无已购 Pro 授权；在官网下单或归集已有授权码后，点击「同步云端授权」即刻生效。</span>
          <button
            type="button"
            class="btn btn-sm btn-primary"
            aria-label="前往官网在线选购瞬贴 PinShot Pro"
            onclick={() => onOpenUrl(PRICING_PAGE_URL)}
          >
            去官网在线购买并自动激活 ↗
          </button>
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
                          ? '已吊销'
                          : lic.status}
                  </span>
                </div>
                <div class="lic-quotas mono">
                  <span>已绑 {lic.activeDevicesCount}/{lic.maxDevices} 台</span>
                  <span class="quota-badge" class:low={lic.remainingUnbinds30d === 0}>
                    本月剩余换机解绑次数：{lic.remainingUnbinds30d} / {lic.maxUnbinds30d || 2}
                  </span>
                </div>
              </div>

              {#if lic.devices.length === 0}
                <p class="no-dev">尚未绑定任何设备，点击上方「同步云端授权」可自动绑定当前设备。</p>
              {:else}
                <div class="device-table">
                  {#each lic.devices as dev (dev.deviceIdHash)}
                    <div class="device-row">
                      <div class="dev-main">
                        <div class="dev-name-row">
                          <strong>{dev.deviceLabel || '未命名设备'}</strong>
                          {#if dev.isCurrentDevice}
                            <span class="curr-badge">当前设备</span>
                          {/if}
                          <span class="plat-tag mono">{dev.platform || 'desktop'}</span>
                        </div>
                        <div class="dev-sub mono">
                          ID：{dev.deviceIdMasked} · 最近活跃：{formatEpochDate(dev.lastSeenAt || dev.activatedAt)}
                        </div>
                      </div>
                      {#if onUnbindDevice}
                        <button
                          type="button"
                          class="btn btn-sm btn-secondary"
                          disabled={syncingAccount || lic.remainingUnbinds30d <= 0}
                          title={lic.remainingUnbinds30d <= 0 ? '30 天内换机解绑额度已达上限（2 次），请稍后再试' : '远程解绑此设备并释放名额'}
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
  </section>

  <!-- 4 Transparent Commercial Pricing Tiers -->
  {#if entitlement.tier !== 'pro_lifetime' || entitlement.planScope !== 'all_platforms'}
    <section class="card block">
      <div class="section-head">
        <div>
          <h3>透明商业定价（支持官网微信 / 支付宝下单并自动写入账号）</h3>
          <p class="subtitle">
            鸿蒙电脑版（HarmonyOS 5）按华为应用市场规范内置华为 IAP 支付；购买「全平台通行证」或在桌面端登录同一 FWPT 账号，可畅享最多 5 台设备统一管理。
          </p>
        </div>
        <button
          type="button"
          class="btn btn-sm btn-soft"
          aria-label="在浏览器打开官网定价与在线购买页"
          onclick={() => onOpenUrl(PRICING_PAGE_URL)}
        >
          去官网在线购买 ↗
        </button>
      </div>

      <div class="pricing-grid">
        {#each COMMERCIAL_PLANS as plan (plan.id)}
          <div class="card plan" class:featured={plan.featured}>
            <div class="plan-head">
              <div class="plan-name-col">
                <strong>{plan.name}</strong>
                <div class="plan-tags">
                  {#if plan.badge}
                    <span class="badge-pro">{plan.badge}</span>
                  {/if}
                  <span class="dev-cap mono">{plan.maxDevices} 台设备</span>
                </div>
              </div>
              <span class="price">{plan.priceLabel}</span>
            </div>
            <p class="plan-desc">{plan.desc}</p>
            <button
              type="button"
              class="btn {plan.featured ? 'btn-primary' : 'btn-secondary'}"
              aria-label={`前往官网购买 ${plan.name}（${plan.priceLabel}）`}
              onclick={() => openPlanCheckout(plan)}
            >
              去官网在线购买并自动激活 ↗
            </button>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Standalone / Offline Ed25519 License Key Activation -->
  <section class="card block">
    <h3>独立授权码 / 纯离线 Ed25519 令牌激活</h3>
    <p class="subtitle">
      已有 <code>PS-XXXX-...</code> 授权码或 <code>PINSHOT1.&lt;payload&gt;.&lt;signature&gt;</code> 离线签章令牌时，可直接粘贴下方完成激活（无网环境支持纯离线 Ed25519 本地验签）。
    </p>
    <div class="license-row">
      <input
        type="text"
        class="license-input mono"
        bind:value={licenseInput}
        placeholder="粘贴 PS-XXXX-... 授权码或 PINSHOT1.<payload>.<signature> 离线令牌"
        aria-label="输入专业版授权码或离线签章令牌"
        onkeydown={(e) => e.key === 'Enter' && submitLicense()}
      />
      <button
        type="button"
        class="btn btn-primary"
        disabled={activating || !licenseInput.trim()}
        aria-label="在线校验并激活专业版授权码"
        onclick={submitLicense}
      >
        {activating ? '激活中…' : onActivateLicenseOnline ? '在线激活 / 自动回退' : '立即验签激活'}
      </button>
      {#if onActivateLicenseOnline}
        <button
          type="button"
          class="btn btn-secondary"
          disabled={activating || !licenseInput.trim()}
          aria-label="纯离线 Ed25519 验签激活专业版授权码"
          onclick={submitOfflineLicense}
        >
          纯离线验签
        </button>
      {/if}
    </div>
  </section>

  <!-- Canonical Feature Tier Matrix -->
  <section class="card block">
    <h3>免费版 vs 专业版权益明细（所有 Pro 权益均支持 3 天全功能免费试用）</h3>
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>核心功能</th>
            <th>免费版</th>
            <th>专业版 Pro</th>
          </tr>
        </thead>
        <tbody>
          {#each FEATURE_TIER_MATRIX as row (row.featureId)}
            <tr>
              <td>{row.label}</td>
              <td class:free-ok={row.isFree}>{row.freeText}</td>
              <td class="pro-ok">{row.proText}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>

  <!-- Local Privacy-Safe Funnel Summary & Legal Footer -->
  <section class="card block footer-card">
    <div class="funnel-row mono">
      <span>本地计数（仅存本机，不上传）：</span>
      <span>付费页浏览 {metrics.paywallViews}</span>
      <span>· 试用开启 {metrics.trialStarts}</span>
      <span>· 授权激活 {metrics.purchaseSuccesses}</span>
    </div>
    <div class="legal-row">
      <span>售后与退款支持：{SUPPORT_EMAIL}</span>
      <button
        type="button"
        class="link-btn"
        aria-label="查看隐私政策与授权说明"
        onclick={() => onOpenUrl(PRIVACY_POLICY_URL)}
      >
        隐私政策与授权说明 ↗
      </button>
    </div>
  </section>
</div>

{#if showDoubleBillingModal}
  <div class="scrim" role="dialog" aria-modal="true" aria-label="升级永久买断提醒">
    <div class="modal card">
      <h3>升级为永久买断版提醒</h3>
      <p>
        您当前处于「按年订阅」有效期内。升级为「v1.x 永久买断版」后，官网订单生效将立即以永久授权优先覆盖；若您曾通过第三方渠道开启自动续费，请同步关闭原年费续订以避免重复扣费。
      </p>
      <div class="modal-actions">
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="暂不升级并关闭提醒"
          onclick={() => (showDoubleBillingModal = false)}
        >
          返回
        </button>
        <button
          type="button"
          class="btn btn-primary"
          aria-label="已知晓提醒并前往官网购买永久买断版"
          onclick={() => {
            showDoubleBillingModal = false;
            onOpenUrl(pendingUpgradeUrl);
          }}
        >
          我已知晓，继续前往 ↗
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .hero {
    padding: 18px 20px;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .pill-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
    flex-wrap: wrap;
  }

  .tier-pill {
    display: inline-block;
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .tier-pill.pro {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
  }

  .scope-pill {
    display: inline-block;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
  }

  h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 700;
  }

  .subtitle {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .lease-strip {
    margin-top: 10px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: inline-flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .hero-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .head-btns {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .account-card {
    border-color: var(--border-strong);
  }

  .account-cta-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--brand-soft);
    border: 1px solid var(--brand-primary);
  }

  .account-cta-info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .account-cta-info strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .account-user-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .avatar {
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
    flex-shrink: 0;
  }

  .user-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .user-meta strong {
    font-size: 13.5px;
    color: var(--text-primary);
  }

  .sync-time {
    margin-left: auto;
    font-size: 11px;
    color: var(--text-muted);
  }

  .claim-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .empty-licenses {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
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
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .lic-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .lic-title {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
    font-size: 13px;
  }

  .code-chip {
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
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
    border-radius: 5px;
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .quota-badge.low {
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .no-dev {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .device-table {
    display: flex;
    flex-direction: column;
    gap: 7px;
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
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .curr-badge {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 99px;
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .plat-tag {
    font-size: 10px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--bg-input);
    color: var(--text-muted);
  }

  .dev-sub {
    font-size: 11px;
    color: var(--text-muted);
  }

  .pricing-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(230px, 1fr));
    gap: 12px;
  }

  .plan {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .plan.featured {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-ring);
  }

  .plan-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .plan-name-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .plan-tags {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .dev-cap {
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .price {
    font-size: 19px;
    font-weight: 800;
    color: var(--brand-text);
    white-space: nowrap;
  }

  .plan-desc {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.5;
    flex: 1;
  }

  .block {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .license-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .license-input {
    flex: 1;
    min-width: 240px;
    height: 34px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }

  th,
  td {
    padding: 9px 10px;
    text-align: left;
    border-bottom: 1px solid var(--border-subtle);
  }

  th {
    font-weight: 700;
    color: var(--text-muted);
    font-size: 11.5px;
  }

  .free-ok {
    color: var(--status-success);
    font-weight: 600;
  }

  .pro-ok {
    color: var(--brand-text);
    font-weight: 600;
  }

  .footer-card {
    gap: 6px;
  }

  .funnel-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 11px;
    color: var(--text-muted);
  }

  .legal-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .link-btn {
    padding: 0;
    color: var(--brand-text);
    font-weight: 600;
    text-decoration: underline;
  }

  .scrim {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: var(--bg-modal-scrim);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .modal {
    max-width: 440px;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .modal p {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
    line-height: 1.6;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
