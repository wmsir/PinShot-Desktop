import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { renderWatermarkToContext } from '../annotationEngine';
import { shouldIgnoreWindowDragTarget } from '../api';
import { isEditableEventTarget } from '../studioHelpers';
import type { WatermarkConfig } from '../types';

interface RecordedFillText {
  text: string;
  x: number;
  y: number;
  align: CanvasTextAlign;
  baseline: CanvasTextBaseline;
  alpha: number;
  font: string;
}

function createMockWatermarkContext() {
  const fillTexts: RecordedFillText[] = [];
  const scales: Array<[number, number]> = [];
  const rotations: number[] = [];
  const rects: Array<[number, number, number, number]> = [];
  let saveDepth = 0;
  let clipped = false;

  const ctx = {
    font: '',
    globalAlpha: 1,
    fillStyle: '',
    shadowColor: '',
    shadowBlur: 0,
    shadowOffsetX: 0,
    shadowOffsetY: 0,
    textAlign: 'start' as CanvasTextAlign,
    textBaseline: 'alphabetic' as CanvasTextBaseline,
    save() {
      saveDepth += 1;
    },
    restore() {
      saveDepth -= 1;
    },
    scale(x: number, y: number) {
      scales.push([x, y]);
    },
    beginPath() {},
    rect(x: number, y: number, w: number, h: number) {
      rects.push([x, y, w, h]);
    },
    clip() {
      clipped = true;
    },
    translate() {},
    rotate(rad: number) {
      rotations.push(rad);
    },
    measureText(text: string) {
      return { width: text.length * 12 } as TextMetrics;
    },
    fillText(text: string, x: number, y: number) {
      fillTexts.push({
        text,
        x,
        y,
        align: this.textAlign,
        baseline: this.textBaseline,
        alpha: this.globalAlpha,
        font: this.font,
      });
    },
  };

  return {
    ctx: ctx as unknown as CanvasRenderingContext2D,
    fillTexts,
    scales,
    rotations,
    rects,
    getSaveDepth: () => saveDepth,
    wasClipped: () => clipped,
  };
}

