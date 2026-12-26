import { invoke } from '@tauri-apps/api/core';
import type { PdfFormFillItem } from './apiScannerVaultUltimate';

// =============================================================================
// Item 11 — Lossless PDF Incremental Update AcroForm Filling
// =============================================================================

export interface PdfFillFormsLosslessRequest {
  pdfPath: string;
  password?: string | null;
  updates: PdfFormFillItem[];
  addTamperSeal: boolean;
  targetPath: string;
}

export interface PdfFillFormsLosslessResponse {
  savedPath: string;
  filledCount: number;
  sha256Digest: string;
  losslessIncremental: boolean;
  preservedOriginalBytes: number;
}

export function docPdfFillFormsLossless(
  request: PdfFillFormsLosslessRequest
): Promise<PdfFillFormsLosslessResponse> {
  return invoke<PdfFillFormsLosslessResponse>('doc_pdf_fill_forms_lossless', {
    request,
  });
}

// =============================================================================
// Item 12 — Cryptographic X.509 / PKCS#7 Digital PDF Signing & Verification
// =============================================================================

export interface GenerateSigningCertRequest {
  commonName: string;
  organization?: string | null;
  email?: string | null;
  validityDays?: number | null;
}

export interface GeneratedSigningIdentity {
  commonName: string;
  organization: string;
  email: string;
  certPem: string;
  privateKeyPem: string;
  sha256Fingerprint: string;
  validFrom: string;
  validTo: string;
}

export interface PdfVisibleSigStamp {
  pageIndex: number;
  rectNorm: [number, number, number, number];
}

export type DigitalSignIdentityMode = 'self_issued' | 'pem' | 'pkcs12';

export type PdfSigningAlgorithmId =
  | 'ed25519'
  | 'rsa_sha256'
  | 'ecdsa_p256'
  | 'ecdsa_p384'
  | 'sm2';

export const PDF_SIGNING_ALGORITHMS_V18: ReadonlyArray<{
  id: PdfSigningAlgorithmId;
  label: string;
}> = [
  { id: 'ed25519', label: 'Ed25519（默认）' },
  { id: 'rsa_sha256', label: 'RSA-SHA256' },
  { id: 'ecdsa_p256', label: 'ECDSA P-256' },
  { id: 'ecdsa_p384', label: 'ECDSA P-384' },
  { id: 'sm2', label: '国密 SM2+SM3' },
];

export interface PdfDigitalSignRequest {
  pdfPath: string;
  password?: string | null;
  mode: DigitalSignIdentityMode;
  signerName?: string | null;
  organization?: string | null;
  email?: string | null;
  algorithm?: PdfSigningAlgorithmId | string | null;
  certPem?: string | null;
  keyPem?: string | null;
  pkcs12Path?: string | null;
  pkcs12Password?: string | null;
  reason?: string | null;
  location?: string | null;
  visibleStamp?: PdfVisibleSigStamp | null;
  targetPath: string;
}

export interface PdfDigitalSignResponse {
  savedPath: string;
  signerCn: string;
  issuerCn: string;
  signingTime: string;
  byteRange: [number, number, number, number];
  sha256Digest: string;
  certFingerprint: string;
}

export interface PdfVerifiedSignatureInfo {
  objectNum: number;
  filter: string;
  subFilter: string;
  signerCn: string;
  signerOrg: string;
  issuerCn: string;
  validFrom: string;
  validTo: string;
  signingTime: string;
  reason: string;
  location: string;
  certFingerprintSha256: string;
  isSelfSigned: boolean;
  byteRange: [number, number, number, number];
  digestMatches: boolean;
  cryptoSignatureValid: boolean;
  coversWholeDocument: boolean;
  hasPostSigningModifications: boolean;
  status: 'valid' | 'valid_with_subsequent_updates' | 'tampered' | 'invalid_format' | string;
  summary: string;
}

export interface PdfSignatureVerifyReport {
  totalSignatures: number;
  allValid: boolean;
  signatures: PdfVerifiedSignatureInfo[];
}

export interface GenerateSigningCertV18Request extends GenerateSigningCertRequest {
  algorithm?: 'ed25519' | 'ecdsa_p256' | 'ecdsa_p384' | 'sm2' | string;
}

export function docPdfGenerateSigningCert(
  request: GenerateSigningCertRequest
): Promise<GeneratedSigningIdentity> {
  return invoke<GeneratedSigningIdentity>('doc_pdf_generate_signing_cert', {
    request,
  });
}

export function docPdfGenerateSigningCertV18(
  request: GenerateSigningCertV18Request
): Promise<GeneratedSigningIdentity> {
  return invoke<GeneratedSigningIdentity>('doc_pdf_generate_signing_cert_v18', {
    request,
  });
}

export function docPdfSignDigital(
  request: PdfDigitalSignRequest
): Promise<PdfDigitalSignResponse> {
  return invoke<PdfDigitalSignResponse>('doc_pdf_sign_digital', {
    request,
  });
}

export function docPdfVerifySignatures(pdfPath: string): Promise<PdfSignatureVerifyReport> {
  return invoke<PdfSignatureVerifyReport>('doc_pdf_verify_signatures', {
    pdfPath,
  });
}

