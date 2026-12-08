<script lang="ts">
  import {
    DEFAULT_LIFETIME_PRICE_LABEL,
    DEFAULT_YEARLY_PRICE_LABEL,
    FEATURE_TIER_MATRIX,
    LANDING_PAGE_URL,
    PRIVACY_POLICY_URL,
    SUPPORT_EMAIL,
    formatTrialRemainingText,
    type EntitlementStatus,
    type LocalFunnelMetrics,
  } from '../lib/types';

  interface Props {
    entitlement: EntitlementStatus;
    metrics: LocalFunnelMetrics;
    yearlyPriceLabel?: string;
    lifetimePriceLabel?: string;
    activating?: boolean;
    onStartTrial: () => void;
    onActivateLicense: (licenseKey: string) => void;
    onActivateLicenseOnline?: (licenseKey: string) => void;
    onDeactivateLicense: () => void;
    onOpenUrl: (url: string) => void;
  }

  let {
    entitlement,
    metrics,
    yearlyPriceLabel = DEFAULT_YEARLY_PRICE_LABEL,
    lifetimePriceLabel = DEFAULT_LIFETIME_PRICE_LABEL,
    activating = false,
    onStartTrial,
    onActivateLicense,
    onActivateLicenseOnline,
    onDeactivateLicense,
    onOpenUrl,
  }: Props = $props();

  let licenseInput = $state('');
  let showDoubleBillingModal = $state(false);

  const tierTitle = $derived.by(() => {
    switch (entitlement.tier) {
      case 'pro_lifetime':
        return '专业版 · v1.x 永久买断已激活';
      case 'pro_yearly':
        return '专业版 · 按年订阅生效中';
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
</script>

<div class="tab-wrap">
  <!-- Status Hero -->
  <section class="card hero">
    <div class="hero-left">
      <div class="tier-pill" class:pro={entitlement.isPro}>
        {entitlement.isPro ? 'PRO 已解锁' : 'FREE 免费版'}
      </div>
      <h2>{tierTitle}</h2>
      <p class="subtitle">
        {#if entitlement.tier === 'pro_trial'}
          剩余 {remainingTrialLabel} · 全部 Pro 功能已解锁，到期自动恢复免费版，绝不自动扣费。
        {:else if entitlement.tier === 'pro_lifetime'}
          支持离线 Ed25519 密钥校验 · 覆盖 v1.x 全系列桌面端功能更新。
        {:else if entitlement.tier === 'pro_yearly'}
          当前为按年订阅；如升级永久买断，请先取消旧年费自动续费避免重复扣费。
        {:else if entitlement.clockTampered}
          检测到系统时间异常回拨，免费试用已暂停，恢复正常时间或输入正式授权码即可继续。
        {:else}
          基础截图、手动马赛克/模糊、像素标尺与离线扫码永久免费；专业功能支持 3 天零门槛试用。
        {/if}
      </p>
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

  <!-- Pricing Cards (Dynamic Labels, Zero Hardcoded Legacy Prices) -->
  {#if entitlement.tier !== 'pro_lifetime'}
    <div class="pricing-grid">
      <div class="card plan">
        <div class="plan-head">
          <strong>按年订阅版</strong>
          <span class="price">{yearlyPriceLabel}</span>
        </div>
        <p class="plan-desc">适合轻量尝试或短期项目使用，解锁全部 Pro 桌面端生产力功能。</p>
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="前往官网获取按年订阅授权码"
          onclick={() => onOpenUrl(LANDING_PAGE_URL)}
        >
          前往官网获取按年授权 ↗
        </button>
      </div>

      <div class="card plan featured">
        <div class="plan-head">
          <div>
            <strong>v1.x 永久买断版</strong>
            <span class="badge-pro">最受欢迎</span>
          </div>
          <span class="price">{lifetimePriceLabel}</span>
        </div>
        <p class="plan-desc">一次买断，永久离线可用，包含 瞬贴 PinShot 桌面端 v1.x 全部功能迭代更新。</p>
        <button
          type="button"
          class="btn btn-primary"
          aria-label="获取永久买断版授权"
          onclick={() => {
            if (entitlement.tier === 'pro_yearly') {
              showDoubleBillingModal = true;
            } else {
              onOpenUrl(LANDING_PAGE_URL);
            }
          }}
        >
          获取永久买断授权 ↗
        </button>
      </div>
    </div>
  {/if}

  <!-- Online + Offline Ed25519 License Key Activation -->
  <section class="card block">
    <h3>专业版授权码激活（支持在线绑定与离线 Ed25519 验签）</h3>
    <p class="subtitle">购买后粘贴您的 <code>PINSHOT1.&lt;payload&gt;.&lt;signature&gt;</code> 授权码即可激活；无网络环境可直接使用纯离线 Ed25519 本地验签，换机时点击上方「解绑当前设备（换机转移）」释放名额。</p>
    <div class="license-row">
      <input
        type="text"
        class="license-input mono"
        bind:value={licenseInput}
        placeholder="粘贴您的 PINSHOT1.<payload>.<signature> 专业版授权码"
        aria-label="输入专业版授权码"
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
    <h3>免费版 vs 专业版权益明细（所有 Pro 权益均支持 3 天免费试用）</h3>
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
  <div class="scrim" role="dialog" aria-modal="true" aria-label="防重复扣费提醒">
    <div class="modal card">
      <h3>防重复扣费提醒</h3>
      <p>
        您当前处于「按年订阅」有效期内。升级为「v1.x 永久买断版」后，系统不会自动取消旧的按年续费通道；请在购买永久版后同步关闭原有年费续订，以避免次年重复扣费。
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
          aria-label="已知晓提醒并前往获取永久买断版"
          onclick={() => {
            showDoubleBillingModal = false;
            onOpenUrl(LANDING_PAGE_URL);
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
    align-items: center;
    justify-content: space-between;
    gap: 16px;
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
    margin-bottom: 6px;
  }

  .tier-pill.pro {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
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

  .hero-actions {
    display: flex;
    gap: 8px;
  }

  .pricing-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 12px;
  }

  .plan {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .plan.featured {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-ring);
  }

  .plan-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .price {
    font-size: 20px;
    font-weight: 800;
    color: var(--brand-text);
  }

  .plan-desc {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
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
    min-width: 260px;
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