describe('v1.3.6 UX hardening helpers', () => {
  it('detects editable targets (input/textarea/select/contentEditable) and ignores non-editable nodes', () => {
    expect(isEditableEventTarget(null)).toBe(false);
    expect(isEditableEventTarget({ tagName: 'INPUT' } as unknown as EventTarget)).toBe(true);
    expect(isEditableEventTarget({ tagName: 'textarea' } as unknown as EventTarget)).toBe(true);
    expect(isEditableEventTarget({ tagName: 'SELECT' } as unknown as EventTarget)).toBe(true);
    expect(isEditableEventTarget({ tagName: 'DIV', isContentEditable: true } as unknown as EventTarget)).toBe(true);
    expect(
      isEditableEventTarget({
        tagName: 'DIV',
        getAttribute: (n: string) => (n === 'contenteditable' ? 'plaintext-only' : null),
      } as unknown as EventTarget)
    ).toBe(true);
    expect(
      isEditableEventTarget({
        tagName: 'DIV',
        getAttribute: (n: string) => (n === 'contenteditable' ? '' : null),
      } as unknown as EventTarget)
    ).toBe(true);
    expect(isEditableEventTarget({ tagName: 'CANVAS', isContentEditable: false } as unknown as EventTarget)).toBe(
      false
    );
    expect(isEditableEventTarget({ tagName: 'BUTTON', isContentEditable: false } as unknown as EventTarget)).toBe(
      false
    );
  });

  it('ignores OS window drag inside interactive controls, .selectable, .text-pin-body, and text child nodes', () => {
    const makeEl = (matches: string[]) =>
      ({
        closest: (selector: string) =>
          matches.some((m) => selector.includes(m)) ? {} : null,
      }) as unknown as EventTarget;

    expect(shouldIgnoreWindowDragTarget(null)).toBe(false);
    expect(shouldIgnoreWindowDragTarget(makeEl(['.text-pin-body']))).toBe(true);
    expect(shouldIgnoreWindowDragTarget(makeEl(['.selectable']))).toBe(true);
    expect(shouldIgnoreWindowDragTarget(makeEl(['button']))).toBe(true);
    expect(shouldIgnoreWindowDragTarget(makeEl(['input']))).toBe(true);

    // Text node child inside .text-pin-body should fall back to parentElement.closest(...)
    const textNodeInsideCard = {
      parentElement: {
        closest: (selector: string) => (selector.includes('.text-pin-body') ? {} : null),
      },
    } as unknown as EventTarget;
    expect(shouldIgnoreWindowDragTarget(textNodeInsideCard)).toBe(true);

    // Header bar and image stage remain draggable
    expect(shouldIgnoreWindowDragTarget(makeEl(['.text-pin-head']))).toBe(false);
    expect(shouldIgnoreWindowDragTarget(makeEl(['.pin-img']))).toBe(false);
  });

  it('renders crisp CJK + Latin watermarks in corner and diagonal tile modes with DPR scaling & clamping', () => {
    const disabledWm: WatermarkConfig = {
      enabled: false,
      text: '瞬贴 PinShot · 机密',
      opacity: 0.4,
      position: 'bottom_right',
      fontSizePx: 14,
    };
    const disabledMock = createMockWatermarkContext();
    renderWatermarkToContext(disabledMock.ctx, 800, 500, disabledWm, 2);
    expect(disabledMock.fillTexts).toHaveLength(0);

    const blankMock = createMockWatermarkContext();
    renderWatermarkToContext(blankMock.ctx, 800, 500, { ...disabledWm, enabled: true, text: '   ' }, 2);
    expect(blankMock.fillTexts).toHaveLength(0);

    // Corner positioning: bottom_right, top_right, bottom_left
    for (const [position, expectedAlign, expectedBaseline] of [
      ['bottom_right', 'right', 'bottom'],
      ['top_right', 'right', 'top'],
      ['bottom_left', 'left', 'bottom'],
    ] as const) {
      const m = createMockWatermarkContext();
      renderWatermarkToContext(
        m.ctx,
        640,
        360,
        {
          enabled: true,
          text: '瞬贴 PinShot · 内部参考',
          opacity: 0.45,
          position,
          fontSizePx: 16,
        },
        1.5
      );
      expect(m.getSaveDepth()).toBe(0);
      expect(m.wasClipped()).toBe(true);
      expect(m.scales).toEqual([[1.5, 1.5]]);
      expect(m.rects).toEqual([[0, 0, 640, 360]]);
      expect(m.fillTexts).toHaveLength(1);
      expect(m.fillTexts[0].text).toBe('瞬贴 PinShot · 内部参考');
      expect(m.fillTexts[0].align).toBe(expectedAlign);
      expect(m.fillTexts[0].baseline).toBe(expectedBaseline);
      expect(m.fillTexts[0].alpha).toBeCloseTo(0.45, 4);
      expect(m.fillTexts[0].font).toContain('16px');
    }

    // Diagonal tiled watermark (-24deg)
    const tileMock = createMockWatermarkContext();
    renderWatermarkToContext(
      tileMock.ctx,
      800,
      500,
      {
        enabled: true,
        text: '机密 · fwpt.cn',
        opacity: 1.5, // clamped to 1
        position: 'center_tile',
        fontSizePx: 14,
      },
      2
    );
    expect(tileMock.getSaveDepth()).toBe(0);
    expect(tileMock.wasClipped()).toBe(true);
    expect(tileMock.rotations).toHaveLength(1);
    expect(tileMock.rotations[0]).toBeCloseTo((-24 * Math.PI) / 180, 5);
    expect(tileMock.fillTexts.length).toBeGreaterThan(6);
    expect(tileMock.fillTexts[0].alpha).toBe(1);
    expect(tileMock.fillTexts[0].text).toBe('机密 · fwpt.cn');
  });
});

