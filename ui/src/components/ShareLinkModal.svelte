<script module lang="ts">
  export type ShareExpiryPreset = 'forever' | '1h' | '24h' | '7d' | '30d';

  export interface EncryptedShareBundle {
    encryptedPayloadB64: string;
    saltB64: string;
    ivB64: string;
  }

  export interface SharePagePublishSpec {
    title: string;
    brandName: string;
    passwordHint: string;
    passwordPlain: string;
    encryptedPayloadB64: string;
    saltB64: string;
    ivB64: string;
    expiresAtEpochMs: number;
    allowDownload: boolean;
    commentWebhookUrl: string;
    mediaKind: 'image' | 'video';
    width: number;
    height: number;
    /** Local encryption helper so caller can encrypt the uploaded media URL right after media upload. */
    encryptMediaUrl: (mediaUrl: string, note?: string) => Promise<EncryptedShareBundle>;
  }

  export interface SharePagePublishResult {
    shareUrl: string;
    mediaUrl?: string;
    fileName?: string;
  }

  function bytesToBase64(bytes: Uint8Array): string {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) {
      bin += String.fromCharCode(bytes[i]);
    }
    return btoa(bin);
  }

  /**
   * Encrypts a share payload locally in-browser so static storage only holds ciphertext
   * and the visitor unlocks directly with the password.
   */
  export async function encryptSharePagePayload(
    password: string,
    payload: { mediaUrl: string; mediaKind: 'image' | 'video'; note?: string }
  ): Promise<EncryptedShareBundle> {
    if (!globalThis.crypto || !globalThis.crypto.subtle) {
      throw new Error('当前环境不支持本地密码加密，请稍后重试');
    }
    const salt = new Uint8Array(16);
    const iv = new Uint8Array(12);
    globalThis.crypto.getRandomValues(salt);
    globalThis.crypto.getRandomValues(iv);

    const enc = new TextEncoder();
    const baseKey = await globalThis.crypto.subtle.importKey(
      'raw',
      enc.encode(password),
      'PBKDF2',
      false,
      ['deriveKey']
    );
    const aesKey = await globalThis.crypto.subtle.deriveKey(
      {
        name: 'PBKDF2',
        salt,
        iterations: 120000,
        hash: 'SHA-256',
      },
      baseKey,
      { name: 'AES-GCM', length: 256 },
      false,
      ['encrypt']
    );
    const plaintext = enc.encode(
      JSON.stringify({
        mediaUrl: payload.mediaUrl,
        mediaKind: payload.mediaKind,
        note: payload.note ?? '',
      })
    );
    const cipherBuf = await globalThis.crypto.subtle.encrypt(
      { name: 'AES-GCM', iv },
      aesKey,
      plaintext
    );

    return {
      encryptedPayloadB64: bytesToBase64(new Uint8Array(cipherBuf)),
      saltB64: bytesToBase64(salt),
      ivB64: bytesToBase64(iv),
    };
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte';
  import { copyTextToClipboard, openExternalUrl } from '../lib/api';
  import { modalFocus } from '../lib/uiUtils';

  interface Props {
    open?: boolean;
    defaultTitle?: string;
    defaultBrandName?: string;
    initialMediaUrl?: string;
    mediaKind?: 'image' | 'video';
    width?: number;
    height?: number;
    onPublish: (spec: SharePagePublishSpec) => Promise<SharePagePublishResult>;
    onClose: () => void;
  }

  let {
    open = true,
    defaultTitle = '瞬贴高清分享',
    defaultBrandName = '瞬贴 PinShot',
    initialMediaUrl = '',
    mediaKind = 'image',
    width = 0,
    height = 0,
    onPublish,
    onClose,
  }: Props = $props();

  const EXPIRY_OPTIONS: Array<{ id: ShareExpiryPreset; label: string; durationMs: number }> = [
    { id: 'forever', label: '永久', durationMs: 0 },
    { id: '1h', label: '1 小时', durationMs: 60 * 60 * 1000 },
    { id: '24h', label: '24 小时', durationMs: 24 * 60 * 60 * 1000 },
    { id: '7d', label: '7 天', durationMs: 7 * 24 * 60 * 60 * 1000 },
    { id: '30d', label: '30 天', durationMs: 30 * 24 * 60 * 60 * 1000 },
  ];

  let title = $state('');
  let brandName = $state('');
  let password = $state('');
  let passwordHint = $state('');
  let showPassword = $state(false);
  let expiryPreset = $state<ShareExpiryPreset>('7d');
  let allowDownload = $state(true);
  let commentWebhookUrl = $state('');

  let initialized = $state(false);
  let publishing = $state(false);
  let errorMessage = $state('');
  let result = $state<SharePagePublishResult | null>(null);
  let copiedMode = $state<'none' | 'link' | 'combo'>('none');
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    if (open && !initialized) {
      title = defaultTitle;
      brandName = defaultBrandName;
      initialized = true;
    } else if (!open) {
      initialized = false;
    }
  });

  const activeExpiryLabel = $derived(
    EXPIRY_OPTIONS.find((opt) => opt.id === expiryPreset)?.label ?? '永久'
  );

  function computeExpiresAtMs(): number {
    const found = EXPIRY_OPTIONS.find((opt) => opt.id === expiryPreset);
    if (!found || found.durationMs <= 0) return 0;
    return Date.now() + found.durationMs;
  }

  function showCopiedFeedback(mode: 'link' | 'combo'): void {
    copiedMode = mode;
    if (copiedTimer) clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => {
      copiedMode = 'none';
    }, 2200);
  }

  async function handleSubmit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (publishing) return;

    const cleanTitle = title.trim() || defaultTitle || '瞬贴分享';
    const cleanBrand = brandName.trim() || defaultBrandName || '瞬贴 PinShot';
    const cleanWebhook = commentWebhookUrl.trim();
    if (cleanWebhook && !/^https?:\/\//i.test(cleanWebhook)) {
      errorMessage = '批注回调地址必须以 https:// 或 http:// 开头';
      return;
    }

    publishing = true;
    errorMessage = '';

    try {
      const expiresAtEpochMs = computeExpiresAtMs();
      const trimmedPwd = password.trim();
      const trimmedHint = passwordHint.trim();

      let encryptedPayloadB64 = '';
      let saltB64 = '';
      let ivB64 = '';

      const encryptMediaUrl = async (
        mediaUrl: string,
        note?: string
      ): Promise<EncryptedShareBundle> => {
        if (!trimmedPwd) {
          return { encryptedPayloadB64: '', saltB64: '', ivB64: '' };
        }
        return encryptSharePagePayload(trimmedPwd, {
          mediaUrl,
          mediaKind,
          note: note ?? trimmedHint,
        });
      };

      if (trimmedPwd && initialMediaUrl.trim()) {
        const bundle = await encryptMediaUrl(initialMediaUrl.trim(), trimmedHint);
        encryptedPayloadB64 = bundle.encryptedPayloadB64;
        saltB64 = bundle.saltB64;
        ivB64 = bundle.ivB64;
      }

      const published = await onPublish({
        title: cleanTitle,
        brandName: cleanBrand,
        passwordHint: trimmedHint,
        passwordPlain: trimmedPwd,
        encryptedPayloadB64,
        saltB64,
        ivB64,
        expiresAtEpochMs,
        allowDownload,
        commentWebhookUrl: cleanWebhook,
        mediaKind,
        width,
        height,
        encryptMediaUrl,
      });

      result = published;
      if (published.shareUrl) {
        await copyTextToClipboard(published.shareUrl).catch(() => {});
        showCopiedFeedback('link');
      }
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      publishing = false;
    }
  }

  async function handleCopyLink(): Promise<void> {
    if (!result?.shareUrl) return;
    await copyTextToClipboard(result.shareUrl);
    showCopiedFeedback('link');
  }

  async function handleCopyLinkAndPassword(): Promise<void> {
    if (!result?.shareUrl) return;
    const cleanTitle = title.trim() || defaultTitle || '瞬贴分享';
    const lines = [`${cleanTitle}`, `分享链接：${result.shareUrl}`];
    if (password.trim()) {
      lines.push(`访问密码：${password.trim()}`);
    }
    if (expiryPreset !== 'forever') {
      lines.push(`有效期：${activeExpiryLabel}`);
    }
    await copyTextToClipboard(lines.join('\n'));
    showCopiedFeedback('combo');
  }

  async function handleOpenSharePage(): Promise<void> {
    if (!result?.shareUrl) return;
    try {
      await openExternalUrl(result.shareUrl);
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="studio-modal-scrim share-scrim"
    role="presentation"
    onmousedown={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
  >
    <div
      class="studio-modal-card share-dialog"
      role="dialog"
      tabindex="-1"
      aria-modal="true"
      aria-labelledby="share-modal-title"
      use:modalFocus
      onmousedown={(e) => e.stopPropagation()}
    >
      <header class="dialog-head">
        <div class="head-main">
          <span class="head-badge">
            <Icon name="globe" size={16} />
          </span>
          <div>
            <h2 id="share-modal-title" class="head-title">品牌分享页工作室</h2>
            <p class="head-sub">一键生成带品牌署名的静态分享链接，支持访问密码保护与限时失效。</p>
          </div>
        </div>
        <button
          type="button"
          class="btn-icon"
          aria-label="关闭品牌分享页弹窗"
          onclick={onClose}
        >
          <Icon name="x" size={16} />
        </button>
      </header>

      {#if result}
        <div class="result-body">
          <div class="result-banner">
            <Icon name="shield-check" size={18} />
            <div>
              <strong>品牌分享页已生成并发布</strong>
              <p>
                {password.trim()
                  ? '已启用本地加密访问密码保护，密码不会明文写入分享页。'
                  : '公开可访问静态分享页，可直接发送给同事或客户预览。'}
              </p>
            </div>
          </div>

          <div class="result-meta">
            <span class="meta-chip">
              <Icon name={password.trim() ? 'lock' : 'unlock'} size={13} />
              {password.trim() ? '访问密码保护' : '公开访问'}
            </span>
            <span class="meta-chip">
              <Icon name="clock" size={13} />
              有效期：{activeExpiryLabel}
            </span>
            <span class="meta-chip">
              <Icon name="download" size={13} />
              {allowDownload ? '允许下载原件' : '仅在线预览'}
            </span>
          </div>

          <label class="field-group">
            <span class="field-label">分享页访问地址</span>
            <input
              type="text"
              class="text-input mono"
              value={result.shareUrl}
              readonly
              aria-label="生成的品牌分享页链接"
              onclick={(e) => e.currentTarget.select()}
            />
          </label>

          {#if password.trim()}
            <div class="pwd-card">
              <span class="field-label">访问密码</span>
              <code class="mono pwd-code selectable">{password.trim()}</code>
            </div>
          {/if}

          <div class="result-actions">
            <button
              type="button"
              class="btn btn-primary"
              aria-label="复制分享页链接"
              onclick={handleCopyLink}
            >
              <Icon name={copiedMode === 'link' ? 'check' : 'copy'} size={15} />
              <span>{copiedMode === 'link' ? '已复制链接' : '复制链接'}</span>
            </button>

            {#if password.trim()}
              <button
                type="button"
                class="btn btn-soft"
                aria-label="一键复制分享链接与访问密码"
                onclick={handleCopyLinkAndPassword}
              >
                <Icon name={copiedMode === 'combo' ? 'check' : 'lock'} size={15} />
                <span>{copiedMode === 'combo' ? '已复制链接与密码' : '复制链接与密码'}</span>
              </button>
            {/if}

            <button
              type="button"
              class="btn btn-secondary"
              aria-label="在默认浏览器中打开分享页"
              onclick={handleOpenSharePage}
            >
              <Icon name="external-link" size={15} />
              <span>浏览器打开</span>
            </button>
          </div>

          <footer class="dialog-foot">
            <button
              type="button"
              class="btn btn-ghost"
              aria-label="返回重新配置分享页参数"
              onclick={() => {
                result = null;
                errorMessage = '';
              }}
            >
              重新配置
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              aria-label="完成并关闭品牌分享页窗口"
              onclick={onClose}
            >
              完成
            </button>
          </footer>
        </div>
      {:else}
        <form class="form-body" onsubmit={handleSubmit}>
          <div class="two-col">
            <label class="field-group">
              <span class="field-label">分享标题</span>
              <input
                type="text"
                class="text-input"
                maxlength="80"
                bind:value={title}
                placeholder="例如：新版首页设计稿标注"
                aria-label="输入分享页标题"
                data-autofocus
                required
              />
            </label>

            <label class="field-group">
              <span class="field-label">品牌署名</span>
              <input
                type="text"
                class="text-input"
                maxlength="40"
                bind:value={brandName}
                placeholder="例如：瞬贴 PinShot / 团队名称"
                aria-label="输入品牌署名"
              />
            </label>
          </div>

          <div class="field-group">
            <span class="field-label">访问密码保护（可选）</span>
            <div class="pwd-input-wrap">
              <input
                type={showPassword ? 'text' : 'password'}
                class="text-input"
                maxlength="64"
                autocomplete="new-password"
                bind:value={password}
                placeholder="留空则公开访问；填写后本地加密生成受保护分享页"
                aria-label="输入可选访问密码"
              />
              <button
                type="button"
                class="pwd-eye-btn"
                aria-label={showPassword ? '隐藏访问密码' : '显示访问密码'}
                onclick={() => (showPassword = !showPassword)}
              >
                <Icon name={showPassword ? 'eye-off' : 'eye'} size={15} />
              </button>
            </div>
            <span class="field-hint">
              填写密码后，系统将在本机加密媒体地址与说明后再上传，绝不暴露明文密码，兼容任意静态图床与私有云盘。
            </span>
          </div>

          {#if password.trim().length > 0}
            <label class="field-group">
              <span class="field-label">密码提示（可选）</span>
              <input
                type="text"
                class="text-input"
                maxlength="80"
                bind:value={passwordHint}
                placeholder="例如：项目代号小写拼音"
                aria-label="输入可选密码提示"
              />
            </label>
          {/if}

          <div class="field-group">
            <span class="field-label">链接有效期</span>
            <div class="expiry-row" role="group" aria-label="选择分享链接有效期">
              {#each EXPIRY_OPTIONS as opt (opt.id)}
                <button
                  type="button"
                  class="expiry-btn"
                  class:active={expiryPreset === opt.id}
                  aria-label={`设置分享链接有效期为${opt.label}`}
                  aria-pressed={expiryPreset === opt.id}
                  onclick={() => (expiryPreset = opt.id)}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
          </div>

          <label class="switch-row">
            <input
              type="checkbox"
              bind:checked={allowDownload}
              aria-label="允许访客一键下载原文件"
            />
            <span>允许访客在分享页中一键下载原文件</span>
          </label>

          <label class="field-group">
            <span class="field-label">访客批注回调地址（可选）</span>
            <input
              type="url"
              class="text-input"
              maxlength="300"
              bind:value={commentWebhookUrl}
              placeholder="https://hooks.example.com/comment（留空不显示批注栏）"
              aria-label="输入可选访客批注回调地址"
            />
          </label>

          {#if errorMessage}
            <div class="error-box" role="alert">
              <Icon name="alert-triangle" size={15} />
              <span>{errorMessage}</span>
            </div>
          {/if}

          <footer class="dialog-foot">
            <button
              type="button"
              class="btn btn-secondary"
              disabled={publishing}
              aria-label="取消生成分享页"
              onclick={onClose}
            >
              取消
            </button>
            <button
              type="submit"
              class="btn btn-primary"
              disabled={publishing}
              aria-label="生成并发布品牌分享页"
            >
              <Icon name={publishing ? 'loader' : 'sparkles'} size={15} />
              <span>{publishing ? '正在加密并发布…' : '生成品牌分享页'}</span>
            </button>
          </footer>
        </form>
      {/if}
    </div>
  </div>
{/if}

<style>
  .share-scrim {
    z-index: 90;
  }

  .share-dialog {
    width: min(540px, calc(100vw - 32px));
    max-height: calc(100vh - 36px);
    overflow-y: auto;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    color: var(--text-primary);
  }

  .dialog-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .head-main {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .head-badge {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .head-title {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .head-sub {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .form-body,
  .result-body {
    display: flex;
    flex-direction: column;
    gap: 13px;
  }

  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  @media (max-width: 520px) {
    .two-col {
      grid-template-columns: 1fr;
    }
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .field-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .field-hint {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .text-input {
    width: 100%;
    height: 36px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 13px;
  }

  .text-input:focus {
    border-color: var(--brand-primary);
    outline: none;
    box-shadow: 0 0 0 3px var(--brand-ring);
  }

  .pwd-input-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }

  .pwd-input-wrap .text-input {
    padding-right: 38px;
  }

  .pwd-eye-btn {
    position: absolute;
    right: 4px;
    width: 28px;
    height: 28px;
    border-radius: 6px;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .pwd-eye-btn:hover {
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
  }

  .expiry-row {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 6px;
  }

  .expiry-btn {
    height: 32px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 600;
  }

  .expiry-btn:hover {
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .expiry-btn.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .switch-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
    cursor: pointer;
    padding: 4px 2px;
  }

  .error-box {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
    font-weight: 600;
  }

  .result-banner {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .result-banner strong {
    display: block;
    font-size: 13.5px;
    margin-bottom: 2px;
  }

  .result-banner p {
    margin: 0;
    font-size: 12px;
    opacity: 0.92;
  }

  .result-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .meta-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 600;
  }

  .pwd-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .pwd-code {
    font-size: 13px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .result-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .dialog-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }
</style>
