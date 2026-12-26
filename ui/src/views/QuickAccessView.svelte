<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from '../components/Icon.svelte';
  import {
    closeQuickAccessOverlay,
    copyTextToClipboard,
    dismissQuickAccessItem,
    frameUrl,
    getAppSettings,
    getQuickAccessItems,
    isTauriRuntime,
    mediaUrl,
    quickAccessAnnotateItem,
    quickAccessCopyItem,
    quickAccessDeleteItem,
    quickAccessOcrItem,
    quickAccessOpenVideoEditor,
    quickAccessPinItem,
    quickAccessRevealItem,
    quickAccessSaveItem,
    quickAccessUploadItem,
    runOcrOnPng,
    startQuickAccessFileDrag,
    subscribeEvent,
    uploadOfficialCloudShareBinary,
  } from '../lib/api';
  import {
    dragOutCaptureFile,
    listAnnotationProjectKeys,
    openAnnotationProjectInAnnotator,
  } from '../lib/apiCaptureUltimate';
  import type { AppSettings, OcrResultData, QuickAccessItem } from '../lib/types';

  type QuickAccessItemExt = QuickAccessItem & {
    mediaKind?: 'image' | 'video' | 'gif';
    durationSec?: number;
  };

  const DRAG_THRESHOLD_PX = 6;

  let items = $state<QuickAccessItemExt[]>([]);
  let activeIndex = $state(0);
  let stackExpanded = $state(false);
  let lockedOpen = $state(false);
  let hovered = $state(false);
  let autoDismissSec = $state(8);
  let remainingMs = $state(8000);
  let busyAction = $state('');
  let feedbackText = $state('');
  let feedbackKind = $state<'ok' | 'err'>('ok');
  let feedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let tickTimer: ReturnType<typeof setInterval> | null = null;
  let suppressNextClick = false;
  let dragCleanup: (() => void) | null = null;
  let editableKeySet = $state<Set<string>>(new Set());
  let previewImgEl = $state<HTMLImageElement | null>(null);
  let previewVideoEl = $state<HTMLVideoElement | null>(null);
  let activeVideoMediaUrl = $state('');
  let activeVideoPlaying = $state(false);
  let mediaResolveSeq = 0;

  const activeItem = $derived<QuickAccessItemExt | null>(
    items.length > 0 ? items[Math.min(activeIndex, items.length - 1)] : null
  );
  const activeIsMedia = $derived(activeItem ? isVideoOrGif(activeItem) : false);
  const activeIsVideo = $derived(activeItem ? isPlayableVideoItem(activeItem) : false);
  const activeHasEditableLayers = $derived(
    activeItem && !activeIsMedia ? itemHasEditableProject(activeItem) : false
  );
  const progressPct = $derived(
    autoDismissSec > 0 && !lockedOpen
      ? Math.max(0, Math.min(100, (remainingMs / (autoDismissSec * 1000)) * 100))
      : 100
  );

  function isPlayableVideoItem(item: QuickAccessItemExt): boolean {
    if (item.mediaKind === 'video') return true;
    const fmt = (item.formatLabel || '').trim().toUpperCase();
    if (fmt === 'MP4' || fmt === 'WEBM' || fmt === 'MOV') return true;
    return /\.(mp4|webm|mov)$/i.test((item.savedPath || '').trim());
  }

  function isVideoOrGif(item: QuickAccessItemExt): boolean {
    if (item.mediaKind === 'video' || item.mediaKind === 'gif') return true;
    const fmt = (item.formatLabel || '').trim().toUpperCase();
    if (fmt === 'MP4' || fmt === 'WEBM' || fmt === 'MOV' || fmt === 'GIF') return true;
    return /\.(mp4|webm|mov|gif)$/i.test((item.savedPath || '').trim());
  }

  function detectMediaMimeType(item: QuickAccessItemExt): string {
    const path = (item.savedPath || '').trim().toLowerCase();
    const fmt = (item.formatLabel || '').trim().toUpperCase();
    if (path.endsWith('.webm') || fmt === 'WEBM') return 'video/webm';
    if (path.endsWith('.mov') || fmt === 'MOV') return 'video/quicktime';
    if (path.endsWith('.gif') || fmt === 'GIF' || item.mediaKind === 'gif') return 'image/gif';
    if (path.endsWith('.mp4') || fmt === 'MP4' || item.mediaKind === 'video') return 'video/mp4';
    return 'image/png';
  }

  $effect(() => {
    const current = activeItem;
    const seq = ++mediaResolveSeq;
    activeVideoPlaying = false;
    if (!current || !isPlayableVideoItem(current) || !current.savedPath || !isTauriRuntime()) {
      activeVideoMediaUrl = '';
      return;
    }
    void invoke<string>('resolve_quick_access_media_id', { itemId: current.id })
      .then((mid) => {
        if (seq === mediaResolveSeq && mid) {
          activeVideoMediaUrl = mediaUrl(mid);
        }
      })
      .catch(() => {
        if (seq === mediaResolveSeq) {
          activeVideoMediaUrl = '';
        }
      });
  });

  function toggleInlineVideoPlayback(e: MouseEvent): void {
    e.stopPropagation();
    const video = previewVideoEl;
    if (!video) return;
    resetCountdown();
    if (video.paused) {
      void video.play().catch(() => {});
      activeVideoPlaying = true;
    } else {
      video.pause();
      activeVideoPlaying = false;
    }
  }

  async function captureActiveMediaCanvasPng(): Promise<{ pngBase64: string; pngBytes: Uint8Array } | null> {
    const video = previewVideoEl;
    const img = previewImgEl;
    let srcEl: HTMLVideoElement | HTMLImageElement | null = null;
    let w = 0;
    let h = 0;
    if (video && video.readyState >= 2 && video.videoWidth > 0 && video.videoHeight > 0) {
      srcEl = video;
      w = video.videoWidth;
      h = video.videoHeight;
    } else if (img && img.complete && img.naturalWidth > 0 && img.naturalHeight > 0) {
      srcEl = img;
      w = img.naturalWidth;
      h = img.naturalHeight;
    }
    if (!srcEl || w <= 0 || h <= 0) return null;

    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    try {
      const ctx = canvas.getContext('2d');
      if (!ctx) return null;
      ctx.drawImage(srcEl, 0, 0, w, h);
      const dataUrl = canvas.toDataURL('image/png');
      const pngBase64 = dataUrl.replace(/^data:image\/png;base64,/, '');
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b) => resolve(b), 'image/png')
      );
      const pngBytes = blob ? new Uint8Array(await blob.arrayBuffer()) : new Uint8Array(0);
      return { pngBase64, pngBytes };
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  }

  function mediaBadgeLabel(item: QuickAccessItemExt): string {
    const isGif =
      item.mediaKind === 'gif' || (item.formatLabel || '').trim().toUpperCase() === 'GIF';
    return isGif ? 'GIF' : '视频';
  }

  function formatDurationLabel(sec?: number): string {
    if (typeof sec !== 'number' || !Number.isFinite(sec) || sec <= 0) return '';
    const total = Math.max(1, Math.round(sec));
    const mins = Math.floor(total / 60);
    const secs = total % 60;
    return `${mins}:${secs.toString().padStart(2, '0')}`;
  }

  function showFeedback(text: string, kind: 'ok' | 'err' = 'ok'): void {
    feedbackText = text;
    feedbackKind = kind;
    if (feedbackTimer) clearTimeout(feedbackTimer);
    feedbackTimer = setTimeout(() => {
      feedbackText = '';
    }, 2200);
  }

  function resetCountdown(): void {
    remainingMs = autoDismissSec > 0 ? autoDismissSec * 1000 : 0;
  }

  function candidateProjectKeys(item: QuickAccessItemExt): string[] {
    return [item.id, item.frameId, item.historyId ?? '', item.savedPath ?? ''].filter((k) =>
      Boolean(k && k.trim())
    );
  }

  function itemHasEditableProject(item: QuickAccessItemExt | null): boolean {
    if (!item) return false;
    return candidateProjectKeys(item).some((k) => editableKeySet.has(k));
  }

  function resolveProjectLookupKey(item: QuickAccessItemExt): string {
    const keys = candidateProjectKeys(item);
    for (const k of keys) {
      if (editableKeySet.has(k)) return k;
    }
    return item.historyId || item.savedPath || item.frameId || item.id;
  }

  async function refreshEditableProjects(list: QuickAccessItemExt[]): Promise<void> {
    const allKeys: string[] = [];
    for (const it of list) {
      if (isVideoOrGif(it)) continue;
      for (const k of candidateProjectKeys(it)) {
        if (!allKeys.includes(k)) allKeys.push(k);
      }
    }
    if (allKeys.length === 0) {
      editableKeySet = new Set();
      return;
    }
    const matched = await listAnnotationProjectKeys(allKeys).catch(() => [] as string[]);
    editableKeySet = new Set(matched);
  }

  function applyItems(next: QuickAccessItemExt[]): void {
    const prevTopId = items[0]?.id ?? '';
    items = next;
    void refreshEditableProjects(next);
    if (next.length <= 1) {
      stackExpanded = false;
    }
    if (next.length === 0) {
      activeIndex = 0;
      return;
    }
    if (next[0].id !== prevTopId) {
      activeIndex = 0;
      resetCountdown();
    } else if (activeIndex >= next.length) {
      activeIndex = next.length - 1;
    }
  }

  async function runAction(label: string, fn: () => Promise<void>): Promise<void> {
    if (busyAction || !activeItem) return;
    busyAction = label;
    resetCountdown();
    try {
      await fn();
    } catch (err) {
      showFeedback(err instanceof Error ? err.message : String(err), 'err');
    } finally {
      busyAction = '';
    }
  }

  async function triggerFileDrag(itemId: string): Promise<void> {
    resetCountdown();
    const found = items.find((it) => it.id === itemId);
    try {
      if (found) {
        await dragOutCaptureFile({
          itemId: found.id,
          frameId: found.frameId,
          filePath: found.savedPath || null,
        });
      } else {
        await startQuickAccessFileDrag(itemId);
      }
    } catch {
      try {
        await startQuickAccessFileDrag(itemId);
      } catch (err) {
        showFeedback(err instanceof Error ? err.message : String(err), 'err');
      }
    }
  }

  function handleThumbPointerDown(e: PointerEvent, itemId: string): void {
    if (e.button !== 0 || busyAction) return;
    if (dragCleanup) {
      dragCleanup();
      dragCleanup = null;
    }
    const startX = e.clientX;
    const startY = e.clientY;
    let moved = false;

    const cleanup = (): void => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (dragCleanup === cleanup) {
        dragCleanup = null;
      }
    };

    const onMove = (pe: PointerEvent): void => {
      if (moved) return;
      const dist = Math.hypot(pe.clientX - startX, pe.clientY - startY);
      if (dist > DRAG_THRESHOLD_PX) {
        moved = true;
        suppressNextClick = true;
        cleanup();
        void triggerFileDrag(itemId);
      }
    };

    const onUp = (): void => {
      cleanup();
    };

    dragCleanup = cleanup;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }

  async function handleCopy(itemId?: string): Promise<void> {
    const id = itemId ?? activeItem?.id;
    if (!id) return;
    await runAction('copy', async () => {
      await quickAccessCopyItem(id);
      showFeedback('已复制到剪贴板');
    });
  }

  async function handleSave(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('save', async () => {
      await quickAccessSaveItem(id);
      showFeedback('已保存到本地目录');
    });
  }

  async function handlePrimaryEdit(item?: QuickAccessItemExt): Promise<void> {
    if (suppressNextClick) {
      suppressNextClick = false;
      return;
    }
    const target = item ?? activeItem;
    if (!target) return;
    const id = target.id;
    if (isVideoOrGif(target)) {
      await runAction('video-edit', async () => {
        await quickAccessOpenVideoEditor(id);
      });
    } else if (itemHasEditableProject(target)) {
      await runAction('reedit-layers', async () => {
        await openAnnotationProjectInAnnotator(resolveProjectLookupKey(target));
        showFeedback('已打开非破坏矢量图层');
      });
    } else {
      await runAction('annotate', async () => {
        await quickAccessAnnotateItem(id);
      });
    }
  }

  async function handleReEditVectorLayers(item?: QuickAccessItemExt): Promise<void> {
    const target = item ?? activeItem;
    if (!target || isVideoOrGif(target)) return;
    await runAction('reedit-layers', async () => {
      await openAnnotationProjectInAnnotator(resolveProjectLookupKey(target));
      showFeedback('已还原非破坏矢量图层');
    });
  }

  async function handlePin(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('pin', async () => {
      await quickAccessPinItem(id);
    });
  }

  async function handleOcr(): Promise<void> {
    if (!activeItem) return;
    const target = activeItem;
    await runAction('ocr', async () => {
      if (isVideoOrGif(target)) {
        const captured = await captureActiveMediaCanvasPng();
        if (captured && captured.pngBase64) {
          let result: OcrResultData | null = null;
          try {
            result = await invoke<OcrResultData>('recognize_base64_frame_offline', {
              pngBase64: captured.pngBase64,
              sourceLabel: target.title || '视频/动图当前帧',
              openWindow: true,
            });
          } catch {
            if (captured.pngBytes.length > 0) {
              result = await runOcrOnPng(captured.pngBytes);
            }
          }
          if (result) {
            if (result.fullText && result.fullText.trim()) {
              await copyTextToClipboard(result.fullText).catch(() => {});
              showFeedback(`已提取当前帧 ${result.charCount} 字并打开识字窗`);
            } else {
              showFeedback('当前帧未检测到文字内容');
            }
            return;
          }
        }
      }
      await quickAccessOcrItem(target.id);
      showFeedback('文字识别结果已打开');
    });
  }

  async function handleUpload(): Promise<void> {
    if (!activeItem) return;
    const target = activeItem;
    await runAction('upload', async () => {
      if (isVideoOrGif(target) && target.savedPath) {
        const mimeType = detectMediaMimeType(target);
        try {
          const shareRes = await uploadOfficialCloudShareBinary({
            title: target.title || '瞬贴录屏云分享',
            mimeType,
            filePath: target.savedPath,
            width: target.width,
            height: target.height,
            allowDownload: true,
            expiresHours: 168,
            copyToClipboard: true,
          });
          if (shareRes.shareUrl) {
            if (!shareRes.copiedToClipboard) {
              await copyTextToClipboard(shareRes.shareUrl).catch(() => {});
            }
            showFeedback('可播放云分享链接已复制');
            return;
          }
        } catch (cloudErr) {
          // Fallback to configured custom cloud/NAS share upload for large files (>20MB)
          try {
            await quickAccessUploadItem(target.id);
            showFeedback('已上传云端并复制分享链接');
            return;
          } catch {
            throw cloudErr;
          }
        }
      }
      await quickAccessUploadItem(target.id);
      showFeedback('已上传并复制链接');
    });
  }

  async function handleReveal(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('reveal', async () => {
      await quickAccessRevealItem(id);
    });
  }

  async function handleDelete(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('delete', async () => {
      const rest = await quickAccessDeleteItem(id);
      applyItems(rest as QuickAccessItemExt[]);
    });
  }

  async function handleDismissItem(itemId?: string): Promise<void> {
    const id = itemId ?? activeItem?.id;
    if (!id) {
      await closeQuickAccessOverlay();
      return;
    }
    const rest = await dismissQuickAccessItem(id);
    applyItems(rest as QuickAccessItemExt[]);
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void closeQuickAccessOverlay();
    } else if (e.key === 'Enter' && activeItem) {
      e.preventDefault();
      void handlePrimaryEdit(activeItem);
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && activeItem) {
      e.preventDefault();
      void handleCopy(activeItem.id);
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && activeItem) {
      e.preventDefault();
      void handleSave();
    }
  }

  onMount(() => {
    let disposed = false;
    let unlistenItems: (() => void) | null = null;
    let unlistenSettings: (() => void) | null = null;
    let unlistenProjects: (() => void) | null = null;

    void (async () => {
      try {
        const [initialItems, settings] = await Promise.all([
          getQuickAccessItems(),
          getAppSettings().catch(() => null),
        ]);
        if (disposed) return;
        if (settings && typeof settings.quickAccessAutoDismissSec === 'number') {
          autoDismissSec = settings.quickAccessAutoDismissSec;
        }
        applyItems(initialItems as QuickAccessItemExt[]);
        resetCountdown();
      } catch {
        // ignore cold-boot errors
      }

      const un1 = await subscribeEvent<QuickAccessItemExt[]>('quick-access-updated', (next) => {
        if (!disposed && Array.isArray(next)) {
          applyItems(next);
        }
      });
      const un2 = await subscribeEvent<AppSettings>('settings-updated', (s) => {
        if (!disposed && s && typeof s.quickAccessAutoDismissSec === 'number') {
          autoDismissSec = s.quickAccessAutoDismissSec;
          resetCountdown();
        }
      });
      const un3 = await subscribeEvent('annotation-projects-updated', () => {
        if (!disposed) {
          void refreshEditableProjects(items);
        }
      });
      if (disposed) {
        un1();
        un2();
        un3();
      } else {
        unlistenItems = un1;
        unlistenSettings = un2;
        unlistenProjects = un3;
      }
    })();

    tickTimer = setInterval(() => {
      if (
        disposed ||
        hovered ||
        lockedOpen ||
        busyAction ||
        autoDismissSec <= 0 ||
        items.length === 0
      ) {
        return;
      }
      remainingMs = Math.max(0, remainingMs - 100);
      if (remainingMs === 0) {
        void closeQuickAccessOverlay();
      }
    }, 100);

    return () => {
      disposed = true;
      if (dragCleanup) {
        dragCleanup();
        dragCleanup = null;
      }
      if (unlistenItems) unlistenItems();
      if (unlistenSettings) unlistenSettings();
      if (unlistenProjects) unlistenProjects();
      if (feedbackTimer) clearTimeout(feedbackTimer);
      if (tickTimer) clearInterval(tickTimer);
    };
  });
