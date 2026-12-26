import { invoke } from '@tauri-apps/api/core';

// =============================================================================
// Item 16 — Zero-Config Official OneID Personal Cloud Document Vault
// =============================================================================

export interface PersonalVaultQuotaResponse {
  ok: boolean;
  accountLoggedIn: boolean;
  accountName: string;
  accountEmail: string;
  isPro: boolean;
  usedBytes: number;
  quotaBytes: number;
  maxUploadBytes: number;
  itemCount: number;
  trashCount: number;
}

export interface PersonalVaultItem {
  id: string;
  name: string;
  folderPath: string;
  mimeType: string;
  ext: string;
  sizeBytes: number;
  sha256: string;
  createdAt: number;
  updatedAt: number;
  trashedAt: number;
}

export interface PersonalVaultListResponse {
  ok: boolean;
  folder: string;
  folders: string[];
  items: PersonalVaultItem[];
  usedBytes: number;
  quotaBytes: number;
  itemCount: number;
  trashCount: number;
}

export interface PersonalVaultMkdirResponse {
  ok: boolean;
  folderPath: string;
  folders: string[];
}

export interface PersonalVaultSyncReport {
  uploadedCount: number;
  downloadedCount: number;
  skippedCount: number;
  conflictResolvedCount: number;
  localVaultDir: string;
  remoteVaultDir: string;
  details: string[];
  syncedAtEpochSec: number;
}

export function docVaultGetQuota(): Promise<PersonalVaultQuotaResponse> {
  return invoke<PersonalVaultQuotaResponse>('doc_vault_get_quota');
}

export function docVaultList(
  folder = '/',
  includeTrash = false
): Promise<PersonalVaultListResponse> {
  return invoke<PersonalVaultListResponse>('doc_vault_list', {
    folder,
    includeTrash,
  });
}

export function docVaultMkdir(folderPath: string): Promise<PersonalVaultMkdirResponse> {
  return invoke<PersonalVaultMkdirResponse>('doc_vault_mkdir', {
    folderPath,
  });
}

export function docVaultUploadFile(
  localPath: string,
  folderPath = '/'
): Promise<PersonalVaultItem> {
  return invoke<PersonalVaultItem>('doc_vault_upload_file', {
    localPath,
    folderPath,
  });
}

export function docVaultDownloadFile(
  itemId: string,
  fileName: string,
  targetPath: string | null = null
): Promise<string> {
  return invoke<string>('doc_vault_download_file', {
    itemId,
    fileName,
    targetPath,
  });
}

export function docVaultTrashAction(
  itemId: string,
  action: 'trash' | 'restore' | 'purge'
): Promise<{ ok: boolean }> {
  return invoke<{ ok: boolean }>('doc_vault_trash_action', {
    itemId,
    action,
  });
}

export function docVaultSyncLocalFolder(
  localDir: string | null = null,
  remoteFolder: string | null = '/扫描归档'
): Promise<PersonalVaultSyncReport> {
  return invoke<PersonalVaultSyncReport>('doc_vault_sync_local_folder', {
    localDir,
    remoteFolder,
  });
}

// =============================================================================
// Item 11 — Exam Paper Auto-Segmentation, Mistake Bank & Practice A4 PDF
// =============================================================================

export interface ExtractedExamQuestionCard {
  index: number;
  questionNumber: string;
  subjectGuess: string;
  previewText: string;
  fullText: string;
  left: number;
  top: number;
  right: number;
  bottom: number;
  frameId: string;
  cropWidth: number;
  cropHeight: number;
}

export interface MistakeBankItem {
  id: string;
  title: string;
  subject: string;
  questionNumber: string;
  ocrText: string;
  noteOrAnswer: string;
  mastery: string;
  imageRelPath: string;
  imageWidth: number;
  imageHeight: number;
  createdAt: number;
  updatedAt: number;
  previewFrameId: string;
}

