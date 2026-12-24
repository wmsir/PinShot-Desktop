<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import { thumbUrl } from '../lib/api';
  import { type PinGroupInfo, type PinWindowMeta } from '../lib/types';

  interface Props {
    pins: PinWindowMeta[];
    groups: PinGroupInfo[];
    onPinClipboard: () => void;
    onDisableAllClickThrough: () => void;
    onToggleAllVisibility: () => void;
    onCloseAllPins: () => void;
    onCreateGroup: (name: string) => void;
    onToggleGroupVisibility: (groupId: string) => void;
    onCloseGroupPins: (groupId: string) => void;
    onAssignPinGroup: (pinId: string, groupId: string) => void;
    onTogglePinClickThrough: (pinId: string, enabled: boolean) => void;
    onReAnnotatePin: (pinId: string) => void;
    onClosePin: (pinId: string) => void;
    onOpenSplitDock?: () => void;
    onAbsorbAllPinsToDock?: () => void;
    onOpenSplitCompare?: () => void;
    onDockPin?: (pinId: string) => void;
    onComparePin?: (pinId: string) => void;
  }

  let {
    pins,
    groups,
    onPinClipboard,
    onDisableAllClickThrough,
    onToggleAllVisibility,
    onCloseAllPins,
    onCreateGroup,
    onToggleGroupVisibility,
    onCloseGroupPins,
    onAssignPinGroup,
    onTogglePinClickThrough,
    onReAnnotatePin,
    onClosePin,
    onOpenSplitDock,
    onAbsorbAllPinsToDock,
    onOpenSplitCompare,
    onDockPin,
    onComparePin,
  }: Props = $props();

  let newGroupName = $state('');
  let activeGroupFilter = $state<string>('all');
  let closeAllArmed = $state(false);
  let closeAllTimer: ReturnType<typeof setTimeout> | null = null;
  let armedGroupId = $state<string | null>(null);
  let armedGroupTimer: ReturnType<typeof setTimeout> | null = null;

  const clickThroughCount = $derived(pins.filter((p) => p.clickThrough).length);
  const groupPinCounts = $derived.by(() => {
    const map = new Map<string, number>();
    for (const p of pins) {
      map.set(p.groupId, (map.get(p.groupId) ?? 0) + 1);
    }
    return map;
  });
  const visiblePins = $derived(
    activeGroupFilter === 'all' ? pins : pins.filter((p) => p.groupId === activeGroupFilter)
  );

  onDestroy(() => {
    if (closeAllTimer) clearTimeout(closeAllTimer);
    if (armedGroupTimer) clearTimeout(armedGroupTimer);
  });

  function handleCreateGroup(): void {
    const trimmed = newGroupName.trim();
    if (!trimmed) return;
    onCreateGroup(trimmed);
    newGroupName = '';
  }

  function pinCountInGroup(groupId: string): number {
    return groupPinCounts.get(groupId) ?? 0;
  }

  function handleCloseAllPins(): void {
    if (pins.length === 0) return;
    if (pins.length > 1 && !closeAllArmed) {
      closeAllArmed = true;
      if (closeAllTimer) clearTimeout(closeAllTimer);
      closeAllTimer = setTimeout(() => {
        closeAllArmed = false;
        closeAllTimer = null;
      }, 4000);
      return;
    }
    closeAllArmed = false;
    if (closeAllTimer) {
      clearTimeout(closeAllTimer);
      closeAllTimer = null;
    }
    onCloseAllPins();
  }

  function handleCloseGroupPins(group: PinGroupInfo): void {
    const count = pinCountInGroup(group.id);
    if (count === 0) return;
    if (count > 1 && armedGroupId !== group.id) {
      armedGroupId = group.id;
      if (armedGroupTimer) clearTimeout(armedGroupTimer);
      armedGroupTimer = setTimeout(() => {
        armedGroupId = null;
        armedGroupTimer = null;
      }, 4000);
      return;
    }
    armedGroupId = null;
    if (armedGroupTimer) {
      clearTimeout(armedGroupTimer);
      armedGroupTimer = null;
    }
    onCloseGroupPins(group.id);
  }
</script>

