<script lang="ts">
  import Icon from './Icon.svelte';
  import {
    docLoadImagePreviewFrame,
    docPdfApplyVisualEdits,
    docPdfRenderPagesPreview,
    frameUrl,
    pickLocalImagePath,
    pickMultipleDocumentPaths,
    pickSaveFilePath,
  } from '../lib/api';
  import {
    docPdfInspectForms,
    docPdfStampStraddleSeal,
    type PdfAcroFormField,
    type PdfFormFillItem,
  } from '../lib/apiScannerVaultUltimate';
  import {
    PDF_SIGNING_ALGORITHMS_V18,
    docPdfFillFormsLossless,
    docPdfGenerateSigningCertV18,
    docPdfSignDigital,
    docPdfVerifySignatures,
    type DigitalSignIdentityMode,
    type GeneratedSigningIdentity,
    type PdfSignatureVerifyReport,
    type PdfSigningAlgorithmId,
  } from '../lib/apiDocV17';

  export type PdfStampShape = 'circle' | 'oval' | 'rect';
  export type PdfAnnotationKind =
    | 'whiteout'
    | 'highlight'
    | 'underline'
    | 'text'
    | 'stamp'
    | 'signature';

  export interface DocPoint {
    x: number;
    y: number;
  }

  export interface PdfStampSpec {
    shape: PdfStampShape;
    topText: string;
    centerText: string;
    bottomText: string;
    colorHex: string;
    hasStar: boolean;
  }

  export interface PdfPageAnnotation {
    id: string;
    kind: PdfAnnotationKind;
    x: number;
    y: number;
    w: number;
    h: number;
    text: string;
    colorHex: string;
    fontSize: number;
    opacity: number;
    strokes: DocPoint[][];
    stamp: PdfStampSpec | null;
  }

  export interface PdfVisualPageEdit {
    sourcePageIndex: number | null;
    insertImagePath: string | null;
    rotationDeg: number;
    annotations: PdfPageAnnotation[];
    overlayPngBase64: string | null;
  }

  interface EditablePageCard {
    uid: string;
    label: string;
    sourcePageIndex: number | null;
    insertImagePath: string | null;
    frameId: string;
    origWidth: number;
    origHeight: number;
    rotationDeg: number;
    annotations: PdfPageAnnotation[];
  }

  type EditorTool = 'select' | PdfAnnotationKind | 'straddle';

  interface Props {
    open: boolean;
    pdfPath: string;
    initialPassword?: string;
    onClose: () => void;
    onSaved?: (savedPath: string) => void;
    onNotify?: (msg: string, isError?: boolean) => void;
  }

  let {
    open = false,
    pdfPath = '',
    initialPassword = '',
    onClose,
    onSaved,
    onNotify,
  }: Props = $props();

  const HIGHLIGHT_COLORS: ReadonlyArray<{ hex: string; label: string }> = [
    { hex: '#FACC15', label: '荧光黄' },
    { hex: '#4ADE80', label: '翠绿' },
    { hex: '#38BDF8', label: '天蓝' },
    { hex: '#FB7185', label: '珊瑚粉' },
  ];

  const INK_COLORS: ReadonlyArray<{ hex: string; label: string }> = [
    { hex: '#0F172A', label: '墨黑' },
    { hex: '#1D4ED8', label: '签字蓝' },
    { hex: '#DC2626', label: '批注红' },
  ];

  let pages = $state<EditablePageCard[]>([]);
  let activeIdx = $state(0);
  let loadingMsg = $state('');
  let localError = $state('');
  let unlockPassword = $state('');
  let needsPassword = $state(false);
  let globalWatermark = $state('');

  // Tool & Annotation Draft State
  let activeTool = $state<EditorTool>('whiteout');
  let selectedAnnId = $state<string | null>(null);
  let whiteoutText = $state('');
  let freeTextDraft = $state('批注内容');
  let fontSizePt = $state(16);
  let inkColor = $state('#0F172A');
  let highlightColor = $state('#FACC15');

  // Official Red Stamp Generator State
  let stampShape = $state<PdfStampShape>('circle');
  let stampTopText = $state('示例科技有限公司');
  let stampBottomText = $state('合同专用章');
  let stampCenterText = $state('已审核');
  let stampColor = $state('#DC2626');
  let stampHasStar = $state(true);
  let stampSizeNorm = $state(0.22);

  // Multi-Page Contract Straddle Seal & Tamper-Evident Digest State
  let straddleEnabled = $state(false);
  let straddleYCenterNorm = $state(0.5);
  let straddleSizeNorm = $state(0.24);
  let tamperSealEnabled = $state(false);
  let lastTamperDigest = $state('');

  // Interactive PDF Form (AcroForm), Digital Sign & Verify Drawer State
  let showFormDrawer = $state(false);
  let rightDrawerTab = $state<'form' | 'sign' | 'verify'>('form');
  let acroFields = $state<PdfAcroFormField[]>([]);
  let formAddTamperSeal = $state(true);
  let activeFormFieldName = $state('');

  // Item 12: Cryptographic X.509 / PKCS#7 Digital Sign & Verify State
  let signMode = $state<DigitalSignIdentityMode>('self_issued');
  let signAlgorithm = $state<PdfSigningAlgorithmId>('ecdsa_p256');
  let signCommonName = $state('合同签章人');
  let signOrganization = $state('个人电子签章身份');
  let signEmail = $state('');
  let signReason = $state('确认文档条款并防篡改签封');
  let signLocation = $state('本地签章');
  let signAddVisibleStamp = $state(true);
  let signCertPem = $state('');
  let signKeyPem = $state('');
  let signPkcs12Path = $state('');
  let signPkcs12Password = $state('');
  let generatedCertInfo = $state<GeneratedSigningIdentity | null>(null);
  let verifyReport = $state<PdfSignatureVerifyReport | null>(null);

  // Dragging / Drawing on Canvas
  let overlayCanvasEl = $state<HTMLCanvasElement | null>(null);
  let dragPageFromIdx = $state<number | null>(null);
  let pointerStart = $state<DocPoint | null>(null);
  let pointerCurrent = $state<DocPoint | null>(null);
  let liveStroke = $state<DocPoint[]>([]);
  let movingAnnOffset = $state<{ id: string; dx: number; dy: number } | null>(null);
  let loadedForPath = $state('');

  const activePage = $derived(pages[activeIdx] ?? null);

  const selectedAnnotation = $derived.by(() => {
    const p = activePage;
    if (!p || !selectedAnnId) return null;
    return p.annotations.find((a) => a.id === selectedAnnId) ?? null;
  });

  const activeStageAspect = $derived.by(() => {
    const p = activePage;
    if (!p) return { w: 620, h: 877 };
    const swapped = p.rotationDeg % 180 !== 0;
    const rw = swapped ? p.origHeight : p.origWidth;
    const rh = swapped ? p.origWidth : p.origHeight;
    const maxW = 680;
    const maxH = 760;
    const sc = Math.min(maxW / Math.max(1, rw), maxH / Math.max(1, rh));
    return {
      w: Math.max(240, Math.round(rw * sc)),
      h: Math.max(240, Math.round(rh * sc)),
    };
  });

  $effect(() => {
    if (open && pdfPath && pdfPath !== loadedForPath) {
      unlockPassword = initialPassword;
      void loadPagesFromBackend(pdfPath, initialPassword);
    } else if (!open) {
      loadedForPath = '';
    }
  });

  $effect(() => {
    // Redraw canvas whenever active page, annotations, straddle seal, form fields, or live drag updates
    const _p = activePage;
    const _ps = pointerStart;
    const _pc = pointerCurrent;
    const _ls = liveStroke;
    const _sel = selectedAnnId;
    const _asp = activeStageAspect;
    const _stEn = straddleEnabled;
    const _stY = straddleYCenterNorm;
    const _stSz = straddleSizeNorm;
    const _stTop = stampTopText;
    const _stBot = stampBottomText;
    const _stCtr = stampCenterText;
    const _stShp = stampShape;
    const _stStar = stampHasStar;
    const _fd = showFormDrawer;
    const _af = acroFields;
    const _afSel = activeFormFieldName;
    void _p;
    void _ps;
    void _pc;
    void _ls;
    void _sel;
    void _asp;
    void _stEn;
    void _stY;
    void _stSz;
    void _stTop;
    void _stBot;
    void _stCtr;
    void _stShp;
    void _stStar;
    void _fd;
    void _af;
    void _afSel;
    requestAnimationFrame(() => drawActiveOverlayCanvas());
  });

  function makeUid(prefix: string): string {
    return `${prefix}_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
  }

  function fileBaseName(path: string): string {
    const segs = path.split(/[\\/]/);
    return segs[segs.length - 1] || path;
  }

  async function loadPagesFromBackend(path: string, pwd: string): Promise<void> {
    loadingMsg = '正在解析并渲染 PDF 页面缩略图与高清画布…';
    localError = '';
    needsPassword = false;
    try {
      const previews = await docPdfRenderPagesPreview(path, pwd.trim() || null);
      pages = previews.map((pv, idx) => ({
        uid: makeUid(`p${idx}`),
        label: `第 ${idx + 1} 页`,
        sourcePageIndex: pv.pageIndex,
        insertImagePath: null,
        frameId: pv.frameId,
        origWidth: pv.width,
        origHeight: pv.height,
        rotationDeg: 0,
        annotations: [],
      }));
      activeIdx = 0;
      selectedAnnId = null;
      loadedForPath = path;
      lastTamperDigest = '';
      try {
        acroFields = await docPdfInspectForms(path, pwd.trim() || null);
      } catch {
        acroFields = [];
      }
      try {
        verifyReport = await docPdfVerifySignatures(path);
      } catch {
        verifyReport = null;
      }
    } catch (e) {
      const msg = String(e);
      localError = msg;
      if (msg.includes('密码')) {
        needsPassword = true;
      }
    } finally {
      loadingMsg = '';
    }
  }

  function rotatePage(idx: number, deltaDeg: number): void {
    pages = pages.map((p, i) =>
      i === idx
        ? { ...p, rotationDeg: (((p.rotationDeg + deltaDeg) % 360) + 360) % 360 }
        : p
    );
  }

  function movePage(idx: number, delta: number): void {
    const target = idx + delta;
    if (target < 0 || target >= pages.length) return;
    const next = [...pages];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    pages = next;
    activeIdx = target;
  }

  function duplicatePage(idx: number): void {
    const src = pages[idx];
    if (!src) return;
    const copy: EditablePageCard = {
      ...src,
      uid: makeUid('dup'),
      label: `${src.label} (副本)`,
      annotations: src.annotations.map((a) => ({ ...a, id: makeUid('ann') })),
    };
    const next = [...pages];
    next.splice(idx + 1, 0, copy);
    pages = next;
    activeIdx = idx + 1;
  }

  function deletePage(idx: number): void {
    if (pages.length <= 1) {
      localError = '文档至少需要保留 1 页';
      return;
    }
    pages = pages.filter((_, i) => i !== idx);
    if (activeIdx >= pages.length) {
      activeIdx = Math.max(0, pages.length - 1);
    }
    selectedAnnId = null;
  }

  async function insertExternalImagePage(): Promise<void> {
    const imgPath = await pickLocalImagePath('选择要插入 PDF 的扫描件或图片页');
    if (!imgPath) return;
    loadingMsg = '正在载入插入图片页…';
    localError = '';
    try {
      const pv = await docLoadImagePreviewFrame(imgPath);
      const card: EditablePageCard = {
        uid: makeUid('ins'),
        label: `插图 · ${fileBaseName(imgPath)}`,
        sourcePageIndex: null,
        insertImagePath: imgPath,
        frameId: pv.frameId,
        origWidth: pv.width,
        origHeight: pv.height,
        rotationDeg: 0,
        annotations: [],
      };
      const insertAt = pages.length === 0 ? 0 : activeIdx + 1;
      const next = [...pages];
      next.splice(insertAt, 0, card);
      pages = next;
      activeIdx = insertAt;
      onNotify?.(`已在第 ${insertAt + 1} 页位置插入图片页`);
    } catch (e) {
      localError = `插入图片页失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  function onPageDragStart(idx: number): void {
    dragPageFromIdx = idx;
  }

  function onPageDrop(targetIdx: number): void {
    if (dragPageFromIdx === null || dragPageFromIdx === targetIdx) {
      dragPageFromIdx = null;
      return;
    }
    const next = [...pages];
    const [moved] = next.splice(dragPageFromIdx, 1);
    next.splice(targetIdx, 0, moved);
    pages = next;
    activeIdx = targetIdx;
    dragPageFromIdx = null;
  }

  function canvasNormPoint(e: PointerEvent): DocPoint {
    if (!overlayCanvasEl) return { x: 0.5, y: 0.5 };
    const rect = overlayCanvasEl.getBoundingClientRect();
    return {
      x: Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))),
      y: Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height))),
    };
  }

  function hitTestAnnotation(pt: DocPoint): PdfPageAnnotation | null {
    const p = activePage;
    if (!p) return null;
    for (let i = p.annotations.length - 1; i >= 0; i -= 1) {
      const a = p.annotations[i];
      if (pt.x >= a.x && pt.x <= a.x + a.w && pt.y >= a.y && pt.y <= a.y + a.h) {
        return a;
      }
    }
    return null;
  }

  function pushAnnotationToActivePage(ann: PdfPageAnnotation): void {
    pages = pages.map((p, i) =>
      i === activeIdx ? { ...p, annotations: [...p.annotations, ann] } : p
    );
    selectedAnnId = ann.id;
  }

  function updateSelectedAnnotationText(newText: string): void {
    if (!selectedAnnId) return;
    pages = pages.map((p, i) =>
      i === activeIdx
        ? {
            ...p,
            annotations: p.annotations.map((a) =>
              a.id === selectedAnnId ? { ...a, text: newText } : a
            ),
          }
        : p
    );
  }

  function removeSelectedAnnotation(): void {
    if (!selectedAnnId) return;
    pages = pages.map((p, i) =>
      i === activeIdx
        ? { ...p, annotations: p.annotations.filter((a) => a.id !== selectedAnnId) }
        : p
    );
    selectedAnnId = null;
  }

  function undoLastAnnotation(): void {
    const p = activePage;
    if (!p || p.annotations.length === 0) return;
    pages = pages.map((card, i) =>
      i === activeIdx ? { ...card, annotations: card.annotations.slice(0, -1) } : card
    );
    selectedAnnId = null;
  }

  function clearPageAnnotations(): void {
    pages = pages.map((card, i) => (i === activeIdx ? { ...card, annotations: [] } : card));
    selectedAnnId = null;
  }

  function onCanvasPointerDown(e: PointerEvent): void {
    if (!activePage || !overlayCanvasEl) return;
    e.preventDefault();
    overlayCanvasEl.setPointerCapture?.(e.pointerId);
    const pt = canvasNormPoint(e);

    if (activeTool === 'select') {
      const hit = hitTestAnnotation(pt);
      selectedAnnId = hit ? hit.id : null;
      if (hit) {
        movingAnnOffset = { id: hit.id, dx: pt.x - hit.x, dy: pt.y - hit.y };
      }
      return;
    }

    if (activeTool === 'straddle') {
      straddleEnabled = true;
      straddleYCenterNorm = Math.max(0.1, Math.min(0.9, pt.y));
      return;
    }

    if (activeTool === 'stamp') {
      const aspect = activeStageAspect.w / Math.max(1, activeStageAspect.h);
      const sw = stampShape === 'oval' ? stampSizeNorm * 1.32 : stampSizeNorm;
      const sh =
        stampShape === 'circle'
          ? sw * aspect
          : stampShape === 'oval'
            ? stampSizeNorm * 0.88 * aspect
            : stampSizeNorm * 0.62 * aspect;
      const x = Math.max(0, Math.min(1 - sw, pt.x - sw * 0.5));
      const y = Math.max(0, Math.min(1 - sh, pt.y - sh * 0.5));
      pushAnnotationToActivePage({
        id: makeUid('stamp'),
        kind: 'stamp',
        x,
        y,
        w: sw,
        h: sh,
        text: '',
        colorHex: stampColor,
        fontSize: 14,
        opacity: 0.88,
        strokes: [],
        stamp: {
          shape: stampShape,
          topText: stampTopText,
          centerText: stampCenterText,
          bottomText: stampBottomText,
          colorHex: stampColor,
          hasStar: stampHasStar,
        },
      });
      return;
    }

    if (activeTool === 'text') {
      const txt = freeTextDraft.trim() || '批注文字';
      pushAnnotationToActivePage({
        id: makeUid('txt'),
        kind: 'text',
        x: Math.min(0.92, pt.x),
        y: Math.min(0.94, pt.y),
        w: Math.min(0.45, 1 - pt.x),
        h: 0.08,
        text: txt,
        colorHex: inkColor,
        fontSize: fontSizePt,
        opacity: 1,
        strokes: [],
        stamp: null,
      });
      return;
    }

    if (activeTool === 'signature') {
      liveStroke = [pt];
      pointerStart = pt;
      pointerCurrent = pt;
      return;
    }

    pointerStart = pt;
    pointerCurrent = pt;
  }

  function onCanvasPointerMove(e: PointerEvent): void {
    const pt = canvasNormPoint(e);
    if (movingAnnOffset) {
      const { id, dx, dy } = movingAnnOffset;
      pages = pages.map((p, i) =>
        i === activeIdx
          ? {
              ...p,
              annotations: p.annotations.map((a) =>
                a.id === id
                  ? {
                      ...a,
                      x: Math.max(0, Math.min(1 - a.w, pt.x - dx)),
                      y: Math.max(0, Math.min(1 - a.h, pt.y - dy)),
                    }
                  : a
              ),
            }
          : p
      );
      return;
    }
    if (!pointerStart) return;
    pointerCurrent = pt;
    if (activeTool === 'signature') {
      liveStroke = [...liveStroke, pt];
    }
  }

  function onCanvasPointerUp(): void {
    if (movingAnnOffset) {
      movingAnnOffset = null;
      return;
    }
    if (!pointerStart || !pointerCurrent) {
      pointerStart = null;
      pointerCurrent = null;
      liveStroke = [];
      return;
    }

    if (activeTool === 'signature') {
      if (liveStroke.length >= 2) {
        const xs = liveStroke.map((p) => p.x);
        const ys = liveStroke.map((p) => p.y);
        const minX = Math.min(...xs);
        const maxX = Math.max(...xs);
        const minY = Math.min(...ys);
        const maxY = Math.max(...ys);
        pushAnnotationToActivePage({
          id: makeUid('sig'),
          kind: 'signature',
          x: Math.max(0, minX - 0.01),
          y: Math.max(0, minY - 0.01),
          w: Math.max(0.03, maxX - minX + 0.02),
          h: Math.max(0.03, maxY - minY + 0.02),
          text: '',
          colorHex: inkColor,
          fontSize: 16,
          opacity: 0.95,
          strokes: [liveStroke],
          stamp: null,
        });
      }
      pointerStart = null;
      pointerCurrent = null;
      liveStroke = [];
      return;
    }

    const x0 = Math.min(pointerStart.x, pointerCurrent.x);
    const y0 = Math.min(pointerStart.y, pointerCurrent.y);
    const w = Math.abs(pointerCurrent.x - pointerStart.x);
    const h = Math.abs(pointerCurrent.y - pointerStart.y);

    if (w >= 0.012 || h >= 0.008) {
      if (activeTool === 'whiteout') {
        pushAnnotationToActivePage({
          id: makeUid('wo'),
          kind: 'whiteout',
          x: x0,
          y: y0,
          w: Math.max(0.03, w),
          h: Math.max(0.022, h),
          text: whiteoutText,
          colorHex: inkColor,
          fontSize: fontSizePt,
          opacity: 1,
          strokes: [],
          stamp: null,
        });
      } else if (activeTool === 'highlight') {
        pushAnnotationToActivePage({
          id: makeUid('hl'),
          kind: 'highlight',
          x: x0,
          y: y0,
          w: Math.max(0.03, w),
          h: Math.max(0.02, h),
          text: '',
          colorHex: highlightColor,
          fontSize: 16,
          opacity: 0.38,
          strokes: [],
          stamp: null,
        });
      } else if (activeTool === 'underline') {
        pushAnnotationToActivePage({
          id: makeUid('ul'),
          kind: 'underline',
          x: x0,
          y: y0,
          w: Math.max(0.03, w),
          h: Math.max(0.012, h),
          text: '',
          colorHex: inkColor === '#0F172A' ? '#DC2626' : inkColor,
          fontSize: 16,
          opacity: 0.95,
          strokes: [],
          stamp: null,
        });
      }
    }

    pointerStart = null;
    pointerCurrent = null;
  }

  function drawFivePointStar(
    ctx: CanvasRenderingContext2D,
    cx: number,
    cy: number,
    outerR: number,
    color: string
  ): void {
    const innerR = outerR * 0.382;
    ctx.save();
    ctx.beginPath();
    for (let i = 0; i < 10; i += 1) {
      const ang = -Math.PI / 2 + (i * Math.PI) / 5;
      const r = i % 2 === 0 ? outerR : innerR;
      const px = cx + Math.cos(ang) * r;
      const py = cy + Math.sin(ang) * r;
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
    ctx.restore();
  }

  function drawRedOfficialStampOnCtx(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    spec: PdfStampSpec,
    opacity: number
  ): void {
    ctx.save();
    ctx.globalAlpha = opacity;
    const color = spec.colorHex || '#DC2626';
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    const cx = x + w * 0.5;
    const cy = y + h * 0.5;

    if (spec.shape === 'circle' || spec.shape === 'oval') {
      const rx = spec.shape === 'circle' ? Math.min(w, h) * 0.46 : w * 0.46;
      const ry = spec.shape === 'circle' ? rx : h * 0.44;
      const ringW = Math.max(2, Math.min(rx, ry) * 0.065);

      ctx.lineWidth = ringW;
      ctx.beginPath();
      ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      ctx.stroke();

      ctx.lineWidth = Math.max(1, ringW * 0.32);
      ctx.beginPath();
      ctx.ellipse(cx, cy, rx - ringW * 1.15, ry - ringW * 1.15, 0, 0, Math.PI * 2);
      ctx.stroke();

      if (spec.hasStar) {
        drawFivePointStar(ctx, cx, cy, Math.min(rx, ry) * 0.27, color);
      } else if (spec.centerText.trim()) {
        const cSz = Math.max(10, Math.round(Math.min(rx, ry) * 0.26));
        ctx.font = `700 ${cSz}px "Microsoft YaHei", "PingFang SC", sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(spec.centerText.trim(), cx, cy);
      }

      // Arc curved unit name along upper rim
      const chars = Array.from(spec.topText.trim());
      if (chars.length > 0) {
        const arcR = Math.min(rx, ry) * 0.72;
        const fSz = Math.max(9, Math.round(Math.min(rx, ry) * 0.19));
        ctx.font = `700 ${fSz}px "Microsoft YaHei", "PingFang SC", serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        const totalSpan = Math.min(Math.PI * 1.28, Math.max(0.5, (chars.length - 1) * 0.24));
        const startAng = -Math.PI / 2 - totalSpan / 2;
        const step = chars.length > 1 ? totalSpan / (chars.length - 1) : 0;
        chars.forEach((ch, idx) => {
          const ang = chars.length === 1 ? -Math.PI / 2 : startAng + idx * step;
          const tx = cx + Math.cos(ang) * (spec.shape === 'oval' ? rx * 0.72 : arcR);
          const ty = cy + Math.sin(ang) * (spec.shape === 'oval' ? ry * 0.70 : arcR);
          ctx.save();
          ctx.translate(tx, ty);
          ctx.rotate(ang + Math.PI / 2);
          ctx.fillText(ch, 0, 0);
          ctx.restore();
        });
      }

      if (spec.bottomText.trim()) {
        const bSz = Math.max(9, Math.round(Math.min(rx, ry) * 0.18));
        ctx.font = `700 ${bSz}px "Microsoft YaHei", "PingFang SC", sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(spec.bottomText.trim(), cx, cy + ry * 0.56);
      }
    } else {
      const bw = Math.max(2.5, Math.min(w, h) * 0.065);
      ctx.lineWidth = bw;
      ctx.strokeRect(x + bw, y + bw, w - bw * 2, h - bw * 2);
      const label =
        [spec.topText.trim(), spec.bottomText.trim()].filter(Boolean).join('\n') ||
        spec.centerText.trim() ||
        '已核准';
      const lines = label.split('\n');
      const fSz = Math.max(11, Math.round((h * 0.52) / Math.max(1, lines.length)));
      ctx.font = `700 ${fSz}px "Microsoft YaHei", "PingFang SC", serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      lines.forEach((ln, idx) => {
        const ly = cy + (idx - (lines.length - 1) / 2) * (fSz * 1.18);
        ctx.fillText(ln, cx, ly);
      });
    }
    ctx.restore();
  }

  function renderAnnotationsTo2dContext(
    ctx: CanvasRenderingContext2D,
    cw: number,
    ch: number,
    anns: PdfPageAnnotation[],
    scaleFactor: number,
    drawSelectionOutlines: boolean
  ): void {
    ctx.clearRect(0, 0, cw, ch);
    for (const ann of anns) {
      const x = ann.x * cw;
      const y = ann.y * ch;
      const w = ann.w * cw;
      const h = ann.h * ch;

      if (ann.kind === 'whiteout') {
        ctx.save();
        ctx.fillStyle = '#FFFFFF';
        ctx.fillRect(x, y, w, h);
        if (ann.text.trim()) {
          const pxSz = Math.max(10, Math.round(ann.fontSize * scaleFactor));
          ctx.fillStyle = ann.colorHex || '#0F172A';
          ctx.font = `600 ${pxSz}px "Microsoft YaHei", "PingFang SC", system-ui, sans-serif`;
          ctx.textBaseline = 'middle';
          ctx.fillText(ann.text, x + 4 * scaleFactor, y + h * 0.52);
        }
        ctx.restore();
      } else if (ann.kind === 'highlight') {
        ctx.save();
        ctx.globalAlpha = ann.opacity || 0.36;
        ctx.fillStyle = ann.colorHex || '#FACC15';
        ctx.fillRect(x, y, w, h);
        ctx.restore();
      } else if (ann.kind === 'underline') {
        ctx.save();
        ctx.strokeStyle = ann.colorHex || '#DC2626';
        ctx.lineWidth = Math.max(2, 2.6 * scaleFactor);
        ctx.beginPath();
        ctx.moveTo(x, y + h);
        ctx.lineTo(x + w, y + h);
        ctx.stroke();
        ctx.restore();
      } else if (ann.kind === 'text') {
        ctx.save();
        const pxSz = Math.max(11, Math.round(ann.fontSize * scaleFactor));
        ctx.fillStyle = ann.colorHex || '#0F172A';
        ctx.font = `600 ${pxSz}px "Microsoft YaHei", "PingFang SC", system-ui, sans-serif`;
        ctx.textBaseline = 'top';
        const lines = ann.text.split('\n');
        lines.forEach((ln, idx) => {
          ctx.fillText(ln, x, y + idx * pxSz * 1.28);
        });
        ctx.restore();
      } else if (ann.kind === 'stamp' && ann.stamp) {
        drawRedOfficialStampOnCtx(ctx, x, y, w, h, ann.stamp, ann.opacity || 0.88);
      } else if (ann.kind === 'signature') {
        ctx.save();
        ctx.strokeStyle = ann.colorHex || '#0F172A';
        ctx.lineWidth = Math.max(2, 2.8 * scaleFactor);
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        for (const stroke of ann.strokes) {
          if (stroke.length === 0) continue;
          ctx.beginPath();
          ctx.moveTo(stroke[0].x * cw, stroke[0].y * ch);
          for (let i = 1; i < stroke.length; i += 1) {
            ctx.lineTo(stroke[i].x * cw, stroke[i].y * ch);
          }
          ctx.stroke();
        }
        ctx.restore();
      }

      if (drawSelectionOutlines && ann.id === selectedAnnId) {
        ctx.save();
        ctx.strokeStyle = '#2563EB';
        ctx.lineWidth = 1.6;
        ctx.setLineDash([5, 4]);
        ctx.strokeRect(x - 2, y - 2, w + 4, h + 4);
        ctx.restore();
      }
    }
  }

  function drawActiveOverlayCanvas(): void {
    if (!overlayCanvasEl || !activePage) return;
    const ctx = overlayCanvasEl.getContext('2d');
    if (!ctx) return;
    const cw = overlayCanvasEl.width;
    const ch = overlayCanvasEl.height;

    renderAnnotationsTo2dContext(ctx, cw, ch, activePage.annotations, 1, true);

    // Draw live Multi-Page Contract Straddle Seal slice flush to right margin (1/N strip)
    if (straddleEnabled && pages.length > 0) {
      const nPages = Math.max(1, pages.length);
      const minDim = Math.min(cw, ch);
      const sealH = Math.max(44, minDim * straddleSizeNorm);
      const masterW =
        stampShape === 'oval'
          ? sealH * 1.35
          : stampShape === 'rect'
            ? sealH * 1.25
            : sealH;
      const sx0 = (activeIdx * masterW) / nPages;
      const sx1 = ((activeIdx + 1) * masterW) / nPages;
      const stripW = Math.max(4, sx1 - sx0);
      const dstX0 = cw - stripW;
      const dstY0 = Math.max(0, Math.min(ch - sealH, ch * straddleYCenterNorm - sealH * 0.5));

      ctx.save();
      ctx.beginPath();
      ctx.rect(dstX0, dstY0, stripW, sealH);
      ctx.clip();
      drawRedOfficialStampOnCtx(
        ctx,
        dstX0 - sx0,
        dstY0,
        masterW,
        sealH,
        {
          shape: stampShape,
          topText: stampTopText,
          centerText: stampCenterText,
          bottomText: stampBottomText,
          colorHex: stampColor,
          hasStar: stampHasStar,
        },
        0.88
      );
      ctx.restore();

      ctx.save();
      ctx.strokeStyle = 'rgba(220, 38, 38, 0.55)';
      ctx.lineWidth = 1.2;
      ctx.setLineDash([4, 3]);
      ctx.strokeRect(dstX0, dstY0, stripW, sealH);
      ctx.restore();
    }

    // Draw detected AcroForm field bounding boxes when form drawer is active
    if (showFormDrawer && acroFields.length > 0) {
      const pageIdx = activePage.sourcePageIndex ?? activeIdx;
      for (const fld of acroFields) {
        if (fld.pageIndex !== pageIdx) continue;
        const [nx, ny, nw, nh] = fld.rectNorm;
        const fx = nx * cw;
        const fy = ny * ch;
        const fw = Math.max(18, nw * cw);
        const fh = Math.max(14, nh * ch);
        const isSel = fld.name === activeFormFieldName;
        ctx.save();
        ctx.fillStyle = isSel ? 'rgba(37, 99, 235, 0.14)' : 'rgba(14, 165, 233, 0.08)';
        ctx.fillRect(fx, fy, fw, fh);
        ctx.strokeStyle = isSel ? '#2563EB' : '#0284C7';
        ctx.lineWidth = isSel ? 2 : 1.3;
        ctx.strokeRect(fx, fy, fw, fh);
        if (fld.kind === 'checkbox') {
          if (fld.checked) {
            ctx.strokeStyle = '#1D4ED8';
            ctx.lineWidth = 2;
            ctx.beginPath();
            ctx.moveTo(fx + fw * 0.2, fy + fh * 0.52);
            ctx.lineTo(fx + fw * 0.44, fy + fh * 0.78);
            ctx.lineTo(fx + fw * 0.82, fy + fh * 0.22);
            ctx.stroke();
          }
        } else if (fld.value.trim()) {
          const pxSz = Math.max(10, Math.min(16, Math.round(fh * 0.62)));
          ctx.fillStyle = '#0F172A';
          ctx.font = `600 ${pxSz}px "Microsoft YaHei", "PingFang SC", sans-serif`;
          ctx.textBaseline = 'middle';
          ctx.fillText(fld.value.trim(), fx + 3, fy + fh * 0.54);
        }
        ctx.restore();
      }
    }

    // Draw live rubberband / freehand stroke while dragging
    if (pointerStart && pointerCurrent) {
      ctx.save();
      if (activeTool === 'signature' && liveStroke.length > 0) {
        ctx.strokeStyle = inkColor;
        ctx.lineWidth = 2.8;
        ctx.lineCap = 'round';
        ctx.beginPath();
        ctx.moveTo(liveStroke[0].x * cw, liveStroke[0].y * ch);
        for (let i = 1; i < liveStroke.length; i += 1) {
          ctx.lineTo(liveStroke[i].x * cw, liveStroke[i].y * ch);
        }
        ctx.stroke();
      } else {
        const rx = Math.min(pointerStart.x, pointerCurrent.x) * cw;
        const ry = Math.min(pointerStart.y, pointerCurrent.y) * ch;
        const rw = Math.abs(pointerCurrent.x - pointerStart.x) * cw;
        const rh = Math.abs(pointerCurrent.y - pointerStart.y) * ch;
        if (activeTool === 'whiteout') {
          ctx.fillStyle = 'rgba(255, 255, 255, 0.92)';
          ctx.fillRect(rx, ry, rw, rh);
          ctx.strokeStyle = '#2563EB';
          ctx.strokeRect(rx, ry, rw, rh);
        } else if (activeTool === 'highlight') {
          ctx.globalAlpha = 0.38;
          ctx.fillStyle = highlightColor;
          ctx.fillRect(rx, ry, rw, rh);
        } else if (activeTool === 'underline') {
          ctx.strokeStyle = '#DC2626';
          ctx.lineWidth = 3;
          ctx.beginPath();
          ctx.moveTo(rx, ry + rh);
          ctx.lineTo(rx + rw, ry + rh);
          ctx.stroke();
        }
      }
      ctx.restore();
    }
  }

  function buildHighResOverlayBase64(card: EditablePageCard): string | null {
    if (card.annotations.length === 0) return null;
    const swapped = card.rotationDeg % 180 !== 0;
    const targetW = Math.min(2200, Math.max(800, swapped ? card.origHeight : card.origWidth));
    const targetH = Math.min(2200, Math.max(800, swapped ? card.origWidth : card.origHeight));
    const offscreen = document.createElement('canvas');
    offscreen.width = targetW;
    offscreen.height = targetH;
    const ctx = offscreen.getContext('2d');
    if (!ctx) return null;
    const scaleFactor = targetW / Math.max(320, activeStageAspect.w);
    renderAnnotationsTo2dContext(ctx, targetW, targetH, card.annotations, scaleFactor, false);
    return offscreen.toDataURL('image/png');
  }

  async function inspectPdfFormsNow(): Promise<void> {
    if (!pdfPath) return;
    loadingMsg = '正在识别 PDF 交互式表单字段…';
    localError = '';
    try {
      acroFields = await docPdfInspectForms(pdfPath, unlockPassword.trim() || null);
      showFormDrawer = true;
      if (acroFields.length === 0) {
        onNotify?.('当前 PDF 未检出内置交互表单，您仍可使用「自由文字 / 涂改液改字」在任意位置填表');
      } else {
        onNotify?.(`已识别出 ${acroFields.length} 个 PDF 表单可填字段`);
      }
    } catch (e) {
      localError = `识别 PDF 表单失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  function updateAcroFieldText(fieldName: string, val: string): void {
    acroFields = acroFields.map((f) => (f.name === fieldName ? { ...f, value: val } : f));
  }

  function updateAcroFieldChecked(fieldName: string, checked: boolean): void {
    acroFields = acroFields.map((f) =>
      f.name === fieldName ? { ...f, checked, value: checked ? 'Yes' : 'Off' } : f
    );
  }

  function focusAcroFieldPage(fld: PdfAcroFormField): void {
    activeFormFieldName = fld.name;
    const foundIdx = pages.findIndex((p) => p.sourcePageIndex === fld.pageIndex);
    if (foundIdx >= 0) {
      activeIdx = foundIdx;
    }
  }

  async function exportFilledFormPdf(): Promise<void> {
    if (!pdfPath) return;
    const stem = fileBaseName(pdfPath).replace(/\.pdf$/i, '') || '表单填写文档';
    const target = await pickSaveFilePath(`${stem}_已填表.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;

    loadingMsg = '正在以无损增量更新方式将填写的表单字段写入标准 PDF…';
    localError = '';
    try {
      const updates: PdfFormFillItem[] = acroFields.map((f) => ({
        name: f.name,
        value: f.value,
        checked: f.kind === 'checkbox' ? f.checked : null,
      }));
      const res = await docPdfFillFormsLossless({
        pdfPath,
        password: unlockPassword.trim() || null,
        updates,
        addTamperSeal: formAddTamperSeal,
        targetPath: target,
      });
      lastTamperDigest = res.sha256Digest;
      const modeTip = res.losslessIncremental
        ? '（无损增量更新，100% 保留原文矢量字库与书签链接）'
        : '';
      const sealMsg = formAddTamperSeal
        ? ` · 摘要 ${res.sha256Digest.slice(0, 16)}…`
        : '';
      onNotify?.(
        `已导出填写后的 PDF（共写入 ${res.filledCount} 项）${modeTip}${sealMsg}：${res.savedPath}`
      );
      onSaved?.(res.savedPath);
      onClose();
    } catch (e) {
      localError = `导出已填表 PDF 失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  async function generateLocalSigningCertNow(): Promise<void> {
    loadingMsg = '正在生成本地自签发 X.509 数字证书与私钥…';
    localError = '';
    try {
      const ident = await docPdfGenerateSigningCertV18({
        commonName: signCommonName.trim() || '本地签章人',
        organization: signOrganization.trim() || '个人签章身份',
        email: signEmail.trim() || null,
        validityDays: 365,
        algorithm: signAlgorithm,
      });
      generatedCertInfo = ident;
      signCertPem = ident.certPem;
      signKeyPem = ident.privateKeyPem;
      const algoLabel =
        PDF_SIGNING_ALGORITHMS_V18.find((a) => a.id === signAlgorithm)?.label ?? signAlgorithm;
      onNotify?.(
        `已生成 ${algoLabel} 数字签章身份（指纹 ${ident.sha256Fingerprint.slice(0, 16)}…）`
      );
    } catch (e) {
      localError = `生成本地签章证书失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  async function pickPkcs12CertFile(): Promise<void> {
    const picked = await pickMultipleDocumentPaths('选择 PKCS#12 数字证书文件 (.p12 / .pfx)', [
      'p12',
      'pfx',
    ]);
    if (picked.length > 0) {
      signPkcs12Path = picked[0];
    }
  }

  async function signPdfDigitallyNow(): Promise<void> {
    if (!pdfPath) return;
    const stem = fileBaseName(pdfPath).replace(/\.pdf$/i, '') || '数字签章文档';
    const target = await pickSaveFilePath(`${stem}_数字签章.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;

    loadingMsg = '正在执行密码学数字签章并追加防篡改增量签封…';
    localError = '';
    try {
      const res = await docPdfSignDigital({
        pdfPath,
        password: unlockPassword.trim() || null,
        mode: signMode,
        signerName: signCommonName.trim() || '本地签章人',
        organization: signOrganization.trim() || null,
        email: signEmail.trim() || null,
        algorithm: signMode === 'self_issued' ? signAlgorithm : null,
        certPem: signMode === 'pem' ? signCertPem : null,
        keyPem: signMode === 'pem' ? signKeyPem : null,
        pkcs12Path: signMode === 'pkcs12' ? signPkcs12Path : null,
        pkcs12Password: signMode === 'pkcs12' ? signPkcs12Password : null,
        reason: signReason.trim() || null,
        location: signLocation.trim() || null,
        visibleStamp: signAddVisibleStamp
          ? {
              pageIndex: activePage?.sourcePageIndex ?? activeIdx,
              rectNorm: [0.56, 0.78, 0.36, 0.12],
            }
          : null,
        targetPath: target,
      });
      lastTamperDigest = res.sha256Digest;
      onNotify?.(`已完成数字签章（签章人：${res.signerCn}）：${res.savedPath}`);
      onSaved?.(res.savedPath);
      try {
        verifyReport = await docPdfVerifySignatures(res.savedPath);
        rightDrawerTab = 'verify';
        showFormDrawer = true;
      } catch {
        // Non-fatal
      }
    } catch (e) {
      localError = `PDF 数字签章失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  async function verifyPdfSignaturesNow(): Promise<void> {
    if (!pdfPath) return;
    loadingMsg = '正在校验 PDF 全部数字签名字节范围与证书完整性…';
    localError = '';
    try {
      verifyReport = await docPdfVerifySignatures(pdfPath);
      showFormDrawer = true;
      rightDrawerTab = 'verify';
      if (verifyReport.totalSignatures === 0) {
        onNotify?.('当前 PDF 未检出数字签名');
      } else if (verifyReport.allValid) {
        onNotify?.(`验真通过：全部 ${verifyReport.totalSignatures} 处数字签名完整有效`);
      } else {
        onNotify?.('警告：检测到文档在签名范围内被篡改或签名校验失败', true);
      }
    } catch (e) {
      localError = `验证数字签名失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }

  async function saveEditedPdf(): Promise<void> {
    if (!pdfPath || pages.length === 0) return;
    const stem = fileBaseName(pdfPath).replace(/\.pdf$/i, '') || 'PDF编辑文档';
    const suffix = straddleEnabled ? '_骑缝签章' : '_已编辑';
    const target = await pickSaveFilePath(`${stem}${suffix}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;

    loadingMsg = straddleEnabled
      ? `正在跨 ${pages.length} 页连续切分合成骑缝公章并导出标准 PDF…`
      : `正在合成 ${pages.length} 页排版、涂改与电子印章并导出标准 PDF…`;
    localError = '';
    try {
      const edits: PdfVisualPageEdit[] = pages.map((card) => ({
        sourcePageIndex: card.sourcePageIndex,
        insertImagePath: card.insertImagePath,
        rotationDeg: card.rotationDeg,
        annotations: card.annotations,
        overlayPngBase64: buildHighResOverlayBase64(card),
      }));

      if (straddleEnabled || tamperSealEnabled) {
        const res = await docPdfStampStraddleSeal({
          pdfPath,
          password: unlockPassword.trim() || null,
          edits,
          straddleSeal: straddleEnabled
            ? {
                stamp: {
                  shape: stampShape,
                  topText: stampTopText,
                  centerText: stampCenterText,
                  bottomText: stampBottomText,
                  colorHex: stampColor,
                  hasStar: stampHasStar,
                },
                yCenterNorm: straddleYCenterNorm,
                sealSizeNorm: straddleSizeNorm,
                opacity: 0.88,
              }
            : null,
          watermarkText: globalWatermark.trim() || null,
          addTamperSeal: tamperSealEnabled,
          targetPath: target,
        });
        lastTamperDigest = res.sha256Digest;
        const digestHint = tamperSealEnabled
          ? ` · 防伪核验摘要 ${res.sha256Digest.slice(0, 16)}…`
          : '';
        onNotify?.(`已保存骑缝签章 PDF（共 ${res.pageCount} 页${digestHint}）：${res.savedPath}`);
        onSaved?.(res.savedPath);
        onClose();
        return;
      }

      const saved = await docPdfApplyVisualEdits(
        pdfPath,
        unlockPassword.trim() || null,
        edits,
        globalWatermark.trim() || null,
        target
      );
      onNotify?.(`已保存可视化编辑后的 PDF：${saved}`);
      onSaved?.(saved);
      onClose();
    } catch (e) {
      localError = `导出编辑后 PDF 失败：${String(e)}`;
    } finally {
      loadingMsg = '';
    }
  }
</script>

{#if open}
  <div
    class="pdf-editor-backdrop"
    role="presentation"
    onkeydown={(e) => {
      if (e.key === 'Escape' && !loadingMsg) onClose();
    }}
  >
    <div
      class="card pdf-editor-modal"
      role="dialog"
      aria-modal="true"
      aria-label="PDF 可视化页面编排与涂改签章工作台"
    >
      <!-- Top Header -->
      <header class="editor-head">
        <div class="editor-head-title">
          <Icon name="layers" size={17} />
          <strong>PDF 可视化页面编排、涂改液改字与电子红章工作台</strong>
          {#if pdfPath}
            <span class="file-tag mono">{fileBaseName(pdfPath)} · 共 {pages.length} 页</span>
          {/if}
        </div>
        <div class="editor-head-actions">
          <button
            type="button"
            class={`btn btn-sm ${showFormDrawer && rightDrawerTab === 'form' ? 'btn-soft' : 'btn-secondary'}`}
            aria-label="识别并无损填写 PDF 交互表单字段"
            disabled={Boolean(loadingMsg)}
            onclick={() => {
              if (showFormDrawer && rightDrawerTab === 'form') {
                showFormDrawer = false;
              } else {
                rightDrawerTab = 'form';
                if (acroFields.length === 0) {
                  void inspectPdfFormsNow();
                } else {
                  showFormDrawer = true;
                }
              }
            }}
          >
            <Icon name="file-text" size={13} />
            <span>表单填写{acroFields.length > 0 ? ` (${acroFields.length})` : ''}</span>
          </button>
          <button
            type="button"
            class={`btn btn-sm ${showFormDrawer && rightDrawerTab === 'sign' ? 'btn-soft' : 'btn-secondary'}`}
            aria-label="打开 PDF 数字证书签章面板"
            disabled={Boolean(loadingMsg)}
            onclick={() => {
              if (showFormDrawer && rightDrawerTab === 'sign') {
                showFormDrawer = false;
              } else {
                rightDrawerTab = 'sign';
                showFormDrawer = true;
              }
            }}
          >
            <Icon name="key" size={13} />
            <span>数字签章</span>
          </button>
          <button
            type="button"
            class={`btn btn-sm ${showFormDrawer && rightDrawerTab === 'verify' ? 'btn-soft' : 'btn-secondary'}`}
            aria-label="打开 PDF 数字签名验真面板"
            disabled={Boolean(loadingMsg)}
            onclick={() => {
              if (showFormDrawer && rightDrawerTab === 'verify') {
                showFormDrawer = false;
              } else {
                void verifyPdfSignaturesNow();
              }
            }}
          >
            <Icon name="shield-check" size={13} />
            <span>签名验真{verifyReport && verifyReport.totalSignatures > 0 ? ` (${verifyReport.totalSignatures})` : ''}</span>
          </button>
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            aria-label="插入外部图片作为新页面"
            disabled={Boolean(loadingMsg)}
            onclick={insertExternalImagePage}
          >
            <Icon name="plus" size={13} />
            <span>插入图片页</span>
          </button>
          <label class="opt-inline">
            <input
              type="checkbox"
              aria-label="导出时附加 SHA-256 防伪核验签封"
              bind:checked={tamperSealEnabled}
            />
            <span>防伪签封</span>
          </label>
          <button
            type="button"
            class="btn btn-primary btn-sm"
            aria-label="保存并导出编辑后的 PDF"
            disabled={pages.length === 0 || Boolean(loadingMsg)}
            onclick={saveEditedPdf}
          >
            <Icon name="save" size={13} />
            <span>{straddleEnabled ? '导出骑缝签章 PDF' : '导出编辑后 PDF'}</span>
          </button>
          <button
            type="button"
            class="btn-icon"
            aria-label="关闭 PDF 可视化编辑器"
            disabled={Boolean(loadingMsg)}
            onclick={onClose}
          >
            <Icon name="x" size={16} />
          </button>
        </div>
      </header>

      {#if loadingMsg}
        <div class="editor-banner banner-busy" role="status">
          <Icon name="loader" size={14} />
          <span>{loadingMsg}</span>
        </div>
      {:else if localError}
        <div class="editor-banner banner-err" role="alert">
          <Icon name="alert-triangle" size={14} />
          <span>{localError}</span>
          {#if needsPassword}
            <input
              type="password"
              class="mini-input"
              placeholder="输入 PDF 打开密码"
              aria-label="输入加密 PDF 解锁密码"
              bind:value={unlockPassword}
            />
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="解锁并载入加密 PDF"
              onclick={() => loadPagesFromBackend(pdfPath, unlockPassword)}
            >
              解锁载入
            </button>
          {/if}
        </div>
      {/if}

      <!-- Tool Palette Bar -->
      <div class="editor-tool-strip">
        <div class="tool-pills" role="radiogroup" aria-label="页面标注与涂改工具">
          <button
            type="button"
            aria-label="切换到选择与移动标注工具"
            class={`tool-btn ${activeTool === 'select' ? 'active' : ''}`}
            onclick={() => (activeTool = 'select')}
          >
            <Icon name="maximize" size={13} />
            <span>选择移动</span>
          </button>
          <button
            type="button"
            aria-label="切换到涂改液改字工具"
            class={`tool-btn ${activeTool === 'whiteout' ? 'active' : ''}`}
            onclick={() => (activeTool = 'whiteout')}
          >
            <Icon name="edit" size={13} />
            <span>涂改液改字</span>
          </button>
          <button
            type="button"
            aria-label="切换到荧光笔高亮工具"
            class={`tool-btn ${activeTool === 'highlight' ? 'active' : ''}`}
            onclick={() => (activeTool = 'highlight')}
          >
            <Icon name="sparkles" size={13} />
            <span>荧光笔高亮</span>
          </button>
          <button
            type="button"
            aria-label="切换到下划线标注工具"
            class={`tool-btn ${activeTool === 'underline' ? 'active' : ''}`}
            onclick={() => (activeTool = 'underline')}
          >
            <Icon name="scan-text" size={13} />
            <span>下划线</span>
          </button>
          <button
            type="button"
            aria-label="切换到单页电子红章工具"
            class={`tool-btn ${activeTool === 'stamp' ? 'active' : ''}`}
            onclick={() => (activeTool = 'stamp')}
          >
            <Icon name="shield-check" size={13} />
            <span>电子红章</span>
          </button>
          <button
            type="button"
            aria-label="切换到多页合同骑缝章工具"
            class={`tool-btn ${activeTool === 'straddle' || straddleEnabled ? 'active' : ''}`}
            onclick={() => {
              activeTool = 'straddle';
              straddleEnabled = true;
            }}
          >
            <Icon name="split" size={13} />
            <span>多页骑缝章{straddleEnabled ? ' ✓' : ''}</span>
          </button>
          <button
            type="button"
            aria-label="切换到手写签字工具"
            class={`tool-btn ${activeTool === 'signature' ? 'active' : ''}`}
            onclick={() => (activeTool = 'signature')}
          >
            <Icon name="edit" size={13} />
            <span>手写签字</span>
          </button>
          <button
            type="button"
            aria-label="切换到自由文字批注工具"
            class={`tool-btn ${activeTool === 'text' ? 'active' : ''}`}
            onclick={() => (activeTool = 'text')}
          >
            <Icon name="file-text" size={13} />
            <span>自由文字</span>
          </button>
        </div>

        <div class="tool-actions-right">
          {#if selectedAnnotation}
            <button
              type="button"
              class="btn btn-danger btn-sm"
              aria-label="删除选中的批注或印章"
              onclick={removeSelectedAnnotation}
            >
              <Icon name="trash" size={12} />
              <span>删除选中项</span>
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            aria-label="撤销本页上一处批注"
            disabled={!activePage || activePage.annotations.length === 0}
            onclick={undoLastAnnotation}
          >
            撤销
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-sm"
            aria-label="清空当前页全部批注"
            disabled={!activePage || activePage.annotations.length === 0}
            onclick={clearPageAnnotations}
          >
            清空本页
          </button>
        </div>
      </div>

      <!-- Contextual Sub-Toolbar -->
      <div class="editor-sub-options">
        {#if activeTool === 'whiteout'}
          <span class="opt-hint">在页面上框选要遮盖的原文字区域，自动覆盖白底并填入新文字：</span>
          <input
            type="text"
            class="mini-input mini-input-wide"
            placeholder="替换后的新文字（留空则仅作白色涂改遮盖）"
            aria-label="涂改液替换新文字"
            bind:value={whiteoutText}
          />
          <label class="opt-inline">
            <span>字号</span>
            <input
              type="number"
              min="10"
              max="42"
              class="mini-num"
              aria-label="涂改液替换文字字号"
              bind:value={fontSizePt}
            />
          </label>
          {#each INK_COLORS as ic (ic.hex)}
            <button
              type="button"
              class={`color-dot ${inkColor === ic.hex ? 'selected' : ''}`}
              style={`background:${ic.hex}`}
              title={ic.label}
              aria-label={`选择文字颜色 ${ic.label}`}
              onclick={() => (inkColor = ic.hex)}
            ></button>
          {/each}
        {:else if activeTool === 'highlight'}
          <span class="opt-hint">在文字上拖拽框选即可添加半透明荧光笔标记：</span>
          {#each HIGHLIGHT_COLORS as hc (hc.hex)}
            <button
              type="button"
              class={`color-dot ${highlightColor === hc.hex ? 'selected' : ''}`}
              style={`background:${hc.hex}`}
              title={hc.label}
              aria-label={`选择荧光色 ${hc.label}`}
              onclick={() => (highlightColor = hc.hex)}
            ></button>
          {/each}
        {:else if activeTool === 'stamp'}
          <select class="mini-select" aria-label="电子印章形状" bind:value={stampShape}>
            <option value="circle">圆形公章（弧形抬头 + 五角星）</option>
            <option value="oval">椭圆专用章（财务 / 发票）</option>
            <option value="rect">方章 / 审核法人章</option>
          </select>
          <input
            type="text"
            class="mini-input"
            placeholder="印章抬头单位名称"
            aria-label="印章上方抬头文字"
            bind:value={stampTopText}
          />
          <input
            type="text"
            class="mini-input"
            placeholder="印章底部类型（如：合同专用章）"
            aria-label="印章下方名称"
            bind:value={stampBottomText}
          />
          <label class="opt-inline">
            <input type="checkbox" aria-label="电子印章包含中心五角星" bind:checked={stampHasStar} />
            <span>中心五角星</span>
          </label>
          <label class="opt-inline">
            <span>尺寸</span>
            <input
              type="range"
              min="0.12"
              max="0.36"
              step="0.02"
              aria-label="电子印章大小"
              bind:value={stampSizeNorm}
            />
          </label>
          <span class="opt-hint">点击右侧页面任意位置即可盖章</span>
        {:else if activeTool === 'straddle'}
          <label class="opt-inline">
            <input
              type="checkbox"
              aria-label="启用多页合同骑缝章自动均分盖印"
              bind:checked={straddleEnabled}
            />
            <span>启用跨 {pages.length} 页骑缝章</span>
          </label>
          <select class="mini-select" aria-label="骑缝印章形状" bind:value={stampShape}>
            <option value="circle">圆形公章</option>
            <option value="oval">椭圆合同专用章</option>
            <option value="rect">方章</option>
          </select>
          <input
            type="text"
            class="mini-input"
            placeholder="印章抬头单位名称"
            aria-label="骑缝章单位抬头"
            bind:value={stampTopText}
          />
          <input
            type="text"
            class="mini-input"
            placeholder="底部章名（如：合同专用章）"
            aria-label="骑缝章底部名称"
            bind:value={stampBottomText}
          />
          <label class="opt-inline">
            <span>纵向位置</span>
            <input
              type="range"
              min="0.15"
              max="0.85"
              step="0.02"
              aria-label="骑缝章在页面右侧边缘的纵向高度位置"
              bind:value={straddleYCenterNorm}
            />
          </label>
          <label class="opt-inline">
            <span>印章大小</span>
            <input
              type="range"
              min="0.14"
              max="0.38"
              step="0.02"
              aria-label="骑缝章整体尺寸比例"
              bind:value={straddleSizeNorm}
            />
          </label>
          <span class="opt-hint">已按总页数均分为 {Math.max(1, pages.length)} 等份紧贴每页右缘（点击画布可调节上下位置）</span>
        {:else if activeTool === 'text'}
          <span class="opt-hint">输入文字后点击页面即可落字：</span>
          <input
            type="text"
            class="mini-input mini-input-wide"
            placeholder="输入要添加的自由文字"
            aria-label="自由文字内容"
            bind:value={freeTextDraft}
          />
          <label class="opt-inline">
            <span>字号</span>
            <input
              type="number"
              min="10"
              max="48"
              class="mini-num"
              aria-label="自由文字批注字号"
              bind:value={fontSizePt}
            />
          </label>
        {:else if activeTool === 'select' && selectedAnnotation}
          <span class="opt-hint">可拖拽移动当前选中标注，或直接修改其文字：</span>
          {#if selectedAnnotation.kind === 'whiteout' || selectedAnnotation.kind === 'text'}
            <input
              type="text"
              class="mini-input mini-input-wide"
              value={selectedAnnotation.text}
              aria-label="修改选中标注文字"
              oninput={(e) =>
                updateSelectedAnnotationText((e.currentTarget as HTMLInputElement).value)}
            />
          {/if}
        {:else}
          <span class="opt-hint">在右侧页面画布上按住鼠标拖拽即可绘制，支持随时撤销与全局防盗水印：</span>
          <input
            type="text"
            class="mini-input"
            placeholder="可选：全局斜向水印文字"
            aria-label="全局防盗水印文字"
            bind:value={globalWatermark}
          />
        {/if}
      </div>

      <!-- Main Body: Left Page Grid Organizer + Center Interactive Canvas + Optional AcroForm Drawer -->
      <div class={`editor-body ${showFormDrawer ? 'with-form-drawer' : ''}`}>
        <aside class="page-sidebar" aria-label="PDF 页面缩略图拖拽排序栏">
          {#each pages as card, idx (card.uid)}
            <div
              class={`page-thumb-card ${idx === activeIdx ? 'active' : ''}`}
              role="button"
              tabindex="0"
              draggable="true"
              ondragstart={() => onPageDragStart(idx)}
              ondragover={(e) => e.preventDefault()}
              ondrop={() => onPageDrop(idx)}
              onclick={() => {
                activeIdx = idx;
                selectedAnnId = null;
              }}
              onkeydown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  activeIdx = idx;
                  selectedAnnId = null;
                }
              }}
            >
              <div class="thumb-head">
                <span class="thumb-num mono">P{idx + 1}</span>
                <span class="thumb-title">{card.label}</span>
                {#if card.annotations.length > 0}
                  <span class="ann-badge">{card.annotations.length}</span>
                {/if}
              </div>
              <div class="thumb-img-box">
                <img
                  src={frameUrl(card.frameId)}
                  alt={card.label}
                  style={`transform: rotate(${card.rotationDeg}deg);`}
                  draggable="false"
                />
              </div>
              <div class="thumb-controls">
                <button
                  type="button"
                  class="btn-icon"
                  title="上移该页"
                  aria-label={`上移第 ${idx + 1} 页`}
                  disabled={idx === 0}
                  onclick={(e) => {
                    e.stopPropagation();
                    movePage(idx, -1);
                  }}
                >
                  <Icon name="skip-back" size={11} />
                </button>
                <button
                  type="button"
                  class="btn-icon"
                  title="下移该页"
                  aria-label={`下移第 ${idx + 1} 页`}
                  disabled={idx === pages.length - 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    movePage(idx, 1);
                  }}
                >
                  <Icon name="skip-forward" size={11} />
                </button>
                <button
                  type="button"
                  class="btn-icon"
                  title="顺时针旋转 90°"
                  aria-label={`顺时针旋转第 ${idx + 1} 页 90 度`}
                  onclick={(e) => {
                    e.stopPropagation();
                    rotatePage(idx, 90);
                  }}
                >
                  <Icon name="refresh" size={11} />
                </button>
                <button
                  type="button"
                  class="btn-icon"
                  title="复制该页"
                  aria-label={`复制第 ${idx + 1} 页`}
                  onclick={(e) => {
                    e.stopPropagation();
                    duplicatePage(idx);
                  }}
                >
                  <Icon name="copy" size={11} />
                </button>
                <button
                  type="button"
                  class="btn-icon"
                  title="删除该页"
                  aria-label={`删除第 ${idx + 1} 页`}
                  disabled={pages.length <= 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    deletePage(idx);
                  }}
                >
                  <Icon name="trash" size={11} />
                </button>
              </div>
            </div>
          {/each}
        </aside>

        <div class="canvas-stage-area">
          {#if activePage}
            <div
              class="page-canvas-frame"
              style={`width:${activeStageAspect.w}px;height:${activeStageAspect.h}px;`}
            >
              <div class="base-img-layer">
                <img
                  src={frameUrl(activePage.frameId)}
                  alt={activePage.label}
                  class="base-pdf-img"
                  style={activePage.rotationDeg === 90 || activePage.rotationDeg === 270
                    ? `width:${activeStageAspect.h}px;height:${activeStageAspect.w}px;transform:rotate(${activePage.rotationDeg}deg);`
                    : `width:100%;height:100%;transform:rotate(${activePage.rotationDeg}deg);`}
                  draggable="false"
                />
              </div>
              <canvas
                bind:this={overlayCanvasEl}
                width={activeStageAspect.w}
                height={activeStageAspect.h}
                class="annot-overlay-canvas"
                aria-label="PDF 页面可视化涂改与盖章交互层"
                onpointerdown={onCanvasPointerDown}
                onpointermove={onCanvasPointerMove}
                onpointerup={onCanvasPointerUp}
                onpointercancel={onCanvasPointerUp}
              ></canvas>
            </div>
          {:else}
            <div class="stage-placeholder">
              <Icon name="file-text" size={28} />
              <span>等待加载 PDF 页面…</span>
            </div>
          {/if}
        </div>

        {#if showFormDrawer}
          <aside class="acroform-drawer" aria-label="PDF 表单填写、数字签章与验真工作面板">
            <div class="drawer-tab-bar" role="tablist" aria-label="右侧工具抽屉切换">
              <button
                type="button"
                role="tab"
                aria-selected={rightDrawerTab === 'form'}
                aria-label="切换到 PDF 无损表单填写页签"
                class={`drawer-tab-btn ${rightDrawerTab === 'form' ? 'active' : ''}`}
                onclick={() => (rightDrawerTab = 'form')}
              >
                表单 ({acroFields.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={rightDrawerTab === 'sign'}
                aria-label="切换到 PDF 数字证书签章页签"
                class={`drawer-tab-btn ${rightDrawerTab === 'sign' ? 'active' : ''}`}
                onclick={() => (rightDrawerTab = 'sign')}
              >
                数字签章
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={rightDrawerTab === 'verify'}
                aria-label="切换到 PDF 数字签名验真页签"
                class={`drawer-tab-btn ${rightDrawerTab === 'verify' ? 'active' : ''}`}
                onclick={() => void verifyPdfSignaturesNow()}
              >
                验真 ({verifyReport?.totalSignatures ?? 0})
              </button>
            </div>

            {#if rightDrawerTab === 'form'}
              <div class="form-drawer-head">
                <strong>
                  <Icon name="file-text" size={14} />
                  <span>无损增量填表（{acroFields.length} 项）</span>
                </strong>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="重新扫描 PDF 表单字段"
                  disabled={Boolean(loadingMsg)}
                  onclick={inspectPdfFormsNow}
                >
                  <Icon name="refresh" size={12} />
                  <span>刷新</span>
                </button>
              </div>

              {#if acroFields.length === 0}
                <div class="form-empty-note">
                  <p>当前文档未包含内置交互表单域。若是普通扫描表或静态表格，可直接使用上方「涂改液改字」或「自由文字」在任意栏位填字。</p>
                </div>
              {:else}
                <div class="form-fields-scroll">
                  {#each acroFields as fld (fld.objectNum + ':' + fld.name)}
                    <div
                      class={`form-field-item ${activeFormFieldName === fld.name ? 'active' : ''}`}
                      role="group"
                      aria-label={`表单字段 ${fld.label}`}
                    >
                      <div class="form-field-top">
                        <span class="thumb-num mono">P{fld.pageIndex + 1}</span>
                        <button
                          type="button"
                          class="field-jump-btn"
                          aria-label={`定位到字段 ${fld.label}`}
                          onclick={() => focusAcroFieldPage(fld)}
                        >
                          {fld.label}
                        </button>
                      </div>
                      {#if fld.kind === 'checkbox'}
                        <label class="opt-inline">
                          <input
                            type="checkbox"
                            aria-label={`勾选表单项 ${fld.label}`}
                            checked={fld.checked}
                            disabled={fld.readOnly}
                            onchange={(e) => {
                              focusAcroFieldPage(fld);
                              updateAcroFieldChecked(
                                fld.name,
                                (e.currentTarget as HTMLInputElement).checked
                              );
                            }}
                          />
                          <span>{fld.checked ? '已勾选 (✓)' : '未勾选'}</span>
                        </label>
                      {:else}
                        <input
                          type="text"
                          class="mini-input form-full-input"
                          placeholder={fld.readOnly ? '只读字段' : `填写 ${fld.label}`}
                          aria-label={`填写表单字段 ${fld.label}`}
                          value={fld.value}
                          readonly={fld.readOnly}
                          onfocus={() => focusAcroFieldPage(fld)}
                          oninput={(e) =>
                            updateAcroFieldText(
                              fld.name,
                              (e.currentTarget as HTMLInputElement).value
                            )}
                        />
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}

              <div class="form-drawer-foot">
                <label class="opt-inline">
                  <input
                    type="checkbox"
                    aria-label="在填表导出时附加 SHA-256 防伪核验摘要"
                    bind:checked={formAddTamperSeal}
                  />
                  <span>附加 SHA-256 防伪核验摘要</span>
                </label>
                {#if lastTamperDigest}
                  <div class="digest-chip mono" title={lastTamperDigest}>
                    SHA-256: {lastTamperDigest.slice(0, 20)}…
                  </div>
                {/if}
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="以无损增量更新方式保存已填写表单的 PDF 文档"
                  disabled={(acroFields.length === 0 && !formAddTamperSeal) || Boolean(loadingMsg)}
                  onclick={exportFilledFormPdf}
                >
                  <Icon name="save" size={13} />
                  <span>无损导出已填表 PDF</span>
                </button>
              </div>
            {:else if rightDrawerTab === 'sign'}
              <div class="form-drawer-head">
                <strong>
                  <Icon name="key" size={14} />
                  <span>数字证书签章 (PKCS#7)</span>
                </strong>
              </div>

              <div class="form-fields-scroll">
                <div class="form-field-item">
                  <span class="opt-hint">签章证书来源</span>
                  <select
                    class="mini-select form-full-input"
                    aria-label="选择数字签章证书来源"
                    bind:value={signMode}
                  >
                    <option value="self_issued">一键生成本地签章身份 (X.509)</option>
                    <option value="pkcs12">导入 PKCS#12 证书 (.p12 / .pfx)</option>
                    <option value="pem">粘贴 PEM 证书与私钥</option>
                  </select>
                </div>

                {#if signMode === 'self_issued'}
                  <div class="form-field-item">
                    <span class="opt-hint">签章密码算法</span>
                    <select
                      class="mini-select form-full-input"
                      aria-label="选择数字签章密码算法"
                      bind:value={signAlgorithm}
                    >
                      {#each PDF_SIGNING_ALGORITHMS_V18 as alg (alg.id)}
                        <option value={alg.id}>{alg.label}</option>
                      {/each}
                    </select>
                    <input
                      type="text"
                      class="mini-input form-full-input"
                      placeholder="签章人姓名 / CN"
                      aria-label="输入数字签章人姓名"
                      bind:value={signCommonName}
                    />
                    <input
                      type="text"
                      class="mini-input form-full-input"
                      placeholder="所属组织 / 部门（可选）"
                      aria-label="输入签章人所属组织"
                      bind:value={signOrganization}
                    />
                    <input
                      type="email"
                      class="mini-input form-full-input"
                      placeholder="联系邮箱（可选）"
                      aria-label="输入签章人联系邮箱"
                      bind:value={signEmail}
                    />
                    <button
                      type="button"
                      class="btn btn-secondary btn-sm"
                      aria-label="预览并生成本地自签发 X.509 签章证书"
                      disabled={Boolean(loadingMsg)}
                      onclick={generateLocalSigningCertNow}
                    >
                      <Icon name="sparkles" size={12} />
                      <span>生成/刷新本地签章身份</span>
                    </button>
                    {#if generatedCertInfo}
                      <div class="digest-chip mono" title={generatedCertInfo.sha256Fingerprint}>
                        指纹: {generatedCertInfo.sha256Fingerprint.slice(0, 18)}…
                      </div>
                    {/if}
                  </div>
                {:else if signMode === 'pkcs12'}
                  <div class="form-field-item">
                    <span class="opt-hint">支持标准与传统加密 (.p12 / .pfx · 含 RSA / ECDSA / 国密 SM2)</span>
                    <button
                      type="button"
                      class="btn btn-secondary btn-sm"
                      aria-label="选择本地 .p12 或 .pfx 证书文件"
                      onclick={pickPkcs12CertFile}
                    >
                      <Icon name="folder" size={12} />
                      <span>{signPkcs12Path ? fileBaseName(signPkcs12Path) : '选择 .p12 / .pfx 文件'}</span>
                    </button>
                    <input
                      type="password"
                      class="mini-input form-full-input"
                      placeholder="证书保护密码（无密码可留空）"
                      aria-label="输入 .p12 或 .pfx 证书密码"
                      bind:value={signPkcs12Password}
                    />
                  </div>
                {:else}
                  <div class="form-field-item">
                    <textarea
                      rows="4"
                      class="mini-textarea mono"
                      placeholder="粘贴 -----BEGIN CERTIFICATE----- PEM 证书"
                      aria-label="粘贴 PEM 格式 X.509 证书内容"
                      bind:value={signCertPem}
                    ></textarea>
                    <textarea
                      rows="4"
                      class="mini-textarea mono"
                      placeholder="粘贴 -----BEGIN PRIVATE KEY----- 私钥"
                      aria-label="粘贴 PEM 格式私钥内容"
                      bind:value={signKeyPem}
                    ></textarea>
                  </div>
                {/if}

                <div class="form-field-item">
                  <input
                    type="text"
                    class="mini-input form-full-input"
                    placeholder="签署原因（如：审批通过）"
                    aria-label="输入数字签署原因"
                    bind:value={signReason}
                  />
                  <input
                    type="text"
                    class="mini-input form-full-input"
                    placeholder="签署地点（可选）"
                    aria-label="输入数字签署地点"
                    bind:value={signLocation}
                  />
                  <label class="opt-inline">
                    <input
                      type="checkbox"
                      aria-label="在当前页右下角附加可视化数字签章印记"
                      bind:checked={signAddVisibleStamp}
                    />
                    <span>当前页右下角显示可视化签章框</span>
                  </label>
                </div>
              </div>

              <div class="form-drawer-foot">
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="执行数字签章并导出已签封 PDF"
                  disabled={Boolean(loadingMsg)}
                  onclick={signPdfDigitallyNow}
                >
                  <Icon name="shield-check" size={13} />
                  <span>立即数字签章并导出 PDF</span>
                </button>
              </div>
            {:else}
              <div class="form-drawer-head">
                <strong>
                  <Icon name="shield-check" size={14} />
                  <span>签名验真结果</span>
                </strong>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="重新校验当前 PDF 的全部数字签名"
                  disabled={Boolean(loadingMsg)}
                  onclick={verifyPdfSignaturesNow}
                >
                  <Icon name="refresh" size={12} />
                  <span>重新验真</span>
                </button>
              </div>

              {#if !verifyReport || verifyReport.totalSignatures === 0}
                <div class="form-empty-note">
                  <p>当前 PDF 文档中未检测到标准数字签名。可切换至「数字签章」页签为其追加防篡改数字签名。</p>
                </div>
              {:else}
                <div class="form-fields-scroll">
                  {#each verifyReport.signatures as sig (sig.objectNum)}
                    <div class="form-field-item">
                      <div class="form-field-top">
                        <span
                          class={`sig-status-pill ${
                            sig.status === 'valid'
                              ? 'sig-ok'
                              : sig.status === 'valid_with_subsequent_updates'
                                ? 'sig-warn'
                                : 'sig-bad'
                          }`}
                        >
                          {sig.status === 'valid'
                            ? '签名有效'
                            : sig.status === 'valid_with_subsequent_updates'
                              ? '签后有增量更新'
                              : '已被篡改/无效'}
                        </span>
                      </div>
                      <div class="sig-meta-line"><strong>签章人：</strong>{sig.signerCn || '未知'}</div>
                      {#if sig.issuerCn}
                        <div class="sig-meta-line"><strong>签发机构：</strong>{sig.issuerCn}</div>
                      {/if}
                      {#if sig.signingTime}
                        <div class="sig-meta-line mono"><strong>签署时间：</strong>{sig.signingTime}</div>
                      {/if}
                      {#if sig.validFrom && sig.validTo}
                        <div class="sig-meta-line mono">
                          <strong>证书有效期：</strong>{sig.validFrom.slice(0, 10)} ~ {sig.validTo.slice(0, 10)}
                        </div>
                      {/if}
                      <div class="sig-meta-line">
                        <strong>摘要校验：</strong>{sig.digestMatches ? '一致 ✓' : '不匹配 ✗'} ·
                        <strong>覆盖全文：</strong>{sig.coversWholeDocument ? '是' : '存在后续修订'}
                      </div>
                      <div class="opt-hint">{sig.summary}</div>
                    </div>
                  {/each}
                </div>
              {/if}
            {/if}
          </aside>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .pdf-editor-backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(15, 23, 42, 0.64);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 14px;
  }

  .pdf-editor-modal {
    width: min(1180px, 97vw);
    height: min(860px, 94vh);
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px;
    overflow: hidden;
  }

  .editor-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .editor-head-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    color: var(--text-primary);
  }

  .file-tag {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .editor-head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .editor-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
  }

  .banner-busy {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .banner-err {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .editor-tool-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .tool-pills {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .tool-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 10px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 600;
    background: var(--bg-card);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
    cursor: pointer;
  }

  .tool-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .tool-actions-right {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .editor-sub-options {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-height: 34px;
    padding: 4px 8px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .opt-hint {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .opt-inline {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
  }

  .mini-input,
  .mini-select {
    height: 28px;
    padding: 0 9px;
    border-radius: var(--radius-xs);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12px;
  }

  .mini-input-wide {
    width: 240px;
  }

  .mini-num {
    width: 56px;
    height: 28px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12px;
  }

  .color-dot {
    width: 20px;
    height: 20px;
    border-radius: 999px;
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
  }

  .color-dot.selected {
    outline: 2px solid var(--brand-primary);
    outline-offset: 1px;
  }

  .editor-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 215px minmax(0, 1fr);
    gap: 12px;
  }

  .editor-body.with-form-drawer {
    grid-template-columns: 205px minmax(0, 1fr) 275px;
  }

  .acroform-drawer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    min-height: 0;
    overflow: hidden;
  }

  .form-drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .form-drawer-head strong {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .form-empty-note {
    padding: 12px 8px;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .form-empty-note p {
    margin: 0;
  }

  .form-fields-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding-right: 3px;
  }

  .form-field-item {
    padding: 7px 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .form-field-item.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-soft);
  }

  .form-field-top {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .field-jump-btn {
    flex: 1;
    background: transparent;
    border: none;
    padding: 0;
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .form-full-input {
    width: 100%;
  }

  .form-drawer-foot {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .digest-chip {
    padding: 3px 7px;
    border-radius: 4px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--brand-text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .drawer-tab-bar {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
  }

  .drawer-tab-btn {
    height: 26px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    padding: 0 4px;
  }

  .drawer-tab-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .mini-textarea {
    width: 100%;
    padding: 5px 7px;
    border-radius: var(--radius-xs);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 10.5px;
    resize: vertical;
  }

  .sig-status-pill {
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
  }

  .sig-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .sig-warn {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .sig-bad {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .sig-meta-line {
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.45;
    word-break: break-all;
  }

  .page-sidebar {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-right: 4px;
  }

  .page-thumb-card {
    padding: 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1.5px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
    cursor: grab;
  }

  .page-thumb-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .thumb-head {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
  }

  .thumb-num {
    font-weight: 700;
    color: var(--brand-text);
  }

  .thumb-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-secondary);
  }

  .ann-badge {
    padding: 0 6px;
    border-radius: 999px;
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-size: 10px;
    font-weight: 700;
  }

  .thumb-img-box {
    width: 100%;
    height: 116px;
    background: #fff;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .thumb-img-box img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    transition: transform 140ms ease;
  }

  .thumb-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 2px;
  }

  .canvas-stage-area {
    background: var(--bg-stage);
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    overflow: auto;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 14px;
  }

  .page-canvas-frame {
    position: relative;
    background: #ffffff;
    box-shadow: var(--shadow-md);
    flex-shrink: 0;
    overflow: hidden;
  }

  .base-img-layer {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .base-pdf-img {
    object-fit: fill;
    display: block;
    user-select: none;
  }

  .annot-overlay-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    cursor: crosshair;
    touch-action: none;
  }

  .stage-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
    font-size: 13px;
  }
</style>
