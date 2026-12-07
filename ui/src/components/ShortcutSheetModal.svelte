<script lang="ts">
  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();

  const sections = [
    {
      title: '全局快捷键',
      items: [
        ['F1 / Ctrl+Shift+A', '区域截图（毫秒级预热呼出）'],
        ['F3 / Ctrl+Shift+P', '剪贴板图片或文字一键贴图'],
        ['Ctrl+Shift+L', '滚动长截图（自动滚动 + 手动兜底）'],
        ['Ctrl+Shift+R', '原生硬件录屏（H.264 / H.265 MP4）'],
        ['Ctrl+Shift+G', '区域 GIF89a 动图录制'],
        ['Ctrl+Shift+O', '系统原生离线 OCR 识字'],
        ['Ctrl+Shift+C', '120fps 屏幕像素取色'],
        ['Ctrl+Shift+T', '紧急解除全部贴图鼠标穿透'],
      ],
    },
    {
      title: '截图与标注画布',
      items: [
        ['方向键 ↑↓←→', '1px 微调选区位置（Shift + 方向键 10px）'],
        ['V / 1-9 / M / B', '切换选择、矩形/箭头/序号/文字、马赛克、模糊'],
        ['C', '复制放大镜中心像素 HEX 色值'],
        ['Ctrl+Z / Ctrl+Y', '撤销 / 重做标注'],
        ['Delete / Backspace', '删除当前选中标注'],
        ['P / Ctrl+S / Enter', '置顶贴图 / 保存文件 / 复制到剪贴板'],
        ['Esc', '退出截图或关闭当前弹窗'],
      ],
    },
    {
      title: '置顶贴图窗口',
      items: [
        ['鼠标滚轮', '自由缩放 30% – 300%'],
        ['Ctrl + 滚轮', '调节透明度 20% – 100%'],
        ['Space / 0', '折叠为标题条 / 恢复 100% 原始尺寸'],
        ['R / H / G', '顺时针旋转 90° / 水平镜像 / 灰阶对比'],
      ],
    },
  ];

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="scrim" role="dialog" aria-modal="true" aria-label="快捷键速查表">
  <div class="modal card">
    <div class="header">
      <h2>快捷键速查表</h2>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="关闭快捷键速查表"
        onclick={onClose}
      >
        ✕ 关闭
      </button>
    </div>

    <div class="grid">
      {#each sections as sec}
        <div class="group">
          <h3>{sec.title}</h3>
          {#each sec.items as [keys, label]}
            <div class="row">
              <kbd class="mono">{keys}</kbd>
              <span>{label}</span>
            </div>
          {/each}
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .modal {
    width: 100%;
    max-width: 720px;
    max-height: 85vh;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow: hidden;
    box-shadow: var(--shadow-lg);
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 14px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .group {
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  h3 {
    margin: 0 0 2px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  kbd {
    padding: 2px 6px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
  }
</style>
