<script lang="ts">
  interface Props {
    onAccept: () => void;
    onDecline: () => void;
    onOpenUrl: (url: string) => void;
  }

  let { onAccept, onDecline, onOpenUrl }: Props = $props();

  const PRIVACY_URL = 'https://fwpt.cn/pinshot-privacy.html';
  const TERMS_URL = 'https://fwpt.cn/pinshot-terms.html';
</script>

<div class="scrim" role="dialog" aria-modal="true" aria-label="瞬贴 PinShot 隐私与使用协议确认">
  <div class="modal card">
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
          <strong>按需系统权限：</strong>仅在您主动触发对应功能时使用录屏/辅助功能/麦克风权限，下载目录自动保存开关默认关闭，支持随时撤回同意。
        </li>
      </ul>

      <div class="legal-links">
        <button
          type="button"
          class="link-btn"
          aria-label="在浏览器中查看完整隐私政策与双清单"
          onclick={() => onOpenUrl(PRIVACY_URL)}
        >
          《瞬贴 PinShot 隐私政策与信息清单》 ↗
        </button>
        <button
          type="button"
          class="link-btn"
          aria-label="在浏览器中查看瞬贴 PinShot 用户服务协议"
          onclick={() => onOpenUrl(TERMS_URL)}
        >
          《用户服务协议》 ↗
        </button>
      </div>
    </div>

    <div class="footer">
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="暂不同意隐私政策并退出应用"
        onclick={onDecline}
      >
        暂不同意并退出
      </button>
      <button
        type="button"
        class="btn btn-primary"
        aria-label="同意隐私政策并进入瞬贴 PinShot"
        onclick={onAccept}
      >
        同意并继续使用
      </button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .modal {
    width: 100%;
    max-width: 520px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    box-shadow: var(--shadow-lg);
  }

  .header {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .logo-dot {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--brand-primary);
    color: #fff;
    font-weight: 800;
    font-size: 18px;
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
    padding-left: 18px;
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
