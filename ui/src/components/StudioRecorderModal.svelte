<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { formatShortcutForDisplay } from '../lib/hotkeyRecorder';
  import { modalFocus } from '../lib/uiUtils';
  import {
    closeCameraBubble,
    getCameraBubbleConfig,
    listRecordableWindows,
    openCameraBubble,
    updateCameraBubble,
  } from '../lib/api';
  import {
    createDefaultCameraBubbleConfig,
    type AppSettings,
    type AudioInputDeviceInfo,
    type CameraBubbleConfig,
    type CameraBubbleCorner,
    type CameraBubbleShape,
    type CameraBubbleSize,
    type DisplayTargetInfo,
    type RecordableWindowInfo,
    type RecordingConfig,
    type RecordingTargetKind,
    type RecordingWorkflowMode,
    type VideoCodecPreset,
    type VideoQualityPreset,
  } from '../lib/types';

  interface Props {
    settings: AppSettings;
    displays: DisplayTargetInfo[];
    audioInputDevices: AudioInputDeviceInfo[];
    initialTargetKind?: RecordingTargetKind;
    onClose: () => void;
    onStartRecording: (config: RecordingConfig) => Promise<void>;
    onStartRegionSelect: (displayId?: number) => Promise<void>;
    onSaveDefaults: (partial: Partial<AppSettings>) => Promise<void>;
  }

  let {
    settings,
    displays,
    audioInputDevices,
    initialTargetKind = 'display',
    onClose,
    onStartRecording,
    onStartRegionSelect,
    onSaveDefaults,
  }: Props = $props();

  let targetKind = $state<RecordingTargetKind>('display');
  let workflowMode = $state<RecordingWorkflowMode>('studio');
  let selectedDisplayId = $state<number>(0);
  let windowsList = $state<RecordableWindowInfo[]>([]);
  let loadingWindows = $state(false);
  let selectedWindowId = $state<number | null>(null);

  let recordSystemAudio = $state(true);
  let recordMicrophone = $state(false);
  let micDeviceId = $state<string>('');
  let qualityPreset = $state<VideoQualityPreset>('1080p');
  let codecPreset = $state<VideoCodecPreset>('h264_mp4');
  let frameRate = $state<number>(30);
  let countdownSeconds = $state<number>(0);
  let autoZoomEnabled = $state<boolean>(true);
  let hideOsCursor = $state<boolean>(false);

  let cameraConfig = $state<CameraBubbleConfig>(createDefaultCameraBubbleConfig());
  let busy = $state(false);
  let errorMsg = $state('');
  let disposed = false;
  let refreshSeq = 0;

  const selectedWindow = $derived(
    windowsList.find((w) => w.windowId === selectedWindowId) ?? null
  );

  const recordShortcutLabel = $derived.by(() => {
    const binding = settings.hotkeys.find((h) => h.action === 'record_screen');
    return binding?.shortcut ? formatShortcutForDisplay(binding.shortcut) : 'Ctrl+Shift+R';
  });

  $effect(() => {
    targetKind = initialTargetKind ?? 'display';
  });

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !busy) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  async function refreshWindows(): Promise<void> {
    const reqSeq = ++refreshSeq;
    loadingWindows = true;
    try {
      const list = await listRecordableWindows();
      if (disposed || reqSeq !== refreshSeq) return;
      windowsList = list;
      if (list.length > 0 && !list.some((w) => w.windowId === selectedWindowId)) {
        selectedWindowId = list[0].windowId;
      }
    } catch (err) {
      if (disposed || reqSeq !== refreshSeq) return;
      errorMsg = String(err);
    } finally {
      if (!disposed && reqSeq === refreshSeq) {
        loadingWindows = false;
      }
    }
  }

  async function toggleCamera(enabled: boolean): Promise<void> {
    const next: CameraBubbleConfig = { ...cameraConfig, enabled };
    cameraConfig = next;
    try {
      cameraConfig = enabled ? await openCameraBubble(next) : await closeCameraBubble();
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function patchCamera(partial: Partial<CameraBubbleConfig>): Promise<void> {
    const next: CameraBubbleConfig = { ...cameraConfig, ...partial };
    cameraConfig = next;
    if (next.enabled) {
      try {
        cameraConfig = await updateCameraBubble(next);
      } catch (err) {
        errorMsg = String(err);
      }
    }
  }

  async function handleStart(): Promise<void> {
    if (busy) return;
    errorMsg = '';
    if (targetKind === 'window' && !selectedWindow) {
      errorMsg = '请先选择一个要独占录制的应用窗口';
      return;
    }
    busy = true;
    try {
      await onSaveDefaults({
        recordingWorkflowMode: workflowMode,
        recordingAutoZoom: autoZoomEnabled,
        recordingSystemAudio: recordSystemAudio,
        recordingMicrophone: recordMicrophone,
        preferredMicDeviceId: micDeviceId || null,
        videoQualityPreset: qualityPreset,
        videoCodecPreset: codecPreset,
        recordingFps: frameRate,
        recordCountdownSeconds: countdownSeconds,
        cameraBubble: cameraConfig,
      });

      if (targetKind === 'region') {
        await onStartRegionSelect(selectedDisplayId > 0 ? selectedDisplayId : undefined);
        if (!disposed) onClose();
        return;
      }

      const cfg: RecordingConfig = {
        isRegion: false,
        region: { x: 0, y: 0, width: 0, height: 0 },
        videoWidth: settings.recordingWidth || 1920,
        videoHeight: settings.recordingHeight || 1080,
        frameRate,
        videoBitrate: qualityPreset === '2k' ? 14_000_000 : qualityPreset === '720p' ? 5_000_000 : 8_000_000,
        recordSystemAudio,
        recordMicrophone,
        microphoneDeviceId: micDeviceId || null,
        showRecordingBorder: settings.showRecordingBorder,
        excludeSelfFromRecording: settings.excludeSelfFromRecording,
        displayId:
          targetKind === 'window' && selectedWindow
            ? selectedWindow.displayId
            : selectedDisplayId,
        codecPreset,
        qualityPreset,
        countdownSeconds,
        workflowMode,
        targetKind,
        targetWindowId: targetKind === 'window' ? (selectedWindow?.windowId ?? null) : null,
        targetWindowTitle:
          targetKind === 'window' && selectedWindow
            ? `${selectedWindow.appName ? `${selectedWindow.appName} - ` : ''}${selectedWindow.title}`
            : '',
        autoZoomEnabled,
        hideOsCursorForStudio: workflowMode === 'studio' && hideOsCursor,
      };
      await onStartRecording(cfg);
      if (!disposed) onClose();
    } catch (err) {
      if (!disposed) {
        errorMsg = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
        busy = false;
      }
    }
  }

  onMount(() => {
    disposed = false;
    targetKind = initialTargetKind ?? 'display';
    workflowMode = settings.recordingWorkflowMode ?? 'studio';
    selectedDisplayId =
      settings.selectedDisplayId >= 0 ? settings.selectedDisplayId : (displays[0]?.displayId ?? 0);
    recordSystemAudio = settings.recordingSystemAudio;
    recordMicrophone = settings.recordingMicrophone;
    micDeviceId = settings.preferredMicDeviceId ?? '';
    qualityPreset = settings.videoQualityPreset;
    codecPreset = settings.videoCodecPreset;
    frameRate = settings.recordingFps || 30;
    countdownSeconds = settings.recordCountdownSeconds ?? 0;
    autoZoomEnabled = settings.recordingAutoZoom ?? true;
    cameraConfig = settings.cameraBubble
      ? { ...settings.cameraBubble }
      : createDefaultCameraBubbleConfig();
    void getCameraBubbleConfig()
      .then((cfg) => {
        if (!disposed) cameraConfig = cfg;
      })
      .catch(() => {});
    void refreshWindows();
    return () => {
      disposed = true;
    };
  });
</script>

<svelte:window onkeydown={handleKeyDown} />

<div
  class="modal-backdrop studio-modal-scrim"
  role="presentation"
  onmousedown={(e) => {
    if (e.target === e.currentTarget && !busy) onClose();
  }}
>
  <div class="studio-launcher studio-modal-card" role="dialog" aria-modal="true" aria-label="演播室录屏启动器" use:modalFocus>
    <header class="launcher-head">
      <div class="head-title">
        <span class="head-icon"><Icon name="video" size={18} /></span>
        <div>
          <h3>演播室录屏与极速分享</h3>
          <p>支持全屏、独占应用窗口与框选区域录制 · 自动记录光标点击轨迹与打点标记</p>
        </div>
      </div>
      <button
        type="button"
        class="close-btn"
        disabled={busy}
        aria-label="关闭演播室录屏启动器"
        onclick={onClose}
      >
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="launcher-body">
      <!-- Workflow Mode Switcher -->
      <section class="group">
        <span class="group-label">工作流模式</span>
        <div class="mode-grid">
          <button
            type="button"
            class="mode-card"
            class:active={workflowMode === 'studio'}
            aria-label="选择演播室精编模式"
            onclick={() => (workflowMode = 'studio')}
          >
            <div class="mode-head">
              <Icon name="sparkles" size={15} />
              <strong>演播室精编模式</strong>
              <span class="mode-tag">推荐</span>
            </div>
            <p>停止后自动进入多轨剪辑工作台：点击自动缩放、精美渐变背景、平滑光标、时间轴删减/变速与字幕美化。</p>
          </button>
          <button
            type="button"
            class="mode-card"
            class:active={workflowMode === 'instant'}
            aria-label="选择极速分享模式"
            onclick={() => (workflowMode = 'instant')}
          >
            <div class="mode-head">
              <Icon name="zap" size={15} />
              <strong>极速分享模式</strong>
              <span class="mode-tag fast">秒发</span>
            </div>
            <p>停止录屏后直接保存并自动上传自有云盘/图床（已配置时）且复制分享链接，未配置图床则复制本地文件路径。</p>
          </button>
        </div>
      </section>

      <!-- 3-Target Capture Picker -->
      <section class="group">
        <span class="group-label">录制目标画面</span>
        <div class="target-tabs" role="tablist" aria-label="选择录制目标类型">
          <button
            type="button"
            role="tab"
            aria-selected={targetKind === 'display'}
            class="target-tab"
            class:active={targetKind === 'display'}
            aria-label="录制整个显示器全屏"
            onclick={() => (targetKind = 'display')}
          >
            <Icon name="monitor" size={14} />
            全屏显示器
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={targetKind === 'window'}
            class="target-tab"
            class:active={targetKind === 'window'}
            aria-label="独占录制单个应用窗口"
            onclick={() => {
              targetKind = 'window';
              if (windowsList.length === 0) void refreshWindows();
            }}
          >
            <Icon name="layers" size={14} />
            独占应用窗口
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={targetKind === 'region'}
            class="target-tab"
            class:active={targetKind === 'region'}
            aria-label="框选自定义屏幕区域录制"
            onclick={() => (targetKind = 'region')}
          >
            <Icon name="video-region" size={14} />
            框选自定义区域
          </button>
        </div>

        {#if targetKind === 'display'}
          <div class="picker-panel">
            {#if displays.length === 0}
              <p class="hint">将自动录制当前主显示器全屏画面。</p>
            {:else}
              <div class="chip-grid">
                {#each displays as d, idx (d.displayId)}
                  <button
                    type="button"
                    class="pick-chip"
                    class:active={selectedDisplayId === d.displayId}
                    aria-label={`选择显示器 ${idx + 1}: ${d.widthPx}×${d.heightPx}`}
                    onclick={() => (selectedDisplayId = d.displayId)}
                  >
                    <strong>显示器 {idx + 1}{d.isDefault ? '（主屏）' : ''}</strong>
                    <span class="mono">{d.widthPx} × {d.heightPx} · {Math.round(d.scaleFactor * 100)}%</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {:else if targetKind === 'window'}
          <div class="picker-panel">
            <div class="window-head">
              <span class="hint">锁定单个应用窗口录制，其他窗口遮挡不串入画面：</span>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={loadingWindows}
                aria-label="刷新可录制应用窗口列表"
                onclick={() => void refreshWindows()}
              >
                <Icon name="refresh" size={12} />
                {loadingWindows ? '扫描中…' : '刷新窗口'}
              </button>
            </div>
            {#if windowsList.length === 0}
              <p class="hint">未检测到可录制的可见应用窗口，请确保目标软件未最小化后点击「刷新窗口」。</p>
            {:else}
              <div class="window-list" role="listbox" aria-label="可录制应用窗口列表">
                {#each windowsList as w (w.windowId)}
                  <button
                    type="button"
                    role="option"
                    aria-selected={selectedWindowId === w.windowId}
                    class="window-row"
                    class:active={selectedWindowId === w.windowId}
                    aria-label={`选择窗口 ${w.appName || ''} ${w.title}`}
                    onclick={() => (selectedWindowId = w.windowId)}
                  >
                    <div class="win-main" data-i18n-skip>
                      <strong>{w.title}</strong>
                      {#if w.appName}
                        <span class="win-app">{w.appName}</span>
                      {/if}
                    </div>
                    <span class="mono win-size">{w.width}×{w.height}</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {:else}
          <div class="picker-panel">
            <p class="hint">点击下方「前往区域框选」后，在屏幕上自由拖拽选区并点击确认即可开始录屏；录制过程中右键点击红色边框线可随时弹出录屏控制菜单（外置边框绝不入画）。</p>
          </div>
        {/if}
      </section>

      <!-- Webcam PiP & Audio Row -->
      <div class="two-col">
        <section class="group option-panel">
          <div class="row-between">
            <span class="group-label">摄像头画中画气泡</span>
            <label class="pill-toggle" class:on={cameraConfig.enabled}>
              <input
                type="checkbox"
                checked={cameraConfig.enabled}
                aria-label="开启或关闭悬浮摄像头画中画"
                onchange={(e) => void toggleCamera(e.currentTarget.checked)}
              />
              <span class="pill-track" aria-hidden="true"><span class="pill-thumb"></span></span>
              <span>{cameraConfig.enabled ? '已悬浮开启' : '未开启'}</span>
            </label>
          </div>
          <div class="mini-controls">
            <div class="seg" role="group" aria-label="选择摄像头气泡形状">
              {#each [['circle', '圆形'], ['rounded', '圆角'], ['wide', '宽屏']] as [sh, lbl]}
                <button
                  type="button"
                  class="seg-btn"
                  class:active={cameraConfig.shape === sh}
                  aria-label={`摄像头形状设为${lbl}`}
                  onclick={() => void patchCamera({ shape: sh as CameraBubbleShape })}
                >
                  {lbl}
                </button>
              {/each}
            </div>
            <div class="seg" role="group" aria-label="选择摄像头气泡尺寸">
              {#each [['small', '小'], ['medium', '中'], ['large', '大']] as [sz, lbl]}
                <button
                  type="button"
                  class="seg-btn"
                  class:active={cameraConfig.size === sz}
                  aria-label={`摄像头尺寸设为${lbl}`}
                  onclick={() => void patchCamera({ size: sz as CameraBubbleSize })}
                >
                  {lbl}
                </button>
              {/each}
            </div>
            <div class="seg" role="group" aria-label="选择摄像头停靠角落">
              {#each [['bottom_left', '左下'], ['bottom_right', '右下'], ['top_left', '左上'], ['top_right', '右上']] as [cn, lbl]}
                <button
                  type="button"
                  class="seg-btn"
                  class:active={cameraConfig.corner === cn}
                  aria-label={`摄像头停靠位置设为${lbl}`}
                  onclick={() => void patchCamera({ corner: cn as CameraBubbleCorner })}
                >
                  {lbl}
                </button>
              {/each}
            </div>
          </div>
        </section>

        <section class="group option-panel">
          <span class="group-label">音轨与画质参数</span>
          <div class="audio-checks">
            <label class="chk">
              <input
                type="checkbox"
                bind:checked={recordSystemAudio}
                aria-label="录制系统内录声音"
              />
              <span>系统声音</span>
            </label>
            <label class="chk">
              <input
                type="checkbox"
                bind:checked={recordMicrophone}
                aria-label="录制麦克风人声讲解"
              />
              <span>麦克风</span>
            </label>
            {#if recordMicrophone}
              <select
                class="mic-select"
                bind:value={micDeviceId}
                aria-label="选择录屏麦克风设备"
              >
                <option value="">系统默认麦克风</option>
                {#each audioInputDevices as dev (dev.id)}
                  <option value={dev.id}>{dev.name}</option>
                {/each}
              </select>
            {/if}
          </div>
          <div class="mini-controls">
            <div class="seg" role="group" aria-label="选择录制清晰度">
              {#each [['720p', '720p'], ['1080p', '1080p'], ['2k', '2K']] as [q, lbl]}
                <button
                  type="button"
                  class="seg-btn mono"
                  class:active={qualityPreset === q}
                  aria-label={`录屏清晰度 ${lbl}`}
                  onclick={() => (qualityPreset = q as VideoQualityPreset)}
                >
                  {lbl}
                </button>
              {/each}
            </div>
            <div class="seg" role="group" aria-label="选择录制帧率">
              {#each [30, 60] as f}
                <button
                  type="button"
                  class="seg-btn mono"
                  class:active={frameRate === f}
                  aria-label={`录屏帧率 ${f} FPS`}
                  onclick={() => (frameRate = f)}
                >
                  {f}fps
                </button>
              {/each}
            </div>
            <div class="seg" role="group" aria-label="选择倒计时秒数">
              {#each [0, 3, 5] as sec}
                <button
                  type="button"
                  class="seg-btn mono"
                  class:active={countdownSeconds === sec}
                  aria-label={sec === 0 ? '无倒计时立即录制' : `倒计时 ${sec} 秒`}
                  onclick={() => (countdownSeconds = sec)}
                >
                  {sec === 0 ? '直录' : `${sec}s`}
                </button>
              {/each}
            </div>
            <div class="seg" role="group" aria-label="选择硬件编码格式">
              {#each [['h264_mp4', 'H.264'], ['h265_mp4', 'H.265']] as [c, lbl]}
                <button
                  type="button"
                  class="seg-btn mono"
                  class:active={codecPreset === c}
                  aria-label={`编码器 ${lbl}`}
                  onclick={() => (codecPreset = c as VideoCodecPreset)}
                >
                  {lbl}
                </button>
              {/each}
            </div>
          </div>
        </section>
      </div>

      <!-- Studio Smart Options -->
      {#if workflowMode === 'studio'}
        <div class="studio-opts">
          <label class="chk">
            <input
              type="checkbox"
              bind:checked={autoZoomEnabled}
              aria-label="录屏后根据鼠标点击自动生成平滑缩放聚焦片段"
            />
            <span>根据点击轨迹自动生成演播室聚焦缩放片段</span>
          </label>
          <label class="chk">
            <input
              type="checkbox"
              bind:checked={hideOsCursor}
              aria-label="录屏时隐藏系统原始鼠标并由演播室渲染平滑高清光标"
            />
            <span>隐藏系统原始指针（导出时由演播室渲染无抖动高清光标与点击涟漪）</span>
          </label>
        </div>
      {/if}

      {#if errorMsg}
        <div class="err-banner" role="alert">{errorMsg}</div>
      {/if}
    </div>

    <footer class="launcher-foot">
      <span class="foot-tip">
        <Icon name="keyboard" size={13} />
        需点击确认后才开始录制 · 区域录制时右键红线弹出操作菜单 · <kbd class="studio-kbd">{recordShortcutLabel}</kbd> 停止
      </span>
      <div class="foot-actions">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy}
          aria-label="取消启动录屏"
          onclick={onClose}
        >
          取消
        </button>
        <button
          type="button"
          class="btn btn-primary start-cta"
          disabled={busy}
          aria-label="确认当前录屏配置并开始录制"
          onclick={() => void handleStart()}
        >
          <Icon name={targetKind === 'region' ? 'video-region' : 'video'} size={15} />
          {#if busy}
            正在准备录屏…
          {:else if targetKind === 'region'}
            前往区域框选
          {:else if targetKind === 'window'}
            确认开始录制窗口
          {:else if workflowMode === 'instant'}
            确认开始极速全屏录屏
          {:else}
            确认开始全屏录屏
          {/if}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .modal-backdrop {
    z-index: 90;
  }

  .studio-launcher {
    width: min(780px, 96vw);
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
    color: var(--text-primary);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
  }

  .launcher-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 20px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .head-icon {
    width: 38px;
    height: 38px;
    border-radius: 11px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    background: linear-gradient(135deg, var(--brand-primary) 0%, #0ea5e9 100%);
    color: var(--text-on-brand);
    box-shadow: 0 4px 12px var(--brand-ring);
  }

  .head-title h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .head-title p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .close-btn {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--text-secondary);
    background: transparent;
    border: 1px solid transparent;
  }

  .close-btn:hover {
    background: var(--bg-input);
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .launcher-body {
    padding: 16px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    background: var(--bg-card);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .option-panel {
    padding: 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .group-label {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-secondary);
  }

  .mode-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .mode-card {
    text-align: start;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1.5px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease, box-shadow 140ms ease;
  }

  .mode-card:hover:not(.active) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .mode-card.active {
    border-color: var(--brand-primary);
    background: color-mix(in srgb, var(--brand-primary) 9%, var(--bg-card));
    box-shadow: 0 0 0 2px var(--brand-ring);
  }

  .mode-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    margin-bottom: 5px;
    color: var(--text-primary);
  }

  .mode-card p {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-muted);
  }

  .mode-tag {
    margin-inline-start: auto;
    font-size: 10px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
    border: 1px solid var(--brand-ring);
  }

  .mode-tag.fast {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
    border-color: var(--pro-badge-border);
  }

  .target-tabs {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .target-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .target-tab:hover:not(.active) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
    color: var(--text-primary);
  }

  .target-tab.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
    box-shadow: 0 2px 8px var(--brand-ring);
  }

  .picker-panel {
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-muted);
  }

  .chip-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .pick-chip {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 8px 12px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
    cursor: pointer;
  }

  .pick-chip span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .pick-chip:hover:not(.active) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .pick-chip.active {
    border-color: var(--brand-primary);
    background: color-mix(in srgb, var(--brand-primary) 7%, var(--bg-card));
    box-shadow: 0 0 0 2px var(--brand-ring);
  }

  .window-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }

  .window-list {
    max-height: 148px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .window-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    text-align: start;
    cursor: pointer;
  }

  .window-row:hover:not(.active) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .window-row.active {
    border-color: var(--brand-primary);
    background: color-mix(in srgb, var(--brand-primary) 10%, var(--bg-card));
  }

  .win-main {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .win-main strong {
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 360px;
  }

  .win-app {
    font-size: 11px;
    color: var(--text-muted);
    padding: 1px 6px;
    border-radius: 6px;
    background: var(--bg-input);
    flex-shrink: 0;
  }

  .win-size {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .row-between {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pill-toggle {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .pill-toggle input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    pointer-events: none;
  }

  .pill-track {
    width: 32px;
    height: 18px;
    border-radius: var(--radius-pill);
    background: var(--border-strong);
    padding: 2px;
    display: inline-flex;
    align-items: center;
    transition: background-color 140ms ease;
  }

  .pill-thumb {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--bg-card);
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.28);
    transition: transform 140ms ease;
  }

  .pill-toggle.on {
    color: var(--brand-text);
  }

  .pill-toggle.on .pill-track {
    background: var(--brand-primary);
  }

  .pill-toggle.on .pill-thumb {
    transform: translateX(14px);
  }

  .chk {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .chk input[type='checkbox'] {
    width: 15px;
    height: 15px;
    margin: 0;
    flex-shrink: 0;
    cursor: pointer;
  }

  .mini-controls {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: 8px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .seg-btn {
    padding: 4px 8px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
    background: transparent;
    cursor: pointer;
  }

  .seg-btn:hover:not(.active) {
    background: var(--bg-card);
    color: var(--text-primary);
  }

  .seg-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.16);
  }

  .audio-checks {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .mic-select {
    max-width: 190px;
    padding: 4px 8px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
  }

  .studio-opts {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 11px 13px;
    border-radius: 10px;
    background: var(--brand-soft);
    border: 1px solid var(--brand-ring);
  }

  .err-banner {
    padding: 9px 12px;
    border-radius: 8px;
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
    font-weight: 600;
  }

  .launcher-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .foot-tip {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .foot-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-inline-start: auto;
  }

  .start-cta {
    height: 36px;
    padding: 0 18px;
    font-weight: 700;
  }

  @media (max-width: 680px) {
    .mode-grid,
    .two-col {
      grid-template-columns: 1fr;
    }

    .target-tabs {
      grid-template-columns: 1fr;
    }
  }
</style>
