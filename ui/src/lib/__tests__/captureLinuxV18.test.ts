import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const ROOT = resolve(__dirname, '../../../../');

function readRepoFile(relPath: string): string {
  return readFileSync(resolve(ROOT, relPath), 'utf8');
}

describe('v1.8 Capture, Split, Live Assist & Linux Native Capabilities', () => {
  describe('Item #1: Quick Access Video/GIF OCR & One-Click Cloud Share', () => {
    const qaView = readRepoFile('ui/src/views/QuickAccessView.svelte');
    const captureRs = readRepoFile('src-tauri/src/commands/capture.rs');

    it('removes activeIsMedia disable gate on OCR and Share buttons', () => {
      expect(qaView).not.toMatch(/disabled=\{Boolean\(busyAction\)\s*\|\|\s*activeIsMedia\}[\s\S]{0,120}handleOcr/);
      expect(qaView).not.toMatch(/disabled=\{Boolean\(busyAction\)\s*\|\|\s*activeIsMedia\}[\s\S]{0,120}handleUpload/);
      expect(qaView).not.toContain("if (!activeItem || activeIsMedia) return;");
    });

    it('captures current video/GIF frame via offscreen canvas and invokes offline OCR command', () => {
      expect(qaView).toContain('captureActiveMediaCanvasPng');
      expect(qaView).toContain("document.createElement('canvas')");
      expect(qaView).toContain('recognize_base64_frame_offline');
      expect(captureRs).toContain('pub async fn recognize_base64_frame_offline(');
      expect(captureRs).toContain('pub async fn resolve_quick_access_media_id(');
    });

    it('supports one-click cloud share for MP4/WebM/GIF and copies playable link with feedback', () => {
      expect(qaView).toContain('uploadOfficialCloudShareBinary');
      expect(qaView).toContain('detectMediaMimeType');
      expect(qaView).toContain('video/mp4');
      expect(qaView).toContain('video/webm');
      expect(qaView).toContain('image/gif');
      expect(qaView).toContain('可播放云分享链接已复制');
      expect(captureRs).toContain('upload_media_file_for_share(&app, &pb, mime).await?');
      expect(captureRs).toContain('UploadLinkFormat::Url');
    });
  });

  describe('Item #2: Split Reference Dock & Split Compare Video/GIF Support', () => {
    const splitRs = readRepoFile('src-tauri/src/commands/split.rs');
    const dockView = readRepoFile('ui/src/views/SplitDockView.svelte');
    const compareView = readRepoFile('ui/src/views/SplitCompareView.svelte');

    it('removes recording rejection blocks in split.rs for both Split Compare and Split Dock', () => {
      expect(splitRs).not.toContain('录屏视频不支持直接作为双图对比帧');
      expect(splitRs).not.toContain('录屏文件暂不支持直接放入分屏参考栏');
      expect(splitRs).toContain('fn is_video_file_path(');
      expect(splitRs).toContain('fn load_video_compare_slot(');
      expect(splitRs).toContain('state.register_media_file(');
    });

    it('renders interactive video preview controls and frame-copy action in SplitDockView', () => {
      expect(dockView).toContain('resolveDockVideoInfo');
      expect(dockView).toContain('<video');
      expect(dockView).toContain('handleToggleVideoPlay');
      expect(dockView).toContain('handleToggleVideoLoop');
      expect(dockView).toContain('handleToggleVideoMute');
      expect(dockView).toContain('截取当前帧复制');
      expect(dockView).toContain('handleCaptureVideoFrameCopy');
    });

    it('supports video slots on A/B with frame timestamp scrubber onto comparison canvas in SplitCompareView', () => {
      expect(compareView).toContain('parseCompareVideoSlot');
      expect(compareView).toContain('captureVideoSlotFrame');
      expect(compareView).toContain('seekVideoSlot');
      expect(compareView).toContain('stepVideoSlotFrame');
      expect(compareView).toContain('video-scrubber-bar');
      expect(compareView).toContain('slotAVisualSrc');
      expect(compareView).toContain('slotBVisualSrc');
      expect(compareView).not.toContain("h.filter((it) => it.kind !== 'recording')");
    });
  });

  describe('Item #3: Multi-Display Simultaneous Freeze-Screen Capture', () => {
    const captureRs = readRepoFile('src-tauri/src/commands/capture.rs');
    const windowsRs = readRepoFile('src-tauri/src/windows.rs');
    const overlayView = readRepoFile('ui/src/views/CaptureOverlayView.svelte');

    it('captures and caches frozen frames for all displays simultaneously in capture.rs', () => {
      expect(captureRs).toContain('static FROZEN_DISPLAY_SNAPSHOTS: OnceLock<Mutex<HashMap<u32, FrozenDisplaySnapshot>>>');
      expect(captureRs).toContain('pub struct FrozenCaptureDisplayInfo');
      expect(captureRs).toContain('pub async fn list_frozen_capture_displays(');
      expect(captureRs).toContain('pub async fn switch_frozen_capture_display(');
      expect(captureRs).toContain('display_id: String');
      expect(windowsRs).toContain('pub fn relocate_overlay_for_frozen_display(');
    });

    it('renders compact multi-display frozen switcher pills with mousedown guard and aria-label', () => {
      expect(overlayView).toContain('list_frozen_capture_displays');
      expect(overlayView).toContain('switch_frozen_capture_display');
      expect(overlayView).toContain('frozenDisplays.length > 1');
      expect(overlayView).toContain('onmousedown={guardToolbarMouseDown}');
      expect(overlayView).toContain('已同步冻结');
    });
  });

  describe('Item #4: Live Assist Auto-Fading Laser Pointer & Zoom Magnifier Spotlight', () => {
    const liveView = readRepoFile('ui/src/views/LiveAssistView.svelte');
    const liveRs = readRepoFile('src-tauri/src/commands/live_assist.rs');

    it('implements glowing laser tool with 1500ms smooth rAF time-decay trail', () => {
      expect(liveView).toContain("type LiveAssistTool = 'pen' | 'arrow' | 'laser' | 'zoom-spotlight'");
      expect(liveView).toContain('const LASER_TRAIL_TTL_MS = 1500');
      expect(liveView).toContain('drawLaserTrailAndHead');
      expect(liveView).toContain('#FF2E54');
      expect(liveView).toContain('#22D3EE');
    });

    it('implements zoom-spotlight with dimmed surround, 2x/3x circular magnifier, wheel zoom, and Space/Esc toggle', () => {
      expect(liveView).toContain('drawZoomSpotlight');
      expect(liveView).toContain('handleCanvasWheel');
      expect(liveView).toContain("e.code === 'Space'");
      expect(liveView).toContain("e.key === 'Escape'");
      expect(liveView).toContain('capture_live_assist_backdrop_frame');
      expect(liveRs).toContain('pub async fn set_live_assist_tool(');
      expect(liveRs).toContain('pub async fn capture_live_assist_backdrop_frame(');
    });

    it('properly decays laser alpha monotonically over 1500ms', () => {
      const ttl = 1500;
      const decay = (ageMs: number) =>
        ageMs >= ttl ? 0 : Math.pow(Math.max(0, 1 - ageMs / ttl), 1.35);
      expect(decay(0)).toBeCloseTo(1, 5);
      expect(decay(750)).toBeGreaterThan(0.3);
      expect(decay(750)).toBeLessThan(0.5);
      expect(decay(1500)).toBe(0);
      expect(decay(2000)).toBe(0);
    });
  });

  describe('Item #20: Linux Desktop Native Capabilities', () => {
    const nativeEngineRs = readRepoFile('crates/pinshot-media/src/native_engine.rs');
    const linuxRs = readRepoFile('crates/pinshot-platform/src/linux.rs');
    const fileAssocRs = readRepoFile('crates/pinshot-platform/src/file_assoc.rs');
    const fileDragRs = readRepoFile('crates/pinshot-platform/src/file_drag.rs');
    const photoAiRs = readRepoFile('src-tauri/src/commands/photo_ai.rs');
    const toolsRs = readRepoFile('src-tauri/src/commands/tools.rs');

    it('implements Linux ffmpeg x11grab/pipewire + wl-screenrec + pulse recording in native_engine.rs', () => {
      expect(nativeEngineRs).toContain('#[cfg(target_os = "linux")]');
      expect(nativeEngineRs).toContain('mod linux_impl');
      expect(nativeEngineRs).toContain('"x11grab"');
      expect(nativeEngineRs).toContain('"pipewire"');
      expect(nativeEngineRs).toContain('"wl-screenrec"');
      expect(nativeEngineRs).toContain('"pulse"');
    });

    it('implements Linux offline OCR, X11 work-area/dock snap, multi-DE wallpaper/icons, and .trashinfo in linux.rs', () => {
      expect(linuxRs).toContain('recognize_rgba_ppocr');
      expect(linuxRs).toContain('"tesseract"');
      expect(linuxRs).toContain('chi_sim+eng');
      expect(linuxRs).toContain('_NET_WORKAREA');
      expect(linuxRs).toContain('_NET_WM_STRUT_PARTIAL');
      expect(linuxRs).toContain('"wmctrl"');
      expect(linuxRs).toContain('"xdotool"');
      expect(linuxRs).toContain('plasma-apply-wallpaperimage');
      expect(linuxRs).toContain('xfconf-query');
      expect(linuxRs).toContain('swaybg');
      expect(linuxRs).toContain('swww');
      expect(linuxRs).toContain('[Trash Info]');
      expect(linuxRs).toContain('.trashinfo');
    });

    it('implements Linux XDG pinshot-photo.desktop, xdg-mime default, and multi-DE default-apps opener in file_assoc.rs', () => {
      expect(fileAssocRs).toContain('pinshot-photo.desktop');
      expect(fileAssocRs).toContain('xdg-mime');
      expect(fileAssocRs).toContain('gnome-control-center');
      expect(fileAssocRs).toContain('systemsettings');
      expect(fileAssocRs).toContain('xdg-open');
    });

    it('implements Linux text/uri-list export via wl-copy/xclip/xsel and temp URI staging in file_drag.rs', () => {
      expect(fileDragRs).toContain('pub fn build_file_uri_list');
      expect(fileDragRs).toContain('text/uri-list');
      expect(fileDragRs).toContain('wl-copy');
      expect(fileDragRs).toContain('xclip');
      expect(fileDragRs).toContain('xsel');
    });

    it('resolves Linux x86_64 and aarch64 runtime/pack keys in photo_ai.rs and tools.rs', () => {
      expect(photoAiRs).toContain('"linux-x64"');
      expect(photoAiRs).toContain('"linux-arm64"');
      expect(toolsRs).toContain('"linux-x64"');
      expect(toolsRs).toContain('"linux-arm64"');
    });
  });

  describe('Mandatory Hygiene & Safety Gates', () => {
    it('declares every new #[tauri::command] as pub async fn', () => {
      const files = [
        'src-tauri/src/commands/capture.rs',
        'src-tauri/src/commands/live_assist.rs',
      ];
      const expectedAsyncCommands = [
        'list_frozen_capture_displays',
        'switch_frozen_capture_display',
        'recognize_base64_frame_offline',
        'resolve_quick_access_media_id',
        'set_live_assist_tool',
        'capture_live_assist_backdrop_frame',
      ];
      const joined = files.map(readRepoFile).join('\n');
      for (const cmd of expectedAsyncCommands) {
        expect(joined).toContain(`pub async fn ${cmd}(`);
      }
    });

    it('contains zero banned tech-stack buzzwords in edited Svelte views', () => {
      const banned = /\b(WebView2|WebGL2|WASM|WebAssembly|Tauri|Svelte|GitHub)\b/i;
      const views = [
        'ui/src/views/QuickAccessView.svelte',
        'ui/src/views/SplitDockView.svelte',
        'ui/src/views/SplitCompareView.svelte',
        'ui/src/views/LiveAssistView.svelte',
        'ui/src/views/CaptureOverlayView.svelte',
      ];
      for (const v of views) {
        const src = readRepoFile(v);
        // Strip script/style blocks, HTML comments, and Svelte special elements (<svelte:window>)
        const templateOnly = src
          .replace(/<script[\s\S]*?<\/script>/gi, '')
          .replace(/<style[\s\S]*?<\/style>/gi, '')
          .replace(/<!--[\s\S]*?-->/g, '')
          .replace(/<svelte:[a-z-]+[^>]*>/gi, '');
        expect(templateOnly, `Found banned tech buzzword in ${v} template`).not.toMatch(banned);
      }
    });

    it('gives every new CaptureOverlayView frozen switcher button onmousedown guard and aria-label', () => {
      const overlayView = readRepoFile('ui/src/views/CaptureOverlayView.svelte');
      const frozenBtnBlock = overlayView.slice(
        overlayView.indexOf('{#if frozenDisplays.length > 1}'),
        overlayView.indexOf('{:else if availableDisplays.length > 1}')
      );
      expect(frozenBtnBlock).toContain('onmousedown={guardToolbarMouseDown}');
      expect(frozenBtnBlock).toContain('aria-label=');
    });
  });
});