describe('v1.3.6 regression guards across views & components', () => {
  it('guards CaptureOverlayView keyboard/contextmenu, WYSIWYG watermark export, and no-op drag undo', () => {
    const overlaySrc = readFileSync(resolve(__dirname, '../../views/CaptureOverlayView.svelte'), 'utf8');
    const beautifySrc = readFileSync(resolve(__dirname, '../../components/BeautifyPanel.svelte'), 'utf8');

    expect(overlaySrc).toContain('isEditableEventTarget(e.target)');
    expect(overlaySrc).toContain('renderWatermarkToContext');
    expect(overlaySrc).toContain('dragAnnDirty');
    expect(overlaySrc).toContain('cancelTextDraft();');
    expect(overlaySrc).toContain('if (e.ctrlKey || e.metaKey || e.altKey)');
    expect(overlaySrc).toContain('watermark: { ...beautifyConfig.watermark, enabled: false }');
    expect(overlaySrc).toContain("action !== 'ocr' &&");
    expect(overlaySrc).toContain("action !== 'qr' &&");
    expect(overlaySrc).toContain('oncontextmenu={(e) => e.stopPropagation()}');
    expect(beautifySrc).toContain('oncontextmenu={(e) => e.stopPropagation()}');
    expect(beautifySrc).toContain('onmousedown={(e) => e.stopPropagation()}');
  });

  it('guards PaywallView + ProMembershipTab Escape against open checkout / paid guest license codes and IME Enter', () => {
    const paywallSrc = readFileSync(resolve(__dirname, '../../views/PaywallView.svelte'), 'utf8');
    const proTabSrc = readFileSync(resolve(__dirname, '../../components/ProMembershipTab.svelte'), 'utf8');

    expect(paywallSrc).toContain('e.isComposing || e.keyCode === 229');
    expect(paywallSrc).toContain('!proTabModalState.hasModal');
    expect(paywallSrc).toContain('onModalStateChange=');

    expect(proTabSrc).toContain('onModalStateChange?:');
    expect(proTabSrc).toContain('handleModalKeyDown');
    expect(proTabSrc).toContain('if (checkoutPaidResult?.licenseCode)');
    expect(proTabSrc).toContain('!e.isComposing && e.keyCode !== 229 && e.key === \'Enter\' && submitLicense()');
    expect(proTabSrc).toContain('!e.isComposing && e.keyCode !== 229 && e.key === \'Enter\' && submitClaimCode()');
  });

  it('guards PinWindowView text selection, Ctrl+C selection preservation, native OS context menu & 4-direction rotation', () => {
    const pinSrc = readFileSync(resolve(__dirname, '../../views/PinWindowView.svelte'), 'utf8');

    expect(pinSrc).toContain('meta.isTextCard && selectedText');
    expect(pinSrc).toContain('showPinContextMenu');
    expect(pinSrc).toContain('computePinChromeMode');
    expect(pinSrc).toContain('computePinMediaGeometry');
    expect(pinSrc).not.toContain('class="ctx-menu');
  });

  it('guards OcrResultView, PinManagerTab, SettingsTab, and VideoPreviewView against IME, focus, IPC spam, and stale segment bugs', () => {
    const ocrSrc = readFileSync(resolve(__dirname, '../../views/OcrResultView.svelte'), 'utf8');
    const pinMgrSrc = readFileSync(resolve(__dirname, '../../components/PinManagerTab.svelte'), 'utf8');
    const settingsSrc = readFileSync(resolve(__dirname, '../../components/SettingsTab.svelte'), 'utf8');
    const videoSrc = readFileSync(resolve(__dirname, '../../views/VideoPreviewView.svelte'), 'utf8');

    expect(ocrSrc).toContain('if (e.isComposing || e.keyCode === 229) return;');
    expect(pinMgrSrc).toContain('!e.isComposing && e.keyCode !== 229 && e.key === \'Enter\' && handleCreateGroup()');

    expect(settingsSrc).toContain('bind:this={hotkeyInputEl}');
    expect(settingsSrc).toContain('hotkeyInputEl?.focus()');
    expect(settingsSrc).toContain('commitFilenameTemplate');
    expect(settingsSrc).toContain('commitLicenseServerUrl');
    expect(settingsSrc).not.toContain("oninput={(e) => patch('filenameTemplate'");
    expect(settingsSrc).not.toContain("oninput={(e) => patch('licenseServerUrl'");

    expect(videoSrc).toContain('durationKnownAtInit');
    expect(videoSrc).toContain('document.fullscreenElement');
    expect(videoSrc).toContain('if (busyLabel) return;');
    expect(videoSrc).toContain('handleSegStartInput');
    expect(videoSrc).toContain('handleSegEndInput');
    expect(videoSrc).toContain('e.currentTarget.value = String(segStartSec)');
    expect(videoSrc).toContain('e.currentTarget.value = String(segEndSec)');
    expect(videoSrc).toContain('background: #0b1120;');
    expect(videoSrc).toContain('loadingSession');
  });

  it('guards v1.10.0 Pro sidebar scrollability, license focus, universal photo editor, recording confirm gates, red-border menu & anti-white-screen', () => {
    const dashboardSrc = readFileSync(resolve(__dirname, '../../views/DashboardView.svelte'), 'utf8');
    const proTabSrc = readFileSync(resolve(__dirname, '../../components/ProMembershipTab.svelte'), 'utf8');
    const overlaySrc = readFileSync(resolve(__dirname, '../../views/CaptureOverlayView.svelte'), 'utf8');
    const indexHtml = readFileSync(resolve(__dirname, '../../../index.html'), 'utf8');
    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');
    const windowsRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/windows.rs'), 'utf8');
    const winPlatformRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-platform/src/windows.rs'),
      'utf8'
    );

    // 1. Pro upgrade / license entry never clipped & always expands/focuses activation input
    expect(dashboardSrc).toContain('overflow-y: auto;');
    expect(dashboardSrc).toContain('openProAndFocusLicense');
    expect(dashboardSrc).toContain('focusLicenseSignal');
    expect(proTabSrc).toContain('focusLicenseSignal?: number');
    expect(proTabSrc).toContain('licenseFoldOpen = $state(true)');

    // 2. Every video / GIF recording entry requires explicit user confirmation before starting
    expect(dashboardSrc).toContain("subscribeEvent<{ targetKind?: RecordingTargetKind }>('open-studio-recorder'");
    expect(dashboardSrc).not.toMatch(/else if \(actionId === 'record_full' \|\| actionId === 'record'\) \{\s*await startScreenRecording\(\)/);
    expect(libRs).toContain('open_recording_confirmation_dialog');
    expect(overlaySrc).toContain('确认开始录屏 (Enter)');
    expect(overlaySrc).toContain('确认录制 GIF (Enter)');

    // 3. Red border right-click context menu on native hollow Win32 border (interior stays click-through)
    expect(winPlatformRs).toContain('TrackPopupMenu');
    expect(winPlatformRs).toContain('WM_RBUTTONUP');
    expect(winPlatformRs).toContain('set_native_recording_border_menu_handler');
    expect(libRs).toContain('dispatch_native_recording_border_action');
    expect(windowsRs).toContain('sync_recording_border_menu_state');

    // 4. Multi-layer anti-white-screen defense (synchronous index.html dark boot + WebView2 win.show wakeup + dark VIDEO_PREVIEW bg)
    expect(indexHtml).toContain('ps-boot-dark');
    expect(indexHtml).toContain('ps-boot-transparent');
    expect(windowsRs).toContain('restore_foreground_window_if_stolen');
    expect(windowsRs).toContain('force_window_repaint');
    expect(windowsRs).toMatch(/if label == WINDOW_VIDEO_PREVIEW[\s\S]*?background_color\(HUD_DARK_BG\)/);
  });

  it('guards v1.10.2 portable media path resolution, out-of-lock eviction, live search sync & batch history tools', () => {
    const toolsRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/commands/tools.rs'), 'utf8');
    const splitRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/commands/split.rs'), 'utf8');
    const stateRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/state.rs'), 'utf8');
    const historyTabSrc = readFileSync(resolve(__dirname, '../../components/HistoryTab.svelte'), 'utf8');

    // Reveal, export, split compare, split dock, and file cleanup must all resolve portable media paths
    expect(toolsRs).toMatch(/fn reveal_history_item_in_folder[\s\S]*?resolve_existing_media_path/);
    expect(toolsRs).toMatch(/fn export_history_items_to_folder[\s\S]*?resolve_existing_media_path/);
    expect(toolsRs).toContain('pub async fn delete_history_items_batch');
    expect(splitRs).not.toContain('Path::new(&hist.file_path)');
    expect(splitRs).toContain('resolve_existing_media_path(&hist.file_path, hist.kind)');

    // Eviction in record_history_item must clean files outside the history mutex via delete_history_item_files
    expect(stateRs).toMatch(/fn record_history_item[\s\S]*?delete_history_item_files/);
    expect(stateRs).toMatch(/fn delete_history_item_files[\s\S]*?resolve_existing_media_path/);

    // HistoryTab live search sync, unstarred clear guard, and multi-type batch selection
    expect(historyTabSrc).toContain('const liveById = new Map');
    expect(historyTabSrc).toContain('disabled={unstarredCount === 0}');
    expect(historyTabSrc).toContain('onDeleteItemsBatch');
    expect(historyTabSrc).toContain('selectedImageIds');
    expect(historyTabSrc).toContain('toggleSelectAllFiltered');
  });

  it('guards v1.10.3 5-layer WebView2 white-screen prevention & tray left-click ShowMain default', () => {
    const windowsRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/windows.rs'), 'utf8');
    const winPlatformRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-platform/src/windows.rs'),
      'utf8'
    );
    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');
    const stateRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/state.rs'), 'utf8');
    const mainTs = readFileSync(resolve(__dirname, '../../main.ts'), 'utf8');
    const settingsTabSrc = readFileSync(resolve(__dirname, '../../components/SettingsTab.svelte'), 'utf8');
    const typesTs = readFileSync(resolve(__dirname, '../types.ts'), 'utf8');

    // 1. WebView2 ProcessFailed auto-recovery + direct ICoreWebView2Controller compositor wake-up
    expect(windowsRs).toContain('install_webview_white_screen_guard');
    expect(windowsRs).toContain('add_ProcessFailed');
    expect(windowsRs).toContain('wake_webview_compositor');
    expect(windowsRs).toContain('ensure_webview_awake_on_focus');
    expect(windowsRs).toContain('SetIsVisible(false)');
    expect(windowsRs).toContain('SetIsVisible(true)');
    expect(windowsRs).toContain('NotifyParentWindowPositionChanged');
    expect(libRs).toContain('WindowEvent::Focused(true)');
    expect(libRs).toContain('ensure_webview_awake_on_focus');

    // 2. Skip redundant SetWindowDisplayAffinity toggles and never toggle WDA_EXCLUDEFROMCAPTURE on hidden main
    expect(winPlatformRs).toContain('GetWindowDisplayAffinity');
    expect(winPlatformRs).toContain('is_window_excluded_from_capture');
    const hideFnStart = windowsRs.indexOf('pub fn hide_windows_for_screen_capture');
    const hideFnEnd = windowsRs.indexOf('pub async fn wait_for_compositor_after_hide', hideFnStart);
    expect(hideFnStart).toBeGreaterThan(-1);
    expect(hideFnEnd).toBeGreaterThan(hideFnStart);
    const hideFnBody = windowsRs.slice(hideFnStart, hideFnEnd);
    expect(hideFnBody).not.toContain('apply_window_capture_exclusion');

    // 3. Frontend GPU paint nudge & blank-DOM auto-remount self-healing
    expect(mainTs).toContain('__pinshotWakePaint');
    expect(mainTs).toContain('childElementCount === 0');
    expect(mainTs).toContain("addEventListener('visibilitychange'");

    // 4. Tray left-click defaults to ShowMain (with legacy settings.json migration & double-click support)
    expect(typesTs).toContain("trayLeftClickAction: 'show_main'");
    expect(stateRs).toContain('tray_left_click_explicit');
    expect(libRs).toContain('TrayIconEvent::DoubleClick');
    expect(settingsTabSrc.indexOf("id: 'show_main'")).toBeLessThan(settingsTabSrc.indexOf("id: 'capture'"));
  });

  it('guards zero-flash startup, route code-splitting, least-privilege capabilities, theme sync & native localization', () => {
    const tauriConf = JSON.parse(
      readFileSync(resolve(__dirname, '../../../../src-tauri/tauri.conf.json'), 'utf8')
    );
    const defaultCap = JSON.parse(
      readFileSync(resolve(__dirname, '../../../../src-tauri/capabilities/default.json'), 'utf8')
    );
    const indexHtml = readFileSync(resolve(__dirname, '../../../index.html'), 'utf8');
    const bootJs = readFileSync(resolve(__dirname, '../../../public/boot.js'), 'utf8');
    const appSvelte = readFileSync(resolve(__dirname, '../../App.svelte'), 'utf8');
    const themeTs = readFileSync(resolve(__dirname, '../theme.ts'), 'utf8');
    const apiTs = readFileSync(resolve(__dirname, '../api.ts'), 'utf8');
    const i18nIndexTs = readFileSync(resolve(__dirname, '../i18n/index.ts'), 'utf8');

    // 1. Main window boots hidden until WebView2 first paint signals notify_window_ready
    const mainWin = tauriConf.app.windows.find((w: { label: string }) => w.label === 'main');
    expect(mainWin?.visible).toBe(false);
    expect(indexHtml).toContain('<script src="/boot.js"></script>');
    const scriptTags = [...indexHtml.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)];
    expect(scriptTags.length).toBeGreaterThanOrEqual(2);
    for (const [, attrs, body] of scriptTags) {
      expect(attrs).toMatch(/\bsrc=/);
      expect(body.trim()).toBe('');
    }
    expect(bootJs).toContain('pinshot.theme.v1');
    expect(bootJs).toContain('ps-boot-surface');

    // 2. App.svelte lazily loads views per route instead of eagerly importing all 19 views on startup
    expect(appSvelte).toContain('VIEW_LOADERS');
    expect(appSvelte).toContain('notifyWindowReady');
    expect(appSvelte).not.toContain("import VideoPreviewView from './views/VideoPreviewView.svelte'");
    expect(appSvelte).not.toContain("import PhotoEditorView from './views/PhotoEditorView.svelte'");

    // 3. Theme persistence + native OS titlebar sync
    expect(themeTs).toContain('pinshot.theme.v1');
    expect(themeTs).toContain('setTheme');

    // 4. Least-privilege capabilities (no global fs:default) & safe external URL guard
    expect(defaultCap.permissions).not.toContain('fs:default');
    expect(apiTs).toContain('isSafeExternalUrl');
    expect(apiTs).toContain('sync_app_locale');
    expect(i18nIndexTs).toContain('syncAppLocale');
  });

  it('guards pass-2 domBridge caching, overlay/HUD interaction safety, modal IME/confirm hardening & zero tech-stack copy', () => {
    const domBridgeTs = readFileSync(resolve(__dirname, '../i18n/domBridge.ts'), 'utf8');
    const overlaySrc = readFileSync(resolve(__dirname, '../../views/CaptureOverlayView.svelte'), 'utf8');
    const gifBarSrc = readFileSync(resolve(__dirname, '../../views/GifBarView.svelte'), 'utf8');
    const mediaHubSrc = readFileSync(resolve(__dirname, '../../components/MediaHubTab.svelte'), 'utf8');
    const settingsTabSrc = readFileSync(resolve(__dirname, '../../components/SettingsTab.svelte'), 'utf8');
    const feedbackModalSrc = readFileSync(resolve(__dirname, '../../components/FeedbackModal.svelte'), 'utf8');
    const studioModalSrc = readFileSync(resolve(__dirname, '../../components/StudioRecorderModal.svelte'), 'utf8');

    // 1. domBridge skips user-generated content and caches dictionary lookups
    expect(domBridgeTs).toContain('.row-text');
    expect(domBridgeTs).toContain('.cue-p');
    expect(domBridgeTs).toContain('.poster-title');
    expect(domBridgeTs).toContain('dict.cache');

    // 2. CaptureOverlay supports Ctrl/Cmd+Shift+Z redo and guards annotations against stray outside clicks
    expect(overlaySrc).toMatch(/k === 'z'[\s\S]*?if \(e\.shiftKey\)[\s\S]*?redoAnnotations\(\)/);
    expect(overlaySrc).toContain('annotations.length === 0');

    // 3. GifBar encoding status does not loop save dialog on cancel
    expect(gifBarSrc).toContain("gifState.status !== 'encoding'");

    // 4. Modals guard IME composition & destructive account deletion requires two-step confirmation
    expect(feedbackModalSrc).toContain('confirmDeleteArmed');
    expect(feedbackModalSrc).toContain('e.isComposing');
    expect(studioModalSrc).toContain('e.isComposing');

    // 5. User-facing UI copy must not expose implementation tech-stack or plugin jargon
    expect(mediaHubSrc).not.toMatch(/WebGL2|whisper\.cpp|whisper-cli|ffmpeg\.org|ffprobe|gyan\.dev|hf-mirror\.com|Large-v3-Turbo|Whisper Tiny|Whisper Base|CPU \/ GPU/);
    expect(settingsTabSrc).not.toContain('AppBar');
    expect(settingsTabSrc).not.toMatch(/ffmpeg\.org|ffprobe|gyan\.dev/);
  });

  it('guards Windows DWM-cloaked zero-white-screen startup and consumer-friendly one-click plugin store', () => {
    const winPlatformRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-platform/src/windows.rs'),
      'utf8'
    );
    const windowsRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/windows.rs'), 'utf8');
    const appSvelte = readFileSync(resolve(__dirname, '../../App.svelte'), 'utf8');
    const indexHtml = readFileSync(resolve(__dirname, '../../../index.html'), 'utf8');
    const dashboardSrc = readFileSync(resolve(__dirname, '../../views/DashboardView.svelte'), 'utf8');
    const mediaHubSrc = readFileSync(resolve(__dirname, '../../components/MediaHubTab.svelte'), 'utf8');
    const settingsTabSrc = readFileSync(resolve(__dirname, '../../components/SettingsTab.svelte'), 'utf8');

    // 1. Windows startup cloaks HWND via DWMWA_CLOAK so WebView2 pre-paints tabs offscreen before reveal,
    //    and first reveal avoids SetIsVisible(false) flash via show_main_window_impl(app, false).
    expect(winPlatformRs).toContain('DWMWA_CLOAK');
    expect(winPlatformRs).toContain('pub fn set_window_cloaked');
    expect(windowsRs).toContain('MAIN_WINDOW_CLOAKED');
    expect(windowsRs).toContain('show_main_window_impl(app, false)');

    // 2. Frontend never reveals main while ActiveViewComponent is null, renders pure-CSS boot shell,
    //    and splits fast RAM-only hydration before onInitialReady.
    expect(indexHtml).toContain('ps-boot-shell');
    expect(appSvelte).toContain('ps-boot-shell');
    expect(appSvelte).toContain('postMountCapTimer');
    expect(dashboardSrc).toContain('refreshFirstPaintCritical');
    expect(dashboardSrc).toContain('refreshSecondaryCore');

    // 3. Both MediaHubTab and SettingsTab expose consumer-friendly one-click download, cancel, package size labels, and hide raw tech jargon
    expect(mediaHubSrc).toContain('downloadOfficialFfmpeg');
    expect(mediaHubSrc).toContain('cancelFfmpegDownload');
    expect(mediaHubSrc).toContain('扩展插件中心');
    expect(mediaHubSrc).toContain('全格式影音扩展包');
    expect(mediaHubSrc).toContain('离线语音与双语字幕包');
    expect(mediaHubSrc).toContain('pkg-size-pill');
    expect(settingsTabSrc).toContain('onDownloadOfficialFfmpeg');
    expect(settingsTabSrc).toContain('onCancelFfmpegDownload');
    expect(settingsTabSrc).toContain('全格式影音与导出扩展包');
    expect(settingsTabSrc).toContain('handlePickAndEnableLocalFfmpeg');

    // 4. MediaHubTab never overlaps engines-view beneath player-shell, keeps PiP alive across tab switches
    expect(mediaHubSrc).toContain("{:else if hubView === 'engines'}");
    expect(mediaHubSrc).not.toMatch(/\{:else\}\s*<div class="engines-view">/);
    expect(mediaHubSrc).toContain('if (!active) return;');
    expect(mediaHubSrc).toContain('inert={hubView !== \'player\'}');
    expect(dashboardSrc).toContain('class="media-hub-host"');
    expect(dashboardSrc).toContain('inert={activeTab !== \'media\'}');
    expect(dashboardSrc).toContain('active={activeTab === \'media\'}');

    // 5. Popout cinema window (media-player) inherits & live-syncs the main window theme (never forced dark)
    //    and exposes switchable commercial AV background skins synchronized across both windows.
    const bootJs = readFileSync(resolve(__dirname, '../../../public/boot.js'), 'utf8');
    expect(appSvelte).not.toMatch(/DARK_ONLY_VIEWS\s*=\s*new Set\(\[[\s\S]*?'media-player'[\s\S]*?\]\)/);
    expect(bootJs).not.toContain("view === 'media-player'");
    expect(windowsRs).not.toMatch(/fn is_dark_studio_window\([^)]*\)[^{]*\{[^}]*WINDOW_MEDIA_PLAYER/);
    expect(windowsRs).toMatch(/fn sync_main_window_theme\([^)]*\)[^{]*\{[^}]*WINDOW_MEDIA_PLAYER/);
    expect(mediaHubSrc).toContain('MEDIA_BG_THEMES');
    expect(mediaHubSrc).toContain('bg-picker-popover');
    expect(mediaHubSrc).toContain('computeClampedPopoverPosition');
    expect(mediaHubSrc).toContain('editingSubtitles = $state(false)');
    expect(mediaHubSrc).toContain('编辑字幕');
    expect(mediaHubSrc).toContain('SUBTITLE_TARGET_LANG_OPTIONS');
    expect(mediaHubSrc).toContain('setMediaCustomBackground');
    expect(mediaHubSrc).toContain('hub-custom-bg-layer');
    expect(mediaHubSrc).toContain('broadcastMediaPlayerPrefsUpdated');

    // 6. Security, performance, and visual polish invariants (v1.12.12)
    expect(mediaHubSrc).toContain('sanitizeMediaPlayerPreferences');
    expect(mediaHubSrc).toContain('visibilitychange');
    expect(mediaHubSrc).toContain('{#if !isAudioMode && enhance.enabled}');
    expect(mediaHubSrc).toContain('content-visibility: auto;');
    expect(mediaHubSrc).toContain('animation-play-state: paused;');
    expect(mediaHubSrc).toContain('@media (prefers-reduced-motion: reduce)');
    expect(mediaHubSrc).not.toContain('box-shadow: inset 3px 0 0 var(--brand-primary)');
    expect(mediaHubSrc).toContain('decoding="async"');

    const mediaPlayerRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/media_player.rs'),
      'utf8'
    );
    const streamServerRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/media_stream_server.rs'),
      'utf8'
    );
    const extOpenerCap = readFileSync(
      resolve(__dirname, '../../../../src-tauri/capabilities/external-opener.json'),
      'utf8'
    );
    expect(mediaPlayerRs).toContain('detect_bg_image_format');
    expect(mediaPlayerRs).toContain('optimize_custom_bg_image');
    expect(mediaPlayerRs).toContain('urls_share_origin(&config.endpoint, &saved.endpoint)');
    expect(streamServerRs).toContain('deterministic_art_id');
    expect(streamServerRs).toContain('CSP_SANDBOX_HDR');
    expect(streamServerRs).toContain('write_all_timeout');
    expect(extOpenerCap).toContain('"opener:default"');
    expect(extOpenerCap).not.toContain('"media-player"');

    // 7. v1.12.13 studio ergonomics, drag-drop, LRC export, presets, adaptive layout & host allowlist
    expect(mediaHubSrc).toContain('onDragDropEvent');
    expect(mediaHubSrc).toContain('classifyDroppedMediaPath');
    expect(mediaHubSrc).toContain('CUSTOM_BG_ATMOSPHERE_PRESETS');
    expect(mediaHubSrc).toContain('hub-custom-bg-vignette');
    expect(mediaHubSrc).toContain('undoSubtitleEdits');
    expect(mediaHubSrc).toContain('handleCopyBilingualSubtitles');
    expect(mediaHubSrc).toContain('cueSearchQuery');
    expect(mediaHubSrc).toContain("handleExportSubtitles('lrc')");
    expect(mediaHubSrc).toContain('focusedEditCueId');
    expect(mediaHubSrc).toContain('container-type: size;');
    expect(mediaHubSrc).toContain('fs-chrome-hidden');
    expect(mediaHubSrc).toContain(":global([data-theme='light']) .stage-area[data-bg-skin='follow_app']");
    expect(dashboardSrc).toMatch(/onDragDropEvent[\s\S]*?if \(activeTab === 'media'\)/);

    const mediaRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/media.rs'),
      'utf8'
    );
    expect(mediaPlayerRs).toContain('export_bilingual_lrc');
    expect(mediaPlayerRs).toContain('pub async fn delete_vocab_card');
    expect(mediaPlayerRs).toContain('pub async fn toggle_vocab_mastered');
    expect(mediaPlayerRs).toContain('pub async fn delete_media_source');
    expect(mediaRs).toContain('"ffmpeg.martin-riedl.de"');
    expect(mediaRs).toContain('"gyan.dev"');

    // 8. v1.12.14 whole-client security, deadlock, memory, rendering, i18n & a11y guards
    expect(extOpenerCap).toContain('"overlay"');
    expect(extOpenerCap).toContain('"pin-*"');

    const splitCompareSrc = readFileSync(
      resolve(__dirname, '../../views/SplitCompareView.svelte'),
      'utf8'
    );
    const videoStudioTs = readFileSync(resolve(__dirname, '../videoStudio.ts'), 'utf8');
    const photoEditorTs = readFileSync(resolve(__dirname, '../photoEditor.ts'), 'utf8');
    const photoViewSrc = readFileSync(
      resolve(__dirname, '../../views/PhotoEditorView.svelte'),
      'utf8'
    );
    const annotationTs = readFileSync(resolve(__dirname, '../annotationEngine.ts'), 'utf8');
    const domBridgeSrc = readFileSync(resolve(__dirname, '../i18n/domBridge.ts'), 'utf8');
    const recorderBarSrc = readFileSync(
      resolve(__dirname, '../../views/RecorderBarView.svelte'),
      'utf8'
    );
    const ocrViewSrc = readFileSync(resolve(__dirname, '../../views/OcrResultView.svelte'), 'utf8');
    const stateRsFull = readFileSync(resolve(__dirname, '../../../../src-tauri/src/state.rs'), 'utf8');
    const mediaProbeRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-media/src/media_probe.rs'),
      'utf8'
    );
    const ppocrRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-platform/src/ppocr_engine.rs'),
      'utf8'
    );
    const sopRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/sop.rs'),
      'utf8'
    );

    // Frontend critical bug fixes & polish
    expect(splitCompareSrc).toContain('function applySessionUpdate');
    expect(splitCompareSrc).toContain('thumbUrl(h.frameId)');
    expect(videoStudioTs).toContain('referenceFrameHeight = canvasH');
    expect(photoEditorTs).toContain('cachedGradedBaseCanvas');
    expect(photoEditorTs).toContain('isolatedExport?: boolean');
    expect(photoViewSrc).toContain("id: 'center_tile'");
    expect(photoViewSrc).not.toContain("'center_tiled'");
    expect(annotationTs).toContain("pos === 'center_tiled'");
    expect(annotationTs).toContain('pixelPatchCache?: Map<string, ImageData>');
    expect(dashboardSrc).toContain('class="ps-update-toast card"');
    expect(dashboardSrc).not.toContain('class="ps-update-toast hud-glass"');
    expect(dashboardSrc).toMatch(/onStartRecording=[\s\S]*?throw err;/);
    expect(domBridgeSrc).toContain('syncObserverAttachment');
    expect(domBridgeSrc).toContain('readonly anchor: string');
    expect(domBridgeSrc).toContain('.ocr-snippet');
    expect(recorderBarSrc).toContain('class:active-pill={teleprompterVisible}');
    expect(recorderBarSrc).toContain('function showErrorTip');
    expect(settingsTabSrc).not.toMatch(/PaddleOCR|PP-OCRv5|VideoToolbox|Media Foundation|零 FFmpeg/);
    expect(ocrViewSrc).not.toMatch(/PaddleOCR|神经网络引擎/);

    // Backend deadlock, sandbox, memory & reliability guards
    expect(winPlatformRs).not.toMatch(/if dock_rect\.width == 0 \|\| dock_rect\.height == 0 \{\s*let _ = release_split_dock_work_area\(\);/);
    expect(stateRsFull).toContain('managed_storage_roots_cache');
    expect(stateRsFull).toContain('cleanup_evicted_clipboard_entries');
    expect(mediaRs).toContain('"mp3" => &["mp3"]');
    expect(mediaProbeRs).toContain('fn run_bounded_command_output');
    expect(ppocrRs).toContain('OnceLock<Mutex<Option<&\'static Environment>>>');
    expect(sopRs).toContain('next_seq_arc.store(g.step_count');
  });
});
