<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import { copyTextToClipboard } from '../lib/api';
  import { localeStore } from '../lib/i18n';
  import { getPinShotLegalDoc, type LegalDocTab } from '../lib/legalDocs';
  import { DEVELOPER_LEGAL_ENTITY, SUPPORT_EMAIL } from '../lib/types';
  import { modalFocus, preferredScrollBehavior } from '../lib/uiUtils';

  interface Props {
    initialTab: LegalDocTab;
    onClose: () => void;
  }

  let { initialTab, onClose }: Props = $props();

  let activeTab = $state<LegalDocTab>('privacy');
  let bodyEl = $state<HTMLDivElement | null>(null);
  let copyHint = $state('');
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    activeTab = initialTab;
  });

  onDestroy(() => {
    if (copyTimer) clearTimeout(copyTimer);
  });

  const activeLocale = $derived($localeStore);
  const currentDoc = $derived(getPinShotLegalDoc(activeTab, activeLocale));
  const isChineseDoc = $derived(activeLocale === 'zh-CN' || activeLocale === 'zh-TW');

  function switchTab(tab: LegalDocTab): void {
    activeTab = tab;
    if (bodyEl) {
      bodyEl.scrollTop = 0;
    }
  }

  function jumpToSection(sectionId: string): void {
    if (!bodyEl) return;
    const target = bodyEl.querySelector<HTMLElement>(`[data-section-id="${sectionId}"]`);
    if (target) {
      target.scrollIntoView({ behavior: preferredScrollBehavior(), block: 'start' });
    }
  }

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  async function handleCopyEmail(): Promise<void> {
    let copied = false;
    try {
      await copyTextToClipboard(SUPPORT_EMAIL);
      copied = true;
    } catch {
      try {
        if (typeof navigator !== 'undefined' && navigator.clipboard) {
          await navigator.clipboard.writeText(SUPPORT_EMAIL);
          copied = true;
        }
      } catch {
        copied = false;
      }
    }
    copyHint = copied ? `已复制 ${SUPPORT_EMAIL}` : `请手动复制 ${SUPPORT_EMAIL}`;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copyHint = '';
    }, 2400);
  }
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="legal-scrim studio-modal-scrim"
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  aria-label={currentDoc.title}
  onmousedown={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div class="legal-modal studio-modal-card" use:modalFocus>
    <!-- Fixed Header -->
    <div class="lm-header">
      <div class="lm-head-top">
        <div class="lm-title-group">
          <h2 data-i18n-skip>{currentDoc.title}</h2>
          <span class="lm-meta mono">
            {currentDoc.version} · 生效日期：{currentDoc.effectiveDate} · 离线内置全文
          </span>
        </div>

        <button
          type="button"
          class="btn-icon"
          aria-label="关闭内置法律条款阅读器"
          onclick={onClose}
        >
          <Icon name="x" size={15} />
        </button>
      </div>

      <div class="lm-tabs-bar">
        <div class="lm-tabs" role="tablist" aria-label="切换隐私政策与用户服务协议">
          <button
            type="button"
            class="lm-tab"
            class:active={activeTab === 'privacy'}
            role="tab"
            aria-selected={activeTab === 'privacy'}
            aria-label="查看瞬贴 PinShot 隐私政策与双清单"
            onclick={() => switchTab('privacy')}
          >
            <Icon name="shield-check" size={13} />
            隐私政策与双清单
          </button>
          <button
            type="button"
            class="lm-tab"
            class:active={activeTab === 'terms'}
            role="tab"
            aria-selected={activeTab === 'terms'}
            aria-label="查看瞬贴 PinShot 用户服务协议"
            onclick={() => switchTab('terms')}
          >
            <Icon name="file-text" size={13} />
            用户服务协议
          </button>
        </div>
      </div>

      <div class="lm-jump-pills" role="navigation" aria-label="章节快速跳转">
        {#each currentDoc.sections as sec (sec.id)}
          <button
            type="button"
            class="lm-pill"
            aria-label={`跳转到章节：${sec.title}`}
            onclick={() => jumpToSection(sec.id)}
          >
            <span data-i18n-skip>{sec.shortLabel}</span>
          </button>
        {/each}
      </div>
    </div>

    <!-- Scrollable Document Body (Selectable Text, Zero External Links) -->
    <div class="lm-body selectable" data-i18n-skip bind:this={bodyEl}>
      <div class="lm-summary-box">
        <strong>{currentDoc.summaryTitle}{isChineseDoc ? '：' : ': '}</strong>
        <span>{currentDoc.summaryText}</span>
      </div>

      {#each currentDoc.sections as sec (sec.id)}
        <section class="lm-section" data-section-id={sec.id}>
          <h3>{sec.title}</h3>

          {#if sec.paragraphs}
            {#each sec.paragraphs as para}
              <p>{para}</p>
            {/each}
          {/if}

          {#if sec.bullets}
            <ul class="lm-list">
              {#each sec.bullets as b}
                <li>
                  <strong>{b.lead}</strong>{#if !isChineseDoc && !b.lead.endsWith(' ')}{' '}{/if}{b.text}
                </li>
              {/each}
            </ul>
          {/if}

          {#if sec.table}
            <div class="lm-table-wrap">
              <table class="lm-table">
                <thead>
                  <tr>
                    {#each sec.table.headers as head}
                      <th>{head}</th>
                    {/each}
                  </tr>
                </thead>
                <tbody>
                  {#each sec.table.rows as row}
                    <tr>
                      {#each row as cell}
                        <td>{cell}</td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}

          {#if sec.crossRef}
            <div class="lm-cross-ref">
              <button
                type="button"
                class="btn btn-sm btn-soft"
                aria-label={sec.crossRef.label}
                onclick={() => switchTab(sec.crossRef!.targetTab)}
              >
                {sec.crossRef.label}
              </button>
            </div>
          {/if}
        </section>
      {/each}
    </div>

    <!-- Fixed Footer -->
    <div class="lm-footer">
      <div class="lm-foot-meta selectable">
        <span>{DEVELOPER_LEGAL_ENTITY} · 瞬贴 PinShot · 陕ICP备2026025219号-1 · 联系邮箱：</span>
        <strong class="mono">{SUPPORT_EMAIL}</strong>
        {#if copyHint}
          <span class="lm-copy-ok">{copyHint}</span>
        {/if}
      </div>
      <div class="lm-foot-actions">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="复制官方客服与隐私保护邮箱"
          onclick={handleCopyEmail}
        >
          <Icon name="copy" size={13} />
          复制邮箱
        </button>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          aria-label="完成阅读并关闭协议窗口"
          onclick={onClose}
        >
          我知道了
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .legal-scrim {
    z-index: 120;
  }

  .legal-modal {
    width: 100%;
    max-width: 820px;
    max-height: 86vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .lm-header {
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }

  .lm-head-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .lm-title-group {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .lm-title-group h2 {
    margin: 0;
    font-size: 16.5px;
    font-weight: 800;
    color: var(--text-primary);
  }

  .lm-meta {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .lm-tabs-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .lm-tabs {
    display: inline-flex;
    padding: 3px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    gap: 4px;
  }

  .lm-tab {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    padding: 0 14px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .lm-tab:hover {
    color: var(--text-primary);
  }

  .lm-tab.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .lm-jump-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .lm-pill {
    height: 24px;
    padding: 0 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .lm-pill:hover {
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .lm-body {
    flex: 1;
    overflow-y: auto;
    padding: 16px 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    color: var(--text-secondary);
    line-height: 1.72;
  }

  .lm-summary-box {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--status-success-bg);
    border: 1px solid var(--status-success);
    color: var(--status-success);
    font-size: 12.5px;
    line-height: 1.65;
  }

  .lm-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    scroll-margin-top: 10px;
  }

  .lm-section h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 700;
    color: var(--text-primary);
    padding-bottom: 4px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .lm-section p {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .lm-list {
    margin: 0;
    padding-inline-start: 18px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    font-size: 12.5px;
  }

  .lm-list strong {
    color: var(--text-primary);
  }

  .lm-table-wrap {
    width: 100%;
    overflow-x: auto;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .lm-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
    min-width: 580px;
  }

  .lm-table th,
  .lm-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-subtle);
    border-inline-end: 1px solid var(--border-subtle);
    text-align: start;
    vertical-align: top;
    line-height: 1.55;
  }

  .lm-table th:last-child,
  .lm-table td:last-child {
    border-inline-end: none;
  }

  .lm-table tbody tr:last-child td {
    border-bottom: none;
  }

  .lm-table th {
    background: var(--bg-input);
    color: var(--text-primary);
    font-weight: 700;
    white-space: nowrap;
  }

  .lm-table td {
    color: var(--text-secondary);
  }

  .lm-cross-ref {
    padding-top: 2px;
  }

  .lm-footer {
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-input);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  .lm-foot-meta {
    font-size: 11.5px;
    color: var(--text-muted);
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .lm-foot-meta strong {
    color: var(--text-primary);
  }

  .lm-copy-ok {
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: var(--status-success-bg);
    color: var(--status-success);
    font-weight: 600;
  }

  .lm-foot-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
