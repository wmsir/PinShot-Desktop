<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import { isTauriRuntime, photoRevealInFolder, pickDirectoryPath } from '../lib/api';
  import {
    ANIM_SPEED_PRESETS,
    computeScaledFrameDelayMs,
    formatAnimTimelineMs,
    photoDecodeAnimationTimeline,
    photoExtractAnimationFramesV17,
    type AnimationTimelineResponse,
    type AnimPlaybackSpeed,
  } from '../lib/apiPhotoV17';

  interface Props {
    sourcePath: string | null;
    formatLabel: string;
    frameCount: number;
    frameDelaysMs: number[];
    paused: boolean;
    currentFrameIndex: number;
    onFrameDisplay: (dataUrl: string | null, frameIndex: number, paused: boolean) => void;
    onSaveCurrentFrame: (frameIndex: number) => void;
    onNotify: (msg: string) => void;
  }

  let {
    sourcePath,
    formatLabel,
    frameCount,
    frameDelaysMs,
    paused,
    currentFrameIndex,
    onFrameDisplay,
    onSaveCurrentFrame,
    onNotify,
  }: Props = $props();

  let timeline = $state<AnimationTimelineResponse | null>(null);
  let loadingTimeline = $state(false);
  let extractingAll = $state(false);
  let playbackSpeed = $state<AnimPlaybackSpeed>(1);
  let localFrameIdx = $state(0);
  let localPaused = $state(false);
  let loadedForPath = '';
  let playTimer: ReturnType<typeof setTimeout> | null = null;

  const effectiveFrameCount = $derived(
    Math.max(1, timeline?.frameCount ?? frameCount)
  );
  const currentDelayMs = $derived.by(() => {
    const tl = timeline;
    if (tl && tl.frames[localFrameIdx]) {
      return tl.frames[localFrameIdx].delayMs;
    }
    return frameDelaysMs[localFrameIdx] ?? 100;
  });
  const displayFormatBadge = $derived(
    (timeline?.formatLabel || formatLabel || 'ANIM').toUpperCase()
  );

  function stopPlayLoop(): void {
    if (playTimer !== null) {
      clearTimeout(playTimer);
      playTimer = null;
    }
  }

  function scheduleNextTick(): void {
    stopPlayLoop();
    const tl = timeline;
    if (localPaused || !tl || tl.frames.length <= 1) return;
    const rawMs = tl.frames[localFrameIdx]?.delayMs ?? 100;
    const waitMs = computeScaledFrameDelayMs(rawMs, playbackSpeed);
    playTimer = setTimeout(() => {
      playTimer = null;
      if (localPaused || !timeline || timeline.frames.length <= 1) return;
      const nextIdx = (localFrameIdx + 1) % timeline.frames.length;
      localFrameIdx = nextIdx;
      const f = timeline.frames[nextIdx];
      if (f) {
        onFrameDisplay(f.pngDataUrl, nextIdx, false);
      }
      scheduleNextTick();
    }, waitMs);
  }

  async function ensureTimelineLoaded(): Promise<AnimationTimelineResponse | null> {
    if (!sourcePath || !isTauriRuntime()) return null;
    if (timeline && loadedForPath === sourcePath) {
      return timeline;
    }
    if (loadingTimeline) return null;
    loadingTimeline = true;
    try {
      const res = await photoDecodeAnimationTimeline(sourcePath, 1440);
      timeline = res;
      loadedForPath = sourcePath;
      return res;
    } catch (err) {
      onNotify(`解析动图逐帧序列失败：${err instanceof Error ? err.message : String(err)}`);
      return null;
    } finally {
      loadingTimeline = false;
    }
  }

  export async function stepToFrame(targetIndex: number): Promise<void> {
    stopPlayLoop();
    localPaused = true;
    const tl = await ensureTimelineLoaded();
    if (!tl || tl.frames.length === 0) {
      const wrapped = ((targetIndex % effectiveFrameCount) + effectiveFrameCount) % effectiveFrameCount;
      localFrameIdx = wrapped;
      onFrameDisplay(null, wrapped, true);
      return;
    }
    const total = tl.frames.length;
    const wrapped = ((targetIndex % total) + total) % total;
    localFrameIdx = wrapped;
    onFrameDisplay(tl.frames[wrapped].pngDataUrl, wrapped, true);
  }

  export async function togglePlayPause(): Promise<void> {
    if (localPaused) {
      localPaused = false;
      if (playbackSpeed === 1 && !timeline) {
        onFrameDisplay(null, localFrameIdx, false);
        return;
      }
      const tl = await ensureTimelineLoaded();
      if (tl && tl.frames.length > 1) {
        const f = tl.frames[localFrameIdx % tl.frames.length];
        if (f) onFrameDisplay(f.pngDataUrl, localFrameIdx, false);
        scheduleNextTick();
      } else {
        onFrameDisplay(null, localFrameIdx, false);
      }
    } else {
      await stepToFrame(localFrameIdx);
    }
  }

  async function handleSpeedChange(nextSpeed: AnimPlaybackSpeed): Promise<void> {
    playbackSpeed = nextSpeed;
    if (localPaused) return;
    if (nextSpeed === 1 && !timeline) {
      stopPlayLoop();
      onFrameDisplay(null, localFrameIdx, false);
      return;
    }
    const tl = await ensureTimelineLoaded();
    if (tl && tl.frames.length > 1) {
      const f = tl.frames[localFrameIdx % tl.frames.length];
      if (f) onFrameDisplay(f.pngDataUrl, localFrameIdx, false);
      scheduleNextTick();
    }
  }

  async function handleUnpackAllFrames(): Promise<void> {
    if (!sourcePath || extractingAll) return;
    const dir = await pickDirectoryPath('选择动图全帧 PNG 导出文件夹');
    if (!dir) return;
    extractingAll = true;
    try {
      const res = await photoExtractAnimationFramesV17(sourcePath, dir);
      onNotify(
        `已一键拆解 ${res.formatLabel} 动图全部 ${res.exportedCount} 帧高清 PNG 至 ${res.targetDir}`
      );
      void photoRevealInFolder(res.targetDir).catch(() => {});
    } catch (err) {
      onNotify(`一键拆帧导出失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      extractingAll = false;
    }
  }

  $effect(() => {
    const p = sourcePath ?? '';
    if (p !== loadedForPath) {
      stopPlayLoop();
      timeline = null;
      loadedForPath = '';
      localFrameIdx = 0;
      localPaused = false;
      playbackSpeed = 1;
    }
  });

  $effect(() => {
    localPaused = paused;
    localFrameIdx = currentFrameIndex;
  });

  onDestroy(() => {
    stopPlayLoop();
  });
</script>

<div
  class="anim-bar no-print"
  role="toolbar"
  tabindex="-1"
  aria-label="GIF、APNG 与动态 WebP 逐帧时间轴播放与一键拆帧控制栏"
  onpointerdown={(e) => e.stopPropagation()}
>
  <span class="anim-fmt mono">{displayFormatBadge}</span>

  <button
    type="button"
    class="anim-btn primary"
    title="播放 / 暂停动图 (Space)"
    aria-label={localPaused ? '恢复播放动图' : '暂停动图并定格当前帧'}
    onclick={() => void togglePlayPause()}
  >
    <Icon name={localPaused ? 'play' : 'pause'} size={12} />
    {localPaused ? '播放' : '暂停'}
  </button>

  <button
    type="button"
    class="anim-btn"
    disabled={loadingTimeline}
    title="上一帧 (,)"
    aria-label="切换到动图上一帧"
    onclick={() => void stepToFrame(localFrameIdx - 1)}
  >
    <Icon name="skip-back" size={12} />
  </button>

  <input
    type="range"
    class="anim-scrubber"
    min="0"
    max={Math.max(0, effectiveFrameCount - 1)}
    step="1"
    value={localFrameIdx}
    aria-label="拖动定位动图指定帧"
    oninput={(e) => void stepToFrame(Number((e.currentTarget as HTMLInputElement).value))}
  />

  <button
    type="button"
    class="anim-btn"
    disabled={loadingTimeline}
    title="下一帧 (.)"
    aria-label="切换到动图下一帧"
    onclick={() => void stepToFrame(localFrameIdx + 1)}
  >
    <Icon name="skip-forward" size={12} />
  </button>

  <span class="anim-readout mono" title="当前帧索引与单帧停留时长">
    {localFrameIdx + 1}/{effectiveFrameCount} · {currentDelayMs}ms
    {#if timeline && timeline.totalDurationMs > 0}
      <span class="anim-dur">({formatAnimTimelineMs(timeline.totalDurationMs)})</span>
    {/if}
  </span>

  <label class="anim-speed-wrap" title="调整动图逐帧播放倍速">
    <select
      class="anim-speed-select mono"
      value={playbackSpeed}
      aria-label="选择动图播放倍速 (0.25x 至 3x)"
      onchange={(e) =>
        void handleSpeedChange(Number((e.currentTarget as HTMLSelectElement).value) as AnimPlaybackSpeed)}
    >
      {#each ANIM_SPEED_PRESETS as sp (sp)}
        <option value={sp}>{sp}x</option>
      {/each}
    </select>
  </label>

  <button
    type="button"
    class="anim-btn"
    disabled={loadingTimeline}
    title="将当前定格帧保存为透明 PNG"
    aria-label="保存当前定格帧为 PNG 图片"
    onclick={() => onSaveCurrentFrame(localFrameIdx)}
  >
    <Icon name="save" size={12} />
    存当前帧
  </button>

  <button
    type="button"
    class="anim-btn accent"
    disabled={extractingAll || !sourcePath}
    title="一键将 GIF / APNG / 动态 WebP 全部帧无损拆解为 PNG 序列导出到文件夹"
    aria-label="一键拆解动图全部帧导出为 PNG 文件夹"
    onclick={() => void handleUnpackAllFrames()}
  >
    <Icon name={extractingAll ? 'loader' : 'download'} size={12} />
    {extractingAll ? '正在拆帧…' : '一键拆帧 PNG'}
  </button>
</div>

<style>
  .anim-bar {
    position: absolute;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 22;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 11px;
    border-radius: 999px;
    background: var(--hud-surface, rgba(15, 23, 42, 0.92));
    color: var(--text-on-hud, #f8fafc);
    border: 1px solid rgba(148, 163, 184, 0.28);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.42);
    backdrop-filter: blur(10px);
    max-width: calc(100% - 24px);
    flex-wrap: wrap;
  }

  .anim-fmt {
    font-size: 10.5px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 999px;
    background: rgba(56, 189, 248, 0.18);
    color: #7dd3fc;
  }

  .anim-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid rgba(148, 163, 184, 0.28);
    background: rgba(255, 255, 255, 0.08);
    color: inherit;
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    white-space: nowrap;
  }

  .anim-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
  }

  .anim-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .anim-btn.primary {
    background: var(--brand-primary, #2563eb);
    border-color: var(--brand-primary, #2563eb);
    color: #fff;
  }

  .anim-btn.accent {
    border-color: rgba(56, 189, 248, 0.45);
    color: #bae6fd;
  }

  .anim-scrubber {
    width: 120px;
    accent-color: var(--brand-primary, #38bdf8);
    cursor: pointer;
  }

  .anim-readout {
    font-size: 11px;
    color: #e2e8f0;
    white-space: nowrap;
  }

  .anim-dur {
    color: #94a3b8;
    margin-inline-start: 2px;
  }

  .anim-speed-wrap {
    display: inline-flex;
    align-items: center;
  }

  .anim-speed-select {
    height: 26px;
    padding: 0 6px;
    border-radius: 999px;
    border: 1px solid rgba(148, 163, 184, 0.3);
    background: rgba(15, 23, 42, 0.85);
    color: #f8fafc;
    font-size: 11px;
    cursor: pointer;
  }
</style>
