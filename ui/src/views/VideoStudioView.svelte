<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from '../components/Icon.svelte';
  import ShareLinkModal from '../components/ShareLinkModal.svelte';
  import {
    addToStagingShelf,
    closeVideoExportStudio,
    convertVideoSegmentToGif,
    copyTextToClipboard,
    exportActiveVideoRaw,
    exportOperationGuide,
    exportSrtCaptions,
    exportStudioVideo,
    extractVideoCoverAt,
    extractVideoSopFrames,
    frameUrl,
    generateStudioAutoZooms,
    getActiveVideoExport,
    getAppSettings,
    getEntitlementStatus,
    getFfmpegPluginStatus,
    importSrtCaptions,
    isTauriRuntime,
    loadVideoStudioProject,
    mediaUrl,
    openPaywall,
    resolveSaveTargetPath,
    saveTextFile,
    saveVideoStudioProject,
    subscribeEvent,
    transcodeActiveVideo,
  } from '../lib/api';
  import {
    createDefaultEntitlementStatus,
    formatFileSize,
    previewFilenameTemplate,
    type EntitlementStatus,
    type FfmpegPluginStatus,
    type OperationGuideFormat,
    type StudioAnnotationKind,
    type StudioAspectRatio,
    type StudioCaptionCue,
    type StudioCaptionStyle,
    type StudioClipSegment,
    type StudioCursorConfig,
    type StudioCursorStyle,
    type StudioExportFormat,
    type StudioExportProgress,
    type StudioExportResolution,
    type StudioOverlayStamp,
    type StudioVoiceEqPreset,
    type StudioZoomSegment,
    type VideoExportSession,
    type VideoStudioProject,
    type VideoTranscodeProfile,
  } from '../lib/types';
  import {
    STUDIO_BACKGROUND_PRESETS,
    StudioTimelineMapper,
    computeStudioCanvasLayout,
    createDefaultStudioAnnotation,
    createDefaultStudioZoom,
    formatMsPrecise,
    renderStudioOverlayStampsForExport,
    renderStudioPreviewFrame,
    splitClipSegmentsAtMs,
    type StudioCanvasLayout,
  } from '../lib/videoStudio';
  import {
    loadCameraPipSidecar,
    saveCameraPipSidecar,
    updateCameraPipTrack,
    type CameraPipCorner,
    type CameraPipTrackInfo,
    type CameraPipVisualShape,
  } from '../lib/apiCaptureUltimate';
  import {
    clampDualAudioGain,
    createDefaultDualAudioMixConfig,
    createDefaultKeystrokeHudConfig,
    exportStudioDualStreamVideo,
    formatDualAudioGainPct,
    getActiveKeystrokesAtMs,
    loadStudioKeystrokeTrack,
    saveStudioKeystrokeTrack,
    type DualStreamAudioMixConfig,
    type KeystrokeHudConfig,
    type KeystrokeHudPosition,
    type KeystrokeHudTheme,
    type RecordedKeystrokeEvent,
  } from '../lib/apiCaptureStudioV17';
  import { clampVideoSegment, formatSecondsPrecise } from '../lib/videoSegment';

  type InspectorTab = 'canvas' | 'camera' | 'pip' | 'annotate' | 'audio' | 'export';

  interface AudioKeepRangeResp {
    startMs: number;
    endMs: number;
  }

  interface SilenceAutoCutResp {
    keepRanges: AudioKeepRangeResp[];
    segments: StudioClipSegment[];
    envelopeDb: number[];
    frameMs: number;
    originalDurationMs: number;
    keptDurationMs: number;
    removedSilenceMs: number;
    removedCount: number;
  }

  type ExtendedCursorConfig = StudioCursorConfig & {
    motionBlur?: number;
  };

  type ExtendedZoomSegment = StudioZoomSegment & {
    endFocusX?: number | null;
    endFocusY?: number | null;
    bezierP1X?: number;
    bezierP1Y?: number;
    bezierP2X?: number;
    bezierP2Y?: number;
    motionBlur?: number;
  };

  let session = $state<VideoExportSession | null>(null);
  let project = $state<VideoStudioProject | null>(null);
  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let ffmpegStatus = $state<FfmpegPluginStatus>({
    installed: false,
    binaryPath: '',
    version: '',
    sha256: '',
    verified: false,
    capabilities: [],
    detectedSystemCandidates: [],
    sourceKind: 'none',
  });

  let inspectorTab = $state<InspectorTab>('canvas');
  let previewStudioMode = $state(true);
  let busyLabel = $state('');
  let exportProgress = $state<StudioExportProgress | null>(null);
  let statusMsg = $state('');
  let lastExportedUrl = $state('');
  let lastExportedFilePath = $state('');
  let savingProject = $state(false);
  let loadingSession = $state(true);
  let sessionLoadError = $state('');
  let showShareModal = $state(false);

  // Smooth Bezier Auto-Zoom & Motion Blur controls
  let autoZoomMaxScale = $state(1.95);
  let autoZoomSensitivity = $state(0.55);
  let generatingBezierZooms = $state(false);

  // Silence Auto-Cut controls & timeline waveform preview
  let silenceThresholdDb = $state(-38);
  let silenceMinMs = $state(550);
  let silencePadMs = $state(140);
  let analyzingSilence = $state(false);
  let silenceEnvelopeDb = $state<number[]>([]);
  let lastSilenceStats = $state<{ removedCount: number; removedSilenceMs: number } | null>(null);

  // Media & 60fps Canvas preview refs
  let videoEl = $state<HTMLVideoElement | null>(null);
  let pipVideoEl = $state<HTMLVideoElement | null>(null);
  let pipFileInputEl = $state<HTMLInputElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let coverImgEl: HTMLImageElement | null = null;
  let lastCanvasLayout: StudioCanvasLayout | null = null;
  let pipTrack = $state<CameraPipTrackInfo | null>(null);
  let pipVideoReady = $state(false);
  let importingPipClip = $state(false);
  let pipPersistTimer: ReturnType<typeof setTimeout> | null = null;
  let videoFallbackToCover = $state(false);
  let isPlaying = $state(false);
  let isPlayerFullscreen = $state(false);
  let wasWinFullscreen = false;
  let wasWinMaximized = false;
  let currentSrcMs = $state(0);
  let detectedDurationMs = $state(1000);
  let durationKnownAtInit = false;
  let segStartSec = $state(0);
  let segEndSec = $state(8);

  // Timeline selection state
  let selectedSegId = $state<string | null>(null);
  let selectedZoomId = $state<string | null>(null);
  let selectedAnnId = $state<string | null>(null);
  let selectedCueId = $state<string | null>(null);

  // Item 6: Studio Keystroke HUD Track state
  let keystrokeHud = $state<KeystrokeHudConfig>(createDefaultKeystrokeHudConfig());
  let keystrokeEvents = $state<RecordedKeystrokeEvent[]>([]);
  let selectedKeyIdx = $state<number | null>(null);
  let keystrokePersistTimer: ReturnType<typeof setTimeout> | null = null;

  // Item 7: Frame-Accurate Dual-Stream PiP & Dual-Audio Mix Export state
  let dualAudioMix = $state<DualStreamAudioMixConfig>(createDefaultDualAudioMixConfig());
  let pipShadowStrength = $state(0.55);
  let pipSpeakerPulseEnabled = $state(true);

  // Studio export options
  let exportFormat = $state<StudioExportFormat>('mp4_h264');
  let exportResolution = $state<StudioExportResolution>('1080p');
  let exportFps = $state<number>(30);
  let exportUploadAfter = $state(false);

  // SRT quick import dialog
  let showSrtModal = $state(false);
  let srtDraft = $state('');

  // SOP helper state
  let sopMarksSec = $state<number[]>([]);
  let sopFormat = $state<OperationGuideFormat>('html');
  let sopTitle = $state('录屏操作步骤指南');

  const isPro = $derived(entitlement.isPro);
  const ffmpegReady = $derived(ffmpegStatus.installed && ffmpegStatus.verified);
  const videoStreamSrc = $derived(session?.mediaId ? mediaUrl(session.mediaId) : '');
  const pipStreamSrc = $derived(pipTrack?.pipMediaId ? mediaUrl(pipTrack.pipMediaId) : '');
  const totalSrcMs = $derived(Math.max(500, project?.durationMs ?? detectedDurationMs));

  const timelineMapper = $derived.by(() => {
    if (!project) return new StudioTimelineMapper([], totalSrcMs);
    return new StudioTimelineMapper(project.segments, totalSrcMs);
  });

  const totalOutMs = $derived(Math.max(200, timelineMapper.totalOutputMs));
  const currentOutMs = $derived(timelineMapper.sourceToOutput(currentSrcMs)?.outMs ?? 0);

  const selectedSeg = $derived(project?.segments.find((s) => s.id === selectedSegId) ?? null);
  const selectedZoom = $derived(
    (project?.zoomSegments.find((z) => z.id === selectedZoomId) as ExtendedZoomSegment | undefined) ??
      null
  );
  const selectedAnn = $derived(project?.annotations.find((a) => a.id === selectedAnnId) ?? null);
  const selectedCue = $derived(project?.captions.cues.find((c) => c.id === selectedCueId) ?? null);
  const selectedKeyEvent = $derived(
    selectedKeyIdx !== null ? (keystrokeEvents[selectedKeyIdx] ?? null) : null
  );
  const cursorMotionBlur = $derived(
    ((project?.cursor as ExtendedCursorConfig | undefined)?.motionBlur ?? 0.35)
  );

  function errText(err: unknown): string {
    return typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
  }

  let mutateRenderRafId = 0;
  let projectLoadSeq = 0;

  function scheduleMutateRender(): void {
    if (mutateRenderRafId) return;
    mutateRenderRafId = requestAnimationFrame(() => {
      mutateRenderRafId = 0;
      renderOnce();
    });
  }

  function mutateProject(updater: (draft: VideoStudioProject) => VideoStudioProject): void {
    if (!project) return;
    project = updater(project);
    scheduleMutateRender();
  }

  function drawDirectionalCursorMotionBlur(
    ctx: CanvasRenderingContext2D,
    layout: StudioCanvasLayout,
    proj: VideoStudioProject,
    srcMs: number
  ): void {
    const extCursor = proj.cursor as ExtendedCursorConfig;
    const blurStrength = extCursor.motionBlur ?? 0.35;
    if (!extCursor.enabled || blurStrength <= 0.02 || proj.telemetry.cursorSamples.length < 2) {
      return;
    }

    const samples = proj.telemetry.cursorSamples;
    // Estimate instantaneous normalized velocity over a 45ms window
    let idx = samples.findIndex((s) => s.tMs >= srcMs);
    if (idx < 0) idx = samples.length - 1;
    const cur = samples[idx];
    const prevIdx = Math.max(0, idx - 2);
    const prev = samples[prevIdx];
    const dtSec = Math.max(0.016, (cur.tMs - prev.tMs) / 1000);
    const vx = (cur.x - prev.x) / dtSec;
    const vy = (cur.y - prev.y) / dtSec;
    const speed = Math.hypot(vx, vy);
    if (speed < 0.22) return;

    const px = layout.videoX + cur.x * layout.videoWidth;
    const py = layout.videoY + cur.y * layout.videoHeight;
    const streakScale = Math.min(34, speed * 24 * blurStrength);
    const ux = vx / speed;
    const uy = vy / speed;
    const baseR = Math.max(5, 7.5 * proj.cursor.scale);

    ctx.save();
    for (let tap = 4; tap >= 1; tap--) {
      const frac = tap / 4;
      const gx = px - ux * streakScale * frac;
      const gy = py - uy * streakScale * frac;
      ctx.globalAlpha = (1 - frac * 0.72) * 0.22 * blurStrength;
      ctx.fillStyle = '#F8FAFC';
      ctx.beginPath();
      ctx.arc(gx, gy, baseR * (1 - frac * 0.25), 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }

  const PIP_CORNER_OPTIONS: Array<{ id: CameraPipCorner; label: string }> = [
    { id: 'bottom_left', label: '左下' },
    { id: 'bottom_right', label: '右下' },
    { id: 'top_left', label: '左上' },
    { id: 'top_right', label: '右上' },
  ];

  const PIP_SHAPE_OPTIONS: Array<{ id: CameraPipVisualShape; label: string }> = [
    { id: 'circle', label: '圆形' },
    { id: 'superellipse', label: '超椭圆圆角' },
    { id: 'portrait', label: '竖屏半身' },
  ];

  function pipCornerShortLabel(c: CameraPipCorner): string {
    return PIP_CORNER_OPTIONS.find((o) => o.id === c)?.label ?? '左下';
  }

  function isPipVisibleAtSrcMs(
    track: CameraPipTrackInfo | null,
    proj: VideoStudioProject | null,
    srcMs: number
  ): boolean {
    if (!track || !track.enabled) return false;
    if (proj) {
      const seg = proj.segments.find((s) => srcMs >= s.startMs && srcMs <= s.endMs);
      if (seg && (seg.deleted || track.hiddenSegmentIds.includes(seg.id))) {
        return false;
      }
    }
    if (track.hiddenRanges.some((r) => srcMs >= r.startMs && srcMs <= r.endMs)) {
      return false;
    }
    return true;
  }

  function computePipOverlayRect(
    canvasW: number,
    canvasH: number,
    track: CameraPipTrackInfo
  ): { x: number; y: number; width: number; height: number } {
    const safeScale = Math.max(0.7, Math.min(1.6, track.scale || 1));
    const minSide = Math.min(canvasW, canvasH);
    const base = Math.max(48, Math.round(minSide * 0.215 * safeScale));
    let width = base;
    let height = base;
    if (track.shape === 'superellipse') {
      width = Math.round(base * 1.06);
      height = Math.round(base * 1.06);
    } else if (track.shape === 'portrait') {
      width = Math.round(base * 0.86);
      height = Math.round(base * 1.12);
    }
    const margin = Math.max(14, Math.round(minSide * 0.032));
    const x =
      track.corner === 'bottom_right' || track.corner === 'top_right'
        ? Math.max(4, canvasW - width - margin)
        : margin;
    const y =
      track.corner === 'top_left' || track.corner === 'top_right'
        ? margin
        : Math.max(4, canvasH - height - margin);
    return { x, y, width, height };
  }

  function tracePipShapePath(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    shape: CameraPipVisualShape
  ): void {
    ctx.beginPath();
    if (shape === 'circle') {
      const r = Math.min(w, h) * 0.5;
      ctx.arc(x + w * 0.5, y + h * 0.5, r, 0, Math.PI * 2);
      ctx.closePath();
      return;
    }
    const radius =
      shape === 'superellipse'
        ? Math.min(w, h) * 0.31
        : Math.max(10, Math.min(w, h) * 0.16);
    const r = Math.min(radius, w * 0.5, h * 0.5);
    ctx.moveTo(x + r, y);
    ctx.lineTo(x + w - r, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + r);
    ctx.lineTo(x + w, y + h - r);
    ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
    ctx.lineTo(x + r, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - r);
    ctx.lineTo(x, y + r);
    ctx.quadraticCurveTo(x, y, x + r, y);
    ctx.closePath();
  }

  function drawShapedPipOnContext(
    ctx: CanvasRenderingContext2D,
    vid: HTMLVideoElement,
    x: number,
    y: number,
    w: number,
    h: number,
    track: CameraPipTrackInfo
  ): void {
    const vw = vid.videoWidth;
    const vh = vid.videoHeight;
    if (vw <= 0 || vh <= 0) return;

    // Outer elevation shadow
    ctx.save();
    ctx.shadowColor = 'rgba(2, 6, 23, 0.52)';
    ctx.shadowBlur = Math.max(8, Math.round(Math.min(w, h) * 0.11));
    ctx.shadowOffsetY = Math.max(3, Math.round(Math.min(w, h) * 0.04));
    ctx.fillStyle = '#0f172a';
    tracePipShapePath(ctx, x, y, w, h, track.shape);
    ctx.fill();
    ctx.restore();

    // Clipped camera video frame
    ctx.save();
    tracePipShapePath(ctx, x, y, w, h, track.shape);
    ctx.clip();
    const fit = Math.max(w / vw, h / vh);
    const sw = w / fit;
    const sh = h / fit;
    const sx = (vw - sw) * 0.5;
    const sy = (vh - sh) * 0.5;
    if (track.mirrored) {
      ctx.translate(x + w, y);
      ctx.scale(-1, 1);
      ctx.drawImage(vid, sx, sy, sw, sh, 0, 0, w, h);
    } else {
      ctx.drawImage(vid, sx, sy, sw, sh, x, y, w, h);
    }
    ctx.restore();

    // Subtle specular rim border
    ctx.save();
    tracePipShapePath(ctx, x, y, w, h, track.shape);
    ctx.lineWidth = Math.max(1.5, Math.min(w, h) * 0.016);
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.78)';
    ctx.stroke();
    ctx.restore();
  }

  function scheduleKeystrokeTrackPersist(): void {
    scheduleMutateRender();
    if (keystrokePersistTimer) clearTimeout(keystrokePersistTimer);
    keystrokePersistTimer = setTimeout(() => {
      keystrokePersistTimer = null;
      if (viewDisposed || !session) return;
      void saveStudioKeystrokeTrack(session.videoPath, keystrokeHud, keystrokeEvents).catch(
        () => {}
      );
    }, 260);
  }

  function patchKeystrokeHud(partial: Partial<KeystrokeHudConfig>): void {
    keystrokeHud = { ...keystrokeHud, ...partial };
    scheduleKeystrokeTrackPersist();
  }

  function handleAddKeystrokeAtPlayhead(): void {
    const ev: RecordedKeystrokeEvent = {
      timestampMs: Math.round(currentSrcMs),
      label: 'Ctrl + Shift + P',
      modifiers: ['Ctrl', 'Shift'],
      isShortcut: true,
    };
    const next = [...keystrokeEvents, ev].sort((a, b) => a.timestampMs - b.timestampMs);
    keystrokeEvents = next;
    keystrokeHud = { ...keystrokeHud, enabled: true };
    selectedKeyIdx = next.indexOf(ev);
    inspectorTab = 'annotate';
    scheduleKeystrokeTrackPersist();
  }

  function drawKeystrokeHudPillsOnCanvas(
    ctx: CanvasRenderingContext2D,
    canvasW: number,
    canvasH: number,
    cfg: KeystrokeHudConfig,
    events: RecordedKeystrokeEvent[],
    srcMs: number
  ): void {
    if (!cfg.enabled || events.length === 0) return;
    const active = getActiveKeystrokesAtMs(events, srcMs, cfg.holdDurationMs, 3);
    if (active.length === 0) return;

    const palette: Record<
      KeystrokeHudTheme,
      { bg: string; border: string; fg: string }
    > = {
      glass_dark: {
        bg: 'rgba(15, 23, 42, 0.86)',
        border: 'rgba(148, 163, 184, 0.55)',
        fg: '#f8fafc',
      },
      frost_light: {
        bg: 'rgba(248, 250, 252, 0.92)',
        border: 'rgba(148, 163, 184, 0.6)',
        fg: '#0f172a',
      },
      neon_accent: {
        bg: 'rgba(17, 24, 39, 0.90)',
        border: 'rgba(56, 189, 248, 0.95)',
        fg: '#7dd3fc',
      },
      minimal_mono: {
        bg: 'rgba(24, 24, 27, 0.84)',
        border: 'rgba(161, 161, 170, 0.45)',
        fg: '#fafafa',
      },
    };
    const colors = palette[cfg.theme] ?? palette.glass_dark;
    const scale = Math.max(0.7, Math.min(1.8, cfg.scale || 1.0));
    const fontSize = Math.round(Math.max(13, canvasH * 0.026 * scale));
    const padX = Math.round(fontSize * 0.85);
    const pillH = Math.round(fontSize * 1.9);
    const gap = Math.round(fontSize * 0.65);

    ctx.save();
    ctx.font = `700 ${fontSize}px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`;
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'center';

    const widths = active.map((a) => Math.round(ctx.measureText(a.event.label).width + padX * 2));
    const totalW = widths.reduce((acc, w) => acc + w, 0) + gap * Math.max(0, widths.length - 1);
    const margin = Math.max(18, Math.round(canvasH * 0.045));
    let curX = Math.round((canvasW - totalW) * 0.5);
    let y = canvasH - pillH - margin;
    if (cfg.position === 'bottom_left') {
      curX = margin;
    } else if (cfg.position === 'bottom_right') {
      curX = Math.max(margin, canvasW - totalW - margin);
    } else if (cfg.position === 'top_center') {
      y = margin;
    }

    for (let i = 0; i < active.length; i++) {
      const item = active[i];
      const pw = widths[i];
      const r = Math.min(12, Math.round(pillH * 0.36));
      ctx.save();
      ctx.globalAlpha = item.alpha;
      ctx.shadowColor = 'rgba(2, 6, 23, 0.48)';
      ctx.shadowBlur = 12;
      ctx.shadowOffsetY = 4;
      ctx.fillStyle = colors.bg;
      ctx.beginPath();
      ctx.roundRect(curX, y, pw, pillH, r);
      ctx.fill();
      ctx.shadowColor = 'transparent';
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = colors.border;
      ctx.stroke();
      ctx.fillStyle = colors.fg;
      ctx.fillText(item.event.label, curX + pw * 0.5, y + pillH * 0.5 + 0.5);
      ctx.restore();
      curX += pw + gap;
    }
    ctx.restore();
  }

  function syncPipToMs(ms: number): void {
    if (!pipVideoEl || !pipTrack || !pipVideoReady) return;
    const pipDurMs =
      pipVideoEl.duration && Number.isFinite(pipVideoEl.duration) && pipVideoEl.duration > 0
        ? pipVideoEl.duration * 1000
        : pipTrack.durationMs || totalSrcMs;
    const targetSec = Math.max(0, Math.min(pipDurMs, ms)) / 1000;
    if (Math.abs(pipVideoEl.currentTime - targetSec) > 0.08) {
      try {
        pipVideoEl.currentTime = targetSec;
      } catch {
        // ignore seek before ready
      }
    }
  }

  function patchPipTrack(partial: Partial<CameraPipTrackInfo>): void {
    if (!pipTrack) return;
    const next: CameraPipTrackInfo = {
      ...pipTrack,
      ...partial,
    };
    pipTrack = next;
    scheduleMutateRender();

    if (pipPersistTimer) clearTimeout(pipPersistTimer);
    pipPersistTimer = setTimeout(() => {
      pipPersistTimer = null;
      if (viewDisposed || !pipTrack) return;
      void updateCameraPipTrack({
        videoPath: session?.videoPath ?? pipTrack.videoPath,
        enabled: pipTrack.enabled,
        corner: pipTrack.corner,
        scale: pipTrack.scale,
        shape: pipTrack.shape,
        mirrored: pipTrack.mirrored,
        hiddenSegmentIds: pipTrack.hiddenSegmentIds,
        hiddenRanges: pipTrack.hiddenRanges,
      }).catch(() => {});
    }, 220);
  }

  function togglePipHiddenForSegment(segId: string): void {
    if (!pipTrack) return;
    const exists = pipTrack.hiddenSegmentIds.includes(segId);
    const nextIds = exists
      ? pipTrack.hiddenSegmentIds.filter((id) => id !== segId)
      : [...pipTrack.hiddenSegmentIds, segId];
    patchPipTrack({ hiddenSegmentIds: nextIds });
    statusMsg = exists ? '已在该片段恢复显示摄像头画中画' : '已在该片段隐藏摄像头画中画';
  }

  async function handleImportPipVideoFile(e: Event): Promise<void> {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || !session) return;
    importingPipClip = true;
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => {
          if (typeof reader.result === 'string') resolve(reader.result);
          else reject(new Error('读取画中画视频文件失败'));
        };
        reader.onerror = () => reject(reader.error ?? new Error('读取文件出错'));
        reader.readAsDataURL(file);
      });
      const saved = await saveCameraPipSidecar({
        videoPath: session.videoPath,
        webmBase64: dataUrl,
        corner: pipTrack?.corner ?? 'bottom_left',
        scale: pipTrack?.scale ?? 1.0,
        shape: pipTrack?.shape ?? 'circle',
        mirrored: pipTrack?.mirrored ?? false,
        durationMs: totalSrcMs,
      });
      pipVideoReady = false;
      pipTrack = saved;
      inspectorTab = 'pip';
      statusMsg = '已载入摄像头画中画轨道，可自由调节四角位置、缩放比例与分段隐藏';
      scheduleMutateRender();
    } catch (err) {
      statusMsg = `导入摄像头画中画视频失败：${errText(err)}`;
    } finally {
      importingPipClip = false;
    }
  }

  async function buildCameraPipExportStamps(
    proj: VideoStudioProject,
    resPreset: StudioExportResolution
  ): Promise<StudioOverlayStamp[]> {
    if (
      !pipTrack ||
      !pipTrack.enabled ||
      !pipVideoEl ||
      !pipVideoReady ||
      pipVideoEl.videoWidth <= 0
    ) {
      return [];
    }
    const hasMainFrame =
      videoEl && !videoFallbackToCover && videoEl.readyState >= 2 && videoEl.videoWidth > 0;
    const sw = hasMainFrame ? videoEl!.videoWidth : proj.sourceWidth || session?.width || 1920;
    const sh = hasMainFrame ? videoEl!.videoHeight : proj.sourceHeight || session?.height || 1080;
    const exportLayout = computeStudioCanvasLayout(sw, sh, proj.background, resPreset);
    const rect = computePipOverlayRect(
      exportLayout.canvasWidth,
      exportLayout.canvasHeight,
      pipTrack
    );
    const pad = Math.max(8, Math.round(Math.min(rect.width, rect.height) * 0.14));
    const boxX = Math.max(0, rect.x - pad);
    const boxY = Math.max(0, rect.y - pad);
    const boxW = Math.min(exportLayout.canvasWidth - boxX, rect.width + pad * 2);
    const boxH = Math.min(exportLayout.canvasHeight - boxY, rect.height + pad * 2);

    const visibleSegs = proj.segments.filter(
      (s) => !s.deleted && !pipTrack!.hiddenSegmentIds.includes(s.id) && s.endMs > s.startMs
    );
    if (visibleSegs.length === 0) return [];

    const totalVisibleSpanMs = visibleSegs.reduce((acc, s) => acc + (s.endMs - s.startMs), 0);
    const stepMs = Math.max(250, Math.ceil(totalVisibleSpanMs / 72));
    const stampCanvas = document.createElement('canvas');
    stampCanvas.width = Math.max(4, boxW);
    stampCanvas.height = Math.max(4, boxH);
    const sctx = stampCanvas.getContext('2d');
    if (!sctx) return [];

    const wasPlaying = isPlaying;
    if (wasPlaying && videoEl) {
      videoEl.pause();
    }
    pipVideoEl.pause();
    const prevTime = pipVideoEl.currentTime;
    const pipDurSec =
      pipVideoEl.duration && Number.isFinite(pipVideoEl.duration) && pipVideoEl.duration > 0
        ? pipVideoEl.duration
        : totalSrcMs / 1000;

    const outStamps: StudioOverlayStamp[] = [];
    const seekPip = (sec: number): Promise<void> =>
      new Promise((resolve) => {
        if (!pipVideoEl) {
          resolve();
          return;
        }
        const clamped = Math.max(0, Math.min(Math.max(0, pipDurSec - 0.02), sec));
        if (Math.abs(pipVideoEl.currentTime - clamped) < 0.03) {
          resolve();
          return;
        }
        let done = false;
        const finish = (): void => {
          if (done) return;
          done = true;
          pipVideoEl?.removeEventListener('seeked', finish);
          resolve();
        };
        const timer = setTimeout(finish, 180);
        pipVideoEl.addEventListener(
          'seeked',
          () => {
            clearTimeout(timer);
            finish();
          },
          { once: true }
        );
        try {
          pipVideoEl.currentTime = clamped;
        } catch {
          clearTimeout(timer);
          finish();
        }
      });

    try {
      let idx = 0;
      for (const seg of visibleSegs) {
        let t = seg.startMs;
        while (t < seg.endMs) {
          const nextT = Math.min(seg.endMs, t + stepMs);
          const midMs = (t + nextT) * 0.5;
          if (!pipTrack.hiddenRanges.some((r) => midMs >= r.startMs && midMs <= r.endMs)) {
            await seekPip(midMs / 1000);
            sctx.clearRect(0, 0, stampCanvas.width, stampCanvas.height);
            drawShapedPipOnContext(
              sctx,
              pipVideoEl,
              rect.x - boxX,
              rect.y - boxY,
              rect.width,
              rect.height,
              pipTrack
            );
            const b64 = stampCanvas.toDataURL('image/png').split(',')[1] || '';
            if (b64) {
              outStamps.push({
                id: `pip_${idx}`,
                startMs: Math.round(t),
                endMs: Math.round(nextT),
                x: boxX,
                y: boxY,
                width: stampCanvas.width,
                height: stampCanvas.height,
                pngBase64: b64,
              });
              idx += 1;
            }
          }
          t = nextT;
        }
      }
    } finally {
      stampCanvas.width = 0;
      stampCanvas.height = 0;
      try {
        pipVideoEl.currentTime = prevTime;
      } catch {
        // ignore
      }
    }
    return outStamps;
  }

  function renderOnce(): void {
    if (!canvasEl || !project || !previewStudioMode) return;
    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;
    const hasVideoFrame =
      videoEl && !videoFallbackToCover && videoEl.readyState >= 2 && videoEl.videoWidth > 0;
    const mediaSrc = hasVideoFrame ? videoEl : coverImgEl;
    const sw = hasVideoFrame ? videoEl!.videoWidth : project.sourceWidth || session?.width || 1920;
    const sh = hasVideoFrame
      ? videoEl!.videoHeight
      : project.sourceHeight || session?.height || 1080;
    lastCanvasLayout = renderStudioPreviewFrame(
      ctx,
      mediaSrc,
      sw,
      sh,
      project,
      currentSrcMs,
      '720p'
    );
    if (lastCanvasLayout) {
      drawDirectionalCursorMotionBlur(ctx, lastCanvasLayout, project, currentSrcMs);
      if (
        pipTrack &&
        pipVideoReady &&
        pipVideoEl &&
        pipVideoEl.readyState >= 2 &&
        isPipVisibleAtSrcMs(pipTrack, project, currentSrcMs)
      ) {
        const pipRect = computePipOverlayRect(
          lastCanvasLayout.canvasWidth,
          lastCanvasLayout.canvasHeight,
          pipTrack
        );
        drawShapedPipOnContext(
          ctx,
          pipVideoEl,
          pipRect.x,
          pipRect.y,
          pipRect.width,
          pipRect.height,
          pipTrack
        );
      }
      drawKeystrokeHudPillsOnCanvas(
        ctx,
        lastCanvasLayout.canvasWidth,
        lastCanvasLayout.canvasHeight,
        keystrokeHud,
        keystrokeEvents,
        currentSrcMs
      );
    }
  }

  async function loadProjectForSession(next: VideoExportSession | null): Promise<void> {
    const seq = ++projectLoadSeq;
    videoFallbackToCover = false;
    isPlaying = false;
    currentSrcMs = 0;
    sopMarksSec = [];
    lastExportedUrl = '';
    lastExportedFilePath = '';
    silenceEnvelopeDb = [];
    lastSilenceStats = null;
    selectedSegId = null;
    selectedZoomId = null;
    selectedAnnId = null;
    selectedCueId = null;
    selectedKeyIdx = null;
    keystrokeHud = createDefaultKeystrokeHudConfig();
    keystrokeEvents = [];
    dualAudioMix = createDefaultDualAudioMixConfig();
    pipTrack = null;
    pipVideoReady = false;
    if (!next) {
      project = null;
      return;
    }
    detectedDurationMs = Math.max(500, next.durationMs || 1000);
    durationKnownAtInit = Boolean(next.durationMs && next.durationMs > 0);
    const initSec = detectedDurationMs / 1000;
    const initSeg = clampVideoSegment(0, Math.min(8, initSec), initSec, 0.5, 15);
    segStartSec = initSeg.startSec;
    segEndSec = initSeg.endSec;
    if (next.coverFrameId) {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => {
        if (seq !== projectLoadSeq || viewDisposed) return;
        coverImgEl = img;
        renderOnce();
      };
      img.src = frameUrl(next.coverFrameId);
    }
    try {
      const [loaded, loadedPip, loadedKeys] = await Promise.all([
        loadVideoStudioProject(next.videoPath),
        loadCameraPipSidecar(next.videoPath).catch(() => null),
        loadStudioKeystrokeTrack(next.videoPath).catch(() => null),
      ]);
      if (seq !== projectLoadSeq || viewDisposed) return;
      project = loaded;
      pipTrack = loadedPip;
      if (loadedKeys) {
        keystrokeHud = loadedKeys.config;
        keystrokeEvents = loadedKeys.events;
      }
      detectedDurationMs = Math.max(500, loaded.durationMs || next.durationMs || 1000);
      selectedSegId = loaded.segments[0]?.id ?? null;
      selectedZoomId = loaded.zoomSegments[0]?.id ?? null;
      renderOnce();
    } catch (err) {
      if (seq !== projectLoadSeq || viewDisposed) return;
      statusMsg = `初始化演播室工程失败：${errText(err)}`;
    }
  }

  let playbackRafId = 0;
  let viewDisposed = false;

  function stopPlaybackLoop(): void {
    if (playbackRafId) {
      cancelAnimationFrame(playbackRafId);
      playbackRafId = 0;
    }
  }

  function startPlaybackLoop(): void {
    if (viewDisposed || playbackRafId) return;
    const tick = (): void => {
      playbackRafId = 0;
      if (viewDisposed) return;
      if (!videoEl || videoFallbackToCover || !project || videoEl.paused || videoEl.ended) {
        return;
      }
      const ms = Math.round(videoEl.currentTime * 1000);
      const active = timelineMapper.sourceToOutput(ms);
      if (!active) {
        const nextActive = timelineMapper.nextActiveSourceMs(ms);
        if (nextActive && nextActive.srcMs < totalSrcMs - 40) {
          videoEl.currentTime = nextActive.srcMs / 1000;
          currentSrcMs = nextActive.srcMs;
          syncPipToMs(nextActive.srcMs);
        } else {
          videoEl.pause();
          pipVideoEl?.pause();
          isPlaying = false;
          renderOnce();
          return;
        }
      } else {
        currentSrcMs = ms;
        const targetRate = Math.min(8, Math.max(0.25, active.speed));
        if (Math.abs(videoEl.playbackRate - targetRate) > 0.02) {
          videoEl.playbackRate = targetRate;
        }
        if (pipVideoEl && pipTrack && pipVideoReady) {
          if (Math.abs(pipVideoEl.playbackRate - targetRate) > 0.02) {
            pipVideoEl.playbackRate = targetRate;
          }
          if (pipVideoEl.paused) {
            void pipVideoEl.play().catch(() => {});
          }
          syncPipToMs(ms);
        }
        const shouldMute = project.audio.muted || active.muted || project.audio.gain <= 0.01;
        if (videoEl.muted !== shouldMute) {
          videoEl.muted = shouldMute;
        }
        const targetVol = Math.min(1, Math.max(0, project.audio.gain));
        if (Math.abs(videoEl.volume - targetVol) > 0.02) {
          videoEl.volume = targetVol;
        }
      }
      renderOnce();
      playbackRafId = requestAnimationFrame(tick);
    };
    playbackRafId = requestAnimationFrame(tick);
  }

  onMount(() => {
    let disposed = false;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    viewDisposed = false;
    const unlisteners: Array<() => void> = [];

    const refresh = async (allowRetry = true): Promise<void> => {
      if (disposed) return;
      loadingSession = !session;
      sessionLoadError = '';
      try {
        const [s, e, f] = await Promise.all([
          getActiveVideoExport(),
          getEntitlementStatus(),
          getFfmpegPluginStatus(),
        ]);
        if (disposed) return;
        const changed = s?.videoPath !== session?.videoPath;
        session = s;
        entitlement = e;
        ffmpegStatus = f;
        if (changed) {
          await loadProjectForSession(s);
        }
        if (!s && allowRetry) {
          if (retryTimer) clearTimeout(retryTimer);
          retryTimer = setTimeout(() => {
            retryTimer = null;
            if (!disposed && !session) {
              void refresh(false);
            }
          }, 260);
        }
      } catch (err) {
        if (!disposed) {
          sessionLoadError = `加载视频工作台失败：${errText(err)}`;
        }
      } finally {
        if (!disposed) {
          loadingSession = false;
        }
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const subs = await Promise.all([
        subscribeEvent('video-preview-updated', () => {
          if (!disposed) void refresh();
        }),
        subscribeEvent('entitlement-updated', async () => {
          if (!disposed) entitlement = await getEntitlementStatus();
        }),
        subscribeEvent('ffmpeg-status-updated', async () => {
          if (!disposed) ffmpegStatus = await getFfmpegPluginStatus();
        }),
        subscribeEvent<StudioExportProgress>('studio-export-progress', (prog) => {
          if (!disposed && prog) {
            exportProgress = prog;
          }
        }),
        subscribeEvent<CameraPipTrackInfo>('camera-pip-sidecar-updated', async (updatedPip) => {
          if (disposed || !session) return;
          if (updatedPip && (!updatedPip.videoPath || updatedPip.videoPath === session.videoPath)) {
            pipVideoReady = false;
            pipTrack = updatedPip;
            scheduleMutateRender();
          } else {
            const reloaded = await loadCameraPipSidecar(session.videoPath).catch(() => null);
            if (!disposed && reloaded) {
              pipVideoReady = false;
              pipTrack = reloaded;
              scheduleMutateRender();
            }
          }
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      viewDisposed = true;
      stopPlaybackLoop();
      if (mutateRenderRafId) {
        cancelAnimationFrame(mutateRenderRafId);
        mutateRenderRafId = 0;
      }
      if (retryTimer) {
        clearTimeout(retryTimer);
        retryTimer = null;
      }
      if (pipPersistTimer) {
        clearTimeout(pipPersistTimer);
        pipPersistTimer = null;
      }
      if (keystrokePersistTimer) {
        clearTimeout(keystrokePersistTimer);
        keystrokePersistTimer = null;
      }
      if (pipVideoEl) {
        pipVideoEl.pause();
        pipVideoEl.removeAttribute('src');
        pipVideoEl.load();
      }
      if (videoEl) {
        videoEl.pause();
        videoEl.removeAttribute('src');
        videoEl.load();
      }
      for (const fn of unlisteners) fn();
      if (isPlayerFullscreen && isTauriRuntime() && !wasWinFullscreen) {
        void getCurrentWindow()
          .setFullscreen(false)
          .catch(() => {});
      }
    };
  });

  function seekToSrcMs(ms: number): void {
    const clamped = Math.max(0, Math.min(totalSrcMs, Math.round(ms)));
    currentSrcMs = clamped;
    if (videoEl) {
      videoEl.currentTime = clamped / 1000;
    }
    syncPipToMs(clamped);
    renderOnce();
  }

  function togglePlayPause(): void {
    if (!videoEl) return;
    if (videoEl.paused || videoEl.ended) {
      const next = timelineMapper.nextActiveSourceMs(currentSrcMs);
      if (!next || currentSrcMs >= totalSrcMs - 80) {
        const first = timelineMapper.outputToSource(0);
        if (first) seekToSrcMs(first.srcMs);
      } else if (next.srcMs !== currentSrcMs) {
        seekToSrcMs(next.srcMs);
      }
      void videoEl.play().catch(() => {});
    } else {
      videoEl.pause();
    }
  }

  function handleCanvasClick(e: MouseEvent): void {
    if (!canvasEl || !project || !lastCanvasLayout) return;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const cx = ((e.clientX - rect.left) / rect.width) * canvasEl.width;
    const cy = ((e.clientY - rect.top) / rect.height) * canvasEl.height;
    const nx = Math.max(
      0.05,
      Math.min(0.95, (cx - lastCanvasLayout.videoX) / lastCanvasLayout.videoWidth)
    );
    const ny = Math.max(
      0.05,
      Math.min(0.95, (cy - lastCanvasLayout.videoY) / lastCanvasLayout.videoHeight)
    );

    if (selectedZoom) {
      mutateProject((p) => ({
        ...p,
        zoomSegments: p.zoomSegments.map((z) =>
          z.id === selectedZoom.id ? { ...z, focusX: nx, focusY: ny, autoFollow: false } : z
        ),
      }));
      statusMsg = `已将缩放聚焦点设至 (${Math.round(nx * 100)}%, ${Math.round(ny * 100)}%)`;
      return;
    }

    if (selectedAnn && (selectedAnn.kind === 'step_badge' || selectedAnn.kind === 'text')) {
      mutateProject((p) => ({
        ...p,
        annotations: p.annotations.map((a) =>
          a.id === selectedAnn.id ? { ...a, x: nx, y: ny, x2: nx, y2: ny } : a
        ),
      }));
      statusMsg = '已移动标注落点位置';
    }
  }

  function handleSplitAtPlayhead(): void {
    if (!project) return;
    const nextSegs = splitClipSegmentsAtMs(project.segments, currentSrcMs, 250);
    if (nextSegs.length === project.segments.length) {
      statusMsg = '请将播放头移至片段内部（距两端至少 0.3 秒）再分割';
      return;
    }
    mutateProject((p) => ({ ...p, segments: nextSegs }));
    statusMsg = `已在 ${formatMsPrecise(currentSrcMs)} 处分割片段（共 ${nextSegs.length} 段）`;
  }

  function handleToggleSegmentDeleted(segId: string): void {
    if (!project) return;
    const keptCount = project.segments.filter((s) => !s.deleted).length;
    const target = project.segments.find((s) => s.id === segId);
    if (target && !target.deleted && keptCount <= 1) {
      statusMsg = '至少需要保留 1 个有效视频片段';
      return;
    }
    mutateProject((p) => ({
      ...p,
      segments: p.segments.map((s) => (s.id === segId ? { ...s, deleted: !s.deleted } : s)),
    }));
  }

  function handleSegmentSpeed(segId: string, speed: number): void {
    mutateProject((p) => ({
      ...p,
      segments: p.segments.map((s) => (s.id === segId ? { ...s, speed } : s)),
    }));
  }

  function handleToggleSegmentMuted(segId: string): void {
    mutateProject((p) => ({
      ...p,
      segments: p.segments.map((s) => (s.id === segId ? { ...s, muted: !s.muted } : s)),
    }));
  }

  function handleAddZoomAtPlayhead(): void {
    if (!project) return;
    const z = createDefaultStudioZoom(currentSrcMs, totalSrcMs, autoZoomMaxScale);
    mutateProject((p) => ({
      ...p,
      zoomSegments: [...p.zoomSegments, z].sort((a, b) => a.startMs - b.startMs),
    }));
    selectedZoomId = z.id;
    inspectorTab = 'camera';
  }

  async function handleGenerateBezierCursorZooms(): Promise<void> {
    if (!project || generatingBezierZooms) return;
    generatingBezierZooms = true;
    try {
      let zooms: StudioZoomSegment[] = [];
      if (isTauriRuntime()) {
        zooms = await invoke<StudioZoomSegment[]>('generate_cursor_auto_zooms', {
          videoPath: session?.videoPath ?? project.videoPath,
          project,
          maxZoom: autoZoomMaxScale,
          sensitivity: autoZoomSensitivity,
        });
      } else {
        zooms = await generateStudioAutoZooms(project, autoZoomMaxScale);
      }
      if (zooms.length === 0) {
        statusMsg =
          '未检测到足够的鼠标点击或停留焦点（可调高停留灵敏度，或点击「+ 缩放」手动添加）';
        return;
      }
      mutateProject((p) => ({
        ...p,
        zoomSegments: zooms,
      }));
      selectedZoomId = zooms[0]?.id ?? null;
      inspectorTab = 'camera';
      statusMsg = `已根据光标移动与点击轨迹生成 ${zooms.length} 段平滑曲线运镜缩放`;
    } catch (err) {
      statusMsg = `智能轨迹缩放生成失败：${errText(err)}`;
    } finally {
      generatingBezierZooms = false;
    }
  }

  async function handleAutoCutSilences(): Promise<void> {
    if (!project || !session || analyzingSilence) return;
    if (!isTauriRuntime()) {
      statusMsg = '请在桌面客户端环境中使用一键静音剪除';
      return;
    }
    analyzingSilence = true;
    statusMsg = '正在分析音轨能量包络并识别静音停顿…';
    try {
      const res = await invoke<SilenceAutoCutResp>('auto_cut_video_silences', {
        videoPath: session.videoPath,
        thresholdDb: silenceThresholdDb,
        minSilenceMs: silenceMinMs,
        padMs: silencePadMs,
      });
      silenceEnvelopeDb = Array.isArray(res.envelopeDb) ? res.envelopeDb : [];
      lastSilenceStats = {
        removedCount: res.removedCount,
        removedSilenceMs: res.removedSilenceMs,
      };
      if (res.removedCount === 0) {
        statusMsg = '未发现超过设定时长的静音停顿，原片节奏已很紧凑（可适当调高静音阈值再试）';
        return;
      }
      mutateProject((p) => ({
        ...p,
        segments: res.segments,
      }));
      selectedSegId = res.segments.find((s) => !s.deleted)?.id ?? res.segments[0]?.id ?? null;
      const savedSec = (res.removedSilenceMs / 1000).toFixed(1);
      statusMsg = `已智能剪除 ${res.removedCount} 处静音空白（精简 ${savedSec} 秒，时间轴点击灰条可随时单独恢复）`;
    } catch (err) {
      statusMsg = `智能静音剪除未完成：${errText(err)}`;
    } finally {
      analyzingSilence = false;
    }
  }

  function handleRestoreAllSegments(): void {
    if (!project) return;
    mutateProject((p) => ({
      ...p,
      segments: [
        {
          id: 'seg_full_restored',
          startMs: 0,
          endMs: totalSrcMs,
          speed: 1,
          muted: false,
          deleted: false,
        },
      ],
    }));
    lastSilenceStats = null;
    selectedSegId = 'seg_full_restored';
    statusMsg = '已恢复完整未删减视频片段';
  }

  function handleAddAnnotation(kind: StudioAnnotationKind): void {
    if (!project) return;
    const nextStep = project.annotations.filter((a) => a.kind === 'step_badge').length + 1;
    const ann = createDefaultStudioAnnotation(kind, currentSrcMs, totalSrcMs, nextStep);
    mutateProject((p) => ({ ...p, annotations: [...p.annotations, ann] }));
    selectedAnnId = ann.id;
    inspectorTab = 'annotate';
  }

  function handleAddCaptionAtPlayhead(): void {
    if (!project) return;
    const startMs = Math.round(currentSrcMs);
    const endMs = Math.min(totalSrcMs, startMs + 2500);
    const cue: StudioCaptionCue = {
      id: `cap_${Date.now()}`,
      startMs,
      endMs: Math.max(startMs + 400, endMs),
      text: '输入字幕内容',
    };
    mutateProject((p) => ({
      ...p,
      captions: {
        ...p.captions,
        enabled: true,
        cues: [...p.captions.cues, cue].sort((a, b) => a.startMs - b.startMs),
      },
    }));
    selectedCueId = cue.id;
    inspectorTab = 'annotate';
  }

  async function handleImportSrt(): Promise<void> {
    if (!project || !srtDraft.trim()) return;
    try {
      const cues = await importSrtCaptions(srtDraft);
      if (cues.length === 0) {
        statusMsg =
          '未能识别有效 SRT/VTT 字幕条目，请检查时间码格式（如 00:00:01,000 --> 00:00:03,500）';
        return;
      }
      mutateProject((p) => ({
        ...p,
        captions: { ...p.captions, enabled: true, cues },
      }));
      selectedCueId = cues[0]?.id ?? null;
      showSrtModal = false;
      srtDraft = '';
      statusMsg = `已成功导入 ${cues.length} 条时间轴字幕`;
    } catch (err) {
      statusMsg = `导入字幕失败：${errText(err)}`;
    }
  }

  async function handleExportSrt(): Promise<void> {
    if (!project || project.captions.cues.length === 0) {
      statusMsg = '当前字幕轨为空，请先添加或导入字幕';
      return;
    }
    try {
      const srt = await exportSrtCaptions(project.captions.cues);
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'captions'),
        'srt',
        'SRT 字幕文件'
      );
      if (targetPath === null) return;
      const saved = await saveTextFile(srt, targetPath, 'captions');
      statusMsg = saved ? `SRT 字幕已导出：${saved}` : 'SRT 字幕已复制';
    } catch (err) {
      statusMsg = `导出字幕失败：${errText(err)}`;
    }
  }

  async function handleSaveProject(): Promise<void> {
    if (!project || savingProject) return;
    savingProject = true;
    try {
      await saveVideoStudioProject(project);
      statusMsg = '演播室非破坏工程已保存（下次打开该录屏可继续无缝精编）';
    } catch (err) {
      statusMsg = `保存工程失败：${errText(err)}`;
    } finally {
      savingProject = false;
    }
  }

  async function handleExportStudio(): Promise<void> {
    if (!project || !session) return;
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    const ext = exportFormat === 'gif' ? 'gif' : 'mp4';
    const filterName = ext === 'gif' ? '演播室 GIF 动图' : '演播室高清 MP4';
    busyLabel = '正在硬件渲染演播室成片…';
    exportProgress = {
      percent: 2,
      stage: '正在准备画布与字幕图层…',
      currentFrame: 0,
      totalFrames: 1,
    };
    lastExportedUrl = '';
    try {
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'studio'),
        ext,
        filterName
      );
      if (targetPath === null) {
        busyLabel = '';
        exportProgress = null;
        return;
      }
      const resTarget = exportFormat === 'gif' ? '720p' : exportResolution;
      const baseStamps = renderStudioOverlayStampsForExport(project, resTarget);
      const useDualStreamPipeline = Boolean(
        (pipTrack && pipTrack.enabled) ||
          dualAudioMix.voiceDuckingEnabled ||
          dualAudioMix.muteSystemAudio ||
          dualAudioMix.muteCameraMic ||
          Math.abs(dualAudioMix.systemAudioGain - 1.0) > 0.01 ||
          Math.abs(dualAudioMix.cameraMicGain - 1.0) > 0.01 ||
          (keystrokeHud.enabled && keystrokeEvents.length > 0)
      );

      if (useDualStreamPipeline) {
        if (session) {
          await saveStudioKeystrokeTrack(session.videoPath, keystrokeHud, keystrokeEvents).catch(
            () => {}
          );
        }
        const dualRes = await exportStudioDualStreamVideo({
          studioRequest: {
            project,
            format: exportFormat,
            resolution: exportFormat === 'gif' ? '720p' : exportResolution,
            fps: exportFormat === 'gif' ? Math.min(15, exportFps) : exportFps,
            targetPath: targetPath ?? null,
            uploadAfter: exportUploadAfter,
            overlayStamps: baseStamps,
          },
          pipConfig: {
            enabled: Boolean(pipTrack && pipTrack.enabled),
            pipVideoPath: pipTrack?.pipVideoPath ?? null,
            corner: pipTrack?.corner ?? 'bottom_right',
            shape: pipTrack?.shape ?? 'circle',
            scale: pipTrack?.scale ?? 1.0,
            mirrored: pipTrack?.mirrored ?? true,
            shadowStrength: pipShadowStrength,
            speakerPulseEnabled: pipSpeakerPulseEnabled,
            hiddenSegmentIds: pipTrack?.hiddenSegmentIds ?? [],
            hiddenRanges: (pipTrack?.hiddenRanges ?? []).map((r) => ({
              startMs: r.startMs,
              endMs: r.endMs,
            })),
          },
          audioMix: dualAudioMix,
          keystrokeHud,
          keystrokes: keystrokeEvents,
        });
        lastExportedFilePath = dualRes.outputPath || '';
        lastExportedUrl = dualRes.uploadedUrl || '';
        const tags: string[] = [];
        if (dualRes.pipComposited) tags.push('双流画中画');
        if (dualRes.dualAudioMixed) tags.push('双音轨混音');
        if (dualRes.duckingApplied) tags.push('人声闪避');
        if (dualRes.keystrokeEventsRendered > 0) {
          tags.push(`${dualRes.keystrokeEventsRendered} 条按键提示`);
        }
        const tagSummary = tags.length > 0 ? ` [${tags.join(' · ')}]` : '';
        statusMsg = dualRes.uploadedUrl
          ? `双流成片已导出并上传云端${tagSummary}：${dualRes.uploadedUrl}`
          : `演播室成片已导出${tagSummary}（${dualRes.width}×${dualRes.height} · ${formatFileSize(dualRes.fileSizeBytes)}）：${dualRes.outputPath}`;
      } else {
        let pipStamps: StudioOverlayStamp[] = [];
        if (pipTrack && pipTrack.enabled && pipVideoReady) {
          exportProgress = {
            percent: 4,
            stage: '正在合成摄像头画中画轨道…',
            currentFrame: 0,
            totalFrames: 1,
          };
          pipStamps = await buildCameraPipExportStamps(project, resTarget);
        }
        const stamps = pipStamps.length > 0 ? [...baseStamps, ...pipStamps] : baseStamps;
        const res = await exportStudioVideo({
          project,
          format: exportFormat,
          resolution: exportFormat === 'gif' ? '720p' : exportResolution,
          fps: exportFormat === 'gif' ? Math.min(15, exportFps) : exportFps,
          targetPath: targetPath ?? null,
          uploadAfter: exportUploadAfter,
          overlayStamps: stamps,
        });
        lastExportedFilePath = res.outputPath || '';
        lastExportedUrl = res.uploadedUrl || '';
        statusMsg = res.uploadedUrl
          ? `成片已导出并上传云端（分享链接已复制）：${res.uploadedUrl}`
          : `演播室成片已导出（${res.width}×${res.height} · ${formatFileSize(res.fileSizeBytes)}）：${res.outputPath}`;
      }
    } catch (err) {
      statusMsg = `演播室导出失败：${errText(err)}`;
    } finally {
      busyLabel = '';
      exportProgress = null;
    }
  }

  async function handleExportRaw(): Promise<void> {
    busyLabel = '正在导出原始 MP4…';
    try {
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'video'),
        'mp4',
        'MP4 视频'
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const saved = await exportActiveVideoRaw(targetPath);
      statusMsg = saved ? `原始 MP4 已导出：${saved}` : '已取消导出';
    } catch (err) {
      statusMsg = `导出失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleExtractCurrentFrame(pinAfter: boolean): Promise<void> {
    if (!session) return;
    busyLabel = pinAfter ? '正在截取当前帧并置顶贴图…' : '正在保存当前帧 PNG…';
    try {
      let targetPath: string | undefined = undefined;
      if (!pinAfter) {
        const st = await getAppSettings();
        const picked = await resolveSaveTargetPath(
          st.autoSaveToDownloadDir,
          previewFilenameTemplate(st.filenameTemplate, 'cover'),
          'png',
          'PNG 高清帧'
        );
        if (picked === null) {
          busyLabel = '';
          return;
        }
        targetPath = picked;
      }
      const out = await extractVideoCoverAt({
        videoPath: session.videoPath,
        timeMs: Math.round(currentSrcMs),
        pinAfter,
        targetPath,
      });
      statusMsg = pinAfter
        ? `已将 ${formatMsPrecise(currentSrcMs)} 帧置顶贴图`
        : `当前帧已保存：${out}`;
    } catch (err) {
      statusMsg = `截取帧失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleQuickTranscode(
    profile: VideoTranscodeProfile,
    title: string
  ): Promise<void> {
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    busyLabel = `正在执行 ${title}…`;
    try {
      const st = await getAppSettings();
      const ext =
        profile === 'ffmpeg_webm_vp9' ? 'webm' : profile === 'ffmpeg_audio_mp3' ? 'mp3' : 'mp4';
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, profile),
        ext,
        ext.toUpperCase()
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const out = await transcodeActiveVideo(profile, targetPath);
      statusMsg = `${title} 已完成：${out}`;
    } catch (err) {
      statusMsg = `${title} 失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  function handleSegStartInput(e: Event & { currentTarget: HTMLInputElement }): void {
    const raw = Number(e.currentTarget.value);
    const maxSec = Math.max(1, totalSrcMs / 1000);
    const clamped = clampVideoSegment(Number.isFinite(raw) ? raw : 0, segEndSec, maxSec, 0.5, 15);
    segStartSec = clamped.startSec;
    segEndSec = clamped.endSec;
    e.currentTarget.value = String(segStartSec);
  }

  function handleSegEndInput(e: Event & { currentTarget: HTMLInputElement }): void {
    const raw = Number(e.currentTarget.value);
    const maxSec = Math.max(1, totalSrcMs / 1000);
    const clamped = clampVideoSegment(
      segStartSec,
      Number.isFinite(raw) ? raw : maxSec,
      maxSec,
      0.5,
      15
    );
    segStartSec = clamped.startSec;
    segEndSec = clamped.endSec;
    e.currentTarget.value = String(segEndSec);
  }

  async function handleQuickSegmentGif(): Promise<void> {
    if (!session) return;
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    const seg = clampVideoSegment(segStartSec, segEndSec, totalSrcMs / 1000, 0.5, 15);
    busyLabel = '正在导出快捷片段 GIF…';
    try {
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'gif_clip'),
        'gif',
        'GIF 动图'
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const out = await convertVideoSegmentToGif(
        {
          videoPath: session.videoPath,
          startSec: seg.startSec,
          endSec: seg.endSec,
          fps: st.gifFps || 10,
          maxWidthPx: 960,
        },
        targetPath
      );
      statusMsg = `快捷 GIF 已导出：${out}`;
    } catch (err) {
      statusMsg = `转 GIF 失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleExportVideoSop(): Promise<void> {
    if (!session) return;
    if (!isPro) {
      await openPaywall('guide_export', false);
      return;
    }
    const markerSecs = (project?.markers ?? []).map((m) => m.tMs / 1000);
    const fallbackSopCount = Math.min(6, Math.max(3, Math.ceil(totalSrcMs / 4000)));
    const chosenSecs: number[] =
      sopMarksSec.length > 0
        ? sopMarksSec
        : markerSecs.length > 0
          ? markerSecs.slice(0, 12)
          : Array.from({ length: fallbackSopCount }, (_, i) =>
              ((totalSrcMs / 1000) * (i + 0.5)) / fallbackSopCount
            );
    busyLabel = `正在截取 ${chosenSecs.length} 步关键帧生成 SOP 手册…`;
    try {
      const items = await extractVideoSopFrames({
        videoPath: session.videoPath,
        timestampsMs: chosenSecs.map((s) => Math.round(s * 1000)),
      });
      if (items.length === 0) throw new Error('未能提取有效关键帧');
      const st = await getAppSettings();
      const ext =
        sopFormat === 'markdown'
          ? 'md'
          : sopFormat === 'pdf'
            ? 'pdf'
            : sopFormat === 'long_image'
              ? 'png'
              : 'html';
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'sop_guide'),
        ext,
        'SOP 步骤手册'
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const res = await exportOperationGuide({
        title: sopTitle.trim() || '录屏操作步骤指南',
        subtitle: `由瞬贴演播室提取 ${items.length} 个操作关键帧生成`,
        format: sopFormat,
        steps: items.map((it, idx) => ({
          historyId: it.id,
          title: `步骤 ${idx + 1} · ${formatSecondsPrecise(chosenSecs[idx] ?? 0)}`,
          note: '',
        })),
        uploadImages: false,
        targetPath: targetPath ?? null,
      });
      statusMsg = `图文 SOP 手册已导出（${res.stepCount} 步）：${res.outputPath}`;
    } catch (err) {
      statusMsg = `导出 SOP 手册失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleAddVideoToShelf(): Promise<void> {
    if (!session) return;
    try {
      await addToStagingShelf({
        id: '',
        kind: 'video',
        title: `演播室录屏 (${session.width}×${session.height})`,
        previewText: session.videoPath,
        frameId: session.coverFrameId || '',
        filePath: session.videoPath,
        textContent: session.videoPath,
        createdAt: Date.now(),
      });
      statusMsg = '已放入中转暂存篮';
    } catch (err) {
      statusMsg = `加入暂存篮失败：${errText(err)}`;
    }
  }

  async function toggleFullscreen(): Promise<void> {
    if (isPlayerFullscreen) {
      isPlayerFullscreen = false;
      if (isTauriRuntime() && !wasWinFullscreen) {
        const win = getCurrentWindow();
        await win.setFullscreen(false).catch(() => {});
        if (wasWinMaximized) await win.maximize().catch(() => {});
      } else if (document.fullscreenElement) {
        await document.exitFullscreen().catch(() => {});
      }
    } else {
      isPlayerFullscreen = true;
      if (isTauriRuntime()) {
        const win = getCurrentWindow();
        wasWinFullscreen = await win.isFullscreen().catch(() => false);
        wasWinMaximized = await win.isMaximized().catch(() => false);
        if (!wasWinFullscreen) await win.setFullscreen(true).catch(() => {});
      } else if (!document.fullscreenElement) {
        await document.documentElement.requestFullscreen?.().catch(() => {});
      }
    }
  }

  async function handleClose(): Promise<void> {
    if (busyLabel) return;
    if (isPlayerFullscreen) await toggleFullscreen();
    if (project) {
      await saveVideoStudioProject(project).catch(() => {});
    }
    await closeVideoExportStudio();
  }

  function handleWindowKeydown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (showShareModal) return;
    if (e.key === 'Escape' && showSrtModal) {
      e.preventDefault();
      e.stopPropagation();
      showSrtModal = false;
      return;
    }
    const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') return;
    if (e.key === 'Escape' && isPlayerFullscreen) {
      e.preventDefault();
      void toggleFullscreen();
    } else if (e.key === ' ') {
      e.preventDefault();
      togglePlayPause();
    } else if (e.key.toLowerCase() === 's' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      handleSplitAtPlayhead();
    } else if (e.key.toLowerCase() === 'z' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      handleAddZoomAtPlayhead();
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      seekToSrcMs(currentSrcMs - 1000);
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      seekToSrcMs(currentSrcMs + 1000);
    }
  }

  function handleRulerClick(e: MouseEvent): void {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    seekToSrcMs(ratio * totalSrcMs);
  }

  function pct(ms: number): string {
    return `${Math.max(0, Math.min(100, (ms / totalSrcMs) * 100)).toFixed(2)}%`;
  }

  function widthPct(startMs: number, endMs: number): string {
    return `${Math.max(1.2, Math.min(100, ((endMs - startMs) / totalSrcMs) * 100)).toFixed(2)}%`;
  }

  function isTimeKeptBySegments(ms: number): boolean {
    if (!project) return true;
    const found = project.segments.find((s) => ms >= s.startMs && ms <= s.endMs);
    return found ? !found.deleted : true;
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div class="studio-shell" class:is-fullscreen={isPlayerFullscreen}>
  <!-- Top Studio Header -->
  {#if !isPlayerFullscreen}
    <header class="studio-top">
      <div class="brand-left">
        <span class="brand-badge"><Icon name="film" size={15} /></span>
        <div class="brand-copy">
          <strong>演播室多轨视频工作台</strong>
          {#if session}
            <span class="mono meta-line">
              {session.width}×{session.height} · 成片 {formatMsPrecise(totalOutMs)}（原片 {formatMsPrecise(totalSrcMs)}）· {formatFileSize(session.fileSizeBytes)}
              {#if project && project.telemetry.cursorSamples.length > 0}
                · 轨迹 {project.telemetry.cursorSamples.length} 点
              {/if}
              {#if project && project.telemetry.clicks.length > 0}
                · {project.telemetry.clicks.length} 次点击
              {/if}
              {#if project && project.markers.length > 0}
                · {project.markers.length} 个打点
              {/if}
            </span>
          {/if}
        </div>
      </div>

      <div class="top-actions">
        <div class="seg" role="group" aria-label="切换演播室预览与原始画面">
          <button
            type="button"
            class="seg-btn"
            class:active={previewStudioMode}
            aria-label="切换为演播室合成预览"
            onclick={() => {
              previewStudioMode = true;
              renderOnce();
            }}
          >
            演播室合成
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={!previewStudioMode}
            aria-label="切换为原始录屏画面"
            onclick={() => (previewStudioMode = false)}
          >
            原始视频
          </button>
        </div>

        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={Boolean(busyLabel) || !session}
          title="生成 fwpt.cn 免配置云闪传短链与画面空间打点批注页"
          aria-label="一键生成云端分享短链"
          onclick={() => (showShareModal = true)}
        >
          <Icon name="cloud" size={13} />
          云闪传短链
        </button>

        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={savingProject || !project}
          aria-label="保存演播室非破坏编辑工程"
          onclick={() => void handleSaveProject()}
        >
          <Icon name="save" size={13} />
          {savingProject ? '保存中…' : '保存工程'}
        </button>

        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={Boolean(busyLabel) || !project}
          aria-label="一键导出高清演播室成片"
          onclick={() => {
            inspectorTab = 'export';
            void handleExportStudio();
          }}
        >
          <Icon name="download" size={13} />
          导出成片
        </button>

        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="关闭演播室视频工作台"
          onclick={() => void handleClose()}
        >
          <Icon name="x" size={14} />
        </button>
      </div>
    </header>
  {/if}

  {#if !session}
    <div class="empty-stage">
      {#if loadingSession}
        <Icon name="loader" size={28} />
        <p>正在载入录屏视频与演播室工程…</p>
      {:else if sessionLoadError}
        <Icon name="alert-triangle" size={28} />
        <p>{sessionLoadError}</p>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          aria-label="重新加载当前录屏视频会话"
          onclick={async () => {
            loadingSession = true;
            sessionLoadError = '';
            try {
              const s = await getActiveVideoExport();
              session = s;
              if (s) await loadProjectForSession(s);
            } catch (err) {
              sessionLoadError = `加载视频工作台失败：${errText(err)}`;
            } finally {
              loadingSession = false;
            }
          }}
        >
          重新加载
        </button>
      {:else}
        <Icon name="video" size={32} />
        <p>当前没有打开的视频会话，请先完成一次录屏或在历史记录中选择视频进入演播室。</p>
      {/if}
    </div>
  {:else}
    <div class="workspace-grid">
      <!-- Left: Live Stage + Multi-Track Timeline -->
      <main class="stage-column">
        <div class="canvas-stage">
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            bind:this={videoEl}
            class="raw-video"
            class:hidden-src={previewStudioMode}
            src={videoStreamSrc}
            playsinline
            preload="auto"
            onloadedmetadata={() => {
              if (videoEl && Number.isFinite(videoEl.duration) && videoEl.duration > 0) {
                const durMs = Math.round(videoEl.duration * 1000);
                detectedDurationMs = durMs;
                if (!durationKnownAtInit) {
                  durationKnownAtInit = true;
                  const clamped = clampVideoSegment(
                    0,
                    Math.min(8, durMs / 1000),
                    durMs / 1000,
                    0.5,
                    15
                  );
                  segStartSec = clamped.startSec;
                  segEndSec = clamped.endSec;
                }
                if (project && project.durationMs < durMs) {
                  project = { ...project, durationMs: durMs };
                }
              }
              renderOnce();
            }}
            onplay={() => {
              isPlaying = true;
              if (pipVideoEl && pipTrack && pipVideoReady) {
                syncPipToMs(currentSrcMs);
                void pipVideoEl.play().catch(() => {});
              }
              startPlaybackLoop();
            }}
            onpause={() => {
              isPlaying = false;
              pipVideoEl?.pause();
              stopPlaybackLoop();
              renderOnce();
            }}
            onended={() => {
              isPlaying = false;
              pipVideoEl?.pause();
              stopPlaybackLoop();
              renderOnce();
            }}
            onseeked={() => {
              syncPipToMs(currentSrcMs);
              renderOnce();
            }}
            onerror={() => {
              videoFallbackToCover = true;
              renderOnce();
            }}
          ></video>

          {#if pipStreamSrc}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              bind:this={pipVideoEl}
              class="hidden-src"
              src={pipStreamSrc}
              muted
              playsinline
              preload="auto"
              onloadeddata={() => {
                pipVideoReady = true;
                syncPipToMs(currentSrcMs);
                renderOnce();
              }}
              onerror={() => {
                pipVideoReady = false;
              }}
            ></video>
          {/if}

          <input
            bind:this={pipFileInputEl}
            type="file"
            accept="video/webm,video/mp4"
            class="hidden-src"
            aria-label="选择本地摄像头画中画视频文件"
            onchange={(e) => void handleImportPipVideoFile(e)}
          />

          {#if previewStudioMode}
            <canvas
              bind:this={canvasEl}
              class="studio-canvas"
              class:pick-focus={Boolean(selectedZoom)}
              title={selectedZoom
                ? '点击画面任意位置即可设置当前缩放片段的聚焦中心'
                : '演播室实时合成画布'}
              onclick={handleCanvasClick}
            ></canvas>
          {/if}

          {#if isPlayerFullscreen}
            <button
              type="button"
              class="fs-exit-btn"
              aria-label="退出全屏预览"
              onclick={() => void toggleFullscreen()}
            >
              <Icon name="minimize" size={14} />
              退出全屏 (Esc)
            </button>
          {/if}
        </div>

        <!-- Transport & Quick Edit Bar -->
        <div class="transport-bar">
          <div class="transport-left">
            <button
              type="button"
              class="icon-pill primary"
              aria-label={isPlaying ? '暂停播放' : '开始播放预览'}
              onclick={togglePlayPause}
            >
              <Icon name={isPlaying ? 'pause' : 'play'} size={14} />
            </button>
            <span
              class="mono time-readout"
              title={`成片进度 ${formatMsPrecise(currentOutMs)} / ${formatMsPrecise(totalOutMs)}`}
            >
              {formatMsPrecise(currentSrcMs)} / {formatMsPrecise(totalSrcMs)}
            </span>
          </div>

          <div class="transport-tools">
            <button
              type="button"
              class="tool-chip accent"
              disabled={generatingBezierZooms}
              title="根据录屏光标移动与点击热点一键生成平滑曲线运镜缩放与光标动态模糊"
              aria-label="一键生成智能轨迹平滑缩放"
              onclick={() => void handleGenerateBezierCursorZooms()}
            >
              <Icon name="sparkles" size={13} />
              {generatingBezierZooms ? '生成运镜…' : '智能轨迹缩放'}
            </button>
            <button
              type="button"
              class="tool-chip accent"
              disabled={analyzingSilence || !session.hasAudio}
              title="自动分析音轨能量包络，一键剪除长静音空白并保留自然呼吸停顿"
              aria-label="一键智能剪除静音片段"
              onclick={() => void handleAutoCutSilences()}
            >
              <Icon name="volume-2" size={13} />
              {analyzingSilence ? '分析音轨…' : '剪除静音'}
            </button>
            <button
              type="button"
              class="tool-chip"
              title="在播放头位置分割视频片段（快捷键 S）"
              aria-label="在当前播放头分割视频片段"
              onclick={handleSplitAtPlayhead}
            >
              <Icon name="scissors" size={13} />
              分割
            </button>
            <button
              type="button"
              class="tool-chip"
              title="在当前播放头添加平滑缩放聚焦片段（快捷键 Z）"
              aria-label="在当前播放头添加缩放聚焦"
              onclick={handleAddZoomAtPlayhead}
            >
              <Icon name="search" size={13} />
              + 缩放
            </button>
            <button
              type="button"
              class="tool-chip"
              title="在当前播放头添加箭头/打码/文字标注"
              aria-label="在当前播放头添加时间轴标注"
              onclick={() => handleAddAnnotation('arrow')}
            >
              <Icon name="edit" size={13} />
              + 标注
            </button>
            <button
              type="button"
              class="tool-chip"
              title="在当前播放头添加一条字幕"
              aria-label="在当前播放头添加字幕"
              onclick={handleAddCaptionAtPlayhead}
            >
              <Icon name="file-text" size={13} />
              + 字幕
            </button>
            <button
              type="button"
              class="tool-chip"
              title="截取当前画面保存为高清 PNG"
              aria-label="保存当前播放帧为 PNG 图片"
              onclick={() => void handleExtractCurrentFrame(false)}
            >
              <Icon name="image" size={13} />
              截帧
            </button>
            <button
              type="button"
              class="tool-chip"
              title="将当前播放帧直接置顶贴图"
              aria-label="将当前播放帧置顶贴图"
              onclick={() => void handleExtractCurrentFrame(true)}
            >
              <Icon name="pin" size={13} />
              贴图
            </button>
            <button
              type="button"
              class="tool-chip"
              aria-label={isPlayerFullscreen ? '退出全屏' : '全屏播放预览'}
              onclick={() => void toggleFullscreen()}
            >
              <Icon name={isPlayerFullscreen ? 'minimize' : 'maximize'} size={13} />
            </button>
          </div>
        </div>

        <!-- Multi-Track Visual Timeline -->
        {#if !isPlayerFullscreen && project}
          <section class="timeline-dock" aria-label="演播室多轨时间轴">
            <!-- Ruler + Live Markers -->
            <div
              class="timeline-ruler"
              role="slider"
              tabindex="0"
              aria-label="时间轴播放进度标尺"
              aria-valuemin={0}
              aria-valuemax={totalSrcMs}
              aria-valuenow={currentSrcMs}
              onclick={handleRulerClick}
              onkeydown={(e) => {
                if (e.key === 'ArrowLeft') seekToSrcMs(currentSrcMs - 500);
                else if (e.key === 'ArrowRight') seekToSrcMs(currentSrcMs + 500);
              }}
            >
              <div class="ruler-ticks mono">
                <span>00:00</span>
                <span>{formatMsPrecise(totalSrcMs * 0.25)}</span>
                <span>{formatMsPrecise(totalSrcMs * 0.5)}</span>
                <span>{formatMsPrecise(totalSrcMs * 0.75)}</span>
                <span>{formatMsPrecise(totalSrcMs)}</span>
              </div>
              {#each project.markers as mk (mk.id)}
                <button
                  type="button"
                  class="marker-pin"
                  style:left={pct(mk.tMs)}
                  title={`${mk.label} (${formatMsPrecise(mk.tMs)}) · 点击跳转`}
                  aria-label={`跳转到录屏打点 ${mk.label}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    seekToSrcMs(mk.tMs);
                  }}
                >
                  ★
                </button>
              {/each}
              <div class="playhead-line" style:left={pct(currentSrcMs)}></div>
            </div>

            <!-- Track 1: Video Clip Segments (Split / Cut / Speed / Mute) -->
            <div class="track-row">
              <div class="track-label">视频片段</div>
              <div class="track-lane">
                {#each project.segments as seg, idx (seg.id)}
                  <button
                    type="button"
                    class="clip-block"
                    class:deleted={seg.deleted}
                    class:selected={selectedSegId === seg.id}
                    style:left={pct(seg.startMs)}
                    style:width={widthPct(seg.startMs, seg.endMs)}
                    aria-label={`视频片段 ${idx + 1} ${seg.deleted ? '已删减' : `${seg.speed}倍速`}`}
                    onclick={() => {
                      selectedSegId = seg.id;
                      seekToSrcMs(seg.startMs + 50);
                    }}
                  >
                    <span class="block-text">
                      #{idx + 1}
                      {#if seg.deleted}
                        静音已裁
                      {:else}
                        {seg.speed !== 1 ? `${seg.speed}×` : ''}
                        {seg.muted ? ' 🔇' : ''}
                      {/if}
                    </span>
                  </button>
                {/each}
                <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
              </div>
            </div>

            <!-- Optional Interactive Audio Envelope Waveform Track (populated by Silence Auto-Cut) -->
            {#if silenceEnvelopeDb.length > 0}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="track-row waveform-row">
                <div class="track-label">音频包络</div>
                <div
                  class="track-lane waveform-lane"
                  title="点击任意位置跳转试听（绿色为保留人声，暗灰为自动剪除静音）"
                  onclick={handleRulerClick}
                >
                  <div class="wave-bars">
                    {#each silenceEnvelopeDb as dbVal, bIdx (bIdx)}
                      {@const sampleMs = ((bIdx + 0.5) / silenceEnvelopeDb.length) * totalSrcMs}
                      {@const kept = isTimeKeptBySegments(sampleMs)}
                      {@const normH = Math.max(8, Math.min(100, Math.round(((dbVal + 75) / 72) * 100)))}
                      <span
                        class="wave-bar"
                        class:kept
                        class:above={dbVal >= silenceThresholdDb}
                        style:height="{normH}%"
                      ></span>
                    {/each}
                  </div>
                  <div
                    class="wave-threshold-line"
                    style:bottom="{Math.max(5, Math.min(95, Math.round(((silenceThresholdDb + 75) / 72) * 100)))}%"
                  ></div>
                  <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
                </div>
              </div>
            {/if}

            <!-- Selected Segment Quick Bar -->
            {#if selectedSeg}
              <div class="seg-toolbar">
                <span class="mono seg-meta">
                  选中片段：{formatMsPrecise(selectedSeg.startMs)} – {formatMsPrecise(selectedSeg.endMs)}
                </span>
                <div class="seg-btns">
                  {#each [0.5, 1, 1.5, 2, 4, 8] as sp}
                    <button
                      type="button"
                      class="mini-chip mono"
                      class:active={Math.abs(selectedSeg.speed - sp) < 0.05}
                      aria-label={`将选中片段设为 ${sp} 倍速`}
                      onclick={() => handleSegmentSpeed(selectedSeg.id, sp)}
                    >
                      {sp}×
                    </button>
                  {/each}
                  <button
                    type="button"
                    class="mini-chip"
                    class:active={selectedSeg.muted}
                    aria-label={selectedSeg.muted ? '取消选中片段静音' : '静音选中片段'}
                    onclick={() => handleToggleSegmentMuted(selectedSeg.id)}
                  >
                    {selectedSeg.muted ? '已静音' : '静音'}
                  </button>
                  <button
                    type="button"
                    class="mini-chip danger"
                    aria-label={selectedSeg.deleted ? '恢复已删减片段' : '删减跳过该片段'}
                    onclick={() => handleToggleSegmentDeleted(selectedSeg.id)}
                  >
                    {selectedSeg.deleted ? '恢复该段' : '删减该段'}
                  </button>
                </div>
              </div>
            {/if}

            <!-- Track 2: Smooth Bezier Auto-Zoom Segments -->
            <div class="track-row">
              <div class="track-label">平滑运镜</div>
              <div class="track-lane">
                {#each project.zoomSegments as z (z.id)}
                  <button
                    type="button"
                    class="zoom-block"
                    class:selected={selectedZoomId === z.id}
                    style:left={pct(z.startMs)}
                    style:width={widthPct(z.startMs, z.endMs)}
                    aria-label={`平滑缩放片段 ${z.scale.toFixed(1)} 倍`}
                    onclick={() => {
                      selectedZoomId = z.id;
                      inspectorTab = 'camera';
                      seekToSrcMs((z.startMs + z.endMs) / 2);
                    }}
                  >
                    <span class="block-text">{z.scale.toFixed(2)}× 平滑</span>
                  </button>
                {/each}
                <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
              </div>
            </div>

            <!-- Track 3: Annotations & Captions -->
            <div class="track-row">
              <div class="track-label">标注/字幕</div>
              <div class="track-lane">
                {#each project.annotations as a (a.id)}
                  <button
                    type="button"
                    class="ann-block"
                    class:selected={selectedAnnId === a.id}
                    style:left={pct(a.startMs)}
                    style:width={widthPct(a.startMs, a.endMs)}
                    aria-label={`时间轴标注 ${a.kind}`}
                    onclick={() => {
                      selectedAnnId = a.id;
                      inspectorTab = 'annotate';
                      seekToSrcMs(a.startMs + 80);
                    }}
                  >
                    <span class="block-text">
                      {a.kind === 'blur'
                        ? '打码'
                        : a.kind === 'text'
                          ? a.text || '文字'
                          : a.kind === 'step_badge'
                            ? `①${a.stepNumber}`
                            : a.kind}
                    </span>
                  </button>
                {/each}
                {#each project.captions.cues as c (c.id)}
                  <button
                    type="button"
                    class="cap-block"
                    class:selected={selectedCueId === c.id}
                    style:left={pct(c.startMs)}
                    style:width={widthPct(c.startMs, c.endMs)}
                    aria-label={`字幕条目 ${c.text}`}
                    onclick={() => {
                      selectedCueId = c.id;
                      inspectorTab = 'annotate';
                      seekToSrcMs(c.startMs + 80);
                    }}
                  >
                    <span class="block-text">{c.text}</span>
                  </button>
                {/each}
                <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
              </div>
            </div>

            <!-- Track 4: Post-Production Camera PiP Track -->
            {#if pipTrack}
              <div class="track-row">
                <div class="track-label">画中画轨</div>
                <div class="track-lane">
                  {#each project.segments as seg, idx (seg.id)}
                    {@const segHidden =
                      !pipTrack.enabled ||
                      seg.deleted ||
                      pipTrack.hiddenSegmentIds.includes(seg.id)}
                    <button
                      type="button"
                      class="pip-block"
                      class:hidden-pip={segHidden}
                      class:selected={inspectorTab === 'pip' && selectedSegId === seg.id}
                      style:left={pct(seg.startMs)}
                      style:width={widthPct(seg.startMs, seg.endMs)}
                      title={seg.deleted
                        ? '该主视频片段已删减'
                        : segHidden
                          ? '点击在该片段恢复显示摄像头画中画'
                          : '点击在该片段隐藏摄像头画中画（避免遮挡关键操作）'}
                      aria-label={`片段 ${idx + 1} 摄像头画中画${segHidden ? '已隐藏，点击恢复' : '显示中，点击隐藏'}`}
                      onclick={() => {
                        selectedSegId = seg.id;
                        inspectorTab = 'pip';
                        if (!seg.deleted) {
                          togglePipHiddenForSegment(seg.id);
                        }
                      }}
                    >
                      <span class="block-text">
                        {seg.deleted
                          ? '片段已裁'
                          : segHidden
                            ? `#${idx + 1} 已隐藏`
                            : `📷 ${pipCornerShortLabel(pipTrack.corner)} ${pipTrack.scale.toFixed(2)}×`}
                      </span>
                    </button>
                  {/each}
                  <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
                </div>
              </div>
            {/if}

            <!-- Track 5: Editable Keystroke HUD Track -->
            {#if keystrokeHud.enabled || keystrokeEvents.length > 0}
              <div class="track-row">
                <div class="track-label">按键轨</div>
                <div class="track-lane">
                  {#each keystrokeEvents as kev, kIdx (`${kev.timestampMs}_${kIdx}`)}
                    <button
                      type="button"
                      class="key-block"
                      class:selected={selectedKeyIdx === kIdx}
                      style:left={pct(kev.timestampMs)}
                      style:width={widthPct(
                        kev.timestampMs,
                        Math.min(totalSrcMs, kev.timestampMs + keystrokeHud.holdDurationMs)
                      )}
                      aria-label={`按键事件 ${kev.label}（${formatMsPrecise(kev.timestampMs)}）`}
                      onclick={() => {
                        selectedKeyIdx = kIdx;
                        inspectorTab = 'annotate';
                        seekToSrcMs(kev.timestampMs + 60);
                      }}
                    >
                      <span class="block-text mono">⌨ {kev.label}</span>
                    </button>
                  {/each}
                  <div class="playhead-hair" style:left={pct(currentSrcMs)}></div>
                </div>
              </div>
            {/if}
          </section>
        {/if}
      </main>

      <!-- Right Studio Inspector Sidebar -->
      {#if !isPlayerFullscreen && project}
        <aside class="inspector-panel" aria-label="演播室参数面板">
          <div class="insp-tabs" role="tablist" aria-label="切换演播室编辑分类">
            {#each [
              ['canvas', '画布'],
              ['camera', '运镜'],
              ['pip', '画中画'],
              ['annotate', '标注'],
              ['audio', '音频'],
              ['export', '导出'],
            ] as [id, label]}
              <button
                type="button"
                role="tab"
                aria-selected={inspectorTab === id}
                class="insp-tab"
                class:active={inspectorTab === id}
                aria-label={`切换到${label}编辑面板`}
                onclick={() => (inspectorTab = id as InspectorTab)}
              >
                {label}
              </button>
            {/each}
          </div>

          <div class="insp-body">
            <!-- TAB 1: Canvas & Background -->
            {#if inspectorTab === 'canvas'}
              <div class="ctrl-group">
                <span class="ctrl-title">精选背景预设</span>
                <div class="preset-grid">
                  {#each STUDIO_BACKGROUND_PRESETS as p (p.id)}
                    <button
                      type="button"
                      class="bg-swatch"
                      class:active={project.background.presetId === p.id}
                      style:background={p.kind === 'none'
                        ? '#1e293b'
                        : p.kind === 'solid'
                          ? p.colorStart
                          : `linear-gradient(${p.angleDeg}deg, ${p.colorStart}, ${p.colorEnd})`}
                      title={p.name}
                      aria-label={`应用演播室背景预设 ${p.name}`}
                      onclick={() =>
                        mutateProject((pr) => ({
                          ...pr,
                          background: {
                            ...pr.background,
                            kind: p.kind,
                            presetId: p.id,
                            colorStart: p.colorStart,
                            colorEnd: p.colorEnd,
                            angleDeg: p.angleDeg,
                          },
                        }))}
                    >
                      <span>{p.name}</span>
                    </button>
                  {/each}
                </div>
              </div>

              <div class="ctrl-group">
                <span class="ctrl-title">画幅比例</span>
                <div class="ratio-grid">
                  {#each [
                    ['auto', '自动'],
                    ['16_9', '16:9'],
                    ['9_16', '9:16 竖屏'],
                    ['4_3', '4:3'],
                    ['1_1', '1:1 方形'],
                    ['4_5', '4:5 社媒'],
                  ] as [ratio, label]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={project.background.aspectRatio === ratio}
                      aria-label={`画幅比例设为 ${label}`}
                      onclick={() =>
                        mutateProject((pr) => ({
                          ...pr,
                          background: {
                            ...pr.background,
                            aspectRatio: ratio as StudioAspectRatio,
                          },
                        }))}
                    >
                      {label}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="ctrl-group">
                <label class="slider-row">
                  <span>四周留白（{project.background.paddingPx}px）</span>
                  <input
                    type="range"
                    min="0"
                    max="160"
                    step="4"
                    value={project.background.paddingPx}
                    aria-label="调整画面四周留白边距"
                    oninput={(e) =>
                      mutateProject((pr) => ({
                        ...pr,
                        background: { ...pr.background, paddingPx: Number(e.currentTarget.value) },
                      }))}
                  />
                </label>
                <label class="slider-row">
                  <span>卡片圆角（{project.background.cornerRadiusPx}px）</span>
                  <input
                    type="range"
                    min="0"
                    max="42"
                    step="2"
                    value={project.background.cornerRadiusPx}
                    aria-label="调整视频卡片圆角大小"
                    oninput={(e) =>
                      mutateProject((pr) => ({
                        ...pr,
                        background: {
                          ...pr.background,
                          cornerRadiusPx: Number(e.currentTarget.value),
                        },
                      }))}
                  />
                </label>
                <label class="slider-row">
                  <span>弥散阴影（{Math.round(project.background.shadowStrength * 100)}%）</span>
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.05"
                    value={project.background.shadowStrength}
                    aria-label="调整阴影浓度"
                    oninput={(e) =>
                      mutateProject((pr) => ({
                        ...pr,
                        background: {
                          ...pr.background,
                          shadowStrength: Number(e.currentTarget.value),
                        },
                      }))}
                  />
                </label>
                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={project.background.showWindowChrome}
                    aria-label="显示精致窗口标题栏装饰"
                    onchange={(e) =>
                      mutateProject((pr) => ({
                        ...pr,
                        background: {
                          ...pr.background,
                          showWindowChrome: e.currentTarget.checked,
                        },
                      }))}
                  />
                  <span>显示顶部精致窗口栏装饰（红黄绿三点）</span>
                </label>
              </div>

              {#if project.background.kind !== 'none'}
                <div class="ctrl-group color-pair">
                  <label class="color-item">
                    <span>主色</span>
                    <input
                      type="color"
                      value={project.background.colorStart}
                      aria-label="选择背景起始颜色"
                      oninput={(e) =>
                        mutateProject((pr) => ({
                          ...pr,
                          background: {
                            ...pr.background,
                            presetId: 'custom',
                            colorStart: e.currentTarget.value,
                          },
                        }))}
                    />
                  </label>
                  {#if project.background.kind === 'gradient'}
                    <label class="color-item">
                      <span>渐变尾色</span>
                      <input
                        type="color"
                        value={project.background.colorEnd}
                        aria-label="选择背景结束颜色"
                        oninput={(e) =>
                          mutateProject((pr) => ({
                            ...pr,
                            background: {
                              ...pr.background,
                              presetId: 'custom',
                              colorEnd: e.currentTarget.value,
                            },
                          }))}
                      />
                    </label>
                  {/if}
                </div>
              {/if}

            <!-- TAB 2: Smooth Bezier Auto-Zoom & Cursor Motion Blur -->
            {:else if inspectorTab === 'camera'}
              <div class="ctrl-group feature-highlight">
                <div class="row-between">
                  <span class="ctrl-title">智能轨迹平滑曲线运镜（{project.zoomSegments.length} 段）</span>
                  <button
                    type="button"
                    class="mini-chip"
                    aria-label="新增手动缩放片段"
                    onclick={handleAddZoomAtPlayhead}
                  >
                    + 手动新增
                  </button>
                </div>

                <label class="slider-row">
                  <span>最大聚焦倍率（{autoZoomMaxScale.toFixed(2)}×）</span>
                  <input
                    type="range"
                    min="1.25"
                    max="3.2"
                    step="0.05"
                    bind:value={autoZoomMaxScale}
                    aria-label="调节自动生成的最大缩放倍率"
                  />
                </label>

                <label class="slider-row">
                  <span>光标停留识别灵敏度（{Math.round(autoZoomSensitivity * 100)}%）</span>
                  <input
                    type="range"
                    min="0.1"
                    max="1.0"
                    step="0.05"
                    bind:value={autoZoomSensitivity}
                    aria-label="调节光标停留聚焦识别灵敏度"
                  />
                </label>

                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  disabled={generatingBezierZooms}
                  aria-label="一键根据光标轨迹生成平滑贝塞尔缩放镜头"
                  onclick={() => void handleGenerateBezierCursorZooms()}
                >
                  <Icon name="sparkles" size={14} />
                  <span>
                    {generatingBezierZooms ? '正在聚类点击与停留热点…' : '✨ 一键生成平滑轨迹运镜'}
                  </span>
                </button>

                {#if selectedZoom}
                  <div class="sub-box">
                    <div class="row-between">
                      <strong>当前缩放片段（点击左侧画面可定点）</strong>
                      <button
                        type="button"
                        class="mini-chip danger"
                        aria-label="删除选中的缩放片段"
                        onclick={() => {
                          const id = selectedZoom.id;
                          mutateProject((p) => ({
                            ...p,
                            zoomSegments: p.zoomSegments.filter((z) => z.id !== id),
                          }));
                          selectedZoomId = null;
                        }}
                      >
                        删除
                      </button>
                    </div>
                    <label class="slider-row">
                      <span>放大倍率（{selectedZoom.scale.toFixed(2)}×）</span>
                      <input
                        type="range"
                        min="1.15"
                        max="3.2"
                        step="0.05"
                        value={selectedZoom.scale}
                        aria-label="调整缩放放大倍率"
                        oninput={(e) => {
                          const val = Number(e.currentTarget.value);
                          mutateProject((p) => ({
                            ...p,
                            zoomSegments: p.zoomSegments.map((z) =>
                              z.id === selectedZoom.id ? { ...z, scale: val } : z
                            ),
                          }));
                        }}
                      />
                    </label>
                    <label class="slider-row">
                      <span>平滑曲线过渡时长（{selectedZoom.easingMs} ms）</span>
                      <input
                        type="range"
                        min="220"
                        max="800"
                        step="20"
                        value={selectedZoom.easingMs}
                        aria-label="调整镜头推拉平滑曲线过渡时长"
                        oninput={(e) => {
                          const val = Number(e.currentTarget.value);
                          mutateProject((p) => ({
                            ...p,
                            zoomSegments: p.zoomSegments.map((z) =>
                              z.id === selectedZoom.id ? { ...z, easingMs: val } : z
                            ),
                          }));
                        }}
                      />
                    </label>
                    <div class="time-pair">
                      <label>
                        <span>开始 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          min="0"
                          max={totalSrcMs / 1000}
                          value={(selectedZoom.startMs / 1000).toFixed(1)}
                          aria-label="设置缩放开始秒数"
                          onchange={(e) => {
                            const ms = Math.max(0, Math.round(Number(e.currentTarget.value) * 1000));
                            mutateProject((p) => ({
                              ...p,
                              zoomSegments: p.zoomSegments.map((z) =>
                                z.id === selectedZoom.id
                                  ? { ...z, startMs: Math.min(ms, z.endMs - 300) }
                                  : z
                              ),
                            }));
                          }}
                        />
                      </label>
                      <label>
                        <span>结束 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          min="0.3"
                          max={totalSrcMs / 1000}
                          value={(selectedZoom.endMs / 1000).toFixed(1)}
                          aria-label="设置缩放结束秒数"
                          onchange={(e) => {
                            const ms = Math.min(
                              totalSrcMs,
                              Math.round(Number(e.currentTarget.value) * 1000)
                            );
                            mutateProject((p) => ({
                              ...p,
                              zoomSegments: p.zoomSegments.map((z) =>
                                z.id === selectedZoom.id
                                  ? { ...z, endMs: Math.max(ms, z.startMs + 300) }
                                  : z
                              ),
                            }));
                          }}
                        />
                      </label>
                    </div>
                    <label class="chk-row">
                      <input
                        type="checkbox"
                        checked={selectedZoom.autoFollow}
                        aria-label="缩放镜头临界阻尼平滑跟随鼠标"
                        onchange={(e) =>
                          mutateProject((p) => ({
                            ...p,
                            zoomSegments: p.zoomSegments.map((z) =>
                              z.id === selectedZoom.id
                                ? { ...z, autoFollow: e.currentTarget.checked }
                                : z
                            ),
                          }))}
                      />
                      <span>镜头平滑阻尼跟随鼠标轨迹</span>
                    </label>
                  </div>
                {:else}
                  <p class="hint-sm">
                    点击上方一键生成平滑运镜，或点击时间轴缩放条微调放大倍率与聚焦落点。
                  </p>
                {/if}
              </div>

              <div class="ctrl-group">
                <span class="ctrl-title">高清平滑光标与动态模糊</span>
                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={project.cursor.enabled}
                    aria-label="启用演播室平滑光标渲染"
                    onchange={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        cursor: { ...p.cursor, enabled: e.currentTarget.checked },
                      }))}
                  />
                  <span>
                    启用平滑高清矢量光标（{project.telemetry.cursorSamples.length} 个轨迹点）
                  </span>
                </label>

                {#if project.cursor.enabled}
                  <div class="ratio-grid">
                    {#each [
                      ['arrow', '经典指针'],
                      ['ring', '极简光环'],
                      ['spotlight', '聚光光晕'],
                    ] as [st, lbl]}
                      <button
                        type="button"
                        class="mini-chip"
                        class:active={project.cursor.style === st}
                        aria-label={`光标样式设为 ${lbl}`}
                        onclick={() =>
                          mutateProject((p) => ({
                            ...p,
                            cursor: { ...p.cursor, style: st as StudioCursorStyle },
                          }))}
                      >
                        {lbl}
                      </button>
                    {/each}
                  </div>
                  <label class="slider-row">
                    <span>光标尺寸（{project.cursor.scale.toFixed(1)}×）</span>
                    <input
                      type="range"
                      min="0.8"
                      max="2.5"
                      step="0.1"
                      value={project.cursor.scale}
                      aria-label="调整光标缩放倍数"
                      oninput={(e) =>
                        mutateProject((p) => ({
                          ...p,
                          cursor: { ...p.cursor, scale: Number(e.currentTarget.value) },
                        }))}
                    />
                  </label>
                  <label class="slider-row">
                    <span>轨迹防抖平滑度（{Math.round(project.cursor.smoothing * 100)}%）</span>
                    <input
                      type="range"
                      min="0"
                      max="1"
                      step="0.05"
                      value={project.cursor.smoothing}
                      aria-label="调整光标轨迹平滑程度"
                      oninput={(e) =>
                        mutateProject((p) => ({
                          ...p,
                          cursor: { ...p.cursor, smoothing: Number(e.currentTarget.value) },
                        }))}
                    />
                  </label>
                  <label class="slider-row">
                    <span>高速移动动态模糊（{Math.round(cursorMotionBlur * 100)}%）</span>
                    <input
                      type="range"
                      min="0"
                      max="1"
                      step="0.05"
                      value={cursorMotionBlur}
                      aria-label="调整光标快速移动时的方向性动态模糊强度"
                      oninput={(e) => {
                        const val = Number(e.currentTarget.value);
                        mutateProject((p) => ({
                          ...p,
                          cursor: {
                            ...p.cursor,
                            motionBlur: val,
                          } as StudioCursorConfig,
                        }));
                      }}
                    />
                  </label>
                  <label class="chk-row">
                    <input
                      type="checkbox"
                      checked={project.cursor.clickRipple}
                      aria-label="鼠标点击时显示涟漪动画"
                      onchange={(e) =>
                        mutateProject((p) => ({
                          ...p,
                          cursor: { ...p.cursor, clickRipple: e.currentTarget.checked },
                        }))}
                    />
                    <span>点击扩散波纹涟漪</span>
                  </label>
                  <label class="chk-row">
                    <input
                      type="checkbox"
                      checked={project.cursor.hideWhenIdle}
                      aria-label="鼠标静止超过两秒后自动隐藏"
                      onchange={(e) =>
                        mutateProject((p) => ({
                          ...p,
                          cursor: { ...p.cursor, hideWhenIdle: e.currentTarget.checked },
                        }))}
                    />
                    <span>静止 2 秒后自动隐去光标</span>
                  </label>
                {/if}
              </div>

            <!-- TAB 2.5: Post-Production Camera PiP Track -->
            {:else if inspectorTab === 'pip'}
              <div class="ctrl-group feature-highlight">
                <div class="row-between">
                  <span class="ctrl-title">摄像头画中画轨道（后期非破坏调整）</span>
                  <button
                    type="button"
                    class="mini-chip"
                    disabled={importingPipClip}
                    aria-label="导入或替换摄像头画中画视频文件"
                    onclick={() => pipFileInputEl?.click()}
                  >
                    {importingPipClip ? '导入中…' : pipTrack ? '替换视频' : '+ 导入画中画'}
                  </button>
                </div>

                {#if !pipTrack}
                  <p class="hint-sm">
                    开启「摄像头画中画悬浮窗」进行录屏时，会自动同步保存独立摄像头轨道，支持在此自由切换四角位置、缩放比例（0.7×–1.6×）或按片段隐藏。您也可点击右上角「+ 导入画中画」载入任意讲解视频。
                  </p>
                {:else}
                  <label class="chk-row">
                    <input
                      type="checkbox"
                      checked={pipTrack.enabled}
                      aria-label="启用摄像头画中画轨道合成"
                      onchange={(e) => patchPipTrack({ enabled: e.currentTarget.checked })}
                    />
                    <span>在成片与预览中合成摄像头画中画</span>
                  </label>

                  <span class="ctrl-title">停靠角落位置</span>
                  <div class="ratio-grid" role="group" aria-label="选择摄像头画中画停靠角落">
                    {#each PIP_CORNER_OPTIONS as opt (opt.id)}
                      <button
                        type="button"
                        class="mini-chip"
                        class:active={pipTrack.corner === opt.id}
                        aria-pressed={pipTrack.corner === opt.id}
                        aria-label={`摄像头画中画停靠在${opt.label}`}
                        onclick={() => patchPipTrack({ corner: opt.id })}
                      >
                        {opt.label}
                      </button>
                    {/each}
                  </div>

                  <label class="slider-row">
                    <span>画中画缩放比例（{pipTrack.scale.toFixed(2)}×）</span>
                    <input
                      type="range"
                      min="0.7"
                      max="1.6"
                      step="0.05"
                      value={pipTrack.scale}
                      aria-label="调整摄像头画中画缩放倍数（0.7 倍至 1.6 倍）"
                      oninput={(e) => patchPipTrack({ scale: Number(e.currentTarget.value) })}
                    />
                  </label>

                  <span class="ctrl-title">画面裁切形状</span>
                  <div class="ratio-grid" role="group" aria-label="选择摄像头画中画形状">
                    {#each PIP_SHAPE_OPTIONS as sh (sh.id)}
                      <button
                        type="button"
                        class="mini-chip"
                        class:active={pipTrack.shape === sh.id}
                        aria-pressed={pipTrack.shape === sh.id}
                        aria-label={`摄像头画中画形状设为${sh.label}`}
                        onclick={() => patchPipTrack({ shape: sh.id })}
                      >
                        {sh.label}
                      </button>
                    {/each}
                  </div>

                  <label class="chk-row">
                    <input
                      type="checkbox"
                      checked={pipTrack.mirrored}
                      aria-label="水平镜像翻转摄像头画中画画面"
                      onchange={(e) => patchPipTrack({ mirrored: e.currentTarget.checked })}
                    />
                    <span>水平镜像翻转人像画面</span>
                  </label>

                  <label class="chk-row">
                    <input
                      type="checkbox"
                      bind:checked={pipSpeakerPulseEnabled}
                      aria-label="开启说话人声能量脉冲光环"
                    />
                    <span>说话人声能量脉冲光环（导出时随人声高亮）</span>
                  </label>

                  <label class="slider-row">
                    <span>画中画投影浓度（{Math.round(pipShadowStrength * 100)}%）</span>
                    <input
                      type="range"
                      min="0"
                      max="1"
                      step="0.05"
                      bind:value={pipShadowStrength}
                      aria-label="调节摄像头画中画立体投影浓度"
                    />
                  </label>
                {/if}
              </div>

              {#if pipTrack}
                <div class="ctrl-group">
                  <div class="row-between">
                    <span class="ctrl-title">按时间轴片段显隐（遮挡关键界面时一键隐藏）</span>
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="在当前播放头分割片段以便单独隐藏画中画"
                      onclick={handleSplitAtPlayhead}
                    >
                      ✂ 分割当前处
                    </button>
                  </div>

                  <div class="pip-seg-list" role="list" aria-label="各视频片段摄像头画中画显隐列表">
                    {#each project.segments as seg, idx (seg.id)}
                      {@const hiddenHere = pipTrack.hiddenSegmentIds.includes(seg.id)}
                      <div class="pip-seg-item" role="listitem">
                        <span class="mono pip-seg-time">
                          #{idx + 1} · {formatMsPrecise(seg.startMs)}–{formatMsPrecise(seg.endMs)}
                          {#if seg.deleted}（已裁）{/if}
                        </span>
                        <button
                          type="button"
                          class="mini-chip"
                          class:active={!hiddenHere && !seg.deleted}
                          class:danger={hiddenHere}
                          disabled={seg.deleted}
                          aria-label={`片段 ${idx + 1} ${hiddenHere ? '恢复显示摄像头画中画' : '隐藏摄像头画中画'}`}
                          onclick={() => togglePipHiddenForSegment(seg.id)}
                        >
                          {seg.deleted ? '已删减' : hiddenHere ? '该段已隐藏' : '显示中'}
                        </button>
                      </div>
                    {/each}
                  </div>
                </div>
              {/if}

            <!-- TAB 3: Timed Annotations & Captions -->
            {:else if inspectorTab === 'annotate'}
              <div class="ctrl-group">
                <span class="ctrl-title">时间轴标注与隐私打码</span>
                <div class="ratio-grid">
                  {#each [
                    ['arrow', '箭头'],
                    ['rect', '方框'],
                    ['ellipse', '圆圈'],
                    ['highlight', '高亮'],
                    ['blur', '马赛克打码'],
                    ['step_badge', '步骤序号'],
                    ['text', '文字说明'],
                  ] as [k, lbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label={`在当前时间点添加${lbl}标注`}
                      onclick={() => handleAddAnnotation(k as StudioAnnotationKind)}
                    >
                      + {lbl}
                    </button>
                  {/each}
                </div>

                {#if selectedAnn}
                  <div class="sub-box">
                    <div class="row-between">
                      <strong>编辑选中标注（{selectedAnn.kind}）</strong>
                      <button
                        type="button"
                        class="mini-chip danger"
                        aria-label="删除选中的时间轴标注"
                        onclick={() => {
                          const id = selectedAnn.id;
                          mutateProject((p) => ({
                            ...p,
                            annotations: p.annotations.filter((a) => a.id !== id),
                          }));
                          selectedAnnId = null;
                        }}
                      >
                        删除
                      </button>
                    </div>
                    {#if selectedAnn.kind === 'text'}
                      <input
                        type="text"
                        class="text-input"
                        value={selectedAnn.text}
                        placeholder="输入标注文字"
                        aria-label="编辑时间轴文字标注内容"
                        oninput={(e) => {
                          const val = e.currentTarget.value;
                          mutateProject((p) => ({
                            ...p,
                            annotations: p.annotations.map((a) =>
                              a.id === selectedAnn.id ? { ...a, text: val } : a
                            ),
                          }));
                        }}
                      />
                    {/if}
                    <div class="time-pair">
                      <label>
                        <span>出现 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          value={(selectedAnn.startMs / 1000).toFixed(1)}
                          aria-label="标注开始秒数"
                          onchange={(e) => {
                            const ms = Math.max(0, Math.round(Number(e.currentTarget.value) * 1000));
                            mutateProject((p) => ({
                              ...p,
                              annotations: p.annotations.map((a) =>
                                a.id === selectedAnn.id ? { ...a, startMs: ms } : a
                              ),
                            }));
                          }}
                        />
                      </label>
                      <label>
                        <span>消失 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          value={(selectedAnn.endMs / 1000).toFixed(1)}
                          aria-label="标注结束秒数"
                          onchange={(e) => {
                            const ms = Math.min(
                              totalSrcMs,
                              Math.round(Number(e.currentTarget.value) * 1000)
                            );
                            mutateProject((p) => ({
                              ...p,
                              annotations: p.annotations.map((a) =>
                                a.id === selectedAnn.id
                                  ? { ...a, endMs: Math.max(ms, a.startMs + 200) }
                                  : a
                              ),
                            }));
                          }}
                        />
                      </label>
                    </div>
                    <div class="time-pair">
                      <label>
                        <span>X1 ({Math.round(selectedAnn.x * 100)}%)</span>
                        <input
                          type="range"
                          min="0.02"
                          max="0.98"
                          step="0.01"
                          value={selectedAnn.x}
                          aria-label="调整标注起点横坐标"
                          oninput={(e) => {
                            const v = Number(e.currentTarget.value);
                            mutateProject((p) => ({
                              ...p,
                              annotations: p.annotations.map((a) =>
                                a.id === selectedAnn.id ? { ...a, x: v } : a
                              ),
                            }));
                          }}
                        />
                      </label>
                      <label>
                        <span>Y1 ({Math.round(selectedAnn.y * 100)}%)</span>
                        <input
                          type="range"
                          min="0.02"
                          max="0.98"
                          step="0.01"
                          value={selectedAnn.y}
                          aria-label="调整标注起点纵坐标"
                          oninput={(e) => {
                            const v = Number(e.currentTarget.value);
                            mutateProject((p) => ({
                              ...p,
                              annotations: p.annotations.map((a) =>
                                a.id === selectedAnn.id ? { ...a, y: v } : a
                              ),
                            }));
                          }}
                        />
                      </label>
                    </div>
                    {#if selectedAnn.kind !== 'step_badge' && selectedAnn.kind !== 'text'}
                      <div class="time-pair">
                        <label>
                          <span>X2 ({Math.round(selectedAnn.x2 * 100)}%)</span>
                          <input
                            type="range"
                            min="0.02"
                            max="0.98"
                            step="0.01"
                            value={selectedAnn.x2}
                            aria-label="调整标注终点横坐标"
                            oninput={(e) => {
                              const v = Number(e.currentTarget.value);
                              mutateProject((p) => ({
                                ...p,
                                annotations: p.annotations.map((a) =>
                                  a.id === selectedAnn.id ? { ...a, x2: v } : a
                                ),
                              }));
                            }}
                          />
                        </label>
                        <label>
                          <span>Y2 ({Math.round(selectedAnn.y2 * 100)}%)</span>
                          <input
                            type="range"
                            min="0.02"
                            max="0.98"
                            step="0.01"
                            value={selectedAnn.y2}
                            aria-label="调整标注终点纵坐标"
                            oninput={(e) => {
                              const v = Number(e.currentTarget.value);
                              mutateProject((p) => ({
                                ...p,
                                annotations: p.annotations.map((a) =>
                                  a.id === selectedAnn.id ? { ...a, y2: v } : a
                                ),
                              }));
                            }}
                          />
                        </label>
                      </div>
                    {/if}
                    <label class="color-item">
                      <span>颜色</span>
                      <input
                        type="color"
                        value={selectedAnn.color}
                        aria-label="选择标注颜色"
                        oninput={(e) => {
                          const v = e.currentTarget.value;
                          mutateProject((p) => ({
                            ...p,
                            annotations: p.annotations.map((a) =>
                              a.id === selectedAnn.id ? { ...a, color: v } : a
                            ),
                          }));
                        }}
                      />
                    </label>
                  </div>
                {/if}
              </div>

              <!-- Keystroke HUD Track Section (Item 6) -->
              <div class="ctrl-group feature-highlight">
                <div class="row-between">
                  <span class="ctrl-title">
                    按键与快捷键提示轨（{keystrokeEvents.length} 条）
                  </span>
                  <button
                    type="button"
                    class="mini-chip"
                    aria-label="在当前播放头添加一条快捷键提示"
                    onclick={handleAddKeystrokeAtPlayhead}
                  >
                    + 添加按键
                  </button>
                </div>

                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={keystrokeHud.enabled}
                    aria-label="在演播室预览与导出成片中渲染按键提示胶囊"
                    onchange={(e) => patchKeystrokeHud({ enabled: e.currentTarget.checked })}
                  />
                  <span>在预览与导出视频中渲染按键提示层</span>
                </label>

                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={keystrokeHud.showAllKeys}
                    aria-label="允许显示普通单字符输入按键"
                    onchange={(e) => patchKeystrokeHud({ showAllKeys: e.currentTarget.checked })}
                  />
                  <span>显示全部按键（默认仅显示快捷键与功能键，防止密码泄露）</span>
                </label>

                <span class="ctrl-title">显示位置</span>
                <div class="ratio-grid" role="group" aria-label="选择按键提示显示位置">
                  {#each [
                    ['bottom_center', '底部居中'],
                    ['bottom_left', '左下角'],
                    ['bottom_right', '右下角'],
                    ['top_center', '顶部居中'],
                  ] as [posId, posLbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={keystrokeHud.position === posId}
                      aria-label={`按键提示位置设为${posLbl}`}
                      onclick={() =>
                        patchKeystrokeHud({ position: posId as KeystrokeHudPosition })}
                    >
                      {posLbl}
                    </button>
                  {/each}
                </div>

                <span class="ctrl-title">视觉主题</span>
                <div class="ratio-grid" role="group" aria-label="选择按键提示视觉主题">
                  {#each [
                    ['glass_dark', '暗夜玻璃'],
                    ['frost_light', '磨砂浅色'],
                    ['neon_accent', '霓虹高亮'],
                    ['minimal_mono', '极简等宽'],
                  ] as [thId, thLbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={keystrokeHud.theme === thId}
                      aria-label={`按键提示主题设为${thLbl}`}
                      onclick={() => patchKeystrokeHud({ theme: thId as KeystrokeHudTheme })}
                    >
                      {thLbl}
                    </button>
                  {/each}
                </div>

                <label class="slider-row">
                  <span>停留时长（{keystrokeHud.holdDurationMs} ms）</span>
                  <input
                    type="range"
                    min="500"
                    max="3200"
                    step="50"
                    value={keystrokeHud.holdDurationMs}
                    aria-label="调整按键胶囊停留时长"
                    oninput={(e) =>
                      patchKeystrokeHud({ holdDurationMs: Number(e.currentTarget.value) })}
                  />
                </label>

                <label class="slider-row">
                  <span>胶囊缩放（{keystrokeHud.scale.toFixed(2)}×）</span>
                  <input
                    type="range"
                    min="0.7"
                    max="1.8"
                    step="0.05"
                    value={keystrokeHud.scale}
                    aria-label="调整按键胶囊显示缩放比例"
                    oninput={(e) => patchKeystrokeHud({ scale: Number(e.currentTarget.value) })}
                  />
                </label>

                {#if selectedKeyEvent && selectedKeyIdx !== null}
                  <div class="sub-box">
                    <div class="row-between">
                      <strong>编辑选中按键</strong>
                      <button
                        type="button"
                        class="mini-chip danger"
                        aria-label="删除选中的按键事件"
                        onclick={() => {
                          const idxToRemove = selectedKeyIdx;
                          if (idxToRemove === null) return;
                          keystrokeEvents = keystrokeEvents.filter((_, i) => i !== idxToRemove);
                          selectedKeyIdx = null;
                          scheduleKeystrokeTrackPersist();
                        }}
                      >
                        删除
                      </button>
                    </div>
                    <input
                      type="text"
                      class="text-input mono"
                      value={selectedKeyEvent.label}
                      aria-label="编辑按键胶囊显示文本"
                      oninput={(e) => {
                        const val = e.currentTarget.value;
                        const idxEdit = selectedKeyIdx;
                        if (idxEdit === null) return;
                        keystrokeEvents = keystrokeEvents.map((k, i) =>
                          i === idxEdit ? { ...k, label: val } : k
                        );
                        scheduleKeystrokeTrackPersist();
                      }}
                    />
                  </div>
                {/if}
              </div>

              <!-- Captions Section -->
              <div class="ctrl-group">
                <div class="row-between">
                  <span class="ctrl-title">字幕与 SRT / VTT 导入导出</span>
                  <div class="inline-row">
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="导入 SRT 或 VTT 字幕文件"
                      onclick={() => (showSrtModal = true)}
                    >
                      导入 SRT
                    </button>
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="导出当前字幕为 SRT 文件"
                      onclick={() => void handleExportSrt()}
                    >
                      导出 SRT
                    </button>
                  </div>
                </div>

                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={project.captions.enabled}
                    aria-label="在演播室画面中显示字幕"
                    onchange={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        captions: { ...p.captions, enabled: e.currentTarget.checked },
                      }))}
                  />
                  <span>显示字幕层（共 {project.captions.cues.length} 条）</span>
                </label>

                <div class="ratio-grid">
                  {#each [
                    ['pill', '深色胶囊'],
                    ['bold_outline', '粗描边'],
                    ['minimal', '极简透明'],
                    ['karaoke', '高亮蓝底'],
                  ] as [cs, lbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={project.captions.style === cs}
                      aria-label={`字幕样式设为 ${lbl}`}
                      onclick={() =>
                        mutateProject((p) => ({
                          ...p,
                          captions: { ...p.captions, style: cs as StudioCaptionStyle },
                        }))}
                    >
                      {lbl}
                    </button>
                  {/each}
                </div>

                <label class="slider-row">
                  <span>字幕字号（{project.captions.fontSizePx}px）</span>
                  <input
                    type="range"
                    min="18"
                    max="56"
                    step="2"
                    value={project.captions.fontSizePx}
                    aria-label="调整字幕字号"
                    oninput={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        captions: { ...p.captions, fontSizePx: Number(e.currentTarget.value) },
                      }))}
                  />
                </label>

                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="在当前时间点添加一条新字幕"
                  onclick={handleAddCaptionAtPlayhead}
                >
                  + 在 {formatMsPrecise(currentSrcMs)} 添加字幕
                </button>

                {#if selectedCue}
                  <div class="sub-box">
                    <div class="row-between">
                      <strong>编辑选中字幕</strong>
                      <button
                        type="button"
                        class="mini-chip danger"
                        aria-label="删除选中的字幕条目"
                        onclick={() => {
                          const id = selectedCue.id;
                          mutateProject((p) => ({
                            ...p,
                            captions: {
                              ...p.captions,
                              cues: p.captions.cues.filter((c) => c.id !== id),
                            },
                          }));
                          selectedCueId = null;
                        }}
                      >
                        删除
                      </button>
                    </div>
                    <textarea
                      rows="2"
                      class="text-input"
                      value={selectedCue.text}
                      aria-label="编辑字幕正文内容"
                      oninput={(e) => {
                        const val = e.currentTarget.value;
                        mutateProject((p) => ({
                          ...p,
                          captions: {
                            ...p.captions,
                            cues: p.captions.cues.map((c) =>
                              c.id === selectedCue.id ? { ...c, text: val } : c
                            ),
                          },
                        }));
                      }}
                    ></textarea>
                    <div class="time-pair">
                      <label>
                        <span>开始 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          value={(selectedCue.startMs / 1000).toFixed(1)}
                          aria-label="字幕开始秒数"
                          onchange={(e) => {
                            const ms = Math.max(0, Math.round(Number(e.currentTarget.value) * 1000));
                            mutateProject((p) => ({
                              ...p,
                              captions: {
                                ...p.captions,
                                cues: p.captions.cues.map((c) =>
                                  c.id === selectedCue.id ? { ...c, startMs: ms } : c
                                ),
                              },
                            }));
                          }}
                        />
                      </label>
                      <label>
                        <span>结束 (秒)</span>
                        <input
                          type="number"
                          step="0.1"
                          value={(selectedCue.endMs / 1000).toFixed(1)}
                          aria-label="字幕结束秒数"
                          onchange={(e) => {
                            const ms = Math.min(
                              totalSrcMs,
                              Math.round(Number(e.currentTarget.value) * 1000)
                            );
                            mutateProject((p) => ({
                              ...p,
                              captions: {
                                ...p.captions,
                                cues: p.captions.cues.map((c) =>
                                  c.id === selectedCue.id
                                    ? { ...c, endMs: Math.max(ms, c.startMs + 200) }
                                    : c
                                ),
                              },
                            }));
                          }}
                        />
                      </label>
                    </div>
                  </div>
                {/if}
              </div>

            <!-- TAB 4: Silence Auto-Cut + Voice EQ & Audio Enhancement -->
            {:else if inspectorTab === 'audio'}
              <div class="ctrl-group feature-highlight">
                <div class="row-between">
                  <span class="ctrl-title">智能静音停顿自动剪除</span>
                  {#if project.segments.some((s) => s.deleted)}
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="恢复全部被剪除的静音片段"
                      onclick={handleRestoreAllSegments}
                    >
                      恢复完整原片
                    </button>
                  {/if}
                </div>

                {#if !session.hasAudio}
                  <p class="hint-sm">当前录屏未包含麦克风或系统音轨，静音自动剪除仅对有声视频生效。</p>
                {:else}
                  <label class="slider-row">
                    <span>静音判定阈值（{silenceThresholdDb} dB）</span>
                    <input
                      type="range"
                      min="-62"
                      max="-18"
                      step="2"
                      bind:value={silenceThresholdDb}
                      aria-label="调节静音能量判定分贝阈值"
                    />
                  </label>

                  <label class="slider-row">
                    <span>最短剪除停顿（{silenceMinMs} ms）</span>
                    <input
                      type="range"
                      min="250"
                      max="2500"
                      step="50"
                      bind:value={silenceMinMs}
                      aria-label="调节触发剪除的最短连续静音毫秒数"
                    />
                  </label>

                  <label class="slider-row">
                    <span>人声前后呼吸留白（{silencePadMs} ms）</span>
                    <input
                      type="range"
                      min="0"
                      max="400"
                      step="20"
                      bind:value={silencePadMs}
                      aria-label="调节保留人声前后的自然过渡留白时长"
                    />
                  </label>

                  <button
                    type="button"
                    class="btn btn-sm btn-primary"
                    disabled={analyzingSilence}
                    aria-label="开始分析音轨并一键剪除静音空白"
                    onclick={() => void handleAutoCutSilences()}
                  >
                    <Icon name="scissors" size={14} />
                    <span>
                      {analyzingSilence ? '正在分析音轨波形…' : '✂️ 一键剪除静音停顿'}
                    </span>
                  </button>

                  {#if lastSilenceStats}
                    <p class="hint-sm highlight-note">
                      已标记剪除 {lastSilenceStats.removedCount} 段静音（共节省 {(
                        lastSilenceStats.removedSilenceMs / 1000
                      ).toFixed(1)} 秒），时间轴点击任意灰条可单独恢复。
                    </p>
                  {/if}
                {/if}
              </div>

              <div class="ctrl-group">
                <span class="ctrl-title">音频增益与人声均衡优化</span>
                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={project.audio.muted}
                    aria-label="静音导出整个视频音轨"
                    onchange={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        audio: { ...p.audio, muted: e.currentTarget.checked },
                      }))}
                  />
                  <span>全局静音（导出无声演示视频）</span>
                </label>

                <label class="slider-row">
                  <span>主音量增益（{Math.round(project.audio.gain * 100)}%）</span>
                  <input
                    type="range"
                    min="0"
                    max="2"
                    step="0.05"
                    value={project.audio.gain}
                    aria-label="调整主音轨增益音量"
                    oninput={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        audio: { ...p.audio, gain: Number(e.currentTarget.value) },
                      }))}
                  />
                </label>

                <span class="ctrl-title">人声均衡预设（导出实时处理）</span>
                <div class="ratio-grid">
                  {#each [
                    ['natural', '自然原声'],
                    ['clear_voice', '清晰人声'],
                    ['warm_broadcast', '播音暖声'],
                    ['bright', '清亮通透'],
                  ] as [eq, lbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={project.audio.voiceEq === eq}
                      aria-label={`设置人声均衡预设为 ${lbl}`}
                      onclick={() =>
                        mutateProject((p) => ({
                          ...p,
                          audio: { ...p.audio, voiceEq: eq as StudioVoiceEqPreset },
                        }))}
                    >
                      {lbl}
                    </button>
                  {/each}
                </div>

                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={project.audio.normalize}
                    aria-label="启用广播级响度标准化与防破音限幅"
                    onchange={(e) =>
                      mutateProject((p) => ({
                        ...p,
                        audio: { ...p.audio, normalize: e.currentTarget.checked },
                      }))}
                  />
                  <span>自动响度提升 + 软限幅防破音（适合解说教程）</span>
                </label>
              </div>

              <!-- Dual-Audio Stream Mix & Voice Ducking (Item 7) -->
              <div class="ctrl-group feature-highlight">
                <span class="ctrl-title">双音轨独立混音与人声闪避（导出生效）</span>

                <div class="row-between">
                  <span class="ctrl-title">
                    系统音频增益（{formatDualAudioGainPct(
                      dualAudioMix.systemAudioGain,
                      dualAudioMix.muteSystemAudio
                    )}）
                  </span>
                  <button
                    type="button"
                    class="mini-chip"
                    class:danger={dualAudioMix.muteSystemAudio}
                    aria-pressed={dualAudioMix.muteSystemAudio}
                    aria-label={dualAudioMix.muteSystemAudio ? '取消静音系统音轨' : '静音系统音轨'}
                    onclick={() =>
                      (dualAudioMix = {
                        ...dualAudioMix,
                        muteSystemAudio: !dualAudioMix.muteSystemAudio,
                      })}
                  >
                    {dualAudioMix.muteSystemAudio ? '已静音' : '静音系统音'}
                  </button>
                </div>
                <input
                  type="range"
                  min="0"
                  max="2"
                  step="0.05"
                  value={dualAudioMix.systemAudioGain}
                  aria-label="调节系统音频独立增益（0% 到 200%）"
                  oninput={(e) =>
                    (dualAudioMix = {
                      ...dualAudioMix,
                      systemAudioGain: clampDualAudioGain(Number(e.currentTarget.value)),
                    })}
                />

                <div class="row-between">
                  <span class="ctrl-title">
                    摄像头 / 麦克风人声增益（{formatDualAudioGainPct(
                      dualAudioMix.cameraMicGain,
                      dualAudioMix.muteCameraMic
                    )}）
                  </span>
                  <button
                    type="button"
                    class="mini-chip"
                    class:danger={dualAudioMix.muteCameraMic}
                    aria-pressed={dualAudioMix.muteCameraMic}
                    aria-label={dualAudioMix.muteCameraMic
                      ? '取消静音摄像头麦克风人声'
                      : '静音摄像头麦克风人声'}
                    onclick={() =>
                      (dualAudioMix = {
                        ...dualAudioMix,
                        muteCameraMic: !dualAudioMix.muteCameraMic,
                      })}
                  >
                    {dualAudioMix.muteCameraMic ? '已静音' : '静音人声'}
                  </button>
                </div>
                <input
                  type="range"
                  min="0"
                  max="2"
                  step="0.05"
                  value={dualAudioMix.cameraMicGain}
                  aria-label="调节摄像头或麦克风人声独立增益（0% 到 200%）"
                  oninput={(e) =>
                    (dualAudioMix = {
                      ...dualAudioMix,
                      cameraMicGain: clampDualAudioGain(Number(e.currentTarget.value)),
                    })}
                />

                <label class="chk-row">
                  <input
                    type="checkbox"
                    checked={dualAudioMix.voiceDuckingEnabled}
                    aria-label="开启人声闪避自动压低背景系统音量"
                    onchange={(e) =>
                      (dualAudioMix = {
                        ...dualAudioMix,
                        voiceDuckingEnabled: e.currentTarget.checked,
                      })}
                  />
                  <span>人声闪避（解说说话时自动压低系统背景音）</span>
                </label>

                {#if dualAudioMix.voiceDuckingEnabled}
                  <label class="slider-row">
                    <span>闪避压低深度（{dualAudioMix.duckingReductionDb.toFixed(0)} dB）</span>
                    <input
                      type="range"
                      min="-24"
                      max="-3"
                      step="1"
                      value={dualAudioMix.duckingReductionDb}
                      aria-label="调节人声闪避压低背景音的分贝深度"
                      oninput={(e) =>
                        (dualAudioMix = {
                          ...dualAudioMix,
                          duckingReductionDb: Number(e.currentTarget.value),
                        })}
                    />
                  </label>
                {/if}
              </div>

            <!-- TAB 5: Studio Export & Cloud Short-Link Share -->
            {:else}
              <div class="ctrl-group export-hero">
                <span class="ctrl-title">演播室高清成片导出（极速硬件直出）</span>
                <div class="ratio-grid">
                  {#each [
                    ['mp4_h264', 'MP4 H.264'],
                    ['mp4_h265', 'MP4 H.265'],
                    ['gif', '优化 GIF'],
                  ] as [fmt, lbl]}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={exportFormat === fmt}
                      aria-label={`选择导出格式 ${lbl}`}
                      onclick={() => (exportFormat = fmt as StudioExportFormat)}
                    >
                      {lbl}
                    </button>
                  {/each}
                </div>

                {#if exportFormat !== 'gif'}
                  <div class="ratio-grid">
                    {#each [
                      ['source', '原画'],
                      ['720p', '720p'],
                      ['1080p', '1080p'],
                      ['4k', '4K 超清'],
                    ] as [res, lbl]}
                      <button
                        type="button"
                        class="mini-chip mono"
                        class:active={exportResolution === res}
                        aria-label={`选择导出分辨率 ${lbl}`}
                        onclick={() => (exportResolution = res as StudioExportResolution)}
                      >
                        {lbl}
                      </button>
                    {/each}
                  </div>
                  <div class="ratio-grid">
                    {#each [30, 60] as fps}
                      <button
                        type="button"
                        class="mini-chip mono"
                        class:active={exportFps === fps}
                        aria-label={`选择导出帧率 ${fps} FPS`}
                        onclick={() => (exportFps = fps)}
                      >
                        {fps} FPS
                      </button>
                    {/each}
                  </div>
                {/if}

                <label class="chk-row">
                  <input
                    type="checkbox"
                    bind:checked={exportUploadAfter}
                    aria-label="导出成片后自动上传至云盘图床并复制分享链接"
                  />
                  <span>导出后自动上传云盘 / NAS 并复制分享链接</span>
                </label>

                {#if exportProgress}
                  <div class="prog-box">
                    <div class="row-between">
                      <span>{exportProgress.stage}</span>
                      <span class="mono">{Math.round(exportProgress.percent)}%</span>
                    </div>
                    <div class="prog-bar">
                      <div
                        class="prog-fill"
                        style:width="{Math.min(100, exportProgress.percent)}%"
                      ></div>
                    </div>
                  </div>
                {/if}

                <button
                  type="button"
                  class="btn btn-primary export-main-btn"
                  disabled={Boolean(busyLabel)}
                  aria-label="开始渲染并导出最终演播室视频"
                  onclick={() => void handleExportStudio()}
                >
                  <Icon name="sparkles" size={15} />
                  {busyLabel || '渲染导出演播室成片'}
                </button>

                <button
                  type="button"
                  class="btn btn-sm btn-secondary export-main-btn"
                  disabled={Boolean(busyLabel)}
                  aria-label="一键上传至官方云闪传生成短链与空间点选批注页"
                  onclick={() => (showShareModal = true)}
                >
                  <Icon name="cloud" size={14} />
                  一键生成官方云闪传短链（支持画面打点批注）
                </button>

                {#if lastExportedUrl}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label="重新复制云端视频分享链接"
                    onclick={() => {
                      void copyTextToClipboard(lastExportedUrl);
                      statusMsg = '已重新复制云端分享链接';
                    }}
                  >
                    <Icon name="copy" size={13} />
                    复制云端链接
                  </button>
                {/if}
              </div>

              <div class="ctrl-group">
                <span class="ctrl-title">原片快捷工具与体积压缩</span>
                <div class="time-pair">
                  <label>
                    <span>GIF 起点 (秒)</span>
                    <input
                      type="number"
                      step="0.1"
                      min="0"
                      max={Math.max(1, totalSrcMs / 1000)}
                      value={segStartSec}
                      aria-label="设置快捷 GIF 起始秒数"
                      onchange={handleSegStartInput}
                    />
                  </label>
                  <label>
                    <span>GIF 终点 (秒)</span>
                    <input
                      type="number"
                      step="0.1"
                      min="0.5"
                      max={Math.max(1, totalSrcMs / 1000)}
                      value={segEndSec}
                      aria-label="设置快捷 GIF 结束秒数"
                      onchange={handleSegEndInput}
                    />
                  </label>
                </div>
                <div class="quick-grid">
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="免费导出原始 MP4 录屏文件"
                    onclick={() => void handleExportRaw()}
                  >
                    导出原片 MP4（免费）
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="压缩视频至 5MB 内适配微信发送"
                    onclick={() => void handleQuickTranscode('target_5mb_h264', '微信 5MB 极限压缩')}
                  >
                    压缩 ≤5MB（微信）
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="压缩视频至 10MB 内适配飞书钉钉"
                    onclick={() => void handleQuickTranscode('target_10mb_h264', '飞书 10MB 压缩')}
                  >
                    压缩 ≤10MB（飞书）
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="将当前时间起 8 秒原片快速转为 GIF"
                    onclick={() => void handleQuickSegmentGif()}
                  >
                    快捷片段转 GIF
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="将当前录屏视频加入中转暂存篮"
                    onclick={() => void handleAddVideoToShelf()}
                  >
                    加入中转暂存篮
                  </button>
                  {#if ffmpegReady}
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      disabled={Boolean(busyLabel)}
                      aria-label="导出 WebM 视频"
                      onclick={() => void handleQuickTranscode('ffmpeg_webm_vp9', 'WebM 视频导出')}
                    >
                      导出 WebM
                    </button>
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      disabled={Boolean(busyLabel)}
                      aria-label="提取视频 MP3 音频"
                      onclick={() => void handleQuickTranscode('ffmpeg_audio_mp3', 'MP3 音频提取')}
                    >
                      提取 MP3
                    </button>
                  {/if}
                </div>
              </div>

              <div class="ctrl-group">
                <span class="ctrl-title">录屏一键转图文 SOP 步骤手册</span>
                <input
                  type="text"
                  class="text-input"
                  bind:value={sopTitle}
                  placeholder="SOP 指南标题"
                  aria-label="输入 SOP 操作手册标题"
                />
                <div class="inline-row">
                  <select
                    class="text-input"
                    bind:value={sopFormat}
                    aria-label="选择 SOP 手册导出格式"
                  >
                    <option value="html">网页 HTML</option>
                    <option value="markdown">Markdown 文档</option>
                    <option value="pdf">分页 PDF</option>
                    <option value="long_image">竖版长图 PNG</option>
                  </select>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    disabled={Boolean(busyLabel)}
                    aria-label="从录屏提取关键帧生成图文 SOP 手册"
                    onclick={() => void handleExportVideoSop()}
                  >
                    生成 SOP 手册
                  </button>
                </div>
              </div>
            {/if}
          </div>
        </aside>
      {/if}
    </div>
  {/if}

  {#if statusMsg && !isPlayerFullscreen}
    <footer class="status-strip" role="status" aria-live="polite">{statusMsg}</footer>
  {/if}
</div>

{#if showSrtModal}
  <div
    class="srt-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) showSrtModal = false;
    }}
  >
    <div class="srt-modal" role="dialog" aria-modal="true" aria-label="导入 SRT 或 VTT 字幕">
      <h4>粘贴 SRT / WebVTT 字幕内容</h4>
      <textarea
        rows="8"
        class="text-input mono"
        bind:value={srtDraft}
        placeholder={"1\n00:00:01,000 --> 00:00:03,500\n欢迎使用瞬贴演播室"}
        aria-label="粘贴 SRT 或 VTT 格式字幕文本"
      ></textarea>
      <div class="row-between">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="取消导入字幕"
          onclick={() => (showSrtModal = false)}
        >
          取消
        </button>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          aria-label="解析并导入字幕到时间轴"
          onclick={() => void handleImportSrt()}
        >
          解析并导入
        </button>
      </div>
    </div>
  </div>
{/if}

{#if session}
  <ShareLinkModal
    open={showShareModal}
    defaultTitle="瞬贴演播室录屏分享"
    defaultBrandName="瞬贴 PinShot"
    initialFilePath={lastExportedFilePath || session.videoPath}
    initialMimeType={lastExportedFilePath.toLowerCase().endsWith('.gif') ? 'image/gif' : 'video/mp4'}
    mediaKind={lastExportedFilePath.toLowerCase().endsWith('.gif') ? 'image' : 'video'}
    width={session.width}
    height={session.height}
    onClose={() => (showShareModal = false)}
  />
{/if}

<style>
  :global(html),
  :global(body) {
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    background: #0b1120;
    color: #f1f5f9;
    overflow: hidden;
  }

  .studio-shell {
    width: 100vw;
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: #0b1120;
    color: #f1f5f9;
  }

  .studio-shell.is-fullscreen .canvas-stage {
    padding: 0;
    background: #020617;
  }

  .studio-top {
    height: 52px;
    padding: 0 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    background: #0f172a;
    border-bottom: 1px solid rgba(148, 163, 184, 0.16);
    flex-shrink: 0;
  }

  .brand-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .brand-badge {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: linear-gradient(135deg, #2563eb 0%, #0ea5e9 100%);
    color: #fff;
    flex-shrink: 0;
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .brand-copy strong {
    font-size: 13.5px;
    line-height: 1.2;
  }

  .meta-line {
    font-size: 11px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .top-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .empty-stage {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: #94a3b8;
  }

  .workspace-grid {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .stage-column {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .canvas-stage {
    position: relative;
    flex: 1;
    min-height: 210px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 14px;
    background: radial-gradient(circle at 50% 45%, #162033 0%, #090e1a 100%);
    overflow: hidden;
  }

  .studio-canvas,
  .raw-video {
    max-width: 100%;
    max-height: 100%;
    border-radius: 10px;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.52);
    object-fit: contain;
  }

  .studio-canvas.pick-focus {
    cursor: crosshair;
  }

  .hidden-src {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .fs-exit-btn {
    position: absolute;
    top: 16px;
    right: 16px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: 99px;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: rgba(15, 23, 42, 0.85);
    color: #fff;
    font-size: 12px;
    cursor: pointer;
  }

  .transport-bar {
    min-height: 44px;
    padding: 4px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: #111827;
    border-top: 1px solid rgba(148, 163, 184, 0.14);
    border-bottom: 1px solid rgba(148, 163, 184, 0.14);
    flex-shrink: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .transport-bar::-webkit-scrollbar {
    display: none;
  }

  .transport-left,
  .transport-tools {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .icon-pill {
    width: 30px;
    height: 30px;
    border-radius: 99px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    cursor: pointer;
  }

  .icon-pill.primary {
    background: #2563eb;
    color: #fff;
  }

  .time-readout {
    font-size: 12px;
    color: #e2e8f0;
    margin-left: 4px;
  }

  .tool-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.2);
    background: rgba(255, 255, 255, 0.06);
    color: #e2e8f0;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .tool-chip:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
  }

  .tool-chip.accent {
    background: rgba(37, 99, 235, 0.22);
    border-color: rgba(56, 189, 248, 0.42);
    color: #bae6fd;
  }

  .tool-chip.accent:hover:not(:disabled) {
    background: rgba(37, 99, 235, 0.38);
    color: #ffffff;
  }

  .timeline-dock {
    padding: 10px 14px 12px;
    background: #0f172a;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }

  .timeline-ruler {
    position: relative;
    height: 24px;
    margin-left: 68px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.05);
    cursor: pointer;
    user-select: none;
  }

  .ruler-ticks {
    height: 100%;
    padding: 0 8px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10px;
    color: #94a3b8;
  }

  .marker-pin {
    position: absolute;
    top: -2px;
    transform: translateX(-50%);
    padding: 0 3px;
    border: none;
    background: transparent;
    color: #f59e0b;
    font-size: 12px;
    cursor: pointer;
    z-index: 3;
  }

  .playhead-line {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: #ef4444;
    pointer-events: none;
    z-index: 4;
  }

  .playhead-hair {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1.5px;
    background: rgba(239, 68, 68, 0.85);
    pointer-events: none;
    z-index: 3;
  }

  .track-row {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
  }

  .track-row.waveform-row {
    height: 26px;
  }

  .track-label {
    width: 60px;
    font-size: 11px;
    font-weight: 600;
    color: #94a3b8;
    text-align: right;
    flex-shrink: 0;
  }

  .track-lane {
    position: relative;
    flex: 1;
    height: 100%;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(148, 163, 184, 0.14);
    overflow: hidden;
  }

  .waveform-lane {
    cursor: pointer;
    background: rgba(15, 23, 42, 0.82);
  }

  .wave-bars {
    position: absolute;
    inset: 2px 3px;
    display: flex;
    align-items: flex-end;
    gap: 1px;
  }

  .wave-bar {
    flex: 1;
    min-width: 1px;
    border-radius: 1px 1px 0 0;
    background: rgba(100, 116, 139, 0.36);
  }

  .wave-bar.kept {
    background: rgba(56, 189, 248, 0.65);
  }

  .wave-bar.kept.above {
    background: #22c55e;
  }

  .wave-threshold-line {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: rgba(245, 158, 11, 0.55);
    pointer-events: none;
  }

  .clip-block,
  .zoom-block,
  .ann-block,
  .cap-block,
  .pip-block {
    position: absolute;
    top: 2px;
    bottom: 2px;
    border-radius: 5px;
    border: 1.5px solid transparent;
    padding: 0 6px;
    display: flex;
    align-items: center;
    overflow: hidden;
    cursor: pointer;
    color: #fff;
    font-size: 10.5px;
    font-weight: 700;
  }

  .pip-block {
    background: linear-gradient(90deg, rgba(14, 165, 233, 0.84), rgba(20, 184, 166, 0.84));
  }

  .pip-block.hidden-pip {
    background: repeating-linear-gradient(
      -45deg,
      rgba(100, 116, 139, 0.25),
      rgba(100, 116, 139, 0.25) 6px,
      rgba(15, 23, 42, 0.55) 6px,
      rgba(15, 23, 42, 0.55) 12px
    );
    color: #94a3b8;
  }

  .clip-block {
    background: rgba(37, 99, 235, 0.72);
  }

  .clip-block.deleted {
    background: repeating-linear-gradient(
      -45deg,
      rgba(100, 116, 139, 0.25),
      rgba(100, 116, 139, 0.25) 6px,
      rgba(30, 41, 59, 0.45) 6px,
      rgba(30, 41, 59, 0.45) 12px
    );
    color: #94a3b8;
  }

  .zoom-block {
    background: linear-gradient(90deg, rgba(168, 85, 247, 0.85), rgba(99, 102, 241, 0.85));
  }

  .ann-block {
    background: rgba(245, 158, 11, 0.78);
    color: #0f172a;
  }

  .cap-block {
    background: rgba(16, 185, 129, 0.78);
    color: #022c22;
  }

  .clip-block.selected,
  .zoom-block.selected,
  .ann-block.selected,
  .cap-block.selected,
  .pip-block.selected {
    border-color: #ffffff;
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.45);
  }

  .block-text {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .seg-toolbar {
    margin-left: 68px;
    padding: 5px 10px;
    border-radius: 7px;
    background: rgba(30, 41, 59, 0.85);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .seg-meta {
    font-size: 11px;
    color: #cbd5e1;
  }

  .seg-btns {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .inspector-panel {
    width: 344px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: #111827;
    border-left: 1px solid rgba(148, 163, 184, 0.16);
    overflow: hidden;
  }

  .insp-tabs {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 2px;
    padding: 6px;
    background: #0f172a;
    border-bottom: 1px solid rgba(148, 163, 184, 0.16);
  }

  .pip-seg-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .pip-seg-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.65);
    border: 1px solid rgba(148, 163, 184, 0.16);
  }

  .pip-seg-time {
    font-size: 11px;
    color: #cbd5e1;
  }

  .insp-tab {
    padding: 6px 4px;
    border-radius: 7px;
    border: none;
    background: transparent;
    color: #94a3b8;
    font-size: 11.5px;
    font-weight: 700;
    cursor: pointer;
  }

  .insp-tab.active {
    background: #2563eb;
    color: #fff;
  }

  .insp-body {
    flex: 1;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .ctrl-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid rgba(148, 163, 184, 0.12);
  }

  .ctrl-group.feature-highlight {
    padding: 10px;
    border-radius: 11px;
    background: rgba(37, 99, 235, 0.1);
    border: 1px solid rgba(56, 189, 248, 0.28);
  }

  .ctrl-title {
    font-size: 11.5px;
    font-weight: 700;
    color: #cbd5e1;
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .bg-swatch {
    height: 44px;
    border-radius: 9px;
    border: 2px solid transparent;
    display: flex;
    align-items: flex-end;
    padding: 4px 6px;
    cursor: pointer;
    overflow: hidden;
  }

  .bg-swatch.active {
    border-color: #ffffff;
    box-shadow: 0 0 0 2px #2563eb;
  }

  .bg-swatch span {
    font-size: 10px;
    font-weight: 700;
    color: #fff;
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.75);
  }

  .ratio-grid,
  .quick-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .mini-chip {
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid rgba(148, 163, 184, 0.22);
    background: rgba(255, 255, 255, 0.06);
    color: #e2e8f0;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }

  .mini-chip.active {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }

  .mini-chip.danger {
    background: rgba(239, 68, 68, 0.22);
    border-color: rgba(239, 68, 68, 0.45);
    color: #fecaca;
  }

  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: #cbd5e1;
  }

  .chk-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: #e2e8f0;
    cursor: pointer;
  }

  .color-pair {
    flex-direction: row;
    gap: 14px;
  }

  .color-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: #cbd5e1;
  }

  .sub-box {
    padding: 10px;
    border-radius: 10px;
    background: rgba(30, 41, 59, 0.65);
    border: 1px solid rgba(148, 163, 184, 0.16);
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 11.5px;
  }

  .row-between {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .inline-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .time-pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .time-pair label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
    color: #94a3b8;
  }

  .time-pair input[type='number'],
  .text-input {
    width: 100%;
    padding: 6px 8px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.25);
    background: #0f172a;
    color: #f8fafc;
    font-size: 12px;
    box-sizing: border-box;
  }

  .hint-sm {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: #94a3b8;
  }

  .highlight-note {
    color: #86efac;
  }

  .export-hero {
    padding: 10px;
    border-radius: 12px;
    background: rgba(37, 99, 235, 0.1);
    border: 1px solid rgba(59, 130, 246, 0.35);
  }

  .export-main-btn {
    width: 100%;
    justify-content: center;
    padding: 10px 14px;
    font-weight: 700;
  }

  .prog-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11.5px;
    color: #93c5fd;
  }

  .prog-bar {
    height: 7px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.8);
    overflow: hidden;
  }

  .prog-fill {
    height: 100%;
    background: linear-gradient(90deg, #38bdf8, #2563eb);
    transition: width 120ms ease;
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.08);
  }

  .seg-btn {
    padding: 4px 10px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: #94a3b8;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .seg-btn.active {
    background: #2563eb;
    color: #fff;
  }

  .status-strip {
    padding: 6px 16px;
    background: #0f172a;
    border-top: 1px solid rgba(148, 163, 184, 0.16);
    font-size: 12px;
    color: #93c5fd;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 0;
  }

  .srt-backdrop {
    position: fixed;
    inset: 0;
    z-index: 120;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    background: rgba(2, 6, 23, 0.68);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  .srt-modal {
    width: min(520px, 92vw);
    padding: 18px;
    border-radius: 14px;
    background: #1e293b;
    color: #f1f5f9;
    border: 1px solid rgba(148, 163, 184, 0.28);
    box-shadow: 0 20px 50px rgba(2, 6, 23, 0.65);
    animation: studio-modal-in 160ms cubic-bezier(0.22, 1, 0.36, 1);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .srt-modal h4 {
    margin: 0;
    font-size: 14px;
    color: #f8fafc;
  }

  .studio-shell :global(.btn-secondary),
  .srt-modal :global(.btn-secondary) {
    background: rgba(30, 41, 59, 0.92);
    color: #e2e8f0;
    border: 1px solid rgba(148, 163, 184, 0.28);
    box-shadow: none;
  }

  .studio-shell :global(.btn-secondary:hover:not(:disabled)),
  .srt-modal :global(.btn-secondary:hover:not(:disabled)) {
    background: rgba(51, 65, 85, 0.96);
    border-color: rgba(148, 163, 184, 0.48);
    color: #ffffff;
  }

  .key-block {
    position: absolute;
    top: 3px;
    bottom: 3px;
    min-width: 34px;
    border-radius: 5px;
    border: 1px solid rgba(56, 189, 248, 0.65);
    background: rgba(14, 165, 233, 0.28);
    color: #e0f2fe;
    font-size: 10px;
    font-weight: 700;
    padding: 0 5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .key-block.selected {
    background: rgba(2, 132, 199, 0.85);
    border-color: #ffffff;
    color: #ffffff;
  }
</style>
