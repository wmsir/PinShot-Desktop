import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const REPO_ROOT = path.resolve(__dirname, '../../../..');

function readRepoFile(relPath: string): string {
  return fs.readFileSync(path.join(REPO_ROOT, relPath), 'utf8');
}

describe('Desktop Sidebar, Window Lifecycle & Capture Overlay Button Responsiveness Spec', () => {
  it('sidebar core buttons in DashboardView are statically wired with zero fragile lazy-modal gates', () => {
    const dashboard = readRepoFile('ui/src/views/DashboardView.svelte');

    // Lightweight interactive modals MUST be statically imported so clicks open in 0ms
    for (const modalName of [
      'FeedbackModal',
      'ShortcutSheetModal',
      'AccountLoginModal',
      'PrivacyConsentModal',
      'LegalDocModal',
      'OnboardingModal',
    ]) {
      expect(
        dashboard,
        `${modalName} must be statically imported in DashboardView.svelte`
      ).toMatch(new RegExp(`import\\s+${modalName}\\s+from\\s+'\\.\\.\\/components\\/${modalName}\\.svelte'`));
    }

    // Must never gate FeedbackModal or ShortcutSheetModal behind an unguarded Loaded* variable
    expect(dashboard).not.toContain('showFeedbackModal && LoadedFeedbackModal');
    expect(dashboard).not.toContain('showShortcutSheet && LoadedShortcutSheetModal');

    // Every sidebar action visible in the left rail must have an explicit, guarded click handler
    expect(dashboard).toContain('onclick={handleOpenPhotoViewerWindow}');
    expect(dashboard).not.toContain('onclick={() => void openPhotoViewerEmpty()}');
    expect(dashboard).toContain('onclick={handleSidebarAccountClick}');
    expect(dashboard).toContain('onclick={() => (showStagingShelf = !showStagingShelf)}');
    expect(dashboard).toContain('onclick={() => (showShortcutSheet = true)}');
    expect(dashboard).toContain('onclick={() => (showFeedbackModal = true)}');
    expect(dashboard).toContain('onclick={handleExitApplication}');
    expect(dashboard).toContain('showQuickLoginModal = true');
  });

  it('FeedbackModal renders the full feedback form immediately for both guests and logged-in users', () => {
    const feedback = readRepoFile('ui/src/components/FeedbackModal.svelte');
    expect(feedback).toContain('{#if !accountProfile.loggedIn || activeView === \'submit\'}');
    expect(feedback).toContain('免登录提交意见反馈');
    expect(feedback).toContain('onsubmit={handleSubmit}');
    expect(feedback).toContain('guestSubmitSuccess');

    const licenseRs = readRepoFile('src-tauri/src/commands/license.rs');
    expect(licenseRs).toContain('GUEST_INQUIRY_SUBMIT_URL');
    expect(licenseRs).toContain('if let Ok(session) = ensure_fresh_access_token(&app).await');
  });

  it('all window-creating, window-closing, and app-exit Rust commands are async (zero WebView2 IPC deadlock)', () => {
    const requiredAsyncByFile: Array<[string, string[]]> = [
      [
        'src-tauri/src/commands/photo.rs',
        ['open_photo_viewer_empty', 'open_main_dashboard_from_viewer', 'close_photo_editor'],
      ],
      ['src-tauri/src/commands/settings.rs', ['exit_application', 'withdraw_privacy_consent']],
      [
        'src-tauri/src/commands/capture.rs',
        ['cancel_capture', 'dismiss_quick_access_item', 'close_quick_access_overlay'],
      ],
      [
        'src-tauri/src/commands/clipboard.rs',
        [
          'set_clipboard_queue_mode',
          'close_clipboard_popup',
          'close_teleprompter_window',
          'toggle_clipboard_entry_pinned',
          'update_clipboard_entry_note',
          'delete_clipboard_entry',
          'clear_clipboard_entries',
        ],
      ],
      [
        'src-tauri/src/commands/live_assist.rs',
        ['set_live_assist_masked_windows', 'set_live_assist_draw_mode'],
      ],
      [
        'src-tauri/src/commands/media.rs',
        ['hide_recorder_bar', 'show_recorder_bar', 'add_recording_marker', 'close_camera_bubble'],
      ],
    ];

    for (const [relPath, fns] of requiredAsyncByFile) {
      const src = readRepoFile(relPath);
      for (const fnName of fns) {
        expect(src, `${relPath}::${fnName} MUST be pub async fn`).toMatch(
          new RegExp(`pub\\s+async\\s+fn\\s+${fnName}\\b`)
        );
        expect(src, `${relPath}::${fnName} must NOT be synchronous pub fn`).not.toMatch(
          new RegExp(`pub\\s+fn\\s+${fnName}\\b`)
        );
      }
    }
  });

  it('request_graceful_app_exit hides all windows immediately and arms hard exit watchdog BEFORE cleanup locks', () => {
    const settingsRs = readRepoFile('src-tauri/src/commands/settings.rs');
    const startIdx = settingsRs.indexOf('pub(crate) fn request_graceful_app_exit');
    expect(startIdx).toBeGreaterThan(-1);
    const body = settingsRs
      .slice(startIdx, startIdx + 1200)
      .replace(/\/\/[^\n]*/g, '');
    const hidePos = body.indexOf('hide_all_windows_for_exit');
    const watchdogPos = body.indexOf('std::process::exit(0)');
    const cleanupPos = body.indexOf('prepare_for_process_exit(&app_exit)');

    expect(hidePos).toBeGreaterThan(-1);
    expect(watchdogPos).toBeGreaterThan(-1);
    expect(cleanupPos).toBeGreaterThan(-1);
    expect(hidePos).toBeLessThan(cleanupPos);
    expect(watchdogPos).toBeLessThan(cleanupPos);
  });

  it('CaptureOverlayView avoids 4K full-frame getImageData freezes and guarantees instant cancel + busy watchdog', () => {
    const overlay = readRepoFile('ui/src/views/CaptureOverlayView.svelte');

    // Never read back entire 4K screen buffer on main JS thread in img.onload or sampleColorAt
    expect(overlay).not.toMatch(/getImageData\s*\(\s*0\s*,\s*0\s*,\s*img\.naturalWidth/);
    expect(overlay).not.toMatch(/getImageData\s*\(\s*0\s*,\s*0\s*,\s*baseCanvas\.width/);
    expect(overlay).not.toMatch(/baseCanvas\.getContext\s*\(\s*['"]2d['"]\s*,\s*\{\s*willReadFrequently\s*:\s*true/);

    // Must use 1x1 pixel sampler, busy watchdog, mousedown guard, and unconditional instant cancel
    expect(overlay).toContain('getImageData(0, 0, 1, 1)');
    expect(overlay).toContain('actionBusyWatchdog');
    expect(overlay).toContain('function guardToolbarMouseDown');
    expect(overlay).toContain('function handleInstantCancelCapture');
    expect(overlay).toContain('onCancel={handleInstantCancelCapture}');

    // Bottom capture dock must not wait for full 4K frameLoaded decode before mounting
    expect(overlay).not.toMatch(/\{#if\s+frameLoaded\s+&&\s+!selecting\s+&&\s+!qrOverlay/);
  });

  it('FloatingToolbar protects every primary tool & action button against mousedown click loss', () => {
    const toolbar = readRepoFile('ui/src/components/FloatingToolbar.svelte');
    expect(toolbar).toContain('function guardBtnMouseDown');
    const guardMatches = toolbar.match(/onmousedown=\{guardBtnMouseDown\}/g) ?? [];
    // Row 1 tools + undo/redo/clear + smart-redact/qr/beautify/ocr/scroll/gif/record/annotator + Row 2 output CTAs
    expect(guardMatches.length).toBeGreaterThanOrEqual(17);
    expect(toolbar).toContain("activeAction === 'copy'");
    expect(toolbar).toContain("activeAction === 'save'");
    expect(toolbar).toContain("activeAction === 'pin'");
  });

  it('Rust execute_capture_action dismisses the capture overlay BEFORE heavy clipboard/save/pin/OCR processing', () => {
    const captureRs = readRepoFile('src-tauri/src/commands/capture.rs');
    const fnStart = captureRs.indexOf('async fn execute_capture_action(');
    expect(fnStart).toBeGreaterThan(-1);
    const fnEnd = captureRs.indexOf('pub async fn complete_capture_region_action(', fnStart);
    const body = captureRs.slice(fnStart, fnEnd);

    const earlyHidePos = body.indexOf('windows::hide_overlay_window(&app)');
    const beautifyPos = body.indexOf('render_beautified_rgba');
    const shadowPos = body.indexOf('render_isolated_window_alpha_shadow');
    const clipboardPos = body.indexOf('copy_rgba_to_clipboard');
    const ocrPos = body.indexOf('recognize_frame_ocr');

    expect(earlyHidePos).toBeGreaterThan(-1);
    expect(earlyHidePos).toBeLessThan(beautifyPos);
    expect(earlyHidePos).toBeLessThan(shadowPos);
    expect(earlyHidePos).toBeLessThan(clipboardPos);
    expect(earlyHidePos).toBeLessThan(ocrPos);
  });

  it('secondary windows have dialog:default and opener:default capabilities configured', () => {
    const workspaceCaps = JSON.parse(
      readRepoFile('src-tauri/capabilities/workspace-windows.json')
    ) as { windows: string[] };
    const openerCaps = JSON.parse(
      readRepoFile('src-tauri/capabilities/external-opener.json')
    ) as { windows: string[] };

    for (const win of ['main', 'overlay', 'photo-editor', 'media-player', 'quick-access', 'annotator']) {
      expect(workspaceCaps.windows).toContain(win);
    }
    for (const win of ['main', 'overlay', 'photo-editor', 'quick-access', 'annotator']) {
      expect(openerCaps.windows).toContain(win);
    }
  });
});
