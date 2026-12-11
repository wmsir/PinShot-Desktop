<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeOcrResultWindow,
    copyTextToClipboard,
    downloadPpocrEngine,
    frameUrl,
    getActiveOcrResult,
    getAppSettings,
    getOcrEngineStatus,
    pinFrame,
    rerunOcrOnActiveFrame,
    resolveSaveTargetPath,
    saveTextFile,
    subscribeEvent,
  } from '../lib/api';
  import { formatOcrAsCode, formatOcrAsTable } from '../lib/ocrFormatter';
  import {
    createDefaultOcrEngineStatus,
    previewFilenameTemplate,
    type OcrEngineDownloadProgress,
    type OcrEngineMode,
    type OcrEngineStatus,
    type OcrResultData,
  } from '../lib/types';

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

  const isUsingPpocr = $derived(
    Boolean(result?.engineName && result.engineName.includes('PP-OCRv5'))
  );
  const showNativeControls = $derived(
    selectedMode === 'native' || (selectedMode === 'auto' && !engineStatus.ppocrInstalled)
  );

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
    const data = await getActiveOcrResult();
    result = data;
    editableText = data?.fullText ?? '';
  }

  async function loadEngineStatus(): Promise<void> {
    try {
      const st = await getOcrEngineStatus();
      engineStatus = st;
      selectedMode = st.activeMode;
      selectedLang = st.preferredLanguage || 'auto';
      selectedEnhance = st.enhancePreprocessing;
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
      await Promise.all([loadResult(), loadEngineStatus()]);
      if (disposed) return;

      const subs = await Promise.all([
        subscribeEvent('ocr-result-updated', () => {
          if (!disposed) void loadResult();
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
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  });

  function showNotice(msg: string): void {
    notice = msg;
    setTimeout(() => {
      if (notice === msg) notice = '';
    }, 2800);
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
      showNotice('请先点击上方按钮一键安装 PP-OCRv5 高精度离线引擎');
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
      message: '正在连接下载 PaddleOCR PP-OCRv5 离线引擎...',
    };
    try {
      const st = await downloadPpocrEngine();
      engineStatus = st;
      showNotice('PP-OCRv5 高精度离线引擎已安装完成，正在用新引擎重新识别...');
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

  async function handleExportTxt(): Promise<void> {
    try {
      const st = await getAppSettings();
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'ocr');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        'txt',
        '文本文档'
      );
      if (targetPath === null) {
        return;
      }
      const saved = await saveTextFile(editableText, targetPath, 'ocr');
      showNotice(saved ? `已保存文本文件：${saved}` : '已导出 .txt 文本文件');
    } catch (err) {
      showNotice(`导出文本失败：${String(err)}`);
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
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
        <h1>离线 OCR 识字工作台</h1>
        {#if result}
          <span class="engine-pill" class:high-acc={isUsingPpocr}>
            {isUsingPpocr ? 'PP-OCRv5 高精度' : '系统原生增强'}
          </span>
        {/if}
      </div>
      {#if result}
        <p class="subtitle mono">
          {result.engineName || '系统原生离线 OCR'} · {result.charCount} 字 · {result.lineCount} 行 · {result.elapsedMs}ms · 100% 本地无上传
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
    <!-- Engine & Preprocessing Live Switcher Bar -->
    <section class="engine-bar card">
      <div class="engine-bar-left">
        <span class="bar-label">识字引擎</span>
        <div class="seg" role="tablist" aria-label="切换离线 OCR 识字引擎">
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'auto'}
            disabled={rerunning}
            onclick={() => handleRerun({ mode: 'auto' })}
          >
            自动优先
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'ppocr_v5'}
            disabled={rerunning || !engineStatus.ppocrInstalled}
            title={engineStatus.ppocrInstalled
              ? '使用本地 PaddleOCR PP-OCRv5 神经网络引擎'
              : '请先一键安装 PP-OCRv5 离线引擎包'}
            onclick={() => handleRerun({ mode: 'ppocr_v5' })}
          >
            PP-OCRv5 高精度
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={selectedMode === 'native'}
            disabled={rerunning}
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
              onchange={(e) => handleRerun({ enhance: e.currentTarget.checked })}
            />
            <span>图像增强 · 暗底反色</span>
          </label>
        {/if}
      </div>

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
    </section>

    {#if !engineStatus.ppocrInstalled}
      <section class="upgrade-banner">
        <div class="upgrade-info">
          <div class="upgrade-title">
            <Icon name="sparkles" size={15} />
            <strong>升级至 PaddleOCR PP-OCRv5 高精度离线引擎</strong>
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
          aria-label="一键下载并安装 PP-OCRv5 高精度离线引擎"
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
      <!-- Left: Source Screenshot + Interactive Bounding Boxes -->
      <section class="pane card">
        <div class="pane-head">
          <strong>原始截图与定位框 ({result.blocks.length})</strong>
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
        </div>

        <div class="img-stage">
          <div class="img-wrap">
            <img
              src={frameUrl(result.sourceFrameId)}
              alt="离线 OCR 识别原图"
              class="src-img"
            />
            {#if result.sourceWidth > 0 && result.sourceHeight > 0}
              {#each result.blocks as blk (blk.id)}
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
              {/each}
            {/if}
          </div>
        </div>
      </section>

      <!-- Right: Editable Recognized Text + Smart Merge Actions -->
      <section class="pane card">
        <div class="pane-head">
          <strong>识别文本（可自由编辑）</strong>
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
              title="识别表格列结构并复制为 Excel / WPS 可直接粘贴的制表符表格"
              aria-label="复制为 Excel 表格格式"
              onclick={async () => {
                if (!result) return;
                const tbl = formatOcrAsTable(result.blocks);
                if (!tbl.tsv) {
                  showNotice('未检测到可还原的表格单元格');
                  return;
                }
                await copyTextToClipboard(tbl.tsv);
                showNotice(`已还原 ${tbl.rows.length}×${tbl.colCount} 表格（可直接粘贴到 Excel）`);
              }}
            >
              Excel 表格
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              title="复制为 Markdown 表格语法"
              aria-label="复制为 Markdown 表格"
              onclick={async () => {
                if (!result) return;
                const tbl = formatOcrAsTable(result.blocks);
                if (!tbl.markdown) {
                  showNotice('未检测到可还原的表格单元格');
                  return;
                }
                await copyTextToClipboard(tbl.markdown);
                showNotice(`已复制 ${tbl.rows.length}×${tbl.colCount} Markdown 表格`);
              }}
            >
              MD 表格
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
              onclick={handleExportTxt}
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
        </div>

        <textarea
          class="ocr-editor selectable"
          bind:value={editableText}
          aria-label="离线 OCR 识别文本编辑区"
        ></textarea>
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
    font-size: 16.5px;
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

  .engine-bar-left {
    display: flex;
    align-items: center;
    gap: 10px;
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
  }

  .img-stage {
    flex: 1;
    overflow: auto;
    border-radius: 8px;
    background: #0b0f17;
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
  }
</style>
