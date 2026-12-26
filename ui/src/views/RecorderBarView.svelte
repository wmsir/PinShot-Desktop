<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';
  import Icon from '../components/Icon.svelte';
  import {
    addRecordingMarker,
    cancelScreenRecording,
    clearLiveAssistDrawings,
    closeCameraBubble,
    closeTeleprompterWindow,
    getCameraBubbleConfig,
    getRecordingState,
    hideRecorderBar,
    isTauriRuntime,
    listDisplays,
    listRecordableWindows,
    openCameraBubble,
    openTeleprompterWithText,
    pauseOrResumeRecording,
    restartScreenRecording,
    setLiveAssistDrawMode,
    setRecordingMicMuted,
    startWindowDragFromEvent,
    stopScreenRecording,
    subscribeEvent,
  } from '../lib/api';
  import { computeVuMeterBars, resolveRecorderVuSignal } from '../lib/studioHelpers';
  import {
    createDefaultKeystrokeHudConfig,
    getRecordingKeystrokeEvents,
    recordLiveKeystrokeEvent,
    setRecordingKeystrokeHudConfig,
    type KeystrokeHudConfig,
    type RecordedKeystrokeEvent,
  } from '../lib/apiCaptureStudioV17';
  import {
    formatDurationMmSs,
    type AudioLevelPayload,
    type CameraBubbleConfig,
    type DisplayTargetInfo,
    type RecordableWindowInfo,
    type RecordingMarker,
    type RecordingState,
  } from '../lib/types';

  interface LiveMaskedWindowSnapshot {
    windowId: number;
    visible: boolean;
    maskStyle: string;
  }

  let stateData = $state<RecordingState>({
    status: 'idle',
    elapsedSec: 0,
    countdownSec: 0,
    config: {
      isRegion: false,
      region: { x: 0, y: 0, width: 1920, height: 1080 },
      videoWidth: 1920,
      videoHeight: 1080,
      frameRate: 30,
      videoBitrate: 8_000_000,
      recordSystemAudio: true,
      recordMicrophone: false,
      microphoneDeviceId: null,
      showRecordingBorder: true,
      excludeSelfFromRecording: true,
      displayId: 0,
      codecPreset: 'h264_mp4',
      qualityPreset: '1080p',
      countdownSeconds: 0,
    },
    outputFilePath: '',
    errorMessage: '',
    startedAt: 0,
    markerCount: 0,
  });

  let busy = $state(false);
  let errorTip = $state('');
  let displays = $state<DisplayTargetInfo[]>([]);
  let cameraVisible = $state(false);
  let liveDrawing = $state(false);
  let markerFlash = $state(false);
  let maskDrawerOpen = $state(false);
  let loadingMaskWindows = $state(false);
  let availableWindows = $state<RecordableWindowInfo[]>([]);
  let maskedWindowIds = $state<number[]>([]);
  let maskStyle = $state<'pixelate' | 'solid'>('pixelate');
  let audioLevel = $state<AudioLevelPayload>({
    micLevel: 0,
    systemLevel: 0,
    muted: false,
  });

  // Item 6: Real-time Keystroke & Shortcut HUD Overlay (privacy default: shortcuts/nav/fn only)
  interface LiveKeyPillItem {
    id: number;
    label: string;
    isShortcut: boolean;
    expiresAt: number;
  }
  let keystrokeHud = $state<KeystrokeHudConfig>(createDefaultKeystrokeHudConfig());
  let liveKeyPills = $state<LiveKeyPillItem[]>([]);
  let nextKeyPillSeq = 1;
  let keyPillTimer: ReturnType<typeof setInterval> | null = null;

  const isPaused = $derived(stateData.status === 'paused');
  const isInstantMode = $derived(stateData.config.workflowMode === 'instant');
  const codecLabel = $derived(stateData.config.codecPreset === 'h265_mp4' ? 'H.265' : 'H.264');
  const activeMonitorBadge = $derived.by(() => {
    if (stateData.config.targetKind === 'window') {
      const wt = (stateData.config.targetWindowTitle || '应用窗口').slice(0, 12);
      return `窗口 · ${wt}`;
    }
    const idx = displays.findIndex((d) => d.displayId === stateData.config.displayId);
    const monitorLabel = idx >= 0 ? `显示器 ${idx + 1}` : '显示器 1';
    const scopeLabel = stateData.config.isRegion ? '区域' : '全屏';
    return `${monitorLabel} · ${scopeLabel}`;
  });
  const vuSignal = $derived(
    resolveRecorderVuSignal({
      micLevel: audioLevel.micLevel,
      systemLevel: audioLevel.systemLevel,
      micMuted: audioLevel.muted,
      recordMicrophone: stateData.config.recordMicrophone,
      recordSystemAudio: stateData.config.recordSystemAudio,
      active: !isPaused && stateData.status === 'recording',
    })
  );
  const isAudioMuted = $derived(vuSignal.allMuted);
  const vuBars = $derived(computeVuMeterBars(vuSignal.level, vuSignal.allMuted, 5));

  onMount(() => {
    let disposed = false;
    let inFlight = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    const unlisteners: Array<() => void> = [];

    const stopPolling = (): void => {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
      }
    };

    const startPolling = (): void => {
      if (disposed || timer !== null) return;
      timer = setInterval(() => {
        void refresh();
      }, 300);
    };

    const refresh = async (): Promise<void> => {
      if (disposed || inFlight) return;
      inFlight = true;
      try {
        const next = await getRecordingState();
        if (disposed) return;
        stateData = next;
        if (next.errorMessage) showErrorTip(next.errorMessage);
        if (next.status === 'idle') {
          stopPolling();
        } else {
          startPolling();
        }
      } catch {
        // Ignore transient poll errors
      } finally {
        inFlight = false;
      }
    };

    void (async () => {
      void listDisplays()
        .then((list) => {
          if (!disposed) displays = list;
        })
        .catch(() => {});
      await refresh();
      if (disposed) return;
      void getCameraBubbleConfig()
        .then((cfg) => {
          if (!disposed) cameraVisible = Boolean(cfg.enabled);
        })
        .catch(() => {});
      void getRecordingKeystrokeEvents()
        .then((track) => {
          if (!disposed && track?.config) {
            keystrokeHud = track.config;
            void syncRecorderBarWindowHeight();
          }
        })
        .catch(() => {});
      if (isTauriRuntime()) {
        void invoke<{
          maskedWindowIds?: number[];
          maskStyle?: string;
        }>('get_live_assist_state')
          .then((st) => {
            if (disposed || !st) return;
            if (Array.isArray(st.maskedWindowIds)) {
              maskedWindowIds = st.maskedWindowIds;
            }
            if (st.maskStyle === 'solid' || st.maskStyle === 'pixelate') {
              maskStyle = st.maskStyle;
            }
          })
          .catch(() => {});
      }
      const subs = await Promise.all([
        subscribeEvent('recorder-bar-updated', () => {
          if (disposed) return;
          if (displays.length === 0) {
            void listDisplays()
              .then((list) => {
                if (!disposed) displays = list;
              })
              .catch(() => {});
          }
          void refresh();
        }),
        subscribeEvent('recorder-bar-hidden', () => {
          stopPolling();
        }),
        subscribeEvent<CameraBubbleConfig>('camera-bubble-updated', (cfg) => {
          if (!disposed && cfg) {
            cameraVisible = Boolean(cfg.enabled);
          }
        }),
        subscribeEvent<boolean>('teleprompter-visibility-changed', (visible) => {
          if (!disposed) {
            teleprompterVisible = Boolean(visible);
          }
        }),
        subscribeEvent<boolean>('live-assist-draw-mode', (drawing) => {
          if (!disposed) {
            liveDrawing = Boolean(drawing);
          }
        }),
        subscribeEvent<LiveMaskedWindowSnapshot[]>('live-assist-mask-updated', (rects) => {
          if (!disposed && Array.isArray(rects)) {
            maskedWindowIds = rects.map((r) => r.windowId);
          }
        }),
        subscribeEvent<RecordingMarker>('recording-marker-added', () => {
          if (disposed) return;
          markerFlash = true;
          if (markerFlashTimer) clearTimeout(markerFlashTimer);
          markerFlashTimer = setTimeout(() => {
            markerFlashTimer = null;
            markerFlash = false;
          }, 650);
          void refresh();
        }),
        subscribeEvent<AudioLevelPayload>('recording-audio-level', (payload) => {
          if (!disposed && payload && typeof payload === 'object') {
            audioLevel = {
              micLevel: Number.isFinite(payload.micLevel) ? payload.micLevel : 0,
              systemLevel: Number.isFinite(payload.systemLevel) ? payload.systemLevel : 0,
              muted: Boolean(payload.muted),
            };
          }
        }),
        subscribeEvent<RecordedKeystrokeEvent>('live-keystroke-event', (ev) => {
          if (!disposed && ev && ev.label && keystrokeHud.enabled) {
            pushLiveKeyPill(ev);
          }
        }),
        subscribeEvent<KeystrokeHudConfig>('keystroke-hud-config-updated', (cfg) => {
          if (!disposed && cfg) {
            keystrokeHud = cfg;
            void syncRecorderBarWindowHeight();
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
      stopPolling();
      if (errorTipTimer) {
        clearTimeout(errorTipTimer);
        errorTipTimer = null;
      }
      if (markerFlashTimer) {
        clearTimeout(markerFlashTimer);
        markerFlashTimer = null;
      }
      if (keyPillTimer) {
        clearInterval(keyPillTimer);
        keyPillTimer = null;
      }
      for (const fn of unlisteners) fn();
    };
  });

  let errorTipTimer: ReturnType<typeof setTimeout> | null = null;
  function showErrorTip(msg: string): void {
    errorTip = msg;
    if (errorTipTimer) clearTimeout(errorTipTimer);
    if (!msg) return;
    errorTipTimer = setTimeout(() => {
      errorTip = '';
      errorTipTimer = null;
    }, 3800);
  }

  function pushLiveKeyPill(ev: RecordedKeystrokeEvent): void {
    const now = Date.now();
    const hold = Math.max(600, Math.min(3500, keystrokeHud.holdDurationMs || 1450));
    const item: LiveKeyPillItem = {
      id: nextKeyPillSeq++,
      label: ev.label,
      isShortcut: ev.isShortcut,
      expiresAt: now + hold,
    };
    const next = [...liveKeyPills.filter((p) => p.expiresAt > now), item].slice(-4);
    liveKeyPills = next;
    if (!keyPillTimer) {
      keyPillTimer = setInterval(() => {
        const ts = Date.now();
        const kept = liveKeyPills.filter((p) => p.expiresAt > ts);
        liveKeyPills = kept;
        if (kept.length === 0 && keyPillTimer) {
          clearInterval(keyPillTimer);
          keyPillTimer = null;
        }
      }, 220);
    }
  }

  async function toggleKeystrokeHudEnabled(): Promise<void> {
    const nextCfg: KeystrokeHudConfig = {
      ...keystrokeHud,
      enabled: !keystrokeHud.enabled,
    };
    keystrokeHud = nextCfg;
    if (!nextCfg.enabled) {
      liveKeyPills = [];
    }
    await syncRecorderBarWindowHeight();
    try {
      await setRecordingKeystrokeHudConfig(nextCfg, false);
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function toggleKeystrokePrivacyAllKeys(): Promise<void> {
    const nextCfg: KeystrokeHudConfig = {
      ...keystrokeHud,
      showAllKeys: !keystrokeHud.showAllKeys,
    };
    keystrokeHud = nextCfg;
    try {
      await setRecordingKeystrokeHudConfig(nextCfg, false);
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229 || busy) return;
    if (keystrokeHud.enabled && stateData.status === 'recording') {
      const mods: string[] = [];
      if (e.ctrlKey) mods.push('Ctrl');
      if (e.shiftKey) mods.push('Shift');
      if (e.altKey) mods.push('Alt');
      if (e.metaKey) mods.push('Cmd');
      const tsMs = Math.round(stateData.elapsedSec * 1000);
      void recordLiveKeystrokeEvent(tsMs, e.key, mods, keystrokeHud.showAllKeys)
        .then((recorded) => {
          if (recorded) pushLiveKeyPill(recorded);
        })
        .catch(() => {});
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleCancel();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void handleStop();
    } else if (
      e.key === ' ' &&
      stateData.status !== 'countdown' &&
      stateData.status !== 'preparing'
    ) {
      e.preventDefault();
      void togglePause();
    }
  }

  async function toggleMicMute(): Promise<void> {
    if (busy || !stateData.config.recordMicrophone) return;
    try {
      const nextMuted = await setRecordingMicMuted(!audioLevel.muted);
      audioLevel = {
        ...audioLevel,
        micLevel: nextMuted ? 0 : audioLevel.micLevel,
        muted: nextMuted,
      };
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function togglePause(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      stateData = await pauseOrResumeRecording(!isPaused);
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function syncRecorderBarWindowHeight(expandedOverride?: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    const drawerOpen = expandedOverride ?? maskDrawerOpen;
    const baseHeight = drawerOpen ? 246 : 56;
    const extraKeyHud = keystrokeHud.enabled ? 46 : 0;
    try {
      await getCurrentWindow().setSize(new LogicalSize(820, baseHeight + extraKeyHud));
    } catch {
      // Ignore window resize errors in preview environments
    }
  }

  async function refreshMaskWindowCandidates(): Promise<void> {
    loadingMaskWindows = true;
    try {
      availableWindows = await listRecordableWindows();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      loadingMaskWindows = false;
    }
  }

  async function togglePrivacyMaskDrawer(): Promise<void> {
    const nextOpen = !maskDrawerOpen;
    maskDrawerOpen = nextOpen;
    await syncRecorderBarWindowHeight(nextOpen);
    if (nextOpen) {
      await refreshMaskWindowCandidates();
    }
  }

  async function applyMaskedWindows(nextIds: number[], nextStyle: 'pixelate' | 'solid'): Promise<void> {
    maskedWindowIds = nextIds;
    maskStyle = nextStyle;
    if (!isTauriRuntime()) return;
    try {
      await invoke('set_live_assist_masked_windows', {
        windowIds: nextIds,
        maskStyle: nextStyle,
      });
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function toggleMaskedWindowId(windowId: number): Promise<void> {
    const next = maskedWindowIds.includes(windowId)
      ? maskedWindowIds.filter((id) => id !== windowId)
      : [...maskedWindowIds, windowId];
    await applyMaskedWindows(next, maskStyle);
  }

  async function handleStop(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    liveDrawing = false;
    if (maskDrawerOpen) {
      maskDrawerOpen = false;
      void syncRecorderBarWindowHeight(false);
    }
    try {
      await stopScreenRecording();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function toggleLiveDrawing(): Promise<void> {
    if (busy) return;
    try {
      liveDrawing = await setLiveAssistDrawMode(!liveDrawing);
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function handleClearLiveDrawings(): Promise<void> {
    try {
      await clearLiveAssistDrawings();
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  let teleprompterVisible = $state(false);
  let markerFlashTimer: ReturnType<typeof setTimeout> | null = null;

  async function toggleTeleprompter(): Promise<void> {
    try {
      if (teleprompterVisible) {
        await closeTeleprompterWindow();
        teleprompterVisible = false;
      } else {
        await openTeleprompterWithText(null);
        teleprompterVisible = true;
      }
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function handleHideToBackground(): Promise<void> {
    try {
      await hideRecorderBar();
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function handleDropMarker(): Promise<void> {
    if (busy || stateData.status !== 'recording') return;
    try {
      await addRecordingMarker();
      markerFlash = true;
      if (markerFlashTimer) clearTimeout(markerFlashTimer);
      markerFlashTimer = setTimeout(() => {
        markerFlashTimer = null;
        markerFlash = false;
      }, 650);
      stateData = {
        ...stateData,
        markerCount: (stateData.markerCount ?? 0) + 1,
      };
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function toggleCameraBubble(): Promise<void> {
    try {
      if (cameraVisible) {
        await closeCameraBubble();
        cameraVisible = false;
      } else {
        await openCameraBubble();
        cameraVisible = true;
      }
    } catch (err) {
      showErrorTip(String(err));
    }
  }

  async function handleRestart(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      stateData = await restartScreenRecording();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleCancel(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    liveDrawing = false;
    if (maskDrawerOpen) {
      maskDrawerOpen = false;
      void syncRecorderBarWindowHeight(false);
    }
    try {
      await cancelScreenRecording();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} onkeydown={handleWindowKeyDown} />

<div class="hud-root" role="region" aria-label="录屏控制悬浮条">
  <div class="pill" title="按 Ctrl+Shift+R / Alt+Shift+R 可随时停止录屏">
    <div
      class="drag-handle"
      role="presentation"
      onmousedown={startWindowDragFromEvent}
    >
      <span class="rec-dot" class:paused={isPaused || stateData.status === 'preparing' || stateData.status === 'countdown' || stateData.status === 'idle'}></span>
      {#if stateData.status === 'countdown'}
        <span class="mono timer">准备 {stateData.countdownSec}s</span>
      {:else if stateData.status === 'preparing'}
        <span class="mono timer">准备中…</span>
      {:else}
        <span class="mono timer">{formatDurationMmSs(stateData.elapsedSec)}</span>
      {/if}
    </div>

    <span class="meta-badge mono" title={`${activeMonitorBadge} · ${codecLabel}${isInstantMode ? ' · 极速分享' : ' · 演播室'} · 按 Ctrl+Shift+R 可随时停止`}>
      {activeMonitorBadge} · {isInstantMode ? '极速' : codecLabel}
    </span>

    <span class="audio-group" title={isAudioMuted ? '音频已静音' : '实时音频电平指示'}>
      <span class="audio-flags">
        <Icon name={stateData.config.recordSystemAudio ? 'volume-2' : 'volume-x'} size={13} />
      </span>
      {#if stateData.config.recordMicrophone}
        <button
          type="button"
          class="mic-toggle"
          class:muted={audioLevel.muted}
          aria-label={audioLevel.muted ? '取消麦克风静音' : '静音录屏麦克风'}
          title={audioLevel.muted ? '点击恢复麦克风收音' : '点击静音麦克风'}
          onclick={toggleMicMute}
        >
          <Icon name={audioLevel.muted ? 'mic-off' : 'mic'} size={13} />
        </button>
      {/if}
      <span class="vu-meter" class:muted={isAudioMuted} aria-label="实时麦克风与音频音量表">
        {#each vuBars as bar (bar.index)}
          <span
            class="vu-bar"
            class:active={bar.active}
            class:low={bar.zone === 'low'}
            class:mid={bar.zone === 'mid'}
            class:peak={bar.zone === 'peak'}
            style:height="{bar.heightPct}%"
          ></span>
        {/each}
      </span>
    </span>

    <button
      type="button"
      class="hud-btn"
      class:accent-flash={markerFlash}
      disabled={busy || stateData.status !== 'recording'}
      title="在当前时间点打下重点标记，停止后在演播室一键跳转（快捷键 Ctrl+Shift+M）"
      aria-label="在当前录屏时间点添加重点标记"
      onclick={() => void handleDropMarker()}
    >
      <Icon name="star" size={12} />
      打点{#if (stateData.markerCount ?? 0) > 0}<span class="mk-count">{stateData.markerCount}</span>{/if}
    </button>

    <button
      type="button"
      class="hud-btn"
      class:active-pill={liveDrawing}
      disabled={busy || (stateData.status !== 'recording' && stateData.status !== 'paused')}
      title={liveDrawing ? '关闭实时屏幕画笔并恢复穿透 (Esc)' : '开启录屏实时屏幕画笔标注'}
      aria-label={liveDrawing ? '关闭录屏实时屏幕画笔' : '开启录屏实时屏幕画笔'}
      aria-pressed={liveDrawing}
      onclick={() => void toggleLiveDrawing()}
    >
      <Icon name="edit" size={12} />
      画笔
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy || (stateData.status !== 'recording' && stateData.status !== 'paused')}
      title="清空屏幕上的实时画笔标注"
      aria-label="清空录屏实时画笔标注"
      onclick={() => void handleClearLiveDrawings()}
    >
      <Icon name="trash" size={12} />
      清空
    </button>

    <button
      type="button"
      class="hud-btn"
      class:active-pill={maskDrawerOpen || maskedWindowIds.length > 0}
      disabled={busy || (stateData.status !== 'recording' && stateData.status !== 'paused')}
      title="勾选敏感应用窗口，录屏时自动实时跟随并打码遮挡该窗口（即使拖动或缩放窗口也不会泄密）"
      aria-label="配置动态窗口跟随隐私遮挡"
      aria-expanded={maskDrawerOpen}
      onclick={() => void togglePrivacyMaskDrawer()}
    >
      <Icon name="lock" size={12} />
      遮挡{#if maskedWindowIds.length > 0}<span class="mk-count">{maskedWindowIds.length}</span>{/if}
    </button>

    <button
      type="button"
      class="hud-btn"
      class:active-pill={keystrokeHud.enabled}
      title="开启录屏实时按键提示（默认仅显示快捷键与功能键，自动屏蔽普通字符防止密码泄露）"
      aria-label={keystrokeHud.enabled ? '关闭录屏实时按键提示' : '开启录屏实时按键提示'}
      aria-pressed={keystrokeHud.enabled}
      onclick={() => void toggleKeystrokeHudEnabled()}
    >
      <Icon name="keyboard" size={12} />
      按键
    </button>

    <button
      type="button"
      class="hud-btn"
      class:active-pill={cameraVisible}
      title="开启/关闭悬浮摄像头画中画气泡"
      aria-label={cameraVisible ? '关闭摄像头画中画悬浮窗' : '打开摄像头画中画悬浮窗'}
      onclick={() => void toggleCameraBubble()}
    >
      <Icon name="camera" size={12} />
      镜头
    </button>

    <button
      type="button"
      class="hud-btn"
      class:active-pill={teleprompterVisible}
      title="呼出/隐藏录屏隐形提词器（仅自己可见，不录进视频，快捷键 Ctrl+Shift+P）"
      aria-label="切换录屏隐形提词器"
      onclick={() => void toggleTeleprompter()}
    >
      <Icon name="teleprompter" size={12} />
      提词
    </button>

    <button
      type="button"
      class="hud-btn"
      title="隐藏控制栏并继续后台静默录屏（单击系统托盘图标可重新呼出，或按 Ctrl+Shift+R 随时停止）"
      aria-label="隐藏录屏控制栏转入后台静默录屏"
      onclick={() => void handleHideToBackground()}
    >
      <Icon name="eye-off" size={12} />
      后台
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy}
      title="放弃当前片段并立即用同一配置重新开始录制"
      aria-label="放弃当前录屏并一键重新录制"
      onclick={() => void handleRestart()}
    >
      <Icon name="refresh" size={12} />
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy || stateData.status === 'countdown' || stateData.status === 'preparing'}
      aria-label={isPaused ? '恢复屏幕录制' : '暂停屏幕录制'}
      onclick={togglePause}
    >
      <Icon name={isPaused ? 'play' : 'pause'} size={12} />
      {isPaused ? '恢复' : '暂停'}
    </button>

    <button
      type="button"
      class="hud-btn stop"
      disabled={busy}
      title="按 Ctrl+Shift+R / Alt+Shift+R 可随时停止录屏"
      aria-label="停止录屏并打开视频导出工作台"
      onclick={handleStop}
    >
      <Icon name="square" size={11} />
      完成
    </button>

    <button
      type="button"
      class="hud-btn cancel"
      disabled={busy}
      aria-label="取消并放弃本次录屏"
      onclick={handleCancel}
    >
      <Icon name="x" size={13} />
    </button>
  </div>

  {#if keystrokeHud.enabled}
    <div class="keystroke-hud-strip" role="status" aria-label="录屏实时按键提示悬浮条">
      <div class="keystroke-pills-area">
        {#if liveKeyPills.length === 0}
          <span class="keystroke-idle-hint">
            {keystrokeHud.showAllKeys
              ? '按键提示已就绪 · 正在记录全部按键'
              : '按键提示已就绪 · 仅显示快捷键与功能键（自动屏蔽普通输入防密码泄露）'}
          </span>
        {:else}
          {#each liveKeyPills as pill (pill.id)}
            <span class="key-hud-pill mono" class:shortcut={pill.isShortcut}>{pill.label}</span>
          {/each}
        {/if}
      </div>

      <button
        type="button"
        class="key-privacy-chip"
        class:all-keys={keystrokeHud.showAllKeys}
        aria-pressed={keystrokeHud.showAllKeys}
        aria-label={keystrokeHud.showAllKeys
          ? '切换为仅快捷键安全模式（屏蔽普通字符防密码泄露）'
          : '切换为显示全部按键模式'}
        title={keystrokeHud.showAllKeys
          ? '当前显示全部按键，点击切回隐私安全模式'
          : '隐私保护默认模式：仅显示组合快捷键与功能键，点击可开启全部按键'}
        onclick={() => void toggleKeystrokePrivacyAllKeys()}
      >
        {keystrokeHud.showAllKeys ? '🔓 全部按键' : '🛡 仅快捷键'}
      </button>
    </div>
  {/if}

  {#if maskDrawerOpen}
    <section class="mask-drawer" aria-label="动态窗口跟随隐私遮挡选择器">
      <div class="mask-drawer-head">
        <div class="mask-title-wrap">
          <Icon name="shield-check" size={13} />
          <strong>动态窗口隐私遮挡（拖动窗口实时跟随）</strong>
        </div>
        <div class="mask-head-controls">
          <div class="mask-style-seg" role="group" aria-label="选择隐私遮挡样式">
            <button
              type="button"
              class="mask-seg-btn"
              class:active={maskStyle === 'pixelate'}
              aria-label="切换为磨砂马赛克遮罩"
              onclick={() => void applyMaskedWindows(maskedWindowIds, 'pixelate')}
            >
              磨砂打码
            </button>
            <button
              type="button"
              class="mask-seg-btn"
              class:active={maskStyle === 'solid'}
              aria-label="切换为纯黑遮罩"
              onclick={() => void applyMaskedWindows(maskedWindowIds, 'solid')}
            >
              纯黑遮罩
            </button>
          </div>

          {#if maskedWindowIds.length > 0}
            <button
              type="button"
              class="mask-link-btn"
              aria-label="清空全部已勾选的隐私遮挡窗口"
              onclick={() => void applyMaskedWindows([], maskStyle)}
            >
              清空
            </button>
          {/if}

          <button
            type="button"
            class="mask-link-btn"
            disabled={loadingMaskWindows}
            aria-label="刷新当前运行窗口列表"
            onclick={() => void refreshMaskWindowCandidates()}
          >
            {loadingMaskWindows ? '刷新中…' : '刷新'}
          </button>

          <button
            type="button"
            class="mask-link-btn"
            aria-label="收起隐私遮挡面板"
            onclick={() => void togglePrivacyMaskDrawer()}
          >
            收起
          </button>
        </div>
      </div>

      <div class="mask-win-list" role="group" aria-label="勾选需要录屏动态打码的运行窗口">
        {#if availableWindows.length === 0}
          <div class="mask-empty">
            {loadingMaskWindows ? '正在扫描当前运行窗口…' : '暂无可遮挡的桌面窗口'}
          </div>
        {:else}
          {#each availableWindows as win (win.windowId)}
            {@const checked = maskedWindowIds.includes(win.windowId)}
            <button
              type="button"
              class="mask-win-item"
              class:checked
              aria-pressed={checked}
              aria-label={`${checked ? '取消遮挡' : '动态遮挡'}窗口 ${win.title || win.appName}`}
              onclick={() => void toggleMaskedWindowId(win.windowId)}
            >
              <span class="mask-check">{checked ? '✓' : ''}</span>
              <span class="mask-win-title">{win.title || '未命名窗口'}</span>
              {#if win.appName}
                <span class="mask-win-app">{win.appName}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </section>
  {/if}

  {#if errorTip}
    <div class="err-tip" role="alert" title={errorTip}>{errorTip}</div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    width: 100%;
    height: 100%;
    background: var(--hud-surface);
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .hud-root {
    position: relative;
    width: 100%;
    height: 100%;
    background: var(--hud-surface);
    color: var(--text-on-hud);
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    padding: 0;
    box-sizing: border-box;
  }

  .err-tip {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 2px;
    padding: 2px 8px;
    border-radius: 4px;
    font-size: 11px;
    text-align: center;
    background: rgba(200, 30, 30, 0.94);
    color: var(--text-on-hud);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .pill {
    width: 100%;
    height: 56px;
    min-height: 56px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 7px;
    padding: 0 10px;
    border-radius: 0;
    background: linear-gradient(180deg, var(--hud-surface-elevated) 0%, var(--hud-surface) 100%);
    border: 1px solid var(--hud-border);
    box-sizing: border-box;
    white-space: nowrap;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .pill::-webkit-scrollbar {
    display: none;
  }

  .drag-handle {
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: grab;
    flex-shrink: 0;
  }

  .rec-dot {
    width: 10px;
    height: 10px;
    border-radius: 99px;
    background: #ef4444;
    box-shadow: 0 0 0 3px rgba(239, 68, 68, 0.28);
    animation: pulse 1.2s ease-in-out infinite;
  }

  .rec-dot.paused {
    background: #f59e0b;
    box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.25);
    animation: none;
  }

  @keyframes pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.45;
    }
  }

  .timer {
    font-size: 13.5px;
    font-weight: 700;
    color: #ffffff;
    min-width: 46px;
    white-space: nowrap;
  }

  .meta-badge {
    font-size: 10.5px;
    padding: 2px 7px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.12);
    color: #e2e8f0;
    white-space: nowrap;
    flex-shrink: 1;
    min-width: 0;
    max-width: 148px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .audio-group {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 4px;
    flex-shrink: 0;
  }

  .audio-flags {
    display: inline-flex;
    align-items: center;
    color: var(--text-hud-muted);
    font-size: 12px;
    white-space: nowrap;
  }

  .mic-toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 22px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    color: var(--text-on-hud);
    background: var(--bg-hud-hover);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .mic-toggle:hover {
    background: rgba(255, 255, 255, 0.24);
  }

  .mic-toggle.muted {
    background: rgba(239, 68, 68, 0.35);
    color: #fecaca;
  }

  .vu-meter {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 16px;
    width: 24px;
  }

  .vu-meter.muted {
    opacity: 0.4;
  }

  .vu-bar {
    width: 3px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.24);
    transition: height 75ms ease-out, background-color 75ms ease-out;
  }

  .vu-bar.active.low {
    background: #22c55e;
  }

  .vu-bar.active.mid {
    background: #f59e0b;
  }

  .vu-bar.active.peak {
    background: #ef4444;
  }

  .hud-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-on-hud);
    background: var(--bg-hud-hover);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .hud-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .hud-btn.stop {
    background: #dc2626;
    color: #ffffff;
  }

  .hud-btn.stop:hover:not(:disabled) {
    background: #b91c1c;
  }

  .hud-btn.cancel {
    width: 28px;
    padding: 0;
    color: #fca5a5;
  }

  .hud-btn.active-pill {
    background: rgba(37, 99, 235, 0.85);
    color: #ffffff;
  }

  .hud-btn.accent-flash {
    background: #f59e0b;
    color: #0f172a;
  }

  .mk-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: 99px;
    background: #f59e0b;
    color: #0f172a;
    font-size: 10px;
    font-weight: 800;
  }

  .mask-drawer {
    flex: 1;
    min-height: 0;
    padding: 8px 12px 10px;
    background: var(--hud-surface);
    border-left: 1px solid var(--hud-border);
    border-right: 1px solid var(--hud-border);
    border-bottom: 1px solid var(--hud-border);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .mask-drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
  }

  .mask-title-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #e2e8f0;
  }

  .mask-head-controls {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .mask-style-seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.08);
  }

  .mask-seg-btn {
    height: 22px;
    padding: 0 8px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    color: #cbd5e1;
    background: transparent;
  }

  .mask-seg-btn.active {
    background: #2563eb;
    color: #ffffff;
  }

  .mask-link-btn {
    height: 22px;
    padding: 0 8px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.1);
    color: #e2e8f0;
    font-size: 11px;
    font-weight: 600;
  }

  .mask-link-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.2);
  }

  .mask-win-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 5px;
    align-content: start;
  }

  .mask-empty {
    grid-column: 1 / -1;
    padding: 18px 8px;
    text-align: center;
    font-size: 11.5px;
    color: #94a3b8;
  }

  .mask-win-item {
    height: 30px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.2);
    background: rgba(255, 255, 255, 0.05);
    color: #e2e8f0;
    display: flex;
    align-items: center;
    gap: 7px;
    text-align: left;
    overflow: hidden;
  }

  .mask-win-item:hover {
    background: rgba(255, 255, 255, 0.11);
  }

  .mask-win-item.checked {
    border-color: #38bdf8;
    background: rgba(37, 99, 235, 0.34);
    color: #ffffff;
  }

  .mask-check {
    width: 15px;
    height: 15px;
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.38);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 10px;
    font-weight: 800;
    flex-shrink: 0;
  }

  .mask-win-item.checked .mask-check {
    background: #38bdf8;
    border-color: #38bdf8;
    color: #0f172a;
  }

  .mask-win-title {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mask-win-app {
    font-size: 10px;
    color: #94a3b8;
    flex-shrink: 0;
    max-width: 84px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .keystroke-hud-strip {
    height: 46px;
    min-height: 46px;
    flex-shrink: 0;
    padding: 0 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: rgba(15, 23, 42, 0.88);
    border-left: 1px solid var(--hud-border);
    border-right: 1px solid var(--hud-border);
    border-bottom: 1px solid var(--hud-border);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
  }

  .keystroke-pills-area {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    overflow: hidden;
  }

  .keystroke-idle-hint {
    font-size: 11px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .key-hud-pill {
    display: inline-flex;
    align-items: center;
    padding: 4px 10px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 700;
    color: #f8fafc;
    background: rgba(30, 41, 59, 0.92);
    border: 1px solid rgba(148, 163, 184, 0.45);
    box-shadow: 0 4px 12px rgba(2, 6, 23, 0.45);
    white-space: nowrap;
  }

  .key-hud-pill.shortcut {
    background: rgba(37, 99, 235, 0.88);
    border-color: rgba(125, 211, 252, 0.85);
    color: #ffffff;
  }

  .key-privacy-chip {
    height: 24px;
    padding: 0 9px;
    border-radius: 99px;
    font-size: 10.5px;
    font-weight: 700;
    background: rgba(16, 185, 129, 0.2);
    border: 1px solid rgba(52, 211, 153, 0.5);
    color: #a7f3d0;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .key-privacy-chip.all-keys {
    background: rgba(245, 158, 11, 0.24);
    border-color: rgba(251, 191, 36, 0.6);
    color: #fde68a;
  }
</style>
