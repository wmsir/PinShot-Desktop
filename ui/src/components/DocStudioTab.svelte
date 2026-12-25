<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import PdfVisualEditorModal from './PdfVisualEditorModal.svelte';
  import type { MediaSourceConfig, MediaSourcePreset } from '../lib/types';
  import {
    docAutoCountObjects,
    docAutoDetectQuad,
    docBatchInvoicesToXlsx,
    docBookScanProcess,
    docBusinessCardToVcf,
    docCloudDownloadFile,
    docCloudListDir,
    docCloudOauthAuthorize,
    docCloudSyncVault,
    docCloudUploadFile,
    docCompareContracts,
    docComposeIdCardA4,
    docCopyFrameToClipboard,
    docExportDocxRich,
    docExportEncryptedPdf,
    docExportPptxRich,
    docExportXlsx,
    docOcrTableExtract,
    docOfficeToPdf,
    docPdfCompressWatermark,
    docPdfConvert,
    docPdfEncrypt,
    docPdfInspect,
    docPdfMerge,
    docPdfSplit,
    docPdfUnlock,
    docRecognizeFormulas,
    docSaveCountedProofImage,
    docSaveFrameToFile,
    docScanEnhanceFile,
    frameUrl,
    getMediaSourcePresets,
    isTauriRuntime,
    listMediaSources,
    pickDirectoryPath,
    pickLocalDocumentPath,
    pickLocalImagePath,
    pickLocalPdfPath,
    pickMultipleDocumentPaths,
    pickMultipleImagePaths,
    pickMultiplePdfPaths,
    pickSaveFilePath,
    pinFrame,
    saveMediaSource,
    testMediaSourceConnection,
  } from '../lib/api';

  export interface DocPoint {
    x: number;
    y: number;
  }

  export interface DocQuad {
    tl: DocPoint;
    tr: DocPoint;
    br: DocPoint;
    bl: DocPoint;
  }

  export type DocScanFilter =
    | 'original'
    | 'brightDoc'
    | 'shadowRemove'
    | 'highContrastBw'
    | 'grayscale'
    | 'inkSaver'
    | 'eraseHandwriting'
    | 'eraseBlueRedInk';

  export type IdCardLayoutKind =
    | 'idCard'
    | 'passport'
    | 'driverLicense'
    | 'householdBook';

  export type PptxLayoutMode = 'editableOverlay' | 'editableTextOnly' | 'imageOnly';
  export type DocSaveFormat = 'png' | 'jpg' | 'pdf' | 'pptx' | 'docx';
  export type PdfConvertFormat = 'images' | 'docx' | 'xlsx' | 'pptx' | 'markdown';
  export type CloudDocCategory = 'all' | 'pdf' | 'word' | 'excel' | 'ppt' | 'image';

  export interface DocFrameResult {
    frameId: string;
    width: number;
    height: number;
  }

  export interface DocOcrLineBox {
    text: string;
    left: number;
    top: number;
    right: number;
    bottom: number;
  }

  export interface DocMergedCellRange {
    startRow: number;
    startCol: number;
    rowSpan: number;
    colSpan: number;
  }

  export interface DocRecognizedTable {
    rows: string[][];
    columnCount: number;
    mergedCells?: DocMergedCellRange[];
  }

  export interface RecognizedFormulaItem {
    id: string;
    kind: string;
    rawText: string;
    latex: string;
    mathml: string;
    omml: string;
    bounds?: DocOcrLineBox | null;
    confidence: number;
  }

  export interface DocStructuredField {
    id: string;
    label: string;
    value: string;
    category: string;
  }

  export interface DocOcrTableExtractResult {
    rawText: string;
    formattedText: string;
    table: DocRecognizedTable | null;
    extractedFields: DocStructuredField[];
    markdown: string;
    csv: string;
    pageBoxes: DocOcrLineBox[][];
    charCount: number;
    formulas?: RecognizedFormulaItem[];
    twoColumn?: boolean;
  }

  export interface DocBookPagePreview {
    frameId: string;
    width: number;
    height: number;
    label: string;
  }

  export interface DocBookScanResponse {
    pages: DocBookPagePreview[];
    splitApplied: boolean;
    erasedFingerPixels: number;
  }

  export interface DocVaultSyncReport {
    uploadedCount: number;
    downloadedCount: number;
    skippedCount: number;
    conflictResolvedCount: number;
    localVaultDir: string;
    remoteVaultDir: string;
    details: string[];
    syncedAtEpochSec: number;
  }

  export interface ParsedInvoiceItem {
    fileName: string;
    invoiceType: string;
    invoiceCode: string;
    invoiceNumber: string;
    issueDate: string;
    buyerName: string;
    buyerTaxId: string;
    sellerName: string;
    sellerTaxId: string;
    itemName: string;
    amount: number;
    taxAmount: number;
    totalAmount: number;
    amountValid: boolean;
    isDuplicate: boolean;
    warnings: string[];
  }

  export interface BatchInvoiceReport {
    items: ParsedInvoiceItem[];
    sumAmount: number;
    sumTax: number;
    sumTotal: number;
    duplicateCount: number;
    anomalyCount: number;
    savedPath: string;
  }

  export interface DiffInlineSpan {
    kind: string;
    text: string;
  }

  export interface ContractDiffRow {
    index: number;
    kind: string;
    leftLineNo: number | null;
    rightLineNo: number | null;
    leftText: string;
    rightText: string;
    riskTag: string;
    leftSpans: DiffInlineSpan[];
    rightSpans: DiffInlineSpan[];
  }

  export interface ContractDiffReport {
    leftTitle: string;
    rightTitle: string;
    similarityScore: number;
    addedCount: number;
    removedCount: number;
    modifiedCount: number;
    highRiskChanges: number;
    rows: ContractDiffRow[];
    savedReportPath: string;
  }

  export interface CountedObjectMarker {
    id: number;
    x: number;
    y: number;
    radius: number;
    confidence: number;
    manual: boolean;
  }

  export interface ObjectCountResult {
    totalCount: number;
    preset: string;
    markers: CountedObjectMarker[];
    previewFrameId: string;
    width: number;
    height: number;
  }

  export interface BusinessCardFields {
    fullName: string;
    title: string;
    company: string;
    department: string;
    mobile: string;
    phone: string;
    email: string;
    website: string;
    address: string;
    note: string;
  }

  export interface BusinessCardExtractResult {
    fields: BusinessCardFields;
    vcfContent: string;
    savedPath: string;
  }

  export interface PdfSecuritySummary {
    pageCount: number;
    encrypted: boolean;
    pdfVersion: string;
    title: string;
    embeddedImageCount: number;
  }

  export interface DocCloudEntry {
    id: string;
    sourceId: string;
    name: string;
    path: string;
    isDir: boolean;
    sizeBytes: number;
    modifiedAt: string;
    ext: string;
    category: string;
    downloadUrl: string;
  }

  type SubTab = 'scan' | 'ocr' | 'pdf' | 'protools' | 'idcloud';
  type ProToolSub = 'invoice' | 'contract' | 'counter' | 'vcard';
  type CornerKey = 'tl' | 'tr' | 'br' | 'bl';

  interface Props {
    active?: boolean;
    onNotify?: (msg: string) => void;
  }

  let { active = true, onNotify }: Props = $props();

  const FULL_QUAD: DocQuad = {
    tl: { x: 0, y: 0 },
    tr: { x: 1, y: 0 },
    br: { x: 1, y: 1 },
    bl: { x: 0, y: 1 },
  };

  const SCAN_FILTERS: ReadonlyArray<{ id: DocScanFilter; label: string; hint: string }> = [
    { id: 'original', label: '原图', hint: '保留原始色彩与细节' },
    { id: 'brightDoc', label: '文档增亮', hint: '自动提亮与文字锐化' },
    { id: 'shadowRemove', label: '强力去阴影', hint: '消除拍摄阴影并还原洁白纸底' },
    { id: 'highContrastBw', label: '黑白高清', hint: '高对比黑白文档，适合打印归档' },
    { id: 'grayscale', label: '灰度', hint: '均衡明暗的专业灰阶扫描' },
    { id: 'inkSaver', label: '省墨', hint: '纯白纸底与柔和字迹，大幅节省打印耗材' },
    { id: 'eraseHandwriting', label: '试卷去手写', hint: '擦除彩笔与铅笔手写笔迹，还原空白打印题面' },
    { id: 'eraseBlueRedInk', label: '仅去蓝红笔迹', hint: '精准去除蓝红批改笔迹，保留黑色印刷文字' },
  ];

  const PPTX_MODES: ReadonlyArray<{ id: PptxLayoutMode; label: string; hint: string }> = [
    { id: 'editableOverlay', label: '图文叠加可编辑', hint: '保留页面底图并在文字位置叠放独立可编辑文本框' },
    { id: 'editableTextOnly', label: '纯可编辑文字', hint: '按原版坐标生成轻量化纯文本幻灯片，改字更快捷' },
    { id: 'imageOnly', label: '原样高清图片', hint: '每页整图居中呈现，严格保留复杂版式' },
  ];

  const ID_TEMPLATES: ReadonlyArray<{ id: IdCardLayoutKind; label: string; ratioHint: string }> = [
    { id: 'idCard', label: '身份证', ratioHint: '85.6 × 54 mm' },
    { id: 'passport', label: '护照', ratioHint: '125 × 88 mm' },
    { id: 'driverLicense', label: '驾驶证', ratioHint: '88 × 60 mm' },
    { id: 'householdBook', label: '户口本', ratioHint: '143 × 105 mm' },
  ];

  const WATERMARK_PRESETS: readonly string[] = [
    '仅供办理业务使用，他用无效',
    '仅供核验留存，严禁转作他用',
    '内部资料 · 严禁外传',
  ];

  const CLOUD_CATEGORIES: ReadonlyArray<{ id: CloudDocCategory; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'pdf', label: 'PDF' },
    { id: 'word', label: 'Word' },
    { id: 'excel', label: 'Excel' },
    { id: 'ppt', label: 'PPT' },
    { id: 'image', label: '图片' },
  ];

  let subTab = $state<SubTab>('scan');
  let statusText = $state('');
  let errorText = $state('');
  let busyMessage = $state('');
  let dragOver = $state(false);

  // =========================================================================
  // Sub-tab 1: Smart Document Scan, Exam Handwriting Eraser & Signature Pad
  // =========================================================================
  let scanSourcePath = $state('');
  let scanOrigFrame = $state<DocFrameResult | null>(null);
  let scanResultFrame = $state<DocFrameResult | null>(null);
  let scanQuad = $state<DocQuad>({
    tl: { x: 0.05, y: 0.05 },
    tr: { x: 0.95, y: 0.05 },
    br: { x: 0.95, y: 0.95 },
    bl: { x: 0.05, y: 0.95 },
  });
  let scanFilter = $state<DocScanFilter>('shadowRemove');
  let scanViewMode = $state<'split' | 'quad' | 'result'>('split');
  let scanWatermarkText = $state('');
  let scanSignatureStrokes = $state<DocPoint[][]>([]);
  let scanPdfPassword = $state('');
  let scanPptxMode = $state<PptxLayoutMode>('editableOverlay');
  let showScanPwd = $state(false);
  let draggingCorner = $state<CornerKey | null>(null);
  let quadStageEl = $state<HTMLDivElement | null>(null);
  let quadImgEl = $state<HTMLImageElement | null>(null);
  let imgBox = $state({ left: 0, top: 0, width: 1, height: 1 });

  // Signature Pad Modal State
  let showSignModal = $state(false);
  let signCanvasEl = $state<HTMLCanvasElement | null>(null);
  let signDraftStrokes = $state<DocPoint[][]>([]);
  let signActiveStroke = $state<DocPoint[] | null>(null);
  let signPlacement = $state<'bottomRight' | 'bottomLeft' | 'center' | 'full'>('bottomRight');

  // Book Double-Page Split, 3D Spine Unwarp & Finger Eraser State
  let showBookModePanel = $state(false);
  let bookSplitSpread = $state(true);
  let bookRightToLeft = $state(false);
  let bookDecurveSpine = $state(true);
  let bookEraseFingers = $state(true);
  let bookScanResult = $state<DocBookScanResponse | null>(null);

  // =========================================================================
  // Sub-tab 2: OCR, Math/Chem Formula & 2D Table Extraction
  // =========================================================================
  let ocrPaths = $state<string[]>([]);
  let ocrResult = $state<DocOcrTableExtractResult | null>(null);
  let editableTableRows = $state<string[][]>([]);
  let editableOcrText = $state('');
  let xlsxSheetName = $state('识别表格');
  let recognizedFormulas = $state<RecognizedFormulaItem[]>([]);
  let manualFormulaInput = $state('');

  // =========================================================================
  // Sub-tab 3: PDF Full Toolkit, Visual Page Editor & Reverse Office -> PDF
  // =========================================================================
  let pdfSourcePath = $state('');
  let pdfSummary = $state<PdfSecuritySummary | null>(null);
  let pdfSplitRange = $state('1-2');
  let pdfMergePaths = $state<string[]>([]);
  let pdfCompressQuality = $state(72);
  let pdfWatermarkText = $state('');
  let pdfEncryptPwd = $state('');
  let pdfUnlockPwd = $state('');
  let showPdfEncryptPwd = $state(false);
  let showPdfUnlockPwd = $state(false);
  let pdfConvertFormat = $state<PdfConvertFormat>('docx');
  let pdfConvertLayout = $state<PptxLayoutMode>('editableOverlay');
  let showPdfVisualEditor = $state(false);
  let officeToPdfSourcePath = $state('');

  // =========================================================================
  // Sub-tab 5 (专项工具): 4 Vertical Pro Tools State
  // =========================================================================
  let activeProTool = $state<ProToolSub>('invoice');

  // 1. Batch Invoice Reimbursement .xlsx
  let invoicePaths = $state<string[]>([]);
  let invoiceReport = $state<BatchInvoiceReport | null>(null);

  // 2. Contract Anti-Tamper Diff
  let contractLeftPath = $state('');
  let contractRightPath = $state('');
  let contractDiffReport = $state<ContractDiffReport | null>(null);
  let contractOnlyDiffs = $state(false);
  let contractExportFmt = $state<'html' | 'docx' | 'pdf'>('html');

  // 3. AI Object Counter (钢管/原木/药片/零件)
  let countImagePath = $state('');
  let countPreset = $state('steel_pipe');
  let countSensitivity = $state(0.55);
  let countResult = $state<ObjectCountResult | null>(null);
  let countMarkers = $state<CountedObjectMarker[]>([]);
  let countStageEl = $state<HTMLDivElement | null>(null);

  // 4. Business Card -> .vcf
  let bcardImagePath = $state('');
  let bcardFields = $state<BusinessCardFields>({
    fullName: '',
    title: '',
    company: '',
    department: '',
    mobile: '',
    phone: '',
    email: '',
    website: '',
    address: '',
    note: '',
  });
  let bcardVcfPreview = $state('');

  // Multi-image batch export to Editable Word / Editable PPT / Encrypted PDF
  let batchPaths = $state<string[]>([]);
  let batchTitle = $state('扫描文档汇总');
  let batchRunOcr = $state(true);
  let batchDocxIncludeImages = $state(true);
  let batchPptxMode = $state<PptxLayoutMode>('editableOverlay');
  let batchPdfPassword = $state('');
  let showBatchPwd = $state(false);

  // =========================================================================
  // Sub-tab 4: ID Card 1:1 A4 Layout + Cloud Drive Document Library
  // =========================================================================
  let idFrontPath = $state('');
  let idBackPath = $state('');
  let idLayoutKind = $state<IdCardLayoutKind>('idCard');
  let idWatermark = $state('仅供办理业务使用，他用无效');
  let idResultFrame = $state<DocFrameResult | null>(null);

  let cloudSources = $state<MediaSourceConfig[]>([]);
  let cloudPresets = $state<MediaSourcePreset[]>([]);
  let activeCloudSourceId = $state('');
  let cloudDirStack = $state<Array<{ label: string; path: string }>>([{ label: '根目录', path: '/' }]);
  let cloudEntries = $state<DocCloudEntry[]>([]);
  let cloudCategory = $state<CloudDocCategory>('all');
  let cloudSearch = $state('');
  let showQuickAddCloud = $state(false);
  let newCloudPresetId = $state('webdav_nas');
  let newCloudName = $state('');
  let newCloudEndpoint = $state('');
  let newCloudRoot = $state('/');
  let newCloudUser = $state('');
  let newCloudSecret = $state('');
  let oauthClientId = $state('');
  let oauthClientSecret = $state('');
  let vaultLocalDir = $state('');
  let vaultSyncReport = $state<DocVaultSyncReport | null>(null);

  const activeFilterMeta = $derived(
    SCAN_FILTERS.find((f) => f.id === scanFilter) ?? SCAN_FILTERS[2]
  );

  const quadPolygonPoints = $derived.by(() => {
    const { left, top, width, height } = imgBox;
    const pts = [scanQuad.tl, scanQuad.tr, scanQuad.br, scanQuad.bl].map(
      (p) => `${(left + p.x * width).toFixed(1)},${(top + p.y * height).toFixed(1)}`
    );
    return pts.join(' ');
  });

  const editableColCount = $derived.by(() =>
    editableTableRows.reduce((max, r) => Math.max(max, r.length), 0)
  );

  const liveTableMarkdown = $derived.by(() => {
    if (editableTableRows.length === 0) return '';
    const cols = Math.max(1, editableColCount);
    const esc = (s: string) => s.replaceAll('|', '\\|').replaceAll('\n', '<br>').trim();
    const fmt = (row: string[]) =>
      `| ${Array.from({ length: cols }, (_, i) => esc(row[i] ?? '')).join(' | ')} |`;
    const head = fmt(editableTableRows[0]);
    const sep = `| ${Array.from({ length: cols }, () => '---').join(' | ')} |`;
    const body = editableTableRows.slice(1).map(fmt);
    return [head, sep, ...body].join('\n');
  });

  const liveTableCsv = $derived.by(() => {
    if (editableTableRows.length === 0) return '';
    const cols = Math.max(1, editableColCount);
    return editableTableRows
      .map((row) =>
        Array.from({ length: cols }, (_, i) => {
          const cell = row[i] ?? '';
          return /[",\n\r]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell;
        }).join(',')
      )
      .join('\r\n');
  });

  const docCloudSources = $derived.by(() =>
    cloudSources.filter((s) => s.kind !== 'emby' && s.kind !== 'jellyfin')
  );

  const docCloudPresets = $derived.by(() =>
    cloudPresets.filter((p) => p.kind !== 'emby' && p.kind !== 'jellyfin')
  );

  const selectedQuickPreset = $derived(
    docCloudPresets.find((p) => p.id === newCloudPresetId) ?? docCloudPresets[0] ?? null
  );

  const currentCloudDir = $derived(
    cloudDirStack[cloudDirStack.length - 1]?.path ?? '/'
  );

  const filteredCloudEntries = $derived.by(() => {
    const q = cloudSearch.trim().toLowerCase();
    return cloudEntries.filter((entry) => {
      if (q && !entry.name.toLowerCase().includes(q) && !entry.ext.toLowerCase().includes(q)) {
        return false;
      }
      if (cloudCategory === 'all') return true;
      return !entry.isDir && entry.category === cloudCategory;
    });
  });

  let unlistenDragDrop: (() => void) | null = null;
  let disposed = false;

  function notify(msg: string, isError = false): void {
    if (isError) {
      errorText = msg;
      statusText = '';
    } else {
      statusText = msg;
      errorText = '';
    }
    onNotify?.(msg);
  }

  function fileBaseName(path: string): string {
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

  function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
    if (bytes < 1024) return `${Math.round(bytes)} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function timestampTag(): string {
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}_${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
  }

  function cloneQuad(q: DocQuad): DocQuad {
    return {
      tl: { x: q.tl.x, y: q.tl.y },
      tr: { x: q.tr.x, y: q.tr.y },
      br: { x: q.br.x, y: q.br.y },
      bl: { x: q.bl.x, y: q.bl.y },
    };
  }

  function updateQuadImageBounds(): void {
    if (!quadStageEl || !quadImgEl) return;
    const stageRect = quadStageEl.getBoundingClientRect();
    const imgRect = quadImgEl.getBoundingClientRect();
    if (imgRect.width > 2 && imgRect.height > 2) {
      imgBox = {
        left: imgRect.left - stageRect.left,
        top: imgRect.top - stageRect.top,
        width: imgRect.width,
        height: imgRect.height,
      };
    }
  }

  function isLikelyImagePath(p: string): boolean {
    return /\.(png|jpe?g|webp|bmp|gif|tiff?|heic|heif|avif)$/i.test(p.trim());
  }

  function isLikelyPdfPath(p: string): boolean {
    return /\.pdf$/i.test(p.trim());
  }

  async function handleDroppedPaths(paths: string[]): Promise<void> {
    const pdfs = paths.filter(isLikelyPdfPath);
    const images = paths.filter(isLikelyImagePath);

    if (subTab === 'pdf' && pdfs.length > 0) {
      if (pdfs.length === 1) {
        await loadPdfFile(pdfs[0]);
      } else {
        const seen = new Set(pdfMergePaths);
        pdfMergePaths = [...pdfMergePaths, ...pdfs.filter((p) => !seen.has(p))];
        if (!pdfSourcePath) await loadPdfFile(pdfs[0]);
        notify(`已加入 ${pdfs.length} 份 PDF 文件`);
      }
      return;
    }

    if (images.length === 0) {
      notify('请拖入常见图片或 PDF 文件', true);
      return;
    }

    if (subTab === 'scan') {
      await loadScanSourceImage(images[0]);
    } else if (subTab === 'ocr') {
      const seen = new Set(ocrPaths);
      ocrPaths = [...ocrPaths, ...images.filter((p) => !seen.has(p))];
      notify(`已加入 ${images.length} 张待识字图片，当前共 ${ocrPaths.length} 页`);
    } else if (subTab === 'idcloud') {
      if (!idFrontPath) {
        idFrontPath = images[0];
        if (images.length > 1) idBackPath = images[1];
      } else {
        idBackPath = images[0];
      }
      await composeIdCardPreview();
    } else {
      const existing = new Set(batchPaths);
      batchPaths = [...batchPaths, ...images.filter((p) => !existing.has(p))];
      notify(`已添加 ${images.length} 张图片到批量转换队列，当前共 ${batchPaths.length} 页`);
    }
  }

  async function refreshCloudSources(): Promise<void> {
    try {
      const [sources, presets] = await Promise.all([listMediaSources(), getMediaSourcePresets()]);
      cloudSources = sources;
      cloudPresets = presets;
      const validDocs = sources.filter((s) => s.kind !== 'emby' && s.kind !== 'jellyfin');
      if (validDocs.length > 0 && !validDocs.some((s) => s.id === activeCloudSourceId)) {
        activeCloudSourceId = validDocs[0].id;
        cloudDirStack = [{ label: '根目录', path: validDocs[0].rootPath || '/' }];
      }
      const validPresets = presets.filter((p) => p.kind !== 'emby' && p.kind !== 'jellyfin');
      if (validPresets.length > 0 && !validPresets.some((p) => p.id === newCloudPresetId)) {
        applyQuickPresetDefaults(validPresets[0]);
      }
    } catch {
      // Non-fatal in headless preview
    }
  }

  onMount(() => {
    const onResize = () => updateQuadImageBounds();
    window.addEventListener('resize', onResize);
    void refreshCloudSources();

    if (isTauriRuntime()) {
      void getCurrentWindow()
        .onDragDropEvent((event) => {
          if (disposed || !active) {
            dragOver = false;
            return;
          }
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            dragOver = true;
          } else if (event.payload.type === 'leave') {
            dragOver = false;
          } else if (event.payload.type === 'drop') {
            dragOver = false;
            if (event.payload.paths && event.payload.paths.length > 0) {
              void handleDroppedPaths(event.payload.paths);
            }
          }
        })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenDragDrop = fn;
          }
        })
        .catch(() => {});
    }

    return () => {
      window.removeEventListener('resize', onResize);
    };
  });

  onDestroy(() => {
    disposed = true;
    unlistenDragDrop?.();
    unlistenDragDrop = null;
  });

  // =========================================================================
  // Sub-tab 1: Smart Scan, Handwriting Eraser, Signature Pad & Watermark
  // =========================================================================

  async function pickScanImage(): Promise<void> {
    const picked = await pickLocalImagePath('选择要扫描或擦除手写笔迹的文档照片');
    if (picked) {
      await loadScanSourceImage(picked);
    }
  }

  async function loadScanSourceImage(path: string): Promise<void> {
    scanSourcePath = path;
    busyMessage = '正在载入原图并自动检测文档四角边缘…';
    errorText = '';
    try {
      const [detected, origFrame] = await Promise.all([
        docAutoDetectQuad(path),
        docScanEnhanceFile(path, FULL_QUAD, 'original'),
      ]);
      scanQuad = cloneQuad(detected);
      scanOrigFrame = origFrame;
      const enhanced = await docScanEnhanceFile(
        path,
        scanQuad,
        scanFilter,
        scanSignatureStrokes.length > 0 ? scanSignatureStrokes : null,
        scanWatermarkText.trim() || null
      );
      scanResultFrame = enhanced;
      notify(`已自动定位文档边界并应用「${activeFilterMeta.label}」`);
      requestAnimationFrame(() => updateQuadImageBounds());
    } catch (e) {
      notify(`载入文档图片失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function reDetectQuad(): Promise<void> {
    if (!scanSourcePath) return;
    busyMessage = '正在重新检测文档边缘…';
    try {
      const detected = await docAutoDetectQuad(scanSourcePath);
      scanQuad = cloneQuad(detected);
      await applyScanEnhancement();
      notify('已重新自动寻边并更新结果');
    } catch (e) {
      notify(`自动寻边失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function resetFullQuad(): Promise<void> {
    scanQuad = cloneQuad(FULL_QUAD);
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  async function selectScanFilter(filterId: DocScanFilter): Promise<void> {
    scanFilter = filterId;
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  async function applyScanEnhancement(): Promise<void> {
    if (!scanSourcePath) return;
    const meta = SCAN_FILTERS.find((f) => f.id === scanFilter);
    busyMessage = `正在执行透视矫正与「${meta?.label ?? '文档增强'}」…`;
    try {
      const enhanced = await docScanEnhanceFile(
        scanSourcePath,
        scanQuad,
        scanFilter,
        scanSignatureStrokes.length > 0 ? scanSignatureStrokes : null,
        scanWatermarkText.trim() || null
      );
      scanResultFrame = enhanced;
    } catch (e) {
      notify(`文档扫描处理失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  function startCornerDrag(corner: CornerKey, e: PointerEvent): void {
    e.preventDefault();
    e.stopPropagation();
    updateQuadImageBounds();
    draggingCorner = corner;
    (e.currentTarget as HTMLElement | null)?.setPointerCapture?.(e.pointerId);
  }

  function moveCornerDrag(e: PointerEvent): void {
    if (!draggingCorner || !quadStageEl) return;
    const stageRect = quadStageEl.getBoundingClientRect();
    const relX = e.clientX - stageRect.left - imgBox.left;
    const relY = e.clientY - stageRect.top - imgBox.top;
    const nx = Math.max(0, Math.min(1, relX / Math.max(1, imgBox.width)));
    const ny = Math.max(0, Math.min(1, relY / Math.max(1, imgBox.height)));
    scanQuad = {
      ...scanQuad,
      [draggingCorner]: { x: nx, y: ny },
    };
  }

  async function endCornerDrag(): Promise<void> {
    if (!draggingCorner) return;
    draggingCorner = null;
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  // Signature Modal Helpers
  function openSignModal(): void {
    signDraftStrokes = [];
    signActiveStroke = null;
    showSignModal = true;
    requestAnimationFrame(() => redrawSignatureCanvas());
  }

  function closeSignModal(): void {
    showSignModal = false;
    signActiveStroke = null;
  }

  function redrawSignatureCanvas(): void {
    if (!signCanvasEl) return;
    const ctx = signCanvasEl.getContext('2d');
    if (!ctx) return;
    const cw = signCanvasEl.width;
    const ch = signCanvasEl.height;
    ctx.clearRect(0, 0, cw, ch);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, cw, ch);
    ctx.strokeStyle = '#e2e8f0';
    ctx.lineWidth = 1;
    ctx.setLineDash([6, 6]);
    ctx.beginPath();
    ctx.moveTo(24, ch * 0.72);
    ctx.lineTo(cw - 24, ch * 0.72);
    ctx.stroke();
    ctx.setLineDash([]);

    ctx.strokeStyle = '#0f172a';
    ctx.lineWidth = 3.2;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    const allStrokes = signActiveStroke
      ? [...signDraftStrokes, signActiveStroke]
      : signDraftStrokes;
    for (const stroke of allStrokes) {
      if (stroke.length === 0) continue;
      ctx.beginPath();
      ctx.moveTo(stroke[0].x * cw, stroke[0].y * ch);
      if (stroke.length === 1) {
        ctx.lineTo(stroke[0].x * cw + 0.5, stroke[0].y * ch + 0.5);
      } else {
        for (let i = 1; i < stroke.length; i += 1) {
          ctx.lineTo(stroke[i].x * cw, stroke[i].y * ch);
        }
      }
      ctx.stroke();
    }
  }

  function signCanvasPoint(e: PointerEvent): DocPoint {
    if (!signCanvasEl) return { x: 0.5, y: 0.5 };
    const rect = signCanvasEl.getBoundingClientRect();
    return {
      x: Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))),
      y: Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height))),
    };
  }

  function onSignPointerDown(e: PointerEvent): void {
    e.preventDefault();
    (e.currentTarget as HTMLElement | null)?.setPointerCapture?.(e.pointerId);
    signActiveStroke = [signCanvasPoint(e)];
    redrawSignatureCanvas();
  }

  function onSignPointerMove(e: PointerEvent): void {
    if (!signActiveStroke) return;
    signActiveStroke = [...signActiveStroke, signCanvasPoint(e)];
    redrawSignatureCanvas();
  }

  function onSignPointerUp(): void {
    if (!signActiveStroke) return;
    signDraftStrokes = [...signDraftStrokes, signActiveStroke];
    signActiveStroke = null;
    redrawSignatureCanvas();
  }

  function undoSignStroke(): void {
    signDraftStrokes = signDraftStrokes.slice(0, -1);
    redrawSignatureCanvas();
  }

  function clearSignCanvas(): void {
    signDraftStrokes = [];
    signActiveStroke = null;
    redrawSignatureCanvas();
  }

  async function applySignatureToScan(): Promise<void> {
    if (signDraftStrokes.length === 0) {
      notify('请先在签字板上绘制您的手写签名', true);
      return;
    }
    const box =
      signPlacement === 'bottomRight'
        ? { x0: 0.60, y0: 0.78, w: 0.34, h: 0.16 }
        : signPlacement === 'bottomLeft'
          ? { x0: 0.06, y0: 0.78, w: 0.34, h: 0.16 }
          : signPlacement === 'center'
            ? { x0: 0.30, y0: 0.42, w: 0.40, h: 0.18 }
            : { x0: 0.05, y0: 0.05, w: 0.90, h: 0.90 };

    const mapped = signDraftStrokes.map((stroke) =>
      stroke.map((pt) => ({
        x: box.x0 + pt.x * box.w,
        y: box.y0 + pt.y * box.h,
      }))
    );
    scanSignatureStrokes = [...scanSignatureStrokes, ...mapped];
    showSignModal = false;
    await applyScanEnhancement();
    notify('已将手写电子签名烧录至扫描成片');
  }

  async function clearScanSignature(): Promise<void> {
    scanSignatureStrokes = [];
    if (scanSourcePath) {
      await applyScanEnhancement();
      notify('已清除扫描成片上的电子签名');
    }
  }

  async function exportScanAsEditableOffice(kind: 'docx' | 'pptx'): Promise<void> {
    if (!scanSourcePath) return;
    const stem = fileBaseName(scanSourcePath).replace(/\.[^.]+$/, '') || '扫描文档';
    const filterName = kind === 'docx' ? 'Word 文档 (.docx)' : 'PPT 演示文稿 (.pptx)';
    const target = await pickSaveFilePath(`${stem}_${timestampTag()}.${kind}`, filterName, [kind]);
    if (!target) return;
    busyMessage =
      kind === 'docx'
        ? '正在识别正文与原生表格并生成可编辑 Word…'
        : '正在识别文本框坐标并生成可编辑 PPT…';
    try {
      const saved =
        kind === 'docx'
          ? await docExportDocxRich([scanSourcePath], stem, true, true, target)
          : await docExportPptxRich([scanSourcePath], stem, scanPptxMode, true, target);
      notify(`已导出可编辑 ${kind.toUpperCase()}：${saved}`);
    } catch (e) {
      notify(`导出 ${kind.toUpperCase()} 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function copyFrameResult(frame: DocFrameResult | null): Promise<void> {
    if (!frame) return;
    try {
      await docCopyFrameToClipboard(frame.frameId);
      notify('已将文档成片复制到系统剪贴板');
    } catch (e) {
      notify(`复制失败：${String(e)}`, true);
    }
  }

  async function pinFrameResult(frame: DocFrameResult | null): Promise<void> {
    if (!frame) return;
    try {
      await pinFrame(frame.frameId);
      notify('已将文档贴图置顶到桌面');
    } catch (e) {
      notify(`贴图置顶失败：${String(e)}`, true);
    }
  }

  async function saveFrameAs(
    frame: DocFrameResult | null,
    format: DocSaveFormat,
    baseLabel: string,
    password = ''
  ): Promise<void> {
    if (!frame) return;
    const filterNames: Record<DocSaveFormat, string> = {
      png: 'PNG 高清图片',
      jpg: 'JPG 图像',
      pdf: 'PDF 文档',
      docx: 'Word 文档 (.docx)',
      pptx: 'PPT 演示文稿 (.pptx)',
    };
    const defaultName = `${baseLabel}_${timestampTag()}.${format}`;
    const targetPath = await pickSaveFilePath(defaultName, filterNames[format], [format]);
    if (!targetPath) return;

    busyMessage = `正在导出 ${format.toUpperCase()} 文件…`;
    try {
      const saved = await docSaveFrameToFile(frame.frameId, format, password, targetPath);
      const pwdHint = format === 'pdf' && password.trim().length > 0 ? '（已启用打开密码保护）' : '';
      notify(`已保存${pwdHint}：${saved}`);
    } catch (e) {
      notify(`保存 ${format.toUpperCase()} 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function uploadScanResultToCloud(): Promise<void> {
    if (!scanSourcePath) return;
    if (docCloudSources.length === 0) {
      subTab = 'idcloud';
      showQuickAddCloud = true;
      notify('请先在「证件与网盘」中接入一个网盘或局域网共享目录', true);
      return;
    }
    const targetSourceId = activeCloudSourceId || docCloudSources[0].id;
    busyMessage = '正在上传扫描件至云盘目录…';
    try {
      const msg = await docCloudUploadFile(targetSourceId, currentCloudDir, scanSourcePath);
      notify(msg);
    } catch (e) {
      notify(`上传云盘失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // =========================================================================
  // Sub-tab 2: OCR & 2D Table Recognition -> .xlsx / Native Table .docx
  // =========================================================================

  async function addOcrImages(): Promise<void> {
    const picked = await pickMultipleImagePaths('选择要识别文字、表格或票据字段的图片');
    if (picked.length === 0) return;
    const seen = new Set(ocrPaths);
    ocrPaths = [...ocrPaths, ...picked.filter((p) => !seen.has(p))];
    notify(`已加入 ${picked.length} 张图片，当前共 ${ocrPaths.length} 页`);
  }

  function removeOcrPath(idx: number): void {
    ocrPaths = ocrPaths.filter((_, i) => i !== idx);
  }

  async function runOcrTableExtract(): Promise<void> {
    if (ocrPaths.length === 0) {
      notify('请先添加至少 1 张需要识字或提取表格的图片', true);
      return;
    }
    busyMessage = `正在离线高精度识别 ${ocrPaths.length} 页文字、表格与证件票据字段…`;
    try {
      const res = await docOcrTableExtract(ocrPaths);
      ocrResult = res;
      editableOcrText = res.formattedText || res.rawText;
      recognizedFormulas = res.formulas ?? [];
      if (res.table && res.table.rows.length > 0) {
        const cols = Math.max(1, res.table.columnCount);
        editableTableRows = res.table.rows.map((r: string[]) =>
          Array.from({ length: cols }, (_, i) => r[i] ?? '')
        );
      } else {
        editableTableRows = [];
      }
      const formulaHint =
        recognizedFormulas.length > 0 ? `，识别 ${recognizedFormulas.length} 条公式` : '';
      const colHint = res.twoColumn ? '（双栏版式已自动按阅读序重排）' : '';
      notify(
        `识别完成：共 ${res.charCount} 字，提取 ${res.extractedFields.length} 项关键字段${formulaHint}${
          editableTableRows.length > 0 ? `，还原 ${editableTableRows.length}×${editableColCount} 表格` : ''
        }${colHint}`
      );
    } catch (e) {
      notify(`识字与表格提取失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  function updateTableCell(rowIdx: number, colIdx: number, value: string): void {
    editableTableRows = editableTableRows.map((row, ri) =>
      ri === rowIdx ? row.map((cell, ci) => (ci === colIdx ? value : cell)) : row
    );
  }

  function addEditableRow(): void {
    const cols = Math.max(2, editableColCount);
    editableTableRows = [...editableTableRows, Array.from({ length: cols }, () => '')];
  }

  function addEditableColumn(): void {
    if (editableTableRows.length === 0) {
      editableTableRows = [
        ['列 1', '列 2'],
        ['', ''],
      ];
      return;
    }
    editableTableRows = editableTableRows.map((r, ri) => [
      ...r,
      ri === 0 ? `列 ${r.length + 1}` : '',
    ]);
  }

  function removeEditableRow(rowIdx: number): void {
    editableTableRows = editableTableRows.filter((_, i) => i !== rowIdx);
  }

  async function copyPlainText(text: string, label: string): Promise<void> {
    if (!text.trim()) {
      notify(`当前没有可复制的${label}`, true);
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      notify(`已复制${label}到剪贴板`);
    } catch (e) {
      notify(`复制失败：${String(e)}`, true);
    }
  }

  async function exportRecognizedXlsx(): Promise<void> {
    const rows =
      editableTableRows.length > 0
        ? editableTableRows
        : editableOcrText
            .split('\n')
            .map((l) => l.trim())
            .filter(Boolean)
            .map((l) => [l]);
    if (rows.length === 0) {
      notify('当前没有可导出的表格数据', true);
      return;
    }
    const cleanSheet = xlsxSheetName.trim() || '识别表格';
    const target = await pickSaveFilePath(
      `${cleanSheet}_${timestampTag()}.xlsx`,
      'Excel 电子表格 (.xlsx)',
      ['xlsx']
    );
    if (!target) return;
    busyMessage = '正在生成标准 Excel 电子表格 (.xlsx)…';
    try {
      const colCount = rows.reduce((m, r) => Math.max(m, r.length), 1);
      const saved = await docExportXlsx(cleanSheet, { rows, columnCount: colCount }, target);
      notify(`已导出 Excel 表格：${saved}`);
    } catch (e) {
      notify(`导出 Excel 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportOcrNativeTableDocx(): Promise<void> {
    if (ocrPaths.length === 0) {
      notify('请先选择待识别图片', true);
      return;
    }
    const cleanName = xlsxSheetName.trim() || '识字表格归档';
    const target = await pickSaveFilePath(
      `${cleanName}_${timestampTag()}.docx`,
      'Word 文档 (.docx)',
      ['docx']
    );
    if (!target) return;
    busyMessage = '正在生成含原生可编辑表格的 Word 文档…';
    try {
      const saved = await docExportDocxRich(ocrPaths, cleanName, true, false, target);
      notify(`已导出原生表格 Word 文档：${saved}`);
    } catch (e) {
      notify(`导出 Word 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // =========================================================================
  // Sub-tab 3: PDF Full Toolkit & Multi-Image Batch Converter
  // =========================================================================

  async function pickPdfForToolkit(): Promise<void> {
    const picked = await pickLocalPdfPath('选择要处理的 PDF 文档');
    if (picked) {
      await loadPdfFile(picked);
    }
  }

  async function loadPdfFile(path: string): Promise<void> {
    pdfSourcePath = path;
    busyMessage = '正在检测 PDF 页数与安全状态…';
    try {
      const summary = await docPdfInspect(path);
      pdfSummary = summary;
      pdfSplitRange = summary.pageCount > 1 ? `1-${Math.min(2, summary.pageCount)}` : '1';
      notify(
        `已载入 PDF（共 ${summary.pageCount} 页${summary.encrypted ? ' · 已加密保护' : ''}）`
      );
    } catch (e) {
      pdfSummary = null;
      notify(`解析 PDF 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runPdfSplit(): Promise<void> {
    if (!pdfSourcePath) return;
    const stem = fileBaseName(pdfSourcePath).replace(/\.pdf$/i, '');
    const target = await pickSaveFilePath(`${stem}_拆分_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = '正在按页码范围拆分 PDF…';
    try {
      const saved = await docPdfSplit(pdfSourcePath, pdfSplitRange.trim(), target);
      notify(`已拆分并保存 PDF：${saved}`);
    } catch (e) {
      notify(`PDF 拆分失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function addMergePdfs(): Promise<void> {
    const picked = await pickMultiplePdfPaths('选择多份要合并的 PDF 文档');
    if (picked.length === 0) return;
    const seen = new Set(pdfMergePaths);
    pdfMergePaths = [...pdfMergePaths, ...picked.filter((p: string) => !seen.has(p))];
    notify(`已加入 ${picked.length} 份 PDF，待合并共 ${pdfMergePaths.length} 份`);
  }

  function moveMergePdf(idx: number, delta: number): void {
    const target = idx + delta;
    if (target < 0 || target >= pdfMergePaths.length) return;
    const next = [...pdfMergePaths];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    pdfMergePaths = next;
  }

  async function runPdfMerge(): Promise<void> {
    if (pdfMergePaths.length < 2) {
      notify('请至少添加 2 份 PDF 文档再合并', true);
      return;
    }
    const target = await pickSaveFilePath(`合并文档_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = `正在合并 ${pdfMergePaths.length} 份 PDF 文档…`;
    try {
      const saved = await docPdfMerge(pdfMergePaths, target);
      notify(`已合并并保存 PDF：${saved}`);
    } catch (e) {
      notify(`PDF 合并失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runPdfCompressWatermark(): Promise<void> {
    if (!pdfSourcePath) return;
    const stem = fileBaseName(pdfSourcePath).replace(/\.pdf$/i, '');
    const tag = pdfWatermarkText.trim() ? '压缩水印' : '压缩';
    const target = await pickSaveFilePath(`${stem}_${tag}_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = '正在执行 PDF 压缩与防盗水印处理…';
    try {
      const saved = await docPdfCompressWatermark(
        pdfSourcePath,
        pdfCompressQuality,
        pdfWatermarkText.trim(),
        target
      );
      notify(`已保存处理后的 PDF：${saved}`);
    } catch (e) {
      notify(`PDF 压缩加水印失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runPdfEncrypt(): Promise<void> {
    if (!pdfSourcePath) return;
    if (!pdfEncryptPwd.trim()) {
      notify('请输入要设置的 PDF 打开密码', true);
      return;
    }
    const stem = fileBaseName(pdfSourcePath).replace(/\.pdf$/i, '');
    const target = await pickSaveFilePath(`${stem}_加密_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = '正在为 PDF 添加 128 位标准打开密码保护…';
    try {
      const saved = await docPdfEncrypt(pdfSourcePath, pdfEncryptPwd.trim(), target);
      notify(`已保存加密保护 PDF：${saved}`);
    } catch (e) {
      notify(`PDF 加密失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runPdfUnlock(): Promise<void> {
    if (!pdfSourcePath) return;
    const stem = fileBaseName(pdfSourcePath).replace(/\.pdf$/i, '');
    const target = await pickSaveFilePath(`${stem}_已解锁_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = '正在验证密码并解除 PDF 加密限制…';
    try {
      const saved = await docPdfUnlock(pdfSourcePath, pdfUnlockPwd, target);
      notify(`已解锁并导出无密码 PDF：${saved}`);
    } catch (e) {
      notify(`PDF 解锁失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runPdfConvert(): Promise<void> {
    if (!pdfSourcePath) return;
    const stem = fileBaseName(pdfSourcePath).replace(/\.pdf$/i, '') || 'PDF文档';
    let target: string | null = null;
    if (pdfConvertFormat === 'images') {
      target = await pickDirectoryPath('选择导出 PDF 页面图片的目标文件夹');
    } else {
      const meta: Record<Exclude<PdfConvertFormat, 'images'>, { ext: string; name: string }> = {
        docx: { ext: 'docx', name: 'Word 文档 (.docx)' },
        xlsx: { ext: 'xlsx', name: 'Excel 表格 (.xlsx)' },
        pptx: { ext: 'pptx', name: 'PPT 演示文稿 (.pptx)' },
        markdown: { ext: 'md', name: 'Markdown 文档 (.md)' },
      };
      const cfg = meta[pdfConvertFormat];
      target = await pickSaveFilePath(`${stem}_${timestampTag()}.${cfg.ext}`, cfg.name, [cfg.ext]);
    }
    if (!target) return;

    busyMessage = `正在将 PDF 转换为 ${pdfConvertFormat.toUpperCase()}…`;
    try {
      const saved = await docPdfConvert(
        pdfSourcePath,
        pdfConvertFormat,
        pdfConvertFormat === 'pptx' || pdfConvertFormat === 'docx' ? pdfConvertLayout : null,
        target
      );
      notify(`转换完成：${saved}`);
    } catch (e) {
      notify(`PDF 转换失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // Multi-Image Batch Converter Logic
  async function addBatchImages(): Promise<void> {
    const picked = await pickMultipleImagePaths('选择要批量转换的多张扫描件或图片');
    if (picked.length === 0) return;
    const seen = new Set(batchPaths);
    batchPaths = [...batchPaths, ...picked.filter((p) => !seen.has(p))];
    notify(`已加入 ${picked.length} 张图片，当前共 ${batchPaths.length} 页`);
  }

  function moveBatchItem(index: number, delta: number): void {
    const target = index + delta;
    if (index < 0 || index >= batchPaths.length || target < 0 || target >= batchPaths.length) {
      return;
    }
    const next = [...batchPaths];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    batchPaths = next;
  }

  async function exportBatchDocx(): Promise<void> {
    if (batchPaths.length === 0) return;
    const cleanTitle = batchTitle.trim() || '扫描文档汇总';
    const target = await pickSaveFilePath(`${cleanTitle}_${timestampTag()}.docx`, 'Word 文档 (.docx)', ['docx']);
    if (!target) return;
    busyMessage = batchRunOcr
      ? `正在离线识别 ${batchPaths.length} 页正文与表格并封装可编辑 Word…`
      : `正在封装 ${batchPaths.length} 页图片到 Word 文档…`;
    try {
      const saved = await docExportDocxRich(
        batchPaths,
        cleanTitle,
        batchRunOcr,
        batchDocxIncludeImages,
        target
      );
      notify(`已导出可编辑 Word 文档：${saved}`);
    } catch (e) {
      notify(`导出 Word 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportBatchPptx(): Promise<void> {
    if (batchPaths.length === 0) return;
    const cleanTitle = batchTitle.trim() || '演示文稿';
    const target = await pickSaveFilePath(`${cleanTitle}_${timestampTag()}.pptx`, 'PPT 演示文稿 (.pptx)', ['pptx']);
    if (!target) return;
    busyMessage = `正在生成 ${batchPaths.length} 页可编辑 PPT 演示文稿…`;
    try {
      const saved = await docExportPptxRich(
        batchPaths,
        cleanTitle,
        batchPptxMode,
        batchRunOcr,
        target
      );
      notify(`已导出可编辑 PPT：${saved}`);
    } catch (e) {
      notify(`导出 PPT 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportBatchPdf(): Promise<void> {
    if (batchPaths.length === 0) return;
    const cleanTitle = batchTitle.trim() || '合成文档';
    const hasPwd = batchPdfPassword.trim().length > 0;
    const target = await pickSaveFilePath(
      `${cleanTitle}${hasPwd ? '_加密' : ''}_${timestampTag()}.pdf`,
      'PDF 文档 (.pdf)',
      ['pdf']
    );
    if (!target) return;
    busyMessage = hasPwd
      ? `正在生成密码保护的 ${batchPaths.length} 页 PDF…`
      : `正在合并生成 ${batchPaths.length} 页 PDF…`;
    try {
      const saved = await docExportEncryptedPdf(batchPaths, batchPdfPassword.trim(), target);
      notify(hasPwd ? `已导出加密保护 PDF：${saved}` : `已导出多页 PDF：${saved}`);
    } catch (e) {
      notify(`导出 PDF 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // =========================================================================
  // Sub-tab 4: ID Card 1:1 A4 Composer + Cloud Drive Document Library
  // =========================================================================

  async function pickIdCardSide(side: 'front' | 'back'): Promise<void> {
    const title = side === 'front' ? '选择证件正面 / 首页照片' : '选择证件反面 / 副页照片';
    const picked = await pickLocalImagePath(title);
    if (!picked) return;
    if (side === 'front') idFrontPath = picked;
    else idBackPath = picked;
    if (idFrontPath) await composeIdCardPreview();
  }

  async function composeIdCardPreview(): Promise<void> {
    if (!idFrontPath) {
      notify('请先选择证件正面照片', true);
      return;
    }
    busyMessage = '正在生成 1:1 标准 A4 拼版…';
    try {
      idResultFrame = await docComposeIdCardA4(
        idFrontPath,
        idBackPath.trim() ? idBackPath : null,
        idLayoutKind,
        idWatermark
      );
      notify('已更新 1:1 标准 A4 拼版预览');
    } catch (e) {
      notify(`证件拼版失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function selectIdTemplate(kind: IdCardLayoutKind): Promise<void> {
    idLayoutKind = kind;
    if (idFrontPath) await composeIdCardPreview();
  }

  function printIdCardA4(): void {
    if (!idResultFrame) return;
    window.print();
  }

  function applyQuickPresetDefaults(preset: MediaSourcePreset): void {
    newCloudPresetId = preset.id;
    newCloudName = preset.name.split('（')[0].trim();
    newCloudRoot = preset.rootPathDefault || '/';
    newCloudEndpoint =
      preset.id === 'aliyun_drive'
        ? 'https://openapi.alipan.com'
        : preset.id === 'baidu_netdisk'
          ? 'https://pan.baidu.com'
          : '';
    newCloudUser = '';
    newCloudSecret = '';
  }

  async function loadCloudDirectory(dirPath?: string, pushLabel?: string): Promise<void> {
    if (!activeCloudSourceId) return;
    const targetDir = dirPath ?? currentCloudDir;
    busyMessage = '正在加载云盘文档目录…';
    try {
      const list = await docCloudListDir(activeCloudSourceId, targetDir);
      cloudEntries = list;
      if (pushLabel) {
        cloudDirStack = [...cloudDirStack, { label: pushLabel, path: targetDir }];
      }
      notify(`已加载目录（共 ${list.length} 项）`);
    } catch (e) {
      notify(`读取云盘目录失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function selectCloudSource(sourceId: string): Promise<void> {
    activeCloudSourceId = sourceId;
    const src = docCloudSources.find((s) => s.id === sourceId);
    const root = src?.rootPath?.trim() || '/';
    cloudDirStack = [{ label: '根目录', path: root }];
    await loadCloudDirectory(root);
  }

  async function navigateCloudBreadcrumb(idx: number): Promise<void> {
    if (idx < 0 || idx >= cloudDirStack.length) return;
    cloudDirStack = cloudDirStack.slice(0, idx + 1);
    await loadCloudDirectory(cloudDirStack[idx].path);
  }

  async function openCloudEntry(entry: DocCloudEntry, action: 'scan' | 'ocr' | 'pdf' | 'download'): Promise<void> {
    if (entry.isDir) {
      await loadCloudDirectory(entry.path, entry.name);
      return;
    }
    if (!activeCloudSourceId) return;
    busyMessage = `正在从网盘下载「${entry.name}」…`;
    try {
      const localPath = await docCloudDownloadFile(activeCloudSourceId, entry.path, entry.name);
      if (action === 'scan') {
        subTab = 'scan';
        await loadScanSourceImage(localPath);
      } else if (action === 'ocr') {
        subTab = 'ocr';
        if (!ocrPaths.includes(localPath)) {
          ocrPaths = [...ocrPaths, localPath];
        }
        await runOcrTableExtract();
      } else if (action === 'pdf') {
        subTab = 'pdf';
        await loadPdfFile(localPath);
      } else {
        notify(`已下载到本地缓存：${localPath}`);
      }
    } catch (e) {
      notify(`下载云盘文档失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function uploadLocalDocToActiveCloud(): Promise<void> {
    if (!activeCloudSourceId) {
      notify('请先选择一个目标网盘或共享目录', true);
      return;
    }
    const localPath = await pickLocalDocumentPath('选择要上传至网盘的文档或扫描件');
    if (!localPath) return;
    busyMessage = `正在上传「${fileBaseName(localPath)}」至当前网盘目录…`;
    try {
      const msg = await docCloudUploadFile(activeCloudSourceId, currentCloudDir, localPath);
      notify(msg);
      await loadCloudDirectory(currentCloudDir);
    } catch (e) {
      notify(`上传网盘失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function saveQuickCloudSource(): Promise<void> {
    const preset = selectedQuickPreset;
    if (!preset) return;
    const cfg: MediaSourceConfig = {
      id: '',
      name: newCloudName.trim() || preset.name.split('（')[0].trim(),
      kind: preset.kind,
      presetId: preset.id,
      endpoint: newCloudEndpoint.trim(),
      rootPath: newCloudRoot.trim() || preset.rootPathDefault || '/',
      username: newCloudUser.trim(),
      hasSecret: Boolean(newCloudSecret.trim()),
      tmdbApiKeyConfigured: false,
      autoScrape: false,
      enabled: true,
      lastScannedAt: 0,
      itemCount: 0,
    };
    busyMessage = '正在保存云盘连接配置…';
    try {
      const updated = await saveMediaSource(cfg, newCloudSecret.trim() || undefined, false);
      cloudSources = updated;
      const added = updated[updated.length - 1];
      showQuickAddCloud = false;
      newCloudSecret = '';
      if (added) {
        activeCloudSourceId = added.id;
        cloudDirStack = [{ label: '根目录', path: added.rootPath || '/' }];
        notify(`已添加网盘连接「${added.name}」`);
        await loadCloudDirectory(added.rootPath || '/');
      }
    } catch (e) {
      notify(`保存网盘配置失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function testQuickCloudSource(): Promise<void> {
    const preset = selectedQuickPreset;
    if (!preset) return;
    const cfg: MediaSourceConfig = {
      id: '',
      name: newCloudName.trim() || preset.name,
      kind: preset.kind,
      presetId: preset.id,
      endpoint: newCloudEndpoint.trim(),
      rootPath: newCloudRoot.trim() || '/',
      username: newCloudUser.trim(),
      hasSecret: Boolean(newCloudSecret.trim()),
      tmdbApiKeyConfigured: false,
      autoScrape: false,
      enabled: true,
      lastScannedAt: 0,
      itemCount: 0,
    };
    busyMessage = '正在测试云盘连通性…';
    try {
      const msg = await testMediaSourceConnection(cfg, newCloudSecret.trim() || undefined);
      notify(msg);
    } catch (e) {
      notify(`连通测试未通过：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // =========================================================================
  // New Feature Handlers: Book Scan, Formula, Office->PDF, OAuth/Vault, Pro Tools
  // =========================================================================

  async function runBookScanProcess(): Promise<void> {
    if (!scanSourcePath) {
      notify('请先选择一张书籍双页或单页拍摄照片', true);
      return;
    }
    busyMessage = '正在执行书籍中缝识别拆页、书脊曲面展平与边缘手指擦除…';
    try {
      const res = await docBookScanProcess({
        filePath: scanSourcePath,
        splitSpread: bookSplitSpread,
        rightToLeft: bookRightToLeft,
        decurveSpine: bookDecurveSpine,
        eraseFingers: bookEraseFingers,
        filter: scanFilter,
      });
      bookScanResult = res;
      const fingerTip =
        res.erasedFingerPixels > 0 ? `，已擦除边缘手指区域` : '';
      notify(`书籍处理完成：已生成 ${res.pages.length} 页平整书页${fingerTip}`);
    } catch (e) {
      notify(`书籍拆页与展平失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runManualOrImageFormulaParse(): Promise<void> {
    const manual = manualFormulaInput.trim();
    if (!manual && ocrPaths.length === 0) {
      notify('请先输入公式表达式或添加含公式的图片', true);
      return;
    }
    busyMessage = '正在解析数学与化学公式结构并生成多格式代码…';
    try {
      const res = await docRecognizeFormulas(ocrPaths, manual || null);
      if (manual) {
        recognizedFormulas = [
          ...res.formulas,
          ...recognizedFormulas.filter((f) => !res.formulas.some((nf) => nf.rawText === f.rawText)),
        ];
      } else {
        recognizedFormulas = res.formulas;
      }
      if (res.formulas.length === 0) {
        notify('未识别到明显的数学或化学公式结构，请检查输入表达式', true);
      } else {
        notify(`已成功识别并转换 ${res.formulas.length} 条公式`);
      }
    } catch (e) {
      notify(`公式转换失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function pickOfficeFileForPdfConvert(): Promise<void> {
    const picked = await pickLocalDocumentPath('选择要转为 PDF 的 Word / Excel / PPT 文档');
    if (picked) {
      officeToPdfSourcePath = picked;
    }
  }

  async function runReverseOfficeToPdf(): Promise<void> {
    if (!officeToPdfSourcePath) {
      notify('请先选择一份 Word (.docx)、Excel (.xlsx) 或 PPT (.pptx) 文件', true);
      return;
    }
    const stem = fileBaseName(officeToPdfSourcePath).replace(/\.[^.]+$/, '') || '转换文档';
    const target = await pickSaveFilePath(`${stem}_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;
    busyMessage = '正在离线解析办公文档版式并排版导出为标准 PDF…';
    try {
      const saved = await docOfficeToPdf(officeToPdfSourcePath, target);
      notify(`已将办公文档转换为标准 PDF：${saved}`);
    } catch (e) {
      notify(`办公文档转 PDF 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function runCloudOauthBrowserLogin(targetSourceId?: string, providerHint?: string): Promise<void> {
    if (!oauthClientId.trim()) {
      notify('请先填写网盘开放平台应用 Client ID', true);
      return;
    }
    const sid = targetSourceId ?? activeCloudSourceId;
    const activeSrc = docCloudSources.find((s) => s.id === sid);
    const provider = providerHint ?? activeSrc?.kind ?? selectedQuickPreset?.kind ?? 'aliyun_drive';
    busyMessage = '已唤起系统浏览器进行安全授权，请在浏览器页面确认同意…';
    try {
      const res = await docCloudOauthAuthorize({
        sourceId: sid,
        provider,
        clientId: oauthClientId.trim(),
        clientSecret: oauthClientSecret.trim() || null,
        timeoutSec: 180,
      });
      await refreshCloudSources();
      notify(res.message);
      if (sid) {
        await loadCloudDirectory(currentCloudDir);
      }
    } catch (e) {
      notify(`网页授权未完成：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function chooseLocalVaultDir(): Promise<void> {
    const dir = await pickDirectoryPath('选择本地扫描文档同步目录', vaultLocalDir || undefined);
    if (dir) {
      vaultLocalDir = dir;
    }
  }

  async function runBidirectionalVaultSync(): Promise<void> {
    if (!activeCloudSourceId) {
      notify('请先选择或接入一个目标云盘', true);
      return;
    }
    busyMessage = '正在双向比对本地与云端 /PinShot-DocVault 文档保险箱并增量同步…';
    try {
      const rep = await docCloudSyncVault(activeCloudSourceId, vaultLocalDir.trim() || null);
      vaultSyncReport = rep;
      notify(
        `文档保险箱双向同步完成：上传 ${rep.uploadedCount} 份 · 下载 ${rep.downloadedCount} 份 · 已一致 ${rep.skippedCount} 份`
      );
    } catch (e) {
      notify(`双向同步文档保险箱失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // Pro Tool 1: Batch Invoice Reimbursement .xlsx
  async function addInvoiceFiles(): Promise<void> {
    const picked = await pickMultipleDocumentPaths('批量选择电子发票（PDF / OFD / 发票照片）', [
      'pdf',
      'ofd',
      'jpg',
      'jpeg',
      'png',
      'webp',
      'heic',
      'bmp',
      'tif',
      'tiff',
    ]);
    if (picked.length === 0) return;
    const seen = new Set(invoicePaths);
    invoicePaths = [...invoicePaths, ...picked.filter((p) => !seen.has(p))];
    notify(`已加入 ${picked.length} 张发票，当前共 ${invoicePaths.length} 张`);
  }

  async function runBatchInvoiceParse(exportXlsx: boolean): Promise<void> {
    if (invoicePaths.length === 0) {
      notify('请先添加至少 1 张电子发票（PDF / OFD / 图片）', true);
      return;
    }
    let target: string | null = null;
    if (exportXlsx) {
      target = await pickSaveFilePath(
        `财务电子发票报销汇总表_${timestampTag()}.xlsx`,
        'Excel 电子表格 (.xlsx)',
        ['xlsx']
      );
      if (!target) return;
    }
    busyMessage = exportXlsx
      ? `正在核验 ${invoicePaths.length} 张发票税额勾稽与查重并生成报销汇总表…`
      : `正在批量解析并核验 ${invoicePaths.length} 张电子发票…`;
    try {
      const rep = await docBatchInvoicesToXlsx(invoicePaths, target);
      invoiceReport = rep;
      if (rep.savedPath) {
        notify(`已导出财务报销汇总表：${rep.savedPath}`);
      } else {
        notify(
          `解析完成：共 ${rep.items.length} 张发票，价税合计 ¥${rep.sumTotal.toFixed(2)}${
            rep.anomalyCount > 0 ? `（发现 ${rep.anomalyCount} 项重复或勾稽异常）` : '（全部核验通过）'
          }`
        );
      }
    } catch (e) {
      notify(`批量发票解析失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // Pro Tool 2: Contract Anti-Tamper Diff
  async function pickContractSide(side: 'left' | 'right'): Promise<void> {
    const title = side === 'left' ? '选择基准原版合同（PDF / Word / 图片）' : '选择待核验签署版合同';
    const picked = await pickLocalDocumentPath(title);
    if (!picked) return;
    if (side === 'left') contractLeftPath = picked;
    else contractRightPath = picked;
  }

  async function runContractComparison(exportReport: boolean): Promise<void> {
    if (!contractLeftPath || !contractRightPath) {
      notify('请先分别选择「基准原版合同」与「待核验版本合同」', true);
      return;
    }
    let target: string | null = null;
    if (exportReport) {
      const fmtLabels: Record<'html' | 'docx' | 'pdf', string> = {
        html: '可视化网页比对报告 (.html)',
        docx: 'Word 比对报告 (.docx)',
        pdf: '标准 PDF 比对报告 (.pdf)',
      };
      target = await pickSaveFilePath(
        `合同防篡改比对报告_${timestampTag()}.${contractExportFmt}`,
        fmtLabels[contractExportFmt],
        [contractExportFmt]
      );
      if (!target) return;
    }
    busyMessage = '正在提取双版本合同全文并执行逐字防篡改比对…';
    try {
      const rep = await docCompareContracts({
        leftPath: contractLeftPath,
        rightPath: contractRightPath,
        exportFormat: exportReport ? contractExportFmt : null,
        targetPath: target,
      });
      contractDiffReport = rep;
      if (rep.savedReportPath) {
        notify(`已导出合同比对报告：${rep.savedReportPath}`);
      } else {
        notify(
          `比对完成：文本一致度 ${rep.similarityScore}%，修改 ${rep.modifiedCount} 处 · 新增 ${rep.addedCount} 处 · 删减 ${rep.removedCount} 处`
        );
      }
    } catch (e) {
      notify(`合同比对失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // Pro Tool 3: AI Object Counter
  async function pickCountObjectImage(): Promise<void> {
    const picked = await pickLocalImagePath('选择要自动计数的钢管 / 原木 / 药片 / 零件照片');
    if (picked) {
      countImagePath = picked;
      await runObjectAutoCount();
    }
  }

  async function runObjectAutoCount(): Promise<void> {
    if (!countImagePath) {
      notify('请先选择需要计数的物品照片', true);
      return;
    }
    busyMessage = '正在多尺度检测圆形/颗粒目标并自动编号计数…';
    try {
      const res = await docAutoCountObjects(countImagePath, countPreset, countSensitivity);
      countResult = res;
      countMarkers = res.markers;
      notify(`自动计数完成：共识别到 ${res.totalCount} 个目标（点击画面可手动增删校准）`);
    } catch (e) {
      notify(`自动计数失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function onCountStageClick(e: MouseEvent): Promise<void> {
    if (!countImagePath || !countStageEl) return;
    const imgEl = countStageEl.querySelector('img');
    if (!imgEl) return;
    const rect = imgEl.getBoundingClientRect();
    if (rect.width < 10 || rect.height < 10) return;
    const nx = (e.clientX - rect.left) / rect.width;
    const ny = (e.clientY - rect.top) / rect.height;
    if (nx < 0 || nx > 1 || ny < 0 || ny > 1) return;

    // Check if clicking an existing marker -> remove it; otherwise add manual marker
    const avgRadius =
      countMarkers.length > 0
        ? countMarkers.reduce((s, m) => s + m.radius, 0) / countMarkers.length
        : 0.035;
    const hitIdx = countMarkers.findIndex(
      (m) => Math.hypot(m.x - nx, m.y - ny) <= Math.max(0.022, m.radius * 1.15)
    );

    let nextMarkers: CountedObjectMarker[];
    if (hitIdx >= 0) {
      nextMarkers = countMarkers
        .filter((_, idx) => idx !== hitIdx)
        .map((m, idx) => ({ ...m, id: idx + 1 }));
    } else {
      nextMarkers = [
        ...countMarkers,
        {
          id: countMarkers.length + 1,
          x: nx,
          y: ny,
          radius: avgRadius,
          confidence: 1,
          manual: true,
        },
      ];
    }
    countMarkers = nextMarkers;
    try {
      countResult = await docSaveCountedProofImage(countImagePath, nextMarkers, null);
    } catch {
      // Keep local reactive count even if preview refresh fails
    }
  }

  async function exportCountedProof(): Promise<void> {
    if (!countImagePath || countMarkers.length === 0) return;
    const stem = fileBaseName(countImagePath).replace(/\.[^.]+$/, '') || '计数结果';
    const target = await pickSaveFilePath(
      `${stem}_共${countMarkers.length}个_${timestampTag()}.png`,
      'PNG 计数凭证图片 (.png)',
      ['png']
    );
    if (!target) return;
    busyMessage = '正在生成高清编号计数凭证图…';
    try {
      const res = await docSaveCountedProofImage(countImagePath, countMarkers, target);
      countResult = res;
      notify(`已保存计数凭证图（共 ${res.totalCount} 个）：${target}`);
    } catch (e) {
      notify(`保存计数凭证图失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // Pro Tool 4: Business Card -> .vcf
  async function pickBusinessCardPhoto(): Promise<void> {
    const picked = await pickLocalImagePath('选择名片照片');
    if (!picked) return;
    bcardImagePath = picked;
    busyMessage = '正在离线识别名片姓名、职务、公司与联系方式…';
    try {
      const res = await docBusinessCardToVcf({
        filePath: picked,
        overrideFields: null,
        targetPath: null,
      });
      bcardFields = res.fields;
      bcardVcfPreview = res.vcfContent;
      notify(`已提取名片联系人：${res.fields.fullName || '可手动核对补充后导出'}`);
    } catch (e) {
      notify(`名片识别失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportBusinessCardVcf(): Promise<void> {
    const nameLabel = bcardFields.fullName.trim() || '名片联系人';
    const target = await pickSaveFilePath(
      `${nameLabel}_${timestampTag()}.vcf`,
      '通讯录名片文件 (.vcf)',
      ['vcf']
    );
    if (!target) return;
    busyMessage = '正在导出标准通讯录名片档 (.vcf)…';
    try {
      const res = await docBusinessCardToVcf({
        filePath: bcardImagePath || null,
        overrideFields: bcardFields,
        targetPath: target,
      });
      bcardVcfPreview = res.vcfContent;
      notify(`已导出通讯录名片文件：${res.savedPath}`);
    } catch (e) {
      notify(`导出名片文件失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }
</script>

<div class="doc-studio-root" class:drag-over={dragOver}>
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">
        <Icon name="scan-text" size={20} />
        <span>文档扫描、识字表格与 PDF 工具箱</span>
      </h2>
      <p class="studio-header-sub">
        智能寻边去阴影、试卷去手写与手写电子签名、二维表格转 Excel、PDF 全能拆分合并加解密与多格式互转，并直连主流网盘与局域网文档库。
      </p>
    </div>

    <div class="studio-header-actions doc-subtabs" role="tablist" aria-label="文档工作台五大功能分区">
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'scan'}
        aria-label="切换到文档扫描"
        class={`btn btn-sm ${subTab === 'scan' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'scan')}
      >
        <Icon name="sparkles" size={14} />
        <span>文档扫描</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'ocr'}
        aria-label="切换到识字与公式表格"
        class={`btn btn-sm ${subTab === 'ocr' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'ocr')}
      >
        <Icon name="file-text" size={14} />
        <span>识字与公式</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'pdf'}
        aria-label="切换到 PDF 工具箱"
        class={`btn btn-sm ${subTab === 'pdf' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'pdf')}
      >
        <Icon name="layers" size={14} />
        <span>PDF 工具箱</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'protools'}
        aria-label="切换到专项工具"
        class={`btn btn-sm ${subTab === 'protools' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'protools')}
      >
        <Icon name="zap" size={14} />
        <span>专项工具</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'idcloud'}
        aria-label="切换到证件与网盘"
        class={`btn btn-sm ${subTab === 'idcloud' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => {
          subTab = 'idcloud';
          void refreshCloudSources();
        }}
      >
        <Icon name="cloud" size={14} />
        <span>证件与网盘</span>
      </button>
    </div>
  </header>

  {#if busyMessage}
    <div class="status-bar status-busy" role="status" aria-live="polite">
      <Icon name="loader" size={15} />
      <span>{busyMessage}</span>
    </div>
  {:else if errorText}
    <div class="status-bar status-danger" role="alert">
      <Icon name="alert-triangle" size={15} />
      <span class="status-msg">{errorText}</span>
      <button
        type="button"
        class="btn-icon"
        aria-label="关闭错误提示"
        onclick={() => (errorText = '')}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {:else if statusText}
    <div class="status-bar status-ok" role="status" aria-live="polite">
      <Icon name="check" size={15} />
      <span class="status-msg">{statusText}</span>
      <button
        type="button"
        class="btn-icon"
        aria-label="关闭状态提示"
        onclick={() => (statusText = '')}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 1: 文档扫描（自动寻边/透视/8滤镜/电子手写签名/防盗水印/直出与上传） -->
  <!-- ======================================================================= -->
  {#if subTab === 'scan'}
    <section class="doc-panel-stack">
      <div class="card toolbar-card">
        <div class="toolbar-row">
          <button
            type="button"
            class="btn btn-primary"
            aria-label="选择本地文档或试卷照片"
            onclick={pickScanImage}
          >
            <Icon name="folder" size={15} />
            <span>{scanSourcePath ? '更换照片' : '选择文档 / 试卷照片'}</span>
          </button>

          {#if scanSourcePath}
            <span class="file-chip mono" title={scanSourcePath}>
              <Icon name="image" size={13} />
              <span>{fileBaseName(scanSourcePath)}</span>
            </span>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="重新自动寻边"
              onclick={reDetectQuad}
            >
              <Icon name="refresh" size={13} />
              <span>自动寻边</span>
            </button>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="恢复全图范围"
              onclick={resetFullQuad}
            >
              <Icon name="maximize" size={13} />
              <span>恢复全图</span>
            </button>

            <button
              type="button"
              class={`btn btn-sm ${scanSignatureStrokes.length > 0 ? 'btn-soft' : 'btn-secondary'}`}
              aria-label="打开电子手写签名板"
              onclick={openSignModal}
            >
              <Icon name="edit" size={13} />
              <span>{scanSignatureStrokes.length > 0 ? '追加手写签名' : '电子手写签名'}</span>
            </button>

            <button
              type="button"
              class={`btn btn-sm ${showBookModePanel ? 'btn-soft' : 'btn-secondary'}`}
              aria-label="展开拍书双页拆页与曲面展平模式"
              onclick={() => (showBookModePanel = !showBookModePanel)}
            >
              <Icon name="book-open" size={13} />
              <span>拍书拆页展平</span>
            </button>

            {#if scanSignatureStrokes.length > 0}
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                aria-label="清除当前手写签名"
                onclick={clearScanSignature}
              >
                <Icon name="trash" size={13} />
                <span>清除签名</span>
              </button>
            {/if}

            <div class="view-mode-group" role="group" aria-label="预览视图模式">
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'split' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="并排对比原图调边与扫描成片"
                onclick={() => (scanViewMode = 'split')}
              >
                并排对比
              </button>
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'quad' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="仅查看原图四角调边"
                onclick={() => (scanViewMode = 'quad')}
              >
                四角调边
              </button>
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'result' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="仅查看扫描增强结果"
                onclick={() => (scanViewMode = 'result')}
              >
                成片预览
              </button>
            </div>
          {/if}
        </div>

        <div class="filter-section">
          <div class="filter-label-row">
            <span class="filter-heading">
              <Icon name="sliders" size={14} />
              <span>8 种文档增强与试卷去手写滤镜</span>
            </span>
            <span class="filter-hint">{activeFilterMeta.hint}</span>
          </div>
          <div class="filter-pills" role="radiogroup" aria-label="文档扫描滤镜选择">
            {#each SCAN_FILTERS as flt (flt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={scanFilter === flt.id}
                aria-label={`应用滤镜 ${flt.label}`}
                class={`filter-pill ${scanFilter === flt.id ? 'active' : ''}`}
                onclick={() => selectScanFilter(flt.id)}
              >
                {flt.label}
              </button>
            {/each}
          </div>
        </div>

        {#if scanSourcePath && showBookModePanel}
          <div class="inline-wm-bar book-mode-bar">
            <Icon name="book-open" size={14} />
            <strong>拍书模式：</strong>
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={bookSplitSpread} />
              <span>双页中缝自动拆页</span>
            </label>
            {#if bookSplitSpread}
              <label class="checkbox-row">
                <input type="checkbox" bind:checked={bookRightToLeft} />
                <span>古籍竖排右翻页序</span>
              </label>
            {/if}
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={bookDecurveSpine} />
              <span>书脊曲面拉直与去阴影</span>
            </label>
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={bookEraseFingers} />
              <span>边缘按压手指智能擦除</span>
            </label>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="立即执行书籍拆页与曲面展平"
              disabled={Boolean(busyMessage)}
              onclick={runBookScanProcess}
            >
              <Icon name="sparkles" size={13} />
              <span>执行拆页展平</span>
            </button>
          </div>
        {/if}

        {#if bookScanResult && bookScanResult.pages.length > 0}
          <div class="book-pages-grid">
            {#each bookScanResult.pages as bp (bp.frameId)}
              <div class="card stage-card">
                <div class="stage-card-head">
                  <strong>{bp.label}</strong>
                  <div class="batch-head-actions">
                    <span class="stage-meta mono">{bp.width} × {bp.height} px</span>
                    <button
                      type="button"
                      class="btn btn-secondary btn-sm"
                      onclick={() => copyFrameResult({ frameId: bp.frameId, width: bp.width, height: bp.height })}
                    >
                      复制
                    </button>
                    <button
                      type="button"
                      class="btn btn-primary btn-sm"
                      onclick={() => saveFrameAs({ frameId: bp.frameId, width: bp.width, height: bp.height }, 'png', 'PinShot_Book')}
                    >
                      保存 PNG
                    </button>
                    <button
                      type="button"
                      class="btn btn-soft btn-sm"
                      onclick={() => saveFrameAs({ frameId: bp.frameId, width: bp.width, height: bp.height }, 'pdf', 'PinShot_Book')}
                    >
                      保存 PDF
                    </button>
                  </div>
                </div>
                <div class="result-stage">
                  <img src={frameUrl(bp.frameId)} alt={bp.label} class="stage-image" draggable="false" />
                </div>
              </div>
            {/each}
          </div>
        {/if}

        {#if scanSourcePath}
          <div class="inline-wm-bar">
            <label class="field-label" for="doc-scan-wm">防盗斜向水印：</label>
            <input
              id="doc-scan-wm"
              type="text"
              class="studio-input studio-input-sm"
              placeholder="留空不加水印，例如：内部核验专用"
              bind:value={scanWatermarkText}
            />
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="应用防盗水印到扫描成片"
              onclick={applyScanEnhancement}
            >
              应用水印
            </button>
            {#each WATERMARK_PRESETS.slice(0, 2) as preset (preset)}
              <button
                type="button"
                class="preset-chip"
                aria-label={`应用预设水印 ${preset}`}
                onclick={() => {
                  scanWatermarkText = preset;
                  void applyScanEnhancement();
                }}
              >
                {preset}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      {#if !scanSourcePath}
        <div class="card empty-dropzone">
          <div class="empty-icon-wrap">
            <Icon name="scan-text" size={32} />
          </div>
          <h3>拖入或选择纸质文档、合同、发票或试卷照片</h3>
          <p>
            自动识别四角纸张边界并透视拉直；内置「试卷去手写」与「仅去蓝红笔迹」还原空白打印题面，支持电子手写签字与防盗水印，并可一键导出可编辑 Word / PPT / 加密 PDF 或直接归档至网盘。
          </p>
          <button
            type="button"
            class="btn btn-primary"
            aria-label="立即挑选图片开始扫描"
            onclick={pickScanImage}
          >
            <Icon name="folder" size={15} />
            <span>选择照片开始扫描</span>
          </button>
        </div>
      {:else}
        <div class={`preview-grid ${scanViewMode === 'split' ? 'split' : 'single'}`}>
          {#if scanViewMode === 'split' || scanViewMode === 'quad'}
            <div class="card stage-card">
              <div class="stage-card-head">
                <strong>原图与四角透视调边</strong>
                <span class="stage-meta">拖动四个蓝色角点微调文档边界</span>
              </div>
              <div
                class="quad-stage"
                role="region"
                aria-label="文档边界四角微调画布"
                bind:this={quadStageEl}
                onpointermove={moveCornerDrag}
                onpointerup={endCornerDrag}
                onpointercancel={endCornerDrag}
              >
                {#if scanOrigFrame}
                  <img
                    bind:this={quadImgEl}
                    src={frameUrl(scanOrigFrame.frameId)}
                    alt="待扫描文档原图"
                    class="stage-image"
                    draggable="false"
                    onload={updateQuadImageBounds}
                  />
                  <svg class="quad-svg" aria-hidden="true">
                    <polygon points={quadPolygonPoints} class="quad-poly" />
                  </svg>
                  {#each (['tl', 'tr', 'br', 'bl'] as const) as corner (corner)}
                    {@const pt = scanQuad[corner]}
                    <button
                      type="button"
                      class={`quad-handle ${draggingCorner === corner ? 'dragging' : ''}`}
                      style={`left:${imgBox.left + pt.x * imgBox.width}px;top:${imgBox.top + pt.y * imgBox.height}px;`}
                      aria-label={`拖动${corner === 'tl' ? '左上' : corner === 'tr' ? '右上' : corner === 'br' ? '右下' : '左下'}角点`}
                      onpointerdown={(e) => startCornerDrag(corner, e)}
                    ></button>
                  {/each}
                {/if}
              </div>
            </div>
          {/if}

          {#if scanViewMode === 'split' || scanViewMode === 'result'}
            <div class="card stage-card">
              <div class="stage-card-head">
                <strong>增强成片 · {activeFilterMeta.label}</strong>
                {#if scanResultFrame}
                  <span class="stage-meta mono">{scanResultFrame.width} × {scanResultFrame.height} px</span>
                {/if}
              </div>
              <div class="result-stage">
                {#if scanResultFrame}
                  <img
                    src={frameUrl(scanResultFrame.frameId)}
                    alt="文档扫描增强成片预览"
                    class="stage-image"
                    draggable="false"
                  />
                {:else}
                  <span class="stage-meta">等待生成预览…</span>
                {/if}
              </div>
            </div>
          {/if}
        </div>

        {#if scanResultFrame}
          <div class="card export-bar-card">
            <div class="export-bar-top">
              <div class="export-actions-row">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="复制扫描成片到剪贴板"
                  onclick={() => copyFrameResult(scanResultFrame)}
                >
                  <Icon name="copy" size={14} />
                  <span>复制图片</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="将扫描成片贴图置顶"
                  onclick={() => pinFrameResult(scanResultFrame)}
                >
                  <Icon name="pin" size={14} />
                  <span>贴图置顶</span>
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="保存扫描成片为 PNG 图片"
                  onclick={() => saveFrameAs(scanResultFrame, 'png', 'PinShot_Scan')}
                >
                  <Icon name="save" size={14} />
                  <span>保存 PNG</span>
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="保存扫描成片为 PDF 文档"
                  onclick={() => saveFrameAs(scanResultFrame, 'pdf', 'PinShot_Scan', scanPdfPassword)}
                >
                  <Icon name="file-text" size={14} />
                  <span>{scanPdfPassword.trim() ? '保存加密 PDF' : '保存 PDF'}</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="导出为可编辑 Word 文档"
                  onclick={() => exportScanAsEditableOffice('docx')}
                >
                  <Icon name="download" size={14} />
                  <span>可编辑 Word</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="导出为可编辑 PPT 演示文稿"
                  onclick={() => exportScanAsEditableOffice('pptx')}
                >
                  <Icon name="layers" size={14} />
                  <span>可编辑 PPT</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="一键上传扫描原件至网盘"
                  onclick={uploadScanResultToCloud}
                >
                  <Icon name="upload" size={14} />
                  <span>上传网盘</span>
                </button>
              </div>

              <div class="pwd-inline-field">
                <select
                  class="studio-select studio-select-sm"
                  aria-label="PPT 导出排版模式"
                  bind:value={scanPptxMode}
                >
                  {#each PPTX_MODES as pm (pm.id)}
                    <option value={pm.id}>{pm.label}</option>
                  {/each}
                </select>
                <Icon name="lock" size={14} />
                <input
                  type={showScanPwd ? 'text' : 'password'}
                  class="studio-input studio-input-sm"
                  placeholder="可选：PDF 打开密码"
                  aria-label="可选 PDF 打开密码"
                  bind:value={scanPdfPassword}
                />
                <button
                  type="button"
                  class="btn-icon"
                  aria-label={showScanPwd ? '隐藏密码' : '显示密码'}
                  onclick={() => (showScanPwd = !showScanPwd)}
                >
                  <Icon name={showScanPwd ? 'eye-off' : 'eye'} size={14} />
                </button>
              </div>
            </div>
          </div>
        {/if}
      {/if}
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 2: 识字表格（批量识字、二维表格编辑、票据字段卡片、导出 .xlsx/.docx） -->
  <!-- ======================================================================= -->
  {#if subTab === 'ocr'}
    <section class="doc-panel-stack">
      <div class="card toolbar-card">
        <div class="toolbar-row">
          <button
            type="button"
            class="btn btn-primary"
            aria-label="添加待识字与提取表格的图片"
            onclick={addOcrImages}
          >
            <Icon name="plus" size={15} />
            <span>添加识字图片</span>
          </button>

          <button
            type="button"
            class="btn btn-soft"
            aria-label="开始高精度识字与表格提取"
            disabled={ocrPaths.length === 0 || Boolean(busyMessage)}
            onclick={runOcrTableExtract}
          >
            <Icon name="sparkles" size={14} />
            <span>开始识字与表格提取（{ocrPaths.length} 页）</span>
          </button>

          {#if ocrPaths.length > 0}
            <button
              type="button"
              class="btn btn-danger btn-sm"
              aria-label="清空已选识字图片"
              onclick={() => {
                ocrPaths = [];
                ocrResult = null;
                editableTableRows = [];
                editableOcrText = '';
              }}
            >
              <Icon name="trash" size={13} />
              <span>清空</span>
            </button>
          {/if}

          <div class="toolbar-spacer"></div>

          <input
            type="text"
            class="studio-input studio-input-sm"
            placeholder="工作表名称（如：报销明细）"
            aria-label="Excel 工作表名称"
            bind:value={xlsxSheetName}
          />
          <button
            type="button"
            class="btn btn-primary btn-sm"
            aria-label="导出为 Excel 电子表格"
            disabled={(editableTableRows.length === 0 && !editableOcrText.trim()) || Boolean(busyMessage)}
            onclick={exportRecognizedXlsx}
          >
            <Icon name="download" size={13} />
            <span>导出 Excel (.xlsx)</span>
          </button>
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            aria-label="导出为含原生表格的 Word 文档"
            disabled={ocrPaths.length === 0 || Boolean(busyMessage)}
            onclick={exportOcrNativeTableDocx}
          >
            <Icon name="file-text" size={13} />
            <span>导出原生表格 Word</span>
          </button>
        </div>

        {#if ocrPaths.length > 0}
          <div class="chip-list">
            {#each ocrPaths as p, idx (p)}
              <span class="file-chip mono" title={p}>
                <span>P{idx + 1} · {fileBaseName(p)}</span>
                <button
                  type="button"
                  class="chip-x"
                  aria-label={`移除第 ${idx + 1} 张识字图片`}
                  onclick={() => removeOcrPath(idx)}
                >
                  <Icon name="x" size={11} />
                </button>
              </span>
            {/each}
          </div>
        {/if}
      </div>

      {#if !ocrResult && editableTableRows.length === 0 && recognizedFormulas.length === 0}
        <div class="card empty-dropzone">
          <div class="empty-icon-wrap">
            <Icon name="file-text" size={32} />
          </div>
          <h3>批量图片高精度识字、数学化学公式转 LaTeX / Word &amp; 合并单元格表格转 Excel</h3>
          <p>
            拖入或添加教材试卷、科研论文、财务报表或电子发票照片：自动识别上下分式、根号、积分求和、化学方程式并一键复制 LaTeX / MathML / Word 原生公式；自动还原含跨行跨列合并单元格的表格与双栏阅读顺序。
          </p>
          <div class="formula-quick-row">
            <input
              type="text"
              class="studio-input"
              placeholder="也可直接输入公式体验转换，如：∫_0^π sin(θ) dθ = 2 或 SO4^2- + 2H+ ⇌ H2SO4"
              aria-label="输入数学或化学公式快速转换"
              bind:value={manualFormulaInput}
            />
            <button
              type="button"
              class="btn btn-soft btn-sm"
              onclick={runManualOrImageFormulaParse}
            >
              转换公式
            </button>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="选择图片开始识字提取"
              onclick={addOcrImages}
            >
              <Icon name="plus" size={14} />
              <span>添加图片提取</span>
            </button>
          </div>
        </div>
      {:else}
        <!-- Math & Chemistry Formula Recognition Panel -->
        <div class="card sub-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="sparkles" size={15} /></span>
              <span>数学与化学公式识别（LaTeX / 标准网页公式 / Word 原生可编辑公式）</span>
              <span class="studio-count-pill">{recognizedFormulas.length} 条</span>
            </h3>
            <div class="batch-head-actions">
              <input
                type="text"
                class="studio-input studio-input-sm"
                placeholder="输入或微调公式，如 √(a^2+b^2)/2a"
                aria-label="输入或微调公式表达式"
                bind:value={manualFormulaInput}
              />
              <button
                type="button"
                class="btn btn-soft btn-sm"
                onclick={runManualOrImageFormulaParse}
              >
                识别转换公式
              </button>
            </div>
          </div>

          {#if recognizedFormulas.length === 0}
            <p class="field-hint">当前页面未检出独立数学/化学公式，可在右上角输入框粘贴或输入公式即时生成 LaTeX 与 Word 原生公式。</p>
          {:else}
            <div class="formula-list">
              {#each recognizedFormulas as fm (fm.id + fm.rawText)}
                <div class="formula-card">
                  <div class="formula-card-top">
                    <span class="field-cat-tag">{fm.kind === 'chemistry' ? '化学方程式' : '数学公式'}</span>
                    <code class="mono formula-latex-code">{fm.latex}</code>
                    <div class="batch-head-actions">
                      <button
                        type="button"
                        class="btn btn-primary btn-sm"
                        onclick={() => copyPlainText(fm.latex, 'LaTeX 公式')}
                      >
                        复制 LaTeX
                      </button>
                      <button
                        type="button"
                        class="btn btn-secondary btn-sm"
                        onclick={() => copyPlainText(fm.mathml, '标准 MathML 公式')}
                      >
                        复制 MathML
                      </button>
                      <button
                        type="button"
                        class="btn btn-soft btn-sm"
                        onclick={() => copyPlainText(fm.omml, 'Word 原生公式代码')}
                      >
                        复制 Word 公式
                      </button>
                    </div>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
        {#if ocrResult && ocrResult.extractedFields.length > 0}
          <div class="card sub-card">
            <div class="studio-section-head">
              <h3 class="studio-section-title">
                <span class="sec-icon"><Icon name="shield-check" size={15} /></span>
                <span>证件与发票关键字段提取</span>
                <span class="studio-count-pill">{ocrResult.extractedFields.length} 项</span>
              </h3>
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                aria-label="复制全部提取的关键字段"
                onclick={() =>
                  copyPlainText(
                    (ocrResult?.extractedFields ?? [])
                      .map((f) => `${f.label}：${f.value}`)
                      .join('\n'),
                    '全部关键字段'
                  )}
              >
                <Icon name="copy" size={13} />
                <span>复制全部字段</span>
              </button>
            </div>
            <div class="fields-grid">
              {#each ocrResult.extractedFields as field (field.id)}
                <div class="field-card">
                  <div class="field-card-top">
                    <span class="field-cat-tag">{field.category}</span>
                    <strong class="field-card-label">{field.label}</strong>
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`复制字段 ${field.label}`}
                      onclick={() => copyPlainText(field.value, field.label)}
                    >
                      <Icon name="copy" size={12} />
                    </button>
                  </div>
                  <div class="field-card-val mono">{field.value}</div>
                </div>
              {/each}
            </div>
          </div>
        {/if}

        <div class="ocr-workspace-grid">
          <div class="card sub-card">
            <div class="studio-section-head">
              <h3 class="studio-section-title">
                <span class="sec-icon"><Icon name="grid" size={15} /></span>
                <span>二维表格预览与在线编辑</span>
                <span class="studio-count-pill">
                  {editableTableRows.length} 行 × {editableColCount} 列
                </span>
              </h3>
              <div class="batch-head-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="新增一行"
                  onclick={addEditableRow}
                >
                  <Icon name="plus" size={12} />
                  <span>加行</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="新增一列"
                  onclick={addEditableColumn}
                >
                  <Icon name="plus" size={12} />
                  <span>加列</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="复制 Markdown 表格"
                  disabled={editableTableRows.length === 0}
                  onclick={() => copyPlainText(liveTableMarkdown, 'Markdown 表格')}
                >
                  <Icon name="copy" size={12} />
                  <span>Markdown</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="复制 CSV 表格数据"
                  disabled={editableTableRows.length === 0}
                  onclick={() => copyPlainText(liveTableCsv, 'CSV 表格')}
                >
                  <Icon name="copy" size={12} />
                  <span>CSV</span>
                </button>
              </div>
            </div>

            {#if editableTableRows.length === 0}
              <div class="batch-empty">
                <Icon name="grid" size={24} />
                <p>本次识别未检测到明显多列表格结构，可点击右上角「加行 / 加列」手动建表，或直接导出右侧识别正文。</p>
              </div>
            {:else}
              <div class="table-scroll">
                <table class="editable-table">
                  <tbody>
                    {#each editableTableRows as row, rIdx (rIdx)}
                      <tr class={rIdx === 0 ? 'header-row' : ''}>
                        <td class="row-num-cell mono">{rIdx + 1}</td>
                        {#each row as cell, cIdx (cIdx)}
                          <td>
                            <input
                              type="text"
                              class="cell-input"
                              aria-label={`第 ${rIdx + 1} 行第 ${cIdx + 1} 列单元格`}
                              value={cell}
                              oninput={(e) =>
                                updateTableCell(
                                  rIdx,
                                  cIdx,
                                  (e.currentTarget as HTMLInputElement).value
                                )}
                            />
                          </td>
                        {/each}
                        <td class="row-del-cell">
                          <button
                            type="button"
                            class="btn-icon"
                            aria-label={`删除第 ${rIdx + 1} 行`}
                            onclick={() => removeEditableRow(rIdx)}
                          >
                            <Icon name="trash" size={12} />
                          </button>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </div>

          <div class="card sub-card">
            <div class="studio-section-head">
              <h3 class="studio-section-title">
                <span class="sec-icon"><Icon name="book-open" size={15} /></span>
                <span>识别正文段落</span>
                {#if ocrResult}
                  <span class="studio-count-pill">{ocrResult.charCount} 字</span>
                {/if}
              </h3>
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                aria-label="复制全部识别正文"
                onclick={() => copyPlainText(editableOcrText, '识别正文')}
              >
                <Icon name="copy" size={13} />
                <span>复制全文</span>
              </button>
            </div>
            <textarea
              class="ocr-textarea"
              rows={14}
              aria-label="可编辑识别正文结果"
              placeholder="识别后的智能分段正文将显示在这里，支持直接修改与复制…"
              bind:value={editableOcrText}
            ></textarea>
          </div>
        </div>
      {/if}
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 3: PDF 工具箱（拆分/合并/压缩加水印/加解密/互转 + 多图转办公文档）   -->
  <!-- ======================================================================= -->
  {#if subTab === 'pdf'}
    <section class="doc-panel-stack">
      <div class="card sub-card">
        <div class="studio-section-head">
          <h3 class="studio-section-title">
            <span class="sec-icon"><Icon name="file-text" size={15} /></span>
            <span>PDF 深度工具箱与全格式互转</span>
          </h3>
          <div class="batch-head-actions">
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="选择要处理的 PDF 文件"
              onclick={pickPdfForToolkit}
            >
              <Icon name="folder" size={13} />
              <span>{pdfSourcePath ? '更换 PDF' : '选择 PDF 文件'}</span>
            </button>
            {#if pdfSourcePath}
              <span class="file-chip mono" title={pdfSourcePath}>
                {fileBaseName(pdfSourcePath)}
              </span>
              <button
                type="button"
                class="btn btn-soft btn-sm"
                aria-label="打开 PDF 可视化页面编排与涂改签章编辑器"
                onclick={() => (showPdfVisualEditor = true)}
              >
                <Icon name="edit" size={13} />
                <span>可视化页面编辑 / 涂改改字 / 盖红章</span>
              </button>
            {/if}
          </div>
        </div>

        {#if pdfSummary}
          <div class="pdf-meta-strip">
            <span class="meta-pill">共 {pdfSummary.pageCount} 页</span>
            <span class="meta-pill mono">PDF {pdfSummary.pdfVersion}</span>
            <span class="meta-pill">内嵌图像 {pdfSummary.embeddedImageCount} 张</span>
            <span class={`meta-pill ${pdfSummary.encrypted ? 'pill-warn' : 'pill-ok'}`}>
              {pdfSummary.encrypted ? '已启用密码保护' : '无密码限制'}
            </span>
            {#if pdfSummary.title}
              <span class="meta-pill">标题：{pdfSummary.title}</span>
            {/if}
          </div>
        {/if}

        <div class="pdf-tools-grid">
          <!-- 1. PDF Split -->
          <div class="tool-tile">
            <div class="tool-tile-head">
              <Icon name="scissors" size={15} />
              <strong>PDF 按页拆分</strong>
            </div>
            <p class="tool-tile-desc">支持单页、连续区间与混合范围（如 `1-3, 5, 8-`）。</p>
            <div class="tool-inline-row">
              <input
                type="text"
                class="studio-input studio-input-sm"
                placeholder="例如：1-3, 5"
                aria-label="PDF 拆分页码范围"
                bind:value={pdfSplitRange}
              />
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="按页码范围拆分 PDF"
                disabled={!pdfSourcePath || Boolean(busyMessage)}
                onclick={runPdfSplit}
              >
                拆分导出
              </button>
            </div>
          </div>

          <!-- 2. PDF Compress & Watermark -->
          <div class="tool-tile">
            <div class="tool-tile-head">
              <Icon name="minimize" size={15} />
              <strong>PDF 压缩 &amp; 防盗水印</strong>
            </div>
            <div class="range-row">
              <span class="field-hint">图像压缩质量：{pdfCompressQuality}%</span>
              <input
                type="range"
                min="30"
                max="95"
                step="1"
                aria-label="PDF 图像压缩质量"
                bind:value={pdfCompressQuality}
              />
            </div>
            <div class="tool-inline-row">
              <input
                type="text"
                class="studio-input studio-input-sm"
                placeholder="可选：斜向防盗水印文字"
                aria-label="PDF 防盗水印文字"
                bind:value={pdfWatermarkText}
              />
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="执行 PDF 压缩与加水印"
                disabled={!pdfSourcePath || Boolean(busyMessage)}
                onclick={runPdfCompressWatermark}
              >
                压缩导出
              </button>
            </div>
          </div>

          <!-- 3. PDF 128-bit Encrypt -->
          <div class="tool-tile">
            <div class="tool-tile-head">
              <Icon name="lock" size={15} />
              <strong>PDF 128 位加密</strong>
            </div>
            <p class="tool-tile-desc">为现有合同、财报添加标准打开密码保护，主流阅读器通用。</p>
            <div class="tool-inline-row">
              <input
                type={showPdfEncryptPwd ? 'text' : 'password'}
                class="studio-input studio-input-sm"
                placeholder="输入新打开密码"
                aria-label="设置 PDF 加密打开密码"
                bind:value={pdfEncryptPwd}
              />
              <button
                type="button"
                class="btn-icon"
                aria-label={showPdfEncryptPwd ? '隐藏加密密码' : '显示加密密码'}
                onclick={() => (showPdfEncryptPwd = !showPdfEncryptPwd)}
              >
                <Icon name={showPdfEncryptPwd ? 'eye-off' : 'eye'} size={14} />
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="加密导出 PDF"
                disabled={!pdfSourcePath || !pdfEncryptPwd.trim() || Boolean(busyMessage)}
                onclick={runPdfEncrypt}
              >
                立即加密
              </button>
            </div>
          </div>

          <!-- 4. PDF Password Unlock -->
          <div class="tool-tile">
            <div class="tool-tile-head">
              <Icon name="unlock" size={15} />
              <strong>PDF 密码解锁</strong>
            </div>
            <p class="tool-tile-desc">输入已知打开密码，导出解除密码限制的洁净版 PDF。</p>
            <div class="tool-inline-row">
              <input
                type={showPdfUnlockPwd ? 'text' : 'password'}
                class="studio-input studio-input-sm"
                placeholder="输入已知 PDF 密码"
                aria-label="输入 PDF 解锁密码"
                bind:value={pdfUnlockPwd}
              />
              <button
                type="button"
                class="btn-icon"
                aria-label={showPdfUnlockPwd ? '隐藏解锁密码' : '显示解锁密码'}
                onclick={() => (showPdfUnlockPwd = !showPdfUnlockPwd)}
              >
                <Icon name={showPdfUnlockPwd ? 'eye-off' : 'eye'} size={14} />
              </button>
              <button
                type="button"
                class="btn btn-soft btn-sm"
                aria-label="验证密码并解锁 PDF"
                disabled={!pdfSourcePath || Boolean(busyMessage)}
                onclick={runPdfUnlock}
              >
                解锁导出
              </button>
            </div>
          </div>

          <!-- 5. PDF Multi-Format Convert -->
          <div class="tool-tile tool-tile-wide">
            <div class="tool-tile-head">
              <Icon name="sparkles" size={15} />
              <strong>PDF 全格式互转（图片 / 可编辑 Word / Excel 表格 / 可编辑 PPT / Markdown）</strong>
            </div>
            <div class="tool-inline-row wrap-row">
              <select
                class="studio-select"
                aria-label="选择 PDF 转换目标格式"
                bind:value={pdfConvertFormat}
              >
                <option value="docx">转为可编辑 Word 文档 (.docx)</option>
                <option value="pptx">转为可编辑 PPT 演示文稿 (.pptx)</option>
                <option value="xlsx">提取表格为 Excel (.xlsx)</option>
                <option value="images">逐页导出高清图片文件夹 (.jpg)</option>
                <option value="markdown">提取正文与表格为 Markdown (.md)</option>
              </select>

              {#if pdfConvertFormat === 'pptx' || pdfConvertFormat === 'docx'}
                <select
                  class="studio-select"
                  aria-label="选择输出版式模式"
                  bind:value={pdfConvertLayout}
                >
                  {#each PPTX_MODES as pm (pm.id)}
                    <option value={pm.id}>{pm.label}</option>
                  {/each}
                </select>
              {/if}

              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="开始执行 PDF 格式转换"
                disabled={!pdfSourcePath || Boolean(busyMessage)}
                onclick={runPdfConvert}
              >
                <Icon name="download" size={13} />
                <span>开始转换导出</span>
              </button>
            </div>
          </div>

          <!-- 5b. Reverse Office -> PDF (.docx / .xlsx / .pptx -> .pdf) -->
          <div class="tool-tile tool-tile-wide">
            <div class="tool-tile-head">
              <Icon name="repeat" size={15} />
              <strong>办公文档反向转标准 PDF（Word / Excel / PPT 离线直转 PDF）</strong>
            </div>
            <div class="tool-inline-row wrap-row">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                aria-label="选择要转为 PDF 的办公文档"
                onclick={pickOfficeFileForPdfConvert}
              >
                <Icon name="folder" size={13} />
                <span>{officeToPdfSourcePath ? '更换办公文档' : '选择 Word / Excel / PPT'}</span>
              </button>
              {#if officeToPdfSourcePath}
                <span class="file-chip mono" title={officeToPdfSourcePath}>
                  {fileBaseName(officeToPdfSourcePath)}
                </span>
              {/if}
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="离线将办公文档转换为标准 PDF"
                disabled={!officeToPdfSourcePath || Boolean(busyMessage)}
                onclick={runReverseOfficeToPdf}
              >
                <Icon name="download" size={13} />
                <span>立即导出标准 PDF</span>
              </button>
            </div>
          </div>

          <!-- 6. Multi-PDF Merge -->
          <div class="tool-tile tool-tile-wide">
            <div class="tool-tile-head">
              <Icon name="layers" size={15} />
              <strong>多份 PDF 合并（已选 {pdfMergePaths.length} 份）</strong>
              <div class="toolbar-spacer"></div>
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                aria-label="添加多份待合并 PDF"
                onclick={addMergePdfs}
              >
                <Icon name="plus" size={12} />
                <span>添加 PDF</span>
              </button>
              {#if pdfMergePaths.length > 0}
                <button
                  type="button"
                  class="btn btn-ghost btn-sm"
                  aria-label="清空待合并 PDF 列表"
                  onclick={() => (pdfMergePaths = [])}
                >
                  清空
                </button>
              {/if}
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="合并所选 PDF 文档"
                disabled={pdfMergePaths.length < 2 || Boolean(busyMessage)}
                onclick={runPdfMerge}
              >
                合并导出 PDF
              </button>
            </div>
            {#if pdfMergePaths.length > 0}
              <ul class="compact-file-list">
                {#each pdfMergePaths as p, idx (p)}
                  <li class="batch-item">
                    <span class="batch-index mono">#{idx + 1}</span>
                    <span class="batch-name">{fileBaseName(p)}</span>
                    <div class="batch-item-controls">
                      <button
                        type="button"
                        class="btn-icon"
                        aria-label={`上移第 ${idx + 1} 份 PDF`}
                        disabled={idx === 0}
                        onclick={() => moveMergePdf(idx, -1)}
                      >
                        <Icon name="skip-back" size={12} />
                      </button>
                      <button
                        type="button"
                        class="btn-icon"
                        aria-label={`下移第 ${idx + 1} 份 PDF`}
                        disabled={idx === pdfMergePaths.length - 1}
                        onclick={() => moveMergePdf(idx, 1)}
                      >
                        <Icon name="skip-forward" size={12} />
                      </button>
                      <button
                        type="button"
                        class="btn-icon"
                        aria-label={`移除第 ${idx + 1} 份 PDF`}
                        onclick={() => (pdfMergePaths = pdfMergePaths.filter((_, i) => i !== idx))}
                      >
                        <Icon name="trash" size={12} />
                      </button>
                    </div>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </div>
      </div>

      <!-- Multi-Image Batch Convert to Editable Word / Editable PPT / Encrypted PDF -->
      <div class="convert-grid">
        <div class="card batch-list-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="image" size={15} /></span>
              <span>多图批量转可编辑 Word / PPT / 加密 PDF</span>
              <span class="studio-count-pill">{batchPaths.length} 页</span>
            </h3>
            <div class="batch-head-actions">
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="添加多张图片或扫描件"
                onclick={addBatchImages}
              >
                <Icon name="plus" size={13} />
                <span>添加图片</span>
              </button>
              {#if batchPaths.length > 0}
                <button
                  type="button"
                  class="btn btn-danger btn-sm"
                  aria-label="清空全部待转换图片"
                  onclick={() => (batchPaths = [])}
                >
                  <Icon name="trash" size={13} />
                  <span>清空</span>
                </button>
              {/if}
            </div>
          </div>

          {#if batchPaths.length === 0}
            <div class="batch-empty">
              <Icon name="image" size={26} />
              <p>点击「添加图片」或直接拖入多张扫描件，调整页序后一键导出含原生表格的可编辑 Word、原生文本框 PPT 或 128 位加密 PDF。</p>
            </div>
          {:else}
            <ul class="batch-items">
              {#each batchPaths as itemPath, idx (itemPath)}
                <li class="batch-item">
                  <span class="batch-index mono">P{idx + 1}</span>
                  <div class="batch-item-info">
                    <strong class="batch-name">{fileBaseName(itemPath)}</strong>
                    <span class="batch-path mono" title={itemPath}>{itemPath}</span>
                  </div>
                  <div class="batch-item-controls">
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`将第 ${idx + 1} 页上移`}
                      disabled={idx === 0}
                      onclick={() => moveBatchItem(idx, -1)}
                    >
                      <Icon name="skip-back" size={13} />
                    </button>
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`将第 ${idx + 1} 页下移`}
                      disabled={idx === batchPaths.length - 1}
                      onclick={() => moveBatchItem(idx, 1)}
                    >
                      <Icon name="skip-forward" size={13} />
                    </button>
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`移除第 ${idx + 1} 页`}
                      onclick={() => (batchPaths = batchPaths.filter((_, i) => i !== idx))}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <div class="card batch-options-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="sliders" size={15} /></span>
              <span>版式模式与批量导出</span>
            </h3>
          </div>

          <div class="option-group">
            <label class="field-label" for="doc-batch-title">文档标题</label>
            <input
              id="doc-batch-title"
              type="text"
              class="studio-input"
              placeholder="输入文档标题"
              bind:value={batchTitle}
            />
          </div>

          <label class="checkbox-row">
            <input type="checkbox" bind:checked={batchRunOcr} />
            <span>启用离线识字（Word 写入正文与原生表格 · PPT 生成定位文本框）</span>
          </label>

          <label class="checkbox-row">
            <input type="checkbox" bind:checked={batchDocxIncludeImages} />
            <span>导出 Word 时同时嵌入原始扫描页图片（取消则仅导出纯文本与表格）</span>
          </label>

          <div class="option-group">
            <label class="field-label" for="doc-batch-pptx-mode">PPT 演示文稿排版模式</label>
            <select
              id="doc-batch-pptx-mode"
              class="studio-select"
              bind:value={batchPptxMode}
            >
              {#each PPTX_MODES as pm (pm.id)}
                <option value={pm.id}>{pm.label} — {pm.hint}</option>
              {/each}
            </select>
          </div>

          <div class="option-group">
            <label class="field-label" for="doc-batch-pdf-pwd">PDF 加密打开密码（留空则生成普通 PDF）</label>
            <div class="pwd-row">
              <input
                id="doc-batch-pdf-pwd"
                type={showBatchPwd ? 'text' : 'password'}
                class="studio-input"
                placeholder="可选：设置 128 位 PDF 打开密码"
                bind:value={batchPdfPassword}
              />
              <button
                type="button"
                class="btn-icon"
                aria-label={showBatchPwd ? '隐藏 PDF 加密密码' : '显示 PDF 加密密码'}
                onclick={() => (showBatchPwd = !showBatchPwd)}
              >
                <Icon name={showBatchPwd ? 'eye-off' : 'eye'} size={15} />
              </button>
            </div>
          </div>

          <div class="batch-export-stack">
            <button
              type="button"
              class="btn btn-primary"
              aria-label="批量导出可编辑 Word 文档"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchDocx}
            >
              <Icon name="file-text" size={15} />
              <span>导出可编辑 Word (.docx)</span>
            </button>
            <button
              type="button"
              class="btn btn-primary"
              aria-label="批量导出可编辑 PPT 演示文稿"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchPptx}
            >
              <Icon name="layers" size={15} />
              <span>导出可编辑 PPT (.pptx)</span>
            </button>
            <button
              type="button"
              class="btn btn-soft"
              aria-label="批量导出多页或加密 PDF"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchPdf}
            >
              <Icon name={batchPdfPassword.trim() ? 'lock' : 'download'} size={15} />
              <span>{batchPdfPassword.trim() ? '导出加密保护 PDF (.pdf)' : '导出多页 PDF (.pdf)'}</span>
            </button>
          </div>
        </div>
      </div>
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 5 (专项工具): 发票汇总 .xlsx / 合同防篡改比对 / 拍照计数 / 名片 .vcf -->
  <!-- ======================================================================= -->
  {#if subTab === 'protools'}
    <section class="doc-panel-stack">
      <div class="card toolbar-card">
        <div class="toolbar-row" role="tablist" aria-label="四大行业专项工具">
          <button
            type="button"
            class={`btn btn-sm ${activeProTool === 'invoice' ? 'btn-primary' : 'btn-secondary'}`}
            onclick={() => (activeProTool = 'invoice')}
          >
            <Icon name="file-text" size={14} />
            <span>批量发票报销汇总表 (.xlsx)</span>
          </button>
          <button
            type="button"
            class={`btn btn-sm ${activeProTool === 'contract' ? 'btn-primary' : 'btn-secondary'}`}
            onclick={() => (activeProTool = 'contract')}
          >
            <Icon name="compare" size={14} />
            <span>合同防篡改逐字比对</span>
          </button>
          <button
            type="button"
            class={`btn btn-sm ${activeProTool === 'counter' ? 'btn-primary' : 'btn-secondary'}`}
            onclick={() => (activeProTool = 'counter')}
          >
            <Icon name="grid" size={14} />
            <span>拍照自动计数（钢管/原木/药片）</span>
          </button>
          <button
            type="button"
            class={`btn btn-sm ${activeProTool === 'vcard' ? 'btn-primary' : 'btn-secondary'}`}
            onclick={() => (activeProTool = 'vcard')}
          >
            <Icon name="user-check" size={14} />
            <span>名片提取转通讯录 (.vcf)</span>
          </button>
        </div>
      </div>

      {#if activeProTool === 'invoice'}
        <div class="card sub-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="file-text" size={15} /></span>
              <span>批量电子发票（PDF / OFD / 照片）解析核验与财务报销汇总表</span>
              <span class="studio-count-pill">{invoicePaths.length} 张</span>
            </h3>
            <div class="batch-head-actions">
              <button type="button" class="btn btn-secondary btn-sm" onclick={addInvoiceFiles}>
                <Icon name="plus" size={13} />
                <span>添加发票文件</span>
              </button>
              {#if invoicePaths.length > 0}
                <button
                  type="button"
                  class="btn btn-ghost btn-sm"
                  onclick={() => {
                    invoicePaths = [];
                    invoiceReport = null;
                  }}
                >
                  清空
                </button>
              {/if}
              <button
                type="button"
                class="btn btn-soft btn-sm"
                disabled={invoicePaths.length === 0 || Boolean(busyMessage)}
                onclick={() => runBatchInvoiceParse(false)}
              >
                开始智能核验
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                disabled={invoicePaths.length === 0 || Boolean(busyMessage)}
                onclick={() => runBatchInvoiceParse(true)}
              >
                <Icon name="download" size={13} />
                <span>导出财务报销汇总表 (.xlsx)</span>
              </button>
            </div>
          </div>

          {#if invoicePaths.length > 0}
            <div class="chip-list">
              {#each invoicePaths as ip, idx (ip)}
                <span class="file-chip mono">
                  <span>#{idx + 1} · {fileBaseName(ip)}</span>
                  <button
                    type="button"
                    class="chip-x"
                    aria-label="移除发票"
                    onclick={() => (invoicePaths = invoicePaths.filter((_, i) => i !== idx))}
                  >
                    <Icon name="x" size={11} />
                  </button>
                </span>
              {/each}
            </div>
          {/if}

          {#if invoiceReport}
            <div class="pdf-meta-strip">
              <span class="meta-pill">共 {invoiceReport.items.length} 张</span>
              <span class="meta-pill mono">不含税合计：¥{invoiceReport.sumAmount.toFixed(2)}</span>
              <span class="meta-pill mono">税额合计：¥{invoiceReport.sumTax.toFixed(2)}</span>
              <span class="meta-pill mono">价税总计：¥{invoiceReport.sumTotal.toFixed(2)}</span>
              <span class={`meta-pill ${invoiceReport.anomalyCount > 0 ? 'pill-warn' : 'pill-ok'}`}>
                {invoiceReport.anomalyCount > 0
                  ? `检出 ${invoiceReport.anomalyCount} 项异常（重号 ${invoiceReport.duplicateCount} 项）`
                  : '税额勾稽与查重全部通过'}
              </span>
            </div>

            <div class="table-scroll">
              <table class="editable-table">
                <thead>
                  <tr class="header-row">
                    <td>序号</td>
                    <td>发票号码</td>
                    <td>开票日期</td>
                    <td>购买方</td>
                    <td>销售方</td>
                    <td>项目</td>
                    <td>不含税</td>
                    <td>税额</td>
                    <td>价税合计</td>
                    <td>核验状态</td>
                  </tr>
                </thead>
                <tbody>
                  {#each invoiceReport.items as it, idx (it.fileName + idx)}
                    <tr>
                      <td class="mono">{idx + 1}</td>
                      <td class="mono">{it.invoiceNumber || '-'}</td>
                      <td class="mono">{it.issueDate || '-'}</td>
                      <td>{it.buyerName || '-'}</td>
                      <td>{it.sellerName || '-'}</td>
                      <td>{it.itemName}</td>
                      <td class="mono">{it.amount.toFixed(2)}</td>
                      <td class="mono">{it.taxAmount.toFixed(2)}</td>
                      <td class="mono"><strong>{it.totalAmount.toFixed(2)}</strong></td>
                      <td>
                        {#if it.warnings.length === 0}
                          <span class="meta-pill pill-ok">核验通过</span>
                        {:else}
                          <span class="meta-pill pill-warn">{it.warnings.join('；')}</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {:else}
            <div class="batch-empty">
              <Icon name="file-text" size={26} />
              <p>批量导入电子发票（支持 PDF、OFD 与纸质发票照片），自动提取发票代码号码、购销双方税号与金额，自动校验「不含税金额 + 税额 = 价税合计」并拦截重复报销发票号，一键生成规范财务报销汇总表 (.xlsx)。</p>
            </div>
          {/if}
        </div>
      {:else if activeProTool === 'contract'}
        <div class="card sub-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="compare" size={15} /></span>
              <span>双版本合同防篡改逐字比对与风险标注</span>
            </h3>
            <div class="batch-head-actions">
              <label class="checkbox-row">
                <input type="checkbox" bind:checked={contractOnlyDiffs} />
                <span>仅看差异条款</span>
              </label>
              <select
                class="studio-select studio-select-sm"
                aria-label="选择差异报告导出格式"
                bind:value={contractExportFmt}
              >
                <option value="html">网页对照报告 (.html)</option>
                <option value="docx">Word 比对报告 (.docx)</option>
                <option value="pdf">标准 PDF 报告 (.pdf)</option>
              </select>
              <button
                type="button"
                class="btn btn-soft btn-sm"
                disabled={!contractLeftPath || !contractRightPath || Boolean(busyMessage)}
                onclick={() => runContractComparison(false)}
              >
                立即逐字比对
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                disabled={!contractLeftPath || !contractRightPath || Boolean(busyMessage)}
                onclick={() => runContractComparison(true)}
              >
                <Icon name="download" size={13} />
                <span>导出比对报告</span>
              </button>
            </div>
          </div>

          <div class="quick-cloud-row">
            <div class="id-side-box">
              <span class="field-label">基准底稿合同（PDF / Word / OFD / 扫描图）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  onclick={() => pickContractSide('left')}
                >
                  <Icon name="folder" size={13} />
                  <span>{contractLeftPath ? '更换底稿' : '选择原版底稿'}</span>
                </button>
                {#if contractLeftPath}
                  <span class="file-name-inline mono" title={contractLeftPath}>
                    {fileBaseName(contractLeftPath)}
                  </span>
                {/if}
              </div>
            </div>
            <div class="id-side-box">
              <span class="field-label">待核验签署版合同（PDF / Word / OFD / 扫描图）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  onclick={() => pickContractSide('right')}
                >
                  <Icon name="folder" size={13} />
                  <span>{contractRightPath ? '更换待核验件' : '选择待核验件'}</span>
                </button>
                {#if contractRightPath}
                  <span class="file-name-inline mono" title={contractRightPath}>
                    {fileBaseName(contractRightPath)}
                  </span>
                {/if}
              </div>
            </div>
          </div>

          {#if contractDiffReport}
            <div class="pdf-meta-strip">
              <span class="meta-pill">一致度：{contractDiffReport.similarityScore}%</span>
              <span class="meta-pill">修改：{contractDiffReport.modifiedCount} 处</span>
              <span class="meta-pill pill-ok">新增：{contractDiffReport.addedCount} 处</span>
              <span class="meta-pill pill-warn">删减：{contractDiffReport.removedCount} 处</span>
              {#if contractDiffReport.highRiskChanges > 0}
                <span class="meta-pill pill-warn">
                  高风险金额/责任变更：{contractDiffReport.highRiskChanges} 处
                </span>
              {/if}
            </div>

            <div class="diff-table-wrap">
              {#each contractDiffReport.rows.filter((r) => !contractOnlyDiffs || r.kind !== 'equal') as row (row.index)}
                <div class={`diff-row diff-${row.kind}`}>
                  <div class="diff-badge-col">
                    <span class="mono">#{row.index}</span>
                    {#if row.riskTag}
                      <span class="risk-chip">{row.riskTag}</span>
                    {/if}
                  </div>
                  <div class="diff-side">
                    {#each row.leftSpans as sp, sIdx (sIdx)}
                      <span class={`sp-${sp.kind}`}>{sp.text}</span>
                    {/each}
                  </div>
                  <div class="diff-side">
                    {#each row.rightSpans as sp, sIdx (sIdx)}
                      <span class={`sp-${sp.kind}`}>{sp.text}</span>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if activeProTool === 'counter'}
        <div class="card sub-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="grid" size={15} /></span>
              <span>智能拍照自动计数与交互校准（点击画面新增 / 点击已有圆点移除）</span>
              {#if countMarkers.length > 0}
                <span class="studio-count-pill">共 {countMarkers.length} 个</span>
              {/if}
            </h3>
            <div class="batch-head-actions">
              <button type="button" class="btn btn-secondary btn-sm" onclick={pickCountObjectImage}>
                <Icon name="folder" size={13} />
                <span>{countImagePath ? '更换照片' : '选择物品照片'}</span>
              </button>
              <select class="studio-select studio-select-sm" bind:value={countPreset}>
                <option value="steel_pipe">钢管端面</option>
                <option value="timber_log">原木木材</option>
                <option value="pill_capsule">药片胶囊</option>
                <option value="hardware_part">五金零件</option>
                <option value="general">通用圆形/颗粒物</option>
              </select>
              <label class="opt-inline-lbl">
                <span>灵敏度</span>
                <input
                  type="range"
                  min="0.20"
                  max="0.90"
                  step="0.05"
                  bind:value={countSensitivity}
                />
              </label>
              <button
                type="button"
                class="btn btn-soft btn-sm"
                disabled={!countImagePath || Boolean(busyMessage)}
                onclick={runObjectAutoCount}
              >
                重新自动计数
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                disabled={!countImagePath || countMarkers.length === 0 || Boolean(busyMessage)}
                onclick={exportCountedProof}
              >
                <Icon name="save" size={13} />
                <span>保存编号凭证图</span>
              </button>
            </div>
          </div>

          {#if countResult}
            <div
              class="result-stage counter-stage"
              role="button"
              tabindex="0"
              aria-label="点击新增或移除计数标记点"
              bind:this={countStageEl}
              onclick={(e) => void onCountStageClick(e)}
              onkeydown={(e) => {
                if (e.key === 'r') void runObjectAutoCount();
              }}
            >
              <img
                src={frameUrl(countResult.previewFrameId)}
                alt="自动计数编号预览图"
                class="stage-image counter-clickable-img"
                draggable="false"
              />
            </div>
          {:else}
            <div class="batch-empty">
              <Icon name="grid" size={26} />
              <p>选择工地钢管、原木端面、药片或零件照片，自动完成编号圈注与总数统计；支持在预览图上直接点击补点或移除误检点，并导出高清编号计数凭证图片。</p>
            </div>
          {/if}
        </div>
      {:else if activeProTool === 'vcard'}
        <div class="idcard-grid">
          <div class="card idcard-controls">
            <div class="studio-section-head">
              <h3 class="studio-section-title">
                <span class="sec-icon"><Icon name="user-check" size={15} /></span>
                <span>纸质名片识别与联系人核对</span>
              </h3>
              <button type="button" class="btn btn-primary btn-sm" onclick={pickBusinessCardPhoto}>
                <Icon name="folder" size={13} />
                <span>{bcardImagePath ? '更换名片照片' : '选择名片照片'}</span>
              </button>
            </div>

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="bc-name">姓名</label>
                <input id="bc-name" type="text" class="studio-input" bind:value={bcardFields.fullName} />
              </div>
              <div class="option-group">
                <label class="field-label" for="bc-title">职务 / 头衔</label>
                <input id="bc-title" type="text" class="studio-input" bind:value={bcardFields.title} />
              </div>
            </div>

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="bc-comp">公司 / 机构</label>
                <input id="bc-comp" type="text" class="studio-input" bind:value={bcardFields.company} />
              </div>
              <div class="option-group">
                <label class="field-label" for="bc-dept">部门</label>
                <input id="bc-dept" type="text" class="studio-input" bind:value={bcardFields.department} />
              </div>
            </div>

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="bc-mob">手机号码</label>
                <input id="bc-mob" type="text" class="studio-input mono" bind:value={bcardFields.mobile} />
              </div>
              <div class="option-group">
                <label class="field-label" for="bc-tel">办公固话</label>
                <input id="bc-tel" type="text" class="studio-input mono" bind:value={bcardFields.phone} />
              </div>
            </div>

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="bc-mail">电子邮箱</label>
                <input id="bc-mail" type="text" class="studio-input mono" bind:value={bcardFields.email} />
              </div>
              <div class="option-group">
                <label class="field-label" for="bc-web">网址</label>
                <input id="bc-web" type="text" class="studio-input mono" bind:value={bcardFields.website} />
              </div>
            </div>

            <div class="option-group">
              <label class="field-label" for="bc-addr">联系地址</label>
              <input id="bc-addr" type="text" class="studio-input" bind:value={bcardFields.address} />
            </div>

            <div class="toolbar-row">
              <button
                type="button"
                class="btn btn-primary"
                disabled={Boolean(busyMessage)}
                onclick={exportBusinessCardVcf}
              >
                <Icon name="download" size={14} />
                <span>导出通讯录名片档 (.vcf)</span>
              </button>
              {#if bcardVcfPreview}
                <button
                  type="button"
                  class="btn btn-secondary"
                  onclick={() => copyPlainText(bcardVcfPreview, '通讯录名片内容')}
                >
                  <Icon name="copy" size={14} />
                  <span>复制名片编码</span>
                </button>
              {/if}
            </div>
          </div>

          <div class="card sub-card">
            <div class="studio-section-head">
              <h3 class="studio-section-title">
                <span class="sec-icon"><Icon name="file-text" size={15} /></span>
                <span>标准通讯录名片预览 (vCard 3.0)</span>
              </h3>
            </div>
            <textarea
              class="ocr-textarea mono"
              rows={14}
              readonly
              placeholder="选择名片照片或填写左侧字段后，自动生成手机与电脑通讯录通用的 .vcf 标准名片内容…"
              value={bcardVcfPreview}
            ></textarea>
          </div>
        </div>
      {/if}
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 4: 证件与网盘（1:1 A4 证件拼版 + 主流网盘/WebDAV/SMB 文档库）      -->
  <!-- ======================================================================= -->
  {#if subTab === 'idcloud'}
    <section class="doc-panel-stack">
      <!-- Cloud Document Library Panel -->
      <div class="card sub-card">
        <div class="studio-section-head">
          <h3 class="studio-section-title">
            <span class="sec-icon"><Icon name="cloud" size={15} /></span>
            <span>云盘与局域网文档库（阿里云盘 / 百度网盘 / OneDrive / WebDAV / SMB）</span>
          </h3>
          <div class="batch-head-actions">
            <button
              type="button"
              class="btn btn-soft btn-sm"
              aria-label="双向同步云端文档保险箱"
              disabled={!activeCloudSourceId || Boolean(busyMessage)}
              onclick={runBidirectionalVaultSync}
            >
              <Icon name="repeat" size={13} />
              <span>双向同步文档保险箱</span>
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="快速添加网盘或共享连接"
              onclick={() => (showQuickAddCloud = !showQuickAddCloud)}
            >
              <Icon name="plus" size={13} />
              <span>{showQuickAddCloud ? '收起接入表单' : '接入新网盘'}</span>
            </button>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="上传本地文档到当前网盘目录"
              disabled={!activeCloudSourceId || Boolean(busyMessage)}
              onclick={uploadLocalDocToActiveCloud}
            >
              <Icon name="upload" size={13} />
              <span>上传本地文档</span>
            </button>
          </div>
        </div>

        {#if showQuickAddCloud}
          <div class="quick-cloud-form">
            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="doc-cloud-preset">网盘 / 协议预设</label>
                <select
                  id="doc-cloud-preset"
                  class="studio-select"
                  value={newCloudPresetId}
                  onchange={(e) => {
                    const id = (e.currentTarget as HTMLSelectElement).value;
                    const found = docCloudPresets.find((p) => p.id === id);
                    if (found) applyQuickPresetDefaults(found);
                  }}
                >
                  {#each docCloudPresets as preset (preset.id)}
                    <option value={preset.id}>{preset.name}</option>
                  {/each}
                </select>
              </div>
              <div class="option-group">
                <label class="field-label" for="doc-cloud-name">连接名称</label>
                <input
                  id="doc-cloud-name"
                  type="text"
                  class="studio-input"
                  placeholder="如：我的阿里云盘 / 公司 NAS"
                  bind:value={newCloudName}
                />
              </div>
            </div>

            {#if selectedQuickPreset}
              <p class="field-hint">{selectedQuickPreset.hint}</p>
            {/if}

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="doc-cloud-ep">服务地址或本地/SMB路径</label>
                <input
                  id="doc-cloud-ep"
                  type="text"
                  class="studio-input"
                  placeholder={selectedQuickPreset?.endpointPlaceholder || 'https://...'}
                  bind:value={newCloudEndpoint}
                />
              </div>
              <div class="option-group">
                <label class="field-label" for="doc-cloud-root">默认文档根目录</label>
                <input
                  id="doc-cloud-root"
                  type="text"
                  class="studio-input"
                  placeholder={selectedQuickPreset?.rootPathDefault || '/'}
                  bind:value={newCloudRoot}
                />
              </div>
            </div>

            <div class="quick-cloud-row">
              <div class="option-group">
                <label class="field-label" for="doc-cloud-user">
                  {selectedQuickPreset?.accountLabel || '账号 / Drive ID（可选）'}
                </label>
                <input
                  id="doc-cloud-user"
                  type="text"
                  class="studio-input"
                  placeholder="选填"
                  bind:value={newCloudUser}
                />
              </div>
              <div class="option-group">
                <label class="field-label" for="doc-cloud-sec">
                  {selectedQuickPreset?.secretLabel || 'Access Token / 密码'}
                </label>
                <input
                  id="doc-cloud-sec"
                  type="password"
                  class="studio-input"
                  placeholder="凭据将加密保存于本机系统安全钥匙串"
                  bind:value={newCloudSecret}
                />
              </div>
            </div>

            <div class="toolbar-row">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                aria-label="测试云盘连接"
                disabled={!newCloudEndpoint.trim() || Boolean(busyMessage)}
                onclick={testQuickCloudSource}
              >
                测试连通
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="保存云盘连接并立即浏览"
                disabled={!newCloudEndpoint.trim() || Boolean(busyMessage)}
                onclick={saveQuickCloudSource}
              >
                保存并打开文档库
              </button>
            </div>

            {#if selectedQuickPreset && (selectedQuickPreset.kind === 'aliyun_drive' || selectedQuickPreset.kind === 'baidu_netdisk' || selectedQuickPreset.kind === 'one_drive')}
              <div class="oauth-inline-box">
                <span class="field-label">开放平台网页一键授权（支持后台令牌自动续期）：</span>
                <div class="tool-inline-row wrap-row">
                  <input
                    type="text"
                    class="studio-input studio-input-sm"
                    placeholder="开放平台应用 Client ID"
                    aria-label="网盘开放平台 Client ID"
                    bind:value={oauthClientId}
                  />
                  <input
                    type="password"
                    class="studio-input studio-input-sm"
                    placeholder="应用密钥（可选）"
                    aria-label="网盘开放平台应用密钥"
                    bind:value={oauthClientSecret}
                  />
                  <button
                    type="button"
                    class="btn btn-soft btn-sm"
                    disabled={!oauthClientId.trim() || Boolean(busyMessage)}
                    onclick={() => runCloudOauthBrowserLogin(activeCloudSourceId, selectedQuickPreset?.kind)}
                  >
                    <Icon name="external-link" size={13} />
                    <span>浏览器一键安全授权</span>
                  </button>
                </div>
              </div>
            {/if}
          </div>
        {/if}

        {#if docCloudSources.length > 0}
          <div class="vault-sync-strip">
            <Icon name="shield-check" size={14} />
            <strong>云端文档保险箱（/PinShot-DocVault）：</strong>
            <span class="field-hint">
              {vaultLocalDir ? `本地目录：${vaultLocalDir}` : '默认关联本机扫描归档保险箱目录'}
            </span>
            <button type="button" class="btn btn-ghost btn-sm" onclick={chooseLocalVaultDir}>
              选择本地同步夹
            </button>
            {#if vaultSyncReport}
              <span class="meta-pill pill-ok">
                ↑ 上传 {vaultSyncReport.uploadedCount} · ↓ 下载 {vaultSyncReport.downloadedCount} · 一致 {vaultSyncReport.skippedCount}
              </span>
            {/if}
          </div>
        {/if}

        <div class="cloud-toolbar">
          {#if docCloudSources.length === 0}
            <span class="field-hint">尚未配置网盘或局域网共享目录，请点击右上角「接入新网盘」快速连接。</span>
          {:else}
            <select
              class="studio-select studio-select-md"
              aria-label="选择已接入的网盘数据源"
              value={activeCloudSourceId}
              onchange={(e) => selectCloudSource((e.currentTarget as HTMLSelectElement).value)}
            >
              {#each docCloudSources as src (src.id)}
                <option value={src.id}>{src.name}</option>
              {/each}
            </select>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="刷新当前云盘目录"
              disabled={!activeCloudSourceId || Boolean(busyMessage)}
              onclick={() => loadCloudDirectory(currentCloudDir)}
            >
              <Icon name="refresh" size={13} />
              <span>刷新目录</span>
            </button>

            <div class="cloud-cat-pills" role="radiogroup" aria-label="文档分类筛选">
              {#each CLOUD_CATEGORIES as cat (cat.id)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={cloudCategory === cat.id}
                  aria-label={`筛选${cat.label}文档`}
                  class={`filter-pill ${cloudCategory === cat.id ? 'active' : ''}`}
                  onclick={() => (cloudCategory = cat.id)}
                >
                  {cat.label}
                </button>
              {/each}
            </div>

            <div class="cloud-search-box">
              <Icon name="search" size={13} />
              <input
                type="text"
                class="studio-input studio-input-sm"
                placeholder="筛选文件名…"
                aria-label="按名称筛选云盘文档"
                bind:value={cloudSearch}
              />
            </div>
          {/if}
        </div>

        {#if docCloudSources.length > 0}
          <div class="breadcrumb-row">
            {#each cloudDirStack as crumb, idx (crumb.path + idx)}
              {#if idx > 0}
                <Icon name="chevron-right" size={12} />
              {/if}
              <button
                type="button"
                class="crumb-btn"
                aria-label={`跳转到目录 ${crumb.label}`}
                onclick={() => navigateCloudBreadcrumb(idx)}
              >
                {crumb.label}
              </button>
            {/each}
          </div>

          {#if filteredCloudEntries.length === 0}
            <div class="batch-empty">
              <Icon name="cloud" size={24} />
              <p>点击「刷新目录」加载云盘文档列表，支持直接下载 PDF/照片到扫描器与转换工具箱。</p>
            </div>
          {:else}
            <ul class="cloud-entry-list">
              {#each filteredCloudEntries as entry (entry.id + entry.path)}
                <li class="cloud-entry-row">
                  <button
                    type="button"
                    class="cloud-entry-main"
                    aria-label={entry.isDir ? `打开文件夹 ${entry.name}` : `下载文件 ${entry.name}`}
                    onclick={() =>
                      openCloudEntry(
                        entry,
                        entry.isDir
                          ? 'download'
                          : entry.category === 'pdf'
                            ? 'pdf'
                            : entry.category === 'image'
                              ? 'scan'
                              : 'download'
                      )}
                  >
                    <Icon
                      name={entry.isDir ? 'folder' : entry.category === 'image' ? 'image' : 'file-text'}
                      size={15}
                    />
                    <span class="cloud-entry-name">{entry.name}</span>
                    {#if !entry.isDir}
                      <span class="cloud-entry-meta mono">{formatBytes(entry.sizeBytes)}</span>
                    {/if}
                  </button>

                  {#if !entry.isDir}
                    <div class="cloud-entry-actions">
                      {#if entry.category === 'image'}
                        <button
                          type="button"
                          class="btn btn-soft btn-sm"
                          aria-label={`下载 ${entry.name} 并进入扫描`}
                          onclick={() => openCloudEntry(entry, 'scan')}
                        >
                          扫描
                        </button>
                        <button
                          type="button"
                          class="btn btn-secondary btn-sm"
                          aria-label={`下载 ${entry.name} 并提取表格`}
                          onclick={() => openCloudEntry(entry, 'ocr')}
                        >
                          识字表格
                        </button>
                      {:else if entry.category === 'pdf'}
                        <button
                          type="button"
                          class="btn btn-soft btn-sm"
                          aria-label={`下载 ${entry.name} 到 PDF 工具箱`}
                          onclick={() => openCloudEntry(entry, 'pdf')}
                        >
                          PDF 工具箱
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="btn btn-ghost btn-sm"
                        aria-label={`下载 ${entry.name} 到本地`}
                        onclick={() => openCloudEntry(entry, 'download')}
                      >
                        <Icon name="download" size={13} />
                      </button>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </div>

      <!-- ID Card 1:1 A4 Layout Panel -->
      <div class="idcard-grid">
        <div class="card idcard-controls">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="grid" size={15} /></span>
              <span>证件 1:1 A4 拼版与防盗水印</span>
            </h3>
          </div>

          <div class="template-grid" role="radiogroup" aria-label="证件排版模板选择">
            {#each ID_TEMPLATES as tpl (tpl.id)}
              <button
                type="button"
                role="radio"
                aria-checked={idLayoutKind === tpl.id}
                aria-label={`选择${tpl.label}模板`}
                class={`template-tile ${idLayoutKind === tpl.id ? 'active' : ''}`}
                onclick={() => selectIdTemplate(tpl.id)}
              >
                <strong>{tpl.label}</strong>
                <span class="mono">{tpl.ratioHint}</span>
              </button>
            {/each}
          </div>

          <div class="id-pick-row">
            <div class="id-side-box">
              <span class="field-label">正面 / 首页照片（必选）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="选择证件正面照片"
                  onclick={() => pickIdCardSide('front')}
                >
                  <Icon name="folder" size={13} />
                  <span>{idFrontPath ? '更换正面' : '选择正面'}</span>
                </button>
                {#if idFrontPath}
                  <span class="file-name-inline mono" title={idFrontPath}>{fileBaseName(idFrontPath)}</span>
                {/if}
              </div>
            </div>

            <div class="id-side-box">
              <span class="field-label">反面 / 副页照片（可选）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="选择证件反面照片"
                  onclick={() => pickIdCardSide('back')}
                >
                  <Icon name="folder" size={13} />
                  <span>{idBackPath ? '更换反面' : '选择反面'}</span>
                </button>
                {#if idBackPath}
                  <span class="file-name-inline mono" title={idBackPath}>{fileBaseName(idBackPath)}</span>
                  <button
                    type="button"
                    class="btn-icon"
                    aria-label="清除反面照片"
                    onclick={() => {
                      idBackPath = '';
                      if (idFrontPath) void composeIdCardPreview();
                    }}
                  >
                    <Icon name="x" size={13} />
                  </button>
                {/if}
              </div>
            </div>
          </div>

          <div class="watermark-block">
            <label class="field-label" for="doc-id-watermark">防盗水印文字（留空不加水印）</label>
            <div class="watermark-input-row">
              <input
                id="doc-id-watermark"
                type="text"
                class="studio-input"
                placeholder="例如：仅供办理业务使用，他用无效"
                bind:value={idWatermark}
              />
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="生成或刷新证件 A4 拼版预览"
                onclick={composeIdCardPreview}
                disabled={!idFrontPath}
              >
                <Icon name="refresh" size={13} />
                <span>生成预览</span>
              </button>
            </div>
            <div class="preset-row">
              {#each WATERMARK_PRESETS as preset (preset)}
                <button
                  type="button"
                  class="preset-chip"
                  aria-label={`填入防盗水印 ${preset}`}
                  onclick={() => {
                    idWatermark = preset;
                    if (idFrontPath) void composeIdCardPreview();
                  }}
                >
                  {preset}
                </button>
              {/each}
              {#if idWatermark}
                <button
                  type="button"
                  class="preset-chip"
                  aria-label="清空防盗水印"
                  onclick={() => {
                    idWatermark = '';
                    if (idFrontPath) void composeIdCardPreview();
                  }}
                >
                  清空水印
                </button>
              {/if}
            </div>
          </div>

          {#if idResultFrame}
            <div class="id-export-actions">
              <button
                type="button"
                class="btn btn-primary"
                aria-label="保存证件 A4 拼版为 PNG"
                onclick={() => saveFrameAs(idResultFrame, 'png', 'PinShot_IDCard_A4')}
              >
                <Icon name="save" size={14} />
                <span>保存 PNG</span>
              </button>
              <button
                type="button"
                class="btn btn-primary"
                aria-label="保存证件 A4 拼版为 PDF"
                onclick={() => saveFrameAs(idResultFrame, 'pdf', 'PinShot_IDCard_A4')}
              >
                <Icon name="file-text" size={14} />
                <span>保存 A4 PDF</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="直接打印当前证件 A4 拼版"
                onclick={printIdCardA4}
              >
                <Icon name="external-link" size={14} />
                <span>直接打印</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="复制证件 A4 拼版到剪贴板"
                onclick={() => copyFrameResult(idResultFrame)}
              >
                <Icon name="copy" size={14} />
                <span>复制</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="将证件 A4 拼版贴图置顶"
                onclick={() => pinFrameResult(idResultFrame)}
              >
                <Icon name="pin" size={14} />
                <span>贴图</span>
              </button>
            </div>
          {/if}
        </div>

        <div class="card stage-card print-target-card">
          <div class="stage-card-head">
            <strong>标准 A4 打印预览（1:1 物理尺寸比例）</strong>
            {#if idResultFrame}
              <span class="stage-meta mono">{idResultFrame.width} × {idResultFrame.height} px</span>
            {/if}
          </div>
          <div class="a4-preview-stage">
            {#if idResultFrame}
              <img
                src={frameUrl(idResultFrame.frameId)}
                alt="证件 1:1 A4 拼版预览"
                class="a4-sheet-img"
                draggable="false"
              />
            {:else}
              <div class="a4-empty-hint">
                <Icon name="grid" size={28} />
                <span>选择正面照片（可同时选反面）后，自动生成标准 A4 纸 1:1 打印排版。</span>
              </div>
            {/if}
          </div>
        </div>
      </div>
    </section>
  {/if}
</div>

<!-- ========================================================================= -->
<!-- Electronic Hand-Drawn Signature Pad Modal                                 -->
<!-- ========================================================================= -->
{#if showSignModal}
  <div
    class="sign-modal-backdrop"
    role="presentation"
    onkeydown={(e) => {
      if (e.key === 'Escape') closeSignModal();
    }}
  >
    <div class="card sign-modal" role="dialog" aria-modal="true" aria-label="电子手写签名板">
      <div class="studio-section-head">
        <h3 class="studio-section-title">
          <span class="sec-icon"><Icon name="edit" size={15} /></span>
          <span>电子手写签名板</span>
        </h3>
        <button
          type="button"
          class="btn-icon"
          aria-label="关闭手写签名板"
          onclick={closeSignModal}
        >
          <Icon name="x" size={15} />
        </button>
      </div>

      <p class="field-hint">使用鼠标或触控笔在下方空白处签名，选择签字落款位置后将无损合成到扫描成片。</p>

      <canvas
        bind:this={signCanvasEl}
        width={560}
        height={220}
        class="sign-canvas"
        aria-label="手写签名绘制画布"
        onpointerdown={onSignPointerDown}
        onpointermove={onSignPointerMove}
        onpointerup={onSignPointerUp}
        onpointercancel={onSignPointerUp}
      ></canvas>

      <div class="sign-modal-footer">
        <div class="sign-placement-row">
          <label class="field-label" for="doc-sign-pos">落款位置：</label>
          <select id="doc-sign-pos" class="studio-select studio-select-sm" bind:value={signPlacement}>
            <option value="bottomRight">右下角（推荐合同签字）</option>
            <option value="bottomLeft">左下角</option>
            <option value="center">页面居中</option>
            <option value="full">铺满页面按实际绘制位置</option>
          </select>
        </div>
        <div class="batch-head-actions">
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            aria-label="撤销上一笔"
            disabled={signDraftStrokes.length === 0}
            onclick={undoSignStroke}
          >
            撤销一笔
          </button>
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            aria-label="清空签字板"
            onclick={clearSignCanvas}
          >
            清空重写
          </button>
          <button
            type="button"
            class="btn btn-primary btn-sm"
            aria-label="确认将手写签名应用到文档"
            disabled={signDraftStrokes.length === 0}
            onclick={applySignatureToScan}
          >
            <Icon name="check" size={13} />
            <span>应用签名</span>
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<PdfVisualEditorModal
  open={showPdfVisualEditor}
  pdfPath={pdfSourcePath}
  initialPassword={pdfUnlockPwd}
  onClose={() => (showPdfVisualEditor = false)}
  onSaved={(savedPath) => {
    void loadPdfFile(savedPath);
  }}
  onNotify={notify}
/>

<style>
  .doc-studio-root {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 4px 2px 24px;
    max-width: var(--page-max-width);
    margin: 0 auto;
    transition: box-shadow 140ms ease;
  }

  .doc-studio-root.drag-over {
    outline: 2px dashed var(--brand-primary);
    outline-offset: 6px;
    border-radius: var(--radius-lg);
  }

  .doc-subtabs {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: flex-start;
  }

  .doc-panel-stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .sub-card {
    padding: 15px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .status-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 12px;
    border-radius: var(--radius-md);
    font-size: 12.5px;
    border: 1px solid var(--border-subtle);
  }

  .status-msg {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .status-busy {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: var(--brand-ring);
  }

  .status-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
  }

  .status-danger {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border-color: transparent;
  }

  .toolbar-card {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .toolbar-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .toolbar-spacer {
    flex: 1;
    min-width: 8px;
  }

  .inline-wm-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .file-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 240px;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chip-list {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip-x {
    background: transparent;
    border: none;
    padding: 0;
    color: var(--text-muted);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  .chip-x:hover {
    color: var(--status-danger);
  }

  .view-mode-group {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .filter-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .filter-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .filter-heading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .filter-hint {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .filter-pills,
  .cloud-cat-pills {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .filter-pill {
    padding: 5px 12px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .filter-pill:hover {
    border-color: var(--brand-ring);
    color: var(--text-primary);
  }

  .filter-pill.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .empty-dropzone {
    padding: 38px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .empty-icon-wrap {
    width: 58px;
    height: 58px;
    border-radius: var(--radius-lg);
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .empty-dropzone h3 {
    margin: 4px 0 0;
    font-size: 15.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .empty-dropzone p {
    margin: 0;
    max-width: 580px;
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.55;
  }

  .preview-grid {
    display: grid;
    gap: 14px;
  }

  .preview-grid.split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .preview-grid.single {
    grid-template-columns: minmax(0, 1fr);
  }

  .stage-card {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .stage-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .stage-meta {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .quad-stage,
  .result-stage {
    position: relative;
    width: 100%;
    height: 390px;
    border-radius: var(--radius-md);
    background: var(--bg-stage);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    touch-action: none;
  }

  .stage-image {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
  }

  .quad-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .quad-poly {
    fill: var(--brand-soft);
    stroke: var(--brand-primary);
    stroke-width: 2.2;
    stroke-linejoin: round;
  }

  .quad-handle {
    position: absolute;
    width: 20px;
    height: 20px;
    margin-left: -10px;
    margin-top: -10px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 3px solid var(--brand-primary);
    box-shadow: var(--shadow-md);
    padding: 0;
    cursor: grab;
  }

  .quad-handle.dragging {
    cursor: grabbing;
    transform: scale(1.18);
    border-color: var(--status-success);
  }

  .export-bar-card {
    padding: 12px 16px;
  }

  .export-bar-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .export-actions-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pwd-inline-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    flex-wrap: wrap;
  }

  .studio-input,
  .studio-select {
    width: 100%;
    height: var(--control-h-md);
    padding: 0 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .studio-input-sm,
  .studio-select-sm {
    width: 195px;
    height: var(--control-h-sm);
    font-size: 12px;
  }

  .studio-select-md {
    width: 220px;
    height: var(--control-h-sm);
    font-size: 12px;
  }

  /* Sub-tab 2: OCR & Table */
  .fields-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 8px;
  }

  .field-card {
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field-card-top {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .field-cat-tag {
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 10.5px;
    font-weight: 700;
  }

  .field-card-label {
    font-size: 12px;
    color: var(--text-secondary);
    flex: 1;
  }

  .field-card-val {
    font-size: 12.5px;
    color: var(--text-primary);
    word-break: break-all;
  }

  .ocr-workspace-grid {
    display: grid;
    grid-template-columns: minmax(340px, 1.35fr) minmax(280px, 0.85fr);
    gap: 14px;
    align-items: start;
  }

  .table-scroll {
    width: 100%;
    overflow-x: auto;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .editable-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .editable-table td {
    border: 1px solid var(--border-subtle);
    padding: 2px 4px;
    min-width: 96px;
  }

  .editable-table tr.header-row td {
    background: var(--bg-surface-subtle);
    font-weight: 700;
  }

  .row-num-cell,
  .row-del-cell {
    min-width: 32px !important;
    width: 32px;
    text-align: center;
    color: var(--text-muted);
    background: var(--bg-surface-subtle);
  }

  .cell-input {
    width: 100%;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    padding: 4px 5px;
  }

  .cell-input:focus {
    outline: 1.5px solid var(--brand-primary);
    border-radius: 3px;
    background: var(--bg-card);
  }

  .ocr-textarea {
    width: 100%;
    min-height: 280px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12.5px;
    line-height: 1.6;
    resize: vertical;
  }

  /* Sub-tab 3: PDF Toolkit */
  .pdf-meta-strip {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .meta-pill {
    padding: 3px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pill-warn {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border-color: transparent;
  }

  .pill-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
  }

  .pdf-tools-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .tool-tile {
    padding: 12px 13px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .tool-tile-wide {
    grid-column: span 2;
  }

  .tool-tile-head {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--text-primary);
  }

  .tool-tile-desc {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .tool-inline-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .wrap-row {
    flex-wrap: wrap;
  }

  .wrap-row .studio-select {
    width: auto;
    min-width: 210px;
  }

  .range-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .range-row input[type='range'] {
    flex: 1;
  }

  .compact-file-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 180px;
    overflow-y: auto;
  }

  /* Sub-tab 4: Cloud Drive & ID Card */
  .quick-cloud-form {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .quick-cloud-row {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .cloud-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .cloud-search-box {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
  }

  .breadcrumb-row {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--text-muted);
  }

  .crumb-btn {
    background: transparent;
    border: none;
    padding: 2px 6px;
    border-radius: var(--radius-xs);
    color: var(--brand-text);
    font-size: 12px;
    cursor: pointer;
  }

  .crumb-btn:hover {
    background: var(--brand-soft);
  }

  .cloud-entry-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 300px;
    overflow-y: auto;
  }

  .cloud-entry-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .cloud-entry-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    background: transparent;
    border: none;
    padding: 0;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
  }

  .cloud-entry-name {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cloud-entry-meta {
    margin-left: auto;
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .cloud-entry-actions {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .idcard-grid {
    display: grid;
    grid-template-columns: minmax(320px, 1fr) minmax(320px, 1.05fr);
    gap: 14px;
    align-items: start;
  }

  .idcard-controls {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .template-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .template-tile {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    text-align: left;
  }

  .template-tile strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .template-tile span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .template-tile.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
  }

  .template-tile.active strong {
    color: var(--brand-text);
  }

  .id-pick-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .id-side-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .field-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .id-side-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .file-name-inline {
    font-size: 11.5px;
    color: var(--text-muted);
    max-width: 190px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .watermark-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .watermark-input-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .preset-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .preset-chip {
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    background: var(--bg-input);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  .preset-chip:hover {
    border-color: var(--brand-ring);
    color: var(--brand-text);
  }

  .id-export-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .a4-preview-stage {
    width: 100%;
    height: 460px;
    border-radius: var(--radius-md);
    background: var(--bg-stage);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
  }

  .a4-sheet-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    background: #ffffff;
    box-shadow: var(--shadow-md);
    border-radius: var(--radius-xs);
  }

  .a4-empty-hint {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
    text-align: center;
    max-width: 280px;
    font-size: 12.5px;
  }

  .convert-grid {
    display: grid;
    grid-template-columns: minmax(320px, 1.15fr) minmax(300px, 0.95fr);
    gap: 14px;
    align-items: start;
  }

  .batch-list-card,
  .batch-options-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .batch-head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .batch-empty {
    padding: 28px 16px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 8px;
    color: var(--text-muted);
    background: var(--bg-surface-subtle);
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-strong);
  }

  .batch-empty p {
    margin: 0;
    max-width: 380px;
    font-size: 12px;
  }

  .batch-items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 340px;
    overflow-y: auto;
  }

  .batch-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .batch-index {
    padding: 2px 7px;
    border-radius: var(--radius-xs);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 11px;
    font-weight: 700;
  }

  .batch-item-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .batch-name {
    font-size: 12.5px;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-path {
    font-size: 10.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-item-controls {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-left: auto;
  }

  .option-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .checkbox-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .pwd-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .field-hint {
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.45;
    margin: 0;
  }

  .batch-export-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  /* Signature Pad Modal */
  .sign-modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(15, 23, 42, 0.56);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }

  .sign-modal {
    width: min(620px, 96vw);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sign-canvas {
    width: 100%;
    height: 220px;
    border-radius: var(--radius-md);
    border: 1.5px solid var(--border-strong);
    background: #ffffff;
    cursor: crosshair;
    touch-action: none;
  }

  .sign-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sign-placement-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  @media (max-width: 900px) {
    .preview-grid.split,
    .idcard-grid,
    .convert-grid,
    .ocr-workspace-grid,
    .pdf-tools-grid,
    .quick-cloud-row {
      grid-template-columns: minmax(0, 1fr);
    }

    .tool-tile-wide {
      grid-column: span 1;
    }
  }

  @media print {
    :global(body *) {
      visibility: hidden;
    }

    .print-target-card,
    .print-target-card .a4-sheet-img {
      visibility: visible;
    }

    .print-target-card {
      position: fixed;
      inset: 0;
      border: none;
      box-shadow: none;
      padding: 0;
    }

    .print-target-card .stage-card-head {
      display: none;
    }

    .a4-preview-stage {
      height: 100vh;
      border: none;
      background: #ffffff;
      padding: 0;
    }
  }

  .book-pages-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 12px;
    padding-top: 8px;
  }

  .formula-quick-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(720px, 100%);
    flex-wrap: wrap;
    justify-content: center;
  }

  .formula-quick-row .studio-input {
    flex: 1;
    min-width: 260px;
  }

  .formula-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .formula-card {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .formula-card-top {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .formula-latex-code {
    flex: 1;
    min-width: 180px;
    padding: 4px 8px;
    border-radius: 4px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
    color: var(--text-primary);
    overflow-x: auto;
  }

  .oauth-inline-box {
    padding-top: 8px;
    border-top: 1px dashed var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .vault-sync-strip {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
  }

  .diff-table-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 460px;
    overflow-y: auto;
  }

  .diff-row {
    display: grid;
    grid-template-columns: 115px minmax(0, 1fr) minmax(0, 1fr);
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    font-size: 12.5px;
    line-height: 1.55;
  }

  .diff-modified {
    background: rgba(245, 158, 11, 0.08);
    border-color: rgba(245, 158, 11, 0.35);
  }

  .diff-added {
    background: rgba(16, 185, 129, 0.08);
    border-color: rgba(16, 185, 129, 0.35);
  }

  .diff-removed {
    background: rgba(239, 68, 68, 0.08);
    border-color: rgba(239, 68, 68, 0.35);
  }

  .diff-badge-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .risk-chip {
    display: inline-block;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--status-danger);
    color: #ffffff;
    font-size: 10.5px;
    font-weight: 700;
  }

  .diff-side {
    word-break: break-word;
  }

  .sp-removed {
    background: rgba(239, 68, 68, 0.22);
    color: var(--status-danger);
    text-decoration: line-through;
    padding: 0 2px;
    border-radius: 3px;
  }

  .sp-added {
    background: rgba(16, 185, 129, 0.22);
    color: var(--status-success);
    font-weight: 700;
    padding: 0 2px;
    border-radius: 3px;
  }

  .counter-stage {
    height: 460px;
    cursor: crosshair;
  }

  .counter-clickable-img {
    pointer-events: auto;
  }

  .opt-inline-lbl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
  }
</style>
