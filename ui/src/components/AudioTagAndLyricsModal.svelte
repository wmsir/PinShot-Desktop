<script lang="ts">
  import Icon from './Icon.svelte';
  import { modalFocus } from '../lib/uiUtils';
  import {
    encodeBytesToBase64,
    readAudioMetadataAndLyrics,
    writeAudioMetadataAndLyrics,
    type AudioMetadataAndLyrics,
  } from '../lib/apiMediaV17';

  interface Props {
    open: boolean;
    filePath: string;
    initialTitle?: string;
    initialArtist?: string;
    initialAlbum?: string;
    currentLyricsLrc?: string;
    onSaved: (meta: AudioMetadataAndLyrics) => void;
    onClose: () => void;
  }

  let {
    open,
    filePath,
    initialTitle = '',
    initialArtist = '',
    initialAlbum = '',
    currentLyricsLrc = '',
    onSaved,
    onClose,
  }: Props = $props();

  let loading = $state(false);
  let saving = $state(false);
  let errorText = $state('');
  let formatLabel = $state('');
  let editable = $state(true);

  let title = $state('');
  let artist = $state('');
  let album = $state('');
  let lyrics = $state('');
  let coverMime = $state('');
  let coverBase64 = $state('');
  let coverChanged = $state(false);
  let clearCover = $state(false);
  let coverFileInputEl = $state<HTMLInputElement | null>(null);

  const coverPreviewUrl = $derived(
    !clearCover && coverBase64
      ? `data:${coverMime || 'image/jpeg'};base64,${coverBase64}`
      : ''
  );

  let loadSeq = 0;

  $effect(() => {
    if (!open) return;
    const targetPath = filePath.trim();
    const seq = ++loadSeq;
    errorText = '';
    coverChanged = false;
    clearCover = false;
    title = initialTitle;
    artist = initialArtist;
    album = initialAlbum;
    lyrics = '';
    coverMime = '';
    coverBase64 = '';

    if (!targetPath || targetPath.startsWith('http://') || targetPath.startsWith('https://')) {
      editable = false;
      formatLabel = '远程流媒体';
      return;
    }

    loading = true;
    void readAudioMetadataAndLyrics(targetPath)
      .then((meta) => {
        if (seq !== loadSeq) return;
        if (!meta) {
          editable = false;
          formatLabel = '只读预览';
          return;
        }
        formatLabel =
          meta.format === 'mp3'
            ? 'MP3 · ID3v2'
            : meta.format === 'flac'
              ? 'FLAC 无损标签'
              : meta.format === 'm4a'
                ? 'M4A / MP4 音频'
                : meta.format === 'ogg'
                  ? 'OGG · Vorbis 标签'
                  : meta.format === 'opus'
                    ? 'OPUS · OpusTags'
                    : meta.format === 'wav'
                      ? 'WAV · RIFF/ID3v2'
                      : meta.format === 'ape'
                        ? 'APE · APEv2 无损'
                        : meta.format === 'wv'
                          ? 'WV · WavPack APEv2'
                          : '暂不支持写入';
        editable = meta.editable;
        title = meta.title || initialTitle;
        artist = meta.artist || initialArtist;
        album = meta.album || initialAlbum;
        lyrics = meta.lyrics || '';
        coverMime = meta.coverMime || '';
        coverBase64 = meta.coverBase64 || '';
      })
      .catch((err) => {
        if (seq !== loadSeq) return;
        errorText = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
      })
      .finally(() => {
        if (seq === loadSeq) loading = false;
      });
  });

  function handleWindowKeydown(e: KeyboardEvent): void {
    if (!open || e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !saving) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  $effect(() => {
    if (!open || typeof window === 'undefined') return;
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });

  async function handleCoverFileSelected(ev: Event): Promise<void> {
    const input = ev.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    if (file.size > 16 * 1024 * 1024) {
      errorText = '封面图片不能超过 16 MB';
      return;
    }
    try {
      const buf = new Uint8Array(await file.arrayBuffer());
      coverBase64 = encodeBytesToBase64(buf);
      coverMime = file.type || 'image/jpeg';
      coverChanged = true;
      clearCover = false;
      errorText = '';
    } catch {
      errorText = '读取封面图片失败，请换一张图片重试';
    }
  }

  function handleClearCover(): void {
    coverBase64 = '';
    coverMime = '';
    coverChanged = true;
    clearCover = true;
  }

  function handleImportCurrentLyrics(): void {
    if (!currentLyricsLrc.trim()) return;
    lyrics = currentLyricsLrc.trim();
  }

  async function handleSave(): Promise<void> {
    if (saving || !editable) return;
    saving = true;
    errorText = '';
    try {
      const saved = await writeAudioMetadataAndLyrics(filePath, {
        title,
        artist,
        album,
        lyrics,
        coverMime: coverChanged ? coverMime : null,
        coverBase64: coverChanged ? (clearCover ? '' : coverBase64) : null,
        clearCover,
      });
      onSaved(saved);
      onClose();
    } catch (err) {
      errorText = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
    } finally {
      saving = false;
    }
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="atm-backdrop"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label="音频标签、专辑封面与内嵌歌词编辑器"
    onmousedown={(e) => {
      if (e.target === e.currentTarget && !saving) onClose();
    }}
  >
    <div class="atm-modal" use:modalFocus>
      <header class="atm-head">
        <div>
          <div class="atm-title-row">
            <h3>音频标签、封面与内嵌歌词</h3>
            {#if formatLabel}
              <span class="atm-badge">{formatLabel}</span>
            {/if}
          </div>
          <p class="atm-sub" title={filePath}>
            本地离线读写 MP3 / FLAC / M4A / OGG / OPUS / WAV / APE / WV 歌曲信息、封面图与同步 LRC 内嵌歌词
          </p>
        </div>
        <button
          type="button"
          class="atm-close"
          disabled={saving}
          aria-label="关闭音频标签编辑弹窗"
          onclick={onClose}
        >
          <Icon name="x" size={14} />
        </button>
      </header>

      <div class="atm-body">
        {#if loading}
          <div class="atm-loading">
            <Icon name="loader" size={18} />
            <span>正在读取本地音频标签与封面…</span>
          </div>
        {:else}
          {#if !editable}
            <div class="atm-notice" role="status">
              <Icon name="info" size={14} />
              <span>当前音频为远程流或只读格式，支持本地 MP3、FLAC、M4A/MP4、OGG、OPUS、WAV、APE、WV 文件离线写入标签与内嵌歌词。</span>
            </div>
          {/if}

          {#if errorText}
            <div class="atm-error" role="alert">
              <Icon name="alert-triangle" size={14} />
              <span>{errorText}</span>
            </div>
          {/if}

          <div class="atm-top-grid">
            <div class="atm-cover-col">
              <div class="atm-cover-box">
                {#if coverPreviewUrl}
                  <img src={coverPreviewUrl} alt="专辑封面预览" />
                {:else}
                  <div class="atm-cover-empty">
                    <Icon name="music" size={32} />
                    <span>暂无内嵌封面</span>
                  </div>
                {/if}
              </div>
              <input
                bind:this={coverFileInputEl}
                type="file"
                accept="image/jpeg,image/png,image/webp"
                class="atm-hidden-input"
                aria-label="选择本地专辑封面图片"
                onchange={handleCoverFileSelected}
              />
              <div class="atm-cover-btns">
                <button
                  type="button"
                  class="atm-btn-ghost"
                  disabled={!editable || saving}
                  aria-label="选择本地图片作为内嵌专辑封面"
                  onclick={() => coverFileInputEl?.click()}
                >
                  <Icon name="image" size={13} />
                  <span>更换封面</span>
                </button>
                {#if coverPreviewUrl}
                  <button
                    type="button"
                    class="atm-btn-ghost danger"
                    disabled={!editable || saving}
                    aria-label="清除音频内嵌专辑封面"
                    onclick={handleClearCover}
                  >
                    <Icon name="trash" size={13} />
                    <span>清除</span>
                  </button>
                {/if}
              </div>
            </div>

            <div class="atm-fields-col">
              <label class="atm-field">
                <span>歌曲标题</span>
                <input
                  type="text"
                  bind:value={title}
                  disabled={!editable || saving}
                  placeholder="输入歌曲名称"
                  aria-label="编辑歌曲标题"
                />
              </label>
              <label class="atm-field">
                <span>演唱者 / 艺术家</span>
                <input
                  type="text"
                  bind:value={artist}
                  disabled={!editable || saving}
                  placeholder="输入歌手或艺术家"
                  aria-label="编辑演唱者或艺术家"
                />
              </label>
              <label class="atm-field">
                <span>专辑名称</span>
                <input
                  type="text"
                  bind:value={album}
                  disabled={!editable || saving}
                  placeholder="输入所属专辑"
                  aria-label="编辑专辑名称"
                />
              </label>
            </div>
          </div>

          <div class="atm-lyrics-block">
            <div class="atm-lyrics-head">
              <label for="atm-lyrics-textarea">内嵌歌词（支持标准 LRC / 逐字增强 LRC 格式）</label>
              {#if currentLyricsLrc.trim() && editable}
                <button
                  type="button"
                  class="atm-btn-ghost"
                  disabled={saving}
                  aria-label="将当前播放台已校准的同步歌词填入内嵌歌词框"
                  onclick={handleImportCurrentLyrics}
                >
                  <Icon name="sparkles" size={12} />
                  <span>填入当前已校准歌词</span>
                </button>
              {/if}
            </div>
            <textarea
              id="atm-lyrics-textarea"
              rows="8"
              bind:value={lyrics}
              disabled={!editable || saving}
              placeholder="[00:01.20]输入或粘贴同步 LRC 歌词，保存后直接写入音频文件标签…"
              aria-label="编辑内嵌歌词文本"
            ></textarea>
          </div>
        {/if}
      </div>

      <footer class="atm-foot">
        <button
          type="button"
          class="atm-btn-ghost"
          disabled={saving}
          aria-label="取消编辑音频标签"
          onclick={onClose}
        >
          取消
        </button>
        <button
          type="button"
          class="atm-btn-primary"
          disabled={!editable || loading || saving}
          aria-label="将修改后的标签、封面与歌词离线写入音频文件"
          onclick={() => void handleSave()}
        >
          <Icon name={saving ? 'loader' : 'save'} size={14} />
          <span>{saving ? '写入中…' : '保存并写入文件'}</span>
        </button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .atm-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: rgba(2, 6, 23, 0.62);
    backdrop-filter: blur(8px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .atm-modal {
    width: min(680px, 100%);
    max-height: 88vh;
    background: var(--bg-card);
    color: var(--text-primary);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .atm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .atm-title-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .atm-head h3 {
    margin: 0;
    font-size: 15.5px;
    font-weight: 650;
  }

  .atm-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(37, 99, 235, 0.14);
    color: var(--brand-primary);
  }

  .atm-sub {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .atm-close {
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-secondary);
    width: 30px;
    height: 30px;
    border-radius: 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .atm-close:hover {
    background: var(--bg-card-hover);
    color: var(--text-primary);
  }

  .atm-body {
    padding: 16px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .atm-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 36px 0;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .atm-notice,
  .atm-error {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 12px;
    border-radius: 10px;
    font-size: 12.5px;
  }

  .atm-notice {
    background: rgba(59, 130, 246, 0.12);
    color: var(--text-primary);
  }

  .atm-error {
    background: rgba(239, 68, 68, 0.14);
    color: #ef4444;
  }

  .atm-top-grid {
    display: grid;
    grid-template-columns: 164px 1fr;
    gap: 16px;
    align-items: start;
  }

  .atm-cover-col {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .atm-cover-box {
    width: 164px;
    height: 164px;
    border-radius: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .atm-cover-box img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .atm-cover-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: 12px;
  }

  .atm-hidden-input {
    display: none;
  }

  .atm-cover-btns {
    display: flex;
    gap: 6px;
  }

  .atm-fields-col {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .atm-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .atm-field input,
  .atm-lyrics-block textarea {
    width: 100%;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    padding: 8px 11px;
    font-size: 13px;
    font-family: inherit;
  }

  .atm-field input:focus,
  .atm-lyrics-block textarea:focus {
    outline: none;
    border-color: var(--brand-primary);
  }

  .atm-lyrics-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .atm-lyrics-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .atm-lyrics-block textarea {
    resize: vertical;
    min-height: 140px;
    line-height: 1.55;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 12.5px;
  }

  .atm-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
  }

  .atm-btn-ghost,
  .atm-btn-primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    border-radius: 8px;
    padding: 6px 12px;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-primary);
  }

  .atm-btn-ghost:hover:not(:disabled) {
    background: var(--bg-card-hover);
  }

  .atm-btn-ghost.danger {
    color: #ef4444;
    border-color: rgba(239, 68, 68, 0.35);
  }

  .atm-btn-primary {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand, #ffffff);
  }

  .atm-btn-primary:disabled,
  .atm-btn-ghost:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  @media (max-width: 560px) {
    .atm-top-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
