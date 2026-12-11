<script lang="ts">
  import { onMount } from 'svelte';
  import {
    closePinWindow,
    copyPinImage,
    copyTextToClipboard,
    frameUrl,
    getAppSettings,
    getPinMeta,
    nudgePinPosition,
    openExternalUrl,
    reAnnotatePin,
    resolveSaveTargetPath,
    runOcrOnFrame,
    savePinImage,
    scanQrOnFrame,
    setPinClickThrough,
    startWindowDragFromEvent,
    subscribeEvent,
    updatePinTransform,
  } from '../lib/api';
  import { previewFilenameTemplate, type PinWindowMeta, type QrScanResultData } from '../lib/types';

  interface Props {
    pinId: string;
  }

  let { pinId }: Props = $props();

  let meta = $state<PinWindowMeta | null>(null);
  let hovered = $state(false);
  let menuOpen = $state(false);
  let menuPos = $state({ x: 0, y: 0 });
  let hudBadge = $state('');
  let qrResult = $state<QrScanResultData | null>(null);
  let badgeTimer: ReturnType<typeof setTimeout> | null = null;

  function flashHud(text: string): void {
    hudBadge = text;
    if (badgeTimer) clearTimeout(badgeTimer);
    badgeTimer = setTimeout(() => {
      hudBadge = '';
    }, 1400);
  }

  async function refreshMeta(): Promise<void> {
    if (!pinId) return;
    meta = await getPinMeta(pinId);
  }

  onMount(() => {
    let disposed = false;
    let un1: (() => void) | null = null;
    let un2: (() => void) | null = null;

    void (async () => {
      await refreshMeta();
      if (disposed) return;
      const fn1 = await subscribeEvent<PinWindowMeta>('pin-updated', (updated) => {
        if (!disposed && updated && updated.pinId === pinId) {
          meta = updated;
        }
      });
      if (disposed) {
        fn1();
        return;
      }
      un1 = fn1;

      const fn2 = await subscribeEvent('pins-updated', () => {
        if (!disposed) void refreshMeta();
      });
      if (disposed) {
        fn2();
      } else {
        un2 = fn2;
      }
    })();

    return () => {
      disposed = true;
      if (un1) un1();
      if (un2) un2();
      if (badgeTimer) clearTimeout(badgeTimer);
    };
  });

  async function handleWheel(e: WheelEvent): Promise<void> {
    if (!meta || meta.collapsed) return;
    e.preventDefault();
    const step = e.deltaY < 0 ? 1 : -1;
    if (e.ctrlKey || e.metaKey) {
      const nextOpacity = Math.max(0.2, Math.min(1.0, Number((meta.opacity + step * 0.08).toFixed(2))));
      meta = await updatePinTransform({ pinId: meta.pinId, opacity: nextOpacity });
      flashHud(`透明度 ${Math.round(nextOpacity * 100)}%`);
    } else if (!meta.thumbnailMode) {
      if (meta.locked) {
        flashHud('贴图已锁定 (按 L 解锁)');
        return;
      }
      const nextScale = Math.max(0.3, Math.min(3.0, Number((meta.scale + step * 0.1).toFixed(2))));
      meta = await updatePinTransform({ pinId: meta.pinId, scale: nextScale });
      flashHud(`${Math.round(nextScale * 100)}%`);
    }
  }

  async function handleRotate90(): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (按 L 解锁)');
      return;
    }
    const nextDeg = (meta.rotationDeg + 90) % 360;
    meta = await updatePinTransform({ pinId: meta.pinId, rotationDeg: nextDeg });
    flashHud(`旋转 ${nextDeg}°`);
  }

  async function handleFlipH(): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (按 L 解锁)');
      return;
    }
    meta = await updatePinTransform({ pinId: meta.pinId, flipHorizontal: !meta.flipHorizontal });
    flashHud(meta.flipHorizontal ? '已水平镜像' : '已取消水平镜像');
  }

  async function handleFlipV(): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (按 L 解锁)');
      return;
    }
    meta = await updatePinTransform({ pinId: meta.pinId, flipVertical: !meta.flipVertical });
    flashHud(meta.flipVertical ? '已垂直翻转' : '已取消垂直翻转');
  }

  async function handleToggleThumbnail(): Promise<void> {
    if (!meta) return;
    meta = await updatePinTransform({ pinId: meta.pinId, thumbnailMode: !meta.thumbnailMode });
    flashHud(meta.thumbnailMode ? '缩略图模式 (M 还原)' : '已还原贴图尺寸');
  }

  async function handleToggleLock(): Promise<void> {
    if (!meta) return;
    meta = await updatePinTransform({ pinId: meta.pinId, locked: !meta.locked });
    flashHud(meta.locked ? '已锁定位置与缩放 (L 解锁)' : '已解除锁定');
  }

  async function adjustOpacityBy(delta: number): Promise<void> {
    if (!meta) return;
    const nextOpacity = Math.max(0.2, Math.min(1.0, Number((meta.opacity + delta).toFixed(2))));
    meta = await updatePinTransform({ pinId: meta.pinId, opacity: nextOpacity });
    flashHud(`透明度 ${Math.round(nextOpacity * 100)}%`);
  }

  async function handleGrayscale(): Promise<void> {
    if (!meta) return;
    meta = await updatePinTransform({ pinId: meta.pinId, grayscale: !meta.grayscale });
    flashHud(meta.grayscale ? '灰阶对比开' : '恢复彩色');
  }

  async function handleResetScale(): Promise<void> {
    if (!meta) return;
    meta = await updatePinTransform({
      pinId: meta.pinId,
      locked: false,
      scale: 1.0,
      opacity: 1.0,
      rotationDeg: 0,
      flipHorizontal: false,
      flipVertical: false,
      grayscale: false,
      thumbnailMode: false,
    });
    flashHud('已恢复 100%');
  }

  async function handleToggleCollapse(): Promise<void> {
    if (!meta) return;
    meta = await updatePinTransform({ pinId: meta.pinId, collapsed: !meta.collapsed });
  }

  async function handleEnableClickThrough(): Promise<void> {
    if (!meta) return;
    menuOpen = false;
    meta = await setPinClickThrough(meta.pinId, true);
    flashHud('穿透已开启 · Ctrl+Shift+T 恢复');
  }

  async function handleCopy(): Promise<void> {
    if (!meta) return;
    try {
      if (meta.isTextCard && meta.cardText) {
        await copyTextToClipboard(meta.cardText);
        flashHud('已复制贴图文字');
      } else {
        await copyPinImage(meta.pinId);
        flashHud('已复制贴图');
      }
    } catch (err) {
      flashHud(String(err));
    }
  }

  async function handleCopyTextOnly(): Promise<void> {
    if (!meta?.cardText) return;
    try {
      await copyTextToClipboard(meta.cardText);
      flashHud('已复制文字内容');
    } catch (err) {
      flashHud(String(err));
    }
  }

  async function handleSave(withBeautify: boolean): Promise<void> {
    if (!meta) return;
    try {
      const st = await getAppSettings();
      const beautify = withBeautify ? { ...st.beautifyConfig, enabled: true } : undefined;
      const ext = withBeautify ? 'png' : st.exportFormat === 'jpeg' ? 'jpg' : st.exportFormat;
      const baseName = previewFilenameTemplate(st.filenameTemplate, withBeautify ? 'beautify' : 'pin');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        ext,
        `${ext.toUpperCase()} 图片`
      );
      if (targetPath === null) {
        return;
      }
      const saved = await savePinImage(meta.pinId, targetPath, beautify);
      if (saved) {
        flashHud(withBeautify ? '美化图已保存' : '已保存文件');
      }
    } catch (err) {
      flashHud(`保存失败：${String(err)}`);
    }
  }

  async function handleOcr(): Promise<void> {
    if (!meta) return;
    try {
      await runOcrOnFrame(meta.frameId);
    } catch (err) {
      flashHud(String(err));
    }
  }

  async function handleQrScan(): Promise<void> {
    if (!meta) return;
    try {
      const res = await scanQrOnFrame(meta.frameId);
      if (res.items.length > 0) {
        qrResult = res;
      } else {
        flashHud('未检测到二维码');
      }
    } catch (err) {
      flashHud(String(err));
    }
  }

  async function adjustZoomBy(delta: number): Promise<void> {
    if (!meta || meta.collapsed) return;
    const nextScale = Math.max(0.3, Math.min(3.0, Number((meta.scale + delta).toFixed(2))));
    meta = await updatePinTransform({ pinId: meta.pinId, scale: nextScale });
    flashHud(`${Math.round(nextScale * 100)}%`);
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (!meta) return;
    const lower = e.key.toLowerCase();
    if (e.key === 'Escape') {
      if (menuOpen) {
        menuOpen = false;
      } else if (qrResult) {
        qrResult = null;
      } else {
        void closePinWindow(meta.pinId);
      }
    } else if ((e.ctrlKey || e.metaKey) && lower === 'c') {
      const selectedText = typeof window !== 'undefined' ? window.getSelection()?.toString() : '';
      if (meta.isTextCard && selectedText) {
        return;
      }
      e.preventDefault();
      void handleCopy();
    } else if ((e.ctrlKey || e.metaKey) && lower === 's') {
      e.preventDefault();
      void handleSave(false);
    } else if (e.key === ' ') {
      e.preventDefault();
      void handleToggleCollapse();
    } else if (e.key === '0') {
      void handleResetScale();
    } else if (e.key === '+' || e.key === '=' || e.key === 'Add') {
      e.preventDefault();
      void adjustZoomBy(0.1);
    } else if (e.key === '-' || e.key === '_' || e.key === 'Subtract') {
      e.preventDefault();
      void adjustZoomBy(-0.1);
    } else if (e.key === '[' || ((e.ctrlKey || e.metaKey) && e.key === 'ArrowDown')) {
      e.preventDefault();
      void adjustOpacityBy(-0.08);
    } else if (e.key === ']' || ((e.ctrlKey || e.metaKey) && e.key === 'ArrowUp')) {
      e.preventDefault();
      void adjustOpacityBy(0.08);
    } else if (['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key) && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      if (meta.locked) {
        flashHud('贴图已锁定 (按 L 解锁)');
        return;
      }
      const step = e.shiftKey ? 10 : 1;
      const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
      const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
      void nudgePinPosition(meta.pinId, dx, dy).then((next) => {
        meta = next;
      });
    } else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
      if (lower === 'r') {
        void handleRotate90();
      } else if (lower === 'h') {
        void handleFlipH();
      } else if (lower === 'v') {
        void handleFlipV();
      } else if (lower === 'm') {
        void handleToggleThumbnail();
      } else if (lower === 'l') {
        void handleToggleLock();
      } else if (lower === 'g') {
        void handleGrayscale();
      } else if (lower === 'o') {
        void handleOcr();
      } else if (lower === 'q') {
        void handleQrScan();
      } else if (lower === 'e') {
        void reAnnotatePin(meta.pinId);
      } else if (lower === 't') {
        if (meta.clickThrough) {
          void setPinClickThrough(meta.pinId, false).then((next) => {
            meta = next;
            flashHud('已取消鼠标穿透');
          });
        } else {
          void handleEnableClickThrough();
        }
      }
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

{#if meta}
  <div
    class="pin-shell"
    class:hovered
    class:click-through={meta.clickThrough}
    class:thumbnail-mode={Boolean(meta.thumbnailMode)}
    class:locked={Boolean(meta.locked)}
    role="region"
    aria-label="桌面置顶贴图窗口"
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => {
      hovered = false;
      menuOpen = false;
    }}
    onwheel={handleWheel}
    oncontextmenu={(e) => {
      e.preventDefault();
      const menuW = 176;
      const menuH = Math.min(340, Math.max(80, window.innerHeight - 8));
      const clampedX = Math.max(4, Math.min(e.clientX, window.innerWidth - menuW));
      const clampedY = Math.max(4, Math.min(e.clientY, window.innerHeight - menuH - 4));
      menuPos = { x: clampedX, y: clampedY };
      menuOpen = true;
    }}
  >
    {#if meta.collapsed}
      <!-- Compact Collapsed Title Chip -->
      <div class="collapsed-bar hud-glass" role="presentation" onmousedown={startWindowDragFromEvent}>
        <span>📌 贴图 · {Math.round(meta.scale * 100)}%</span>
        <div class="collapsed-btns">
          <button
            type="button"
            class="micro-btn primary"
            aria-label="展开折叠的贴图窗口"
            onclick={handleToggleCollapse}
          >
            展开
          </button>
          <button
            type="button"
            class="micro-btn danger"
            aria-label="关闭折叠的贴图窗口"
            onclick={() => meta && closePinWindow(meta.pinId)}
          >
            ✕
          </button>
        </div>
      </div>
    {:else}
      <!-- Edge-to-Edge Pinned Image or Native-Font Text Card (Drag Anywhere) -->
      <div
        class="img-stage"
        class:locked={Boolean(meta.locked)}
        role="presentation"
        onmousedown={(e) => {
          menuOpen = false;
          if (!meta?.locked) {
            startWindowDragFromEvent(e);
          }
        }}
        ondblclick={() => {
          if (meta?.thumbnailMode) {
            void handleToggleThumbnail();
          } else {
            void handleToggleCollapse();
          }
        }}
      >
        {#if meta.isTextCard && meta.cardText}
          <div
            class="text-pin-card"
            style:opacity={meta.opacity}
            style:transform={`rotate(${meta.rotationDeg}deg) scaleX(${meta.flipHorizontal ? -1 : 1}) scaleY(${meta.flipVertical ? -1 : 1})`}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
          >
            <div class="text-pin-head">📝 剪贴板文字贴图</div>
            <pre
              class="text-pin-body selectable"
              ondblclick={(e) => e.stopPropagation()}
            >{meta.cardText}</pre>
          </div>
        {:else}
          <img
            src={frameUrl(meta.frameId)}
            alt="桌面置顶贴图内容"
            class="pin-img"
            class:thumb-cover={Boolean(meta.thumbnailMode)}
            draggable="false"
            style:opacity={meta.opacity}
            style:transform={`rotate(${meta.rotationDeg}deg) scaleX(${meta.flipHorizontal ? -1 : 1}) scaleY(${meta.flipVertical ? -1 : 1})`}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
          />
        {/if}
      </div>

      {#if meta.locked && !meta.clickThrough}
        <div class="lock-badge">🔒 已锁定 (L)</div>
      {/if}

      {#if meta.thumbnailMode && !meta.clickThrough}
        <button
          type="button"
          class="thumb-restore-badge"
          title="点击还原完整贴图 (M)"
          aria-label="从缩略图还原贴图原始尺寸"
          onclick={handleToggleThumbnail}
        >
          ⤢
        </button>
      {/if}

      {#if meta.clickThrough}
        <div class="ct-badge">穿透中 · Ctrl+Shift+T 恢复</div>
      {/if}

      {#if hudBadge}
        <div class="center-hud hud-glass">{hudBadge}</div>
      {/if}

      {#if hovered && !meta.clickThrough && !meta.thumbnailMode}
        <div class="hover-bar hud-glass" role="toolbar" aria-label="贴图快捷操作栏">
          {#if meta.isTextCard && meta.cardText}
            <button type="button" class="micro-btn primary" aria-label="复制文字贴图内容" onclick={handleCopyTextOnly}>复制文字</button>
          {/if}
          <button type="button" class="micro-btn" aria-label="二次标注此贴图" onclick={() => meta && reAnnotatePin(meta.pinId)}>标注</button>
          <button type="button" class="micro-btn" aria-label="一键美化保存此贴图" onclick={() => handleSave(true)}>美化</button>
          <button type="button" class="micro-btn" aria-label="复制贴图到剪贴板" onclick={handleCopy}>复制</button>
          <button type="button" class="micro-btn" aria-label="保存贴图到文件" onclick={() => handleSave(false)}>保存</button>
          <button type="button" class="micro-btn" aria-label="离线 OCR 识别此贴图" onclick={handleOcr}>OCR</button>
          <button type="button" class="micro-btn" aria-label="离线扫描贴图二维码" onclick={handleQrScan}>扫码</button>
          <button type="button" class="micro-btn" aria-label="顺时针旋转 90 度" onclick={handleRotate90}>↻</button>
          <button type="button" class="micro-btn" aria-label="水平镜像翻转" onclick={handleFlipH}>⇄</button>
          <button type="button" class="micro-btn" aria-label="垂直翻转" onclick={handleFlipV}>⇅</button>
          <button type="button" class="micro-btn" aria-label="切换缩略图模式" onclick={handleToggleThumbnail}>缩略</button>
          <button type="button" class="micro-btn" class:primary={Boolean(meta.locked)} aria-label="锁定或解锁贴图位置与缩放" onclick={handleToggleLock}>{meta.locked ? '解锁' : '锁定'}</button>
          <button type="button" class="micro-btn" aria-label="切换灰阶显示" onclick={handleGrayscale}>灰</button>
          <button type="button" class="micro-btn" aria-label="开启鼠标穿透" onclick={handleEnableClickThrough}>穿透</button>
          <button type="button" class="micro-btn danger" aria-label="关闭贴图窗口" onclick={() => meta && closePinWindow(meta.pinId)}>✕</button>
        </div>
      {/if}

      {#if qrResult && qrResult.items.length > 0}
        <div class="qr-overlay hud-glass">
          <div class="qr-head">
            <strong>二维码识别 ({qrResult.items.length})</strong>
            <button type="button" class="micro-btn" aria-label="关闭二维码悬浮结果" onclick={() => (qrResult = null)}>✕</button>
          </div>
          {#each qrResult.items as item}
            <div class="qr-row">
              <div class="mono qr-text">{item.displayTitle || item.rawValue}</div>
              <div class="qr-acts">
                <button
                  type="button"
                  class="micro-btn primary"
                  aria-label="复制二维码文本"
                  onclick={() => copyTextToClipboard(item.rawValue).then(() => flashHud('已复制'))}
                >
                  复制
                </button>
                {#if item.safeHttpUrl}
                  <button
                    type="button"
                    class="micro-btn"
                    aria-label="打开二维码安全链接"
                    onclick={() => openExternalUrl(item.safeHttpUrl)}
                  >
                    打开 ↗
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      {#if menuOpen}
        <div class="ctx-menu hud-glass" style:left="{menuPos.x}px" style:top="{menuPos.y}px" role="menu">
          {#if meta.isTextCard && meta.cardText}
            <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleCopyTextOnly(); }}>复制文字内容</button>
          {/if}
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleCopy(); }}>复制图片 (Ctrl+C)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleSave(false); }}>保存文件 (Ctrl+S)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleSave(true); }}>一键美化保存</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; if (meta) void reAnnotatePin(meta.pinId); }}>重新进入标注画布</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleOcr(); }}>离线 OCR 识字</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleQrScan(); }}>离线扫码</button>
          <hr />
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleRotate90(); }}>旋转 90° (R)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleFlipH(); }}>水平镜像 (H)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleFlipV(); }}>垂直翻转 (V)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleToggleThumbnail(); }}>{meta.thumbnailMode ? '还原原始尺寸 (M)' : '缩略图模式 (M)'}</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleToggleLock(); }}>{meta.locked ? '解除位置/缩放锁定 (L)' : '锁定位置与缩放 (L)'}</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleGrayscale(); }}>灰阶对比 (G)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleResetScale(); }}>恢复 100% (0)</button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; void handleToggleCollapse(); }}>折叠为标题条 (Space)</button>
          <button type="button" role="menuitem" onclick={handleEnableClickThrough}>开启鼠标穿透 (Ctrl+Shift+T 恢复)</button>
          <hr />
          <button type="button" class="danger-item" role="menuitem" onclick={() => meta && closePinWindow(meta.pinId)}>关闭贴图 (Esc)</button>
        </div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  /* Border drawn as a non-layout inset overlay so pinned images keep exact 1:1 physical pixels without border-box squeeze blur */
  .pin-shell {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: 5px;
    border: none;
    overflow: hidden;
    background: transparent;
  }

  .pin-shell::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.25);
    z-index: 20;
  }

  .pin-shell.hovered::after {
    box-shadow: inset 0 0 0 2px #0850e0;
  }

  .pin-shell.locked::after {
    box-shadow: inset 0 0 0 2px rgba(14, 165, 233, 0.78);
  }

  .pin-shell.click-through::after {
    border: 1.5px dashed rgba(245, 158, 11, 0.78);
    box-shadow: none;
  }

  .pin-shell.thumbnail-mode {
    border-radius: 10px;
  }

  .img-stage {
    width: 100%;
    height: 100%;
    cursor: grab;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .img-stage.locked {
    cursor: default;
  }

  .pin-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    user-select: none;
  }

  .pin-img.thumb-cover {
    object-fit: cover;
  }

  .lock-badge {
    position: absolute;
    bottom: 6px;
    left: 6px;
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(15, 23, 42, 0.84);
    color: #38bdf8;
    pointer-events: none;
    z-index: 22;
  }

  .thumb-restore-badge {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 700;
    background: rgba(15, 23, 42, 0.86);
    color: #f8fafc;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    z-index: 25;
  }

  .thumb-restore-badge:hover {
    background: #0850e0;
  }

  .text-pin-card {
    width: 100%;
    height: 100%;
    padding: 14px 16px;
    background: var(--bg-card);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
  }

  .text-pin-head {
    font-size: 11px;
    font-weight: 700;
    color: var(--brand-text);
    flex-shrink: 0;
  }

  .text-pin-body {
    margin: 0;
    flex: 1;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--font-sans);
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text-primary);
    cursor: text;
  }

  .collapsed-bar {
    width: 100%;
    height: 100%;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    font-weight: 600;
    cursor: grab;
  }

  .collapsed-btns {
    display: flex;
    gap: 5px;
  }

  .hover-bar {
    position: absolute;
    top: 6px;
    right: 6px;
    padding: 4px 5px;
    border-radius: 8px;
    display: flex;
    gap: 3px;
    flex-wrap: wrap;
    max-width: calc(100% - 12px);
  }

  .micro-btn {
    height: 22px;
    padding: 0 6px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    color: #f8fafc;
    background: rgba(255, 255, 255, 0.14);
  }

  .micro-btn:hover {
    background: rgba(255, 255, 255, 0.26);
  }

  .micro-btn.primary {
    background: #0850e0;
  }

  .micro-btn.danger {
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.22);
  }

  .ct-badge {
    position: absolute;
    top: 6px;
    right: 6px;
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(120, 53, 15, 0.85);
    color: #fef3c7;
    pointer-events: none;
  }

  .center-hud {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    padding: 5px 11px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 700;
    pointer-events: none;
  }

  .qr-overlay {
    position: absolute;
    bottom: 8px;
    left: 8px;
    right: 8px;
    padding: 8px 10px;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 11.5px;
  }

  .qr-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .qr-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .qr-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qr-acts {
    display: flex;
    gap: 4px;
  }

  .ctx-menu {
    position: fixed;
    z-index: 60;
    width: 168px;
    max-height: calc(100% - 8px);
    overflow-y: auto;
    padding: 5px;
    border-radius: 9px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .ctx-menu button {
    text-align: left;
    padding: 5px 8px;
    border-radius: 6px;
    font-size: 11.5px;
    color: #f1f5f9;
  }

  .ctx-menu button:hover {
    background: rgba(255, 255, 255, 0.16);
  }

  .ctx-menu .danger-item {
    color: #fca5a5;
  }

  .ctx-menu hr {
    border: none;
    border-top: 1px solid rgba(255, 255, 255, 0.12);
    margin: 3px 0;
  }
</style>
