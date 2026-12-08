<script lang="ts">
  import { formatShortcutForDisplay } from '../lib/hotkeyRecorder';
  import { DEFAULT_HOTKEYS, type HotkeyBinding } from '../lib/types';

  interface Props {
    hotkeys?: HotkeyBinding[];
    onClose: () => void;
  }

  let { hotkeys = [], onClose }: Props = $props();

  const globalShortcutItems = $derived.by(() => {
    const source = hotkeys.length > 0 ? hotkeys : DEFAULT_HOTKEYS;
    return source.map((hk): [string, string] => [
      hk.enabled ? formatShortcutForDisplay(hk.shortcut) : '已停用',
      hk.label,
    ]);
  });

  const sections = $derived([
    {
      title: '全局快捷键',
      items: globalShortcutItems,
    },
    {
      title: '截图与标注画布',
      items: [
        ['Enter', '确定截取全屏 / 开始全屏录屏 / 确认当前选区'],
        ['Tab', '多显示器实时切屏（自动显示全屏确认栏）'],
        ['方向键 ↑↓←→', '1px 微调选区位置（Shift + 方向键 10px）'],
        ['Shift + 拖拽', '正方形 / 正圆锁定 · 箭头/直线/标尺 45° 吸附'],
        ['Ctrl+A', '选中当前显示器全屏 / 切换全屏录屏'],
        ['双击选区内部', '瞬间复制截图到剪贴板（选择模式）'],
        ['右键任意处 / Esc', '立即退出截图（可在设置中改为先清选区）'],
        ['V / 1-9 / M / B', '选择、矩形/椭圆/箭头/序号/文字/标尺、免费马赛克与模糊'],
        ['C / P / Ctrl+S / Ctrl+C', '复制色值 / 置顶贴图 / 保存文件 / 复制截图'],
        ['Ctrl+Z / Ctrl+Y / Del', '撤销 / 重做 / 删除选中标注'],
      ],
    },
    {
      title: '置顶贴图窗口',
      items: [
        ['滚轮 / + / -', '自由缩放 30% – 300%'],
        ['Ctrl + 滚轮', '调节透明度 20% – 100%'],
        ['Space / 0 / Esc', '折叠展开 / 恢复 100% / 关闭贴图'],
        ['R / H / G / T', '旋转 90° / 水平镜像 / 灰阶对比 / 切换鼠标穿透'],
        ['O / Q / E', '离线 OCR 识字 / 离线扫码 / 二次进入标注'],
        ['Ctrl+C / Ctrl+S', '复制贴图或文字 / 保存文件'],
      ],
    },
  ]);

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
