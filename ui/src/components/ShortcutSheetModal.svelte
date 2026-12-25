<script lang="ts">
  import Icon from './Icon.svelte';
  import { formatShortcutForDisplay } from '../lib/hotkeyRecorder';
  import { DEFAULT_HOTKEYS, type HotkeyBinding } from '../lib/types';
  import { modalFocus } from '../lib/uiUtils';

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
        ['Enter', '确定截取全屏 / 确认当前选区 / 确认文字输入'],
        ['Shift + Enter', '文字标注框内换行（Esc 取消文字输入）'],
        ['Tab', '多显示器实时切屏（自动显示全屏确认栏）'],
        ['W/A/S/D / 方向键', '选区前 1px 移动准星 · 选区后 1px 微调位置（Shift 10px）'],
        ['Ctrl / Alt + 方向键', 'Ctrl 调右下边 · Alt 调左上边（1px 像素级精调）'],
        [', / .', '在截图画布内快速回溯上一张 / 下一张历史截图'],
        ['F', '矩形/椭圆切换实心填充 · 取色时循环切换 HEX/RGB/HSL/Tailwind'],
        ['Space + 拖拽选区', '框选过程中按住空格键可边拖边整体移动选区'],
        ['X', '一键切换全屏像素对齐十字参考线'],
        ['Shift + 拖拽', '正方形 / 正圆锁定 · 箭头/直线/标尺 45° 吸附'],
        ['Ctrl+A', '选中当前显示器全屏 / 切换全屏录屏'],
        ['双击选区内部', '瞬间复制截图到剪贴板（选择模式）'],
        ['右键任意处 / Esc', '立即退出截图（可在设置中改为先清选区）'],
        ['V / 1-9 / U / Q / J / M / B / K / E / L', '选择、基础标注、弧线箭头(U)、气泡(Q)、贴纸(J)、马赛克/模糊/遮挡(K)、擦除(E)、放大镜(L)'],
        ['C / P / Ctrl+D / Ctrl+S / Ctrl+C', '复制色值 / 置顶贴图 / 复制选中标注或入分屏栏 / 保存文件 / 复制截图'],
        ['Ctrl+Z / Ctrl+Y / Ctrl+Shift+Del', '撤销 / 重做 / 清空全部标注（可撤销）'],
      ],
    },
    {
      title: '置顶贴图窗口',
      items: [
        ['滚轮 / + / -', '自由缩放 30% – 300%'],
        ['Ctrl + 滚轮 / [ / ]', '调节透明度 20% – 100%'],
        ['方向键 ↑↓←→', '1px 微调贴图位置便于半透明对齐（Shift 10px）'],
        ['R / Shift+R', '顺时针 / 逆时针旋转 90°（支持 0°/90°/180°/270° 四方向）'],
        ['Alt + ↑→↓←', '一键直转至 0°（正常）/ 90°（右转）/ 180°（倒置）/ 270°（左转）'],
        ['右键 / ⋯', '打开独立系统右键菜单（超出贴图区域，小图永不遮挡）'],
        ['M / L / Space', '缩略图模式 / 锁定位置与缩放 / 折叠标题条'],
        ['H / V / G / T', '水平镜像 / 垂直翻转 / 灰阶对比 / 鼠标穿透'],
        ['O / Q / E / D / C / 0 / Esc', '离线 OCR / 扫码 / 二次标注 / 入分屏栏 / 双图对比 / 恢复 100% / 关闭'],
        ['Ctrl+C / Ctrl+S', '复制贴图或文字 / 保存文件'],
      ],
    },
    {
      title: '剪贴板、队列粘贴与隐形提词器',
      items: [
        ['↑ / ↓', '上下选择历史剪贴板条目（支持中文拼音首字母与图内 OCR 搜图）'],
        ['Enter / Shift+Enter', '立即复制并关闭 / 纯文本复制并关闭'],
        ['Alt + 点击条目', 'PDF 断行智能合并后直接复制'],
        ['Ctrl + Alt + V', '队列顺序粘贴（Paste Stack）弹出下一条到剪贴板'],
        ['Ctrl + Shift + P', '开关录屏隐形悬浮提词器（Space 自动滚动，不录进视频）'],
        ['P / D / S / Esc', '将选中条目置顶贴图 / 加入分屏停靠栏 / 收藏置顶 / 关闭面板'],
      ],
    },
    {
      title: '侧边分屏停靠栏 & 双图分屏对比',
      items: [
        ['Ctrl + Shift + D', '一键展开 / 贴边折叠单显示器侧边分屏参考栏'],
        ['Ctrl + V（窗口内）', '将系统剪贴板图片/文本直接加入分屏栏或载入对比槽位'],
        ['← / →（Shift 5%）', '双图卷帘模式下 1% / 5% 精细滑动分割线'],
        ['0 / 1 / 滚轮', '双图对比适配窗口 / 恢复 100% 原像素 / 同步无级缩放'],
        ['Esc', '分屏栏退出单卡精查模式或收起弹出抽屉'],
      ],
    },
  ]);

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="scrim studio-modal-scrim"
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  aria-label="快捷键速查表"
  onmousedown={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div class="modal studio-modal-card" use:modalFocus>
    <div class="header">
      <h2 class="modal-title"><Icon name="keyboard" size={16} /> 快捷键速查表</h2>
      <button
        type="button"
        class="btn-icon"
        aria-label="关闭快捷键速查表"
        onclick={onClose}
      >
        <Icon name="x" size={15} />
      </button>
    </div>

    <div class="grid">
      {#each sections as sec}
        <div class="group">
          <h3>{sec.title}</h3>
          {#each sec.items as [keys, label]}
            <div class="row">
              <kbd class="studio-kbd">{keys}</kbd>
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
    z-index: 80;
  }

  .modal {
    width: 100%;
    max-width: 740px;
    max-height: 85vh;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow: hidden;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-title {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 14px;
    overflow-y: auto;
    padding-inline-end: 4px;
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