// =============================================================================
// Item 13 — Three-Line / Borderless / Curved Table + Split-Table Merge & Handwritten
// =============================================================================

export interface DocMergedCellRangeV17 {
  startRow: number;
  startCol: number;
  rowSpan: number;
  colSpan: number;
}

export interface DocRecognizedTableV17 {
  rows: string[][];
  columnCount: number;
  mergedCells: DocMergedCellRangeV17[];
}

export interface ExtractTablesProV17Request {
  imagePaths: string[];
  sheetName?: string | null;
  exportXlsxPath?: string | null;
}

export interface ExtractTablesProV17Response {
  table: DocRecognizedTableV17 | null;
  tables: DocRecognizedTableV17[];
  mergedSplitPages: number;
  tableStyle: 'three_line' | 'borderless' | 'grid' | string;
  dewarped: boolean;
  markdown: string;
  csv: string;
  savedPath: string;
}

export interface DocPointV17 {
  x: number;
  y: number;
}

export interface RecognizedFormulaItemV17 {
  id: string;
  kind: string;
  rawText: string;
  latex: string;
  mathml: string;
  omml: string;
  confidence: number;
}

export interface RecognizeHandwrittenV17Request {
  imagePath?: string | null;
  strokes?: DocPointV17[][] | null;
  ocrHint?: string | null;
}

export interface RecognizeHandwrittenV17Response {
  formulas: RecognizedFormulaItemV17[];
  freehandTable: DocRecognizedTableV17 | null;
  skeletonPixelCount: number;
}

export function docExtractTablesProV17(
  request: ExtractTablesProV17Request
): Promise<ExtractTablesProV17Response> {
  return invoke<ExtractTablesProV17Response>('doc_extract_tables_pro_v17', {
    request,
  });
}

export function docRecognizeHandwrittenV17(
  request: RecognizeHandwrittenV17Request
): Promise<RecognizeHandwrittenV17Response> {
  return invoke<RecognizeHandwrittenV17Response>('doc_recognize_handwritten_v17', {
    request,
  });
}

// =============================================================================
// Item 14 — Native PDF -> Clean Word / PPT (Header/Footer Dedup & Vector Charts)
// =============================================================================

export interface ExportPdfCleanOfficeV17Request {
  pdfPath: string;
  password?: string | null;
  format: 'docx' | 'pptx';
  layoutMode?: 'editableOverlay' | 'editableTextOnly' | 'imageOnly' | null;
  targetPath: string;
}

export interface ExportPdfCleanOfficeV17Response {
  savedPath: string;
  format: 'docx' | 'pptx' | string;
  strippedHeader: string | null;
  strippedFooter: string | null;
  joinedCrossPageParagraphs: number;
  preservedChartCount: number;
  preservedFigureCount: number;
}

export function docExportPdfCleanOfficeV17(
  request: ExportPdfCleanOfficeV17Request
): Promise<ExportPdfCleanOfficeV17Response> {
  return invoke<ExportPdfCleanOfficeV17Response>('doc_export_pdf_clean_office_v17', {
    request,
  });
}

// =============================================================================
// Item 15 — Projector / Whiteboard / Blackboard Auto-Purify -> .pptx &
//           Book Scan Printed Page-Number Auto-Reorder
// =============================================================================

export type BoardSurfaceModeV17 =
  | 'auto'
  | 'projectorScreen'
  | 'whiteboard'
  | 'blackboard'
  | 'greenboard';

export interface DocQuadV17 {
  tl: DocPointV17;
  tr: DocPointV17;
  br: DocPointV17;
  bl: DocPointV17;
}

export interface PurifyBoardToPptxRequest {
  imagePaths: string[];
  boardMode: BoardSurfaceModeV17;
  customQuad?: DocQuadV17 | null;
  preserveChalkColors?: boolean | null;
  embedCleanBackground?: boolean | null;
  runOcr?: boolean | null;
  title?: string | null;
  targetPath?: string | null;
}

export interface PurifiedBoardPreviewItem {
  frameId: string;
  width: number;
  height: number;
  detectedMode: string;
  sourcePath: string;
}

export interface PurifyBoardToPptxResponse {
  savedPath: string;
  slideCount: number;
  detectedModes: string[];
  previewFrames: PurifiedBoardPreviewItem[];
}

export interface BookPageNumberEntry {
  originalIndex: number;
  label: string;
  series: 'roman' | 'arabic' | 'unknown' | string;
  pageNumber: number | null;
  printedText: string;
  location: string;
  confidence: number;
}

export interface AutoReorderBookPagesResponse {
  sortedIndices: number[];
  sortedPaths: string[];
  entries: BookPageNumberEntry[];
  missingArabicPages: number[];
  missingRomanPages: string[];
  duplicatePages: number[];
  alreadyOrdered: boolean;
  summary: string;
}

export function docPurifyBoardToPptx(
  request: PurifyBoardToPptxRequest
): Promise<PurifyBoardToPptxResponse> {
  return invoke<PurifyBoardToPptxResponse>('doc_purify_board_to_pptx', {
    request,
  });
}

export function docAutoReorderBookPages(
  imagePaths: string[]
): Promise<AutoReorderBookPagesResponse> {
  return invoke<AutoReorderBookPagesResponse>('doc_auto_reorder_book_pages', {
    imagePaths,
  });
}
