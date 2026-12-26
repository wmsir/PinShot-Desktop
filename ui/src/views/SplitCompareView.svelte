<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from '../components/Icon.svelte';
  import {
    copyRenderedPng,
    frameUrl,
    getAppSettings,
    getSplitCompareSession,
    isTauriRuntime,
    listHistory,
    listPins,
    mediaUrl,
    pickLocalImagePath,
    pickLocalMediaFile,
    pinFrame,
    repeatLastCapture,
    resolveSaveTargetPath,
    saveRenderedPng,
    setSplitCompareSlot,
    startCapture,
    storeRenderedPngFrame,
    subscribeEvent,
    swapSplitCompareSlots,
    thumbUrl,
  } from '../lib/api';
  import {
    clampCompareZoom,
    clampCurtainPercent,
    computeCompareFitScale,
    computeRgbaPixelDiff,
    createDefaultGifPlaybackState,
    parseSplitCompareMediaSlot,
    replayGifPlaybackState,
    resolveGifDisplaySrc,
    syncCompareGifStates,
    toggleGifPlaybackState,
    type GifPlaybackControlState,
  } from '../lib/splitCompare';
  import {
    previewFilenameTemplate,
    type CaptureHistoryItem,
    type CompareViewMode,
    type PinWindowMeta,
    type SplitCompareSession,
  } from '../lib/types';

  const MODES: Array<{ id: CompareViewMode; label: string }> = [
    { id: 'curtain', label: '滑动卷帘' },
    { id: 'side_by_side', label: '同步分屏' },
    { id: 'onion', label: '叠影洋葱皮' },
    { id: 'diff', label: '像素差异高亮' },
  ];

  let session = $state<SplitCompareSession>({
    left: null,
    right: null,
    defaultMode: 'curtain',
    updatedAt: 0,
  });
  let mode = $state<CompareViewMode>('curtain');
  let curtainPercent = $state(50);
  let curtainVertical = $state(true);
  let sideHorizontal = $state(true);
  let onionOpacity = $state(0.5);
  let diffTolerance = $state(12);
  let diffRatioPercent = $state(0);
  let diffCanvasEl = $state<HTMLCanvasElement | null>(null);

  let zoom = $state(1.0);
  let panX = $state(0);
  let panY = $state(0);
  let rightOffsetX = $state(0);
  let rightOffsetY = $state(0);
  let alwaysOnTop = $state(false);
  let panning = $state(false);
  let panStartX = 0;
  let panStartY = 0;
  let panOriginX = 0;
  let panOriginY = 0;
  let draggingCurtain = $state(false);

  let stageEl = $state<HTMLDivElement | null>(null);
  let stackEl = $state<HTMLDivElement | null>(null);
  let imgAEl = $state<HTMLImageElement | null>(null);
  let imgBEl = $state<HTMLImageElement | null>(null);
  let imgALoaded = $state(false);
  let imgBLoaded = $state(false);

  // Video & Animated GIF slot interactive state (Slot A & Slot B)
  interface CompareVideoSlotInfo {
    mediaId: string;
    filePath: string;
    src: string;
  }
  let videoAEl = $state<HTMLVideoElement | null>(null);
  let videoBEl = $state<HTMLVideoElement | null>(null);
  let videoATime = $state(0);
  let videoADuration = $state(0);
  let videoAPlaying = $state(false);
  let videoAFrameUrl = $state('');
  let videoBTime = $state(0);
  let videoBDuration = $state(0);
  let videoBPlaying = $state(false);
  let videoBFrameUrl = $state('');
  let gifAState = $state<GifPlaybackControlState>(createDefaultGifPlaybackState());
  let gifBState = $state<GifPlaybackControlState>(createDefaultGifPlaybackState());
  let videoPlaybackRaf = 0;

  function parseCompareVideoSlot(
    slot: { sourceKind?: string; label?: string } | null | undefined
  ): CompareVideoSlotInfo | null {
    const parsed = parseSplitCompareMediaSlot(slot);
    if (!parsed || parsed.kind !== 'video') return null;
    return {
      mediaId: parsed.mediaId,
      filePath: parsed.filePath,
      src: parsed.mediaId ? mediaUrl(parsed.mediaId) : parsed.filePath,
    };
  }

  function parseCompareGifSlot(
    slot: { sourceKind?: string; label?: string } | null | undefined
  ): CompareVideoSlotInfo | null {
    const parsed = parseSplitCompareMediaSlot(slot);
    if (!parsed || parsed.kind !== 'gif') return null;
    return {
      mediaId: parsed.mediaId,
      filePath: parsed.filePath,
      src: parsed.mediaId ? mediaUrl(parsed.mediaId) : parsed.filePath,
    };
  }

  const videoSlotA = $derived<CompareVideoSlotInfo | null>(parseCompareVideoSlot(session.left));
  const videoSlotB = $derived<CompareVideoSlotInfo | null>(parseCompareVideoSlot(session.right));
  const gifSlotA = $derived<CompareVideoSlotInfo | null>(parseCompareGifSlot(session.left));
  const gifSlotB = $derived<CompareVideoSlotInfo | null>(parseCompareGifSlot(session.right));
  const slotAVisualSrc = $derived(
    videoSlotA && videoAFrameUrl
      ? videoAFrameUrl
      : gifSlotA && session.left
        ? resolveGifDisplaySrc(gifSlotA.src, frameUrl(session.left.frameId), gifAState)
        : session.left
          ? frameUrl(session.left.frameId)
          : ''
  );
  const slotBVisualSrc = $derived(
    videoSlotB && videoBFrameUrl
      ? videoBFrameUrl
      : gifSlotB && session.right
        ? resolveGifDisplaySrc(gifSlotB.src, frameUrl(session.right.frameId), gifBState)
        : session.right
          ? frameUrl(session.right.frameId)
          : ''
  );

  function handleSyncGifAction(action: 'toggle' | 'replay'): void {
    const synced = syncCompareGifStates(gifAState, gifBState, action);
    if (gifSlotA) gifAState = synced.left;
    if (gifSlotB) gifBState = synced.right;
  }

  function formatScrubTime(sec: number): string {
    if (!Number.isFinite(sec) || sec < 0) return '00:00.00';
    const mins = Math.floor(sec / 60);
    const rem = sec - mins * 60;
    return `${String(mins).padStart(2, '0')}:${rem.toFixed(2).padStart(5, '0')}`;
  }

  function captureVideoSlotFrame(side: 'left' | 'right'): void {
    const vid = side === 'left' ? videoAEl : videoBEl;
    if (!vid || vid.readyState < 2 || vid.videoWidth <= 0 || vid.videoHeight <= 0) return;
    const canvas = document.createElement('canvas');
    canvas.width = vid.videoWidth;
    canvas.height = vid.videoHeight;
    try {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.drawImage(vid, 0, 0, canvas.width, canvas.height);
      const dataUrl = canvas.toDataURL('image/png');
      if (side === 'left') {
        videoAFrameUrl = dataUrl;
        imgALoaded = false;
      } else {
        videoBFrameUrl = dataUrl;
        imgBLoaded = false;
      }
    } catch {
      // Ignore tainted-canvas or unready frame
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  }

  function seekVideoSlot(side: 'left' | 'right', targetSec: number): void {
    const vid = side === 'left' ? videoAEl : videoBEl;
    const dur = side === 'left' ? videoADuration : videoBDuration;
    const clamped = Math.max(0, Math.min(dur > 0 ? dur : targetSec, targetSec));
    if (side === 'left') {
      videoATime = clamped;
    } else {
      videoBTime = clamped;
    }
    if (vid) {
      vid.currentTime = clamped;
    }
  }

  function stepVideoSlotFrame(side: 'left' | 'right', deltaFrames: number): void {
    const cur = side === 'left' ? videoATime : videoBTime;
    const vid = side === 'left' ? videoAEl : videoBEl;
    if (vid && !vid.paused) {
      vid.pause();
    }
    seekVideoSlot(side, cur + deltaFrames * (1 / 30));
  }

  function toggleVideoSlotPlay(side: 'left' | 'right'): void {
    const vid = side === 'left' ? videoAEl : videoBEl;
    if (!vid) return;
    if (vid.paused) {
      void vid.play().catch(() => {});
    } else {
      vid.pause();
      captureVideoSlotFrame(side);
    }
  }

  function scheduleVideoPlaybackPump(): void {
    if (videoPlaybackRaf) return;
    const step = () => {
      videoPlaybackRaf = 0;
      let active = false;
      if (videoAPlaying && videoAEl && !videoAEl.paused) {
        videoATime = videoAEl.currentTime;
        captureVideoSlotFrame('left');
        active = true;
      }
      if (videoBPlaying && videoBEl && !videoBEl.paused) {
        videoBTime = videoBEl.currentTime;
        captureVideoSlotFrame('right');
        active = true;
      }
      if (active) {
        videoPlaybackRaf = requestAnimationFrame(step);
      }
    };
    videoPlaybackRaf = requestAnimationFrame(step);
  }

  async function handlePickLocalVideo(slot: 'left' | 'right'): Promise<void> {
    try {
      const path = await pickLocalMediaFile();
      if (!path) return;
      session = await setSplitCompareSlot({ slot, sourceKind: 'file', sourceId: path });
      pickerSlot = null;
      flashStatus(`已载入本地视频至${slot === 'left' ? '图 A' : '图 B'}，可拖动时间轴逐帧对比`);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  let pickerSlot = $state<'left' | 'right' | null>(null);
  let pendingCaptureSlot = $state<'left' | 'right' | null>(null);
  let preCaptureHistoryTopId = $state<string | null>(null);
  let stretchMatchB = $state(false);
  let userAdjustedZoom = $state(false);
  let recentPins = $state<PinWindowMeta[]>([]);
  let recentHistory = $state<CaptureHistoryItem[]>([]);
  let statusNotice = $state('');
  let exporting = $state(false);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;

  const sizeMismatch = $derived(
    Boolean(
      session.left &&
        session.right &&
        (session.left.width !== session.right.width ||
          session.left.height !== session.right.height)
    )
  );
  const baseW = $derived(
    stretchMatchB && session.left
      ? Math.max(session.left.width, 1)
      : Math.max(session.left?.width ?? 0, session.right?.width ?? 0, 1)
  );
  const baseH = $derived(
    stretchMatchB && session.left
      ? Math.max(session.left.height, 1)
      : Math.max(session.left?.height ?? 0, session.right?.height ?? 0, 1)
  );

  function flashStatus(msg: string): void {
    statusNotice = msg;
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      statusNotice = '';
    }, 2800);
  }

  function applySessionUpdate(next: SplitCompareSession): void {
    const prevLeftId = session.left?.frameId ?? null;
    const prevRightId = session.right?.frameId ?? null;
    const nextLeftId = next.left?.frameId ?? null;
    const nextRightId = next.right?.frameId ?? null;
    session = next;
    if (next.defaultMode) {
      mode = next.defaultMode;
    }
    if (nextLeftId !== prevLeftId) {
      imgALoaded = false;
      videoAFrameUrl = '';
      videoATime = 0;
      videoADuration = 0;
      videoAPlaying = false;
      gifAState = createDefaultGifPlaybackState();
    }
    if (nextRightId !== prevRightId) {
      imgBLoaded = false;
      videoBFrameUrl = '';
      videoBTime = 0;
      videoBDuration = 0;
      videoBPlaying = false;
      gifBState = createDefaultGifPlaybackState();
    }
    void tick().then(() => {
      if (next.left && imgAEl?.complete && imgAEl.naturalWidth > 0) {
        imgALoaded = true;
      }
      if (next.right && imgBEl?.complete && imgBEl.naturalWidth > 0) {
        imgBLoaded = true;
      }
    });
  }

  async function refreshSession(): Promise<void> {
    try {
      const next = await getSplitCompareSession();
      applySessionUpdate(next);
    } catch (err) {
      flashStatus(`加载对比会话失败：${String(err)}`);
    }
  }

  async function loadPickerSources(): Promise<void> {
    try {
      const [p, h] = await Promise.all([listPins(), listHistory()]);
      recentPins = p;
      recentHistory = h.slice(0, 20);
    } catch {
      // Non-fatal
    }
  }

  function fitZoomToStage(): void {
    userAdjustedZoom = false;
    if (!stageEl || baseW <= 1 || baseH <= 1) {
      zoom = 1;
      panX = 0;
      panY = 0;
      return;
    }
    const rect = stageEl.getBoundingClientRect();
    const availW = mode === 'side_by_side' && sideHorizontal ? rect.width / 2 - 20 : rect.width;
    const availH = mode === 'side_by_side' && !sideHorizontal ? rect.height / 2 - 20 : rect.height;
    zoom = computeCompareFitScale(baseW, baseH, availW, availH, 36);
    panX = 0;
    panY = 0;
  }

  let diffScratchA: HTMLCanvasElement | null = null;
  let diffScratchB: HTMLCanvasElement | null = null;
  let diffScheduleTimer: ReturnType<typeof setTimeout> | null = null;
  let diffRafId = 0;

  function releaseDiffScratchCanvases(): void {
    if (diffScratchA) {
      diffScratchA.width = 0;
      diffScratchA.height = 0;
      diffScratchA = null;
    }
    if (diffScratchB) {
      diffScratchB.width = 0;
      diffScratchB.height = 0;
      diffScratchB = null;
    }
  }

  $effect(() => {
    const activeMode = mode;
    const tol = diffTolerance;
    const ox = rightOffsetX;
    const oy = rightOffsetY;
    const stretch = stretchMatchB;
    const aOk = imgALoaded;
    const bOk = imgBLoaded;
    const canvas = diffCanvasEl;
    const imgA = imgAEl;
    const imgB = imgBEl;
    if (diffScheduleTimer) {
      clearTimeout(diffScheduleTimer);
      diffScheduleTimer = null;
    }
    if (diffRafId) {
      cancelAnimationFrame(diffRafId);
      diffRafId = 0;
    }
    if (activeMode !== 'diff') {
      releaseDiffScratchCanvases();
      return;
    }
    const aReady = aOk || Boolean(imgA?.complete && imgA.naturalWidth > 0);
    const bReady = bOk || Boolean(imgB?.complete && imgB.naturalWidth > 0);
    if (!canvas || !imgA || !imgB || !aReady || !bReady) return;

    diffScheduleTimer = setTimeout(() => {
      diffScheduleTimer = null;
      diffRafId = requestAnimationFrame(() => {
        diffRafId = 0;
        const targetW = stretch ? imgA.naturalWidth : Math.max(imgA.naturalWidth, imgB.naturalWidth, 1);
        const targetH = stretch ? imgA.naturalHeight : Math.max(imgA.naturalHeight, imgB.naturalHeight, 1);
        const w = Math.min(2048, Math.max(targetW, 1));
        const h = Math.min(2048, Math.max(targetH, 1));
        const scaleDown = Math.min(1, w / Math.max(targetW, 1), h / Math.max(targetH, 1));
        const cw = Math.max(1, Math.round(targetW * scaleDown));
        const ch = Math.max(1, Math.round(targetH * scaleDown));

        if (!diffScratchA) diffScratchA = document.createElement('canvas');
        if (!diffScratchB) diffScratchB = document.createElement('canvas');
        if (diffScratchA.width !== cw || diffScratchA.height !== ch) {
          diffScratchA.width = cw;
          diffScratchA.height = ch;
        }
        if (diffScratchB.width !== cw || diffScratchB.height !== ch) {
          diffScratchB.width = cw;
          diffScratchB.height = ch;
        }
        const ctxA = diffScratchA.getContext('2d', { willReadFrequently: true });
        const ctxB = diffScratchB.getContext('2d', { willReadFrequently: true });
        if (!ctxA || !ctxB) return;

        ctxA.clearRect(0, 0, cw, ch);
        ctxB.clearRect(0, 0, cw, ch);
        ctxA.drawImage(
          imgA,
          0,
          0,
          Math.round(imgA.naturalWidth * scaleDown),
          Math.round(imgA.naturalHeight * scaleDown)
        );
        const drawBW = stretch ? imgA.naturalWidth : imgB.naturalWidth;
        const drawBH = stretch ? imgA.naturalHeight : imgB.naturalHeight;
        ctxB.drawImage(
          imgB,
          Math.round(ox * scaleDown),
          Math.round(oy * scaleDown),
          Math.round(drawBW * scaleDown),
          Math.round(drawBH * scaleDown)
        );

        try {
          const dataA = ctxA.getImageData(0, 0, cw, ch).data;
          const dataB = ctxB.getImageData(0, 0, cw, ch).data;
          const diff = computeRgbaPixelDiff(dataA, dataB, cw, ch, tol);
          diffRatioPercent = diff.diffRatioPercent;
          if (canvas.width !== cw || canvas.height !== ch) {
            canvas.width = cw;
            canvas.height = ch;
          }
          const outCtx = canvas.getContext('2d');
          if (outCtx) {
            const imgData = outCtx.createImageData(cw, ch);
            imgData.data.set(diff.output);
            outCtx.putImageData(imgData, 0, 0);
          }
        } catch {
          diffRatioPercent = 0;
        }
      });
    }, 55);
  });

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    let resizeObs: ResizeObserver | null = null;
    let pendingFocusTimer: ReturnType<typeof setTimeout> | null = null;

    let curtainDragBox: DOMRect | null = null;
    let pointerRafId = 0;
    let pendingMoveEvent: MouseEvent | null = null;

    void (async () => {
      await refreshSession();
      if (!disposed) {
        requestAnimationFrame(() => fitZoomToStage());
      }
      const subs = await Promise.all([
        subscribeEvent<SplitCompareSession>('split-compare-updated', (next) => {
          if (!disposed && next && typeof next === 'object') {
            applySessionUpdate(next);
            requestAnimationFrame(() => fitZoomToStage());
          }
        }),
        subscribeEvent<unknown>('history-updated', () => {
          if (disposed || (!pickerSlot && !pendingCaptureSlot)) return;
          void (async () => {
            await loadPickerSources();
            if (pendingCaptureSlot) {
              const slot = pendingCaptureSlot;
              const newest = recentHistory[0];
              if (newest && newest.id !== preCaptureHistoryTopId) {
                pendingCaptureSlot = null;
                preCaptureHistoryTopId = null;
                if (pendingFocusTimer) {
                  clearTimeout(pendingFocusTimer);
                  pendingFocusTimer = null;
                }
                try {
                  const nextSess = await setSplitCompareSlot({
                    slot,
                    sourceKind: 'history',
                    sourceId: newest.id,
                  });
                  applySessionUpdate(nextSess);
                  pickerSlot = null;
                  flashStatus(`新截图已自动载入${slot === 'left' ? '图 A' : '图 B'}`);
                } catch (err) {
                  flashStatus(`自动载入新截图失败：${String(err)}`);
                }
              }
            }
          })();
        }),
        subscribeEvent<unknown>('pins-updated', () => {
          if (!disposed && pickerSlot) void loadPickerSources();
        }),
        subscribeEvent<unknown>('split-dock-updated', () => {
          if (!disposed && pickerSlot) void loadPickerSources();
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    const onWindowFocus = () => {
      if (!pendingCaptureSlot) return;
      if (pendingFocusTimer) clearTimeout(pendingFocusTimer);
      pendingFocusTimer = setTimeout(() => {
        pendingCaptureSlot = null;
        preCaptureHistoryTopId = null;
        pendingFocusTimer = null;
      }, 450);
    };

    if (typeof ResizeObserver !== 'undefined' && stageEl) {
      resizeObs = new ResizeObserver(() => {
        if (!userAdjustedZoom) {
          fitZoomToStage();
        }
      });
      resizeObs.observe(stageEl);
    }

    const flushPointerMove = () => {
      pointerRafId = 0;
      const e = pendingMoveEvent;
      pendingMoveEvent = null;
      if (!e) return;
      if (draggingCurtain && (stackEl || stageEl)) {
        if (!curtainDragBox) {
          curtainDragBox = (stackEl ?? stageEl)!.getBoundingClientRect();
        }
        if (curtainVertical) {
          curtainPercent = clampCurtainPercent(
            ((e.clientX - curtainDragBox.left) / Math.max(1, curtainDragBox.width)) * 100
          );
        } else {
          curtainPercent = clampCurtainPercent(
            ((e.clientY - curtainDragBox.top) / Math.max(1, curtainDragBox.height)) * 100
          );
        }
      } else if (panning) {
        panX = panOriginX + (e.clientX - panStartX);
        panY = panOriginY + (e.clientY - panStartY);
      }
    };

    const onWindowMove = (e: MouseEvent) => {
      if (!draggingCurtain && !panning) return;
      pendingMoveEvent = e;
      if (!pointerRafId) {
        pointerRafId = requestAnimationFrame(flushPointerMove);
      }
    };
    const onWindowUp = () => {
      draggingCurtain = false;
      panning = false;
      curtainDragBox = null;
      pendingMoveEvent = null;
      if (pointerRafId) {
        cancelAnimationFrame(pointerRafId);
        pointerRafId = 0;
      }
    };
    window.addEventListener('mousemove', onWindowMove);
    window.addEventListener('mouseup', onWindowUp);
    window.addEventListener('focus', onWindowFocus);

    return () => {
      disposed = true;
      window.removeEventListener('mousemove', onWindowMove);
      window.removeEventListener('mouseup', onWindowUp);
      window.removeEventListener('focus', onWindowFocus);
      if (pendingFocusTimer) clearTimeout(pendingFocusTimer);
      if (diffScheduleTimer) clearTimeout(diffScheduleTimer);
      if (diffRafId) cancelAnimationFrame(diffRafId);
      if (pointerRafId) cancelAnimationFrame(pointerRafId);
      if (videoPlaybackRaf) cancelAnimationFrame(videoPlaybackRaf);
      releaseDiffScratchCanvases();
      if (resizeObs) resizeObs.disconnect();
      for (const fn of unlisteners) fn();
      if (noticeTimer) clearTimeout(noticeTimer);
    };
  });

  function handleKeyDown(e: KeyboardEvent): void {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'v') {
      e.preventDefault();
      const targetSlot: 'left' | 'right' = pickerSlot ?? (!session.left ? 'left' : 'right');
      void handlePickClipboard(targetSlot);
      return;
    }
    if (e.key === 'Escape' && pickerSlot) {
      e.preventDefault();
      pickerSlot = null;
      return;
    }
    if (
      mode === 'curtain' &&
      (e.key === 'ArrowLeft' ||
        e.key === 'ArrowRight' ||
        e.key === 'ArrowUp' ||
        e.key === 'ArrowDown')
    ) {
      e.preventDefault();
      const step = e.shiftKey ? 5 : 1;
      const delta = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? step : -step;
      curtainPercent = clampCurtainPercent(curtainPercent + delta);
    } else if (e.key === '0') {
      fitZoomToStage();
    } else if (e.key === '1') {
      userAdjustedZoom = true;
      zoom = 1;
      panX = 0;
      panY = 0;
    }
  }

  function handleStageWheel(e: WheelEvent): void {
    e.preventDefault();
    userAdjustedZoom = true;
    const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    zoom = clampCompareZoom(zoom * factor);
  }

  async function handleCaptureIntoSlot(slot: 'left' | 'right'): Promise<void> {
    await loadPickerSources();
    preCaptureHistoryTopId = recentHistory[0]?.id ?? null;
    pendingCaptureSlot = slot;
    pickerSlot = null;
    flashStatus(`请框选并保存/复制新截图，将自动载入${slot === 'left' ? '图 A' : '图 B'}`);
    try {
      await startCapture('standard');
    } catch (err) {
      pendingCaptureSlot = null;
      flashStatus(`启动截图失败：${String(err)}`);
    }
  }

  async function handleRepeatCaptureIntoSlotB(): Promise<void> {
    const win = isTauriRuntime() ? getCurrentWindow() : null;
    try {
      if (win) {
        await win.hide();
        await new Promise((r) => setTimeout(r, 80));
      }
      await repeatLastCapture(true);
      session = await setSplitCompareSlot({
        slot: 'right',
        sourceKind: 'clipboard',
      });
      flashStatus('已按上次同选区重截并自动载入图 B');
    } catch (err) {
      flashStatus(`重截同选区失败：${String(err)}`);
    } finally {
      if (win) {
        try {
          await win.show();
          await win.setFocus();
        } catch {
          // ignore
        }
      }
    }
  }

  function handleStageMouseDown(e: MouseEvent): void {
    if (e.button !== 0 || draggingCurtain) return;
    panning = true;
    panStartX = e.clientX;
    panStartY = e.clientY;
    panOriginX = panX;
    panOriginY = panY;
  }

  async function handlePickClipboard(slot: 'left' | 'right'): Promise<void> {
    try {
      session = await setSplitCompareSlot({ slot, sourceKind: 'clipboard' });
      pickerSlot = null;
      flashStatus(`已从系统剪贴板载入${slot === 'left' ? '图 A' : '图 B'}`);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handlePickLocalFile(slot: 'left' | 'right'): Promise<void> {
    try {
      const path = await pickLocalImagePath();
      if (!path) return;
      session = await setSplitCompareSlot({ slot, sourceKind: 'file', sourceId: path });
      pickerSlot = null;
      flashStatus(`已载入本地图片至${slot === 'left' ? '图 A' : '图 B'}`);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handlePickExisting(
    slot: 'left' | 'right',
    sourceKind: 'pin' | 'history',
    sourceId: string
  ): Promise<void> {
    try {
      session = await setSplitCompareSlot({ slot, sourceKind, sourceId });
      pickerSlot = null;
      flashStatus(`已更新${slot === 'left' ? '图 A' : '图 B'}`);
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleSwap(): Promise<void> {
    try {
      session = await swapSplitCompareSlots();
      rightOffsetX = 0;
      rightOffsetY = 0;
      flashStatus('已互换图 A 与图 B');
    } catch (err) {
      flashStatus(String(err));
    }
  }

  async function handleToggleAlwaysOnTop(): Promise<void> {
    const next = !alwaysOnTop;
    alwaysOnTop = next;
    if (isTauriRuntime()) {
      try {
        await getCurrentWindow().setAlwaysOnTop(next);
      } catch {
        // ignore
      }
    }
  }

  async function renderComparisonPng(): Promise<Uint8Array | null> {
    const a = imgAEl;
    const b = imgBEl;
    const aReady = Boolean(a && (imgALoaded || (a.complete && a.naturalWidth > 0)));
    const bReady = Boolean(b && (imgBLoaded || (b.complete && b.naturalWidth > 0)));
    if (!a || !b || !aReady || !bReady) {
      flashStatus('请先确保图 A 与图 B 均已加载');
      return null;
    }

    const canvas = document.createElement('canvas');
    try {
      const ctx = canvas.getContext('2d');
      if (!ctx) return null;

      if (mode === 'diff' && diffCanvasEl && diffCanvasEl.width > 0) {
        canvas.width = diffCanvasEl.width;
        canvas.height = diffCanvasEl.height;
        ctx.drawImage(diffCanvasEl, 0, 0);
      } else if (mode === 'side_by_side') {
        const gap = 12;
        const headH = 34;
        const drawBW = stretchMatchB ? a.naturalWidth : b.naturalWidth;
        const drawBH = stretchMatchB ? a.naturalHeight : b.naturalHeight;
        if (sideHorizontal) {
          canvas.width = a.naturalWidth + drawBW + gap;
          canvas.height = Math.max(a.naturalHeight, drawBH) + headH;
          ctx.fillStyle = '#0F172A';
          ctx.fillRect(0, 0, canvas.width, canvas.height);
          ctx.drawImage(a, 0, headH);
          ctx.save();
          ctx.beginPath();
          ctx.rect(a.naturalWidth + gap, headH, drawBW, Math.max(a.naturalHeight, drawBH));
          ctx.clip();
          ctx.drawImage(b, a.naturalWidth + gap + rightOffsetX, headH + rightOffsetY, drawBW, drawBH);
          ctx.restore();
          ctx.fillStyle = '#38BDF8';
          ctx.font = 'bold 14px sans-serif';
          ctx.fillText(`A · ${session.left?.label ?? '基准图'}`, 12, 22);
          ctx.fillStyle = '#34D399';
          ctx.fillText(`B · ${session.right?.label ?? '对比图'}`, a.naturalWidth + gap + 12, 22);
        } else {
          canvas.width = Math.max(a.naturalWidth, drawBW);
          canvas.height = a.naturalHeight + drawBH + gap + headH * 2;
          ctx.fillStyle = '#0F172A';
          ctx.fillRect(0, 0, canvas.width, canvas.height);
          ctx.drawImage(a, 0, headH);
          ctx.save();
          ctx.beginPath();
          ctx.rect(0, headH + a.naturalHeight + gap + headH, canvas.width, drawBH);
          ctx.clip();
          ctx.drawImage(
            b,
            rightOffsetX,
            headH + a.naturalHeight + gap + headH + rightOffsetY,
            drawBW,
            drawBH
          );
          ctx.restore();
          ctx.fillStyle = '#38BDF8';
          ctx.font = 'bold 14px sans-serif';
          ctx.fillText(`A · ${session.left?.label ?? '基准图'}`, 12, 22);
          ctx.fillStyle = '#34D399';
          ctx.fillText(
            `B · ${session.right?.label ?? '对比图'}`,
            12,
            headH + a.naturalHeight + gap + 22
          );
        }
      } else {
        const w = stretchMatchB ? a.naturalWidth : Math.max(a.naturalWidth, b.naturalWidth);
        const h = stretchMatchB ? a.naturalHeight : Math.max(a.naturalHeight, b.naturalHeight);
        const drawBW = stretchMatchB ? a.naturalWidth : b.naturalWidth;
        const drawBH = stretchMatchB ? a.naturalHeight : b.naturalHeight;
        canvas.width = w;
        canvas.height = h;
        ctx.fillStyle = '#0F172A';
        ctx.fillRect(0, 0, w, h);
        ctx.drawImage(a, 0, 0);
        if (mode === 'onion') {
          ctx.save();
          ctx.globalAlpha = onionOpacity;
          ctx.drawImage(b, rightOffsetX, rightOffsetY, drawBW, drawBH);
          ctx.restore();
        } else {
          ctx.save();
          ctx.beginPath();
          if (curtainVertical) {
            const splitX = Math.round((w * curtainPercent) / 100);
            ctx.rect(splitX, 0, w - splitX, h);
            ctx.clip();
            ctx.drawImage(b, rightOffsetX, rightOffsetY, drawBW, drawBH);
            ctx.restore();
            ctx.fillStyle = '#38BDF8';
            ctx.fillRect(splitX - 1, 0, 2, h);
          } else {
            const splitY = Math.round((h * curtainPercent) / 100);
            ctx.rect(0, splitY, w, h - splitY);
            ctx.clip();
            ctx.drawImage(b, rightOffsetX, rightOffsetY, drawBW, drawBH);
            ctx.restore();
            ctx.fillStyle = '#38BDF8';
            ctx.fillRect(0, splitY - 1, w, 2);
          }
        }
      }

      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b2) => resolve(b2), 'image/png')
      );
      if (!blob) return null;
      return new Uint8Array(await blob.arrayBuffer());
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  }

  async function handleCopyCompareImage(): Promise<void> {
    if (exporting) return;
    exporting = true;
    try {
      const png = await renderComparisonPng();
      if (!png) return;
      await copyRenderedPng(png);
      flashStatus('已将当前双图对比画面复制到系统剪贴板');
    } catch (err) {
      flashStatus(`复制对比图失败：${String(err)}`);
    } finally {
      exporting = false;
    }
  }

  async function handlePinCompareImage(): Promise<void> {
    if (exporting) return;
    exporting = true;
    try {
      const png = await renderComparisonPng();
      if (!png) return;
      const fid = await storeRenderedPngFrame(png);
      await pinFrame(fid);
      flashStatus('已将当前对比图置顶贴图到桌面');
    } catch (err) {
      flashStatus(`贴图对比图失败：${String(err)}`);
    } finally {
      exporting = false;
    }
  }

  async function handleSaveCompareImage(): Promise<void> {
    if (exporting) return;
    exporting = true;
    try {
      const png = await renderComparisonPng();
      if (!png) return;
      const st = await getAppSettings();
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'compare');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        'png',
        'PNG 图片'
      );
      if (targetPath === null) return;
      const saved = await saveRenderedPng(png, targetPath, 'Compare');
      if (saved) {
        flashStatus('对比结果图已保存');
      }
    } catch (err) {
      flashStatus(`保存对比图失败：${String(err)}`);
    } finally {
      exporting = false;
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="compare-shell">
  <header class="top-toolbar">
    <div class="mode-group" role="tablist" aria-label="双图对比模式切换">
      {#each MODES as m (m.id)}
        <button
          type="button"
          class="mode-btn"
          class:active={mode === m.id}
          role="tab"
          aria-selected={mode === m.id}
          aria-label={`切换到${m.label}模式`}
          onclick={() => (mode = m.id)}
        >
          {m.label}
        </button>
      {/each}
    </div>

    <div class="sub-controls">
      {#if mode === 'curtain'}
        <button
          type="button"
          class="tool-chip"
          aria-label="切换卷帘分割方向（左右或上下）"
          onclick={() => (curtainVertical = !curtainVertical)}
        >
          {curtainVertical ? '左右卷帘' : '上下卷帘'}
        </button>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          bind:value={curtainPercent}
          aria-label="拖动调节卷帘分界位置百分比"
          class="range-slider"
        />
        <span class="mono pill-val">{Math.round(curtainPercent)}%</span>
      {:else if mode === 'side_by_side'}
        <button
          type="button"
          class="tool-chip"
          aria-label="切换同步分屏排版方向（左右或上下）"
          onclick={() => (sideHorizontal = !sideHorizontal)}
        >
          {sideHorizontal ? '左右并排' : '上下并排'}
        </button>
      {:else if mode === 'onion'}
        <span class="ctrl-label">图 B 透明</span>
        <input
          type="range"
          min="0"
          max="1"
          step="0.02"
          bind:value={onionOpacity}
          aria-label="调节叠影对比中图 B 的不透明度"
          class="range-slider"
        />
        <span class="mono pill-val">{Math.round(onionOpacity * 100)}%</span>
      {:else if mode === 'diff'}
        <span class="ctrl-label">容差</span>
        <input
          type="range"
          min="0"
          max="64"
          step="1"
          bind:value={diffTolerance}
          aria-label="调节像素差异高亮容差阈值"
          class="range-slider"
        />
        <span class="mono pill-val">±{diffTolerance}</span>
        <span class="diff-badge mono">差异 {diffRatioPercent.toFixed(2)}%</span>
      {/if}
    </div>

    <div class="right-actions">
      <button
        type="button"
        class="tool-chip"
        aria-label="缩放适应窗口大小"
        onclick={fitZoomToStage}
      >
        适应
      </button>
      <button
        type="button"
        class="tool-chip mono"
        aria-label="缩放重置为 100% 原始像素"
        onclick={() => {
          userAdjustedZoom = true;
          zoom = 1;
          panX = 0;
          panY = 0;
        }}
      >
        {Math.round(zoom * 100)}%
      </button>
      <button
        type="button"
        class="tool-chip"
        class:on={alwaysOnTop}
        aria-label="切换双图对比窗口置顶状态"
        onclick={handleToggleAlwaysOnTop}
      >
        {alwaysOnTop ? '已置顶' : '置顶'}
      </button>
      <button
        type="button"
        class="action-btn"
        disabled={exporting || !session.left || !session.right}
        aria-label="保存当前双图对比结果图为 PNG 文件"
        onclick={handleSaveCompareImage}
      >
        保存对比图
      </button>
      <button
        type="button"
        class="action-btn"
        disabled={exporting || !session.left || !session.right}
        aria-label="复制当前双图对比结果图到剪贴板"
        onclick={handleCopyCompareImage}
      >
        复制对比图
      </button>
      <button
        type="button"
        class="action-btn primary"
        disabled={exporting || !session.left || !session.right}
        aria-label="将当前双图对比结果置顶贴图到桌面"
        onclick={handlePinCompareImage}
      >
        贴图对比图
      </button>
    </div>
  </header>

  <section class="slot-bar">
    <div class="slot-card slot-a">
      <span class="slot-tag a">图 A · 基准</span>
      <span class="slot-name">{session.left?.label ?? '未选择图片'}</span>
      {#if session.left}
        <span class="mono slot-dim">{session.left.width}×{session.left.height}</span>
      {/if}
      <button
        type="button"
        class="slot-btn"
        aria-label="从剪贴板载入图 A"
        onclick={() => handlePickClipboard('left')}
      >
        剪贴板
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从桌面贴图或历史截图选择图 A"
        onclick={() => {
          pickerSlot = pickerSlot === 'left' ? null : 'left';
          void loadPickerSources();
        }}
      >
        贴图/历史
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从本地图片文件选择图 A"
        onclick={() => handlePickLocalFile('left')}
      >
        本地
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从本地视频文件选择图 A 进行帧对比"
        onclick={() => handlePickLocalVideo('left')}
      >
        视频
      </button>
    </div>

    <button
      type="button"
      class="swap-btn"
      title="互换图 A 与图 B"
      aria-label="互换基准图 A 与对比图 B"
      onclick={handleSwap}
    >
      ⇄
    </button>

    <div class="slot-card slot-b">
      <span class="slot-tag b">图 B · 对比</span>
      <span class="slot-name">{session.right?.label ?? '未选择图片'}</span>
      {#if session.right}
        <span class="mono slot-dim">{session.right.width}×{session.right.height}</span>
      {/if}
      <button
        type="button"
        class="slot-btn"
        title="按上次截图相同坐标立即重截并载入图 B（UI 改稿对比神技）"
        aria-label="按上次同选区重截并直接载入图 B"
        onclick={handleRepeatCaptureIntoSlotB}
      >
        重截入 B
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从剪贴板载入图 B"
        onclick={() => handlePickClipboard('right')}
      >
        剪贴板
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从桌面贴图或历史截图选择图 B"
        onclick={() => {
          pickerSlot = pickerSlot === 'right' ? null : 'right';
          void loadPickerSources();
        }}
      >
        贴图/历史
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从本地图片文件选择图 B"
        onclick={() => handlePickLocalFile('right')}
      >
        本地
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="从本地视频文件选择图 B 进行帧对比"
        onclick={() => handlePickLocalVideo('right')}
      >
        视频
      </button>
    </div>

    <div class="nudge-group" title="图 B 像素微调对齐（应对截图框偏移 1-2px）">
      <span class="mono nudge-label">Δ({rightOffsetX},{rightOffsetY})</span>
      <button
        type="button"
        class="slot-btn"
        aria-label="图 B 向左微调 1 像素"
        onclick={() => (rightOffsetX -= 1)}
      >
        ←
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="图 B 向右微调 1 像素"
        onclick={() => (rightOffsetX += 1)}
      >
        →
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="图 B 向上微调 1 像素"
        onclick={() => (rightOffsetY -= 1)}
      >
        ↑
      </button>
      <button
        type="button"
        class="slot-btn"
        aria-label="图 B 向下微调 1 像素"
        onclick={() => (rightOffsetY += 1)}
      >
        ↓
      </button>
      {#if rightOffsetX !== 0 || rightOffsetY !== 0}
        <button
          type="button"
          class="slot-btn"
          aria-label="重置图 B 像素偏移为 0"
          onclick={() => {
            rightOffsetX = 0;
            rightOffsetY = 0;
          }}
        >
          归零
        </button>
      {/if}
    </div>
  </section>

  {#if videoSlotA || videoSlotB || gifSlotA || gifSlotB}
    <section class="video-scrubber-bar" aria-label="视频与 GIF 动图同步对比控制栏">
      {#if gifSlotA}
        <div class="video-scrub-item">
          <span class="slot-tag a">GIF 动图 A</span>
          <button
            type="button"
            class="slot-btn"
            aria-label={gifAState.playing ? '暂停动图 A' : '播放动图 A'}
            onclick={() => (gifAState = toggleGifPlaybackState(gifAState))}
          >
            {gifAState.playing ? '⏸ 暂停' : '▶ 播放'}
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="从头重播动图 A"
            onclick={() => (gifAState = replayGifPlaybackState(gifAState))}
          >
            ↺ 重播
          </button>
        </div>
      {/if}
      {#if gifSlotB}
        <div class="video-scrub-item">
          <span class="slot-tag b">GIF 动图 B</span>
          <button
            type="button"
            class="slot-btn"
            aria-label={gifBState.playing ? '暂停动图 B' : '播放动图 B'}
            onclick={() => (gifBState = toggleGifPlaybackState(gifBState))}
          >
            {gifBState.playing ? '⏸ 暂停' : '▶ 播放'}
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="从头重播动图 B"
            onclick={() => (gifBState = replayGifPlaybackState(gifBState))}
          >
            ↺ 重播
          </button>
        </div>
      {/if}
      {#if gifSlotA && gifSlotB}
        <div class="video-scrub-item">
          <button
            type="button"
            class="slot-btn"
            aria-label={gifAState.playing && gifBState.playing ? '同步暂停双槽 GIF 动图' : '同步播放双槽 GIF 动图'}
            onclick={() => handleSyncGifAction('toggle')}
          >
            {gifAState.playing && gifBState.playing ? '⏸ 同步暂停' : '▶ 同步播放'}
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="同步从头重播双槽 GIF 动图"
            onclick={() => handleSyncGifAction('replay')}
          >
            ↺ 同步重播
          </button>
        </div>
      {/if}
      {#if videoSlotA}
        <div class="video-scrub-item">
          <span class="slot-tag a">视频 A 帧</span>
          <button
            type="button"
            class="slot-btn"
            aria-label={videoAPlaying ? '暂停视频 A' : '播放视频 A'}
            onclick={() => toggleVideoSlotPlay('left')}
          >
            {videoAPlaying ? '⏸' : '▶'}
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="视频 A 后退一帧"
            onclick={() => stepVideoSlotFrame('left', -1)}
          >
            -1帧
          </button>
          <input
            type="range"
            min="0"
            max={Math.max(videoADuration, 0.1)}
            step="0.033"
            value={videoATime}
            class="scrub-slider"
            aria-label="拖动视频 A 时间轴选择对比帧"
            oninput={(e) => seekVideoSlot('left', Number(e.currentTarget.value))}
          />
          <button
            type="button"
            class="slot-btn"
            aria-label="视频 A 前进一帧"
            onclick={() => stepVideoSlotFrame('left', 1)}
          >
            +1帧
          </button>
          <span class="mono scrub-time">
            {formatScrubTime(videoATime)} / {formatScrubTime(videoADuration)}
          </span>
        </div>
      {/if}
      {#if videoSlotB}
        <div class="video-scrub-item">
          <span class="slot-tag b">视频 B 帧</span>
          <button
            type="button"
            class="slot-btn"
            aria-label={videoBPlaying ? '暂停视频 B' : '播放视频 B'}
            onclick={() => toggleVideoSlotPlay('right')}
          >
            {videoBPlaying ? '⏸' : '▶'}
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="视频 B 后退一帧"
            onclick={() => stepVideoSlotFrame('right', -1)}
          >
            -1帧
          </button>
          <input
            type="range"
            min="0"
            max={Math.max(videoBDuration, 0.1)}
            step="0.033"
            value={videoBTime}
            class="scrub-slider"
            aria-label="拖动视频 B 时间轴选择对比帧"
            oninput={(e) => seekVideoSlot('right', Number(e.currentTarget.value))}
          />
          <button
            type="button"
            class="slot-btn"
            aria-label="视频 B 前进一帧"
            onclick={() => stepVideoSlotFrame('right', 1)}
          >
            +1帧
          </button>
          <span class="mono scrub-time">
            {formatScrubTime(videoBTime)} / {formatScrubTime(videoBDuration)}
          </span>
        </div>
      {/if}
    </section>
  {/if}

  {#if pickerSlot}
    <div class="picker-drawer">
      <div class="picker-head">
        <strong>为「{pickerSlot === 'left' ? '图 A · 基准' : '图 B · 对比'}」选择已有截图</strong>
        <div class="picker-head-actions">
          <button
            type="button"
            class="slot-btn"
            aria-label={`启动新截图并自动载入${pickerSlot === 'left' ? '图 A' : '图 B'}`}
            onclick={() => pickerSlot && handleCaptureIntoSlot(pickerSlot)}
          >
            + 新截载入此槽
          </button>
          <button
            type="button"
            class="slot-btn"
            aria-label="关闭截图选择面板"
            onclick={() => (pickerSlot = null)}
          >
            关闭
          </button>
        </div>
      </div>

      <div class="picker-grid">
        {#each recentPins as p (p.pinId)}
          <button
            type="button"
            class="picker-item"
            aria-label={`选择桌面贴图 ${p.originalWidth}乘${p.originalHeight}`}
            onclick={() => pickerSlot && handlePickExisting(pickerSlot, 'pin', p.pinId)}
          >
            <img src={thumbUrl(p.frameId)} alt="桌面贴图缩略图" loading="lazy" decoding="async" />
            <span>贴图 · {p.originalWidth}×{p.originalHeight}</span>
          </button>
        {/each}
        {#each recentHistory as h (h.id)}
          <button
            type="button"
            class="picker-item"
            aria-label={`选择历史${h.kind === 'recording' ? '录屏' : h.kind === 'gif' ? '动图' : '截图'} ${h.title}`}
            onclick={() => pickerSlot && handlePickExisting(pickerSlot, 'history', h.id)}
          >
            <img src={thumbUrl(h.frameId)} alt={h.title} loading="lazy" decoding="async" />
            <span>{h.kind === 'recording' ? '🎬 ' : h.kind === 'gif' ? '🎞️ ' : ''}{h.title || '历史记录'}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  {#if sizeMismatch && session.left && session.right}
    <div class="mismatch-bar">
      <span>
        两图分辨率不同（图 A <b class="mono">{session.left.width}×{session.left.height}</b> vs 图 B
        <b class="mono">{session.right.width}×{session.right.height}</b>）
      </span>
      <button
        type="button"
        class="slot-btn"
        class:stretch-on={stretchMatchB}
        aria-label="切换图 B 是保持 1 比 1 原始像素对齐还是拉伸匹配图 A 尺寸"
        onclick={() => {
          stretchMatchB = !stretchMatchB;
          requestAnimationFrame(() => fitZoomToStage());
        }}
      >
        {stretchMatchB ? '✓ 已按图 A 拉伸对齐（点此切回 1:1）' : '按图 A 尺寸拉伸对齐'}
      </button>
    </div>
  {/if}

  {#if statusNotice}
    <div class="toast-line" role="status">{statusNotice}</div>
  {/if}

  <!-- Hidden clean source images & video decoders for frame-accurate curtain/diff & export -->
  <div class="hidden-preload" aria-hidden="true">
    {#if videoSlotA}
      <video
        bind:this={videoAEl}
        src={videoSlotA.src}
        crossorigin="anonymous"
        muted
        playsinline
        preload="auto"
        onloadedmetadata={() => {
          if (videoAEl && Number.isFinite(videoAEl.duration)) {
            videoADuration = videoAEl.duration;
          }
        }}
        onloadeddata={() => captureVideoSlotFrame('left')}
        onseeked={() => captureVideoSlotFrame('left')}
        onplay={() => {
          videoAPlaying = true;
          scheduleVideoPlaybackPump();
        }}
        onpause={() => {
          videoAPlaying = false;
        }}
      ></video>
    {/if}
    {#if videoSlotB}
      <video
        bind:this={videoBEl}
        src={videoSlotB.src}
        crossorigin="anonymous"
        muted
        playsinline
        preload="auto"
        onloadedmetadata={() => {
          if (videoBEl && Number.isFinite(videoBEl.duration)) {
            videoBDuration = videoBEl.duration;
          }
        }}
        onloadeddata={() => captureVideoSlotFrame('right')}
        onseeked={() => captureVideoSlotFrame('right')}
        onplay={() => {
          videoBPlaying = true;
          scheduleVideoPlaybackPump();
        }}
        onpause={() => {
          videoBPlaying = false;
        }}
      ></video>
    {/if}
    {#if session.left}
      <img
        bind:this={imgAEl}
        src={slotAVisualSrc}
        crossorigin="anonymous"
        alt=""
        onload={() => {
          imgALoaded = true;
          requestAnimationFrame(() => fitZoomToStage());
        }}
      />
    {/if}
    {#if session.right}
      <img
        bind:this={imgBEl}
        src={slotBVisualSrc}
        crossorigin="anonymous"
        alt=""
        onload={() => {
          imgBLoaded = true;
          requestAnimationFrame(() => fitZoomToStage());
        }}
      />
    {/if}
  </div>

  <!-- Main Interactive Stage -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={stageEl}
    class="stage"
    class:is-panning={panning}
    onwheel={handleStageWheel}
    onmousedown={handleStageMouseDown}
  >
    {#if !session.left && !session.right}
      <div class="empty-stage">
        <Icon name="compare" size={36} />
        <h3>单显示器双图分屏与滑动卷帘对比</h3>
        <p>请从上方为「图 A」和「图 B」选择两张贴图、历史截图、剪贴板或本地图片，支持滚轮同步缩放与像素差异高亮。</p>
      </div>
    {:else if mode === 'side_by_side'}
      <div class="sbs-grid" class:vertical={!sideHorizontal}>
        <div class="sbs-pane">
          <div class="pane-tag a">A · {session.left?.label ?? '未载入'}</div>
          {#if session.left}
            <div
              class="pan-layer"
              style:transform={`translate(${panX}px, ${panY}px) scale(${zoom})`}
            >
              <img
                src={slotAVisualSrc}
                alt={session.left.label}
                class="compare-img"
                class:pixelated={zoom >= 2}
                draggable="false"
              />
            </div>
          {/if}
        </div>
        <div class="sbs-pane">
          <div class="pane-tag b">B · {session.right?.label ?? '未载入'}</div>
          {#if session.right}
            <div
              class="pan-layer"
              style:transform={`translate(${panX + rightOffsetX * zoom}px, ${panY + rightOffsetY * zoom}px) scale(${zoom})`}
            >
              <img
                src={slotBVisualSrc}
                alt={session.right.label}
                class="compare-img"
                class:pixelated={zoom >= 2}
                style:width={stretchMatchB && session.left ? `${session.left.width}px` : undefined}
                style:height={stretchMatchB && session.left ? `${session.left.height}px` : undefined}
                draggable="false"
              />
            </div>
          {/if}
        </div>
      </div>
    {:else if mode === 'diff'}
      <div
        class="overlay-stack"
        style:width={`${baseW}px`}
        style:height={`${baseH}px`}
        style:transform={`translate(${panX}px, ${panY}px) scale(${zoom})`}
      >
        <canvas
          bind:this={diffCanvasEl}
          class="diff-canvas"
          class:pixelated={zoom >= 2}
          style:width={`${baseW}px`}
          style:height={`${baseH}px`}
        ></canvas>
      </div>
    {:else}
      <div
        bind:this={stackEl}
        class="overlay-stack"
        style:width={`${baseW}px`}
        style:height={`${baseH}px`}
        style:transform={`translate(${panX}px, ${panY}px) scale(${zoom})`}
      >
        {#if session.left}
          <img
            src={slotAVisualSrc}
            alt={session.left.label}
            class="stack-img"
            class:pixelated={zoom >= 2}
            draggable="false"
          />
        {/if}
        {#if session.right}
          <img
            src={slotBVisualSrc}
            alt={session.right.label}
            class="stack-img"
            class:pixelated={zoom >= 2}
            draggable="false"
            style:width={stretchMatchB && session.left ? `${session.left.width}px` : undefined}
            style:height={stretchMatchB && session.left ? `${session.left.height}px` : undefined}
            style:opacity={mode === 'onion' ? onionOpacity : 1}
            style:transform={`translate(${rightOffsetX}px, ${rightOffsetY}px)`}
            style:clip-path={mode === 'curtain'
              ? curtainVertical
                ? `inset(0 0 0 ${curtainPercent}%)`
                : `inset(${curtainPercent}% 0 0 0)`
              : 'none'}
          />
        {/if}

        {#if mode === 'curtain'}
          <div
            class="curtain-line"
            class:horizontal={!curtainVertical}
            style:left={curtainVertical ? `${curtainPercent}%` : '0'}
            style:top={curtainVertical ? '0' : `${curtainPercent}%`}
            style:width={curtainVertical ? `${Math.max(1, 2 / zoom)}px` : undefined}
            style:height={!curtainVertical ? `${Math.max(1, 2 / zoom)}px` : undefined}
          >
            <button
              type="button"
              class="curtain-handle"
              style:transform={`translate(-50%, -50%) scale(${1 / zoom})`}
              aria-label="拖动卷帘对比分割线"
              onmousedown={(e) => {
                e.stopPropagation();
                draggingCurtain = true;
              }}
            >
              {curtainVertical ? '◂ ▸' : '▴ ▾'}
            </button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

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

  .video-scrubber-bar {
    padding: 6px 14px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }

  .video-scrub-item {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 1 1 320px;
    min-width: 260px;
  }

  .scrub-slider {
    flex: 1;
    min-width: 110px;
    accent-color: var(--brand-primary);
  }

  .scrub-time {
    font-size: 11px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .compare-shell {
    height: 100vh;
    width: 100vw;
    display: flex;
    flex-direction: column;
    background: var(--bg-canvas);
  }

  .top-toolbar {
    padding: 9px 14px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .mode-group {
    display: inline-flex;
    background: var(--bg-input);
    padding: 3px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    gap: 2px;
  }

  .mode-btn {
    height: 26px;
    padding: 0 10px;
    border-radius: var(--radius-xs);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }

  .mode-btn:hover:not(.active) {
    color: var(--text-primary);
  }

  .mode-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-weight: 600;
  }

  .sub-controls,
  .right-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .ctrl-label {
    font-size: 11px;
    color: var(--text-muted);
  }

  .range-slider {
    width: 100px;
    accent-color: var(--brand-primary);
  }

  .pill-val {
    font-size: 11px;
    font-weight: 600;
    color: var(--brand-text);
    min-width: 34px;
  }

  .diff-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--status-danger-bg);
    border: 1px solid color-mix(in srgb, var(--status-danger) 35%, transparent);
    color: var(--status-danger);
  }

  .tool-chip {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
  }

  .tool-chip:hover {
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .tool-chip.on {
    background: var(--brand-soft);
    border-color: color-mix(in srgb, var(--brand-primary) 45%, transparent);
    color: var(--brand-text);
    font-weight: 600;
  }

  .action-btn {
    height: 28px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .action-btn:hover:not(:disabled) {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
  }

  .action-btn.primary {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .action-btn.primary:hover:not(:disabled) {
    background: var(--brand-hover);
    border-color: var(--brand-hover);
  }

  .action-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .slot-bar {
    padding: 8px 14px;
    background: var(--bg-surface-subtle);
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .slot-card {
    flex: 1;
    min-width: 280px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .slot-tag {
    font-size: 11px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: var(--radius-xs);
    flex-shrink: 0;
  }

  .slot-tag.a {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .slot-tag.b {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .slot-name {
    flex: 1;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .slot-dim {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .slot-btn {
    height: 23px;
    padding: 0 7px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    flex-shrink: 0;
  }

  .slot-btn:hover {
    border-color: var(--brand-primary);
    color: var(--text-primary);
  }

  .swap-btn {
    width: 28px;
    height: 28px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .swap-btn:hover {
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .nudge-group {
    display: flex;
    align-items: center;
    gap: 3px;
  }

  .nudge-label {
    font-size: 10.5px;
    color: var(--text-muted);
    margin-right: 2px;
  }

  .picker-drawer {
    padding: 10px 14px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-strong);
    max-height: 210px;
    overflow-y: auto;
  }

  .picker-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .picker-head-actions {
    display: flex;
    gap: 6px;
  }

  .picker-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 8px;
  }

  .picker-item {
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    border-radius: var(--radius-sm);
    padding: 5px;
    color: var(--text-secondary);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: left;
  }

  .picker-item:hover {
    border-color: var(--brand-primary);
    background: var(--bg-card-hover);
  }

  .picker-item img {
    width: 100%;
    height: 64px;
    object-fit: cover;
    border-radius: 4px;
  }

  .picker-item span {
    font-size: 10.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mismatch-bar {
    padding: 6px 14px;
    font-size: 11.5px;
    background: var(--status-warning-bg);
    border-bottom: 1px solid color-mix(in srgb, var(--status-warning) 30%, transparent);
    color: var(--status-warning);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .slot-btn.stretch-on {
    background: var(--status-warning);
    border-color: var(--status-warning);
    color: var(--text-on-brand);
    font-weight: 600;
  }

  .toast-line {
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 500;
    background: var(--brand-soft);
    color: var(--brand-text);
    border-bottom: 1px solid color-mix(in srgb, var(--brand-primary) 28%, transparent);
  }

  .hidden-preload {
    position: fixed;
    left: -99999px;
    top: -99999px;
    width: 1px;
    height: 1px;
    overflow: hidden;
    pointer-events: none;
  }

  .stage {
    flex: 1;
    min-height: 0;
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: grab;
    background-color: var(--bg-stage);
    background-image:
      linear-gradient(45deg, color-mix(in srgb, var(--border-strong) 24%, transparent) 25%, transparent 25%),
      linear-gradient(-45deg, color-mix(in srgb, var(--border-strong) 24%, transparent) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, color-mix(in srgb, var(--border-strong) 24%, transparent) 75%),
      linear-gradient(-45deg, transparent 75%, color-mix(in srgb, var(--border-strong) 24%, transparent) 75%);
    background-size: 20px 20px;
    background-position: 0 0, 0 10px, 10px -10px, -10px 0;
  }

  .stage.is-panning {
    cursor: grabbing;
  }

  .empty-stage {
    text-align: center;
    max-width: 440px;
    color: var(--text-muted);
    padding: 28px 32px;
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-sm);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .empty-stage h3 {
    margin: 0;
    color: var(--text-primary);
    font-size: 15.5px;
    font-weight: 700;
  }

  .empty-stage p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.6;
  }

  .sbs-grid {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px;
    background: var(--border-strong);
  }

  .sbs-grid.vertical {
    grid-template-columns: 1fr;
    grid-template-rows: 1fr 1fr;
  }

  .sbs-pane {
    position: relative;
    overflow: hidden;
    background: var(--bg-stage);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .pane-tag {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 5;
    padding: 3px 9px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    font-weight: 600;
    background: var(--bg-glass);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    box-shadow: var(--shadow-sm);
  }

  .pane-tag.a {
    border: 1px solid color-mix(in srgb, var(--brand-primary) 45%, transparent);
    color: var(--brand-text);
  }

  .pane-tag.b {
    border: 1px solid color-mix(in srgb, var(--status-success) 45%, transparent);
    color: var(--status-success);
  }

  .pan-layer {
    transform-origin: center center;
    will-change: transform;
  }

  .compare-img,
  .diff-canvas {
    display: block;
    user-select: none;
    box-shadow: var(--shadow-lg);
  }

  .pixelated {
    image-rendering: pixelated;
  }

  .overlay-stack {
    position: relative;
    transform-origin: center center;
    will-change: transform;
  }

  .stack-img {
    position: absolute;
    left: 0;
    top: 0;
    user-select: none;
    box-shadow: var(--shadow-lg);
  }

  .curtain-line {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--brand-primary);
    box-shadow: 0 0 10px color-mix(in srgb, var(--brand-primary) 60%, transparent);
    z-index: 10;
    pointer-events: none;
  }

  .curtain-line.horizontal {
    left: 0;
    right: 0;
    bottom: auto;
    width: auto;
    height: 2px;
  }

  .curtain-handle {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: 34px;
    height: 34px;
    border-radius: var(--radius-pill);
    border: 2px solid var(--brand-primary);
    background: var(--bg-card);
    color: var(--brand-text);
    font-size: 11px;
    cursor: ew-resize;
    pointer-events: auto;
    box-shadow: var(--shadow-md);
  }

  .curtain-line.horizontal .curtain-handle {
    cursor: ns-resize;
  }
</style>
