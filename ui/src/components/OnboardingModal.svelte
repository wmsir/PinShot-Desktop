<script lang="ts">
  import Icon from './Icon.svelte';
  import { modalFocus } from '../lib/uiUtils';

  interface Props {
    onComplete: (startTrialNow?: boolean) => void;
  }

  let { onComplete }: Props = $props();
  let step = $state(0);
  let completing = $state(false);

  const steps = [
    {
      badge: '步骤 1 / 3 · 毫秒级响应',
      title: 'F1 瞬时截图，F3 桌面置顶贴图',
      desc: '预热无边框全屏遮罩毫秒级呼出；自动识别系统窗口边界，支持 1px 方向键微调、像素标尺、免费马赛克与高斯模糊打码。',
      highlights: [
        'F1：区域截图与 15 种高分标注工具',
        'F3：将剪贴板图片或文本秒变置顶贴图',
        'Ctrl+Shift+T：一键解除全部贴图鼠标穿透状态',
      ],
    },
    {
      badge: '步骤 2 / 3 · 全本地零上传',
      title: '高清录屏 + 系统离线识字与智能打码',
      desc: '开箱即用录制高清 MP4 与区域 GIF 动图；直接调用系统原生离线识字能力，一键打码敏感信息，数据 100% 留在您的电脑本地。',
      highlights: [
        '录屏支持全屏/区域选择、暂停恢复、快速压缩与转 GIF 动图',
        '100% 离线提取屏幕中英文文字、一键遮挡手机号/身份证/银行卡',
        '如需更多视频格式播放与导出，可在扩展插件中按需一键安装影音扩展包',
      ],
    },
    {
      badge: '步骤 3 / 3 · 免费试用已自动就绪',
      title: '首次使用已为您自动开启 7 天全功能免费体验',
      desc: '无需注册登录，也无需绑定支付方式。7 天体验到期后将自动恢复免费版，绝不自动扣费；日常截图、常用标注、手动马赛克/模糊、多图导 PDF、取色、扫码与同时 5 张置顶贴图永久免费。',
      highlights: [
        '永久免费：区域/窗口截图、手动马赛克与模糊、多图导出 PDF、取色扫码与同时 5 张置顶贴图',
        '专业版 Pro：不限张数贴图与分组/穿透、滚动长截图、高清录屏与 GIF、多图拼图、离线识字与智能打码、截图美化',
        '满意后再选择 ¥11/年（满 3 年自动升级永久）或 ¥30 一次买断（3 台电脑），享 7 天无理由退款保障',
      ],
    },
  ];

  function finishOnboarding(startTrialNow: boolean): void {
    if (completing) return;
    completing = true;
    onComplete(startTrialNow);
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229 || completing) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      finishOnboarding(false);
    } else if (e.key === 'ArrowRight' && step < steps.length - 1) {
      e.preventDefault();
      step += 1;
    } else if (e.key === 'ArrowLeft' && step > 0) {
      e.preventDefault();
      step -= 1;
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="scrim studio-modal-scrim" role="dialog" aria-modal="true" aria-label="瞬贴 PinShot 新手引导">
  <div class="modal studio-modal-card" use:modalFocus>
    <div class="top-row">
      <span class="step-badge">{steps[step].badge}</span>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={completing}
        aria-label="跳过新手引导"
        onclick={() => finishOnboarding(false)}
      >
        跳过
      </button>
    </div>

    <h2>{steps[step].title}</h2>
    <p class="desc">{steps[step].desc}</p>

    <div class="highlights">
      {#each steps[step].highlights as line}
        <div class="hl-item">
          <span class="dot"><Icon name="check" size={14} /></span>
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
            disabled={completing}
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
            disabled={completing}
            aria-label="进入下一步引导"
            onclick={() => (step += 1)}
          >
            下一步
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-primary"
            disabled={completing}
            aria-label="开始使用瞬贴 PinShot（已自动开启 7 天全功能免费体验）"
            onclick={() => finishOnboarding(true)}
          >
            <Icon name="sparkles" size={14} />
            开始使用（7 天免费体验已就绪）
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .scrim {
    z-index: 85;
  }

  .modal {
    width: 100%;
    max-width: 540px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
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
