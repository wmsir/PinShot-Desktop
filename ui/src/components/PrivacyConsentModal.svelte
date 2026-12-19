<script lang="ts">
  import type { LegalDocTab } from '../lib/legalDocs';

  interface Props {
    onAccept: () => void;
    onDecline: () => void;
    onOpenLegalDoc: (tab: LegalDocTab) => void;
  }

  let { onAccept, onDecline, onOpenLegalDoc }: Props = $props();
  let submitting = $state(false);

  function handleAccept(): void {
    if (submitting) return;
    submitting = true;
    onAccept();
  }

  function handleDecline(): void {
    if (submitting) return;
    submitting = true;
    onDecline();
  }
</script>

<div class="scrim studio-modal-scrim" role="dialog" aria-modal="true" aria-label="瞬贴 PinShot 隐私与使用协议确认">
  <div class="modal studio-modal-card">
    <div class="header">
      <div class="logo-dot">瞬</div>
      <div>
        <h2>欢迎使用 瞬贴 PinShot 桌面版</h2>
        <p class="subtitle">本地离线优先 · 零第三方统计</p>
      </div>
    </div>

    <div class="body">
      <p>
        我们深知截图、录屏与剪贴板内容的高度敏感性。在您开始使用前，请确认以下核心隐私承诺：
      </p>

      <ul class="pledge-list">
        <li>
          <strong>100% 端侧本地处理：</strong>区域截图、贴图、手动马赛克/模糊、系统原生离线 OCR 识字、智能脱敏、离线二维码解码、MP4 录屏与 GIF 动图导出均完全在您的设备本地完成，<strong>绝不上传任何图像、音频或屏幕内容</strong>。
        </li>
        <li>
          <strong>零第三方统计 SDK：</strong>不接入广告、画像或遥测 SDK；基础使用计数仅保存在本地配置文件中，可随时清除。
        </li>
        <li>
          <strong>按需系统权限与自动 7 天体验：</strong>仅在您主动触发对应功能时使用录屏/辅助功能/麦克风权限，可选自带图床默认关闭；同意后自动开启 7 天全功能免费体验（免绑卡、绝不自动扣费），支持随时在软件内查阅协议或撤回同意。
        </li>
      </ul>

      <div class="legal-links">
        <button
          type="button"
          class="link-btn"
          aria-label="在软件内查看完整隐私政策与双清单"
          onclick={() => onOpenLegalDoc('privacy')}
        >
          《瞬贴 PinShot 隐私政策与双清单》
        </button>
        <button
          type="button"
          class="link-btn"
          aria-label="在软件内查看瞬贴 PinShot 用户服务协议"
          onclick={() => onOpenLegalDoc('terms')}
        >
          《用户服务协议》
        </button>
      </div>
    </div>

    <div class="footer">
      <button
        type="button"
        class="btn btn-secondary"
        disabled={submitting}
        aria-label="暂不同意隐私政策并退出应用"
        onclick={handleDecline}
      >
        暂不同意并退出
      </button>
      <button
        type="button"
        class="btn btn-primary"
        disabled={submitting}
        aria-label="同意隐私政策并进入瞬贴 PinShot"
        onclick={handleAccept}
      >
        同意并继续使用
      </button>
    </div>
  </div>
</div>

<style>
  .scrim {
    z-index: 90;
  }

  .modal {
    width: 100%;
    max-width: 520px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .logo-dot {
    width: 38px;
    height: 38px;
    border-radius: var(--radius-md);
    background: linear-gradient(145deg, var(--brand-primary) 0%, var(--brand-hover) 100%);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.24),
      0 3px 10px color-mix(in srgb, var(--brand-primary) 28%, transparent);
    color: var(--text-on-brand);
    font-weight: 800;
    font-size: 17px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .subtitle {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .body {
    font-size: 13px;
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .body p {
    margin: 0;
  }

  .pledge-list {
    margin: 0;
    padding-inline-start: 18px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pledge-list strong {
    color: var(--text-primary);
  }

  .legal-links {
    padding-top: 4px;
    display: flex;
    gap: 14px;
    flex-wrap: wrap;
  }

  .link-btn {
    padding: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--brand-text);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding-top: 4px;
  }
</style>
