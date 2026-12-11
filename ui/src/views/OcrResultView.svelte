<script lang="ts">
  import { onMount } from 'svelte';
  import {
    closeOcrResultWindow,
    copyTextToClipboard,
    frameUrl,
    getActiveOcrResult,
    getAppSettings,
    pinFrame,
    resolveSaveTargetPath,
    saveTextFile,
    subscribeEvent,
  } from '../lib/api';
  import { formatOcrAsCode, formatOcrAsTable } from '../lib/ocrFormatter';
  import { previewFilenameTemplate, type OcrResultData } from '../lib/types';

  let result = $state<OcrResultData | null>(null);
  let editableText = $state('');
  let activeBlockId = $state<string | null>(null);
  let notice = $state('');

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

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      await loadResult();
      if (disposed) return;
      const fn = await subscribeEvent('ocr-result-updated', () => {
        if (!disposed) void loadResult();
      });
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    })();
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  });

  function showNotice(msg: string): void {
    notice = msg;
    setTimeout(() => {
      if (notice === msg) notice = '';
    }, 2600);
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
    <div>
      <h1>文 离线 OCR 识字工作台</h1>
      {#if result}
        <p class="subtitle mono">
          引擎：{result.engineName || '系统原生离线 OCR'} · {result.charCount} 字 · {result.lineCount} 行 · 耗时 {result.elapsedMs}ms · 100% 本地无上传
        </p>
      {/if}
    </div>
    <button
      type="button"
      class="btn btn-secondary"
      aria-label="关闭离线 OCR 识字窗口"
      onclick={() => closeOcrResultWindow()}
    >
      ✕ 关闭
    </button>
  </header>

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
            class="btn btn-sm btn-secondary"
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
            📌 贴图原图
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
              class="btn btn-sm btn-primary"
              aria-label="复制全部识别文本到剪贴板"
              onclick={async () => {
                await copyTextToClipboard(editableText);
                showNotice('已复制全部识别文本');
              }}
            >
              复制全部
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
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 800;
  }

  .subtitle {
    margin: 3px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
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
    max-height: 68vh;
    object-fit: contain;
  }

  .ocr-box {
    position: absolute;
    border: 1.5px solid rgba(56, 189, 248, 0.75);
    background: rgba(56, 189, 248, 0.12);
    padding: 0;
    border-radius: 2px;
  }

  .ocr-box:hover,
  .ocr-box.active {
    border-color: #fbbf24;
    background: rgba(251, 191, 36, 0.22);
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
