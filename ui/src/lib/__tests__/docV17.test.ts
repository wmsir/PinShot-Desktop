import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const API_V17_PATH = resolve(__dirname, '../apiDocV17.ts');
const DOC_V17_CMD_PATH = resolve(__dirname, '../../../../src-tauri/src/commands/doc_v17.rs');
const CORE_V17_PATH = resolve(__dirname, '../../../../crates/pinshot-core/src/doc_v17_deep.rs');
const CORE_LIB_PATH = resolve(__dirname, '../../../../crates/pinshot-core/src/lib.rs');
const CORE_ULTIMATE_PATH = resolve(
  __dirname,
  '../../../../crates/pinshot-core/src/doc_ultimate_suite.rs'
);
const PDF_MODAL_PATH = resolve(__dirname, '../../components/PdfVisualEditorModal.svelte');
const PROJECTOR_MODAL_PATH = resolve(
  __dirname,
  '../../components/DocProjectorAndBookModal.svelte'
);
const DOC_STUDIO_PATH = resolve(__dirname, '../../components/DocStudioTab.svelte');

describe('v1.17.0 Deep Document & PDF Suite (Items 11-15)', () => {
  it('maintains strict 1:1 parity between apiDocV17.ts invoke() calls and doc_v17.rs #[tauri::command] handlers', () => {
    const apiSrc = readFileSync(API_V17_PATH, 'utf8');
    const cmdSrc = readFileSync(DOC_V17_CMD_PATH, 'utf8');

    expect(apiSrc).not.toContain('Array.from(');

    const invoked = [...apiSrc.matchAll(/invoke(?:<[^>]+>)?\(\s*'([a-z0-9_]+)'/g)].map(
      (m) => m[1]
    );
    const declared = [
      ...cmdSrc.matchAll(/#\[tauri::command\]\s+pub\s+async\s+fn\s+([a-z0-9_]+)/g),
    ].map((m) => m[1]);

    expect(invoked.length).toBeGreaterThanOrEqual(9);
    expect([...new Set(invoked)].sort()).toEqual([...new Set(declared)].sort());

    for (const required of [
      'doc_pdf_fill_forms_lossless',
      'doc_pdf_generate_signing_cert',
      'doc_pdf_sign_digital',
      'doc_pdf_verify_signatures',
      'doc_extract_tables_pro_v17',
      'doc_recognize_handwritten_v17',
      'doc_export_pdf_clean_office_v17',
      'doc_purify_board_to_pptx',
      'doc_auto_reorder_book_pages',
    ]) {
      expect(invoked).toContain(required);
    }
  });

  it('wires core doc_v17_deep module for all Items 11-15 capabilities and upgrades doc_ultimate_suite', () => {
    const libRs = readFileSync(CORE_LIB_PATH, 'utf8');
    const coreV17 = readFileSync(CORE_V17_PATH, 'utf8');
    const ultimate = readFileSync(CORE_ULTIMATE_PATH, 'utf8');

    expect(libRs).toContain('pub mod doc_v17_deep;');

    // Item 11: Lossless PDF Incremental Update
    expect(coreV17).toContain('pub fn fill_acroform_pdf_lossless_incremental(');
    expect(coreV17).toContain('/NeedAppearances');
    expect(coreV17).toContain('/Subtype /Form');
    expect(ultimate).toContain('crate::doc_v17_deep::fill_acroform_pdf_lossless_incremental');

    // Item 12: X.509 / PKCS#7 Digital Signing & Verification
    expect(coreV17).toContain('pub fn generate_self_issued_signing_identity(');
    expect(coreV17).toContain('pub fn extract_signing_credentials_from_pkcs12(');
    expect(coreV17).toContain('pub fn sign_pdf_digital_pkcs7(');
    expect(coreV17).toContain('pub fn verify_pdf_digital_signatures(');
    expect(coreV17).toContain('/adbe.pkcs7.detached');

    // Item 13: Three-Line Table, Curved Dewarp, Multi-Page Split Merge & Handwritten
    expect(coreV17).toContain('pub fn dewarp_curved_table_boxes(');
    expect(coreV17).toContain('pub fn reconstruct_three_line_or_borderless_table(');
    expect(coreV17).toContain('pub fn merge_multipage_split_tables(');
    expect(coreV17).toContain('pub fn recognize_handwritten_formula_or_table_rgba(');
    expect(coreV17).toContain('pub fn recognize_handwritten_formula_from_strokes(');

    // Item 14: Running Header/Footer Dedup, header1.xml/footer1.xml & Vector Chart Preservation
    expect(coreV17).toContain('pub fn detect_running_headers_footers_and_joins(');
    expect(coreV17).toContain('pub fn render_word_header_xml(');
    expect(coreV17).toContain('pub fn render_word_footer_xml(');
    expect(coreV17).toContain('w:fldSimple w:instr=\\"PAGE\\"');
    expect(coreV17).toContain('wp:anchor');
    expect(ultimate).toContain('word/header1.xml');
    expect(ultimate).toContain('word/footer1.xml');
    expect(ultimate).toContain('cluster_and_rasterize_vector_charts');

    // Item 15: Projector / Whiteboard / Blackboard Auto-Purify & Book Page-Number Auto-Reorder
    expect(coreV17).toContain('pub fn purify_board_or_projector_rgba(');
    expect(coreV17).toContain('pub fn purify_board_or_projector_to_pptx(');
    expect(coreV17).toContain('pub fn auto_reorder_book_pages_by_printed_number(');

    // Strict Clippy compliance guards (no chunks_exact(4))
    expect(coreV17).not.toContain('.chunks_exact(4)');
  });

  it('integrates Digital Sign & Verify tabs in PdfVisualEditorModal, DocProjectorAndBookModal, and DocStudioTab cleanly', () => {
    const pdfModal = readFileSync(PDF_MODAL_PATH, 'utf8');
    const pbModal = readFileSync(PROJECTOR_MODAL_PATH, 'utf8');
    const docStudio = readFileSync(DOC_STUDIO_PATH, 'utf8');

    expect(pdfModal).toContain('docPdfFillFormsLossless');
    expect(pdfModal).toContain('docPdfSignDigital');
    expect(pdfModal).toContain('docPdfVerifySignatures');
    expect(pdfModal).toContain('数字签章');
    expect(pdfModal).toContain('签名验真');

    expect(pbModal).toContain('docPurifyBoardToPptx');
    expect(pbModal).toContain('docAutoReorderBookPages');
    expect(pbModal).toContain('缺页提示');
    expect(pbModal).toContain('role="dialog"');

    expect(docStudio).toContain('DocProjectorAndBookModal');
    expect(docStudio).toContain('docExtractTablesProV17');
    expect(docStudio).toContain('docRecognizeHandwrittenV17');
    expect(docStudio).toContain('docExportPdfCleanOfficeV17');
    // Cloud Vault section remains cleanly intact for Coordinator
    expect(docStudio).toContain('personalVaultQuota');
  });

  it('contains zero competitor brand names, forbidden tech-stack jargon, or unsafe blob download hacks', () => {
    const bannedBrands = [
      'Cam' + 'Scanner',
      '扫描全' + '能王',
      '白' + '描',
      '夸' + '克',
      '\\bQua' + 'rk\\b',
      '\\b23' + '45\\b',
      'Clean' + 'Shot',
      'Sni' + 'paste',
      'Pix' + 'Pin',
      'Sha' + 'reX',
    ].join('|');
    const bannedCopy = new RegExp(
      `${bannedBrands}|\\bOOXML\\b|\\blopdf\\b|\\bONNX\\b|\\bWebAssembly\\b|\\bChromium\\b|(?<!\\.)\\bSvelte\\b|纯\\s*Rust|\\bpure[-\\s]+Rust\\b`,
      'i'
    );

    for (const filePath of [
      API_V17_PATH,
      PDF_MODAL_PATH,
      PROJECTOR_MODAL_PATH,
      DOC_STUDIO_PATH,
      CORE_V17_PATH,
      DOC_V17_CMD_PATH,
    ]) {
      const src = readFileSync(filePath, 'utf8');
      const nonImportLines = src
        .split('\n')
        .filter((line) => !/^\s*import\s+/.test(line) && !/from\s+['"]svelte['"]/.test(line))
        .join('\n');
      expect(nonImportLines, `Forbidden brand/tech jargon found in ${filePath}`).not.toMatch(
        bannedCopy
      );
      if (filePath.endsWith('.svelte') || filePath.endsWith('.ts')) {
        expect(src, `Blob download hack found in ${filePath}`).not.toMatch(
          /\.download\s*=|<a[^>]+download\b/i
        );
      }
    }

    // Every button/input/select/textarea in DocProjectorAndBookModal has aria-label
    const pbModal = readFileSync(PROJECTOR_MODAL_PATH, 'utf8');
    const interactiveTags = [
      ...pbModal.matchAll(/<(?:button|input|select|textarea)\b[^>]*>/g),
    ].map((m) => m[0]);
    expect(interactiveTags.length).toBeGreaterThan(10);
    for (const tag of interactiveTags) {
      expect(tag, `Missing aria-label on ${tag}`).toContain('aria-label=');
    }
  });
});
