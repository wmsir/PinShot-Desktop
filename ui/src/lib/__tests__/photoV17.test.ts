import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  ANIM_SPEED_PRESETS,
  ARCHIVE_PASSWORD_INVALID_PREFIX,
  ARCHIVE_PASSWORD_REQUIRED_PREFIX,
  collectPsdDescendantIndices,
  computeScaledFrameDelayMs,
  formatAnimTimelineMs,
  isArchivePasswordInvalidError,
  isArchivePasswordRequiredError,
  isPsdNodeHiddenByCollapsedAncestor,
  psdColorModeLabel,
  stripArchivePasswordErrorPrefix,
  type PsdLayerNodeV17,
} from '../apiPhotoV17';

const ROOT_UI_SRC = resolve(__dirname, '../..');
const ROOT_REPO = resolve(__dirname, '../../../..');

function makeNode(
  index: number,
  name: string,
  kind: PsdLayerNodeV17['kind'],
  parentIndex: number | null,
  depth: number
): PsdLayerNodeV17 {
  return {
    index,
    name,
    kind,
    parentIndex,
    depth,
    childrenCount: 0,
    expandedDefault: true,
    width: 100,
    height: 100,
    opacity: 255,
    effectiveOpacity: 255,
    visible: true,
    effectiveVisible: true,
    blendMode: 'norm',
    blendModeLabel: '正常',
    hasMask: false,
    maskEnabled: false,
    textContent: null,
  };
}

