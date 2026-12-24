<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeCameraBubble,
    getCameraBubbleConfig,
    startWindowDragFromEvent,
    subscribeEvent,
    updateCameraBubble,
  } from '../lib/api';
  import {
    createDefaultCameraBubbleConfig,
    type CameraBubbleConfig,
    type CameraBubbleCorner,
    type CameraBubbleShape,
    type CameraBubbleSize,
  } from '../lib/types';

  let config = $state<CameraBubbleConfig>(createDefaultCameraBubbleConfig());
  let videoEl = $state<HTMLVideoElement | null>(null);
  let devices = $state<MediaDeviceInfo[]>([]);
  let streamError = $state('');
  let loadingCam = $state(true);
  let hovered = $state(false);
  let activeStream: MediaStream | null = null;
  let bubbleDisposed = false;
  let cameraReqSeq = 0;

  function stopStream(): void {
    cameraReqSeq += 1;
    if (activeStream) {
      for (const track of activeStream.getTracks()) {
        track.stop();
      }
      activeStream = null;
    }
    if (videoEl) {
      videoEl.srcObject = null;
    }
  }

  async function startCamera(deviceId?: string | null): Promise<void> {
    loadingCam = true;
    streamError = '';
    stopStream();
    const seq = ++cameraReqSeq;
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      loadingCam = false;
      streamError = '当前环境未检测到可用摄像头接口';
      return;
    }
    try {
      const constraints: MediaStreamConstraints = {
        video: deviceId
          ? { deviceId: { exact: deviceId }, width: { ideal: 1280 }, height: { ideal: 720 } }
          : { width: { ideal: 1280 }, height: { ideal: 720 }, facingMode: 'user' },
        audio: false,
      };
      const stream = await navigator.mediaDevices.getUserMedia(constraints);
      if (bubbleDisposed || seq !== cameraReqSeq) {
        for (const track of stream.getTracks()) {
          track.stop();
        }
        return;
      }
      activeStream = stream;
      if (videoEl) {
        videoEl.srcObject = stream;
        await videoEl.play().catch(() => {});
      }
      const all = await navigator.mediaDevices.enumerateDevices().catch(() => []);
      if (!bubbleDisposed && seq === cameraReqSeq) {
        devices = all.filter((d) => d.kind === 'videoinput');
      }
    } catch (err) {
      if (bubbleDisposed || seq !== cameraReqSeq) return;
      const msg = err instanceof Error ? err.message : String(err);
      streamError = msg.includes('NotAllowed') || msg.includes('Permission')
        ? '未授予摄像头访问权限'
        : '未检测到摄像头设备或被其他软件占用';
    } finally {
      if (!bubbleDisposed && seq === cameraReqSeq) {
        loadingCam = false;
      }
    }
  }

  async function patchConfig(partial: Partial<CameraBubbleConfig>): Promise<void> {
    const prevDev = config.deviceId ?? null;
    const next: CameraBubbleConfig = {
      ...config,
      ...partial,
      enabled: true,
    };
    config = next;
    try {
      config = await updateCameraBubble(next);
    } catch {
      // Keep local preview state responsive
    }
    if ((next.deviceId ?? null) !== prevDev) {
      await startCamera(next.deviceId);
    }
  }

  function cycleShape(): void {
    const order: CameraBubbleShape[] = ['circle', 'rounded', 'wide'];
    const idx = order.indexOf(config.shape);
    void patchConfig({ shape: order[(idx + 1) % order.length] });
  }

  function cycleSize(): void {
    const order: CameraBubbleSize[] = ['small', 'medium', 'large'];
    const idx = order.indexOf(config.size);
    void patchConfig({ size: order[(idx + 1) % order.length] });
  }

  function cycleCorner(): void {
    const order: CameraBubbleCorner[] = ['bottom_left', 'bottom_right', 'top_right', 'top_left'];
    const idx = order.indexOf(config.corner);
    void patchConfig({ corner: order[(idx + 1) % order.length] });
  }

  function cycleDevice(): void {
    if (devices.length <= 1) return;
    const curIdx = devices.findIndex((d) => d.deviceId === (config.deviceId ?? ''));
    const nextDev = devices[(curIdx + 1) % devices.length];
    void patchConfig({ deviceId: nextDev?.deviceId ?? null });
  }

  async function handleClose(): Promise<void> {
    stopStream();
    await closeCameraBubble();
  }

  onMount(() => {
    let disposed = false;
    bubbleDisposed = false;
    let unlisten: (() => void) | null = null;

    void (async () => {
      // Subscribe BEFORE awaiting getCameraBubbleConfig/startCamera (which can pause on an OS
      // permission prompt) so close/reconfigure events never get missed during initialization.
      const fn = await subscribeEvent<CameraBubbleConfig>('camera-bubble-updated', (next) => {
        if (disposed || !next) return;
        const devChanged = (next.deviceId ?? null) !== (config.deviceId ?? null);
        const wasEnabled = config.enabled;
        config = next;
        if (!next.enabled) {
          stopStream();
        } else if (!wasEnabled || devChanged || !activeStream) {
          void startCamera(next.deviceId);
        }
      });
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;

      try {
        const cfg = await getCameraBubbleConfig();
        if (!disposed) {
          config = cfg;
        }
      } catch {
        // Default config
      }
      if (!disposed && config.enabled) {
        await startCamera(config.deviceId);
      }
    })();

    return () => {
      disposed = true;
      bubbleDisposed = true;
      stopStream();
      if (unlisten) unlisten();
    };
  });

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleClose();
    }
  }

  const shapeLabel = $derived(
    config.shape === 'circle' ? '圆形' : config.shape === 'rounded' ? '圆角' : '宽屏'
  );
  const sizeLabel = $derived(
    config.size === 'small' ? '小' : config.size === 'large' ? '大' : '中'
  );
