<script lang="ts">
  import {
    ANNOTATION_COLORS,
    STICKER_PRESETS,
    STROKE_WIDTH_PRESETS,
    TEXT_BG_PRESETS,
    computeTextFontSize,
    normalizeTextBackgroundColor,
    type AnnotationToolId,
  } from '../lib/annotationEngine';
  import { computeFloatingToolbarPosition, type BoxRect } from '../lib/toolbarLayout';

  interface ToolDef {
    id: AnnotationToolId;
    icon: string;
    label: string;
    shortcut: string;
    isPro: boolean;
  }

  interface Props {
    selection: BoxRect;
    viewportWidth: number;
    viewportHeight: number;
    activeTool: AnnotationToolId;
    activeColor: string;
    strokeWidth: number;
    textBgColor?: string;
    showTextBgControl?: boolean;
    shapeFilled?: boolean;
    showShapeFillControl?: boolean;
    annotationShadow?: boolean;
    showShadowControl?: boolean;
    redactionStrength?: number;
    showRedactionStrengthControl?: boolean;
    stepNextNumber?: number;
    showStepStartControl?: boolean;
    activeSticker?: string;
    showStickerPicker?: boolean;
    hasSelection?: boolean;
    annotationsCount?: number;
    canUndo: boolean;
    canRedo: boolean;
    isPro: boolean;
    beautifyActive?: boolean;
    redacting?: boolean;
    scanningQr?: boolean;
    uploading?: boolean;
    busy?: boolean;
    activeAction?: string | null;
    onSelectTool: (tool: AnnotationToolId) => void;
    onSelectColor: (color: string) => void;
    onSelectStroke: (width: number) => void;
    onSelectTextBg?: (bg: string) => void;
    onSelectSticker?: (sticker: string) => void;
    onOpenStandaloneAnnotator?: () => void;
    onDuplicateSelected?: () => void;
    onBringToFront?: () => void;
    onSendToBack?: () => void;
    onToggleShapeFilled?: () => void;
    onToggleShadow?: () => void;
    onChangeRedactionStrength?: (strength: number) => void;
    onChangeStepNextNumber?: (nextNum: number) => void;
    onClearAnnotations?: () => void;
    onUndo: () => void;
    onRedo: () => void;
    onSmartRedact: () => void;
    onScanQr: () => void;
    onToggleBeautify: () => void;
    onOcr: () => void;
    onStartScroll?: () => void;
    onStartGif?: () => void;
    onStartRecord?: () => void;
    onUpload?: () => void;
    onDock?: () => void;
    onPin: () => void;
    onSave: () => void;
    onCopy: () => void;
    onCancel: () => void;
  }

  let {
    selection,
    viewportWidth,
    viewportHeight,
    activeTool,
    activeColor,
    strokeWidth,
    textBgColor = 'transparent',
    showTextBgControl = false,
    shapeFilled = false,
    showShapeFillControl = false,
    annotationShadow = true,
    showShadowControl = false,
    redactionStrength = 12,
    showRedactionStrengthControl = false,
    stepNextNumber = 1,
    showStepStartControl = false,
    activeSticker = STICKER_PRESETS[0],
    showStickerPicker = false,
    hasSelection = false,
    annotationsCount = 0,
    canUndo,
    canRedo,
    isPro,
    beautifyActive = false,
    redacting = false,
    scanningQr = false,
    uploading = false,
    busy = false,
    activeAction = null,
    onSelectTool,
    onSelectColor,
    onSelectStroke,
    onSelectTextBg,
    onSelectSticker,
    onOpenStandaloneAnnotator,
    onDuplicateSelected,
    onBringToFront,
    onSendToBack,
    onToggleShapeFilled,
    onToggleShadow,
    onChangeRedactionStrength,
    onChangeStepNextNumber,
    onClearAnnotations,
    onUndo,
    onRedo,
    onSmartRedact,
    onScanQr,
    onToggleBeautify,
    onOcr,
    onStartScroll,
    onStartGif,
    onStartRecord,
    onUpload,
    onDock,
    onPin,
    onSave,
    onCopy,
    onCancel,
  }: Props = $props();

  const TOOLS: ToolDef[] = [
    { id: 'select', icon: '↖', label: '选择与调整标注', shortcut: 'V', isPro: false },
    { id: 'rect', icon: '▭', label: '矩形框', shortcut: '1', isPro: false },
    { id: 'ellipse', icon: '◯', label: '椭圆框', shortcut: '2', isPro: false },
    { id: 'arrow', icon: '↗', label: '直线箭头', shortcut: '3', isPro: false },
    { id: 'curvedArrow', icon: '⤴', label: '弯曲弧线箭头（可拖中点调弧度）', shortcut: 'U', isPro: false },
    { id: 'line', icon: '╱', label: '直线', shortcut: '4', isPro: false },
    { id: 'pen', icon: '✎', label: '画笔', shortcut: '5', isPro: false },
    { id: 'highlight', icon: '🖍', label: '荧光笔', shortcut: '6', isPro: false },
    { id: 'stepNumber', icon: '①', label: '步骤序号', shortcut: '7', isPro: false },
    { id: 'text', icon: 'T', label: '文字标注', shortcut: '8', isPro: false },
    { id: 'callout', icon: '💬', label: '指向气泡', shortcut: 'Q', isPro: false },
    { id: 'sticker', icon: '⭐', label: '印章贴纸', shortcut: 'J', isPro: false },
    { id: 'ruler', icon: '📏', label: '像素标尺', shortcut: '9', isPro: false },
    { id: 'mosaic', icon: '▦', label: '免费马赛克打码', shortcut: 'M', isPro: false },
    { id: 'blur', icon: '◌', label: '免费高斯模糊', shortcut: 'B', isPro: false },
    { id: 'redact', icon: '▬', label: '免费纯色遮挡条（不可逆遮盖）', shortcut: 'K', isPro: false },
    { id: 'eraser', icon: '◫', label: '智能擦除改字（自动吸取背景色）', shortcut: 'E', isPro: false },
    { id: 'loupe', icon: '🔍', label: '2× 局部圆形放大镜', shortcut: 'L', isPro: false },
    { id: 'spotlight', icon: '✦', label: '聚光灯高亮', shortcut: 'S', isPro: true },
  ];

  const ESTIMATED_W = 1120;
  const ESTIMATED_H = 82;
  let measuredW = $state(0);
  let measuredH = $state(0);

  const placement = $derived(
    computeFloatingToolbarPosition(
      selection,
      measuredW > 0 ? measuredW : ESTIMATED_W,
      measuredH > 0 ? measuredH : ESTIMATED_H,
      viewportWidth,
      viewportHeight
    )
  );
  const normalizedTextBg = $derived(normalizeTextBackgroundColor(textBgColor));

  function guardBtnMouseDown(e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="toolbar hud-glass"
  bind:clientWidth={measuredW}
  bind:clientHeight={measuredH}
  style:left="{placement.x}px"
  style:top="{placement.y}px"
  role="toolbar"
  tabindex="-1"
  aria-label="截图浮动标注与操作工具栏"
  onmousedown={(e) => e.stopPropagation()}
>
  <!-- Row 1: 13 Annotation Tools + Undo/Redo + Quick Actions -->
  <div class="bar-row">
    <div class="group">
      {#each TOOLS as tool}
        <button
          type="button"
          class="tool-btn"
          class:active={activeTool === tool.id}
          title={`${tool.label} (${tool.shortcut})${tool.isPro && !isPro ? ' · Pro' : ''}`}
          aria-label={`${tool.label}（快捷键 ${tool.shortcut}）`}
          aria-pressed={activeTool === tool.id}
          onmousedown={guardBtnMouseDown}
          onclick={() => onSelectTool(tool.id)}
        >
          <span>{tool.icon}</span>
          {#if tool.isPro && !isPro}
            <span class="mini-pro">P</span>
          {/if}
        </button>
      {/each}
    </div>

    <div class="divider"></div>

    <div class="group">
      <button
        type="button"
        class="tool-btn"
        disabled={!canUndo}
        title="撤销 (Ctrl+Z)"
        aria-label="撤销上一步标注"
        onmousedown={guardBtnMouseDown}
        onclick={onUndo}
      >
        ↶
      </button>
      <button
        type="button"
        class="tool-btn"
        disabled={!canRedo}
        title="重做 (Ctrl+Y)"
        aria-label="重做标注"
        onmousedown={guardBtnMouseDown}
        onclick={onRedo}
      >
        ↷
      </button>
      {#if onClearAnnotations}
        <button
          type="button"
          class="tool-btn clear-btn"
          disabled={annotationsCount === 0}
          title="清空全部标注 (Ctrl+Shift+Delete，可撤销)"
          aria-label="清空全部标注"
          onmousedown={guardBtnMouseDown}
          onclick={onClearAnnotations}
        >
          ⌫
        </button>
      {/if}
    </div>

    <div class="divider"></div>

    <div class="group">
      <button
        type="button"
        class="pill-btn"
        disabled={redacting || busy}
        title="离线识别敏感信息并一键打码"
        aria-label="离线智能脱敏"
        onmousedown={guardBtnMouseDown}
        onclick={onSmartRedact}
      >
        <span>{redacting ? '脱敏中…' : '智能脱敏'}</span>
        {#if !isPro}<span class="pill-pro">PRO</span>{/if}
      </button>

      <button
        type="button"
        class="pill-btn"
        disabled={scanningQr || busy}
        title="离线扫描选区内的二维码"
        aria-label="离线扫描二维码"
        onmousedown={guardBtnMouseDown}
        onclick={onScanQr}
      >
        {scanningQr ? '识别中…' : '扫二维码'}
      </button>

      <button
        type="button"
        class="pill-btn"
        class:active={beautifyActive}
        disabled={busy}
        title="圆角阴影与渐变背景美化"
        aria-label="开关截图美化面板"
        onmousedown={guardBtnMouseDown}
        onclick={onToggleBeautify}
      >
        <span>美化</span>
        {#if !isPro}<span class="pill-pro">PRO</span>{/if}
      </button>

      <button
        type="button"
        class="pill-btn"
        disabled={busy}
        title="离线 OCR 提取选区文字"
        aria-label="系统原生离线 OCR 识字"
        onmousedown={guardBtnMouseDown}
        onclick={onOcr}
      >
        <span>{activeAction === 'ocr' || activeAction === 'ocr_silent' ? '识字中…' : 'OCR'}</span>
        {#if !isPro}<span class="pill-pro">PRO</span>{/if}
      </button>

      {#if onStartScroll}
        <button
          type="button"
          class="pill-btn"
          disabled={busy}
          title="对当前选区启动滚动长截图"
          aria-label="开始滚动长截图"
          onmousedown={guardBtnMouseDown}
          onclick={onStartScroll}
        >
          <span>长截图</span>
          {#if !isPro}<span class="pill-pro">PRO</span>{/if}
        </button>
      {/if}

      {#if onStartGif}
        <button
          type="button"
          class="pill-btn"
          disabled={busy}
          title="对当前选区录制 GIF 动图"
          aria-label="开始选区 GIF 录制"
          onmousedown={guardBtnMouseDown}
          onclick={onStartGif}
        >
          <span>GIF</span>
          {#if !isPro}<span class="pill-pro">PRO</span>{/if}
        </button>
      {/if}

      {#if onStartRecord}
        <button
          type="button"
          class="pill-btn"
          disabled={busy}
          title="对当前选区硬件录屏 MP4"
          aria-label="开始选区 MP4 录屏"
          onmousedown={guardBtnMouseDown}
          onclick={onStartRecord}
        >
          <span>录屏</span>
          {#if !isPro}<span class="pill-pro">PRO</span>{/if}
        </button>
      {/if}

      {#if onOpenStandaloneAnnotator}
        <button
          type="button"
          class="pill-btn"
          disabled={busy}
          title="在独立可缩放标注工作台窗口中继续精修"
          aria-label="打开独立标注工作台窗口"
          onmousedown={guardBtnMouseDown}
          onclick={onOpenStandaloneAnnotator}
        >
          <span>独立窗</span>
        </button>
      {/if}
    </div>
  </div>

  {#if showStickerPicker && onSelectSticker}
    <div class="bar-row sticker-strip" role="group" aria-label="选择印章与表情贴纸">
      <span class="bg-label">贴纸</span>
      {#each STICKER_PRESETS as st (st)}
        <button
          type="button"
          class="sticker-btn"
          class:active={activeSticker === st}
          title={`选择贴纸 ${st}`}
          aria-label={`选择贴纸 ${st}`}
          aria-pressed={activeSticker === st}
          onmousedown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
          onclick={() => onSelectSticker(st)}
        >
          {st}
        </button>
      {/each}
    </div>
  {/if}

  <!-- Row 2: Color Swatches + Stroke Size + Output CTAs -->
  <div class="bar-row secondary">
    <div class="group swatches" role="group" aria-label="标注颜色选择">
      {#each ANNOTATION_COLORS as color}
        <button
          type="button"
          class="swatch-btn"
          class:selected={activeColor.toLowerCase() === color.toLowerCase()}
          style:background={color}
          aria-label={`选择标注颜色 ${color}`}
          onmousedown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
          onclick={() => onSelectColor(color)}
        ></button>
      {/each}
    </div>

    <div class="divider"></div>

    <div class="group" role="group" aria-label={activeTool === 'text' ? '文字字号选择' : '线条粗细选择'}>
      {#each STROKE_WIDTH_PRESETS as w}
        <button
          type="button"
          class="stroke-btn"
          class:active={strokeWidth === w}
          class:text-size-btn={activeTool === 'text'}
          title={activeTool === 'text' ? `字号 ${computeTextFontSize(w)}px` : `线条粗细 ${w}px`}
          aria-label={activeTool === 'text' ? `文字字号 ${computeTextFontSize(w)} 像素` : `线条粗细 ${w} 像素`}
          onmousedown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
          onclick={() => onSelectStroke(w)}
        >
          {#if activeTool === 'text'}
            <span class="size-label">{computeTextFontSize(w)}</span>
          {:else}
            <span class="stroke-dot" style:width="{Math.min(12, w + 3)}px" style:height="{Math.min(12, w + 3)}px"></span>
          {/if}
        </button>
      {/each}
    </div>

    {#if showShapeFillControl && onToggleShapeFilled}
      <div class="divider"></div>
      <button
        type="button"
        class="pill-btn"
        class:active={shapeFilled}
        title="切换空心边框 / 半透明实心填充 (F)"
        aria-label="切换图形实心填充模式"
        aria-pressed={shapeFilled}
        onmousedown={(e) => {
          e.preventDefault();
          e.stopPropagation();
        }}
        onclick={onToggleShapeFilled}
      >
        {shapeFilled ? '■ 实心' : '□ 空心'}
      </button>
    {/if}

    {#if showShadowControl && onToggleShadow}
      <div class="divider"></div>
      <button
        type="button"
        class="pill-btn"
        class:active={annotationShadow}
        title="为图形和箭头添加柔和投影，在浅色界面上更清晰"
        aria-label="开关标注柔和投影"
        aria-pressed={annotationShadow}
        onmousedown={(e) => {
          e.preventDefault();
          e.stopPropagation();
        }}
        onclick={onToggleShadow}
      >
        {annotationShadow ? '◐ 投影开' : '○ 无投影'}
      </button>
    {/if}

    {#if showRedactionStrengthControl && onChangeRedactionStrength}
      <div class="divider"></div>
      <label class="strength-ctl" title="调节马赛克块大小或高斯模糊强度">
        <span class="bg-label">强度</span>
        <input
          type="range"
          min="6"
          max="28"
          step="2"
          value={redactionStrength}
          aria-label="调节打码或模糊强度"
          oninput={(e) => onChangeRedactionStrength(Number(e.currentTarget.value))}
        />
        <span class="strength-val mono">{redactionStrength}</span>
      </label>
    {/if}

    {#if showStepStartControl && onChangeStepNextNumber}
      <div class="divider"></div>
      <div class="group step-ctl" role="group" aria-label="调整下一个步骤序号">
        <span class="bg-label">序号</span>
        <button
          type="button"
          class="step-adj-btn"
          disabled={stepNextNumber <= 1}
          aria-label="减小下一个步骤序号"
          onclick={() => onChangeStepNextNumber(Math.max(1, stepNextNumber - 1))}
        >
          −
        </button>
        <span class="step-num mono">{stepNextNumber}</span>
        <button
          type="button"
          class="step-adj-btn"
          aria-label="增大下一个步骤序号"
          onclick={() => onChangeStepNextNumber(Math.min(99, stepNextNumber + 1))}
        >
          +
        </button>
      </div>
    {/if}

    {#if showTextBgControl && onSelectTextBg}
      <div class="divider"></div>
      <div class="group bg-swatches" role="group" aria-label="文字背景颜色选择">
        <span class="bg-label">背景</span>
        {#each TEXT_BG_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="bg-swatch-btn"
            class:transparent-swatch={preset.value === 'transparent'}
            class:selected={normalizedTextBg === preset.value}
            style:background={preset.value === 'transparent' ? undefined : preset.value}
            title={preset.label}
            aria-label={`文字背景：${preset.label}`}
            aria-pressed={normalizedTextBg === preset.value}
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={() => onSelectTextBg(preset.value)}
          ></button>
        {/each}
      </div>
    {/if}

    {#if hasSelection && (onDuplicateSelected || onBringToFront || onSendToBack)}
      <div class="divider"></div>
      <div class="group selection-ops" role="group" aria-label="选中标注图层操作">
        {#if onDuplicateSelected}
          <button
            type="button"
            class="mini-op-btn"
            title="复制选中标注 (Ctrl+D)"
            aria-label="复制当前选中的标注"
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={onDuplicateSelected}
          >
            复制
          </button>
        {/if}
        {#if onBringToFront}
          <button
            type="button"
            class="mini-op-btn"
            title="将选中标注置于顶层"
            aria-label="将选中标注置顶"
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={onBringToFront}
          >
            置顶
          </button>
        {/if}
        {#if onSendToBack}
          <button
            type="button"
            class="mini-op-btn"
            title="将选中标注置于底层"
            aria-label="将选中标注置底"
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={onSendToBack}
          >
            置底
          </button>
        {/if}
      </div>
    {/if}

    <div class="spacer"></div>

    <div class="group">
      <button
        type="button"
        class="act-btn danger"
        title="取消截图 (Esc)"
        aria-label="取消并退出截图"
        onmousedown={guardBtnMouseDown}
        onclick={onCancel}
      >
        ✕ 取消
      </button>
      <button
        type="button"
        class="act-btn"
        disabled={busy}
        title="保存文件 (Ctrl+S)"
        aria-label="保存截图到文件"
        onmousedown={guardBtnMouseDown}
        onclick={onSave}
      >
        {activeAction === 'save' ? '保存中…' : '💾 保存'}
      </button>
      {#if onUpload}
        <button
          type="button"
          class="act-btn upload"
          disabled={busy || uploading}
          title={`上传截图至自建图床并自动复制链接${!isPro ? ' · Pro' : ''}`}
          aria-label="上传截图到云端图床并自动复制链接"
          onmousedown={guardBtnMouseDown}
          onclick={onUpload}
        >
          <span>{uploading ? '上传中…' : '☁ 上传'}</span>
          {#if !isPro}
            <span class="mini-pro">P</span>
          {/if}
        </button>
      {/if}
      {#if onDock}
        <button
          type="button"
          class="act-btn"
          disabled={busy}
          title="将选区放入单显示器侧边分屏停靠栏 (Ctrl+D)"
          aria-label="将选区加入侧边分屏停靠栏"
          onmousedown={guardBtnMouseDown}
          onclick={onDock}
        >
          {activeAction === 'dock' ? '加入中…' : '◫ 分屏栏'}
        </button>
      {/if}
      <button
        type="button"
        class="act-btn pin"
        disabled={busy}
        title="桌面置顶贴图 (P)"
        aria-label="将选区创建为置顶贴图"
        onmousedown={guardBtnMouseDown}
        onclick={onPin}
      >
        {activeAction === 'pin' ? '贴图中…' : '📌 贴图'}
      </button>
      <button
        type="button"
        class="act-btn primary"
        disabled={busy}
        title="复制到剪贴板 (Ctrl+C / Enter)"
        aria-label="复制截图到系统剪贴板"
        onmousedown={guardBtnMouseDown}
        onclick={onCopy}
      >
        {activeAction === 'copy' ? '复制中…' : busy ? '处理中…' : '✓ 复制'}
      </button>
    </div>
  </div>
</div>

<style>
  .toolbar {
    position: fixed;
    z-index: 50;
    padding: 6px 8px;
    border-radius: 11px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-width: calc(100vw - 24px);
  }

  .bar-row {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .bar-row.secondary {
    padding-top: 4px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }

  .group {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .divider {
    width: 1px;
    height: 18px;
    background: rgba(255, 255, 255, 0.16);
    margin: 0 3px;
  }

  .spacer {
    flex: 1;
    min-width: 12px;
  }

  .tool-btn {
    position: relative;
    width: 28px;
    height: 28px;
    border-radius: 6px;
    color: #e2e8f0;
    font-size: 13.5px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .tool-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .tool-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .mini-pro {
    position: absolute;
    top: 1px;
    right: 1px;
    font-size: 8px;
    font-weight: 800;
    color: #fcd34d;
    line-height: 1;
  }

  .pill-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 500;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.08);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .pill-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.18);
    color: #ffffff;
  }

  .pill-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .pill-pro {
    font-size: 9px;
    font-weight: 800;
    padding: 0 4px;
    border-radius: 3px;
    background: rgba(245, 158, 11, 0.24);
    color: #fcd34d;
  }

  .swatches {
    gap: 5px;
  }

  .swatch-btn {
    width: 17px;
    height: 17px;
    border-radius: 99px;
    border: 1.5px solid rgba(255, 255, 255, 0.45);
    padding: 0;
  }

  .swatch-btn.selected {
    transform: scale(1.18);
    border: 2px solid #38bdf8;
    box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.35);
  }

  .stroke-btn {
    width: 24px;
    height: 24px;
    border-radius: 5px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .stroke-btn:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .stroke-btn.active {
    background: rgba(56, 189, 248, 0.28);
  }

  .stroke-btn.text-size-btn {
    width: auto;
    min-width: 26px;
    padding: 0 5px;
  }

  .size-label {
    font-size: 10.5px;
    font-weight: 700;
    color: #f8fafc;
    font-variant-numeric: tabular-nums;
  }

  .tool-btn.clear-btn {
    color: #fca5a5;
  }

  .stroke-dot {
    border-radius: 99px;
    background: #f8fafc;
    display: block;
  }

  .bg-swatches {
    gap: 4px;
  }

  .bg-label {
    font-size: 11px;
    color: #cbd5e1;
    margin-right: 2px;
    white-space: nowrap;
  }

  .strength-ctl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: #e2e8f0;
  }

  .strength-ctl input[type='range'] {
    width: 68px;
    accent-color: #38bdf8;
    cursor: pointer;
  }

  .strength-val {
    min-width: 18px;
    font-size: 10.5px;
    font-weight: 700;
    color: #f8fafc;
    text-align: right;
  }

  .step-ctl {
    gap: 3px;
  }

  .step-adj-btn {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.12);
    color: #f8fafc;
    font-size: 12px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .step-adj-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .step-num {
    min-width: 18px;
    text-align: center;
    font-size: 11px;
    font-weight: 700;
    color: #38bdf8;
  }

  .bg-swatch-btn {
    position: relative;
    width: 17px;
    height: 17px;
    border-radius: 4px;
    border: 1.5px solid rgba(255, 255, 255, 0.45);
    padding: 0;
    overflow: hidden;
  }

  .bg-swatch-btn.transparent-swatch {
    background-color: #ffffff;
    background-image:
      linear-gradient(45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(-45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #cbd5e1 75%),
      linear-gradient(-45deg, transparent 75%, #cbd5e1 75%);
    background-size: 8px 8px;
    background-position: 0 0, 0 4px, 4px -4px, -4px 0;
  }

  .bg-swatch-btn.transparent-swatch::after {
    content: '';
    position: absolute;
    inset: -2px;
    background: linear-gradient(
      135deg,
      transparent calc(50% - 1px),
      #ef4444 calc(50% - 1px),
      #ef4444 calc(50% + 1px),
      transparent calc(50% + 1px)
    );
  }

  .bg-swatch-btn.selected {
    transform: scale(1.16);
    border: 2px solid #38bdf8;
    box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.35);
  }

  .act-btn {
    position: relative;
    height: 28px;
    padding: 0 10px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 600;
    color: #f8fafc;
    background: rgba(255, 255, 255, 0.12);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .act-btn.upload {
    background: rgba(16, 185, 129, 0.24);
    color: #d1fae5;
  }

  .act-btn.upload:hover:not(:disabled) {
    background: rgba(16, 185, 129, 0.38);
  }

  .act-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.22);
  }

  .act-btn:disabled {
    opacity: 0.55;
    cursor: wait;
  }

  .act-btn.danger {
    color: #fca5a5;
  }

  .act-btn.pin {
    background: rgba(14, 165, 233, 0.28);
    color: #e0f2fe;
  }

  .act-btn.pin:hover {
    background: rgba(14, 165, 233, 0.42);
  }

  .act-btn.primary {
    background: #0850e0;
    color: #ffffff;
  }

  .act-btn.primary:hover {
    background: #1d5ce0;
  }

  .sticker-strip {
    padding-top: 4px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    gap: 3px;
  }

  .sticker-btn {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: rgba(255, 255, 255, 0.06);
  }

  .sticker-btn:hover {
    background: rgba(255, 255, 255, 0.18);
  }

  .sticker-btn.active {
    background: #1d5ce0;
    box-shadow: 0 0 0 1.5px rgba(56, 189, 248, 0.7);
  }

  .selection-ops {
    gap: 3px;
  }

  .mini-op-btn {
    height: 24px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.1);
  }

  .mini-op-btn:hover {
    background: rgba(56, 189, 248, 0.28);
    color: #ffffff;
  }
</style>
