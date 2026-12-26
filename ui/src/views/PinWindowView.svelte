<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    addItemToSplitDock,
    closePinWindow,
    copyPinImage,
    copyTextToClipboard,
    frameUrl,
    getAppSettings,
    getPinMeta,
    isTauriRuntime,
    mediaUrl,
    nudgePinPosition,
    ocrPinImage,
    openExternalUrl,
    openSplitCompare,
    reAnnotatePin,
    resolveSaveTargetPath,
    savePinImage,
    scanQrOnPin,
    setPinClickThrough,
    showPinContextMenu,
    startWindowDragFromEvent,
    subscribeEvent,
    updatePinTransform,
  } from '../lib/api';
  import {
    checkAndDockPinToEdge,
    decodePinAnimatedFrame,
    getPinDynamicMedia,
    getPinEdgeDockState,
    setPinEdgePeekExpanded,
    undockPinFromEdge,
    type PinDynamicMediaState,
    type PinEdgeDockState,
  } from '../lib/apiCaptureStudioV17';
  import {
    computePinChromeMode,
    computePinMediaGeometry,
    normalizeQuarterRotation,
    rotationDirectionLabel,
    stepQuarterRotation,
    type QuarterRotationDeg,
  } from '../lib/pinLayout';
  import { previewFilenameTemplate, type PinWindowMeta, type QrScanResultData } from '../lib/types';

  interface Props {
    pinId: string;
  }

  interface PinContextActionPayload {
    pinId: string;
    action: string;
  }

  let { pinId }: Props = $props();

  let meta = $state<PinWindowMeta | null>(null);
  let hovered = $state(false);
  let hudBadge = $state('');
  let qrResult = $state<QrScanResultData | null>(null);
  let viewportW = $state(typeof window !== 'undefined' ? window.innerWidth : 480);
  let viewportH = $state(typeof window !== 'undefined' ? window.innerHeight : 320);
  let shellEl = $state<HTMLDivElement | null>(null);
  let badgeTimer: ReturnType<typeof setTimeout> | null = null;

  // Item 8: Dynamic Animated GIF/APNG/WebP & Video Clip Pinning + Screen-Edge Magnetic Peek Docking
  let dynamicMedia = $state<PinDynamicMediaState | null>(null);
  let edgeDock = $state<PinEdgeDockState | null>(null);
  let dynVideoEl = $state<HTMLVideoElement | null>(null);
  let mediaPlaying = $state(true);
  let mediaLoop = $state(true);
  let mediaMuted = $state(true);
  let mediaRate = $state<0.5 | 1 | 2>(1);
  let animStepFrameId = $state<string | null>(null);
  let animStepIndex = $state(0);
  let moveCheckTimer: ReturnType<typeof setTimeout> | null = null;
  let peekLeaveTimer: ReturnType<typeof setTimeout> | null = null;

  const isEdgeDocked = $derived(Boolean(edgeDock && edgeDock.edge !== 'none'));
  const isEdgePeekCollapsed = $derived(
    Boolean(edgeDock && edgeDock.edge !== 'none' && edgeDock.peekCollapsed)
  );
  const dynamicMediaSrc = $derived.by(() => {
    if (!dynamicMedia) return '';
    if (!dynamicMedia.isVideo && dynamicMedia.inlineDataUrl) {
      return dynamicMedia.inlineDataUrl;
    }
    return dynamicMedia.mediaId ? mediaUrl(dynamicMedia.mediaId) : '';
  });

  const chromeMode = $derived(computePinChromeMode(viewportW, viewportH));
  const mediaGeom = $derived(
    computePinMediaGeometry(
      meta?.rotationDeg ?? 0,
      Boolean(meta?.flipHorizontal),
      Boolean(meta?.flipVertical)
    )
  );
  const compactBadge = $derived(viewportW < 180 || viewportH < 80);

  function syncViewportSize(): void {
    if (shellEl) {
      const rect = shellEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        viewportW = Math.round(rect.width);
        viewportH = Math.round(rect.height);
        return;
      }
    }
    if (typeof window !== 'undefined') {
      viewportW = window.innerWidth;
      viewportH = window.innerHeight;
    }
  }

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
    syncViewportSize();
  }

  async function handleContextAction(action: string): Promise<void> {
    if (!meta) return;
    switch (action) {
      case 'copy_text':
        await handleCopyTextOnly();
        break;
      case 'copy':
        await handleCopy();
        break;
      case 'save':
        await handleSave(false);
        break;
      case 'save_beautify':
        await handleSave(true);
        break;
      case 're_annotate':
        await reAnnotatePin(meta.pinId);
        break;
      case 'ocr':
        await handleOcr();
        break;
      case 'qr':
        await handleQrScan();
        break;
      case 'move_to_split_dock':
        await addItemToSplitDock({ sourceKind: 'pin', sourceId: meta.pinId });
        break;
      case 'compare_pin':
        await openSplitCompare({
          leftSourceKind: 'pin',
          leftSourceId: meta.pinId,
          mode: 'curtain',
        });
        break;
      case 'rotate_cw':
        await handleRotateBy(90);
        break;
      case 'rotate_ccw':
        await handleRotateBy(-90);
        break;
      case 'rotate_180':
        await handleRotateBy(180);
        break;
      case 'set_rot_0':
        await handleSetRotation(0);
        break;
      case 'set_rot_90':
        await handleSetRotation(90);
        break;
      case 'set_rot_180':
        await handleSetRotation(180);
        break;
      case 'set_rot_270':
        await handleSetRotation(270);
        break;
      case 'flip_h':
        await handleFlipH();
        break;
      case 'flip_v':
        await handleFlipV();
        break;
      case 'zoom_in':
        await adjustZoomBy(0.1);
        break;
      case 'zoom_out':
        await adjustZoomBy(-0.1);
        break;
      case 'opacity_100':
        await setExactOpacity(1.0);
        break;
      case 'opacity_80':
        await setExactOpacity(0.8);
        break;
      case 'opacity_60':
        await setExactOpacity(0.6);
        break;
      case 'opacity_40':
        await setExactOpacity(0.4);
        break;
      case 'toggle_thumbnail':
        await handleToggleThumbnail();
        break;
      case 'toggle_lock':
        await handleToggleLock();
        break;
      case 'toggle_grayscale':
        await handleGrayscale();
        break;
      case 'toggle_collapse':
        await handleToggleCollapse();
        break;
      case 'enable_click_through':
        await handleEnableClickThrough();
        break;
      case 'reset':
        await handleResetScale();
        break;
      case 'close':
        await closePinWindow(meta.pinId);
        break;
    }
  }

  $effect(() => {
    const el = shellEl;
    if (!el || typeof ResizeObserver === 'undefined') return;
    syncViewportSize();
    const ro = new ResizeObserver(() => syncViewportSize());
    ro.observe(el);
    return () => ro.disconnect();
  });

  onMount(() => {
    let disposed = false;
    let un1: (() => void) | null = null;
    let un2: (() => void) | null = null;
    let un3: (() => void) | null = null;
    let un4: (() => void) | null = null;
    let un5: (() => void) | null = null;
    let unMoved: (() => void) | null = null;

    syncViewportSize();
    const onResize = () => syncViewportSize();
    window.addEventListener('resize', onResize);

    void (async () => {
      try {
        await refreshMeta();
      } catch {
        // Keep subscribing so pin-updated / pins-updated can still recover metadata
      }
      if (disposed) return;

      void getPinDynamicMedia(pinId)
        .then((dyn) => {
          if (!disposed) dynamicMedia = dyn;
        })
        .catch(() => {});
      void getPinEdgeDockState(pinId)
        .then((dock) => {
          if (!disposed) edgeDock = dock;
        })
        .catch(() => {});

      const fn1 = await subscribeEvent<PinWindowMeta>('pin-updated', (updated) => {
        if (!disposed && updated && updated.pinId === pinId) {
          meta = updated;
          requestAnimationFrame(syncViewportSize);
        }
      });
      if (disposed) {
        fn1();
        return;
      }
      un1 = fn1;

      const fn2 = await subscribeEvent('pins-updated', () => {
        // Targeted updates already arrive via `pin-updated`; avoid N-way getPinMeta storms
        // across every open pin window when another pin is created or closed.
        if (!disposed && !meta) {
          void refreshMeta().catch(() => {});
        }
      });
      if (disposed) {
        fn2();
        return;
      }
      un2 = fn2;

      const fn3 = await subscribeEvent<PinContextActionPayload>('pin-context-action', (evt) => {
        if (!disposed && evt && evt.pinId === pinId) {
          void handleContextAction(evt.action);
        }
      });
      if (disposed) {
        fn3();
        return;
      }
      un3 = fn3;

      const fn4 = await subscribeEvent<PinDynamicMediaState>(
        'pin-dynamic-media-updated',
        (dyn) => {
          if (!disposed && dyn && dyn.pinId === pinId) {
            dynamicMedia = dyn;
          }
        }
      );
      if (disposed) {
        fn4();
        return;
      }
      un4 = fn4;

      const fn5 = await subscribeEvent<PinEdgeDockState>('pin-edge-dock-updated', (dock) => {
        if (!disposed && dock && dock.pinId === pinId) {
          edgeDock = dock;
          requestAnimationFrame(syncViewportSize);
        }
      });
      if (disposed) {
        fn5();
        return;
      }
      un5 = fn5;

      if (isTauriRuntime()) {
        try {
          const stopMoved = await getCurrentWindow().onMoved(() => {
            if (disposed || !meta || meta.locked || meta.collapsed || meta.thumbnailMode) return;
            if (edgeDock && (edgeDock.edge !== 'none' || edgeDock.locked)) return;
            if (moveCheckTimer) clearTimeout(moveCheckTimer);
            moveCheckTimer = setTimeout(() => {
              moveCheckTimer = null;
              if (disposed || !meta || meta.locked) return;
              if (edgeDock && (edgeDock.edge !== 'none' || edgeDock.locked)) return;
              const label = dynamicMedia?.fileName || (meta.isTextCard ? '文字便签' : '置顶贴图');
              void checkAndDockPinToEdge(pinId, 12, '#38bdf8', label)
                .then((dock) => {
                  if (!disposed && dock.edge !== 'none') {
                    edgeDock = dock;
                  }
                })
                .catch(() => {});
            }, 220);
          });
          if (disposed) stopMoved();
          else unMoved = stopMoved;
        } catch {
          // Ignore window move hook errors in non-desktop previews
        }
      }
    })();

    return () => {
      disposed = true;
      window.removeEventListener('resize', onResize);
      if (un1) un1();
      if (un2) un2();
      if (un3) un3();
      if (un4) un4();
      if (un5) un5();
      if (unMoved) unMoved();
      if (badgeTimer) clearTimeout(badgeTimer);
      if (moveCheckTimer) clearTimeout(moveCheckTimer);
      if (peekLeaveTimer) clearTimeout(peekLeaveTimer);
    };
  });

  function openNativeMenu(e?: MouseEvent): void {
    if (e) {
      e.preventDefault();
      e.stopPropagation();
    }
    if (!meta) return;
    void showPinContextMenu(meta.pinId).catch((err) => {
      flashHud(`菜单打开失败：${String(err)}`);
    });
  }

  let wheelBusy = false;
  let pendingWheelPatch: { scale?: number; opacity?: number } | null = null;

  async function flushWheelPatch(): Promise<void> {
    if (wheelBusy || !meta) return;
    wheelBusy = true;
    try {
      while (pendingWheelPatch && meta) {
        const nextPatch = pendingWheelPatch;
        pendingWheelPatch = null;
        const updated = await updatePinTransform({ pinId: meta.pinId, ...nextPatch });
        meta = updated;
      }
    } catch {
      // Ignore transient wheel transform errors
    } finally {
      wheelBusy = false;
    }
  }

  function handleWheel(e: WheelEvent): void {
    if (!meta || meta.collapsed) return;
    const target = e.target as HTMLElement | null;
    if (!(e.ctrlKey || e.metaKey) && target) {
      const scrollable = target.closest('.text-pin-body, .qr-overlay') as HTMLElement | null;
      if (scrollable && scrollable.scrollHeight > scrollable.clientHeight + 2) {
        return;
      }
    }
    e.preventDefault();
    const step = e.deltaY < 0 ? 1 : -1;
    if (e.ctrlKey || e.metaKey) {
      const baseOpacity = pendingWheelPatch?.opacity ?? meta.opacity;
      const nextOpacity = Math.max(
        0.2,
        Math.min(1.0, Number((baseOpacity + step * 0.08).toFixed(2)))
      );
      pendingWheelPatch = { ...(pendingWheelPatch ?? {}), opacity: nextOpacity };
      flashHud(`透明度 ${Math.round(nextOpacity * 100)}%`);
      void flushWheelPatch();
    } else if (!meta.thumbnailMode) {
      if (meta.locked) {
        flashHud('贴图已锁定 (L 解锁)');
        return;
      }
      const baseScale = pendingWheelPatch?.scale ?? meta.scale;
      const nextScale = Math.max(
        0.3,
        Math.min(3.0, Number((baseScale + step * 0.1).toFixed(2)))
      );
      pendingWheelPatch = { ...(pendingWheelPatch ?? {}), scale: nextScale };
      flashHud(`${Math.round(nextScale * 100)}%`);
      void flushWheelPatch();
    }
  }

  async function handleRotateBy(deltaDeg: number): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (L 解锁)');
      return;
    }
    const nextDeg = stepQuarterRotation(meta.rotationDeg, deltaDeg);
    meta = await updatePinTransform({ pinId: meta.pinId, rotationDeg: nextDeg });
    flashHud(`旋转 ${rotationDirectionLabel(nextDeg)}`);
  }

  async function handleSetRotation(targetDeg: QuarterRotationDeg): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (L 解锁)');
      return;
    }
    const nextDeg = normalizeQuarterRotation(targetDeg);
    meta = await updatePinTransform({ pinId: meta.pinId, rotationDeg: nextDeg });
    flashHud(`方向 ${rotationDirectionLabel(nextDeg)}`);
  }

  async function handleFlipH(): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (L 解锁)');
      return;
    }
    meta = await updatePinTransform({ pinId: meta.pinId, flipHorizontal: !meta.flipHorizontal });
    flashHud(meta.flipHorizontal ? '已水平镜像' : '已取消水平镜像');
  }

  async function handleFlipV(): Promise<void> {
    if (!meta) return;
    if (meta.locked) {
      flashHud('贴图已锁定 (L 解锁)');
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
    flashHud(meta.locked ? '已锁定 (L 解锁)' : '已解除锁定');
  }

  async function adjustOpacityBy(delta: number): Promise<void> {
    if (!meta) return;
    const nextOpacity = Math.max(0.2, Math.min(1.0, Number((meta.opacity + delta).toFixed(2))));
    meta = await updatePinTransform({ pinId: meta.pinId, opacity: nextOpacity });
    flashHud(`透明度 ${Math.round(nextOpacity * 100)}%`);
  }

  async function setExactOpacity(opacity: number): Promise<void> {
    if (!meta) return;
    const clamped = Math.max(0.2, Math.min(1.0, opacity));
    meta = await updatePinTransform({ pinId: meta.pinId, opacity: clamped });
    flashHud(`透明度 ${Math.round(clamped * 100)}%`);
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
      const baseName = previewFilenameTemplate(
        st.filenameTemplate,
        withBeautify ? 'beautify' : 'pin'
      );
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
      await ocrPinImage(meta.pinId);
    } catch (err) {
      flashHud(String(err));
    }
  }

  async function handleQrScan(): Promise<void> {
    if (!meta) return;
    try {
      const res = await scanQrOnPin(meta.pinId);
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
    if (meta.locked) {
      flashHud('贴图已锁定 (L 解锁)');
      return;
    }
    const nextScale = Math.max(0.3, Math.min(3.0, Number((meta.scale + delta).toFixed(2))));
    meta = await updatePinTransform({ pinId: meta.pinId, scale: nextScale });
    flashHud(`${Math.round(nextScale * 100)}%`);
  }

  async function handleToggleDynamicPlay(): Promise<void> {
    if (!dynamicMedia) return;
    if (dynamicMedia.isVideo && dynVideoEl) {
      if (dynVideoEl.paused || dynVideoEl.ended) {
        dynVideoEl.playbackRate = mediaRate;
        await dynVideoEl.play().catch(() => {});
        mediaPlaying = true;
      } else {
        dynVideoEl.pause();
        mediaPlaying = false;
      }
      return;
    }
    if (mediaPlaying) {
      mediaPlaying = false;
      try {
        const fr = await decodePinAnimatedFrame(dynamicMedia.pinId, animStepIndex);
        animStepFrameId = fr.frameId;
        animStepIndex = fr.frameIndex;
        flashHud(`已暂停 · 第 ${fr.frameIndex + 1}/${fr.frameCount} 帧`);
      } catch (err) {
        flashHud(String(err));
      }
    } else {
      mediaPlaying = true;
      animStepFrameId = null;
      flashHud('继续循环播放');
    }
  }

  async function handleStepDynamicFrame(delta: number): Promise<void> {
    if (!dynamicMedia) return;
    if (dynamicMedia.isVideo && dynVideoEl) {
      dynVideoEl.pause();
      mediaPlaying = false;
      const dur = Number.isFinite(dynVideoEl.duration) ? dynVideoEl.duration : 0;
      const nextTime = Math.max(0, Math.min(dur || 9999, dynVideoEl.currentTime + delta / 30));
      dynVideoEl.currentTime = nextTime;
      flashHud(`逐帧 ${nextTime.toFixed(2)}s`);
      return;
    }
    mediaPlaying = false;
    const total = Math.max(1, dynamicMedia.frameCount || 1);
    const nextIdx = (animStepIndex + delta + total) % total;
    try {
      const fr = await decodePinAnimatedFrame(dynamicMedia.pinId, nextIdx);
      animStepFrameId = fr.frameId;
      animStepIndex = fr.frameIndex;
      flashHud(`第 ${fr.frameIndex + 1}/${fr.frameCount} 帧`);
    } catch (err) {
      flashHud(String(err));
    }
  }

  function handleCycleDynamicRate(): void {
    const nextRate: 0.5 | 1 | 2 = mediaRate === 1 ? 2 : mediaRate === 2 ? 0.5 : 1;
    mediaRate = nextRate;
    if (dynVideoEl) {
      dynVideoEl.playbackRate = nextRate;
    }
    flashHud(`倍速 ${nextRate}×`);
  }

  function handleToggleDynamicLoop(): void {
    mediaLoop = !mediaLoop;
    if (dynVideoEl) {
      dynVideoEl.loop = mediaLoop;
    }
    flashHud(mediaLoop ? '循环播放开' : '单次播放');
  }

  function handleToggleDynamicMute(): void {
    mediaMuted = !mediaMuted;
    if (dynVideoEl) {
      dynVideoEl.muted = mediaMuted;
    }
    flashHud(mediaMuted ? '已静音' : '已开启声音');
  }

  function handleShellMouseEnter(): void {
    hovered = true;
    syncViewportSize();
    if (peekLeaveTimer) {
      clearTimeout(peekLeaveTimer);
      peekLeaveTimer = null;
    }
    if (isEdgePeekCollapsed && meta) {
      void setPinEdgePeekExpanded(meta.pinId, true)
        .then((dock) => {
          edgeDock = dock;
        })
        .catch(() => {});
    }
  }

  function handleShellMouseLeave(): void {
    hovered = false;
    if (isEdgeDocked && edgeDock && !edgeDock.peekCollapsed && !edgeDock.locked && meta) {
      if (peekLeaveTimer) clearTimeout(peekLeaveTimer);
      peekLeaveTimer = setTimeout(() => {
        peekLeaveTimer = null;
        if (!hovered && meta && edgeDock && edgeDock.edge !== 'none' && !edgeDock.locked) {
          void setPinEdgePeekExpanded(meta.pinId, false)
            .then((dock) => {
              edgeDock = dock;
            })
            .catch(() => {});
        }
      }, 280);
    }
  }

  async function handleUndockFromEdge(lockOff: boolean): Promise<void> {
    if (!meta) return;
    if (peekLeaveTimer) {
      clearTimeout(peekLeaveTimer);
      peekLeaveTimer = null;
    }
    try {
      edgeDock = await undockPinFromEdge(meta.pinId, lockOff);
      flashHud(lockOff ? '已取消贴边并锁定自由浮窗' : '已取消边缘贴边');
    } catch (err) {
      flashHud(String(err));
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (!meta) return;
    const lower = e.key.toLowerCase();
    if (e.key === 'Escape') {
      if (qrResult) {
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
      const target = e.target as HTMLElement | null;
      if (target && target.closest('button, a, input, textarea, select')) {
        return;
      }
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
    } else if (
      e.altKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      ['ArrowUp', 'ArrowRight', 'ArrowDown', 'ArrowLeft'].includes(e.key)
    ) {
      e.preventDefault();
      const targetDeg: QuarterRotationDeg =
        e.key === 'ArrowUp'
          ? 0
          : e.key === 'ArrowRight'
            ? 90
            : e.key === 'ArrowDown'
              ? 180
              : 270;
      void handleSetRotation(targetDeg);
    } else if (
      ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key) &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey
    ) {
      e.preventDefault();
      if (meta.locked) {
        flashHud('贴图已锁定 (L 解锁)');
        return;
      }
      const step = e.shiftKey ? 10 : 1;
      const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
      const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
      void nudgePinPosition(meta.pinId, dx, dy)
        .then((next) => {
          meta = next;
        })
        .catch(() => {});
    } else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
      if (lower === 'r') {
        void handleRotateBy(e.shiftKey ? -90 : 90);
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
      } else if (lower === 'd') {
        void addItemToSplitDock({ sourceKind: 'pin', sourceId: meta.pinId });
      } else if (lower === 'c') {
        void openSplitCompare({
          leftSourceKind: 'pin',
          leftSourceId: meta.pinId,
          mode: 'curtain',
        });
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
    bind:this={shellEl}
    class="pin-shell"
    class:hovered
    class:click-through={meta.clickThrough}
    class:thumbnail-mode={Boolean(meta.thumbnailMode)}
    class:locked={Boolean(meta.locked)}
    class:edge-peek-mode={isEdgePeekCollapsed}
    role="region"
    aria-label="桌面置顶贴图窗口"
    onmouseenter={handleShellMouseEnter}
    onmouseleave={handleShellMouseLeave}
    onfocusin={() => {
      hovered = true;
      syncViewportSize();
    }}
    onfocusout={(e) => {
      const next = e.relatedTarget as Node | null;
      if (!next || !shellEl?.contains(next)) {
        hovered = false;
      }
    }}
    onwheel={handleWheel}
    oncontextmenu={openNativeMenu}
  >
    {#if isEdgePeekCollapsed && edgeDock}
      <button
        type="button"
        class="edge-peek-strip"
        data-edge={edgeDock.edge}
        aria-label={`展开贴边收纳的贴图（${edgeDock.label || '置顶贴图'}）`}
        title={`悬停或点击展开：${edgeDock.label || '置顶贴图'}`}
        onclick={() => meta && void setPinEdgePeekExpanded(meta.pinId, true).then((d) => (edgeDock = d))}
      >
        <span
          class="peek-glow-bar"
          style={`background: ${edgeDock.accentColor || '#38bdf8'}; box-shadow: 0 0 10px ${edgeDock.accentColor || '#38bdf8'};`}
        ></span>
      </button>
    {:else if meta.collapsed}
      <!-- Compact Collapsed Title Chip -->
      <div
        class="collapsed-bar hud-glass"
        role="presentation"
        onmousedown={startWindowDragFromEvent}
        oncontextmenu={openNativeMenu}
      >
        <span>📌 贴图 · {Math.round(meta.scale * 100)}%</span>
        <div class="collapsed-btns">
          <button
            type="button"
            class="micro-btn primary"
            aria-label="展开折叠的贴图窗口"
            onmousedown={(e) => e.stopPropagation()}
            onclick={handleToggleCollapse}
          >
            展开
          </button>
          <button
            type="button"
            class="micro-btn danger"
            aria-label="关闭折叠的贴图窗口"
            onmousedown={(e) => e.stopPropagation()}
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
          if (e.button !== 0) return;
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
            style:width={mediaGeom.widthCss}
            style:height={mediaGeom.heightCss}
            style:opacity={meta.opacity}
            style:transform={mediaGeom.transformCss}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
          >
            <div class="text-pin-head">📝 剪贴板文字贴图</div>
            <pre
              class="text-pin-body selectable"
              ondblclick={(e) => e.stopPropagation()}
            >{meta.cardText}</pre>
          </div>
        {:else if dynamicMedia && dynamicMedia.isVideo}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            bind:this={dynVideoEl}
            src={dynamicMediaSrc}
            class="pin-img"
            autoplay
            playsinline
            loop={mediaLoop}
            muted={mediaMuted}
            style:width={mediaGeom.widthCss}
            style:height={mediaGeom.heightCss}
            style:opacity={meta.opacity}
            style:transform={mediaGeom.transformCss}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
            onloadedmetadata={() => {
              if (dynVideoEl) {
                dynVideoEl.playbackRate = mediaRate;
              }
            }}
            onplay={() => (mediaPlaying = true)}
            onpause={() => (mediaPlaying = false)}
          ></video>
        {:else if dynamicMedia}
          <img
            src={animStepFrameId ? frameUrl(animStepFrameId) : dynamicMediaSrc || frameUrl(meta.frameId)}
            alt="桌面置顶动态贴图内容"
            class="pin-img"
            class:thumb-cover={Boolean(meta.thumbnailMode)}
            draggable="false"
            style:width={mediaGeom.widthCss}
            style:height={mediaGeom.heightCss}
            style:opacity={meta.opacity}
            style:transform={mediaGeom.transformCss}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
          />
        {:else}
          <img
            src={frameUrl(meta.frameId)}
            alt="桌面置顶贴图内容"
            class="pin-img"
            class:thumb-cover={Boolean(meta.thumbnailMode)}
            draggable="false"
            style:width={mediaGeom.widthCss}
            style:height={mediaGeom.heightCss}
            style:opacity={meta.opacity}
            style:transform={mediaGeom.transformCss}
            style:filter={meta.grayscale ? 'grayscale(1)' : 'none'}
          />
        {/if}
      </div>

      {#if meta.locked && !meta.clickThrough}
        <div class="lock-badge" title="已锁定位置与缩放 (按 L 解锁)">
          {compactBadge ? '🔒' : '🔒 已锁定 (L)'}
        </div>
      {/if}

      {#if meta.thumbnailMode && !meta.clickThrough}
        <button
          type="button"
          class="thumb-restore-badge"
          title="点击还原完整贴图 (M)"
          aria-label="从缩略图还原贴图原始尺寸"
          onmousedown={(e) => e.stopPropagation()}
          onclick={handleToggleThumbnail}
        >
          ⤢
        </button>
      {/if}

      {#if meta.clickThrough}
        <div class="ct-badge">
          {viewportW < 200 ? '穿透中' : '穿透中 · Ctrl+Shift+T 恢复'}
        </div>
      {/if}

      {#if hudBadge}
        <div class="center-hud hud-glass" class:compact={compactBadge}>{hudBadge}</div>
      {/if}

      <!-- Responsive Single-Row Hover Toolbar (Never Wraps or Clips on Small Pins; Full Actions in OS Native Menu) -->
      {#if !meta.clickThrough && !meta.thumbnailMode}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="hover-bar hud-glass"
          class:is-micro={chromeMode === 'micro'}
          class:is-compact={chromeMode === 'compact'}
          role="toolbar"
          tabindex="-1"
          aria-label="贴图快捷操作栏"
          onmousedown={(e) => e.stopPropagation()}
        >
          {#if chromeMode === 'full'}
            {#if meta.isTextCard && meta.cardText}
              <button
                type="button"
                class="micro-btn primary"
                title="复制文字内容"
                aria-label="复制文字贴图内容"
                onclick={handleCopyTextOnly}
              >
                文字
              </button>
            {/if}
            <button
              type="button"
              class="micro-btn"
              title="重新进入标注画布 (E)"
              aria-label="二次标注此贴图"
              onclick={() => meta && reAnnotatePin(meta.pinId)}
            >
              标注
            </button>
            <button
              type="button"
              class="micro-btn"
              title="复制贴图 (Ctrl+C)"
              aria-label="复制贴图到剪贴板"
              onclick={handleCopy}
            >
              复制
            </button>
            <button
              type="button"
              class="micro-btn"
              title="保存贴图文件 (Ctrl+S)"
              aria-label="保存贴图到文件"
              onclick={() => handleSave(false)}
            >
              保存
            </button>
            <button
              type="button"
              class="micro-btn"
              title="离线 OCR 识字 (O)"
              aria-label="离线 OCR 识别此贴图"
              onclick={handleOcr}
            >
              OCR
            </button>
            <button
              type="button"
              class="micro-btn icon-only"
              title="逆时针旋转 90° (Shift+R)"
              aria-label="逆时针旋转 90 度"
              onclick={() => handleRotateBy(-90)}
            >
              ↺
            </button>
            <button
              type="button"
              class="micro-btn icon-only"
              title="顺时针旋转 90° (R)"
              aria-label="顺时针旋转 90 度"
              onclick={() => handleRotateBy(90)}
            >
              ↻
            </button>
          {:else if chromeMode === 'compact'}
            <button
              type="button"
              class="micro-btn"
              title="复制贴图 (Ctrl+C)"
              aria-label="复制贴图到剪贴板"
              onclick={handleCopy}
            >
              复制
            </button>
            <button
              type="button"
              class="micro-btn icon-only"
              title="逆时针旋转 90° (Shift+R)"
              aria-label="逆时针旋转 90 度"
              onclick={() => handleRotateBy(-90)}
            >
              ↺
            </button>
            <button
              type="button"
              class="micro-btn icon-only"
              title="顺时针旋转 90° (R)"
              aria-label="顺时针旋转 90 度"
              onclick={() => handleRotateBy(90)}
            >
              ↻
            </button>
          {/if}

          {#if isEdgeDocked}
            <button
              type="button"
              class="micro-btn primary"
              title="从屏幕边缘取消贴边并恢复自由悬浮"
              aria-label="取消边缘自动隐藏贴边"
              onclick={() => void handleUndockFromEdge(false)}
            >
              取消贴边
            </button>
            <button
              type="button"
              class="micro-btn"
              title="取消贴边并锁定不再自动贴边"
              aria-label="取消贴边并锁定不自动贴边"
              onclick={() => void handleUndockFromEdge(true)}
            >
              锁定
            </button>
          {/if}

          <button
            type="button"
            class="micro-btn icon-only"
            title="更多操作 / 四方向旋转（右键独立菜单）"
            aria-label="打开独立系统右键菜单"
            onclick={(e) => openNativeMenu(e)}
          >
            ⋯
          </button>
          <button
            type="button"
            class="micro-btn icon-only danger"
            title="关闭贴图 (Esc)"
            aria-label="关闭贴图窗口"
            onclick={() => meta && closePinWindow(meta.pinId)}
          >
            ✕
          </button>
        </div>
      {/if}

      {#if dynamicMedia && !meta.clickThrough && !meta.thumbnailMode}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="media-playbar hud-glass"
          role="toolbar"
          tabindex="-1"
          aria-label="动态贴图播放控制栏"
          onmousedown={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            class="micro-btn primary"
            aria-label={mediaPlaying ? '暂停动图或视频播放' : '继续播放动图或视频'}
            onclick={() => void handleToggleDynamicPlay()}
          >
            {mediaPlaying ? '⏸ 暂停' : '▶ 播放'}
          </button>
          <button
            type="button"
            class="micro-btn icon-only"
            title="上一帧"
            aria-label="步退到上一帧"
            onclick={() => void handleStepDynamicFrame(-1)}
          >
            ⏮
          </button>
          <button
            type="button"
            class="micro-btn icon-only"
            title="下一帧"
            aria-label="步进到下一帧"
            onclick={() => void handleStepDynamicFrame(1)}
          >
            ⏭
          </button>
          <button
            type="button"
            class="micro-btn"
            class:primary={mediaLoop}
            aria-pressed={mediaLoop}
            aria-label={mediaLoop ? '关闭循环播放' : '开启循环播放'}
            onclick={handleToggleDynamicLoop}
          >
            循环
          </button>
          {#if dynamicMedia.isVideo}
            <button
              type="button"
              class="micro-btn"
              aria-pressed={!mediaMuted}
              aria-label={mediaMuted ? '取消视频贴图静音' : '静音视频贴图'}
              onclick={handleToggleDynamicMute}
            >
              {mediaMuted ? '🔇' : '🔊'}
            </button>
            <button
              type="button"
              class="micro-btn mono"
              aria-label={`切换视频播放倍速，当前 ${mediaRate} 倍`}
              onclick={handleCycleDynamicRate}
            >
              {mediaRate}×
            </button>
          {/if}
        </div>
      {/if}

      {#if qrResult && qrResult.items.length > 0}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="qr-overlay hud-glass"
          role="dialog"
          tabindex="-1"
          aria-label="二维码识别结果"
          onmousedown={(e) => e.stopPropagation()}
        >
          <div class="qr-head">
            <strong>二维码 ({qrResult.items.length})</strong>
            <button
              type="button"
              class="micro-btn icon-only"
              aria-label="关闭二维码悬浮结果"
              onclick={() => (qrResult = null)}
            >
              ✕
            </button>
          </div>
          {#each qrResult.items as item}
            <div class="qr-row">
              <div class="mono qr-text">{item.displayTitle || item.rawValue}</div>
              <div class="qr-acts">
                <button
                  type="button"
                  class="micro-btn primary"
                  aria-label="复制二维码文本"
                  onclick={() =>
                    copyTextToClipboard(item.rawValue).then(() => flashHud('已复制'))}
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
    overflow: hidden;
  }

  .img-stage.locked {
    cursor: default;
  }

  .pin-img {
    max-width: none;
    max-height: none;
    flex-shrink: 0;
    object-fit: contain;
    transform-origin: center center;
    display: block;
    user-select: none;
  }

  .pin-img.thumb-cover {
    object-fit: cover;
  }

  .lock-badge {
    position: absolute;
    bottom: 5px;
    left: 5px;
    padding: 2px 6px;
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
    max-width: none;
    max-height: none;
    flex-shrink: 0;
    transform-origin: center center;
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
    top: 5px;
    right: 5px;
    padding: 3px 4px;
    border-radius: 7px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-wrap: nowrap;
    white-space: nowrap;
    max-width: calc(100% - 10px);
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    z-index: 30;
    opacity: 0;
    pointer-events: none;
    transition: opacity 120ms ease;
  }

  .pin-shell.hovered .hover-bar,
  .pin-shell:focus-within .hover-bar {
    opacity: 1;
    pointer-events: auto;
  }

  .hover-bar::-webkit-scrollbar {
    display: none;
  }

  .hover-bar.is-micro {
    top: 3px;
    right: 3px;
    padding: 2px 3px;
    border-radius: 6px;
    gap: 2px;
    max-width: calc(100% - 6px);
  }

  .hover-bar.is-compact {
    padding: 2px 3px;
    gap: 2px;
  }

  .micro-btn {
    height: 22px;
    padding: 0 6px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    color: #f8fafc;
    background: rgba(255, 255, 255, 0.14);
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .micro-btn.icon-only {
    min-width: 22px;
    padding: 0 5px;
  }

  .hover-bar.is-micro .micro-btn {
    height: 18px;
    min-width: 18px;
    padding: 0 4px;
    font-size: 10px;
  }

  .micro-btn:hover {
    background: rgba(255, 255, 255, 0.28);
  }

  .micro-btn.primary {
    background: #0850e0;
  }

  .micro-btn.danger {
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.24);
  }

  .micro-btn.danger:hover {
    background: rgba(239, 68, 68, 0.42);
  }

  .ct-badge {
    position: absolute;
    top: 5px;
    right: 5px;
    padding: 2px 6px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(120, 53, 15, 0.85);
    color: #fef3c7;
    pointer-events: none;
    z-index: 25;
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
    white-space: nowrap;
    max-width: calc(100% - 12px);
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    z-index: 35;
  }

  .center-hud.compact {
    padding: 3px 7px;
    font-size: 10.5px;
  }

  .qr-overlay {
    position: absolute;
    bottom: 6px;
    left: 6px;
    right: 6px;
    max-height: calc(100% - 12px);
    overflow-y: auto;
    padding: 7px 9px;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11px;
    z-index: 32;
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
    gap: 6px;
  }

  .qr-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qr-acts {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }

  .pin-shell.edge-peek-mode {
    border-radius: 4px;
  }

  .pin-shell.edge-peek-mode::after {
    display: none;
  }

  .edge-peek-strip {
    width: 100%;
    height: 100%;
    padding: 0;
    border: none;
    background: rgba(15, 23, 42, 0.92);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .peek-glow-bar {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 99px;
    background: #38bdf8;
    box-shadow: 0 0 10px #38bdf8;
    opacity: 0.92;
  }

  .media-playbar {
    position: absolute;
    bottom: 6px;
    left: 50%;
    transform: translateX(-50%);
    padding: 3px 6px;
    border-radius: 99px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 12px);
    overflow-x: auto;
    scrollbar-width: none;
    z-index: 31;
    opacity: 0;
    pointer-events: none;
    transition: opacity 120ms ease;
  }

  .pin-shell.hovered .media-playbar,
  .pin-shell:focus-within .media-playbar {
    opacity: 1;
    pointer-events: auto;
  }

  .media-playbar::-webkit-scrollbar {
    display: none;
  }
</style>