</script>

<svelte:window onkeydown={handleWindowKeyDown} oncontextmenu={(e) => e.preventDefault()} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="bubble-shell"
  class:shape-circle={config.shape === 'circle'}
  class:shape-rounded={config.shape === 'rounded'}
  class:shape-wide={config.shape === 'wide'}
  role="region"
  aria-label="摄像头画中画悬浮窗"
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
  onmousedown={startWindowDragFromEvent}
>
  <div class="video-frame">
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={videoEl}
      class="cam-video"
      class:mirrored={config.mirrored}
      autoplay
      playsinline
      muted
    ></video>

    {#if loadingCam}
      <div class="cam-fallback">
        <Icon name="loader" size={22} />
        <span>正在打开摄像头…</span>
      </div>
    {:else if streamError}
      <div class="cam-fallback">
        <Icon name="camera" size={22} />
        <span>{streamError}</span>
        <button
          type="button"
          class="retry-btn"
          aria-label="重新尝试打开摄像头"
          onmousedown={(e) => e.stopPropagation()}
          onclick={() => void startCamera(config.deviceId)}
        >
          重试
        </button>
      </div>
    {/if}

    {#if config.excludeFromCapture}
      <span class="stealth-badge" title="当前摄像头仅自己可见，不会录进视频">隐形</span>
    {/if}
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="hover-bar"
    class:visible={hovered || Boolean(streamError)}
    role="group"
    aria-label="摄像头画中画控制栏"
    onmousedown={(e) => e.stopPropagation()}
  >
    <button
      type="button"
      class="mini-btn"
      title={`切换画面形状（当前：${shapeLabel}）`}
      aria-label={`切换摄像头形状，当前为${shapeLabel}`}
      onclick={cycleShape}
    >
      {shapeLabel}
    </button>
    <button
      type="button"
      class="mini-btn"
      title={`切换尺寸（当前：${sizeLabel}）`}
      aria-label={`切换摄像头尺寸，当前为${sizeLabel}`}
      onclick={cycleSize}
    >
      {sizeLabel}
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={config.mirrored}
      title="水平镜像翻转画面"
      aria-label={config.mirrored ? '关闭摄像头镜像翻转' : '开启摄像头镜像翻转'}
      onclick={() => void patchConfig({ mirrored: !config.mirrored })}
    >
      镜像
    </button>
    <button
      type="button"
      class="mini-btn"
      title="切换停靠角落"
      aria-label="切换摄像头停靠角落"
      onclick={cycleCorner}
    >
      贴角
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={config.excludeFromCapture}
      title={config.excludeFromCapture ? '当前不录进视频，点击改为随画面一起录制' : '当前会录进视频，点击设为仅自己可见'}
      aria-label={config.excludeFromCapture ? '允许摄像头录进视频' : '隐藏摄像头不录进视频'}
      onclick={() => void patchConfig({ excludeFromCapture: !config.excludeFromCapture })}
    >
      <Icon name={config.excludeFromCapture ? 'eye-off' : 'eye'} size={11} />
    </button>
    {#if devices.length > 1}
      <button
        type="button"
        class="mini-btn"
        title="切换摄像头设备"
        aria-label="切换摄像头设备"
        onclick={cycleDevice}
      >
        <Icon name="refresh" size={11} />
      </button>
    {/if}
    <button
      type="button"
      class="mini-btn danger"
      title="关闭摄像头画中画"
      aria-label="关闭摄像头画中画"
      onclick={() => void handleClose()}
    >
      <Icon name="x" size={11} />
    </button>
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    overflow: hidden;
    background: #0f172a;
  }

  .bubble-shell {
    position: relative;
    width: 100%;
    height: 100%;
    padding: 6px;
    box-sizing: border-box;
    background: radial-gradient(circle at 30% 20%, #1e293b 0%, #0f172a 100%);
    cursor: grab;
    user-select: none;
  }

  .video-frame {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #020617;
    border: 2px solid rgba(255, 255, 255, 0.22);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
    box-sizing: border-box;
  }

  .shape-circle .video-frame {
    border-radius: 9999px;
  }

  .shape-rounded .video-frame {
    border-radius: 26px;
  }

  .shape-wide .video-frame {
    border-radius: 16px;
  }

  .cam-video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .cam-video.mirrored {
    transform: scaleX(-1);
  }

  .cam-fallback {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 12px;
    text-align: center;
    color: #cbd5e1;
    font-size: 11px;
    background: rgba(15, 23, 42, 0.9);
  }

  .retry-btn {
    padding: 3px 10px;
    border-radius: 99px;
    border: 1px solid rgba(148, 163, 184, 0.4);
    background: rgba(59, 130, 246, 0.35);
    color: #fff;
    font-size: 11px;
    cursor: pointer;
  }

  .stealth-badge {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    padding: 1px 7px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.8);
    border: 1px solid rgba(148, 163, 184, 0.35);
    color: #94a3b8;
    font-size: 10px;
    font-weight: 600;
  }

  .hover-bar {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 3px;
    padding: 4px 5px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.16);
    opacity: 0;
    pointer-events: none;
    transition: opacity 140ms ease;
  }

  .hover-bar.visible,
  .bubble-shell:focus-within .hover-bar {
    opacity: 1;
    pointer-events: auto;
  }

  .mini-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 20px;
    padding: 0 6px;
    border-radius: 99px;
    border: none;
    background: rgba(255, 255, 255, 0.12);
    color: #f8fafc;
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
  }

  .mini-btn:hover {
    background: rgba(255, 255, 255, 0.25);
  }

  .mini-btn.active {
    background: #2563eb;
    color: #fff;
  }

  .mini-btn.danger {
    background: rgba(239, 68, 68, 0.35);
    color: #fecaca;
  }

  .mini-btn.danger:hover {
    background: #dc2626;
    color: #fff;
  }
</style>
