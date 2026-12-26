import { beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

import {
  captureScrollSeamSnapshot,
  captureVirtualDesktopAllMonitors,
  checkAndDockPinToEdge,
  clampDualAudioGain,
  clampSeamAdjustment,
  classifyDynamicMediaFilePath,
  commitScrollSeamStitch,
  computePinEdgeSnapPreview,
  computeVirtualDesktopBounds,
  createDefaultDualAudioMixConfig,
  createDefaultKeystrokeHudConfig,
  decodePinAnimatedFrame,
  exportStudioDualStreamVideo,
  formatClientKeystrokeEvent,
  formatDualAudioGainPct,
  getActiveKeystrokesAtMs,
  getPinDynamicMedia,
  getPinEdgeDockState,
  getRecordingKeystrokeEvents,
  getScrollSeamFrames,
  injectScrollWheel2Axis,
  loadStudioKeystrokeTrack,
  pinAnimatedMediaFile,
  previewScrollSeamAdjustment,
  recordLiveKeystrokeEvent,
  saveStudioKeystrokeTrack,
  setPinEdgePeekExpanded,
  setRecordingKeystrokeHudConfig,
  undockPinFromEdge,
} from '../apiCaptureStudioV17';

function enableDesktopRuntime(): void {
  Object.defineProperty(globalThis, 'window', {
    value: { __TAURI_INTERNALS__: {} },
    configurable: true,
    writable: true,
  });
}

describe('PinShot v1.17 Items 6-10: Capture Studio, Dual-Stream Export, Dynamic Pin, Spanning & Seam Tuner', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    enableDesktopRuntime();
  });

  describe('Item 6: Privacy-Safe Keystroke HUD & Studio Keystroke Track', () => {
    it('suppresses plain single-char typing by default so passwords never leak', () => {
      const cfg = createDefaultKeystrokeHudConfig();
      expect(cfg.showAllKeys).toBe(false);

      expect(formatClientKeystrokeEvent(100, [], 'p', false, false)).toBeNull();
      expect(formatClientKeystrokeEvent(120, ['Shift'], 'A', false, false)).toBeNull();
      expect(formatClientKeystrokeEvent(140, [], '5', false, false)).toBeNull();
      expect(formatClientKeystrokeEvent(160, [], 'Control', false, false)).toBeNull();
    });

    it('captures modifier shortcuts and safe navigation/function keys cleanly', () => {
      const combo = formatClientKeystrokeEvent(1000, ['Ctrl', 'Shift'], 'p', false, false);
      expect(combo).toEqual({
        timestampMs: 1000,
        label: 'Ctrl + Shift + P',
        modifiers: ['Ctrl', 'Shift'],
        isShortcut: true,
      });

      const macSave = formatClientKeystrokeEvent(1500, ['Cmd'], 's', false, true);
      expect(macSave).toEqual({
        timestampMs: 1500,
        label: '⌘ + S',
        modifiers: ['⌘'],
        isShortcut: true,
      });

      const enterEv = formatClientKeystrokeEvent(2000, [], 'Enter', false, false);
      expect(enterEv?.label).toBe('Enter');
      expect(enterEv?.isShortcut).toBe(true);

      const escEv = formatClientKeystrokeEvent(2100, [], 'Escape', false, false);
      expect(escEv?.label).toBe('Esc');

      const fnEv = formatClientKeystrokeEvent(2200, [], 'F5', false, false);
      expect(fnEv?.label).toBe('F5');
    });

    it('allows plain keys only when user explicitly opts into showAllKeys', () => {
      const plain = formatClientKeystrokeEvent(500, [], 'k', true, false);
      expect(plain).toEqual({
        timestampMs: 500,
        label: 'K',
        modifiers: [],
        isShortcut: false,
      });
    });

    it('computes active keystroke pills with fade window and max pill cap', () => {
      const events = [
        { timestampMs: 1000, label: 'Ctrl + C', modifiers: ['Ctrl'], isShortcut: true },
        { timestampMs: 1200, label: 'Ctrl + V', modifiers: ['Ctrl'], isShortcut: true },
        { timestampMs: 1400, label: 'Enter', modifiers: [], isShortcut: true },
        { timestampMs: 1500, label: 'Esc', modifiers: [], isShortcut: true },
      ];
      const active = getActiveKeystrokesAtMs(events, 1650, 1200, 3);
      expect(active).toHaveLength(3);
      expect(active[0].event.label).toBe('Ctrl + V');
      expect(active[2].event.label).toBe('Esc');
      expect(active[2].alpha).toBeGreaterThan(0.5);
    });

    it('invokes keystroke recording & sidecar IPC commands with 1:1 parity', async () => {
      const cfg = createDefaultKeystrokeHudConfig();
      invokeMock.mockResolvedValueOnce({ timestampMs: 300, label: 'Ctrl + S', modifiers: ['Ctrl'], isShortcut: true });
      await recordLiveKeystrokeEvent(300, 's', ['Ctrl'], false);
      expect(invokeMock).toHaveBeenLastCalledWith('record_live_keystroke_event', {
        timestampMs: 300,
        key: 's',
        modifiers: ['Ctrl'],
        showAllKeys: false,
      });

      invokeMock.mockResolvedValueOnce(cfg);
      await setRecordingKeystrokeHudConfig(cfg, true);
      expect(invokeMock).toHaveBeenLastCalledWith('set_recording_keystroke_hud_config', {
        config: cfg,
        clearBuffer: true,
      });

      invokeMock.mockResolvedValueOnce({ version: 1, videoPath: '', config: cfg, events: [] });
      await getRecordingKeystrokeEvents();
      expect(invokeMock).toHaveBeenLastCalledWith('get_recording_keystroke_events');

      invokeMock.mockResolvedValueOnce({ version: 1, videoPath: 'clip.mp4', config: cfg, events: [] });
      await saveStudioKeystrokeTrack('clip.mp4', cfg, []);
      expect(invokeMock).toHaveBeenLastCalledWith('save_studio_keystroke_track', {
        videoPath: 'clip.mp4',
        config: cfg,
        events: [],
      });

      invokeMock.mockResolvedValueOnce({ version: 1, videoPath: 'clip.mp4', config: cfg, events: [] });
      await loadStudioKeystrokeTrack('clip.mp4');
      expect(invokeMock).toHaveBeenLastCalledWith('load_studio_keystroke_track', {
        videoPath: 'clip.mp4',
      });
    });
  });

  describe('Item 7: Dual-Stream Camera PiP & Dual-Audio Mix Export', () => {
    it('clamps independent dual audio gains to 0.0..2.0 and formats muted state', () => {
      expect(clampDualAudioGain(-0.5)).toBe(0);
      expect(clampDualAudioGain(1.356)).toBe(1.36);
      expect(clampDualAudioGain(3.5)).toBe(2);
      expect(formatDualAudioGainPct(1.25, false)).toBe('125%');
      expect(formatDualAudioGainPct(1.25, true)).toBe('已静音');
    });

    it('invokes export_studio_dual_stream_video with PiP and voice ducking payload', async () => {
      const audioMix = {
        ...createDefaultDualAudioMixConfig(),
        systemAudioGain: 0.85,
        cameraMicGain: 1.4,
        voiceDuckingEnabled: true,
        duckingReductionDb: -12,
      };
      invokeMock.mockResolvedValueOnce({
        outputPath: 'out.mp4',
        width: 1920,
        height: 1080,
        durationMs: 12000,
        fileSizeBytes: 4096000,
        uploadedUrl: '',
        pipelineUsed: 'ffmpeg_dual_stream',
        pipComposited: true,
        dualAudioMixed: true,
        duckingApplied: true,
        keystrokeEventsRendered: 2,
      });

      const payload = {
        studioRequest: {
          project: {} as never,
          format: 'mp4_h264' as const,
          resolution: '1080p' as const,
          fps: 60,
          targetPath: 'out.mp4',
          uploadAfter: false,
          overlayStamps: [],
        },
        pipConfig: {
          enabled: true,
          pipVideoPath: 'clip.pip.webm',
          corner: 'bottom_right',
          shape: 'superellipse',
          scale: 1.15,
          mirrored: true,
          shadowStrength: 0.6,
          speakerPulseEnabled: true,
          hiddenSegmentIds: [],
          hiddenRanges: [],
        },
        audioMix,
      };

      await exportStudioDualStreamVideo(payload);
      expect(invokeMock).toHaveBeenCalledWith('export_studio_dual_stream_video', {
        request: payload,
      });
    });
  });

  describe('Item 8: Dynamic Animated Media Pin & Screen-Edge Magnetic Peek Docking', () => {
    it('classifies GIF/APNG/WebP animated images and MP4/WebM short clips', () => {
      expect(classifyDynamicMediaFilePath('demo.gif')).toEqual({ kind: 'gif', isVideo: false });
      expect(classifyDynamicMediaFilePath('banner.apng')).toEqual({ kind: 'apng', isVideo: false });
      expect(classifyDynamicMediaFilePath('sticker.WEBP')).toEqual({ kind: 'webp', isVideo: false });
      expect(classifyDynamicMediaFilePath('clip.mp4')).toEqual({ kind: 'mp4', isVideo: true });
      expect(classifyDynamicMediaFilePath('loop.webm')).toEqual({ kind: 'webm', isVideo: true });
      expect(classifyDynamicMediaFilePath('readme.md')).toBeNull();
    });

    it('detects magnetic top/left/right screen edges within 12px threshold', () => {
      expect(computePinEdgeSnapPreview(400, 10, 300, 0, 0, 1920, 12)).toBe('top');
      expect(computePinEdgeSnapPreview(5, 300, 300, 0, 0, 1920, 12)).toBe('left');
      expect(computePinEdgeSnapPreview(1614, 300, 300, 0, 0, 1920, 12)).toBe('right');
      expect(computePinEdgeSnapPreview(500, 300, 300, 0, 0, 1920, 12)).toBe('none');
    });

    it('invokes dynamic media pin & edge docking IPC commands cleanly', async () => {
      invokeMock.mockResolvedValueOnce({ meta: { pinId: 'pin_1' }, dynamicMedia: { pinId: 'pin_1' } });
      await pinAnimatedMediaFile('C:/demo.gif', null);
      expect(invokeMock).toHaveBeenLastCalledWith('pin_animated_media_file', {
        filePath: 'C:/demo.gif',
        rect: null,
      });

      invokeMock.mockResolvedValueOnce(null);
      await getPinDynamicMedia('pin_1');
      expect(invokeMock).toHaveBeenLastCalledWith('get_pin_dynamic_media', { pinId: 'pin_1' });

      invokeMock.mockResolvedValueOnce({ frameId: 'f_2', frameIndex: 2, frameCount: 10 });
      await decodePinAnimatedFrame('pin_1', 2);
      expect(invokeMock).toHaveBeenLastCalledWith('decode_pin_animated_frame', {
        pinId: 'pin_1',
        frameIndex: 2,
      });

      invokeMock.mockResolvedValueOnce({ pinId: 'pin_1', edge: 'none' });
      await getPinEdgeDockState('pin_1');
      expect(invokeMock).toHaveBeenLastCalledWith('get_pin_edge_dock_state', { pinId: 'pin_1' });

      invokeMock.mockResolvedValueOnce({ pinId: 'pin_1', edge: 'right', peekCollapsed: true });
      await checkAndDockPinToEdge('pin_1', 12, '#38bdf8', '动图贴图');
      expect(invokeMock).toHaveBeenLastCalledWith('check_and_dock_pin_to_edge', {
        pinId: 'pin_1',
        snapThresholdPx: 12,
        accentColor: '#38bdf8',
        label: '动图贴图',
      });

      invokeMock.mockResolvedValueOnce({ pinId: 'pin_1', edge: 'right', peekCollapsed: false });
      await setPinEdgePeekExpanded('pin_1', true);
      expect(invokeMock).toHaveBeenLastCalledWith('set_pin_edge_peek_expanded', {
        pinId: 'pin_1',
        expanded: true,
      });

      invokeMock.mockResolvedValueOnce({ pinId: 'pin_1', edge: 'none', locked: true });
      await undockPinFromEdge('pin_1', true);
      expect(invokeMock).toHaveBeenLastCalledWith('undock_pin_from_edge', {
        pinId: 'pin_1',
        lockUndocked: true,
      });
    });
  });

  describe('Item 9: Cross-Monitor Virtual Desktop Spanning & 2-Axis Scroll Injection', () => {
    it('computes union bounding box across negative-origin left and positive primary monitors', () => {
      const bounds = computeVirtualDesktopBounds([
        {
          displayId: 1,
          name: 'Left',
          x: -1920,
          y: -100,
          widthPx: 1920,
          heightPx: 1080,
          scaleFactor: 1,
          isDefault: false,
        },
        {
          displayId: 2,
          name: 'Primary',
          x: 0,
          y: 0,
          widthPx: 2560,
          heightPx: 1440,
          scaleFactor: 1.5,
          isDefault: true,
        },
      ]);
      expect(bounds).toEqual({
        minX: -1920,
        minY: -100,
        totalWidth: 4480,
        totalHeight: 1540,
      });
      expect(computeVirtualDesktopBounds([])).toBeNull();
    });

    it('invokes capture_virtual_desktop_all_monitors and inject_scroll_wheel_2axis', async () => {
      invokeMock.mockResolvedValueOnce({ sessionId: 'vdesk_1' });
      await captureVirtualDesktopAllMonitors('standard');
      expect(invokeMock).toHaveBeenLastCalledWith('capture_virtual_desktop_all_monitors', {
        mode: 'standard',
      });

      invokeMock.mockResolvedValueOnce(undefined);
      await injectScrollWheel2Axis(0, 4);
      expect(invokeMock).toHaveBeenLastCalledWith('inject_scroll_wheel_2axis', {
        verticalNotches: 0,
        horizontalNotches: 4,
      });
    });
  });

  describe('Item 10: Scrolling Capture Interactive Seam Alignment & Overlap Fine-Tuner', () => {
    it('clamps seam overlap, cross-axis nudge, and sticky trims safely within axis bounds', () => {
      const clamped = clampSeamAdjustment(
        {
          seamIndex: 0,
          dx: 999,
          dy: -500,
          overlapPx: 999,
          trimTopPx: 500,
          trimBottomPx: -20,
        },
        600
      );
      expect(clamped).toEqual({
        seamIndex: 0,
        dx: 240,
        dy: -240,
        overlapPx: 599,
        trimTopPx: 200,
        trimBottomPx: 0,
      });
    });

    it('invokes seam snapshot, list, preview, and lossless commit commands', async () => {
      invokeMock.mockResolvedValueOnce({ sessionId: 's1', direction: 'vertical', frameCount: 3, seams: [] });
      await captureScrollSeamSnapshot();
      expect(invokeMock).toHaveBeenLastCalledWith('capture_scroll_seam_snapshot');

      invokeMock.mockResolvedValueOnce({ sessionId: 's1', direction: 'vertical', frameCount: 3, seams: [] });
      await getScrollSeamFrames();
      expect(invokeMock).toHaveBeenLastCalledWith('get_scroll_seam_frames');

      const adj = { seamIndex: 0, dx: 0, dy: 40, overlapPx: 120, trimTopPx: 48, trimBottomPx: 0 };
      invokeMock.mockResolvedValueOnce({ seamIndex: 0, previewFrameId: 'seam_prev_1', alignmentScore: 0.99 });
      await previewScrollSeamAdjustment(adj);
      expect(invokeMock).toHaveBeenLastCalledWith('preview_scroll_seam_adjustment', {
        adjustment: adj,
      });

      invokeMock.mockResolvedValueOnce({ action: 'copy', success: true });
      await commitScrollSeamStitch([adj], 'copy', null);
      expect(invokeMock).toHaveBeenLastCalledWith('commit_scroll_seam_stitch', {
        adjustments: [adj],
        action: 'copy',
        targetPath: null,
      });
    });
  });

  describe('Code Hygiene Guard', () => {
    it('never uses Array.from( in apiCaptureStudioV17.ts', () => {
      const srcPath = resolve(__dirname, '../apiCaptureStudioV17.ts');
      const content = readFileSync(srcPath, 'utf8');
      expect(content).not.toContain('Array.from(');
    });
  });
});
