<script module lang="ts">
  export type ShareExpiryPreset = 'forever' | '1h' | '24h' | '7d' | '30d';
  export type ShareHostingTab = 'official' | 'custom_page';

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

  export interface OfficialShareMediaPayload {
    bytes?: Uint8Array;
    pixelFormat?: 'rgba' | 'png' | 'raw_file';
    filePath?: string;
    mimeType: string;
    width?: number;
    height?: number;
    beautify?: unknown;
  }

  export interface OfficialCloudShareCommentItem {
    id: string;
    pinNumber: number;
    author: string;
    text: string;
    xPct?: number | null;
    yPct?: number | null;
    createdAt: number;
  }

  export interface OfficialCloudShareUploadResp {
    shortId: string;
    shareUrl: string;
    rawUrl: string;
    folderUrl?: string | null;
    folderSlug?: string | null;
    manageToken: string;
    expiresAt: number;
    sizeBytes: number;
    mimeType: string;
    copiedToClipboard: boolean;
  }

  export interface OfficialCloudShareStatsResp {
    shortId: string;
    title: string;
    mimeType: string;
    sizeBytes: number;
    width: number;
    height: number;
    createdAt: number;
    expiresAt: number;
    allowDownload: boolean;
    passwordProtected: boolean;
    folderSlug?: string | null;
    folderUrl?: string | null;
    shareUrl: string;
    viewCount: number;
    lastViewedAt: number;
    commentCount: number;
    comments: OfficialCloudShareCommentItem[];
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
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import {
    copyTextToClipboard,
    isTauriRuntime,
    openExternalUrl,
    packBinaryCommandPayload,
  } from '../lib/api';
  import { modalFocus } from '../lib/uiUtils';

  interface Props {
    open?: boolean;
    defaultTitle?: string;
    defaultBrandName?: string;
    initialMediaUrl?: string;
    initialFilePath?: string;
    initialMimeType?: string;
    mediaKind?: 'image' | 'video';
    width?: number;
    height?: number;
    getOfficialMediaPayload?: () => Promise<OfficialShareMediaPayload>;
    onPublish?: (spec: SharePagePublishSpec) => Promise<SharePagePublishResult>;
    onClose: () => void;
  }

  let {
    open = true,
    defaultTitle = '瞬贴高清分享',
    defaultBrandName = '瞬贴 PinShot',
    initialMediaUrl = '',
    initialFilePath = '',
    initialMimeType = '',
    mediaKind = 'image',
    width = 0,
    height = 0,
    getOfficialMediaPayload,
    onPublish,
    onClose,
  }: Props = $props();

  const EXPIRY_OPTIONS: Array<{
    id: ShareExpiryPreset;
    label: string;
    durationMs: number;
    hours: number;
    officialSupported: boolean;
  }> = [
    { id: '1h', label: '1 小时', durationMs: 60 * 60 * 1000, hours: 1, officialSupported: true },
    {
      id: '24h',
      label: '24 小时',
      durationMs: 24 * 60 * 60 * 1000,
      hours: 24,
      officialSupported: true,
    },
    {
      id: '7d',
      label: '7 天',
      durationMs: 7 * 24 * 60 * 60 * 1000,
      hours: 168,
      officialSupported: true,
    },
    {
      id: '30d',
      label: '30 天',
      durationMs: 30 * 24 * 60 * 60 * 1000,
      hours: 720,
      officialSupported: true,
    },
    { id: 'forever', label: '永久', durationMs: 0, hours: 720, officialSupported: false },
  ];

  const supportsOfficialShare = $derived(
    Boolean(getOfficialMediaPayload || initialFilePath.trim())
  );
  const supportsCustomPage = $derived(Boolean(onPublish));

  let activeTab = $state<ShareHostingTab>('official');
  let title = $state('');
  let brandName = $state('');
  let folderSlug = $state('');
  let password = $state('');
  let passwordHint = $state('');
  let showPassword = $state(false);
  let expiryPreset = $state<ShareExpiryPreset>('7d');
  let allowDownload = $state(true);
  let commentWebhookUrl = $state('');

  let initialized = $state(false);
  let publishing = $state(false);
  let refreshingStats = $state(false);
  let deletingShare = $state(false);
  let errorMessage = $state('');
  let result = $state<SharePagePublishResult | null>(null);
  let officialResult = $state<OfficialCloudShareUploadResp | null>(null);
  let officialStats = $state<OfficialCloudShareStatsResp | null>(null);
  let copiedMode = $state<'none' | 'link' | 'combo' | 'folder'>('none');
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    if (open && !initialized) {
      title = defaultTitle;
      brandName = defaultBrandName;
      activeTab = supportsOfficialShare ? 'official' : 'custom_page';
      if (activeTab === 'official' && expiryPreset === 'forever') {
        expiryPreset = '7d';
      }
      initialized = true;
    } else if (!open) {
      initialized = false;
    }
  });

  const visibleExpiryOptions = $derived(
    activeTab === 'official'
      ? EXPIRY_OPTIONS.filter((opt) => opt.officialSupported)
      : EXPIRY_OPTIONS
  );

  const activeExpiryLabel = $derived(
    EXPIRY_OPTIONS.find((opt) => opt.id === expiryPreset)?.label ?? '7 天'
  );

  function computeExpiresAtMs(): number {
    const found = EXPIRY_OPTIONS.find((opt) => opt.id === expiryPreset);
    if (!found || found.durationMs <= 0) return 0;
    return Date.now() + found.durationMs;
  }

  function computeExpiresHours(): number {
    return EXPIRY_OPTIONS.find((opt) => opt.id === expiryPreset)?.hours ?? 168;
  }

  function showCopiedFeedback(mode: 'link' | 'combo' | 'folder'): void {
    copiedMode = mode;
    if (copiedTimer) clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => {
      copiedMode = 'none';
    }, 2200);
  }

  function formatCommentTime(epochMs: number): string {
    if (!epochMs || epochMs <= 0) return '';
    try {
      return new Date(epochMs).toLocaleString('zh-CN', {
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
      });
    } catch {
      return '';
    }
  }

  async function refreshOfficialStats(): Promise<void> {
    if (!officialResult || refreshingStats || !isTauriRuntime()) return;
    refreshingStats = true;
    try {
      const stats = await invoke<OfficialCloudShareStatsResp>('get_official_cloud_share_stats', {
        shortId: officialResult.shortId,
        manageToken: officialResult.manageToken || null,
      });
      officialStats = stats;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      refreshingStats = false;
    }
  }

  async function handleDeleteOfficialShare(): Promise<void> {
    if (!officialResult || deletingShare || !isTauriRuntime()) return;
    deletingShare = true;
    errorMessage = '';
    try {
      await invoke<boolean>('delete_official_cloud_share', {
        shortId: officialResult.shortId,
        manageToken: officialResult.manageToken || null,
      });
      officialResult = null;
      officialStats = null;
      result = null;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      deletingShare = false;
    }
  }

  async function handleSubmit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (publishing) return;

    const cleanTitle = title.trim() || defaultTitle || '瞬贴云端分享';
    const cleanFolder = folderSlug.trim();
    if (activeTab === 'official' && cleanFolder && !/^[a-zA-Z0-9_-]{2,48}$/.test(cleanFolder)) {
      errorMessage = '团队空间标识仅支持 2–48 位英文字母、数字、连字符或下划线（如 design-review）';
      return;
    }

    if (activeTab === 'official') {
      if (!isTauriRuntime()) {
        errorMessage = '请在桌面客户端环境中使用一键官方云闪传';
        return;
      }
      publishing = true;
      errorMessage = '';
      try {
        const mediaPayload: OfficialShareMediaPayload = getOfficialMediaPayload
          ? await getOfficialMediaPayload()
          : {
              filePath: initialFilePath.trim(),
              mimeType:
                initialMimeType.trim() || (mediaKind === 'video' ? 'video/mp4' : 'image/png'),
              width,
              height,
            };

        const rawBytes = mediaPayload.bytes ?? new Uint8Array(0);
        const packed = packBinaryCommandPayload(
          {
            title: cleanTitle,
            mimeType: mediaPayload.mimeType,
            password: password.trim(),
            expiresHours: computeExpiresHours(),
            allowDownload,
            folderSlug: cleanFolder,
            copyToClipboard: true,
            filePath: mediaPayload.filePath ?? (initialFilePath.trim() || undefined),
            pixelFormat: mediaPayload.pixelFormat,
            width: mediaPayload.width ?? width,
            height: mediaPayload.height ?? height,
            beautify: mediaPayload.beautify,
          },
          rawBytes
        );

        const uploaded = await invoke<OfficialCloudShareUploadResp>(
          'upload_official_cloud_share_binary',
          packed
        );
        officialResult = uploaded;
        officialStats = {
          shortId: uploaded.shortId,
          title: cleanTitle,
          mimeType: uploaded.mimeType,
          sizeBytes: uploaded.sizeBytes,
          width: mediaPayload.width ?? width,
          height: mediaPayload.height ?? height,
          createdAt: Date.now(),
          expiresAt: uploaded.expiresAt,
          allowDownload,
          passwordProtected: Boolean(password.trim()),
          folderSlug: uploaded.folderSlug ?? (cleanFolder || null),
          folderUrl: uploaded.folderUrl ?? null,
          shareUrl: uploaded.shareUrl,
          viewCount: 0,
          lastViewedAt: 0,
          commentCount: 0,
          comments: [],
        };
        result = {
          shareUrl: uploaded.shareUrl,
          mediaUrl: uploaded.rawUrl,
        };
        await copyTextToClipboard(uploaded.shareUrl).catch(() => {});
        showCopiedFeedback('link');
      } catch (err) {
        errorMessage = err instanceof Error ? err.message : String(err);
      } finally {
        publishing = false;
      }
      return;
    }

    if (!onPublish) {
      errorMessage = '当前视图未配置自有云盘静态分享回调，请切换至官方云闪传';
      return;
    }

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

      officialResult = null;
      officialStats = null;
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

  async function handleCopyFolderLink(): Promise<void> {
    const fUrl = officialResult?.folderUrl || officialStats?.folderUrl;
    if (!fUrl) return;
    await copyTextToClipboard(fUrl);
    showCopiedFeedback('folder');
  }

  async function handleCopyLinkAndPassword(): Promise<void> {
    if (!result?.shareUrl) return;
    const cleanTitle = title.trim() || defaultTitle || '瞬贴分享';
    const lines = [`${cleanTitle}`, `分享短链：${result.shareUrl}`];
    if (password.trim()) {
      lines.push(`访问密码：${password.trim()}`);
    }
    if (officialResult?.folderUrl) {
      lines.push(`团队合集：${officialResult.folderUrl}`);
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
            <Icon name={activeTab === 'official' ? 'cloud' : 'globe'} size={16} />
          </span>
          <div>
            <h2 id="share-modal-title" class="head-title">云端短链与空间点选批注分享</h2>
            <p class="head-sub">
              一键生成 fwpt.cn 免配置云闪传短链，支持画面任意位置点击打点批注、浏览统计与团队空间归档。
            </p>
          </div>
        </div>
        <button
          type="button"
          class="btn-icon"
          aria-label="关闭云端分享弹窗"
          onclick={onClose}
        >
          <Icon name="x" size={16} />
        </button>
      </header>

      {#if !result && supportsOfficialShare && supportsCustomPage}
        <div class="mode-tabs" role="tablist" aria-label="选择云端分享托管方式">
          <button
            type="button"
            role="tab"
            class="mode-tab"
            class:active={activeTab === 'official'}
            aria-selected={activeTab === 'official'}
            onclick={() => {
              activeTab = 'official';
              if (expiryPreset === 'forever') expiryPreset = '7d';
              errorMessage = '';
            }}
          >
            <Icon name="zap" size={13} />
            <span>官方云闪传短链（零配置）</span>
          </button>
          <button
            type="button"
            role="tab"
            class="mode-tab"
            class:active={activeTab === 'custom_page'}
            aria-selected={activeTab === 'custom_page'}
            onclick={() => {
              activeTab = 'custom_page';
              errorMessage = '';
            }}
          >
            <Icon name="database" size={13} />
            <span>自有云盘 / 品牌静态页</span>
          </button>
        </div>
      {/if}

      {#if result}
        <div class="result-body">
          <div class="result-banner">
            <Icon name="shield-check" size={18} />
            <div>
              <strong>
                {officialResult ? '官方云闪传短链已生成并自动复制' : '品牌分享页已生成并发布'}
              </strong>
              <p>
                {#if officialResult}
                  访客打开链接后可直接点击画面任意坐标打下 #1、#2 空间锚点批注，您可在此实时刷新查看。
                {:else}
                  {password.trim()
                    ? '已启用本地加密访问密码保护，密码不会明文写入分享页。'
                    : '公开可访问静态分享页，可直接发送给同事或客户预览。'}
                {/if}
              </p>
            </div>
          </div>

          <div class="result-meta">
            <span class="meta-chip">
              <Icon name={password.trim() ? 'lock' : 'unlock'} size={13} />
              {password.trim() ? '密码保护' : '公开短链'}
            </span>
            <span class="meta-chip">
              <Icon name="clock" size={13} />
              有效期：{activeExpiryLabel}
            </span>
            <span class="meta-chip">
              <Icon name="download" size={13} />
              {allowDownload ? '允许下载原件' : '仅在线预览'}
            </span>
            {#if officialStats}
              <span class="meta-chip highlight">
                <Icon name="eye" size={13} />
                浏览 {officialStats.viewCount} 次 · 批注 {officialStats.commentCount} 条
              </span>
            {/if}
          </div>

          <label class="field-group">
            <span class="field-label">分享短链访问地址</span>
            <input
              type="text"
              class="text-input mono"
              value={result.shareUrl}
              readonly
              aria-label="生成的云端分享短链"
              onclick={(e) => e.currentTarget.select()}
            />
          </label>

          {#if officialResult?.folderUrl}
            <div class="pwd-card">
              <div class="folder-info">
                <span class="field-label">团队共享合集页（#{officialResult.folderSlug}）</span>
                <code class="mono folder-url selectable">{officialResult.folderUrl}</code>
              </div>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="复制团队共享合集链接"
                onclick={handleCopyFolderLink}
              >
                <Icon name={copiedMode === 'folder' ? 'check' : 'folder'} size={13} />
                <span>{copiedMode === 'folder' ? '已复制' : '复制合集'}</span>
              </button>
            </div>
          {/if}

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
              aria-label="复制分享短链"
              onclick={handleCopyLink}
            >
              <Icon name={copiedMode === 'link' ? 'check' : 'copy'} size={15} />
              <span>{copiedMode === 'link' ? '已复制短链' : '复制短链'}</span>
            </button>

            {#if password.trim() || officialResult?.folderUrl}
              <button
                type="button"
                class="btn btn-soft"
                aria-label="一键复制分享链接与访问说明"
                onclick={handleCopyLinkAndPassword}
              >
                <Icon name={copiedMode === 'combo' ? 'check' : 'lock'} size={15} />
                <span>{copiedMode === 'combo' ? '已复制口令' : '复制链接与口令'}</span>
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

            {#if officialResult}
              <button
                type="button"
                class="btn btn-secondary"
                disabled={refreshingStats}
                aria-label="刷新实时浏览次数与访客空间打点批注"
                onclick={refreshOfficialStats}
              >
                <Icon name={refreshingStats ? 'loader' : 'refresh'} size={14} />
                <span>刷新批注</span>
              </button>
            {/if}
          </div>

          {#if officialResult && officialStats}
            <section class="comments-panel" aria-label="访客空间锚点批注列表">
              <div class="comments-head">
                <strong>空间锚点批注（{officialStats.comments.length}）</strong>
                <span class="field-hint">访客在网页端点击画面任意位置即可打点留言</span>
              </div>
              {#if officialStats.comments.length === 0}
                <p class="comments-empty">
                  暂无访客批注。将短链发给同事后，点击上方「刷新批注」即可同步对方标记的 #1、#2 坐标意见。
                </p>
              {:else}
                <ul class="comments-list">
                  {#each officialStats.comments as item (item.id)}
                    <li class="comment-item">
                      <span class="pin-badge mono">#{item.pinNumber}</span>
                      <div class="comment-content">
                        <div class="comment-top">
                          <strong>{item.author || '访客'}</strong>
                          {#if item.xPct != null && item.yPct != null}
                            <span class="coord-chip mono">
                              坐标 {item.xPct.toFixed(1)}%, {item.yPct.toFixed(1)}%
                            </span>
                          {/if}
                          <span class="comment-time">{formatCommentTime(item.createdAt)}</span>
                        </div>
                        <p>{item.text}</p>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
            </section>
          {/if}

          {#if errorMessage}
            <div class="error-box" role="alert">
              <Icon name="alert-triangle" size={15} />
              <span>{errorMessage}</span>
            </div>
          {/if}

          <footer class="dialog-foot">
            {#if officialResult}
              <button
                type="button"
                class="btn btn-ghost danger-text"
                disabled={deletingShare}
                aria-label="立即销毁此云端分享短链"
                onclick={handleDeleteOfficialShare}
              >
                <Icon name="trash" size={14} />
                <span>{deletingShare ? '正在销毁…' : '销毁此短链'}</span>
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-ghost"
              aria-label="返回重新配置分享参数"
              onclick={() => {
                result = null;
                officialResult = null;
                officialStats = null;
                errorMessage = '';
              }}
            >
              重新发布
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              aria-label="完成并关闭分享窗口"
              onclick={onClose}
            >
              完成
            </button>
          </footer>
        </div>
      {:else}
        <form class="form-body" onsubmit={handleSubmit}>
          {#if activeTab === 'official'}
            <div class="two-col">
              <label class="field-group">
                <span class="field-label">分享标题</span>
                <input
                  type="text"
                  class="text-input"
                  maxlength="80"
                  bind:value={title}
                  placeholder="例如：新版首页视觉走查"
                  aria-label="输入云端分享标题"
                  data-autofocus
                  required
                />
              </label>

              <label class="field-group">
                <span class="field-label">团队共享空间标识（可选）</span>
                <input
                  type="text"
                  class="text-input mono"
                  maxlength="48"
                  bind:value={folderSlug}
                  placeholder="例如：design-sprint-12"
                  aria-label="输入可选团队共享空间短标识"
                />
              </label>
            </div>
          {:else}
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
          {/if}

          <div class="field-group">
            <span class="field-label">访问密码保护（可选）</span>
            <div class="pwd-input-wrap">
              <input
                type={showPassword ? 'text' : 'password'}
                class="text-input"
                maxlength="64"
                autocomplete="new-password"
                bind:value={password}
                placeholder={activeTab === 'official'
                  ? '留空则免密打开；填写后访客需验证密码方可预览与打点批注'
                  : '留空则公开访问；填写后本地加密生成受保护分享页'}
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
              {#if activeTab === 'official'}
                零配置直传 fwpt.cn 官方云空间（单文件最大 20 MB），支持图片、设计稿/CAD/RAW、办公文档/电子书、压缩包与音视频安全沙箱分享、网页打点批注、浏览量统计与到期自动清理。
              {:else}
                填写密码后，系统将在本机加密媒体地址与说明后再上传，兼容任意私有云盘与静态存储。
              {/if}
            </span>
          </div>

          {#if activeTab === 'custom_page' && password.trim().length > 0}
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
            <span class="field-label">短链有效期</span>
            <div
              class="expiry-row"
              class:four-cols={activeTab === 'official'}
              role="group"
              aria-label="选择分享链接有效期"
            >
              {#each visibleExpiryOptions as opt (opt.id)}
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

          {#if activeTab === 'custom_page'}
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
          {/if}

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
              aria-label="取消生成分享链接"
              onclick={onClose}
            >
              取消
            </button>
            <button
              type="submit"
              class="btn btn-primary"
              disabled={publishing}
              aria-label="立即生成云端分享短链"
            >
              <Icon name={publishing ? 'loader' : 'sparkles'} size={15} />
              <span>
                {publishing
                  ? '正在上传并生成短链…'
                  : activeTab === 'official'
                    ? '一键生成官方短链'
                    : '生成品牌分享页'}
              </span>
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
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 36px);
    overflow-y: auto;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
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
    line-height: 1.4;
  }

  .mode-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .mode-tab {
    height: 32px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }

  .mode-tab.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .form-body,
  .result-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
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

  .expiry-row.four-cols {
    grid-template-columns: repeat(4, 1fr);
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

  .meta-chip.highlight {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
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

  .folder-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .folder-url {
    font-size: 11.5px;
    color: var(--brand-text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .comments-panel {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .comments-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }

  .comments-empty {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .comments-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
    max-height: 150px;
    overflow-y: auto;
  }

  .comment-item {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 9px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .pin-badge {
    min-width: 24px;
    height: 20px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-size: 11px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .comment-content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .comment-top {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    font-size: 11.5px;
  }

  .coord-chip {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 10.5px;
  }

  .comment-time {
    margin-left: auto;
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .comment-content p {
    margin: 0;
    font-size: 12px;
    color: var(--text-primary);
    word-break: break-word;
  }

  .danger-text {
    color: var(--status-danger);
    margin-right: auto;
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
