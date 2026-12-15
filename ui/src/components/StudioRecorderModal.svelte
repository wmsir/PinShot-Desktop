<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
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

  const selectedWindow = $derived(
    windowsList.find((w) => w.windowId === selectedWindowId) ?? null
  );

  async function refreshWindows(): Promise<void> {
    loadingWindows = true;
    try {
      const list = await listRecordableWindows();
      windowsList = list;
      if (list.length > 0 && !list.some((w) => w.windowId === selectedWindowId)) {
        selectedWindowId = list[0].windowId;
      }
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loadingWindows = false;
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
        onClose();
        await onStartRegionSelect(selectedDisplayId > 0 ? selectedDisplayId : undefined);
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
      onClose();
      await onStartRecording(cfg);
    } catch (err) {
      errorMsg = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
      busy = false;
    }
  }

  onMount(() => {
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
        cameraConfig = cfg;
      })
      .catch(() => {});
    void refreshWindows();
  });
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div class="studio-launcher card" role="dialog" aria-modal="true" aria-label="演播室录屏启动器">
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
                    class="window-row"
                    class:active={selectedWindowId === w.windowId}
                    aria-label={`选择窗口 ${w.appName || ''} ${w.title}`}
                    onclick={() => (selectedWindowId = w.windowId)}
                  >
                    <div class="win-main">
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
        <section class="group">
          <div class="row-between">
            <span class="group-label">摄像头画中画气泡</span>
            <label class="switch-inline">
              <input
                type="checkbox"
                checked={cameraConfig.enabled}
                aria-label="开启或关闭悬浮摄像头画中画"
                onchange={(e) => void toggleCamera(e.currentTarget.checked)}
              />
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

        <section class="group">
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
        需点击确认后才开始录制 · 区域录制时右键红线弹出操作菜单 · <kbd class="mono">Ctrl+Shift+R</kbd> 停止
      </span>
      <div class="foot-actions">
        <button type="button" class="btn btn-secondary" aria-label="取消启动录屏" onclick={onClose}>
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
    position: fixed;
    inset: 0;
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    background: rgba(15, 23, 42, 0.56);
    backdrop-filter: blur(6px);
  }

  .studio-launcher {
    width: min(780px, 96vw);
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
    border-radius: 18px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    box-shadow: 0 24px 64px rgba(15, 23, 42, 0.32);
  }

  .launcher-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .head-icon {
    width: 38px;
    height: 38px;
    border-radius: 11px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: linear-gradient(135deg, #2563eb 0%, #0ea5e9 100%);
    color: #fff;
  }

  .head-title h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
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
    color: var(--text-secondary);
    background: transparent;
  }

  .close-btn:hover {
    background: var(--bg-subtle);
  }

  .launcher-body {
    padding: 16px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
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
    text-align: left;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1.5px solid var(--border-subtle);
    background: var(--bg-subtle);
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .mode-card.active {
    border-color: var(--accent-primary);
    background: color-mix(in srgb, var(--accent-primary) 10%, var(--bg-surface));
  }

  .mode-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    margin-bottom: 4px;
    color: var(--text-primary);
  }

  .mode-card p {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .mode-tag {
    margin-left: auto;
    font-size: 10px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 99px;
    background: rgba(37, 99, 235, 0.14);
    color: var(--accent-primary);
  }

  .mode-tag.fast {
    background: rgba(245, 158, 11, 0.16);
    color: #d97706;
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
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-subtle);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .target-tab.active {
    background: var(--accent-primary);
    border-color: var(--accent-primary);
    color: #fff;
  }

  .picker-panel {
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-subtle);
  }

  .hint {
    margin: 0;
    font-size: 12px;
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
    background: var(--bg-surface);
    color: var(--text-primary);
    font-size: 12px;
    cursor: pointer;
  }

  .pick-chip.active {
    border-color: var(--accent-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent-primary) 22%, transparent);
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
    border: 1px solid transparent;
    background: var(--bg-surface);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
  }

  .window-row.active {
    border-color: var(--accent-primary);
    background: color-mix(in srgb, var(--accent-primary) 10%, var(--bg-surface));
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
    background: var(--bg-subtle);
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
  }

  .switch-inline,
  .chk {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-primary);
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
    border-radius: 8px;
    background: var(--bg-subtle);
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

  .seg-btn.active {
    background: var(--accent-primary);
    color: #fff;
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
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-primary);
    font-size: 11.5px;
  }

  .studio-opts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent-primary) 7%, var(--bg-subtle));
    border: 1px solid color-mix(in srgb, var(--accent-primary) 22%, var(--border-subtle));
  }

  .err-banner {
    padding: 8px 12px;
    border-radius: 8px;
    background: rgba(239, 68, 68, 0.12);
    color: #dc2626;
    font-size: 12px;
    font-weight: 600;
  }

  .launcher-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-subtle);
  }

  .foot-tip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .foot-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .start-cta {
    padding: 8px 18px;
    font-weight: 700;
  }
</style>