describe('PinShot v1.17.0 deep photo / CAD / encrypted archive / PSD / RAW / animation contracts', () => {
  it('enforces 1:1 IPC command parity between apiPhotoV17.ts and commands/photo_pro.rs without Array.from(', () => {
    const apiSrc = readFileSync(resolve(ROOT_UI_SRC, 'lib/apiPhotoV17.ts'), 'utf8');
    const cmdRs = readFileSync(resolve(ROOT_REPO, 'src-tauri/src/commands/photo_pro.rs'), 'utf8');

    expect(apiSrc).not.toContain('Array.from(');

    const invoked = [...apiSrc.matchAll(/invoke(?:<[^>]+>)?\(\s*'([a-z0-9_]+)'/g)].map(
      (m) => m[1]
    );
    expect(invoked.length).toBeGreaterThanOrEqual(9);

    const expectedCommands = [
      'photo_parse_cad_scene_v17',
      'photo_probe_archive_encryption',
      'photo_inspect_archive_with_password',
      'photo_decode_archive_entry_with_password',
      'photo_render_psd_layers_v17',
      'photo_inspect_camera_raw_v17',
      'photo_decode_animation_timeline',
      'photo_extract_animation_frames_v17',
      'photo_compose_animated_apng_webp',
    ];
    for (const cmd of expectedCommands) {
      expect(invoked).toContain(cmd);
      const fnRe = new RegExp(`#\\[tauri::command\\]\\s*pub\\s+async\\s+fn\\s+${cmd}\\b`);
      expect(fnRe.test(cmdRs), `Missing #[tauri::command] ${cmd} in commands/photo_pro.rs`).toBe(
        true
      );
    }
  });

  it('implements all 5 backend engine deliverables in photo_v17_pro.rs and wires them into photo_archive_pro.rs', () => {
    const engineRs = readFileSync(
      resolve(ROOT_REPO, 'crates/pinshot-platform/src/photo_v17_pro.rs'),
      'utf8'
    );
    const archiveRs = readFileSync(
      resolve(ROOT_REPO, 'crates/pinshot-platform/src/photo_archive_pro.rs'),
      'utf8'
    );

    // Item 1: R2004/AC1018-AC1032 DWG decompression + expanded CAD entities
    expect(engineRs).toContain('pub fn decrypt_dwg_r2004_header');
    expect(engineRs).toContain('pub fn decompress_dwg_r2004_lz');
    expect(engineRs).toContain('pub fn extract_dwg_r2004_sections');
    expect(engineRs).toContain('AcDb:AcDbObjects');
    expect(engineRs).toContain('pub fn sample_cad_ellipse_points');
    expect(engineRs).toContain('pub fn sample_cad_spline_points');
    expect(engineRs).toContain('expand_cad_insert_recursive');
    expect(engineRs).toContain('parse_dxf_hatch_fields');

    // Item 2: Encrypted archive probe & ZipCrypto / WinZip AE-1/AE-2 in-memory unlock
    expect(engineRs).toContain('ARCHIVE_PASSWORD_REQUIRED:');
    expect(engineRs).toContain('0x9901');
    expect(engineRs).toContain('[0x06, 0xF1, 0x07, 0x01]');
    expect(engineRs).toContain('pbkdf2_hmac_sha1');
    expect(engineRs).toContain('winzip_aes_ctr_xor');
    expect(engineRs).toContain('ZipCryptoState');
    expect(archiveRs).toContain('crate::photo_v17_pro::probe_archive_encryption_file');

    // Item 3: Full 28 PSD blend modes, CMYK->sRGB, nested group tree, layer masks & TySh text
    for (const mode of [
      'b"pass"',
      'b"norm"',
      'b"diss"',
      'b"dark"',
      'b"mul "',
      'b"idiv"',
      'b"lbrn"',
      'b"dkCl"',
      'b"lite"',
      'b"scrn"',
      'b"div "',
      'b"lddg"',
      'b"lgCl"',
      'b"over"',
      'b"sLit"',
      'b"hLit"',
      'b"vLit"',
      'b"lLit"',
      'b"pLit"',
      'b"hMix"',
      'b"diff"',
      'b"excl"',
      'b"fsub"',
      'b"fdiv"',
      'b"hue "',
      'b"sat "',
      'b"colr"',
      'b"lum "',
    ]) {
      expect(engineRs, `Missing PSD blend mode ${mode}`).toContain(mode);
    }
    expect(engineRs).toContain('pub fn psd_cmyk_u8_to_srgb');
    expect(engineRs).toContain('pub fn extract_psd_tysh_text');
    expect(archiveRs).toContain('crate::photo_v17_pro::render_psd_layers_v17_bytes');

    // Item 4: Canon CR3, Fujifilm 6x6 X-Trans, OpenEXR ZIPS/ZIP/PIZ/Tiled & AVIF/HEIC/JXL fallback
    expect(engineRs).toContain('pub fn decode_canon_cr3_bytes');
    expect(engineRs).toContain('pub fn demosaic_xtrans_6x6');
    expect(engineRs).toContain('piz_wav2d_decode');
    expect(engineRs).toContain('piz_huf_uncompress');
    expect(engineRs).toContain('pub fn decode_openexr_v17_linear_planes');
    expect(engineRs).toContain('pub fn inspect_isobmff_heic_avif');
    expect(engineRs).toContain('pub fn inspect_jxl_container_header');
    expect(archiveRs).toContain('crate::photo_v17_pro::decode_openexr_v17_linear_planes');
    expect(archiveRs).toContain('crate::photo_v17_pro::decode_heic_avif_jxl_container_fallback');

    // Item 5: GIF / APNG / Animated WebP frame decoder + 24-bit transparent encoders
    expect(engineRs).toContain('pub fn decode_apng_frames_v17');
    expect(engineRs).toContain('pub fn decode_animated_webp_frames_v17');
    expect(engineRs).toContain('pub fn encode_apng_rgba_frames');
    expect(engineRs).toContain('pub fn encode_animated_webp_rgba_frames');
    expect(engineRs).toContain('pub fn compose_multi_photo_animation_v17');
  });

  it('wires UI controls cleanly across PhotoAnimTimelineBar, PhotoArchiveAndGifModal, PhotoPsdLayersDrawer, PhotoCadViewerOverlay and PhotoEditorView', () => {
    const animBar = readFileSync(
      resolve(ROOT_UI_SRC, 'components/PhotoAnimTimelineBar.svelte'),
      'utf8'
    );
    const arcModal = readFileSync(
      resolve(ROOT_UI_SRC, 'components/PhotoArchiveAndGifModal.svelte'),
      'utf8'
    );
    const psdDrawer = readFileSync(
      resolve(ROOT_UI_SRC, 'components/PhotoPsdLayersDrawer.svelte'),
      'utf8'
    );
    const cadViewer = readFileSync(
      resolve(ROOT_UI_SRC, 'components/PhotoCadViewerOverlay.svelte'),
      'utf8'
    );
    const editorView = readFileSync(resolve(ROOT_UI_SRC, 'views/PhotoEditorView.svelte'), 'utf8');

    expect(animBar).toContain('photoDecodeAnimationTimeline');
    expect(animBar).toContain('photoExtractAnimationFramesV17');
    expect(animBar).toContain('ANIM_SPEED_PRESETS');
    expect(editorView).toContain('<PhotoAnimTimelineBar');

    expect(arcModal).toContain('photoInspectArchiveWithPassword');
    expect(arcModal).toContain('photoDecodeArchiveEntryWithPassword');
    expect(arcModal).toContain('photoComposeAnimatedApngWebp');
    expect(arcModal).toContain('加密压缩包内存解锁');
    expect(arcModal).toContain('透明 APNG');
    expect(arcModal).toContain('动态 WebP');

    expect(psdDrawer).toContain('photoRenderPsdLayersV17');
    expect(psdDrawer).toContain('toggleGroupCollapse');
    expect(psdDrawer).toContain('blendModeLabel');
    expect(psdDrawer).toContain('handleCopyLayerText');

    expect(cadViewer).toContain('photoParseCadSceneV17');
    expect(cadViewer).toContain('visibleSceneItems.hatches');

    // Zero forbidden copy or blob download hacks
    const forbidden = new RegExp(
      `\\b(?:${[
        'Clean' + 'Shot',
        'Sni' + 'paste',
        'Pix' + 'Pin',
        'Fast' + 'Stone',
        'Sha' + 'reX',
        'Flame' + 'shot',
        'Cam' + 'Scanner',
        'WebGL2',
        'WebAssembly',
        'WASM',
        'WebCrypto',
        'Chromium',
        'OOXML',
      ].join('|')})\\b|github\\.com\\/wmsir`,
      'i'
    );
    for (const [label, src] of [
      ['PhotoAnimTimelineBar.svelte', animBar],
      ['PhotoArchiveAndGifModal.svelte', arcModal],
      ['PhotoPsdLayersDrawer.svelte', psdDrawer],
      ['PhotoCadViewerOverlay.svelte', cadViewer],
    ] as const) {
      expect(src, `Forbidden token in ${label}`).not.toMatch(forbidden);
      expect(src, `Blob download hack in ${label}`).not.toMatch(/\.download\s*=|<a[^>]+download\b/i);
    }
  });

  it('classifies encrypted archive password errors and strips structured prefixes cleanly', () => {
    const reqErr = new Error(`${ARCHIVE_PASSWORD_REQUIRED_PREFIX}该 ZIP 压缩包已加密`);
    const invErr = new Error(`${ARCHIVE_PASSWORD_INVALID_PREFIX}解压密码不正确`);
    const otherErr = new Error('网络读取失败');

    expect(isArchivePasswordRequiredError(reqErr)).toBe(true);
    expect(isArchivePasswordInvalidError(reqErr)).toBe(false);
    expect(stripArchivePasswordErrorPrefix(reqErr)).toBe('该 ZIP 压缩包已加密');

    expect(isArchivePasswordInvalidError(invErr)).toBe(true);
    expect(isArchivePasswordRequiredError(invErr)).toBe(false);
    expect(stripArchivePasswordErrorPrefix(invErr)).toBe('解压密码不正确');

    expect(isArchivePasswordRequiredError(otherErr)).toBe(false);
    expect(isArchivePasswordInvalidError(otherErr)).toBe(false);
  });

  it('traverses nested PSD group trees and formats color mode badges accurately', () => {
    const grpRoot = makeNode(10, 'Header Group', 'group', null, 0);
    const subGrp = makeNode(8, 'Badge SubGroup', 'group', 10, 1);
    const titleTxt = makeNode(7, 'Title', 'text', 8, 2);
    const bgLayer = makeNode(1, 'Background', 'pixel', null, 0);
    const all = [bgLayer, titleTxt, subGrp, grpRoot];
    const map = new Map(all.map((n) => [n.index, n]));

    expect(collectPsdDescendantIndices(all, 10).sort((a, b) => a - b)).toEqual([7, 8]);
    expect(collectPsdDescendantIndices(all, 8)).toEqual([7]);

    const collapsed = new Set<number>([10]);
    expect(isPsdNodeHiddenByCollapsedAncestor(grpRoot, map, collapsed)).toBe(false);
    expect(isPsdNodeHiddenByCollapsedAncestor(subGrp, map, collapsed)).toBe(true);
    expect(isPsdNodeHiddenByCollapsedAncestor(titleTxt, map, collapsed)).toBe(true);
    expect(isPsdNodeHiddenByCollapsedAncestor(bgLayer, map, collapsed)).toBe(false);

    expect(psdColorModeLabel(4, 16)).toBe('CMYK 16-bit');
    expect(psdColorModeLabel(3, 8)).toBe('RGB 8-bit');
    expect(psdColorModeLabel(1, 8)).toBe('灰度 8-bit');
  });

  it('computes scaled animation frame delays across 0.25x-3x speeds and formats timeline durations', () => {
    expect([...ANIM_SPEED_PRESETS]).toEqual([0.25, 0.5, 1, 1.5, 2, 3]);
    expect(computeScaledFrameDelayMs(100, 1)).toBe(100);
    expect(computeScaledFrameDelayMs(100, 0.25)).toBe(400);
    expect(computeScaledFrameDelayMs(100, 2)).toBe(50);
    expect(computeScaledFrameDelayMs(30, 3)).toBe(16); // clamped to 16ms floor
    expect(formatAnimTimelineMs(450)).toBe('450 ms');
    expect(formatAnimTimelineMs(2350)).toBe('2.35 s');
  });
});
