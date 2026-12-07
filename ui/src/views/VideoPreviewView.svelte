<script lang="ts">
  import { onMount } from 'svelte';
  import {
    closeVideoExportStudio,
    convertActiveVideoToGif,
    exportActiveVideoRaw,
    extractActiveVideoCover,
    frameUrl,
    getActiveVideoExport,
    getAppSettings,
    getEntitlementStatus,
    getFfmpegPluginStatus,
    openPaywall,
    resolveSaveTargetPath,
    subscribeEvent,
    transcodeActiveVideo,
  } from '../lib/api';
  import {
    createDefaultEntitlementStatus,
    formatDurationMmSs,
    formatFileSize,
    previewFilenameTemplate,
    type EntitlementStatus,
    type FfmpegPluginStatus,
    type VideoExportSession,
    type VideoTranscodeProfile,
  } from '../lib/types';

  let session = $state<VideoExportSession | null>(null);
  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let ffmpegStatus = $state<FfmpegPluginStatus>({
    installed: false,
    binaryPath: '',
    version: '',
    sha256: '',
    verified: false,
    capabilities: [],
  });
  let busyLabel = $state('');
  let statusMsg = $state('');

  const isPro = $derived(entitlement.isPro);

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
      session = s;
      entitlement = e;
      ffmpegStatus = f;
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
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  });

  function errText(err: unknown): string {
    return typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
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

  async function handleExtractCover(pinAfter: boolean): Promise<void> {
    busyLabel = pinAfter ? '正在提取封面并置顶贴图…' : '正在导出高清封面 PNG…';
    try {
      let targetPath: string | undefined = undefined;
      if (!pinAfter) {
        const st = await getAppSettings();
        const picked = await resolveSaveTargetPath(
          st.autoSaveToDownloadDir,
          previewFilenameTemplate(st.filenameTemplate, 'cover'),
          'png',
          'PNG 封面图'
        );
        if (picked === null) {
          busyLabel = '';
          return;
        }
        targetPath = picked;
      }
      const out = await extractActiveVideoCover(pinAfter, targetPath);
      statusMsg = pinAfter ? '已将视频高清封面置顶贴图' : `高清封面已保存：${out}`;
    } catch (err) {
      statusMsg = `提取封面失败：${errText(err)}`;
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

  async function handleConvertGif(): Promise<void> {
    if (!isPro) {
      await openPaywall('screen_record', false);
      return;
    }
    busyLabel = '正在采样并编码 GIF 动图…';
    try {
      const st = await getAppSettings();
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        previewFilenameTemplate(st.filenameTemplate, 'clip'),
        'gif',
        'GIF 动图'
      );
      if (targetPath === null) {
        busyLabel = '';
        return;
      }
      const out = await convertActiveVideoToGif(15, targetPath);
      statusMsg = `GIF 动图已导出：${out}`;
    } catch (err) {
      statusMsg = `转 GIF 失败：${errText(err)}`;
    } finally {
      busyLabel = '';
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      void closeVideoExportStudio();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="studio">
  <header class="head">
    <div>
      <h1>🎬 录屏导出与视频工作台</h1>
      <p class="subtitle">零 FFmpeg 原生硬件处理 · 原始 MP4 与封面导出永久免费</p>
    </div>
    <button
      type="button"
      class="btn btn-secondary"
      aria-label="关闭视频工作台窗口"
      onclick={() => closeVideoExportStudio()}
    >
      ✕ 关闭
    </button>
  </header>

  {#if !session}
    <div class="empty card">未检测到活动录屏会话，请从历史记录或新录屏打开。</div>
  {:else}
    <div class="workspace">
      <!-- Left: Real Extracted Cover & Video Metadata -->
      <section class="preview-pane card">
        <div class="cover-box">
          {#if session.coverFrameId}
            <img src={frameUrl(session.coverFrameId)} alt="录屏视频封面预览" class="cover-img" />
          {:else}
            <div class="cover-placeholder">🎬 {session.width}×{session.height}</div>
          {/if}
        </div>

        <div class="meta-chips mono">
          <span class="chip">{session.codecPreset === 'h265_mp4' ? 'H.265 / HEVC' : 'H.264 / AVC'}</span>
          <span class="chip">{session.width}×{session.height}</span>
          <span class="chip">{formatDurationMmSs(Math.round(session.durationMs / 1000))}</span>
          <span class="chip">{formatFileSize(session.fileSizeBytes)}</span>
        </div>

        <div class="path-box mono selectable">{session.videoPath}</div>
      </section>

      <!-- Right: Free + Pro + Optional FFmpeg Actions -->
      <section class="actions-pane">
        <div class="card group">
          <div class="group-title">
            <strong>基础导出</strong>
            <span class="badge-free">永久免费</span>
          </div>
          <div class="btn-col">
            <button
              type="button"
              class="btn btn-primary"
              disabled={Boolean(busyLabel)}
              aria-label="导出原始无损录制的 MP4 视频文件"
              onclick={handleExportRaw}
            >
              💾 导出原始 MP4
            </button>
            <div class="two-col">
              <button
                type="button"
                class="btn btn-secondary"
                disabled={Boolean(busyLabel)}
                aria-label="提取并保存高清 PNG 封面图"
                onclick={() => handleExtractCover(false)}
              >
                🖼 导出高清封面 PNG
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                disabled={Boolean(busyLabel)}
                aria-label="提取高清封面并立即置顶贴图"
                onclick={() => handleExtractCover(true)}
              >
                📌 封面置顶贴图
              </button>
            </div>
          </div>
        </div>

        <div class="card group">
          <div class="group-title">
            <strong>原生硬件转码与动图（零 FFmpeg）</strong>
            {#if !isPro}<span class="badge-pro">PRO</span>{/if}
          </div>
          <div class="btn-col">
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="硬件压缩为 720p H.264 轻量分享版"
              onclick={() => handleTranscode('compact720p_h264', '720p 分享压缩版')}
            >
              📦 720p 轻量压缩（微信/飞书直传）
            </button>
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="硬件转码为 1080p H.265 HEVC 高压缩版"
              onclick={() => handleTranscode('hevc1080p_h265', '1080p H.265 高压缩版')}
            >
              ⚡ 1080p H.265 / HEVC 省体积版
            </button>
            <button
              type="button"
              class="btn btn-soft"
              disabled={Boolean(busyLabel)}
              aria-label="从录屏视频提取片段转为 GIF89a 动图"
              onclick={handleConvertGif}
            >
              🎞 导出精彩片段 GIF 动图（最长 15s）
            </button>
          </div>
        </div>

        <div class="card group">
          <div class="group-title">
            <strong>按需 FFmpeg 插件扩展</strong>
            <span class="mini-tag">{ffmpegStatus.installed ? '插件已就绪' : '未安装（可在设置中按需下载）'}</span>
          </div>
          <div class="two-col">
            <button
              type="button"
              class="btn btn-secondary"
              disabled={Boolean(busyLabel) || !ffmpegStatus.installed}
              aria-label="使用可选 FFmpeg 插件转码为 WebM VP9 视频"
              onclick={() => handleTranscode('ffmpeg_webm_vp9', 'WebM (VP9) 导出')}
            >
              🌐 导出 WebM (VP9)
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              disabled={Boolean(busyLabel) || !ffmpegStatus.installed}
              aria-label="使用可选 FFmpeg 插件提取纯 MP3 音频"
              onclick={() => handleTranscode('ffmpeg_audio_mp3', 'MP3 音频提取')}
            >
              🎵 提取 MP3 音频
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
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h1 {
    margin: 0;
    font-size: 18px;
    font-weight: 800;
  }

  .subtitle {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .workspace {
    display: grid;
    grid-template-columns: 1.15fr 1fr;
    gap: 14px;
    flex: 1;
    min-height: 0;
  }

  .preview-pane {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .cover-box {
    flex: 1;
    min-height: 220px;
    border-radius: 10px;
    background: #0b0f17;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .cover-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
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

  .path-box {
    font-size: 11px;
    color: var(--text-muted);
    word-break: break-all;
  }

  .actions-pane {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .group {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .group-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13.5px;
  }

  .mini-tag {
    font-size: 11px;
    color: var(--text-muted);
  }

  .btn-col {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 7px;
  }

  .progress {
    padding: 10px 12px;
    display: flex;
    justify-content: space-between;
    border-color: var(--brand-primary);
    color: var(--brand-text);
    font-weight: 600;
  }

  .status {
    padding: 10px 12px;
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
</style>
