<script lang="ts">
  interface Props {
    onComplete: (startTrialNow?: boolean) => void;
  }

  let { onComplete }: Props = $props();
  let step = $state(0);

  const steps = [
    {
      badge: '步骤 1 / 3 · 毫秒级响应',
      title: 'F1 瞬时截图，F3 桌面置顶贴图',
      desc: '预热无边框全屏遮罩毫秒级呼出；自动识别系统窗口边界，支持 1px 方向键微调、像素标尺、免费马赛克与高斯模糊打码。',
      highlights: [
        'F1 / Ctrl+Shift+A：区域截图与 13 种高分标注工具',
        'F3 / Ctrl+Shift+P：将剪贴板图片或文本秒变置顶贴图',
        'Ctrl+Shift+T：一键解除全部贴图鼠标穿透状态',
      ],
    },
    {
      badge: '步骤 2 / 3 · 全本地零依赖',
      title: '零 FFmpeg 原生硬件录屏 + 系统离线 OCR',
      desc: 'Windows Media Foundation / macOS VideoToolbox 开箱即用录制 H.264 / H.265 MP4 与区域 GIF；调用系统原生离线 OCR 与智能脱敏，数据永不离机。',
      highlights: [
        '录屏支持任意区域、原生暂停/恢复、720p/H.265 压缩与转 GIF',
        '100% 离线提取屏幕中英文文本、一键打码手机号/身份证/银行卡',
        '如需 WebM/MOV/剪辑/倍速，可在设置中按需下载独立 FFmpeg 插件',
      ],
    },
    {
      badge: '步骤 3 / 3 · 按需体验专业版',
      title: '基础截图贴图永久免费，专业功能按需开启 3 天试用',
      desc: '您无需现在立即消耗试用时长。日常截图、10+ 标注工具、手动马赛克/模糊、像素标尺、屏幕取色与离线二维码均永久免费；首次触发长截图、录屏、离线 OCR 或多图拼图时，可随时开启 3 天免费全功能试用。',
      highlights: [
        '永久免费：区域/窗口截图、手动马赛克与模糊打码、屏幕取色、离线扫码与 1 张置顶贴图',
        'Pro 专业版：无限贴图与分组/穿透、滚动长截图、硬件 MP4/GIF 录屏、多图拼图、离线 OCR 与智能脱敏、截图美化',
        '不强制绑定账户，随时可在「专业版」页激活 3 天体验或输入离线授权码',
      ],
    },
  ];

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onComplete(false);
    } else if (e.key === 'ArrowRight' && step < steps.length - 1) {
      step += 1;
    } else if (e.key === 'ArrowLeft' && step > 0) {
      step -= 1;
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="scrim" role="dialog" aria-modal="true" aria-label="瞬贴 PinShot 新手引导">
  <div class="modal card">
    <div class="top-row">
      <span class="step-badge">{steps[step].badge}</span>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="跳过新手引导"
        onclick={() => onComplete(false)}
      >
        跳过
      </button>
    </div>

    <h2>{steps[step].title}</h2>
    <p class="desc">{steps[step].desc}</p>

    <div class="highlights">
      {#each steps[step].highlights as line}
        <div class="hl-item">
          <span class="dot">✓</span>
          <span>{line}</span>
        </div>
      {/each}
    </div>

    <div class="footer">
      <div class="dots" aria-hidden="true">
        {#each steps as _, idx}
          <span class="pip" class:active={idx === step}></span>
        {/each}
      </div>

      <div class="actions">
        {#if step > 0}
          <button
            type="button"
            class="btn btn-secondary"
            aria-label="返回上一步引导"
            onclick={() => (step -= 1)}
          >
            上一步
          </button>
        {/if}

        {#if step < steps.length - 1}
          <button
            type="button"
            class="btn btn-primary"
            aria-label="进入下一步引导"
            onclick={() => (step += 1)}
          >
            下一步
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-secondary"
            aria-label="完成引导并免费使用基础版"
            onclick={() => onComplete(false)}
          >
            免费使用基础版
          </button>
          <button
            type="button"
            class="btn btn-primary"
            aria-label="开启 3 天全功能免费试用并进入工作台"
            onclick={() => onComplete(true)}
          >
            🎁 开启 3 天全功能免费试用
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 85;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .modal {
    width: 100%;
    max-width: 540px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-shadow: var(--shadow-lg);
  }

  .top-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .step-badge {
    font-size: 11.5px;
    font-weight: 700;
    padding: 3px 10px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .desc {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
    line-height: 1.6;
  }

  .highlights {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .hl-item {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .dot {
    color: var(--status-success);
    font-weight: 700;
  }

  .footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 6px;
  }

  .dots {
    display: flex;
    gap: 6px;
  }

  .pip {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: var(--border-strong);
    transition: width 160ms ease, background-color 160ms ease;
  }

  .pip.active {
    width: 22px;
    background: var(--brand-primary);
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