export interface SaveMistakeItemRequest {
  id?: string | null;
  sourceFilePath?: string | null;
  frameId?: string | null;
  bounds?: [number, number, number, number] | null;
  eraseHandwriting?: boolean;
  title: string;
  subject: string;
  questionNumber: string;
  ocrText: string;
  noteOrAnswer: string;
  mastery?: string;
}

export type ExamAnswerSpacingKind = 'compact' | 'standard' | 'spacious';

export interface ComposeMistakeExamRequest {
  itemIds: string[];
  paperTitle: string;
  subjectHeader: string;
  answerSpacing: ExamAnswerSpacingKind;
  includeAnswerKey: boolean;
  targetPath: string;
}

export function docExtractExamQuestions(
  filePath: string,
  eraseHandwriting = true
): Promise<ExtractedExamQuestionCard[]> {
  return invoke<ExtractedExamQuestionCard[]>('doc_extract_exam_questions', {
    filePath,
    eraseHandwriting,
  });
}

export function docListMistakeBank(subject: string | null = null): Promise<MistakeBankItem[]> {
  return invoke<MistakeBankItem[]>('doc_list_mistake_bank', {
    subject,
  });
}

export function docSaveMistakeItem(request: SaveMistakeItemRequest): Promise<MistakeBankItem> {
  return invoke<MistakeBankItem>('doc_save_mistake_item', {
    request,
  });
}

export function docDeleteMistakeItem(itemId: string): Promise<boolean> {
  return invoke<boolean>('doc_delete_mistake_item', {
    itemId,
  });
}

export function docComposeMistakeExamPdf(request: ComposeMistakeExamRequest): Promise<string> {
  return invoke<string>('doc_compose_mistake_exam_pdf', {
    request,
  });
}

// =============================================================================
// Item 12 — Plastic ID Dual-Shot Anti-Glare Fusion
// =============================================================================

export interface AntiGlareMergeStats {
  shiftX: number;
  shiftY: number;
  replacedGlarePixels: number;
  glareRatioPct: number;
}

export interface AntiGlareMergeResponse {
  frameId: string;
  width: number;
  height: number;
  stats: AntiGlareMergeStats;
  savedPath: string;
}

export function docMergeAntiGlareShots(
  shotAPath: string,
  shotBPath: string,
  targetPath: string | null = null
): Promise<AntiGlareMergeResponse> {
  return invoke<AntiGlareMergeResponse>('doc_merge_anti_glare_shots', {
    shotAPath,
    shotBPath,
    targetPath,
  });
}

// =============================================================================
// Item 13 — Multi-Page PDF / Batch Scan Full-Document Layout & Bilingual PDF
// =============================================================================

export type PdfTranslationExportMode = 'inPlace' | 'bilingualSideBySide';

export interface DocTranslatedBlockPair {
  pageNumber: number;
  sourceText: string;
  translatedText: string;
}

export interface DocTranslatePdfRequest {
  pdfPath?: string | null;
  imagePaths?: string[] | null;
  password?: string | null;
  targetLang: string;
  exportMode: PdfTranslationExportMode;
  targetPath: string;
}

export interface DocTranslatePdfResponse {
  savedPath: string;
  pageCount: number;
  translatedBlockCount: number;
  providerLabel: string;
  exportMode: string;
  previewPairs: DocTranslatedBlockPair[];
}

export function docTranslatePdfDocument(
  request: DocTranslatePdfRequest
): Promise<DocTranslatePdfResponse> {
  return invoke<DocTranslatePdfResponse>('doc_translate_pdf_document', {
    request,
  });
}

// =============================================================================
// Item 14 — Multi-Page Contract Straddle Seal & AcroForm Inspector / Filler
// =============================================================================

export interface PdfStampSpecPayload {
  shape: 'circle' | 'oval' | 'rect';
  topText: string;
  centerText: string;
  bottomText: string;
  colorHex: string;
  hasStar: boolean;
}

export interface PdfStraddleSealSpec {
  stamp: PdfStampSpecPayload;
  yCenterNorm: number;
  sealSizeNorm: number;
  opacity: number;
}

