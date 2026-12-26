<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    addItemToSplitDock,
    clearSplitDockItems,
    closeSplitDock,
    copyRenderedPng,
    copySplitDockItem,
    copyTextToClipboard,
    fitActiveWindowBesideDock,
    frameUrl,
    getAppSettings,
    getSplitDockState,
    listDisplays,
    mediaUrl,
    openSplitCompare,
    pickLocalImagePath,
    pickLocalMediaFile,
    popDockItemToPin,
    removeSplitDockItem,
    reorderSplitDockItem,
    resolveSaveTargetPath,
    runOcrOnFrame,
    saveSplitDockItem,
    setSplitDockCollapsed,
    startCapture,
    subscribeEvent,
    updateSplitDockLayout,
  } from '../lib/api';
  import {
    createDefaultGifPlaybackState,
    parseSplitDockMediaMarker,
    replayGifPlaybackState,
    resolveGifDisplaySrc,
    toggleGifPlaybackState,
    type GifPlaybackControlState,
  } from '../lib/splitCompare';
  import {
    createDefaultSplitDockState,
    previewFilenameTemplate,
    type DisplayTargetInfo,
    type SplitDockEdge,
    type SplitDockItem,
    type SplitDockState,
  } from '../lib/types';

  const WIDTH_PRESETS = [320, 380, 460, 560] as const;

  interface SplitDockVideoInfo {
    mediaId: string;
    filePath: string;
    src: string;
  }

  interface VideoCardControlState {
    playing: boolean;
    loop: boolean;
    muted: boolean;
  }

  let dock = $state<SplitDockState>(createDefaultSplitDockState());
  let displays = $state<DisplayTargetInfo[]>([]);
  let focusedItemId = $state<string | null>(null);
  let focusZoom = $state(1.0);
  let quickNoteOpen = $state(false);
  let quickNoteText = $state('');
  let widthPopoverOpen = $state(false);
  let widthDraft = $state(380);
  let statusNotice = $state('');
  let busy = $state(false);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let videoControlMap = $state<Record<string, VideoCardControlState>>({});
  let gifControlMap = $state<Record<string, GifPlaybackControlState>>({});
  const videoElMap = new Map<string, HTMLVideoElement>();

  function resolveDockVideoInfo(item: SplitDockItem): SplitDockVideoInfo | null {
    const parsed = parseSplitDockMediaMarker(item.kind, item.textContent);
    if (!parsed || parsed.kind !== 'video') return null;
    return {
      mediaId: parsed.mediaId,
      filePath: parsed.filePath,
      src: parsed.mediaId ? mediaUrl(parsed.mediaId) : parsed.filePath,
    };
  }

  function resolveDockGifInfo(item: SplitDockItem): SplitDockVideoInfo | null {
    const parsed = parseSplitDockMediaMarker(item.kind, item.textContent);
    if (!parsed || parsed.kind !== 'gif') return null;
    return {
      mediaId: parsed.mediaId,
      filePath: parsed.filePath,
      src: parsed.mediaId ? mediaUrl(parsed.mediaId) : parsed.filePath,
    };
  }

  function getGifControlState(itemId: string): GifPlaybackControlState {
    return gifControlMap[itemId] ?? createDefaultGifPlaybackState();
  }

  function handleToggleGifPlay(itemId: string): void {
    gifControlMap = {
      ...gifControlMap,
      [itemId]: toggleGifPlaybackState(gifControlMap[itemId]),
    };
  }

  function handleReplayGif(itemId: string): void {
    gifControlMap = {
      ...gifControlMap,
      [itemId]: replayGifPlaybackState(gifControlMap[itemId]),
    };
  }

  function getVideoControlState(itemId: string): VideoCardControlState {
    return videoControlMap[itemId] ?? { playing: false, loop: true, muted: true };
  }

  function patchVideoControlState(itemId: string, patch: Partial<VideoCardControlState>): void {
    const cur = getVideoControlState(itemId);
    videoControlMap = {
      ...videoControlMap,
      [itemId]: { ...cur, ...patch },
    };
  }

  function bindVideoElement(node: HTMLVideoElement, itemId: string) {
    videoElMap.set(itemId, node);
    return {
      destroy() {
        if (videoElMap.get(itemId) === node) {
          videoElMap.delete(itemId);
        }
      },
    };
  }

  function handleToggleVideoPlay(itemId: string): void {
    const el = videoElMap.get(itemId);
    if (!el) return;
    if (el.paused) {
      void el.play().catch(() => {});
      patchVideoControlState(itemId, { playing: true });
    } else {
      el.pause();
      patchVideoControlState(itemId, { playing: false });
    }
  }

  function handleToggleVideoLoop(itemId: string): void {
    const cur = getVideoControlState(itemId);
    const next = !cur.loop;
    patchVideoControlState(itemId, { loop: next });
    const el = videoElMap.get(itemId);
    if (el) el.loop = next;
  }

  function handleToggleVideoMute(itemId: string): void {
    const cur = getVideoControlState(itemId);
    const next = !cur.muted;
    patchVideoControlState(itemId, { muted: next });
    const el = videoElMap.get(itemId);
    if (el) el.muted = next;
  }

  async function handleCaptureVideoFrameCopy(item: SplitDockItem): Promise<void> {
    const el = videoElMap.get(item.id);
    if (!el || el.videoWidth <= 0 || el.videoHeight <= 0) {
      await handleCopyImage(item);
      return;
    }
    const canvas = document.createElement('canvas');
    canvas.width = el.videoWidth;
    canvas.height = el.videoHeight;
    try {
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        await handleCopyImage(item);
        return;
      }
      ctx.drawImage(el, 0, 0, canvas.width, canvas.height);
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b) => resolve(b), 'image/png')
      );
      if (!blob) {
        await handleCopyImage(item);
        return;
      }
      const png = new Uint8Array(await blob.arrayBuffer());
      await copyRenderedPng(png);
      flashStatus('已截取当前视频帧并复制到剪贴板');
    } catch (err) {
      flashStatus(`截取当前帧失败：${String(err)}`);
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  }

  async function handleAddLocalImageOrGif(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const picked = await pickLocalImagePath('选择图片或 GIF 动图加入分屏参考栏');
      if (!picked) return;
      dock = await addItemToSplitDock({ sourceKind: 'file', sourceId: picked });
      flashStatus(/\.(gif)$/i.test(picked) ? '已加入 GIF 动图参考卡' : '已加入本地图片参考卡');
    } catch (err) {
      flashStatus(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleAddLocalVideoOrMedia(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const picked = await pickLocalMediaFile();
      if (!picked) return;
      dock = await addItemToSplitDock({ sourceKind: 'file', sourceId: picked });
      flashStatus('已加入本地视频/媒体参考卡');
    } catch (err) {
      flashStatus(String(err));
    } finally {
      busy = false;
    }
  }

  const focusedItem = $derived.by<SplitDockItem | null>(() => {
    if (!focusedItemId) return null;
    return dock.items.find((it) => it.id === focusedItemId) ?? null;
  });

  function flashStatus(msg: string): void {
    statusNotice = msg;
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      statusNotice = '';
    }, 2600);
  }

  async function refreshDock(): Promise<void> {
    try {
      dock = await getSplitDockState();
      widthDraft = dock.widthLogical;
      if (focusedItemId && !dock.items.some((it) => it.id === focusedItemId)) {
        focusedItemId = null;
      }
    } catch (err) {
      flashStatus(`加载失败：${String(err)}`);
    }
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      await refreshDock();
      try {
        displays = await listDisplays();
      } catch {
        displays = [];
      }
      if (disposed) return;
      const fn = await subscribeEvent<SplitDockState>('split-dock-updated', (next) => {
        if (!disposed && next && typeof next === 'object') {
          dock = next;
          widthDraft = next.widthLogical;
          if (focusedItemId && !dock.items.some((it) => it.id === focusedItemId)) {
            focusedItemId = null;
          }
        }
      });
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    })();

    return () => {
      disposed = true;
      if (unlisten) unlisten();
      if (noticeTimer) clearTimeout(noticeTimer);
    };
  });

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (e.key === 'Escape') {
      if (focusedItemId) {
        e.preventDefault();
        focusedItemId = null;
        focusZoom = 1.0;
      } else if (quickNoteOpen) {
        e.preventDefault();
        quickNoteOpen = false;
      } else if (widthPopoverOpen) {
        e.preventDefault();
        widthPopoverOpen = false;
      }
      return;
    }
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'v') {
      e.preventDefault();
      void handleAddClipboard();
    }
  }

  async function handleSetWidth(nextW: number): Promise<void> {
    const clamped = Math.max(240, Math.min(760, Math.round(nextW)));
    widthDraft = clamped;
    try {
      dock = await updateSplitDockLayout({ widthLogical: clamped });
      flashStatus(`分屏宽度 ${clamped}px`);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleSelectDisplay(displayId: number): Promise<void> {
    if (!Number.isFinite(displayId) || displayId < 0) return;
    try {
      dock = await updateSplitDockLayout({ displayId });
      flashStatus('已将侧边分屏栏切换至目标显示器');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleToggleEdge(): Promise<void> {
    const nextEdge: SplitDockEdge = dock.edge === 'right' ? 'left' : 'right';
    try {
      dock = await updateSplitDockLayout({ edge: nextEdge });
      flashStatus(nextEdge === 'left' ? '已切换至屏幕左侧分屏' : '已切换至屏幕右侧分屏');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleToggleReserveWorkArea(): Promise<void> {
    const next = !dock.reserveWorkArea;
    try {
      dock = await updateSplitDockLayout({ reserveWorkArea: next });
      flashStatus(
        next ? '已开启专属防遮挡分屏（最大化窗口不遮挡）' : '已切为轻量悬浮贴边模式'
      );
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleToggleExcludeCapture(): Promise<void> {
    const next = !dock.excludeFromCapture;
    try {
      dock = await updateSplitDockLayout({ excludeFromCapture: next });
      flashStatus(next ? '已设为录屏隐形（仅自己可见）' : '已允许录屏采集停靠栏');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleFitActiveWindow(): Promise<void> {
    try {
      const ok = await fitActiveWindowBesideDock();
      flashStatus(
        ok
          ? '已将主工作窗口并排铺满剩余区域'
          : '请先点击目标软件窗口（如浏览器/IDE）再一键并排'
      );
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleCollapse(collapsed: boolean): Promise<void> {
    try {
      dock = await setSplitDockCollapsed(collapsed);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleClose(): Promise<void> {
    try {
      dock = await closeSplitDock();
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleAddClipboard(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      dock = await addItemToSplitDock({ sourceKind: 'clipboard' });
      flashStatus('已加入系统剪贴板内容');
    } catch (err) {
      flashStatus(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleAbsorbAllPins(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      dock = await addItemToSplitDock({ sourceKind: 'all_pins' });
      flashStatus('已将桌面悬浮贴图收拢至侧边分屏栏');
    } catch (err) {
      flashStatus(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleSubmitQuickNote(): Promise<void> {
    const trimmed = quickNoteText.trim();
    if (!trimmed || busy) return;
    busy = true;
    try {
      dock = await addItemToSplitDock({ sourceKind: 'text', text: trimmed });
      quickNoteText = '';
      quickNoteOpen = false;
      flashStatus('已添加参考文字便签');
    } catch (err) {
      flashStatus(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleCaptureToDock(): Promise<void> {
    try {
      await startCapture('standard');
      flashStatus('框选截图后点击工具栏「入分屏栏」即可常驻');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handlePopToPin(item: SplitDockItem): Promise<void> {
    try {
      await popDockItemToPin(item.id);
      flashStatus('已弹出为桌面自由贴图');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleCompareItem(item: SplitDockItem): Promise<void> {
    const other = dock.items.find((it) => it.id !== item.id && it.kind === 'image');
    try {
      await openSplitCompare({
        leftSourceKind: 'dock',
        leftSourceId: item.id,
        rightSourceKind: other ? 'dock' : null,
        rightSourceId: other ? other.id : null,
        mode: 'curtain',
      });
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleOpenCompare(): Promise<void> {
    const imgs = dock.items.filter((it) => it.kind === 'image');
    try {
      await openSplitCompare({
        leftSourceKind: imgs[0] ? 'dock' : null,
        leftSourceId: imgs[0]?.id ?? null,
        rightSourceKind: imgs[1] ? 'dock' : null,
        rightSourceId: imgs[1]?.id ?? null,
        mode: 'curtain',
      });
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleOcrItem(item: SplitDockItem): Promise<void> {
    try {
      await runOcrOnFrame(item.frameId);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleCopyText(item: SplitDockItem): Promise<void> {
    if (!item.textContent) return;
    try {
      await copyTextToClipboard(item.textContent);
      flashStatus('已复制便签文字');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleCopyImage(item: SplitDockItem): Promise<void> {
    try {
      await copySplitDockItem(item.id);
      flashStatus('已复制参考图到剪贴板');
    } catch (err) {
      flashStatus(`复制失败：${String(err)}`);
    }
  }

  async function handleSaveImage(item: SplitDockItem): Promise<void> {
    try {
      const st = await getAppSettings();
      const gifInfo = resolveDockGifInfo(item);
      const ext = gifInfo ? 'gif' : st.exportFormat === 'jpeg' ? 'jpg' : st.exportFormat;
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'splitdock');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        ext,
        gifInfo ? 'GIF 动图' : `${ext.toUpperCase()} 图片`
      );
      if (targetPath === null) return;
      const saved = await saveSplitDockItem(item.id, targetPath);
      if (saved) {
        flashStatus(gifInfo ? 'GIF 动图已保存' : '参考图已保存');
      }
    } catch (err) {
      flashStatus(`保存失败：${String(err)}`);
    }
  }

  async function handleMove(itemId: string, dir: -1 | 1): Promise<void> {
    try {
      dock = await reorderSplitDockItem(itemId, dir);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleRemove(itemId: string): Promise<void> {
    try {
      dock = await removeSplitDockItem(itemId);
      if (focusedItemId === itemId) focusedItemId = null;
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleClearAll(): Promise<void> {
    try {
      dock = await clearSplitDockItems();
      focusedItemId = null;
      flashStatus('已清空停靠栏参考卡');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  function handleFocusWheel(e: WheelEvent): void {
    if (!focusedItem) return;
    const el = e.currentTarget as HTMLElement | null;
    const canScrollY = el ? el.scrollHeight > el.clientHeight + 2 : false;
    if (!(e.ctrlKey || e.metaKey) && canScrollY) {
      return;
    }
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.15 : -0.15;
    focusZoom = Math.max(0.5, Math.min(3.5, Number((focusZoom + delta).toFixed(2))));
  }
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

{#if dock.collapsed}
  <div class="collapsed-strip" class:is-left={dock.edge === 'left'}>
    <button
      type="button"
      class="expand-pill"
      title="展开侧边分屏停靠栏 (Ctrl+Shift+D)"
      aria-label="展开侧边分屏停靠栏"
      onclick={() => handleCollapse(false)}
    >
      <span class="strip-brand">瞬</span>
      <span class="strip-arrow">{dock.edge === 'right' ? '◀' : '▶'}</span>
      <span class="strip-count mono">{dock.items.length}</span>
    </button>
    <button
      type="button"
      class="strip-close"
      title="关闭侧边分屏停靠栏"
      aria-label="关闭侧边分屏停靠栏"
      onclick={handleClose}
    >
      ✕
    </button>
  </div>
{:else}
  <div class="dock-shell" class:is-left={dock.edge === 'left'}>
    <header class="dock-header">
      <div class="title-row">
        <div class="brand-lockup">
          <span class="brand-dot">瞬</span>
          <span class="title-text">分屏参考栏</span>
          <span
            class="mode-pill"
            class:active={dock.workAreaReservedActive}
            title="开启专属防遮挡后，系统最大化窗口会自动让出侧边区域"
          >
            {dock.workAreaReservedActive ? '专属区生效' : '悬浮贴边'}
          </span>
        </div>

        <div class="win-btns">
          <button
            type="button"
            class="icon-btn"
            title={dock.edge === 'right' ? '切换至屏幕左侧分屏' : '切换至屏幕右侧分屏'}
            aria-label="切换侧边分屏停靠方向（左侧或右侧）"
            onclick={handleToggleEdge}
          >
            ⇄
          </button>
          <button
            type="button"
            class="icon-btn mono"
            class:is-open={widthPopoverOpen}
            title="点击展开分屏宽度调节滑块 (240–760px)"
            aria-label="展开或收起分屏宽度调节面板"
            onclick={() => (widthPopoverOpen = !widthPopoverOpen)}
          >
            {dock.widthLogical}
          </button>
          <button
            type="button"
            class="icon-btn"
            title="贴边折叠（临时恢复 100% 桌面宽度）"
            aria-label="贴边折叠分屏停靠栏"
            onclick={() => handleCollapse(true)}
          >
            {dock.edge === 'right' ? '⇥' : '⇤'}
          </button>
          <button
            type="button"
            class="icon-btn close-btn"
            title="关闭停靠栏并恢复桌面全宽"
            aria-label="关闭分屏停靠栏"
            onclick={handleClose}
          >
            ✕
          </button>
        </div>
      </div>

      <div class="control-row">
        <button
          type="button"
          class="chip-btn"
          class:is-on={dock.reserveWorkArea}
          title="为单显示器划出防遮挡专属分屏区，最大化窗口不再覆盖参考图"
          aria-label="切换防遮挡专属分屏工作区模式"
          onclick={handleToggleReserveWorkArea}
        >
          <Icon name="split" size={12} />
          防遮挡分屏
        </button>

        <button
          type="button"
          class="chip-btn"
          title="将上一个活动应用窗口一键并排铺满剩余主屏"
          aria-label="将当前外部活动窗口并排铺满剩余主屏区域"
          onclick={handleFitActiveWindow}
        >
          并排主窗
        </button>

        <button
          type="button"
          class="chip-btn"
          class:is-on={dock.excludeFromCapture}
          title="开启后录屏与截图中完全隐形，仅自己可见"
          aria-label="切换分屏栏录屏隐形属性"
          onclick={handleToggleExcludeCapture}
        >
          {dock.excludeFromCapture ? '录屏隐形' : '录屏可见'}
        </button>

        {#if displays.length > 1}
          <select
            class="disp-select"
            value={dock.displayId}
            title="选择分屏停靠栏所在显示器"
            aria-label="选择侧边分屏停靠栏所在显示器"
            onchange={(e) => handleSelectDisplay(Number(e.currentTarget.value))}
          >
            {#each displays as d, i (d.displayId)}
              <option value={d.displayId}>
                屏{i + 1}{d.isDefault ? '·主' : ''} ({d.widthPx}×{d.heightPx})
              </option>
            {/each}
          </select>
        {/if}
      </div>

      {#if widthPopoverOpen}
        <div class="width-panel">
          <div class="width-presets">
            {#each WIDTH_PRESETS as preset (preset)}
              <button
                type="button"
                class="mini-btn mono"
                class:preset-on={dock.widthLogical === preset}
                aria-label={`设置分屏宽度为 ${preset} 像素`}
                onclick={() => handleSetWidth(preset)}
              >
                {preset}
              </button>
            {/each}
            <span class="spacer"></span>
            <span class="mono width-val">{widthDraft}px</span>
          </div>
          <input
            type="range"
            min="240"
            max="760"
            step="10"
            bind:value={widthDraft}
            class="width-slider"
            aria-label="平滑拖动调节分屏停靠栏逻辑宽度"
            onchange={() => handleSetWidth(widthDraft)}
          />
        </div>
      {/if}

      <div class="action-bar">
        <button
          type="button"
          class="act-btn primary"
          disabled={busy}
          aria-label="截取屏幕区域并放入分屏停靠栏"
          onclick={handleCaptureToDock}
        >
          + 截图
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          aria-label="将系统剪贴板图片或文字加入分屏停靠栏"
          onclick={handleAddClipboard}
        >
          + 剪贴板
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          aria-label="添加快速参考文字便签到分屏停靠栏"
          onclick={() => (quickNoteOpen = !quickNoteOpen)}
        >
          + 便签
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          title="载入本地图片或 GIF 动图到侧边参考栏边播边对照"
          aria-label="添加本地图片或 GIF 动图到分屏停靠栏"
          onclick={handleAddLocalImageOrGif}
        >
          + 图/GIF
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          title="载入本地视频到侧边参考栏边播边对照"
          aria-label="添加本地视频到分屏停靠栏"
          onclick={handleAddLocalVideoOrMedia}
        >
          + 视频
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          title="把桌面零散悬浮贴图一键收拢进侧边栏"
          aria-label="收拢当前全部桌面悬浮贴图到分屏停靠栏"
          onclick={handleAbsorbAllPins}
        >
          收拢贴图
        </button>
        <button
          type="button"
          class="act-btn accent"
          title="打开双图分屏 / 滑动卷帘 / 像素差异对比工作台"
          aria-label="打开双图分屏对比工作台"
          onclick={handleOpenCompare}
        >
          <Icon name="compare" size={12} />
          对比
        </button>
      </div>

      {#if quickNoteOpen}
        <div class="note-editor">
          <textarea
            class="note-input"
            rows="3"
            bind:value={quickNoteText}
            placeholder="输入接口字段、代码片段或演讲提纲，回车加入侧边参考栏（Shift+Enter 换行）…"
            aria-label="输入分屏参考便签文本内容"
            onkeydown={(e) => {
              if (e.isComposing || e.keyCode === 229) return;
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                if (quickNoteText.trim() && !busy) {
                  void handleSubmitQuickNote();
                }
              }
            }}
          ></textarea>
          <div class="note-actions">
            <button
              type="button"
              class="act-btn"
              aria-label="取消新建参考便签"
              onclick={() => (quickNoteOpen = false)}
            >
              取消
            </button>
            <button
              type="button"
              class="act-btn primary"
              disabled={!quickNoteText.trim() || busy}
              aria-label="确认添加参考便签到分屏停靠栏"
              onclick={handleSubmitQuickNote}
            >
              放入分屏栏
            </button>
          </div>
        </div>
      {/if}

      {#if statusNotice}
        <div class="status-banner" role="status">{statusNotice}</div>
      {/if}
    </header>

    {#if focusedItem}
      {@const focusedGifInfo = resolveDockGifInfo(focusedItem)}
      {@const focusedGifCtrl = getGifControlState(focusedItem.id)}
      <section class="focus-viewer" aria-label="单卡放大精查视图">
        <div class="focus-bar">
          <button
            type="button"
            class="mini-btn"
            aria-label="返回分屏参考卡片列表"
            onclick={() => {
              focusedItemId = null;
              focusZoom = 1.0;
            }}
          >
            ← 返回列表
          </button>
          <span class="focus-title">{focusedItem.title}</span>
          <span class="mono zoom-tag">{Math.round(focusZoom * 100)}%</span>
          {#if focusedGifInfo}
            <button
              type="button"
              class="mini-btn"
              aria-label={focusedGifCtrl.playing ? '暂停当前放大查看的 GIF 动图' : '播放当前放大查看的 GIF 动图'}
              onclick={() => focusedItem && handleToggleGifPlay(focusedItem.id)}
            >
              {focusedGifCtrl.playing ? '⏸ 暂停' : '▶ 播放'}
            </button>
            <button
              type="button"
              class="mini-btn"
              aria-label="重头播放当前放大查看的 GIF 动图"
              onclick={() => focusedItem && handleReplayGif(focusedItem.id)}
            >
              ↺ 重播
            </button>
          {/if}
          <button
            type="button"
            class="mini-btn"
            aria-label="复制当前放大查看的参考图"
            onclick={() => focusedItem && handleCopyImage(focusedItem)}
          >
            复制
          </button>
          <button
            type="button"
            class="mini-btn"
            aria-label="保存当前放大查看的参考图"
            onclick={() => focusedItem && handleSaveImage(focusedItem)}
          >
            保存
          </button>
          <button
            type="button"
            class="mini-btn"
            aria-label="重置放大比例为 100%"
            onclick={() => (focusZoom = 1.0)}
          >
            1:1
          </button>
        </div>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="focus-stage"
          onwheel={handleFocusWheel}
          ondblclick={() => (focusZoom = 1.0)}
        >
          <img
            src={focusedGifInfo
              ? resolveGifDisplaySrc(focusedGifInfo.src, frameUrl(focusedItem.frameId), focusedGifCtrl)
              : frameUrl(focusedItem.frameId)}
            alt={focusedItem.title}
            class="focus-img"
            style:width={`${Math.round(focusZoom * 100)}%`}
          />
        </div>
      </section>
    {:else}
      <main class="dock-body">
        {#if dock.items.length === 0}
          <div class="empty-state">
            <div class="empty-icon"><Icon name="split" size={28} /></div>
            <strong>单显示器专属侧边分屏区已就绪</strong>
            <p>
              在这里常驻接口文档截图、设计稿、报错日志或 SQL 片段，左侧最大化编写代码或浏览网页互不遮挡。
            </p>
            <div class="empty-tips">
              <span>• 截图工具栏点 <b>「入分屏栏」</b> 或右键任意贴图 <b>「移入侧边分屏停靠栏」</b></span>
              <span>• 在本栏内直接按 <kbd class="mono">Ctrl+V</kbd> 秒贴剪贴板图/文 · <kbd class="mono">Ctrl+Shift+D</kbd> 一键折叠/展开</span>
            </div>
          </div>
        {:else}
          <div class="list-meta">
            <span>共 {dock.items.length} 张参考卡 · 点击图片可滚轮精查</span>
            <button
              type="button"
              class="link-danger"
              aria-label="清空全部侧边分屏参考卡"
              onclick={handleClearAll}
            >
              清空
            </button>
          </div>

          <div class="card-stack">
            {#each dock.items as item, idx (item.id)}
              {@const videoInfo = resolveDockVideoInfo(item)}
              {@const gifInfo = resolveDockGifInfo(item)}
              {@const videoCtrl = getVideoControlState(item.id)}
              {@const gifCtrl = getGifControlState(item.id)}
              <article class="ref-card">
                <div class="card-head">
                  <span class="card-title" title={item.title}>{item.title}</span>
                  <span class="card-dim mono">
                    {#if videoInfo}视频 · {:else if gifInfo}GIF 动图 · {/if}{item.width}×{item.height}
                  </span>
                </div>

                {#if item.kind === 'text' && item.textContent}
                  <pre class="text-preview">{item.textContent}</pre>
                {:else if gifInfo}
                  <div class="video-card-wrap">
                    <button
                      type="button"
                      class="img-trigger"
                      title="点击进入放大精查模式"
                      aria-label={`点击放大查看 GIF 动图 ${item.title}`}
                      onclick={() => {
                        focusedItemId = item.id;
                        focusZoom = 1.0;
                      }}
                    >
                      <img
                        src={resolveGifDisplaySrc(gifInfo.src, frameUrl(item.frameId), gifCtrl)}
                        alt={item.title}
                        class="thumb-img"
                      />
                    </button>
                    <div class="video-controls" role="toolbar" aria-label={`GIF 动图 ${item.title} 播放控制`}>
                      <button
                        type="button"
                        class="mini-btn"
                        aria-label={gifCtrl.playing ? `暂停动图 ${item.title}` : `播放动图 ${item.title}`}
                        onclick={() => handleToggleGifPlay(item.id)}
                      >
                        {gifCtrl.playing ? '⏸ 暂停' : '▶ 播放'}
                      </button>
                      <button
                        type="button"
                        class="mini-btn"
                        aria-label={`从头重播动图 ${item.title}`}
                        onclick={() => handleReplayGif(item.id)}
                      >
                        ↺ 重播
                      </button>
                    </div>
                  </div>
                {:else if videoInfo}
                  <div class="video-card-wrap">
                    <video
                      use:bindVideoElement={item.id}
                      src={videoInfo.src}
                      poster={frameUrl(item.frameId)}
                      crossorigin="anonymous"
                      class="thumb-video"
                      loop={videoCtrl.loop}
                      muted={videoCtrl.muted}
                      playsinline
                      onplay={() => patchVideoControlState(item.id, { playing: true })}
                      onpause={() => patchVideoControlState(item.id, { playing: false })}
                    ></video>
                    <div class="video-controls" role="toolbar" aria-label={`视频 ${item.title} 播放控制`}>
                      <button
                        type="button"
                        class="mini-btn"
                        aria-label={videoCtrl.playing ? `暂停视频 ${item.title}` : `播放视频 ${item.title}`}
                        onclick={() => handleToggleVideoPlay(item.id)}
                      >
                        {videoCtrl.playing ? '⏸ 暂停' : '▶ 播放'}
                      </button>
                      <button
                        type="button"
                        class="mini-btn"
                        class:preset-on={videoCtrl.loop}
                        aria-label={videoCtrl.loop ? `关闭循环播放 ${item.title}` : `开启循环播放 ${item.title}`}
                        aria-pressed={videoCtrl.loop}
                        onclick={() => handleToggleVideoLoop(item.id)}
                      >
                        循环
                      </button>
                      <button
                        type="button"
                        class="mini-btn"
                        aria-label={videoCtrl.muted ? `取消静音 ${item.title}` : `静音播放 ${item.title}`}
                        aria-pressed={videoCtrl.muted}
                        onclick={() => handleToggleVideoMute(item.id)}
                      >
                        {videoCtrl.muted ? '🔇 静音' : '🔊 有声'}
                      </button>
                      <button
                        type="button"
                        class="mini-btn primary-mini"
                        aria-label={`截取视频 ${item.title} 当前帧并复制到剪贴板`}
                        onclick={() => void handleCaptureVideoFrameCopy(item)}
                      >
                        截取当前帧复制
                      </button>
                    </div>
                  </div>
                {:else}
                  <button
                    type="button"
                    class="img-trigger"
                    title="点击进入放大精查模式"
                    aria-label={`点击放大查看参考图 ${item.title}`}
                    onclick={() => {
                      focusedItemId = item.id;
                      focusZoom = 1.0;
                    }}
                  >
                    <img src={frameUrl(item.frameId)} alt={item.title} class="thumb-img" />
                  </button>
                {/if}

                <div class="card-actions">
                  {#if item.kind === 'text' && item.textContent}
                    <button
                      type="button"
                      class="mini-btn"
                      aria-label={`复制便签 ${item.title} 的文本内容`}
                      onclick={() => handleCopyText(item)}
                    >
                      复制文字
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="mini-btn"
                      title="复制高清原图到剪贴板"
                      aria-label={`复制参考图 ${item.title} 到剪贴板`}
                      onclick={() => handleCopyImage(item)}
                    >
                      复制
                    </button>
                    <button
                      type="button"
                      class="mini-btn"
                      title="保存参考图到本地文件"
                      aria-label={`保存参考图 ${item.title} 到本地`}
                      onclick={() => handleSaveImage(item)}
                    >
                      保存
                    </button>
                    <button
                      type="button"
                      class="mini-btn"
                      aria-label={`对参考图 ${item.title} 执行离线 OCR 识字`}
                      onclick={() => handleOcrItem(item)}
                    >
                      OCR
                    </button>
                    <button
                      type="button"
                      class="mini-btn"
                      aria-label={`以参考图 ${item.title} 发起双图分屏对比`}
                      onclick={() => handleCompareItem(item)}
                    >
                      对比
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="mini-btn"
                    title="弹出为桌面自由悬浮贴图"
                    aria-label={`将 ${item.title} 弹出为自由置顶贴图`}
                    onclick={() => handlePopToPin(item)}
                  >
                    弹出贴图
                  </button>
                  <div class="spacer"></div>
                  {#if idx > 0}
                    <button
                      type="button"
                      class="mini-btn"
                      aria-label={`上移参考卡 ${item.title}`}
                      onclick={() => handleMove(item.id, -1)}
                    >
                      ↑
                    </button>
                  {/if}
                  {#if idx + 1 < dock.items.length}
                    <button
                      type="button"
                      class="mini-btn"
                      aria-label={`下移参考卡 ${item.title}`}
                      onclick={() => handleMove(item.id, 1)}
                    >
                      ↓
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="mini-btn danger"
                    aria-label={`从分屏停靠栏移除 ${item.title}`}
                    onclick={() => handleRemove(item.id)}
                  >
                    ✕
                  </button>
                </div>
              </article>
            {/each}
          </div>
        {/if}
      </main>
    {/if}
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    padding: 0;
    height: 100%;
    overflow: hidden;
    background: var(--bg-canvas);
    color: var(--text-primary);
    font-family: var(--font-sans);
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .video-card-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .thumb-video {
    width: 100%;
    max-height: 220px;
    border-radius: 6px;
    background: var(--bg-canvas);
    object-fit: contain;
  }

  .video-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .primary-mini {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: color-mix(in srgb, var(--brand-primary) 35%, transparent);
    font-weight: 600;
  }

  .collapsed-strip {
    height: 100vh;
    width: 100vw;
    background: var(--bg-sidebar);
    border-left: 1px solid var(--border-strong);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: space-between;
    padding: 10px 2px;
    box-sizing: border-box;
  }

  .collapsed-strip.is-left {
    border-left: none;
    border-right: 1px solid var(--border-strong);
  }

  .expand-pill {
    flex: 1;
    width: 100%;
    background: transparent;
    border: none;
    color: var(--text-primary);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 4px 0;
  }

  .expand-pill:hover {
    background: var(--brand-soft);
  }

  .strip-brand {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: linear-gradient(145deg, var(--brand-primary), var(--brand-hover));
    color: var(--text-on-brand);
    font-size: 12px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .strip-arrow {
    font-size: 11px;
    color: var(--brand-text);
  }

  .strip-count {
    font-size: 11px;
    padding: 2px 5px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .strip-close {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: none;
    background: var(--status-danger-bg);
    color: var(--status-danger);
    cursor: pointer;
    font-size: 11px;
  }

  .strip-close:hover {
    background: var(--status-danger);
    color: var(--text-on-brand);
  }

  .dock-shell {
    height: 100vh;
    width: 100vw;
    display: flex;
    flex-direction: column;
    background: var(--bg-canvas);
    border-left: 1px solid var(--border-subtle);
    box-sizing: border-box;
  }

  .dock-shell.is-left {
    border-left: none;
    border-right: 1px solid var(--border-subtle);
  }

  .dock-header {
    padding: 10px 12px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex-shrink: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .brand-lockup {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    overflow: hidden;
  }

  .title-text,
  .mode-pill {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .win-btns {
    flex-shrink: 0;
  }

  .brand-dot {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: linear-gradient(145deg, var(--brand-primary), var(--brand-hover));
    color: var(--text-on-brand);
    font-size: 11px;
    font-weight: 800;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .title-text {
    font-size: 13px;
    font-weight: 700;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .mode-pill {
    font-size: 10px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    white-space: nowrap;
  }

  .mode-pill.active {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: color-mix(in srgb, var(--status-success) 32%, transparent);
  }

  .win-btns {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .icon-btn {
    height: 24px;
    min-width: 24px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .icon-btn:hover,
  .icon-btn.is-open {
    background: var(--bg-card-hover);
    border-color: var(--brand-primary);
    color: var(--text-primary);
  }

  .disp-select {
    height: 25px;
    max-width: 150px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 11px;
    cursor: pointer;
  }

  .width-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .width-presets {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .mini-btn.preset-on {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
    font-weight: 600;
  }

  .width-val {
    font-size: 11px;
    font-weight: 600;
    color: var(--brand-text);
  }

  .width-slider {
    width: 100%;
    accent-color: var(--brand-primary);
    cursor: pointer;
  }

  .icon-btn.close-btn:hover {
    background: var(--status-danger-bg);
    border-color: color-mix(in srgb, var(--status-danger) 40%, transparent);
    color: var(--status-danger);
  }

  .control-row,
  .action-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .chip-btn {
    height: 25px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .chip-btn.is-on {
    background: var(--brand-soft);
    border-color: color-mix(in srgb, var(--brand-primary) 42%, transparent);
    color: var(--brand-text);
    font-weight: 600;
  }

  .chip-btn:hover {
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .act-btn {
    height: 26px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .act-btn.primary {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .act-btn.accent {
    background: var(--brand-soft);
    border-color: color-mix(in srgb, var(--brand-primary) 34%, transparent);
    color: var(--brand-text);
  }

  .act-btn:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .act-btn.primary:hover:not(:disabled) {
    background: var(--brand-hover);
    border-color: var(--brand-hover);
  }

  .act-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .note-editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
  }

  .note-input {
    width: 100%;
    box-sizing: border-box;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    padding: 8px;
    font-size: 12px;
    resize: vertical;
  }

  .note-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }

  .status-banner {
    font-size: 11px;
    padding: 5px 9px;
    border-radius: var(--radius-sm);
    background: var(--brand-soft);
    border: 1px solid color-mix(in srgb, var(--brand-primary) 28%, transparent);
    color: var(--brand-text);
  }

  .dock-body {
    flex: 1;
    overflow-y: auto;
    padding: 10px 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .empty-state {
    margin: auto 0;
    padding: 20px 14px;
    border-radius: var(--radius-lg);
    border: 1px dashed var(--border-strong);
    background: var(--bg-card);
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .empty-icon {
    color: var(--brand-text);
  }

  .empty-state strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .empty-state p {
    margin: 0;
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-muted);
  }

  .empty-tips {
    margin-top: 4px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: left;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .list-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-muted);
  }

  .link-danger {
    background: none;
    border: none;
    color: var(--status-danger);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    padding: 0;
  }

  .card-stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ref-card {
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-sm);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .card-head {
    padding: 7px 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .card-title {
    font-size: 12px;
    font-weight: 650;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-dim {
    font-size: 10px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .img-trigger {
    width: 100%;
    padding: 8px;
    border: none;
    background: var(--bg-stage);
    cursor: zoom-in;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .thumb-img {
    max-width: 100%;
    max-height: 240px;
    object-fit: contain;
    border-radius: var(--radius-xs);
    display: block;
  }

  .text-preview {
    margin: 0;
    padding: 10px;
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 12px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 180px;
    overflow-y: auto;
    font-family: var(--font-mono);
  }

  .card-actions {
    padding: 6px 8px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    background: var(--bg-surface-subtle);
    border-top: 1px solid var(--border-subtle);
  }

  .spacer {
    flex: 1;
  }

  .mini-btn {
    height: 23px;
    padding: 0 7px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
  }

  .mini-btn:hover {
    border-color: var(--brand-primary);
    color: var(--text-primary);
    background: var(--bg-card-hover);
  }

  .mini-btn.danger {
    color: var(--status-danger);
  }

  .mini-btn.danger:hover {
    background: var(--status-danger-bg);
    border-color: color-mix(in srgb, var(--status-danger) 40%, transparent);
  }

  .focus-viewer {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .focus-bar {
    padding: 8px 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .focus-title {
    flex: 1;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .zoom-tag {
    font-size: 11px;
    font-weight: 600;
    color: var(--brand-text);
  }

  .focus-stage {
    flex: 1;
    overflow: auto;
    padding: 12px;
    background: var(--bg-stage);
    display: flex;
    align-items: flex-start;
    justify-content: flex-start;
  }

  .focus-img {
    height: auto;
    margin: 0 auto;
    border-radius: var(--radius-sm);
    box-shadow: var(--shadow-md);
  }
</style>
