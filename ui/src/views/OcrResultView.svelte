<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeOcrResultWindow,
    copyRenderedPng,
    copyTextToClipboard,
    downloadPpocrEngine,
    frameUrl,
    getActiveOcrResult,
    getAppSettings,
    getOcrEngineStatus,
    pinFrame,
    rerunOcrOnActiveFrame,
    resolveSaveTargetPath,
    saveRenderedPng,
    saveTextFile,
    storeRenderedPngFrame,
    subscribeEvent,
    translateOcrBlocks,
  } from '../lib/api';
  import {
    formatOcrAsCode,
    formatOcrAsTable,
    isNumericSpreadsheetValue,
  } from '../lib/ocrFormatter';
  import {
    createDefaultOcrEngineStatus,
    previewFilenameTemplate,
    type OcrEngineDownloadProgress,
    type OcrEngineMode,
    type OcrEngineStatus,
    type OcrResultData,
    type ScreenTranslationResult,
  } from '../lib/types';

  type RightPaneMode = 'text' | 'table' | 'translate';

  let result = $state<OcrResultData | null>(null);
  let editableText = $state('');
  let activeBlockId = $state<string | null>(null);
  let notice = $state('');
  let engineStatus = $state<OcrEngineStatus>(createDefaultOcrEngineStatus());
  let selectedMode = $state<OcrEngineMode>('auto');
  let selectedLang = $state('auto');
  let selectedEnhance = $state(true);
  let rerunning = $state(false);
  let downloadingEngine = $state(false);
  let downloadProgress = $state<OcrEngineDownloadProgress | null>(null);

  // v1.7.0 Smart Table Workbench & In-Place Translation Overlay state
  let rightMode = $state<RightPaneMode>('text');
  let cleanNumbers = $state(true);
  let targetTranslateLang = $state('zh-CN');
  let translating = $state(false);
  let renderingTranslated = $state(false);
  let translationResult = $state<ScreenTranslationResult | null>(null);
  let translatedById = $state<Record<string, string>>({});
  let showTranslationOverlay = $state(false);
  let sourceImgEl = $state<HTMLImageElement | null>(null);

  const TRANSLATE_LANGS = [
    { code: 'zh-CN', label: '简体中文' },
    { code: 'zh-TW', label: '繁體中文' },
    { code: 'en', label: 'English' },
    { code: 'ja', label: '日本語' },
    { code: 'ko', label: '한국어' },
  ];

  const isUsingPpocr = $derived(
    Boolean(result?.engineName && result.engineName.includes('PP-OCRv5'))
  );
  const showNativeControls = $derived(
    selectedMode === 'native' || (selectedMode === 'auto' && !engineStatus.ppocrInstalled)
  );
  const tableData = $derived.by(() => {
    if (!result || result.blocks.length === 0) {
      return formatOcrAsTable([], { cleanNumbers });
    }
    return formatOcrAsTable(result.blocks, { cleanNumbers });
  });
  const hasTranslation = $derived(Object.keys(translatedById).length > 0);
  const allTranslatedText = $derived.by(() => {
    if (!result) return '';
    return result.blocks
      .map((b) => translatedById[b.id] ?? b.text)
      .filter((t) => t.trim().length > 0)
      .join('\n');
  });

  function mergeWithoutLinebreaks(raw: string): string {
    const lines = raw
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0);
    let out = '';
    for (const line of lines) {
      if (out.length === 0) {
        out = line;
        continue;
      }
      const prevChar = out[out.length - 1];
      const nextChar = line[0];
      const bothAsciiWord = /[A-Za-z0-9]/.test(prevChar) && /[A-Za-z0-9]/.test(nextChar);
      out += bothAsciiWord ? ` ${line}` : line;
    }
    return out;
  }

  async function loadResult(): Promise<void> {
    try {
      const data = await getActiveOcrResult();
      result = data;
      editableText = data?.fullText ?? '';
      translationResult = null;
      translatedById = {};
      showTranslationOverlay = false;
    } catch (err) {
      showNotice(`加载识别结果失败：${String(err)}`);
    }
  }

  async function loadEngineStatus(): Promise<void> {
    try {
      const [st, cfg] = await Promise.all([getOcrEngineStatus(), getAppSettings()]);
      engineStatus = st;
      selectedMode = st.activeMode;
      selectedLang = st.preferredLanguage || 'auto';
      selectedEnhance = st.enhancePreprocessing;
      if (cfg.translationConfig?.targetLang) {
        targetTranslateLang = cfg.translationConfig.targetLang;
      }
    } catch {
      // Keep default status on error
    }
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const register = (fn: () => void): void => {
      if (disposed) fn();
      else unlisteners.push(fn);
    };

    void (async () => {
      // Register listeners BEFORE initial load so transient errors never prevent future OCR updates.
      const subs = await Promise.all([
        subscribeEvent('ocr-result-updated', () => {
          if (!disposed) void loadResult();
        }),
        subscribeEvent('settings-updated', () => {
          if (!disposed) void loadEngineStatus();
        }),
        subscribeEvent<OcrEngineStatus>('ocr-engine-updated', (st) => {
          if (!disposed && st) {
            engineStatus = st;
          }
        }),
        subscribeEvent<OcrEngineDownloadProgress>('ocr-engine-progress', (prog) => {
          if (!disposed && prog) {
            downloadProgress = prog;
          }
        }),
      ]);
      for (const fn of subs) register(fn);
      if (disposed) return;

      await Promise.all([loadResult(), loadEngineStatus()]);
    })();

    return () => {
      disposed = true;
      if (noticeTimer) {
        clearTimeout(noticeTimer);
        noticeTimer = null;
      }
      for (const fn of unlisteners) fn();
    };
  });

  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  function showNotice(msg: string): void {
    notice = msg;
    if (noticeTimer) {
      clearTimeout(noticeTimer);
    }
    noticeTimer = setTimeout(() => {
      noticeTimer = null;
      if (notice === msg) notice = '';
    }, 3200);
  }

  async function handleRerun(override?: {
    mode?: OcrEngineMode;
    lang?: string;
    enhance?: boolean;
  }): Promise<void> {
    if (rerunning || !result) return;
    const nextMode = override?.mode ?? selectedMode;
    const nextLang = override?.lang ?? selectedLang;
    const nextEnhance = override?.enhance ?? selectedEnhance;

    if (nextMode === 'ppocr_v5' && !engineStatus.ppocrInstalled) {
      showNotice('请先点击上方按钮一键安装高精度离线识字扩展包');
      return;
    }

    selectedMode = nextMode;
    selectedLang = nextLang;
    selectedEnhance = nextEnhance;
    rerunning = true;
    try {
      const updated = await rerunOcrOnActiveFrame({
        engineMode: nextMode,
        language: nextLang,
        enhancePreprocessing: nextEnhance,
      });
      result = updated;
      editableText = updated.fullText;
      translationResult = null;
      translatedById = {};
      showTranslationOverlay = false;
      showNotice(`已使用 ${updated.engineName} 重新识别（${updated.charCount} 字 · ${updated.elapsedMs}ms）`);
    } catch (err) {
      showNotice(`重新识别失败：${String(err)}`);
    } finally {
      rerunning = false;
    }
  }

  async function handleInstallPpocr(): Promise<void> {
    if (downloadingEngine) return;
    downloadingEngine = true;
    downloadProgress = {
      stage: 'manifest',
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 2,
      message: '正在连接下载高精度离线识字扩展包...',
    };
    try {
      const st = await downloadPpocrEngine();
      engineStatus = st;
      showNotice('高精度离线识字扩展包已安装完成，正在用新引擎重新识别...');
      if (result) {
        await handleRerun({ mode: 'ppocr_v5' });
      }
    } catch (err) {
      showNotice(`安装失败：${String(err)}`);
    } finally {
      downloadingEngine = false;
      downloadProgress = null;
    }
  }

  async function handleTranslateInPlace(): Promise<void> {
    if (!result || result.blocks.length === 0 || translating) return;
    translating = true;
    try {
      const res = await translateOcrBlocks(result.blocks, targetTranslateLang);
      translationResult = res;
      const map: Record<string, string> = {};
      for (const item of res.items) {
        map[item.id] = item.translatedText;
      }
      translatedById = map;
      showTranslationOverlay = true;
      rightMode = 'translate';
      showNotice(`原位翻译完成（${res.providerLabel} · ${res.items.length} 块 · ${res.elapsedMs}ms）`);
    } catch (err) {
      showNotice(`翻译失败：${String(err)}`);
    } finally {
      translating = false;
    }
  }

  function wrapCanvasText(
    ctx: CanvasRenderingContext2D,
    text: string,
    maxWidth: number
  ): string[] {
    const chars = Array.from(text.trim());
    if (chars.length === 0) return [];
    const lines: string[] = [];
    let current = '';
    for (const ch of chars) {
      const next = current + ch;
      if (current.length > 0 && ctx.measureText(next).width > maxWidth) {
        lines.push(current);
        current = ch;
      } else {
        current = next;
      }
    }
    if (current) lines.push(current);
    return lines;
  }

  async function renderTranslatedOverlayPng(): Promise<Uint8Array | null> {
    if (!result || !hasTranslation) return null;
    const img = sourceImgEl;
    if (!img || !img.complete || img.naturalWidth <= 0) {
      showNotice('原图仍在加载中，请稍候重试');
      return null;
    }
    const w = result.sourceWidth || img.naturalWidth;
    const h = result.sourceHeight || img.naturalHeight;
    const canvas = document.createElement('canvas');
    try {
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext('2d');
      if (!ctx) return null;

      ctx.drawImage(img, 0, 0, w, h);

      for (const blk of result.blocks) {
        const tr = (translatedById[blk.id] ?? '').trim();
        if (!tr) continue;
        const bx = Math.max(0, blk.bounds.x - 2);
        const by = Math.max(0, blk.bounds.y - 2);
        const bw = Math.min(w - bx, Math.max(24, blk.bounds.width + 6));
        const bh = Math.min(h - by, Math.max(18, blk.bounds.height + 4));

        // Draw crisp rounded dark pill covering original foreign text
        const r = Math.min(6, Math.floor(Math.min(bw, bh) * 0.25));
        ctx.save();
        ctx.fillStyle = 'rgba(15, 23, 42, 0.92)';
        ctx.strokeStyle = 'rgba(56, 189, 248, 0.55)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(bx + r, by);
        ctx.lineTo(bx + bw - r, by);
        ctx.quadraticCurveTo(bx + bw, by, bx + bw, by + r);
        ctx.lineTo(bx + bw, by + bh - r);
        ctx.quadraticCurveTo(bx + bw, by + bh, bx + bw - r, by + bh);
        ctx.lineTo(bx + r, by + bh);
        ctx.quadraticCurveTo(bx, by + bh, bx, by + bh - r);
        ctx.lineTo(bx, by + r);
        ctx.quadraticCurveTo(bx, by, bx + r, by);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();

        // Auto-fit font size inside bounding box
        const padX = 4;
        const padY = 2;
        const availW = Math.max(12, bw - padX * 2);
        const availH = Math.max(12, bh - padY * 2);
        let fontSize = Math.max(11, Math.min(28, Math.round(availH * 0.72)));
        let lines: string[] = [tr];
        while (fontSize >= 10) {
          ctx.font = `600 ${fontSize}px "Microsoft YaHei", "PingFang SC", system-ui, sans-serif`;
          lines = wrapCanvasText(ctx, tr, availW);
          if (lines.length * (fontSize * 1.18) <= availH + 2) break;
          fontSize -= 1;
        }

        ctx.fillStyle = '#F8FAFC';
        ctx.textBaseline = 'top';
        const lineH = fontSize * 1.18;
        const totalH = lines.length * lineH;
        let ty = by + Math.max(padY, (bh - totalH) * 0.5);
        for (const line of lines) {
          if (ty + fontSize > by + bh + 2) break;
          ctx.fillText(line, bx + padX, ty, availW);
          ty += lineH;
        }
        ctx.restore();
      }

      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b) => resolve(b), 'image/png')
      );
      if (!blob) return null;
      return new Uint8Array(await blob.arrayBuffer());
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  }

  async function handlePinTranslatedImage(): Promise<void> {
    if (renderingTranslated) return;
    renderingTranslated = true;
    try {
      const pngBytes = await renderTranslatedOverlayPng();
      if (!pngBytes) return;
      const frameId = await storeRenderedPngFrame(pngBytes);
      await pinFrame(frameId);
      showNotice('已将原位译文图置顶贴图到桌面');
    } catch (err) {
      showNotice(`贴图译文失败：${String(err)}`);
    } finally {
      renderingTranslated = false;
    }
  }

  async function handleCopyTranslatedImage(): Promise<void> {
    if (renderingTranslated) return;
    renderingTranslated = true;
    try {
      const pngBytes = await renderTranslatedOverlayPng();
      if (!pngBytes) return;
      await copyRenderedPng(pngBytes);
      showNotice('已复制原位译文图片到剪贴板');
    } catch (err) {
      showNotice(`复制译文图片失败：${String(err)}`);
    } finally {
      renderingTranslated = false;
    }
  }

  async function handleSaveTranslatedImage(): Promise<void> {
    if (renderingTranslated) return;
    renderingTranslated = true;
    try {
      const pngBytes = await renderTranslatedOverlayPng();
      if (!pngBytes) return;
      const st = await getAppSettings();
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'translated');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        'png',
        'PNG 图片'
      );
      if (targetPath === null) return;
      const saved = await saveRenderedPng(pngBytes, targetPath, 'Translated');
      if (saved) {
        showNotice('原位译文图片已保存');
      }
    } catch (err) {
      showNotice(`保存译文图片失败：${String(err)}`);
    } finally {
      renderingTranslated = false;
    }
  }

  async function handleExportStructuredFile(
    content: string,
    ext: 'txt' | 'csv' | 'json',
    filterLabel: string,
    tag: string
  ): Promise<void> {
    if (!content.trim()) {
      showNotice('当前没有可导出的内容');
      return;
    }
    try {
      const st = await getAppSettings();
      const baseName = previewFilenameTemplate(st.filenameTemplate, tag);
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        ext,
        filterLabel
      );
      if (targetPath === null) return;
      const saved = await saveTextFile(content, targetPath, tag);
      showNotice(saved ? `已保存文件：${saved}` : `已导出 .${ext} 文件`);
    } catch (err) {
      showNotice(`导出失败：${String(err)}`);
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      const active = document.activeElement;
      if (active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement) {
        e.preventDefault();
        active.blur();
        return;
      }
      void closeOcrResultWindow();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="ocr-page">
  <header class="head">
    <div class="head-left">
      <div class="title-row">
        <span class="title-icon">
          <Icon name="scan-text" size={16} />
        </span>
        <h1>离线 OCR 识字 · 表格与原位翻译工作台</h1>
        {#if result}
          <span class="engine-pill" class:high-acc={isUsingPpocr}>
            {isUsingPpocr ? '高精度离线版' : '系统原生增强'}
          </span>
        {/if}
      </div>
      {#if result}
        <p class="subtitle mono">
          {result.engineName || '系统原生离线 OCR'} · {result.charCount} 字 · {result.lineCount} 行 · {result.elapsedMs}ms · 默认 100% 本地识字
        </p>
      {/if}
    </div>
    <button
      type="button"
      class="btn btn-secondary btn-icon-row"
      aria-label="关闭离线 OCR 识字窗口"
      onclick={() => closeOcrResultWindow()}
    >
      <Icon name="x" size={14} />
      <span>关闭</span>
    </button>
  </header>

  {#if result}
    <!-- Engine, Preprocessing & In-Place Translation Bar -->
    <section class="engine-bar card">
      <div class="engine-bar-left">
        <span class="bar-label">识字引擎</span>
        <div class="seg" role="tablist" aria-label="切换离线 OCR 识字引擎">
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'auto'}
            disabled={rerunning}
            aria-label="自动优先高精度离线引擎"
            onclick={() => handleRerun({ mode: 'auto' })}
          >
            自动优先
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'ppocr_v5'}
            disabled={rerunning || !engineStatus.ppocrInstalled}
            aria-label="使用高精度离线识字引擎"
            title={engineStatus.ppocrInstalled
              ? '使用本地高精度离线识字引擎'
              : '请先一键安装高精度离线识字扩展包'}
            onclick={() => handleRerun({ mode: 'ppocr_v5' })}
          >
            高精度离线版
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'native'}
            disabled={rerunning}
            aria-label="使用系统原生 0-MB 离线 OCR 引擎"
            onclick={() => handleRerun({ mode: 'native' })}
          >
            系统原生 0-MB
          </button>
        </div>

        {#if showNativeControls}
          <select
            class="lang-select"
            value={selectedLang}
            disabled={rerunning}
            aria-label="选择系统 OCR 识别语言"
            onchange={(e) => handleRerun({ lang: e.currentTarget.value })}
          >
            {#each engineStatus.nativeLanguages as lang (lang.code)}
              <option value={lang.code}>{lang.label}</option>
            {/each}
          </select>

          <label class="enhance-toggle" title="自动加边防裁切、小图 2x-3x 锐化放大与深色代码反色双通道对比">
            <input
              type="checkbox"
              checked={selectedEnhance}
              disabled={rerunning}
              aria-label="开启图像增强与暗底反色预处理"
              onchange={(e) => handleRerun({ enhance: e.currentTarget.checked })}
            />
            <span>图像增强 · 暗底反色</span>
          </label>
        {/if}
      </div>

      <div class="engine-bar-right">
        <select
          class="lang-select"
          bind:value={targetTranslateLang}
          disabled={translating}
          aria-label="选择原位覆盖翻译的目标语言"
        >
          {#each TRANSLATE_LANGS as tl (tl.code)}
            <option value={tl.code}>译为 {tl.label}</option>
          {/each}
        </select>
        <button
          type="button"
          class="btn btn-sm btn-primary btn-icon-row"
          disabled={translating || result.blocks.length === 0}
          title="使用自带本地 Ollama / OpenAI 兼容 / DeepL 接口在原图位置覆盖译文"
          aria-label="在原画面位置执行外语气泡覆盖翻译"
          onclick={handleTranslateInPlace}
        >
          <Icon name={translating ? 'loader' : 'sparkles'} size={13} />
          <span>{translating ? '原位翻译中…' : '原位覆盖翻译'}</span>
        </button>
        <button
          type="button"
          class="btn btn-sm btn-soft btn-icon-row"
          disabled={rerunning}
          aria-label="使用当前引擎选项重新识别原图"
          onclick={() => handleRerun()}
        >
          <Icon name={rerunning ? 'loader' : 'refresh'} size={13} />
          <span>{rerunning ? '识别中…' : '重新识别'}</span>
        </button>
      </div>
    </section>

    {#if !engineStatus.ppocrInstalled}
      <section class="upgrade-banner">
        <div class="upgrade-info">
          <div class="upgrade-title">
            <Icon name="sparkles" size={15} />
            <strong>升级至高精度离线识字扩展包</strong>
            <span class="size-tag">仅 {engineStatus.ppocrPackSizeLabel} · 永久离线</span>
          </div>
          {#if downloadingEngine && downloadProgress}
            <div class="progress-wrap">
              <div class="progress-track">
                <div
                  class="progress-fill"
                  style:width="{Math.max(4, Math.min(100, downloadProgress.percent))}%"
                ></div>
              </div>
              <span class="progress-text mono">
                {downloadProgress.message} ({Math.round(downloadProgress.percent)}%)
              </span>
            </div>
          {:else}
            <p class="upgrade-desc">
              大幅提升小字截图、深色 IDE 代码块、多栏表格与中英标点混排识别率；经 SHA-256 校验，不上传任何图片。
            </p>
          {/if}
        </div>
        <button
          type="button"
          class="btn btn-sm btn-primary btn-icon-row"
          disabled={downloadingEngine}
          aria-label="一键下载并安装高精度离线识字扩展包"
          onclick={handleInstallPpocr}
        >
          <Icon name={downloadingEngine ? 'loader' : 'download'} size={14} />
          <span>{downloadingEngine ? '安装中…' : '一键安装并重识别'}</span>
        </button>
      </section>
    {/if}
  {/if}

  {#if !result}
    <div class="empty card">暂无 OCR 识别结果，请先框选需要识别的屏幕区域。</div>
  {:else}
    <div class="split">
      <!-- Left: Source Screenshot + Interactive Bounding Boxes / In-Place Translated Overlay -->
      <section class="pane card">
        <div class="pane-head">
          <strong>
            {showTranslationOverlay && hasTranslation
              ? `原位译文覆盖层 (${Object.keys(translatedById).length})`
              : `原始截图与定位框 (${result.blocks.length})`}
          </strong>
          <div class="right-btns">
            {#if hasTranslation}
              <button
                type="button"
                class="btn btn-sm {showTranslationOverlay ? 'btn-soft' : 'btn-secondary'}"
                aria-label={showTranslationOverlay ? '切换为查看原始截图' : '切换为显示原位译文覆盖层'}
                onclick={() => (showTranslationOverlay = !showTranslationOverlay)}
              >
                {showTranslationOverlay ? '对比原图' : '显示译文层'}
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={renderingTranslated}
                aria-label="复制带原位译文覆盖层的图片到剪贴板"
                onclick={handleCopyTranslatedImage}
              >
                复制译文图
              </button>
              <button
                type="button"
                class="btn btn-sm btn-primary btn-icon-row"
                disabled={renderingTranslated}
                aria-label="将带原位译文覆盖层的图片置顶贴图到桌面"
                onclick={handlePinTranslatedImage}
              >
                <Icon name="pin" size={13} />
                <span>贴图译文</span>
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-sm btn-secondary btn-icon-row"
                aria-label="将识别原图创建为桌面置顶贴图"
                onclick={async () => {
                  if (!result) return;
                  try {
                    await pinFrame(result.sourceFrameId);
                    showNotice('已将原图置顶贴图');
                  } catch (err) {
                    showNotice(`贴图失败：${String(err)}`);
                  }
                }}
              >
                <Icon name="pin" size={13} />
                <span>贴图原图</span>
              </button>
            {/if}
          </div>
        </div>

        <div class="img-stage">
          <div class="img-wrap">
            <img
              bind:this={sourceImgEl}
              src={frameUrl(result.sourceFrameId)}
              crossorigin="anonymous"
              alt="离线 OCR 识别原图"
              class="src-img"
            />
            {#if result.sourceWidth > 0 && result.sourceHeight > 0}
              {#each result.blocks as blk (blk.id)}
                {@const trText = translatedById[blk.id] ?? ''}
                {#if showTranslationOverlay && trText}
                  <button
                    type="button"
                    class="tr-bubble"
                    class:active={activeBlockId === blk.id}
                    style:left="{(blk.bounds.x / result.sourceWidth) * 100}%"
                    style:top="{(blk.bounds.y / result.sourceHeight) * 100}%"
                    style:min-width="{(blk.bounds.width / result.sourceWidth) * 100}%"
                    style:min-height="{(blk.bounds.height / result.sourceHeight) * 100}%"
                    title={`原文：${blk.text}\n译文：${trText}（点击复制译文）`}
                    aria-label={`复制单块译文：${trText}`}
                    onclick={async () => {
                      activeBlockId = blk.id;
                      await copyTextToClipboard(trText);
                      showNotice(`已复制译文：${trText.slice(0, 26)}`);
                    }}
                  >
                    <span>{trText}</span>
                  </button>
                {:else}
                  <button
                    type="button"
                    class="ocr-box"
                    class:active={activeBlockId === blk.id}
                    style:left="{(blk.bounds.x / result.sourceWidth) * 100}%"
                    style:top="{(blk.bounds.y / result.sourceHeight) * 100}%"
                    style:width="{(blk.bounds.width / result.sourceWidth) * 100}%"
                    style:height="{(blk.bounds.height / result.sourceHeight) * 100}%"
                    title={blk.text}
                    aria-label={`复制识别文本行：${blk.text}`}
                    onclick={async () => {
                      activeBlockId = blk.id;
                      await copyTextToClipboard(blk.text);
                      showNotice(`已复制单行：${blk.text.slice(0, 24)}`);
                    }}
                  ></button>
                {/if}
              {/each}
            {/if}
          </div>
        </div>
      </section>

      <!-- Right: Mode Switcher (Editable Text | Smart Table Workbench | Bilingual Translation) -->
      <section class="pane card">
        <div class="pane-head">
          <div class="seg" role="tablist" aria-label="切换右侧工作区视图">
            <button
              type="button"
              class="seg-btn"
              class:active={rightMode === 'text'}
              aria-label="切换到识别文本编辑视图"
              onclick={() => (rightMode = 'text')}
            >
              文本编辑
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={rightMode === 'table'}
              aria-label="切换到智能表格工作台 Excel 与 JSON 视图"
              onclick={() => (rightMode = 'table')}
            >
              表格 Excel / JSON
              {#if tableData.rows.length > 0}
                <span class="tab-badge mono">{tableData.rows.length}×{tableData.colCount}</span>
              {/if}
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={rightMode === 'translate'}
              aria-label="切换到双语原位译文对照视图"
              onclick={() => (rightMode = 'translate')}
            >
              译文对照
              {#if hasTranslation}
                <span class="tab-badge mono">{Object.keys(translatedById).length}</span>
              {/if}
            </button>
          </div>
        </div>

        {#if rightMode === 'text'}
          <div class="right-btns">
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              title="保留代码块缩进与行间距复制"
              aria-label="按代码缩进格式复制识别文本"
              onclick={async () => {
                if (!result) return;
                const code = formatOcrAsCode(result.blocks) || editableText;
                await copyTextToClipboard(code);
                showNotice('已保留代码缩进并复制');
              }}
            >
              代码缩进
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              title="智能分列并清洗金额千分位后直接粘贴进 Excel 求和"
              aria-label="直转 Excel 可求和表格并复制"
              onclick={async () => {
                if (!tableData.tsv) {
                  showNotice('未检测到可还原的表格单元格');
                  return;
                }
                await copyTextToClipboard(tableData.tsv);
                showNotice(`已复制 ${tableData.rows.length}×${tableData.colCount} Excel 表格（已去除货币符号与千分位）`);
              }}
            >
              直转 Excel
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="合并换行并复制全部识别文本"
              onclick={async () => {
                const merged = mergeWithoutLinebreaks(editableText);
                await copyTextToClipboard(merged);
                showNotice('已智能合并段落并复制');
              }}
            >
              合并换行
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="导出识别结果为 TXT 文件"
              onclick={() => handleExportStructuredFile(editableText, 'txt', '文本文档', 'ocr')}
            >
              导出 .txt
            </button>
            <button
              type="button"
              class="btn btn-sm btn-primary btn-icon-row"
              aria-label="复制全部识别文本到剪贴板"
              onclick={async () => {
                await copyTextToClipboard(editableText);
                showNotice('已复制全部识别文本');
              }}
            >
              <Icon name="copy" size={13} />
              <span>复制全部</span>
            </button>
          </div>

          <textarea
            class="ocr-editor selectable"
            bind:value={editableText}
            aria-label="离线 OCR 识别文本编辑区"
          ></textarea>
        {:else if rightMode === 'table'}
          <div class="table-toolbar">
            <label class="enhance-toggle" title="自动去除 ¥/$ 千分位逗号并将 (1,200) 转为 -1200，粘贴到 Excel 可直接 =SUM() 求和；保留日期、手机号与前导零编码">
              <input
                type="checkbox"
                bind:checked={cleanNumbers}
                aria-label="开启数值智能清洗以支持 Excel 直接求和"
              />
              <span>智能清洗数值（去货币/千分位，可直接求和）</span>
            </label>
            <span class="table-meta mono">
              {tableData.rows.length} 行 × {tableData.colCount} 列 · {tableData.numericCellCount} 个数值单元格
            </span>
          </div>

          <div class="right-btns">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              disabled={!tableData.tsv}
              aria-label="复制为 Excel 制表符分列格式"
              onclick={async () => {
                await copyTextToClipboard(tableData.tsv);
                showNotice(`已复制 Excel 表格（${tableData.rows.length}×${tableData.colCount}），直接 Ctrl+V 粘贴即可分列求和`);
              }}
            >
              复制 Excel (TSV)
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={tableData.jsonObjects.length === 0}
              aria-label="复制结构化 JSON 对象数组"
              onclick={async () => {
                await copyTextToClipboard(tableData.json);
                showNotice(`已复制 ${tableData.jsonObjects.length} 条结构化 JSON 对象`);
              }}
            >
              复制 JSON
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={!tableData.csv}
              aria-label="导出 UTF-8 BOM CSV 文件供 Excel 直接打开"
              onclick={() => handleExportStructuredFile(tableData.csv, 'csv', 'CSV 表格文件', 'table')}
            >
              导出 .csv
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={tableData.jsonObjects.length === 0}
              aria-label="导出结构化 JSON 数据文件"
              onclick={() => handleExportStructuredFile(tableData.json, 'json', 'JSON 数据文件', 'table')}
            >
              导出 .json
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={!tableData.markdown}
              aria-label="复制为 Markdown 表格"
              onclick={async () => {
                await copyTextToClipboard(tableData.markdown);
                showNotice('已复制 Markdown 表格');
              }}
            >
              MD 表格
            </button>
          </div>

          <div class="table-preview-wrap">
            {#if tableData.rows.length === 0}
              <div class="sub-empty">未检测到结构化表格内容，请框选包含行列数据的区域。</div>
            {:else}
              <table class="ocr-table selectable" aria-label="识别还原的交互式表格预览">
                <thead>
                  <tr>
                    {#each tableData.rows[0] as cell, cIdx (`h_${cIdx}`)}
                      <th>{cell || `列 ${cIdx + 1}`}</th>
                    {/each}
                  </tr>
                </thead>
                <tbody>
                  {#each tableData.rows.slice(1) as row, rIdx (`r_${rIdx}`)}
                    <tr>
                      {#each row as cell, cIdx (`c_${rIdx}_${cIdx}`)}
                        <td class:num-cell={isNumericSpreadsheetValue(cell)}>{cell}</td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            {/if}
          </div>
        {:else}
          <div class="right-btns">
            <button
              type="button"
              class="btn btn-sm btn-primary btn-icon-row"
              disabled={translating}
              aria-label="立即调用已配置翻译接口执行原位翻译"
              onclick={handleTranslateInPlace}
            >
              <Icon name={translating ? 'loader' : 'sparkles'} size={13} />
              <span>{translating ? '翻译中…' : hasTranslation ? '重新翻译' : '开始原位翻译'}</span>
            </button>
            {#if hasTranslation}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="复制全部译文文本"
                onclick={async () => {
                  await copyTextToClipboard(allTranslatedText);
                  showNotice('已复制全部译文文本');
                }}
              >
                复制全部译文
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={renderingTranslated}
                aria-label="保存原位译文覆盖截图为 PNG 文件"
                onclick={handleSaveTranslatedImage}
              >
                保存译文图
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={renderingTranslated}
                aria-label="贴图原位译文覆盖截图"
                onclick={handlePinTranslatedImage}
              >
                置顶贴图译文
              </button>
            {/if}
            {#if translationResult}
              <span class="table-meta mono">{translationResult.providerLabel} · {translationResult.elapsedMs}ms</span>
            {/if}
          </div>

          <div class="bilingual-list">
            {#if !hasTranslation}
              <div class="sub-empty">
                <p>点击上方<strong>「原位覆盖翻译」</strong>，直接在左侧原画面对应坐标覆盖排版一致的译文层。</p>
                <p class="hint-sub">支持本地 Ollama（零费用纯离线）、DeepSeek、通义千问、OpenAI 兼容接口或 DeepL；可在主界面「设置中心 → 屏幕原位翻译」中自由配置。</p>
              </div>
            {:else}
              {#each result.blocks as blk (blk.id)}
                <div class="bi-row" class:active={activeBlockId === blk.id}>
                  <div class="bi-src selectable">{blk.text}</div>
                  <input
                    type="text"
                    class="bi-dst"
                    value={translatedById[blk.id] ?? ''}
                    aria-label={`编辑译文行：${blk.text.slice(0, 18)}`}
                    onfocus={() => (activeBlockId = blk.id)}
                    oninput={(e) => {
                      translatedById = {
                        ...translatedById,
                        [blk.id]: e.currentTarget.value,
                      };
                    }}
                  />
                </div>
              {/each}
            {/if}
          </div>
        {/if}
      </section>
    </div>
  {/if}

  {#if notice}
    <div class="toast hud-glass" role="status">{notice}</div>
  {/if}
</div>

<style>
  .ocr-page {
    width: 100%;
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .head-left {
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .title-icon {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  h1 {
    margin: 0;
    font-size: 16px;
    font-weight: 750;
    letter-spacing: -0.015em;
  }

  .engine-pill {
    font-size: 11px;
    font-weight: 650;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
    border: 1px solid var(--border-subtle);
  }

  .engine-pill.high-acc {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
  }

  .subtitle {
    margin: 3px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .btn-icon-row {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .engine-bar {
    padding: 8px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .engine-bar-left,
  .engine-bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .bar-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    gap: 2px;
  }

  .seg-btn {
    border: none;
    background: transparent;
    color: var(--text-secondary);
    padding: 4px 9px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition: background 0.14s ease, color 0.14s ease;
  }

  .seg-btn.active {
    background: var(--bg-card);
    color: var(--brand-text);
    box-shadow: var(--shadow-sm);
  }

  .seg-btn:disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }

  .tab-badge {
    font-size: 10px;
    padding: 0 5px;
    border-radius: 99px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .lang-select {
    height: 28px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .enhance-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .upgrade-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    box-shadow: var(--shadow-sm);
    flex-wrap: wrap;
  }

  .upgrade-info {
    flex: 1;
    min-width: 240px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .upgrade-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--text-primary);
    flex-wrap: wrap;
  }

  .upgrade-title :global(.ps-icon) {
    color: var(--brand-text);
  }

  .size-tag {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .upgrade-desc {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .progress-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 2px;
  }

  .progress-track {
    flex: 1;
    max-width: 280px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--brand-primary);
    transition: width 0.2s ease;
  }

  .progress-text {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .split {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    flex: 1;
    min-height: 0;
  }

  @media (max-width: 780px) {
    .split {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
  }

  .pane {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }

  .pane-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .right-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: center;
  }

  .table-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .table-meta {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .img-stage {
    flex: 1;
    overflow: auto;
    border-radius: 8px;
    background: var(--bg-stage);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 8px;
  }

  .img-wrap {
    position: relative;
    display: inline-block;
    max-width: 100%;
  }

  .src-img {
    display: block;
    max-width: 100%;
    max-height: 62vh;
    object-fit: contain;
  }

  .ocr-box {
    position: absolute;
    border: 1.5px solid rgba(56, 189, 248, 0.78);
    background: rgba(56, 189, 248, 0.12);
    padding: 0;
    border-radius: 2px;
    cursor: pointer;
  }

  .ocr-box:hover,
  .ocr-box.active {
    border-color: #fbbf24;
    background: rgba(251, 191, 36, 0.24);
  }

  .tr-bubble {
    position: absolute;
    background: rgba(15, 23, 42, 0.92);
    color: #f8fafc;
    border: 1px solid rgba(56, 189, 248, 0.6);
    border-radius: 4px;
    padding: 1px 4px;
    font-size: 11px;
    line-height: 1.25;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    display: flex;
    align-items: center;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.35);
    z-index: 2;
  }

  .tr-bubble:hover,
  .tr-bubble.active {
    border-color: #fbbf24;
    z-index: 5;
    overflow: visible;
    white-space: normal;
  }

  .ocr-editor {
    flex: 1;
    width: 100%;
    resize: none;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    padding: 12px;
    font-size: 13.5px;
    line-height: 1.65;
    color: var(--text-primary);
  }

  .table-preview-wrap {
    flex: 1;
    overflow: auto;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
  }

  .ocr-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }

  .ocr-table th,
  .ocr-table td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--border-subtle);
    border-right: 1px solid var(--border-subtle);
    text-align: left;
    white-space: nowrap;
  }

  .ocr-table th {
    position: sticky;
    top: 0;
    background: var(--bg-card);
    font-weight: 700;
    color: var(--text-primary);
  }

  .ocr-table td.num-cell {
    text-align: right;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    color: var(--brand-text);
    font-weight: 600;
  }

  .bilingual-list {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-right: 2px;
  }

  .bi-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
  }

  .bi-row.active {
    border-color: var(--brand-primary);
  }

  .bi-src {
    font-size: 11.5px;
    color: var(--text-muted);
    word-break: break-word;
  }

  .bi-dst {
    width: 100%;
    padding: 5px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .sub-empty {
    padding: 28px 16px;
    text-align: center;
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.65;
  }

  .hint-sub {
    margin: 8px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .empty {
    padding: 40px;
    text-align: center;
    color: var(--text-muted);
  }

  .toast {
    position: fixed;
    bottom: 18px;
    left: 50%;
    transform: translateX(-50%);
    padding: 7px 14px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    z-index: 30;
  }
</style>