</script>

<svelte:window onkeydown={handleKeyDown} oncontextmenu={(e) => e.preventDefault()} />

<section
  class="qa-shell"
  aria-label="截图快速访问悬浮预览卡"
  onmouseenter={() => {
    hovered = true;
  }}
  onmouseleave={() => {
    hovered = false;
  }}
>
  {#if activeItem}
    <header class="qa-head">
      <div class="qa-meta">
        <span class="qa-status">{feedbackText || activeItem.actionLabel}</span>
        <span class="qa-dim mono">
          {activeItem.width}×{activeItem.height} · {activeItem.formatLabel}{#if activeIsMedia && formatDurationLabel(activeItem.durationSec)} · {formatDurationLabel(activeItem.durationSec)}{/if}
        </span>
      </div>
      <div class="qa-head-btns">
        {#if items.length > 1}
          {#if !stackExpanded}
            <div class="qa-pager" role="group" aria-label="切换多张截图预览">
              <button
                type="button"
                class="icon-btn"
                disabled={activeIndex <= 0}
                aria-label="上一张预览"
                onclick={() => {
                  activeIndex = Math.max(0, activeIndex - 1);
                  resetCountdown();
                }}
              >
                ‹
              </button>
              <span class="qa-page-num mono">{activeIndex + 1}/{items.length}</span>
              <button
                type="button"
                class="icon-btn"
                disabled={activeIndex >= items.length - 1}
                aria-label="下一张预览"
                onclick={() => {
                  activeIndex = Math.min(items.length - 1, activeIndex + 1);
                  resetCountdown();
                }}
              >
                ›
              </button>
            </div>
          {/if}
          <button
            type="button"
            class="stack-toggle-btn"
            class:active={stackExpanded}
            title={stackExpanded ? '切换回单卡精览模式' : '展开全部最近捕获叠排列表'}
            aria-label={stackExpanded ? '切换为单卡模式' : '展开叠排列表'}
            aria-pressed={stackExpanded}
            onclick={() => {
              stackExpanded = !stackExpanded;
              resetCountdown();
            }}
          >
            <Icon name={stackExpanded ? 'square' : 'layers'} size={12} />
            <span>{stackExpanded ? '单卡模式' : '叠排列表'}</span>
          </button>
        {/if}
        <button
          type="button"
          class="icon-btn"
          class:active={lockedOpen}
          title={lockedOpen ? '已锁定常驻（点击恢复自动收起）' : '锁定悬浮窗不自动收起'}
          aria-label={lockedOpen ? '取消锁定快速访问预览窗' : '锁定快速访问预览窗不自动收起'}
          aria-pressed={lockedOpen}
          onclick={() => {
            lockedOpen = !lockedOpen;
            if (!lockedOpen) resetCountdown();
          }}
        >
          <Icon name={lockedOpen ? 'lock' : 'unlock'} size={13} />
        </button>
        <button
          type="button"
          class="icon-btn"
          title="关闭当前预览 (Esc)"
          aria-label="关闭快速访问预览窗"
          onclick={() => void handleDismissItem()}
        >
          <Icon name="x" size={14} />
        </button>
      </div>
    </header>

    {#if stackExpanded && items.length > 1}
      <div class="qa-stack-list" role="list" aria-label="最近捕获叠排列表">
        {#each items as item, idx (item.id)}
          {@const itemIsMedia = isVideoOrGif(item)}
          {@const itemEditable = !itemIsMedia && itemHasEditableProject(item)}
          {@const durText = formatDurationLabel(item.durationSec)}
          <div class="qa-stack-row" class:current={idx === activeIndex} role="listitem">
            <button
              type="button"
              class="qa-stack-thumb-btn"
              title="按住缩略图可直拖发送文件 · 单击切换预览"
              aria-label={`按住直拖发送文件或切换预览 ${item.title}`}
              onpointerdown={(e) => handleThumbPointerDown(e, item.id)}
              onclick={() => {
                if (suppressNextClick) {
                  suppressNextClick = false;
                  return;
                }
                activeIndex = idx;
                stackExpanded = false;
                resetCountdown();
              }}
            >
              <img
                src={frameUrl(item.frameId)}
                alt={item.title}
                class="qa-stack-thumb"
                draggable="false"
              />
              {#if itemIsMedia}
                <span class="qa-mini-play" aria-hidden="true">
                  <Icon name="play" size={10} />
                </span>
              {/if}
            </button>

            <button
              type="button"
              class="qa-stack-info"
              aria-label={`切换到 ${item.title}`}
              onclick={() => {
                activeIndex = idx;
                stackExpanded = false;
                resetCountdown();
              }}
            >
              <span class="qa-stack-title">
                {item.title || item.actionLabel}
                {#if itemEditable}
                  <span class="qa-inline-layer-tag">图层可改</span>
                {/if}
              </span>
              <span class="qa-stack-sub mono">
                {item.width}×{item.height} · {item.formatLabel}{#if itemIsMedia && durText} · {durText}{/if}
              </span>
            </button>

            <div class="qa-stack-row-btns">
              {#if itemEditable}
                <button
                  type="button"
                  class="icon-btn active"
                  title="二次编辑图层（还原纯净原图与可移动标注）"
                  aria-label={`二次编辑图层 ${item.title}`}
                  onclick={() => void handleReEditVectorLayers(item)}
                >
                  <Icon name="layers" size={12} />
                </button>
              {/if}
              <button
                type="button"
                class="icon-btn"
                title="直拖发送文件到聊天窗口或桌面"
                aria-label={`直拖发送文件 ${item.title}`}
                onclick={() => void triggerFileDrag(item.id)}
              >
                <Icon name="external-link" size={12} />
              </button>
              <button
                type="button"
                class="icon-btn"
                title="复制到剪贴板"
                aria-label={`复制 ${item.title}`}
                onclick={() => void handleCopy(item.id)}
              >
                <Icon name="copy" size={12} />
              </button>
              <button
                type="button"
                class="icon-btn"
                title="从快速访问移除"
                aria-label={`关闭 ${item.title}`}
                onclick={() => void handleDismissItem(item.id)}
              >
                <Icon name="x" size={12} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {:else}
      <div class="qa-preview-wrap">
        <button
          type="button"
          class="qa-preview"
          aria-label={activeIsMedia
            ? '按住缩略图可直拖发送文件，单击进入视频剪辑'
            : activeHasEditableLayers
              ? '按住缩略图可直拖发送文件，单击二次编辑图层'
              : '按住缩略图可直拖发送文件，单击进入标注与美化'}
          onpointerdown={(e) => handleThumbPointerDown(e, activeItem.id)}
          onclick={() => void handlePrimaryEdit(activeItem)}
        >
          {#if activeIsVideo && activeVideoMediaUrl}
            <video
              bind:this={previewVideoEl}
              src={activeVideoMediaUrl}
              poster={frameUrl(activeItem.frameId)}
              crossorigin="anonymous"
              class="qa-thumb"
              muted
              loop
              playsinline
              draggable="false"
              onplay={() => {
                activeVideoPlaying = true;
              }}
              onpause={() => {
                activeVideoPlaying = false;
              }}
            ></video>
          {:else}
            <img
              bind:this={previewImgEl}
              src={frameUrl(activeItem.frameId)}
              crossorigin="anonymous"
              alt={activeItem.title}
              class="qa-thumb"
              draggable="false"
            />
          {/if}

          {#if activeIsMedia}
            <span class="qa-media-badge">
              <Icon name="play" size={11} />
              <span>{mediaBadgeLabel(activeItem)}</span>
              {#if formatDurationLabel(activeItem.durationSec)}
                <span class="mono">{formatDurationLabel(activeItem.durationSec)}</span>
              {/if}
            </span>
          {:else if activeHasEditableLayers}
            <span class="qa-layer-badge" title="已保存纯净底图与非破坏矢量标注图层">
              <Icon name="layers" size={11} />
              <span>图层可改</span>
            </span>
          {/if}

          <span class="qa-preview-hint">
            <span class="qa-grip-dots" aria-hidden="true">⠿</span>
            <span>
              {activeIsMedia
                ? '按住缩略图可直拖发送文件 · 点击剪辑'
                : activeHasEditableLayers
                  ? '按住缩略图可直拖发送文件 · 点击二次编辑图层'
                  : '按住缩略图可直拖发送文件 · 点击标注'}
            </span>
          </span>
          {#if autoDismissSec > 0 && !lockedOpen}
            <span class="qa-progress" style:width={`${progressPct}%`} aria-hidden="true"></span>
          {/if}
        </button>

        {#if activeIsVideo && activeVideoMediaUrl}
          <button
            type="button"
            class="qa-video-play-btn"
            title={activeVideoPlaying ? '暂停当前帧以便精准识字' : '预览播放视频'}
            aria-label={activeVideoPlaying ? '暂停视频预览' : '播放视频预览'}
            onclick={toggleInlineVideoPlayback}
          >
            <Icon name={activeVideoPlaying ? 'pause' : 'play'} size={11} />
            <span>{activeVideoPlaying ? '暂停定帧' : '预览播放'}</span>
          </button>
        {/if}
      </div>

      <div class="qa-actions-primary" role="toolbar" aria-label="快捷操作">
        <button
          type="button"
          class="act-btn primary"
          disabled={Boolean(busyAction)}
          aria-label="复制到剪贴板"
          onclick={() => void handleCopy()}
        >
          <Icon name="copy" size={13} />
          <span>复制</span>
        </button>
        <button
          type="button"
          class="act-btn"
          disabled={Boolean(busyAction)}
          aria-label="保存到本地目录"
          onclick={handleSave}
        >
          <Icon name="save" size={13} />
          <span>保存</span>
        </button>
        {#if activeIsMedia}
          <button
            type="button"
            class="act-btn"
            disabled={Boolean(busyAction)}
            aria-label="打开视频剪辑演播室"
            onclick={() => void handlePrimaryEdit(activeItem)}
          >
            <Icon name="scissors" size={13} />
            <span>剪辑</span>
          </button>
        {:else if activeHasEditableLayers}
          <button
            type="button"
            class="act-btn layer-edit-btn"
            disabled={Boolean(busyAction)}
            title="还原纯净底图与可编辑矢量图层（移箭头、改文字、删打码、换样机外壳）"
            aria-label="二次编辑当前截图的非破坏矢量图层"
            onclick={() => void handleReEditVectorLayers(activeItem)}
          >
            <Icon name="layers" size={13} />
            <span>二次编辑图层</span>
          </button>
        {:else}
          <button
            type="button"
            class="act-btn"
            disabled={Boolean(busyAction)}
            aria-label="标注与美化当前截图"
            onclick={() => void handlePrimaryEdit(activeItem)}
          >
            <Icon name="edit" size={13} />
            <span>标注</span>
          </button>
        {/if}
        <button
          type="button"
          class="act-btn"
          disabled={Boolean(busyAction) || activeIsMedia}
          title={activeIsMedia ? '视频与动图请点击剪辑或位置查看' : '置顶贴图到桌面'}
          aria-label="将当前截图置顶贴图到桌面"
          onclick={handlePin}
        >
          <Icon name="pin" size={13} />
          <span>贴图</span>
        </button>
      </div>

      <div class="qa-actions-secondary" role="toolbar" aria-label="更多操作">
        <button
          type="button"
          class="sub-btn"
          disabled={Boolean(busyAction)}
          title={activeIsMedia ? '识别当前视频/动图画面文字' : '离线识字提取文字'}
          aria-label={activeIsMedia ? '识别当前视频或动图画面文字' : '离线识字提取文字'}
          onclick={handleOcr}
        >
          <Icon name="scan-text" size={12} />
          <span>{activeIsMedia ? '帧识字' : '识字'}</span>
        </button>
        <button
          type="button"
          class="sub-btn"
          disabled={Boolean(busyAction)}
          title={activeIsMedia ? '一键生成可播放云分享链接并复制' : '上传图床并复制链接'}
          aria-label={activeIsMedia ? '一键生成视频或动图云分享链接并复制' : '上传图床并复制链接'}
          onclick={handleUpload}
        >
          <Icon name="upload" size={12} />
          <span>{activeIsMedia ? '云分享' : '上传'}</span>
        </button>
        <button
          type="button"
          class="sub-btn"
          disabled={Boolean(busyAction) || !activeItem.savedPath}
          title={activeItem.savedPath ? activeItem.savedPath : '保存后可在文件夹中定位'}
          aria-label="在系统文件夹中定位"
          onclick={handleReveal}
        >
          <Icon name="folder" size={12} />
          <span>位置</span>
        </button>
        <button
          type="button"
          class="sub-btn danger"
          disabled={Boolean(busyAction)}
          aria-label="删除当前预览并移入回收站"
          onclick={handleDelete}
        >
          <Icon name="trash" size={12} />
          <span>删除</span>
        </button>
      </div>
    {/if}

    {#if feedbackText && feedbackKind === 'err'}
      <div class="qa-err" role="alert">{feedbackText}</div>
    {/if}
  {:else}
    <div class="qa-empty">
      <span>暂无最近截图</span>
      <button
        type="button"
        class="act-btn"
        aria-label="关闭快速访问窗"
        onclick={() => closeQuickAccessOverlay()}
      >
        关闭
      </button>
    </div>
  {/if}
</section>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .qa-shell {
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 11px;
    background: linear-gradient(180deg, var(--hud-surface-elevated) 0%, var(--hud-surface) 100%);
    border: 1px solid var(--hud-border);
    color: var(--text-on-hud);
    user-select: none;
  }

  .qa-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 24px;
  }

  .qa-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .qa-status {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-on-hud);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qa-dim {
    font-size: 10.5px;
    color: var(--text-hud-muted);
    font-variant-numeric: tabular-nums;
  }

  .qa-head-btns {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .qa-pager {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 3px;
    border-radius: var(--radius-xs);
    background: rgba(255, 255, 255, 0.06);
  }

  .qa-page-num {
    font-size: 10.5px;
    color: var(--text-hud-muted);
    padding: 0 2px;
  }

  .stack-toggle-btn {
    height: 24px;
    padding: 0 7px;
    border: 1px solid transparent;
    border-radius: var(--radius-xs);
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-hud-muted);
    font-size: 10.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    white-space: nowrap;
  }

  .stack-toggle-btn:hover {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
  }

  .stack-toggle-btn.active {
    background: rgba(56, 189, 248, 0.22);
    border-color: rgba(56, 189, 248, 0.5);
    color: #38bdf8;
  }

  .icon-btn {
    width: 24px;
    height: 24px;
    border: 1px solid transparent;
    border-radius: var(--radius-xs);
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-hud-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .icon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .icon-btn.active {
    background: rgba(56, 189, 248, 0.22);
    border-color: rgba(56, 189, 248, 0.5);
    color: #38bdf8;
  }

  .icon-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .qa-preview-wrap {
    position: relative;
    flex: 1;
    min-height: 118px;
    display: flex;
  }

  .qa-video-play-btn {
    position: absolute;
    top: 7px;
    right: 7px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: var(--radius-pill);
    border: 1px solid rgba(56, 189, 248, 0.55);
    background: rgba(15, 23, 42, 0.86);
    color: #e0f2fe;
    font-size: 10.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .qa-video-play-btn:hover {
    background: rgba(14, 165, 233, 0.35);
    color: #ffffff;
  }

  .qa-preview {
    position: relative;
    flex: 1;
    min-height: 118px;
    width: 100%;
    padding: 4px;
    border-radius: 9px;
    border: 1px solid var(--hud-border);
    background: radial-gradient(circle at 50% 50%, rgba(30, 41, 59, 0.9), rgba(15, 23, 42, 0.98));
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    cursor: grab;
  }

  .qa-preview:active {
    cursor: grabbing;
  }

  .qa-thumb {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 5px;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.38);
  }

  .qa-media-badge {
    position: absolute;
    top: 7px;
    left: 7px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: rgba(15, 23, 42, 0.84);
    border: 1px solid rgba(56, 189, 248, 0.45);
    color: #e0f2fe;
    font-size: 10.5px;
    font-weight: 700;
    pointer-events: none;
  }

  .qa-layer-badge {
    position: absolute;
    top: 7px;
    left: 7px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: rgba(6, 78, 59, 0.88);
    border: 1px solid rgba(52, 211, 153, 0.55);
    color: #d1fae5;
    font-size: 10.5px;
    font-weight: 700;
    pointer-events: none;
  }

  .qa-grip-dots {
    font-size: 13px;
    line-height: 1;
    color: #38bdf8;
  }

  .qa-inline-layer-tag {
    display: inline-block;
    margin-left: 4px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgba(16, 185, 129, 0.22);
    border: 1px solid rgba(52, 211, 153, 0.45);
    color: #a7f3d0;
    font-size: 9.5px;
    font-weight: 700;
    vertical-align: middle;
  }

  .act-btn.layer-edit-btn {
    background: rgba(16, 185, 129, 0.2);
    border-color: rgba(52, 211, 153, 0.48);
    color: #d1fae5;
    font-size: 10.5px;
    padding: 0 4px;
  }

  .act-btn.layer-edit-btn:hover:not(:disabled) {
    background: rgba(16, 185, 129, 0.34);
    color: #ffffff;
  }

  .qa-preview-hint {
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 4px 8px;
    border-radius: var(--radius-xs);
    background: rgba(15, 23, 42, 0.78);
    color: var(--text-on-hud);
    font-size: 11px;
    font-weight: 600;
    opacity: 0.92;
    transition: opacity 150ms ease, background 150ms ease;
    pointer-events: none;
  }

  .qa-preview:hover .qa-preview-hint,
  .qa-preview:focus-visible .qa-preview-hint {
    opacity: 1;
    background: rgba(15, 23, 42, 0.92);
  }

  .qa-progress {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2.5px;
    background: var(--brand-primary);
    transition: width 100ms linear;
  }

  .qa-stack-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }

  .qa-stack-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 6px;
    border-radius: 8px;
    border: 1px solid rgba(148, 163, 184, 0.2);
    background: rgba(255, 255, 255, 0.05);
  }

  .qa-stack-row.current {
    border-color: rgba(56, 189, 248, 0.52);
    background: rgba(56, 189, 248, 0.1);
  }

  .qa-stack-thumb-btn {
    position: relative;
    width: 48px;
    height: 36px;
    flex-shrink: 0;
    padding: 0;
    border-radius: 5px;
    overflow: hidden;
    background: rgba(15, 23, 42, 0.9);
    border: 1px solid rgba(148, 163, 184, 0.25);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: grab;
  }

  .qa-stack-thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .qa-mini-play {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(15, 23, 42, 0.45);
    color: #ffffff;
  }

  .qa-stack-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 0;
    text-align: left;
    color: inherit;
  }

  .qa-stack-title {
    width: 100%;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-on-hud);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qa-stack-sub {
    font-size: 10px;
    color: var(--text-hud-muted);
  }

  .qa-stack-row-btns {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .qa-actions-primary {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }

  .act-btn {
    height: 30px;
    border-radius: 7px;
    border: 1px solid var(--hud-border);
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-on-hud);
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    padding: 0 6px;
    transition: background 120ms ease, border-color 120ms ease;
  }

  .act-btn.primary {
    background: var(--brand-primary);
    border-color: transparent;
    color: #ffffff;
  }

  .act-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
  }

  .act-btn.primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  .act-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .qa-actions-secondary {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }

  .sub-btn {
    height: 25px;
    border-radius: var(--radius-xs);
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-hud-muted);
    font-size: 11px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    padding: 0 4px;
    transition: background 120ms ease, color 120ms ease;
  }

  .sub-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.11);
    color: #ffffff;
  }

  .sub-btn.danger:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.2);
    color: #fca5a5;
  }

  .sub-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .qa-err {
    font-size: 11px;
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.16);
    border: 1px solid rgba(239, 68, 68, 0.35);
    border-radius: var(--radius-xs);
    padding: 4px 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qa-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-hud-muted);
    font-size: 12px;
  }
</style>
