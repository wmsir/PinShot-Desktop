<script lang="ts">
  import { onMount } from 'svelte';
  import {
    activateLicenseKey,
    activateLicenseOnline,
    cancelFwptAccountLogin,
    claimLicenseCodeToAccount,
    closePaywall,
    copyTextToClipboard,
    createInAppOrder,
    deactivateDeviceLicense,
    getDeviceRequestCode,
    getEntitlementStatus,
    getFwptAccountProfile,
    getLocalFunnelMetrics,
    getPaywallTrigger,
    heartbeatRefreshLease,
    loginFwptAccount,
    loginFwptAccountDirect,
    logoutFwptAccount,
    openExternalUrl,
    pollInAppOrderStatus,
    registerFwptAccountDirect,
    startFreeTrial,
    subscribeEvent,
    syncFwptAccountLicense,
    unbindAccountDevice,
  } from '../lib/api';
  import {
    TRIAL_DURATION_DAYS,
    createDefaultEntitlementStatus,
    createDefaultFwptAccountProfile,
    type AccountEntitlementsSnapshot,
    type EntitlementStatus,
    type FwptAccountProfile,
    type LocalFunnelMetrics,
    type ProFeatureKey,
  } from '../lib/types';
  import ProMembershipTab from '../components/ProMembershipTab.svelte';
  import Icon from '../components/Icon.svelte';
  import LegalDocModal from '../components/LegalDocModal.svelte';
  import type { LegalDocTab } from '../lib/legalDocs';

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
  let loggingInAccount = $state(false);
  let refreshingLease = $state(false);
  let notice = $state('');
  let activeLegalDoc = $state<LegalDocTab | null>(null);
  let proTabModalState = $state({ hasModal: false, hasPaidCode: false });
  let autoCloseTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleAutoClose(delayMs: number = 450): void {
    if (autoCloseTimer) clearTimeout(autoCloseTimer);
    autoCloseTimer = setTimeout(() => {
      void closePaywall();
    }, delayMs);
  }

  const TRIGGER_DETAILS: Record<ProFeatureKey, { title: string; value: string }> = {
    unlimited_pin: {
      title: '不限张数置顶贴图与分组管理',
      value: '免费版已支持同时 5 张贴图；升级专业版即可开启无限张悬浮对照、贴图分组与鼠标穿透。',
    },
    long_screenshot: {
      title: '滚动长截图自动拼接',
      value: '自动滚动并无缝拼接整页聊天记录、代码文档与网页长图，自动去除固定顶栏。',
    },
    advanced_annotation: {
      title: '高级标注与一键截图美化',
      value: '使用聚光灯高亮、步骤序号、圆角阴影渐变背景与自定义水印，让演示配图更出众。',
    },
    offline_ocr: {
      title: '系统原生离线识字与智能敏感信息打码',
      value: '完全在本机离线提取图片中的中英文文字，并一键精准打码手机号、身份证与银行卡号。',
    },
    screen_record: {
      title: '高清录屏、快速压缩与区域 GIF',
      value: '零插件直出高清 MP4 与区域 GIF 动图，支持多屏选择、实时音量条与多图拼图。',
    },
    cloud_upload: {
      title: '自带云端图床自动上传（Markdown / HTML 链接）',
      value: '直连您的 WebDAV、对象存储或自定义图床，截图完成即自动上传并复制 Markdown / HTML 链接，密钥仅存于本机钥匙串。',
    },
    guide_export: {
      title: '多图一键生成图文操作手册（HTML / Markdown / PDF）',
      value: '将多张操作截图编排为带步骤编号、说明与目录的高清操作指南，一键导出单文件 HTML、Markdown 或分页 PDF。',
    },
    ai_subtitle_study: {
      title: '离线 Whisper AI 双语字幕与英语精听工作台',
      value: '本地 Whisper 实时转录生肉视频/网课并生成双语字幕，支持 A-B 句级复读、盲听遮罩、划词秒查释义与 Anki 生词本导出。',
    },
    media_poster_wall: {
      title: '云盘 / NAS 刮削海报墙（WebDAV / SMB / Emby / Jellyfin / 网盘）',
      value: '聚合本地与远端 NAS、Emby、Jellyfin 及主流网盘片源，自动匹配高清封面、NFO 简介、评分与同目录外挂字幕。',
    },
    pro_video_enhance: {
      title: '轻量 GPU 画质增强与外挂字体深度渲染',
      value: '实时开启 CAS 锐化、轻量降噪、HDR 色调映射、暗部提亮分屏对比，以及 ASS/SRT 外挂字体精准渲染。',
    },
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
          if (!disposed) {
            notice = '';
            void refresh();
          }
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
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !activeLegalDoc && !proTabModalState.hasModal) {
      e.stopPropagation();
      void closePaywall();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="paywall-page">
  <header class="top-bar studio-header">
    <div class="studio-header-main">
      <h1 class="studio-header-title">升级 瞬贴 PinShot 专业版</h1>
      {#if trigger && TRIGGER_DETAILS[trigger]}
        <div class="value-banner">
          <strong>
            <Icon name="sparkles" size={14} />
            {TRIGGER_DETAILS[trigger].title}
          </strong>
          <span>{TRIGGER_DETAILS[trigger].value}（解锁或关闭后，您刚才的截图选区与标注将完整保留）</span>
        </div>
      {:else}
        <p class="preserve-note">
          解锁无限置顶贴图、高清录屏、滚动长截图与离线识字打码 · 激活后您的当前操作将完整保留
        </p>
      {/if}
    </div>

    <button
      type="button"
      class="btn btn-secondary"
      aria-label="关闭专业版升级窗口并返回"
      onclick={() => closePaywall()}
    >
      <Icon name="x" size={14} />
      返回 (Esc)
    </button>
  </header>

  {#if notice}
    {@const isErrNotice = notice.includes('失败') || notice.includes('无效') || notice.includes('错误')}
    <div
      class="notice card"
      class:is-error={isErrNotice}
      role={isErrNotice ? 'alert' : 'status'}
    >
      {notice}
    </div>
  {/if}

  <div class="body">
    <ProMembershipTab
      {entitlement}
      {metrics}
      {accountProfile}
      {accountSnapshot}
      {activating}
      {syncingAccount}
      {loggingInAccount}
      {refreshingLease}
      onModalStateChange={(st) => {
        proTabModalState = st;
      }}
      onStartTrial={async () => {
        if (activating) return;
        activating = true;
        try {
          entitlement = await startFreeTrial();
          metrics = await getLocalFunnelMetrics();
          notice = `已成功开启 ${TRIAL_DURATION_DAYS} 天全功能免费体验！正在自动返回继续刚才的操作…`;
          scheduleAutoClose(450);
        } catch (err) {
          notice = `开启体验失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onActivateLicense={async (key) => {
        if (activating) return;
        activating = true;
        try {
          entitlement = await activateLicenseKey(key);
          metrics = await getLocalFunnelMetrics();
          notice = '离线授权凭证激活成功！正在自动返回继续刚才的操作…';
          if (entitlement.isPro) scheduleAutoClose(450);
        } catch (err) {
          notice = `激活失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onActivateLicenseOnline={async (code) => {
        if (activating) return;
        activating = true;
        try {
          entitlement = await activateLicenseOnline(code);
          metrics = await getLocalFunnelMetrics();
          if (entitlement.autoUpgradedToLifetime) {
            notice = '🎉 累计满 3 年，已自动升级为永久专业版！正在自动返回继续刚才的操作…';
          } else if (entitlement.tier === 'pro_yearly' && entitlement.cumulativeYears > 0) {
            const threshold = entitlement.autoUpgradeThresholdYears || 3;
            notice = `专业版授权激活成功（累计 ${entitlement.cumulativeYears}/${threshold} 年，满 ${threshold} 年自动永久）！正在自动返回继续刚才的操作…`;
          } else {
            notice = '专业版授权激活成功！正在自动返回继续刚才的操作…';
          }
          if (entitlement.isPro) scheduleAutoClose(450);
        } catch (err) {
          notice = `激活失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onDeactivateLicense={async () => {
        if (activating) return;
        activating = true;
        try {
          entitlement = await deactivateDeviceLicense();
          if (accountProfile.loggedIn) {
            accountSnapshot = null;
          }
          notice = '已解绑当前电脑授权（可用于换机转移）。';
        } catch (err) {
          notice = `解绑失败：${String(err)}`;
        } finally {
          activating = false;
        }
      }}
      onLoginAccountDirect={async (account, password) => {
        loggingInAccount = true;
        syncingAccount = true;
        try {
          const snap = await loginFwptAccountDirect(account, password);
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          if (snap.entitlement.isPro) {
            notice = '官方账号专业版授权已自动同步并解锁！正在自动返回继续刚才的操作…';
            scheduleAutoClose(450);
          } else {
            notice =
              snap.message ||
              `已登录 ${snap.profile.name || 'FWPT 账号'}，当前账号暂无生效中的专业版授权，可直接免登录快速购买或归集授权码。`;
          }
          return snap;
        } finally {
          loggingInAccount = false;
          syncingAccount = false;
        }
      }}
      onRegisterAccountDirect={async (username, password, email, phone) => {
        loggingInAccount = true;
        syncingAccount = true;
        try {
          const snap = await registerFwptAccountDirect(username, password, email, phone);
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          notice = `已注册并登录 ${snap.profile.name || username}，可直接选购专业版或归集授权码。`;
          return snap;
        } finally {
          loggingInAccount = false;
          syncingAccount = false;
        }
      }}
      onLoginAccount={async () => {
        loggingInAccount = true;
        syncingAccount = true;
        notice = '正在打开系统浏览器，请在浏览器中完成 FWPT 账号登录…';
        try {
          const snap = await loginFwptAccount();
          accountSnapshot = snap;
          accountProfile = snap.profile;
          entitlement = snap.entitlement;
          metrics = await getLocalFunnelMetrics();
          if (snap.entitlement.isPro) {
            notice = '官方账号专业版授权已自动同步并解锁！正在自动返回继续刚才的操作…';
            scheduleAutoClose(450);
          } else {
            notice =
              snap.message ||
              `已登录 ${snap.profile.name || 'FWPT 账号'}，当前账号暂无生效中的专业版授权，可直接免登录快速购买或归集授权码。`;
          }
        } catch (err) {
          const msg = String(err);
          notice = msg.includes('已取消') ? '已取消本次 FWPT 账号登录。' : `登录失败：${msg}`;
        } finally {
          loggingInAccount = false;
          syncingAccount = false;
        }
      }}
      onCancelLoginAccount={async () => {
        try {
          await cancelFwptAccountLogin();
        } catch {
          // Non-fatal
        } finally {
          loggingInAccount = false;
          syncingAccount = false;
        }
      }}
      onLogoutAccount={async () => {
        syncingAccount = true;
        try {
          entitlement = await logoutFwptAccount();
          accountProfile = createDefaultFwptAccountProfile();
          accountSnapshot = null;
          notice = '已退出官方账号。';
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
            notice = '已同步官方账号专业版授权！正在自动返回继续刚才的操作…';
            scheduleAutoClose(450);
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
            notice = '授权码已成功归集并解锁专业版！正在自动返回继续刚才的操作…';
            scheduleAutoClose(450);
          } else {
            notice = snap.message || '授权码已归集至您的官方账号。';
          }
        } catch (err) {
          notice = `归集授权码失败：${String(err)}`;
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
          notice = snap.message || '已远程解绑该电脑授权。';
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
          notice = res.message || '已刷新当前电脑离线保护有效期。';
        } catch (err) {
          notice = `刷新离线保护状态失败：${String(err)}`;
        } finally {
          refreshingLease = false;
        }
      }}
      onCreateInAppOrder={createInAppOrder}
      onPollInAppOrderStatus={pollInAppOrderStatus}
      onGetDeviceRequestCode={getDeviceRequestCode}
      onCopyText={copyTextToClipboard}
      onOrderPaidUnlocked={async (res) => {
        entitlement = res.entitlement;
        metrics = await getLocalFunnelMetrics();
        if (res.autoActivated && !res.licenseCode) {
          notice = '🎉 支付已确认，专业版已自动解锁！正在自动返回继续刚才的操作…';
          scheduleAutoClose(2600);
        } else if (res.autoActivated && res.licenseCode) {
          notice = '🎉 支付已确认并已自动解锁！请复制保存专属授权码后点击「完成并继续使用」。';
        } else {
          notice = res.message || '支付已确认，请复制专属授权码完成本机激活。';
        }
      }}
      onPaidDone={() => {
        if (entitlement.isPro) {
          void closePaywall();
        }
      }}
      onOpenLegalDoc={(tab) => (activeLegalDoc = tab)}
      onOpenUrl={openExternalUrl}
    />
  </div>
</div>

{#if activeLegalDoc}
  <LegalDocModal
    initialTab={activeLegalDoc}
    onClose={() => (activeLegalDoc = null)}
  />
{/if}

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

  .value-banner {
    margin-top: 8px;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background: var(--brand-soft);
    border: 1px solid color-mix(in srgb, var(--brand-primary) 26%, var(--border-subtle));
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 12.5px;
  }

  .value-banner strong {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--brand-text);
  }

  .value-banner span {
    color: var(--text-secondary);
    font-size: 12px;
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

  .notice.is-error {
    color: var(--status-danger);
    border-color: var(--status-danger);
  }

  .body {
    flex: 1;
  }
</style>
