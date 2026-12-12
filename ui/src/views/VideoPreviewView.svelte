<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    addToStagingShelf,
    closeVideoExportStudio,
    convertVideoSegmentToGif,
    exportActiveVideoRaw,
    exportOperationGuide,
    extractVideoCoverAt,
    extractVideoSopFrames,
    frameUrl,
    getActiveVideoExport,
    getAppSettings,
    getEntitlementStatus,
    getFfmpegPluginStatus,
    isTauriRuntime,
    mediaUrl,
    openPaywall,
    resolveSaveTargetPath,
    subscribeEvent,
    transcodeActiveVideo,
    trimSpeedVideoWithFfmpeg,
  } from '../lib/api';
  import {
    createDefaultEntitlementStatus,
    formatFileSize,
    previewFilenameTemplate,
    type EntitlementStatus,
    type FfmpegPluginStatus,
    type OperationGuideFormat,
    type VideoExportSession,
    type VideoTranscodeProfile,
  } from '../lib/types';
  import { clampVideoSegment, formatSecondsPrecise } from '../lib/videoSegment';

  let session = $state<VideoExportSession | null>(null);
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
  let busyLabel = $state('');
  let statusMsg = $state('');

  // Interactive HTML5 video playback, non-occluding transport controls & native OS fullscreen
  let videoEl = $state<HTMLVideoElement | null>(null);
  let videoFallbackToCover = $state(false);
  let isPlaying = $state(false);
  let isMuted = $state(false);
  let isPlayerFullscreen = $state(false);
  let immersiveFill = $state(false);
  let wasWinFullscreen = false;
  let wasWinMaximized = false;
  let currentTimeSec = $state(0);
  let detectedDurationSec = $state(0);
  let durationKnownAtInit = $state(false);
  let segStartSec = $state(0);
  let segEndSec = $state(6);
  let speedMultiplier = $state<1.0 | 1.5 | 2.0 | 4.0 | 8.0>(1.0);
  let sopMarksSec = $state<number[]>([]);
  let sopFormat = $state<OperationGuideFormat>('html');
  let sopTitle = $state('录屏操作步骤指南');

  const isPro = $derived(entitlement.isPro);
  const ffmpegReady = $derived(ffmpegStatus.installed && ffmpegStatus.verified);
  const totalDurationSec = $derived.by(() => {
    const fromSession = (session?.durationMs ?? 0) / 1000;
    return Math.max(0.1, detectedDurationSec > 0 ? detectedDurationSec : fromSession);
  });
  const clampedSegment = $derived(
    clampVideoSegment(segStartSec, segEndSec, totalDurationSec, 0.5)
  );
  const videoStreamSrc = $derived(session?.mediaId ? mediaUrl(session.mediaId) : '');

  function syncSegmentDefaults(next: VideoExportSession | null): void {
    videoFallbackToCover = false;
    isPlaying = false;
    isMuted = false;
    currentTimeSec = 0;
    sopMarksSec = [];
    const rawDurSec = (next?.durationMs ?? 0) / 1000;
    durationKnownAtInit = Number.isFinite(rawDurSec) && rawDurSec > 0;
    const dur = Math.max(0.5, rawDurSec);
    detectedDurationSec = dur;
    segStartSec = 0;
    segEndSec = Math.round(Math.min(dur, 12) * 10) / 10;
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const refresh = async (): Promise<void> => {
      if (disposed) return;
      const [s, e, f] = await Promise.all([
        getActiveVideoExport(),
        getEntitlementStatus(),
        getFfmpegPluginStatus(),
      ]);
      if (disposed) return;
      const changedPath = s?.videoPath !== session?.videoPath;
      session = s;
      entitlement = e;
      ffmpegStatus = f;
      if (changedPath) {
        syncSegmentDefaults(s);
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
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
      if (isPlayerFullscreen && isTauriRuntime() && !wasWinFullscreen) {
        void getCurrentWindow()
          .setFullscreen(false)
          .catch(() => {});
      }
    };
  });

  function togglePlayPause(): void {
    if (!videoEl) return;
    if (videoEl.paused || videoEl.ended) {
      void videoEl.play().catch(() => {});
    } else {
      videoEl.pause();
    }
  }

  function handleSeekInput(e: Event & { currentTarget: HTMLInputElement }): void {
    const rawVal = Number(e.currentTarget.value);
    const nextSec = Number.isFinite(rawVal)
      ? Math.max(0, Math.min(totalDurationSec, rawVal))
      : 0;
    currentTimeSec = nextSec;
    if (videoEl) {
      videoEl.currentTime = nextSec;
    }
  }

  function toggleMute(): void {
    if (!videoEl) return;
    videoEl.muted = !videoEl.muted;
    isMuted = videoEl.muted;
  }

  async function enterPlayerFullscreen(): Promise<void> {
    if (isPlayerFullscreen) return;
    isPlayerFullscreen = true;
    immersiveFill = false;
    if (isTauriRuntime()) {
      try {
        const win = getCurrentWindow();
        wasWinFullscreen = await win.isFullscreen().catch(() => false);
        wasWinMaximized = await win.isMaximized().catch(() => false);
        if (!wasWinFullscreen) {
          await win.setFullscreen(true);
        }
      } catch {
        // Keep in-window fullscreen stage cleanly if OS call fails
      }
    }
  }

  async function exitPlayerFullscreen(): Promise<void> {
    if (!isPlayerFullscreen) return;
    isPlayerFullscreen = false;
    immersiveFill = false;
    if (isTauriRuntime()) {
      try {
        const win = getCurrentWindow();
        if (!wasWinFullscreen) {
          await win.setFullscreen(false);
          if (wasWinMaximized) {
            await win.maximize().catch(() => {});
          }
        }
      } catch {
        // Ignore window restore errors
      }
    }
  }

  async function togglePlayerFullscreen(): Promise<void> {
    if (isPlayerFullscreen) {
      await exitPlayerFullscreen();
    } else {
      await enterPlayerFullscreen();
    }
  }

  async function handleCloseStudio(): Promise<void> {
    if (isPlayerFullscreen) {
      await exitPlayerFullscreen();
    }
    await closeVideoExportStudio();
  }

  function errText(err: unknown): string {
    return typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
  }

  function handleVideoTimeUpdate(): void {
    if (videoEl) {
      currentTimeSec = videoEl.currentTime;
    }
  }

  function handleVideoMetadata(): void {
    if (videoEl && Number.isFinite(videoEl.duration) && videoEl.duration > 0) {
      detectedDurationSec = videoEl.duration;
      if (!durationKnownAtInit) {
        durationKnownAtInit = true;
        segStartSec = 0;
        segEndSec = Math.round(Math.min(videoEl.duration, 12) * 10) / 10;
      } else if (segEndSec <= segStartSec || segEndSec > videoEl.duration) {
        segEndSec = Math.round(Math.min(videoEl.duration, 15) * 10) / 10;
      }
    }
  }

  function handleSegStartInput(e: Event & { currentTarget: HTMLInputElement }): void {
    const rawVal = Number(e.currentTarget.value);
    const minSpan = Math.min(0.5, totalDurationSec);
    const maxStart = Math.max(0, Math.round((totalDurationSec - minSpan) * 10) / 10);
    const nextStart = Math.max(0, Math.min(maxStart, Math.round(rawVal * 10) / 10));
    segStartSec = nextStart;
    if (segEndSec < nextStart + minSpan) {
      segEndSec = Math.min(totalDurationSec, Math.round((nextStart + minSpan) * 10) / 10);
    }
    e.currentTarget.value = String(segStartSec);
  }

  function handleSegEndInput(e: Event & { currentTarget: HTMLInputElement }): void {
    const rawVal = Number(e.currentTarget.value);
    const minSpan = Math.min(0.5, totalDurationSec);
    const minEnd = Math.min(totalDurationSec, minSpan);
    const nextEnd = Math.max(minEnd, Math.min(totalDurationSec, Math.round(rawVal * 10) / 10));
    segEndSec = nextEnd;
    if (segStartSec > nextEnd - minSpan) {
      segStartSec = Math.max(0, Math.round((nextEnd - minSpan) * 10) / 10);
    }
    e.currentTarget.value = String(segEndSec);
  }

  function setStartFromPlayhead(): void {
    const next = clampVideoSegment(currentTimeSec, Math.max(currentTimeSec + 0.5, segEndSec), totalDurationSec, 0.5);
    segStartSec = next.startSec;
    segEndSec = next.endSec;
  }

  function setEndFromPlayhead(): void {
    const next = clampVideoSegment(Math.min(segStartSec, Math.max(0, currentTimeSec - 0.5)), currentTimeSec, totalDurationSec, 0.5);
    segStartSec = next.startSec;
    segEndSec = next.endSec;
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
    const timeMs = Math.max(0, Math.round(currentTimeSec * 1000));
    busyLabel = pinAfter
      ? `正在截取 ${formatSecondsPrecise(currentTimeSec)} 播放帧并贴图…`
      : `正在导出 ${formatSecondsPrecise(currentTimeSec)} 播放帧 PNG…`;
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
        timeMs,
        pinAfter,
        targetPath,
      });
      statusMsg = pinAfter
        ? `已将 ${formatSecondsPrecise(currentTimeSec)} 帧置顶贴图`
        : `当前播放帧已保存：${out}`;
    } catch (err) {
      statusMsg = `截取播放帧失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleExportSegmentGif(): Promise<void> {
    if (!session) return;
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    const seg = clampVideoSegment(segStartSec, segEndSec, totalDurationSec, 0.5, 15);
    busyLabel = `正在将 ${formatSecondsPrecise(seg.startSec)}–${formatSecondsPrecise(seg.endSec)} 转为循环 GIF…`;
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
      statusMsg = `片段 GIF 已导出（零 FFmpeg）：${out}`;
    } catch (err) {
      statusMsg = `片段转 GIF 失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleTrimAndSpeedMp4(): Promise<void> {
    if (!session) return;
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    const seg = clampedSegment;
    busyLabel = ffmpegReady
      ? `正在裁剪并按 ${speedMultiplier.toFixed(1)}× 导出 MP4…`
      : `正在使用原生硬件引擎裁剪并按 ${speedMultiplier.toFixed(1)}× 导出 MP4（零 FFmpeg）…`;
    try {
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, `trim_${speedMultiplier}x`),
        'mp4',
        'MP4 视频'
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const out = await trimSpeedVideoWithFfmpeg({
        videoPath: session.videoPath,
        startSec: seg.startSec,
        endSec: seg.endSec,
        speedMultiplier,
        targetPath,
      });
      statusMsg = `裁剪倍速 MP4 已导出：${out}`;
    } catch (err) {
      statusMsg = `裁剪倍速失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  async function handleTranscode(profile: VideoTranscodeProfile, title: string): Promise<void> {
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    busyLabel = `正在执行 ${title}…`;
    try {
      const st = await getAppSettings();
      const ext =
        profile === 'ffmpeg_webm_vp9'
          ? 'webm'
          : profile === 'ffmpeg_audio_mp3'
            ? 'mp3'
            : 'mp4';
      const filterName =
        ext === 'webm' ? 'WebM 视频' : ext === 'mp3' ? 'MP3 音频' : 'MP4 视频';
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, profile),
        ext,
        filterName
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

  function addCurrentSopMark(): void {
    const rounded = Math.round(currentTimeSec * 10) / 10;
    if (sopMarksSec.some((s) => Math.abs(s - rounded) < 0.25)) {
      statusMsg = `时间点 ${formatSecondsPrecise(rounded)} 已在步骤列表中`;
      return;
    }
    sopMarksSec = [...sopMarksSec, rounded].sort((a, b) => a - b).slice(0, 16);
    statusMsg = `已标记第 ${sopMarksSec.length} 步关键帧 (${formatSecondsPrecise(rounded)})`;
  }

  function removeSopMark(sec: number): void {
    sopMarksSec = sopMarksSec.filter((s) => s !== sec);
  }

  async function handleExportVideoToSop(): Promise<void> {
    if (!session) return;
    if (!isPro) {
      await openPaywall('guide_export', false);
      return;
    }
    try {
      const st = await getAppSettings();
      const ext =
        sopFormat === 'markdown' ? 'md' : sopFormat === 'long_image' ? 'png' : sopFormat;
      const filterName =
        sopFormat === 'html'
          ? 'HTML 图文手册'
          : sopFormat === 'markdown'
            ? 'Markdown 手册'
            : sopFormat === 'long_image'
              ? '竖版长图 SOP (PNG)'
              : 'PDF 手册';
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'video_sop'),
        ext,
        filterName
      );
      if (targetPath === null) {
        return;
      }
      busyLabel = '正在抽取录屏关键帧并生成图文 SOP 步骤手册…';
      const timestampsMs = sopMarksSec.map((s) => Math.round(s * 1000));
      const frames = await extractVideoSopFrames({
        videoPath: session.videoPath,
        timestampsMs,
      });
      if (frames.length === 0) {
        statusMsg = '未能从视频中抽取到步骤关键帧';
        return;
      }
      const res = await exportOperationGuide({
        title: sopTitle.trim() || '录屏操作步骤指南',
        subtitle: `由瞬贴 PinShot 自动抽取 ${frames.length} 步关键画面生成`,
        format: sopFormat,
        steps: frames.map((item, idx) => ({
          historyId: item.id,
          title: `步骤 ${idx + 1}：${item.title}`,
          note: '根据录屏关键画面自动生成，可直接用于操作文档或工单复现说明。',
        })),
        uploadImages: false,
        targetPath: targetPath ?? null,
      });
      statusMsg = `图文步骤 SOP（共 ${res.stepCount} 步）已生成：${res.outputPath}`;
    } catch (err) {
      statusMsg = `生成图文 SOP 失败：${errText(err)}`;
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
        title: `录屏 ${session.width}×${session.height} (${formatFileSize(session.fileSizeBytes)})`,
        previewText: session.videoPath,
        frameId: session.coverFrameId || '',
        filePath: session.videoPath,
        textContent: '',
        createdAt: Date.now(),
      });
      statusMsg = '已将当前录屏加入「中转暂存篮」，可在主窗口统一整理分发';
    } catch (err) {
      statusMsg = `加入暂存篮失败：${errText(err)}`;
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      if (isPlayerFullscreen) {
        e.preventDefault();
        void exitPlayerFullscreen();
        return;
      }
      if (typeof document !== 'undefined' && document.fullscreenElement) return;
      if (busyLabel) return;
      void handleCloseStudio();
      return;
    }
    const target = e.target;
    const isTextEditable =
      (target instanceof HTMLInputElement && target.type !== 'range' && target.type !== 'checkbox') ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement;
    if (isTextEditable || !videoEl || !videoStreamSrc || videoFallbackToCover) return;
    if (e.key === ' ') {
      e.preventDefault();
      togglePlayPause();
    } else if (e.key.toLowerCase() === 'f') {
      e.preventDefault();
      void togglePlayerFullscreen();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="studio">
  <header class="head studio-header">
    <div class="studio-header-main">
      <h1 class="studio-header-title">
        <span class="title-icon-badge"><Icon name="video" size={16} /></span>
        录屏导出与视频工作台
      </h1>
      <p class="studio-header-sub">HTTP 206 实时流畅回放 · 任意播放帧截取 · 零 FFmpeg 片段转 GIF 与硬件转码</p>
    </div>
    <button
      type="button"
      class="btn btn-secondary"
      aria-label="关闭视频工作台窗口"
      onclick={() => void handleCloseStudio()}
    >
      <Icon name="x" size={14} />
      关闭
    </button>
  </header>

  {#if !session}
    <div class="empty card">未检测到活动录屏会话，请从历史记录或新录屏打开。</div>
  {:else}
    <div class="workspace">
      <!-- Left: Unobstructed HTML5 Video Stage + Dedicated Non-Occluding Transport Bar + True Native Fullscreen -->
      <section
        class="preview-pane card"
        class:is-fullscreen={isPlayerFullscreen}
        class:immersive-fill={isPlayerFullscreen && immersiveFill}
      >
        <div class="cover-box">
          {#if videoStreamSrc && !videoFallbackToCover}
            <video
              bind:this={videoEl}
              class="video-player"
              src={videoStreamSrc}
              poster={session.coverFrameId ? frameUrl(session.coverFrameId) : undefined}
              playsinline
              preload="metadata"
              aria-label="录制视频交互预览播放器"
              onclick={togglePlayPause}
              ondblclick={() => void togglePlayerFullscreen()}
              onplay={() => (isPlaying = true)}
              onpause={() => (isPlaying = false)}
              onended={() => (isPlaying = false)}
              onvolumechange={() => {
                if (videoEl) isMuted = videoEl.muted;
              }}
              ontimeupdate={handleVideoTimeUpdate}
              onloadedmetadata={handleVideoMetadata}
              onerror={() => (videoFallbackToCover = true)}
            >
              <track kind="captions" />
            </video>
            {#if isPlayerFullscreen && immersiveFill}
              <div class="fs-floating-pill">
                <button
                  type="button"
                  class="transport-btn"
                  aria-label="恢复显示底部播放控制栏"
                  onclick={() => (immersiveFill = false)}
                >
                  显示控制栏
                </button>
                <button
                  type="button"
                  class="transport-btn"
                  aria-label="退出全屏视频预览"
                  onclick={() => void exitPlayerFullscreen()}
                >
                  <Icon name="minimize" size={13} />
                  退出全屏 (Esc)
                </button>
              </div>
            {/if}
          {:else if session.coverFrameId}
            <img src={frameUrl(session.coverFrameId)} alt="录屏视频封面预览" class="cover-img" />
          {:else}
            <div class="cover-placeholder"><Icon name="video" size={20} /> {session.width}×{session.height}</div>
          {/if}
        </div>

        {#if videoStreamSrc && !videoFallbackToCover && !(isPlayerFullscreen && immersiveFill)}
          <div class="transport-bar" role="toolbar" aria-label="录屏视频播放控制栏">
            <button
              type="button"
              class="transport-btn play-btn"
              aria-label={isPlaying ? '暂停视频播放' : '开始播放视频'}
              title={isPlaying ? '暂停 (Space)' : '播放 (Space)'}
              onclick={togglePlayPause}
            >
              <Icon name={isPlaying ? 'pause' : 'play'} size={13} />
            </button>
            <input
              type="range"
              class="transport-seek"
              min="0"
              max={totalDurationSec}
              step="0.05"
              value={Math.min(currentTimeSec, totalDurationSec)}
              aria-label="拖动调整录屏回放进度"
              oninput={handleSeekInput}
            />
            <span class="transport-time mono">
              {formatSecondsPrecise(currentTimeSec)} / {formatSecondsPrecise(totalDurationSec)}
            </span>
            <button
              type="button"
              class="transport-btn"
              disabled={!session.hasAudio}
              aria-label={!session.hasAudio ? '当前录屏无音轨' : isMuted ? '取消视频静音' : '视频静音'}
              title={!session.hasAudio ? '当前录屏未包含音轨' : isMuted ? '取消静音' : '静音'}
              onclick={toggleMute}
            >
              <Icon name={!session.hasAudio || isMuted ? 'volume-x' : 'volume-2'} size={13} />
            </button>
            {#if isPlayerFullscreen}
              <button
                type="button"
                class="transport-btn"
                aria-label="隐藏底部控制栏并铺满全屏画面"
                title="隐藏底部控制栏铺满屏幕"
                onclick={() => (immersiveFill = true)}
              >
                铺满
              </button>
            {/if}
            <button
              type="button"
              class="transport-btn fs-btn"
              aria-label={isPlayerFullscreen ? '退出全屏视频预览' : '全屏预览录制视频'}
              title={isPlayerFullscreen ? '退出全屏 (Esc / F)' : '全屏播放 (F / 双击画面)'}
              onclick={() => void togglePlayerFullscreen()}
            >
              <Icon name={isPlayerFullscreen ? 'minimize' : 'maximize'} size={13} />
              {isPlayerFullscreen ? '退出全屏' : '全屏'}
            </button>
          </div>
        {/if}

        <div class="meta-chips mono">
          <span class="chip">{session.codecPreset === 'h265_mp4' ? 'H.265 / HEVC' : 'H.264 / AVC'}</span>
          <span class="chip">{session.width}×{session.height}</span>
          <span class="chip chip-inline" class:audio-on={session.hasAudio}>
            <Icon name={session.hasAudio ? 'volume-2' : 'volume-x'} size={11} />
            {session.hasAudio ? '有声音 (AAC)' : '纯画面'}
          </span>
          <span class="chip">{formatSecondsPrecise(currentTimeSec)} / {formatSecondsPrecise(totalDurationSec)}</span>
          <span class="chip">{formatFileSize(session.fileSizeBytes)}</span>
        </div>

        <div class="frame-strip">
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={Boolean(busyLabel)}
            aria-label="截取当前播放时间点帧并保存为 PNG"
            onclick={() => handleExtractCurrentFrame(false)}
          >
            <Icon name="camera" size={13} />
            截取当前播放帧 ({formatSecondsPrecise(currentTimeSec)})
          </button>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={Boolean(busyLabel)}
            aria-label="截取当前播放帧并置顶贴图"
            onclick={() => handleExtractCurrentFrame(true)}
          >
            <Icon name="pin" size={13} />
            当前帧贴图
          </button>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={Boolean(busyLabel)}
            aria-label="将当前录屏视频加入中转暂存篮"
            onclick={handleAddVideoToShelf}
          >
            <Icon name="inbox" size={13} />
            存入暂存篮
          </button>
        </div>

        <div class="path-box mono selectable">{session.videoPath}</div>
      </section>

      <!-- Right: Free + Segment GIF/Trim + Pro Native + Optional FFmpeg Actions -->
      <section class="actions-pane">
        <div class="card group">
          <div class="group-title">
            <strong>基础导出</strong>
            <span class="badge-free">永久免费</span>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            disabled={Boolean(busyLabel)}
            aria-label="导出原始无损录制的 MP4 视频文件"
            onclick={handleExportRaw}
          >
            <Icon name="save" size={14} />
            导出原始 MP4
          </button>
        </div>

        <!-- Segment Selector for Zero-FFmpeg GIF & FFmpeg Trim/Speed -->
        <div class="card group">
          <div class="group-title">
            <strong>区间片段选择（GIF / 裁剪倍速）</strong>
            <span class="mono range-pill">
              {formatSecondsPrecise(clampedSegment.startSec)} → {formatSecondsPrecise(clampedSegment.endSec)}（{clampedSegment.durationSec.toFixed(1)}s）
            </span>
          </div>

          <div class="seg-sliders">
            <label class="slider-line">
              <span>起点</span>
              <input
                type="range"
                min="0"
                max={totalDurationSec}
                step="0.1"
                value={segStartSec}
                oninput={handleSegStartInput}
                aria-label="选择片段起始时间（秒）"
              />
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="将当前播放位置设为片段起点"
                onclick={setStartFromPlayhead}
              >
                当前点
              </button>
            </label>

            <label class="slider-line">
              <span>终点</span>
              <input
                type="range"
                min="0"
                max={totalDurationSec}
                step="0.1"
                value={segEndSec}
                oninput={handleSegEndInput}
                aria-label="选择片段结束时间（秒）"
              />
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="将当前播放位置设为片段终点"
                onclick={setEndFromPlayhead}
              >
                当前点
              </button>
            </label>
          </div>

          <button
            type="button"
            class="btn btn-soft"
            disabled={Boolean(busyLabel)}
            aria-label="将选中的视频片段无 FFmpeg 转为循环 GIF 动图"
            onclick={handleExportSegmentGif}
          >
            🎞 将选中片段转为循环 GIF（零 FFmpeg）{#if !isPro} · PRO{/if}
          </button>

          <div class="trim-bar">
            <div class="speed-seg" role="group" aria-label="选择视频导出倍速">
              {#each [1.0, 1.5, 2.0, 4.0, 8.0] as spd}
                <button
                  type="button"
                  class="spd-btn mono"
                  class:active={speedMultiplier === spd}
                  aria-label={`导出倍速 ${spd} 倍`}
                  onclick={() => (speedMultiplier = spd as 1.0 | 1.5 | 2.0 | 4.0 | 8.0)}
                >
                  {spd === 4 || spd === 8 ? `${spd}×` : `${spd.toFixed(1)}×`}
                </button>
              {/each}
            </div>
            <button
              type="button"
              class="btn btn-secondary trim-btn"
              disabled={Boolean(busyLabel)}
              aria-label="精准裁剪并按倍速导出 MP4（支持零 FFmpeg 原生硬件加速）"
              onclick={handleTrimAndSpeedMp4}
            >
              ✂ 裁剪倍速导出 MP4 ({speedMultiplier.toFixed(1)}×){ffmpegReady ? '' : ' · 零 FFmpeg'}
            </button>
          </div>
        </div>

        <div class="card group">
          <div class="group-title">
            <strong>原生硬件压缩转码（零 FFmpeg）</strong>
            {#if !isPro}<span class="badge-pro">PRO</span>{/if}
          </div>
          <div class="two-col">
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="极限压缩至约 5MB 以内，适配微信与工单附件限制"
              onclick={() => handleTranscode('target_5mb_h264', '≤5MB 微信/工单极限压缩')}
            >
              💬 ≤5MB 微信/工单版
            </button>
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="智能压缩至约 10MB 以内，适配飞书与文档直传"
              onclick={() => handleTranscode('target_10mb_h264', '≤10MB 飞书/文档压缩')}
            >
              🚀 ≤10MB 飞书/文档版
            </button>
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="硬件压缩为 720p H.264 轻量分享版"
              onclick={() => handleTranscode('compact720p_h264', '720p 轻量压缩版')}
            >
              📦 720p 轻量分享
            </button>
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="硬件转码为 1080p H.265 HEVC 高压缩版"
              onclick={() => handleTranscode('hevc1080p_h265', '1080p H.265 省体积')}
            >
              ⚡ 1080p H.265
            </button>
          </div>
        </div>

        <div class="card group">
          <div class="group-title">
            <strong>📖 录屏一键转图文步骤 SOP</strong>
            {#if !isPro}<span class="badge-pro">PRO</span>{/if}
          </div>
          <div class="sop-row">
            <input
              type="text"
              class="sop-title-input"
              bind:value={sopTitle}
              placeholder="输入 SOP 文档标题…"
              aria-label="录屏转图文 SOP 文档标题"
            />
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={Boolean(busyLabel)}
              aria-label="标记当前视频播放帧作为 SOP 步骤"
              onclick={addCurrentSopMark}
            >
              ＋ 标记步骤 ({formatSecondsPrecise(currentTimeSec)})
            </button>
          </div>
          {#if sopMarksSec.length > 0}
            <div class="sop-marks">
              {#each sopMarksSec as sec, idx (sec)}
                <button
                  type="button"
                  class="mark-chip mono"
                  title="点击移除该步骤时间点"
                  aria-label={`移除第 ${idx + 1} 步关键帧时间点 ${formatSecondsPrecise(sec)}`}
                  onclick={() => removeSopMark(sec)}
                >
                  #{idx + 1} {formatSecondsPrecise(sec)} ✕
                </button>
              {/each}
            </div>
          {:else}
            <div class="mini-tag">未手动标记时，将自动按时间均匀抽取 5 步关键操作截图生成手册</div>
          {/if}
          <div class="sop-export-row">
            <div class="speed-seg" role="group" aria-label="选择图文 SOP 导出格式">
              {#each ['html', 'markdown', 'pdf', 'long_image'] as fmt}
                <button
                  type="button"
                  class="spd-btn"
                  class:active={sopFormat === fmt}
                  aria-label={`选择导出 ${fmt === 'long_image' ? '竖版长图' : fmt.toUpperCase()} 格式 SOP 手册`}
                  onclick={() => (sopFormat = fmt as OperationGuideFormat)}
                >
                  {fmt === 'markdown' ? 'MD' : fmt === 'long_image' ? '长图' : fmt.toUpperCase()}
                </button>
              {/each}
            </div>
            <button
              type="button"
              class="btn btn-primary trim-btn"
              disabled={Boolean(busyLabel)}
              aria-label="根据录屏关键帧一键导出图文操作步骤 SOP 文档"
              onclick={handleExportVideoToSop}
            >
              <Icon name="sparkles" size={14} />
              一键生成图文 SOP ({sopMarksSec.length || 5} 步)
            </button>
          </div>
        </div>

        <div class="card group">
          <div class="group-title">
            <strong>按需 FFmpeg 专业扩展</strong>
            <span class="mini-tag">
              {ffmpegReady
                ? `${ffmpegStatus.sourceKind === 'system' ? '本机 FFmpeg 已就绪' : '插件已就绪'}`
                : '未启用（可在设置中一键检测本机 FFmpeg）'}
            </span>
          </div>
          <div class="two-col">
            <button
              type="button"
              class="btn btn-secondary"
              disabled={Boolean(busyLabel) || !ffmpegReady}
              aria-label="使用可选 FFmpeg 插件转码为 WebM VP9 视频"
              onclick={() => handleTranscode('ffmpeg_webm_vp9', 'WebM (VP9) 导出')}
            >
              <Icon name="globe" size={13} />
              导出 WebM (VP9)
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              disabled={Boolean(busyLabel) || !ffmpegReady}
              aria-label="使用可选 FFmpeg 插件提取纯 MP3 音频"
              onclick={() => handleTranscode('ffmpeg_audio_mp3', 'MP3 音频提取')}
            >
              <Icon name="music" size={13} />
              提取 MP3 音频
            </button>
          </div>
        </div>

        {#if busyLabel || session.transcoding}
          <div class="progress card">
            <span>{busyLabel || session.transcodeLabel || '正在处理中…'}</span>
            {#if session.transcodeProgress > 0}
              <span class="mono">{Math.round(session.transcodeProgress * 100)}%</span>
            {/if}
          </div>
        {/if}

        {#if statusMsg}
          <div class="status card selectable">{statusMsg}</div>
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .studio {
    width: 100%;
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow: hidden;
  }

  .head {
    flex-shrink: 0;
  }

  .title-icon-badge {
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .chip-inline {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .workspace {
    display: grid;
    grid-template-columns: minmax(0, 1.22fr) minmax(320px, 1fr);
    gap: 12px;
    flex: 1;
    min-height: 0;
    align-items: stretch;
  }

  .preview-pane {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .preview-pane.is-fullscreen {
    position: fixed;
    inset: 0;
    z-index: 9999;
    width: 100vw;
    height: 100vh;
    padding: 0;
    gap: 0;
    border-radius: 0;
    border: none;
    background: #000000;
  }

  .cover-box {
    flex: 1;
    min-height: 160px;
    border-radius: 10px;
    background: #0b0f17;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    position: relative;
  }

  .preview-pane.is-fullscreen .cover-box {
    min-height: 0;
    width: 100%;
    border-radius: 0;
    background: #000000;
  }

  .video-player,
  .cover-img {
    display: block;
    width: 100%;
    height: 100%;
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    background: #0b0f17;
    cursor: pointer;
  }

  .preview-pane.is-fullscreen .video-player,
  .preview-pane.is-fullscreen .cover-img {
    background: #000000;
  }

  .transport-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--hud-surface);
    border: 1px solid var(--hud-border);
    color: var(--text-on-hud);
    flex-shrink: 0;
  }

  .preview-pane.is-fullscreen .transport-bar {
    border-radius: 0;
    border-left: none;
    border-right: none;
    border-bottom: none;
    padding: 8px 16px;
    background: #0b1120;
  }

  .transport-btn {
    height: 28px;
    padding: 0 9px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.12);
    color: #f8fafc;
    font-size: 12px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .transport-btn:hover {
    background: rgba(255, 255, 255, 0.22);
  }

  .transport-btn.play-btn {
    min-width: 32px;
    background: var(--brand-primary);
    color: #ffffff;
  }

  .transport-btn.play-btn:hover {
    background: var(--brand-hover);
  }

  .transport-seek {
    flex: 1;
    min-width: 60px;
    accent-color: #38bdf8;
    cursor: pointer;
  }

  .transport-time {
    font-size: 11px;
    color: #cbd5e1;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .fs-floating-pill {
    position: absolute;
    top: 14px;
    right: 16px;
    display: flex;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 10px;
    background: rgba(15, 23, 42, 0.82);
    border: 1px solid rgba(148, 163, 184, 0.28);
    backdrop-filter: blur(8px);
  }

  .preview-pane.is-fullscreen .meta-chips,
  .preview-pane.is-fullscreen .frame-strip,
  .preview-pane.is-fullscreen .path-box {
    display: none;
  }

  .cover-placeholder {
    color: #94a3b8;
    font-size: 14px;
  }

  .meta-chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip {
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 11px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .chip.audio-on {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
    font-weight: 600;
  }

  .frame-strip {
    display: flex;
    gap: 7px;
    flex-wrap: wrap;
  }

  .path-box {
    font-size: 10.5px;
    color: var(--text-muted);
    word-break: break-all;
  }

  .actions-pane {
    display: flex;
    flex-direction: column;
    gap: 9px;
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding-right: 2px;
  }

  .group {
    padding: 12px 13px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .group-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
  }

  .range-pill {
    font-size: 11px;
    color: var(--brand-text);
    font-weight: 600;
  }

  .seg-sliders {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .slider-line {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .slider-line input[type='range'] {
    flex: 1;
    accent-color: var(--brand-primary);
  }

  .trim-bar {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .speed-seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 6px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .spd-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 4px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .spd-btn.active {
    background: var(--brand-primary);
    color: #ffffff;
    font-weight: 700;
  }

  .trim-btn {
    flex: 1;
  }

  .mini-tag {
    font-size: 11px;
    color: var(--text-muted);
  }

  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 7px;
  }

  .sop-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .sop-title-input {
    flex: 1;
    height: 30px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .sop-marks {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .mark-chip {
    padding: 2px 7px;
    border-radius: 99px;
    font-size: 10.5px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .mark-chip:hover {
    border-color: var(--status-danger);
    color: var(--status-danger);
  }

  .sop-export-row {
    display: flex;
    gap: 7px;
    align-items: center;
  }

  .progress {
    padding: 9px 12px;
    display: flex;
    justify-content: space-between;
    border-color: var(--brand-primary);
    color: var(--brand-text);
    font-weight: 600;
  }

  .status {
    padding: 9px 12px;
    font-size: 12px;
    color: var(--status-success);
    border-color: var(--status-success);
    word-break: break-all;
  }

  .empty {
    padding: 40px;
    text-align: center;
    color: var(--text-muted);
  }

  @media (max-height: 600px) {
    .preview-pane:not(.is-fullscreen) {
      overflow-y: auto;
    }
  }

  @media (max-width: 760px) {
    .studio {
      overflow-y: auto;
    }

    .workspace {
      grid-template-columns: 1fr;
      flex: none;
    }

    .preview-pane {
      height: auto;
    }

    .cover-box {
      height: 46vh;
    }

    .actions-pane {
      height: auto;
      overflow-y: visible;
    }
  }
</style>