<div class="tab-wrap">
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">桌面贴图与分组管理</h2>
      <p class="studio-header-sub">当前置顶 {pins.length} 张贴图 · 独立原生无边框窗口，支持跨屏置顶与鼠标穿透</p>
    </div>

    <div class="studio-header-actions">
      <button
        type="button"
        class="btn btn-primary"
        aria-label="读取系统剪贴板并一键置顶贴图"
        onclick={onPinClipboard}
      >
        <Icon name="pin" size={14} />
        剪贴板一键贴图 (F3)
      </button>

      {#if onOpenSplitDock}
        <button
          type="button"
          class="btn btn-soft"
          aria-label="开启或折叠单显示器侧边分屏停靠栏"
          onclick={onOpenSplitDock}
        >
          <Icon name="split" size={14} />
          侧边分屏栏 (Ctrl+Shift+D)
        </button>
      {/if}

      {#if onOpenSplitCompare}
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="打开双图分屏与滑动卷帘对比工作台"
          onclick={onOpenSplitCompare}
        >
          <Icon name="compare" size={14} />
          双图对比
        </button>
      {/if}

      {#if pins.length > 0}
        {#if onAbsorbAllPinsToDock}
          <button
            type="button"
            class="btn btn-secondary"
            aria-label="将当前全部桌面置顶贴图一键收拢至侧边分屏栏"
            onclick={onAbsorbAllPinsToDock}
          >
            收拢进分屏栏
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-secondary"
          aria-label="一键隐藏或显示全部桌面贴图"
          onclick={onToggleAllVisibility}
        >
          隐藏 / 显示全部
        </button>
        <button
          type="button"
          class="btn btn-danger"
          aria-label={closeAllArmed ? `再次点击确认关闭全部 ${pins.length} 张贴图` : '关闭全部置顶贴图窗口'}
          onclick={handleCloseAllPins}
        >
          {closeAllArmed ? `确认关闭全部 (${pins.length})？` : '关闭全部'}
        </button>
      {/if}
    </div>
  </header>

  <!-- Click-Through Rescue Banner -->
  <div class="rescue-bar card" class:urgent={clickThroughCount > 0}>
    <div>
      <strong>
        {clickThroughCount > 0
          ? `当前有 ${clickThroughCount} 张贴图处于「鼠标穿透」状态`
          : '鼠标穿透安全恢复'}
      </strong>
      <p>
        开启穿透后贴图不拦截底层点击；随时按全局快捷键 <kbd class="studio-kbd">Ctrl+Shift+T</kbd> 或点击右侧按钮即可一键恢复交互。
      </p>
    </div>

    <button
      type="button"
      class="btn"
      class:btn-primary={clickThroughCount > 0}
      class:btn-secondary={clickThroughCount === 0}
      aria-label="解除全部贴图的鼠标穿透状态"
      onclick={onDisableAllClickThrough}
    >
      解除全部鼠标穿透
    </button>
  </div>

  <!-- Pin Groups CRUD -->
  <section class="card section-card">
    <div class="section-head">
      <h3>贴图分组</h3>
      <div class="create-group">
        <input
          type="text"
          class="group-input"
          bind:value={newGroupName}
          maxlength="24"
          placeholder="新建分组名称（如：设计稿、文档对照）"
          aria-label="输入新建贴图分组名称"
          onkeydown={(e) => !e.isComposing && e.keyCode !== 229 && e.key === 'Enter' && handleCreateGroup()}
        />
        <button
          type="button"
          class="btn btn-soft"
          disabled={!newGroupName.trim()}
          aria-label="创建新贴图分组"
          onclick={handleCreateGroup}
        >
          + 新建分组
        </button>
      </div>
    </div>

    <div class="group-list">
      {#each groups as g (g.id)}
        <div class="group-row">
          <div class="group-meta">
            <span class="dot" class:on={g.visible}></span>
            <strong>{g.name}</strong>
            <span class="count mono">{pinCountInGroup(g.id)} 张</span>
          </div>

          <div class="group-actions">
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label={`${g.visible ? '隐藏' : '显示'}分组 ${g.name} 内的贴图`}
              onclick={() => onToggleGroupVisibility(g.id)}
            >
              {g.visible ? '隐藏本组' : '显示本组'}
            </button>

            {#if pinCountInGroup(g.id) > 0}
              <button
                type="button"
                class="btn btn-sm"
                class:btn-danger={armedGroupId === g.id}
                class:btn-secondary={armedGroupId !== g.id}
                aria-label={armedGroupId === g.id
                  ? `再次点击确认关闭分组 ${g.name} 内的全部贴图`
                  : `关闭分组 ${g.name} 内的全部贴图`}
                onclick={() => handleCloseGroupPins(g)}
              >
                {armedGroupId === g.id ? `确认关闭 (${pinCountInGroup(g.id)})？` : '清空贴图'}
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </section>

  <!-- Active Pins List -->
  <section class="card section-card">
    <div class="section-head">
      <h3>运行中的置顶贴图 ({visiblePins.length}{#if activeGroupFilter !== 'all'} / {pins.length}{/if})</h3>
      {#if groups.length > 1 && pins.length > 0}
        <div class="filter-chips" role="tablist" aria-label="按分组筛选运行中的贴图">
          <button
            type="button"
            class="filter-chip"
            class:active={activeGroupFilter === 'all'}
            aria-label="显示全部分组的贴图"
            onclick={() => (activeGroupFilter = 'all')}
          >
            全部 ({pins.length})
          </button>
          {#each groups as g (g.id)}
            <button
              type="button"
              class="filter-chip"
              class:active={activeGroupFilter === g.id}
              aria-label={`仅显示分组 ${g.name} 的贴图`}
              onclick={() => (activeGroupFilter = g.id)}
            >
              {g.name} ({pinCountInGroup(g.id)})
            </button>
          {/each}
        </div>
      {/if}
    </div>

    {#if visiblePins.length === 0}
      <div class="empty-inline">
        {pins.length === 0
          ? '暂无置顶贴图。截图后点击「贴图」或按 F3 即可将剪贴板图片/文字贴到桌面。'
          : '当前所选分组内暂无贴图。'}
      </div>
    {:else}
      <div class="pin-list">
        {#each visiblePins as pin (pin.pinId)}
          <div class="pin-row">
            {#if pin.frameId && !pin.isTextCard}
              <img
                src={thumbUrl(pin.frameId)}
                alt="桌面贴图缩略图"
                class="pin-thumb"
                loading="lazy"
                decoding="async"
              />
            {:else}
              <div class="pin-thumb pin-thumb-text" aria-hidden="true">
                <Icon name="file-text" size={16} />
              </div>
            {/if}
            <div class="pin-info">
              <div class="pin-title">
                <span class="pin-kind-label">
                  <Icon name={pin.isTextCard ? 'file-text' : 'image'} size={13} />
                  {pin.isTextCard ? '文字贴图' : '图片贴图'}
                </span>
                <span class="mono tag">{pin.originalWidth}×{pin.originalHeight}</span>
                <span class="mono tag">{Math.round(pin.scale * 100)}%</span>
                <span class="mono tag">透明度 {Math.round(pin.opacity * 100)}%</span>
                {#if pin.clickThrough}
                  <span class="warn-tag">穿透中</span>
                {/if}
                {#if pin.locked}
                  <span class="tag">已锁定</span>
                {/if}
                {#if pin.thumbnailMode}
                  <span class="tag">缩略图</span>
                {/if}
                {#if pin.collapsed}
                  <span class="tag">已折叠</span>
                {/if}
              </div>
              <div class="pin-sub mono">
                位置 ({pin.x}, {pin.y}) · 旋转 {pin.rotationDeg}°{pin.grayscale ? ' · 灰阶' : ''}{pin.flipHorizontal ? ' · 水平镜像' : ''}{pin.flipVertical ? ' · 垂直翻转' : ''}
              </div>
            </div>

            <div class="pin-controls">
              <select
                class="group-select"
                value={pin.groupId}
                aria-label={`选择贴图 ${pin.pinId} 所属分组`}
                onchange={(e) => onAssignPinGroup(pin.pinId, e.currentTarget.value)}
              >
                {#each groups as g}
                  <option value={g.id}>{g.name}</option>
                {/each}
              </select>

              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label={pin.clickThrough ? '恢复贴图鼠标交互' : '开启贴图鼠标穿透'}
                onclick={() => onTogglePinClickThrough(pin.pinId, !pin.clickThrough)}
              >
                {pin.clickThrough ? '取消穿透' : '鼠标穿透'}
              </button>

              {#if onDockPin}
                <button
                  type="button"
                  class="btn btn-sm btn-soft"
                  aria-label="将此贴图移入侧边分屏参考停靠栏"
                  onclick={() => onDockPin(pin.pinId)}
                >
                  入分屏栏
                </button>
              {/if}

              {#if onComparePin}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="以此贴图打开双图分屏卷帘对比"
                  onclick={() => onComparePin(pin.pinId)}
                >
                  对比
                </button>
              {/if}

              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="重新进入标注画布编辑此贴图"
                onclick={() => onReAnnotatePin(pin.pinId)}
              >
                二次标注
              </button>

              <button
                type="button"
                class="btn btn-sm btn-danger"
                aria-label="关闭此置顶贴图窗口"
                onclick={() => onClosePin(pin.pinId)}
              >
                关闭
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
  }

  .pin-kind-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 650;
  }

  .rescue-bar {
    padding: 14px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .rescue-bar.urgent {
    border-color: var(--status-warning);
    background: var(--status-warning-bg);
  }

  .rescue-bar p {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .section-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .create-group {
    display: flex;
    gap: 8px;
  }

  .group-input {
    width: 240px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .group-list,
  .pin-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .group-row,
  .pin-row {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .group-meta {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: var(--text-muted);
  }

  .dot.on {
    background: var(--status-success);
  }

  .count {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .group-actions,
  .pin-controls {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .pin-info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1;
    min-width: 0;
  }

  .pin-thumb {
    width: 56px;
    height: 40px;
    border-radius: 6px;
    object-fit: cover;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .pin-thumb-text {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .filter-chips {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .filter-chip {
    height: 26px;
    padding: 0 10px;
    border-radius: 99px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    cursor: pointer;
  }

  .filter-chip:hover {
    border-color: var(--border-strong);
  }

  .filter-chip.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #ffffff;
  }

  .pin-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    flex-wrap: wrap;
  }

  .tag {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .warn-tag {
    font-size: 11px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .pin-sub {
    font-size: 11px;
    color: var(--text-muted);
  }

  .group-select {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
  }

  .empty-inline {
    padding: 20px 10px;
    text-align: center;
    font-size: 12.5px;
    color: var(--text-muted);
  }
</style>