export interface PdfStraddleVisualEditRequest {
  pdfPath: string;
  password?: string | null;
  edits?: unknown[] | null;
  straddleSeal?: PdfStraddleSealSpec | null;
  watermarkText?: string | null;
  addTamperSeal?: boolean;
  targetPath: string;
}

export interface PdfStraddleVisualEditResponse {
  savedPath: string;
  pageCount: number;
  straddleApplied: boolean;
  sha256Digest: string;
}

export type PdfAcroFormFieldKind = 'text' | 'checkbox' | 'choice';

export interface PdfAcroFormField {
  objectNum: number;
  name: string;
  label: string;
  kind: PdfAcroFormFieldKind;
  value: string;
  checked: boolean;
  pageIndex: number;
  rectPt: [number, number, number, number];
  rectNorm: [number, number, number, number];
  readOnly: boolean;
  options: string[];
}

export interface PdfFormFillItem {
  name: string;
  value: string;
  checked?: boolean | null;
}

export interface PdfFillFormsRequest {
  pdfPath: string;
  password?: string | null;
  updates: PdfFormFillItem[];
  addTamperSeal: boolean;
  targetPath: string;
}

export interface PdfFillFormsResponse {
  savedPath: string;
  filledCount: number;
  sha256Digest: string;
}

export function docPdfStampStraddleSeal(
  request: PdfStraddleVisualEditRequest
): Promise<PdfStraddleVisualEditResponse> {
  return invoke<PdfStraddleVisualEditResponse>('doc_pdf_stamp_straddle_seal', {
    request,
  });
}

export function docPdfInspectForms(
  pdfPath: string,
  password: string | null = null
): Promise<PdfAcroFormField[]> {
  return invoke<PdfAcroFormField[]>('doc_pdf_inspect_forms', {
    pdfPath,
    password,
  });
}

export function docPdfFillForms(request: PdfFillFormsRequest): Promise<PdfFillFormsResponse> {
  return invoke<PdfFillFormsResponse>('doc_pdf_fill_forms', {
    request,
  });
}

// =============================================================================
// Item 15 — Page-Turn Stillness Auto-Shutter Engine
// =============================================================================

export type AutoShutterPhase =
  | 'idle'
  | 'motionDetected'
  | 'stabilizing'
  | 'triggered'
  | 'cooldown';

export interface PageTurnShutterState {
  phase: AutoShutterPhase;
  motionSeenAtMs: number;
  stillSinceMs: number;
  lastCaptureMs: number;
  captureCount: number;
  stillnessThresholdMs: number;
  cooldownMs: number;
  minSharpness: number;
}

export interface PageTurnShutterVerdict {
  shouldFire: boolean;
  state: PageTurnShutterState;
  motionScore: number;
  sharpnessScore: number;
  downsampledLuma: number[];
  hintText: string;
}

export interface CapturedAutoShutterPage {
  filePath: string;
  frameId: string;
  width: number;
  height: number;
  pageNumber: number;
}

export interface EvaluatePageTurnRequest {
  imageBase64: string;
  prevLuma: number[];
  state: PageTurnShutterState;
  autoEnhance?: boolean;
  filter?: string | null;
}

export interface EvaluatePageTurnResponse {
  verdict: PageTurnShutterVerdict;
  capturedPage: CapturedAutoShutterPage | null;
}

export function createInitialPageTurnShutterState(
  stillnessThresholdMs = 600,
  minSharpness = 11.0
): PageTurnShutterState {
  return {
    phase: 'idle',
    motionSeenAtMs: 0,
    stillSinceMs: 0,
    lastCaptureMs: 0,
    captureCount: 0,
    stillnessThresholdMs,
    cooldownMs: 1300,
    minSharpness,
  };
}

export function docEvaluatePageTurnShutter(
  request: EvaluatePageTurnRequest
): Promise<EvaluatePageTurnResponse> {
  return invoke<EvaluatePageTurnResponse>('doc_evaluate_page_turn_shutter', {
    request,
  });
}
