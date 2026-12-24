<script lang="ts">
  import Icon from './Icon.svelte';
  import { modalFocus } from '../lib/uiUtils';
  import {
    AUDIO_EQ_PRESETS,
    CHINESE_SCRIPT_OPTIONS,
    CUSTOM_BG_ATMOSPHERE_PRESETS,
    EQ_BAND_LABELS,
    MEDIA_BG_THEMES,
    PLAYER_SHORTCUT_CATALOG,
    SUBTITLE_TARGET_LANG_OPTIONS,
    buildDefaultKeybindings,
    createDefaultMediaPlayerPreferences,
    getEqGainsForPreferences,
    normalizeKeyboardEventCombo,
    type AspectMode,
    type AudioEqPresetId,
    type ChineseScriptMode,
    type MediaBgThemeId,
    type MediaPlayerPreferences,
    type MouseWheelAction,
    type PlayerShortcutAction,
    type RepeatMode,
    type SubtitleTargetLang,
  } from '../lib/mediaPlayerSettings';

  import {
    createDefaultMediaCustomBgInfo,
    type MediaCustomBgInfo,
  } from '../lib/types';

  interface Props {
    open: boolean;
    initialTab?: 'playback' | 'eq' | 'subtitle' | 'shortcuts';
    prefs: MediaPlayerPreferences;
    customBgInfo?: MediaCustomBgInfo;
    onPickCustomBg?: () => void;
    onClearCustomBg?: () => void;
    onUpdate: (next: MediaPlayerPreferences) => void;
    onClose: () => void;
  }

  let {
    open,
    initialTab = 'playback',
    prefs,
    customBgInfo = createDefaultMediaCustomBgInfo(),
    onPickCustomBg,
    onClearCustomBg,
    onUpdate,
    onClose,
  }: Props = $props();
  let activeTab = $state<'playback' | 'eq' | 'subtitle' | 'shortcuts'>('playback');
  let recordingAction = $state<PlayerShortcutAction | null>(null);
  let shortcutSearch = $state('');

  $effect(() => {
    if (open) {
      activeTab = initialTab;
      recordingAction = null;
    }
  });

  const eqGains = $derived(getEqGainsForPreferences(prefs));

  const categoryLabels: Record<string, string> = {
    playback: '播放与进度导航',
    speed_frame: '精细调速与逐帧步进',
    audio_video: '音量、画面比例、旋转与截图',
    subtitle_study: '双语字幕与 A-B 精听控制',
    playlist_tools: '播放队列、循环、均衡器与定时',
  };

  const filteredShortcuts = $derived.by(() => {
    const q = shortcutSearch.trim().toLowerCase();
    if (!q) return PLAYER_SHORTCUT_CATALOG;
    return PLAYER_SHORTCUT_CATALOG.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        (prefs.keybindings[item.action] ?? item.defaultCombo).toLowerCase().includes(q) ||
        (item.altCombo ?? '').toLowerCase().includes(q)
    );
  });

  function patch(partial: Partial<MediaPlayerPreferences>): void {
    onUpdate({ ...prefs, ...partial });
  }

  function selectEqPreset(id: AudioEqPresetId): void {
    if (id === 'custom') {
      patch({ audioEqPreset: 'custom' });
      return;
    }
    const found = AUDIO_EQ_PRESETS.find((p) => p.id === id);
    patch({
      audioEqPreset: id,
      customEqBands: found ? [...found.gainsDb] : [...prefs.customEqBands],
    });
  }

  function updateEqBand(index: number, gainDb: number): void {
    const next = [...eqGains];
    next[index] = Math.max(-12, Math.min(12, Number(gainDb)));
    patch({ audioEqPreset: 'custom', customEqBands: next });
  }

  function handleWindowKeydown(e: KeyboardEvent): void {
    if (!open || e.isComposing || e.keyCode === 229) return;
    if (recordingAction) {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        recordingAction = null;
        return;
      }
      if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) {
        return;
      }
      const combo = normalizeKeyboardEventCombo(e);
      // Clear any conflicting action bound to the exact same shortcut combo
      const nextBindings = { ...prefs.keybindings };
      for (const act of Object.keys(nextBindings) as PlayerShortcutAction[]) {
        if (act !== recordingAction && nextBindings[act]?.toLowerCase() === combo.toLowerCase()) {
          nextBindings[act] = '';
        }
      }
      nextBindings[recordingAction] = combo;
      patch({
        keybindings: nextBindings,
      });
      recordingAction = null;
      return;
    }
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  let resetAllArmed = $state(false);
  let resetAllTimer: ReturnType<typeof setTimeout> | null = null;

  function handleResetAllClick(): void {
    if (!resetAllArmed) {
      resetAllArmed = true;
      if (resetAllTimer) clearTimeout(resetAllTimer);
      resetAllTimer = setTimeout(() => {
        resetAllArmed = false;
        resetAllTimer = null;
      }, 4000);
      return;
    }
    resetAllArmed = false;
    if (resetAllTimer) {
      clearTimeout(resetAllTimer);
      resetAllTimer = null;
    }
    onUpdate(createDefaultMediaPlayerPreferences());
  }

  $effect(() => {
    if (!open && resetAllTimer) {
      clearTimeout(resetAllTimer);
      resetAllTimer = null;
      resetAllArmed = false;
    }
  });

  $effect(() => {
    if (!open || typeof window === 'undefined') return;
    // Capture-phase listener ensures binding `Enter`/`Space` is captured BEFORE focused keycap buttons toggle.
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="mps-backdrop"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label="播放操作设置、10 段均衡器与快捷键速查"
    onmousedown={(e) => {
      if (e.target === e.currentTarget && !recordingAction) onClose();
    }}
  >
    <div class="mps-modal" use:modalFocus>
      <header class="mps-head">
        <div>
          <h3>全能影音操控设置与快捷键大全</h3>
          <p>融合 PotPlayer / IINA / Foobar2000 习惯 · 所有偏好与键位均实时生效并自动保存</p>
        </div>
        <button type="button" class="mps-close" aria-label="关闭设置弹窗" onclick={onClose}>
          <Icon name="x" size={14} />
        </button>
      </header>

      <div class="mps-tabs" role="tablist" aria-label="播放器设置分类">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'playback'}
          class="mps-tab"
          class:active={activeTab === 'playback'}
          aria-label="播放与手势习惯设置"
          onclick={() => (activeTab = 'playback')}
        >
          播放与片头片尾
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'eq'}
          class="mps-tab"
          class:active={activeTab === 'eq'}
          aria-label="10 段音乐与人声均衡器"
          onclick={() => (activeTab = 'eq')}
        >
          10 段均衡器
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'subtitle'}
          class="mps-tab"
          class:active={activeTab === 'subtitle'}
          aria-label="双语字幕外观与划词精听设置"
          onclick={() => (activeTab = 'subtitle')}
        >
          字幕与精听
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'shortcuts'}
          class="mps-tab"
          class:active={activeTab === 'shortcuts'}
          aria-label="快捷键速查表与自定义键位"
          onclick={() => (activeTab = 'shortcuts')}
        >
          快捷键大全 ({PLAYER_SHORTCUT_CATALOG.length})
        </button>
      </div>

      <div class="mps-body">
        {#if activeTab === 'playback'}
          <div class="mps-theme-section">
            <div class="mps-theme-head">
              <strong>影音界面背景皮肤</strong>
              <span>切换后主窗口与独立影院窗实时同步</span>
            </div>
            <div class="mps-theme-grid" role="radiogroup" aria-label="选择影音界面背景皮肤">
              {#each MEDIA_BG_THEMES as skin (skin.id)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={prefs.uiBgTheme === skin.id}
                  class="mps-theme-card"
                  class:active={prefs.uiBgTheme === skin.id}
                  aria-label={`切换影音背景为 ${skin.label}`}
                  onclick={() => patch({ uiBgTheme: skin.id as MediaBgThemeId })}
                >
                  <span class="mps-theme-swatch" style={`background: ${skin.swatch};`}></span>
                  <span class="mps-theme-meta">
                    <strong>{skin.label}</strong>
                    <small>{skin.tagline}</small>
                  </span>
                </button>
              {/each}
            </div>

            {#if onPickCustomBg}
              <div class="mps-custom-bg-row">
                <div class="mps-custom-bg-lead">
                  {#if customBgInfo.installed && customBgInfo.imageUrl}
                    <img class="mps-custom-bg-thumb" src={customBgInfo.imageUrl} alt="" decoding="async" />
                  {:else}
                    <span class="mps-custom-bg-placeholder" aria-hidden="true">
                      <Icon name="image" size={16} />
                    </span>
                  {/if}
                  <div class="mps-theme-meta">
                    <strong>自定义背景图片</strong>
                    <small>
                      {customBgInfo.installed
                        ? customBgInfo.fileName || '已设置本地壁纸'
                        : '支持 PNG / JPG / WebP / GIF 本地图片'}
                    </small>
                  </div>
                </div>
                <div class="mps-custom-bg-ops">
                  {#if customBgInfo.installed && prefs.uiBgTheme !== 'custom_image'}
                    <button
                      type="button"
                      class="mps-btn-ghost"
                      aria-label="应用已保存的自定义背景图片"
                      onclick={() => patch({ uiBgTheme: 'custom_image' })}
                    >
                      使用图片
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="mps-btn-ghost"
                    aria-label="选择本地自定义背景图片"
                    onclick={onPickCustomBg}
                  >
                    {customBgInfo.installed ? '更换图片' : '选择图片'}
                  </button>
                  {#if customBgInfo.installed && onClearCustomBg}
                    <button
                      type="button"
                      class="mps-btn-ghost"
                      aria-label="清除自定义背景图片"
                      onclick={onClearCustomBg}
                    >
                      清除
                    </button>
                  {/if}
                </div>
              </div>

              {#if customBgInfo.installed && prefs.uiBgTheme === 'custom_image'}
                <div class="mps-custom-bg-presets" role="group" aria-label="背景氛围一键预设">
                  {#each CUSTOM_BG_ATMOSPHERE_PRESETS as preset (preset.id)}
                    <button
                      type="button"
                      class="mps-chip"
                      class:active={prefs.customBgBlurPx === preset.blurPx && prefs.customBgDimPct === preset.dimPct}
                      aria-label={`应用${preset.label}背景氛围`}
                      onclick={() => patch({ customBgBlurPx: preset.blurPx, customBgDimPct: preset.dimPct })}
                    >
                      {preset.label}
                    </button>
                  {/each}
                </div>
                <div class="mps-custom-bg-sliders">
                  <label class="mps-field">
                    <span>背景模糊度（{prefs.customBgBlurPx}px）</span>
                    <input
                      type="range"
                      min="0"
                      max="28"
                      step="1"
                      aria-label="调整自定义背景模糊度"
                      value={prefs.customBgBlurPx}
                      oninput={(e) => patch({ customBgBlurPx: Number((e.target as HTMLInputElement).value) })}
                    />
                  </label>
                  <label class="mps-field">
                    <span>文字可读遮罩暗度（{prefs.customBgDimPct}%）</span>
                    <input
                      type="range"
                      min="10"
                      max="85"
                      step="1"
                      aria-label="调整自定义背景遮罩暗度"
                      value={prefs.customBgDimPct}
                      oninput={(e) => patch({ customBgDimPct: Number((e.target as HTMLInputElement).value) })}
                    />
                  </label>
                </div>
              {/if}
            {/if}
          </div>

          <div class="mps-grid">
            <label class="mps-field">
              <span>方向键短跨步（← / →）</span>
              <select
                aria-label="选择方向键短跨步秒数"
                value={prefs.seekShortSec}
                onchange={(e) => patch({ seekShortSec: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={3}>3 秒</option>
                <option value={5}>5 秒（推荐）</option>
                <option value={10}>10 秒</option>
                <option value={15}>15 秒</option>
              </select>
            </label>

            <label class="mps-field">
              <span>Ctrl + 方向键大跨步</span>
              <select
                aria-label="选择大跨步秒数"
                value={prefs.seekLongSec}
                onchange={(e) => patch({ seekLongSec: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={15}>15 秒</option>
                <option value={30}>30 秒（推荐）</option>
                <option value={60}>60 秒</option>
              </select>
            </label>

            <label class="mps-field">
              <span>长按画面极速倍速</span>
              <select
                aria-label="选择长按极速倍速"
                value={prefs.holdBoostSpeed}
                onchange={(e) => patch({ holdBoostSpeed: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={1.5}>1.5×</option>
                <option value={2.0}>2.0×（推荐）</option>
                <option value={2.5}>2.5×</option>
                <option value={3.0}>3.0×</option>
              </select>
            </label>

            <label class="mps-field">
              <span>C / X 精细调速步进</span>
              <select
                aria-label="选择精细调速步进"
                value={prefs.speedStep}
                onchange={(e) => patch({ speedStep: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={0.05}>0.05×（极致细腻）</option>
                <option value={0.1}>0.10×（PotPlayer 经典）</option>
                <option value={0.25}>0.25×</option>
              </select>
            </label>

            <label class="mps-field">
              <span>自动跳过片头（秒，追剧神器）</span>
              <input
                type="number"
                min="0"
                max="600"
                step="5"
                aria-label="设置自动跳过片头秒数"
                value={prefs.skipIntroSec}
                onchange={(e) => patch({ skipIntroSec: Math.max(0, Math.min(600, Number((e.target as HTMLInputElement).value) || 0)) })}
              />
            </label>

            <label class="mps-field">
              <span>自动跳过片尾（秒，距结尾提前切下集）</span>
              <input
                type="number"
                min="0"
                max="600"
                step="5"
                aria-label="设置自动跳过片尾秒数"
                value={prefs.skipOutroSec}
                onchange={(e) => patch({ skipOutroSec: Math.max(0, Math.min(600, Number((e.target as HTMLInputElement).value) || 0)) })}
              />
            </label>

            <label class="mps-field">
              <span>循环与队列播放模式</span>
              <select
                aria-label="选择循环播放模式"
                value={prefs.repeatMode}
                onchange={(e) => patch({ repeatMode: (e.target as HTMLSelectElement).value as RepeatMode })}
              >
                <option value="list">列表循环</option>
                <option value="one">单曲 / 单集循环</option>
                <option value="shuffle">随机播放</option>
                <option value="off">顺序播完停止</option>
              </select>
            </label>

            <label class="mps-field">
              <span>睡眠定时停止</span>
              <select
                aria-label="选择睡眠定时时长"
                value={prefs.sleepTimerMinutes}
                onchange={(e) => patch({ sleepTimerMinutes: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={0}>关闭</option>
                <option value={-1}>播完当前曲目 / 本集后暂停</option>
                <option value={15}>15 分钟后暂停</option>
                <option value={30}>30 分钟后暂停</option>
                <option value={45}>45 分钟后暂停</option>
                <option value={60}>60 分钟后暂停</option>
              </select>
            </label>

            <label class="mps-field">
              <span>鼠标滚轮默认行为</span>
              <select
                aria-label="选择鼠标滚轮行为"
                value={prefs.mouseWheelAction}
                onchange={(e) => patch({ mouseWheelAction: (e.target as HTMLSelectElement).value as MouseWheelAction })}
              >
                <option value="volume">调节音量（Shift 调速 / Ctrl 缩放）</option>
                <option value="seek">快进 / 快退进度</option>
                <option value="speed">精细调节播放倍速</option>
                <option value="zoom">缩放画面大小</option>
              </select>
            </label>

            <label class="mps-field">
              <span>双击播放画面行为</span>
              <select
                aria-label="选择双击画面行为"
                value={prefs.doubleClickAction}
                onchange={(e) => patch({ doubleClickAction: (e.target as HTMLSelectElement).value as 'fullscreen' | 'play_pause' })}
              >
                <option value="fullscreen">切换全屏（PotPlayer / IINA 经典）</option>
                <option value="play_pause">播放 / 暂停</option>
              </select>
            </label>

            <label class="mps-field">
              <span>默认画面比例</span>
              <select
                aria-label="选择默认画面比例"
                value={prefs.defaultAspectMode}
                onchange={(e) => patch({ defaultAspectMode: (e.target as HTMLSelectElement).value as AspectMode })}
              >
                <option value="auto">原始比例自适应</option>
                <option value="16:9">16:9 宽屏</option>
                <option value="4:3">4:3 经典</option>
                <option value="21:9">21:9 影院宽幅</option>
                <option value="fill">铺满裁切</option>
                <option value="stretch">强制拉伸</option>
              </select>
            </label>
          </div>

          <div class="mps-checks">
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.autoResume}
                onchange={(e) => patch({ autoResume: (e.target as HTMLInputElement).checked })}
              />
              <span>自动断点续播（记忆每部片源与音乐进度）</span>
            </label>
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.autoPlayNext}
                onchange={(e) => patch({ autoPlayNext: (e.target as HTMLInputElement).checked })}
              />
              <span>播完自动连播下一集 / 下一首</span>
            </label>
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.preservePitch}
                onchange={(e) => patch({ preservePitch: (e.target as HTMLInputElement).checked })}
              />
              <span>变速不变调（精听与加速看课保持人声自然）</span>
            </label>
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.showSyncedLyricsInAudio}
                onchange={(e) => patch({ showSyncedLyricsInAudio: (e.target as HTMLInputElement).checked })}
              />
              <span>纯音频模式显示 LRC / 字幕实时滚动歌词（点击歌词跳转）</span>
            </label>
          </div>
        {:else if activeTab === 'eq'}
          <div class="mps-preset-row">
            {#each AUDIO_EQ_PRESETS as p}
              <button
                type="button"
                class="mps-chip"
                class:active={prefs.audioEqPreset === p.id}
                title={p.desc}
                aria-label={`选择均衡器预设 ${p.label}`}
                onclick={() => selectEqPreset(p.id)}
              >
                {p.label}
              </button>
            {/each}
            <button
              type="button"
              class="mps-chip"
              class:active={prefs.audioEqPreset === 'custom'}
              aria-label="自定义 10 段均衡器"
              onclick={() => selectEqPreset('custom')}
            >
              自定义
            </button>
          </div>

          <div class="mps-eq-stage">
            {#each EQ_BAND_LABELS as freqLabel, idx}
              <div class="mps-eq-col">
                <span class="mps-eq-db">{eqGains[idx] > 0 ? `+${eqGains[idx]}` : eqGains[idx]}</span>
                <input
                  type="range"
                  min="-12"
                  max="12"
                  step="1"
                  class="mps-eq-slider"
                  aria-label={`${freqLabel} 频段增益`}
                  value={eqGains[idx]}
                  oninput={(e) => updateEqBand(idx, Number((e.target as HTMLInputElement).value))}
                />
                <span class="mps-eq-hz">{freqLabel}</span>
              </div>
            {/each}
          </div>

          <div class="mps-grid">
            <label class="mps-field">
              <span>最大音量增益上限（声卡放大）</span>
              <select
                aria-label="选择音量增益上限"
                value={prefs.maxVolumePercent}
                onchange={(e) => patch({ maxVolumePercent: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={100}>100%（原生无放大）</option>
                <option value={150}>150%（适度放大）</option>
                <option value={200}>200%（PotPlayer 经典 2 倍放大）</option>
              </select>
            </label>
            <label class="mps-field">
              <span>方向键 / 滚轮音量步长</span>
              <select
                aria-label="选择音量调节步长"
                value={prefs.volumeStep}
                onchange={(e) => patch({ volumeStep: Number((e.target as HTMLSelectElement).value) })}
              >
                <option value={2}>2%（精细）</option>
                <option value={5}>5%（推荐）</option>
                <option value={10}>10%</option>
              </select>
            </label>
          </div>
        {:else if activeTab === 'subtitle'}
          <div class="mps-grid">
            <label class="mps-field">
              <span>默认翻译目标语言</span>
              <select
                aria-label="选择默认字幕与歌词翻译目标语言"
                value={prefs.translationTargetLang}
                onchange={(e) => {
                  const nextLang = (e.target as HTMLSelectElement).value as SubtitleTargetLang;
                  const nextScript: ChineseScriptMode =
                    nextLang === 'zh-CN' || nextLang === 'zh-TW' ? nextLang : prefs.chineseScriptMode;
                  patch({ translationTargetLang: nextLang, chineseScriptMode: nextScript });
                }}
              >
                {#each SUBTITLE_TARGET_LANG_OPTIONS as opt (opt.id)}
                  <option value={opt.id}>{opt.label}</option>
                {/each}
              </select>
            </label>
            <label class="mps-field">
              <span>中文歌词 / 字幕简繁统一</span>
              <select
                aria-label="选择中文歌词与字幕简繁显示偏好"
                value={prefs.chineseScriptMode}
                onchange={(e) =>
                  patch({ chineseScriptMode: (e.target as HTMLSelectElement).value as ChineseScriptMode })}
              >
                {#each CHINESE_SCRIPT_OPTIONS as opt (opt.id)}
                  <option value={opt.id}>{opt.label}</option>
                {/each}
              </select>
            </label>
            <label class="mps-field">
              <span>字幕主字号（{prefs.subtitleFontSizePx}px）</span>
              <input
                type="range"
                min="14"
                max="44"
                step="1"
                aria-label="调整字幕主字号"
                value={prefs.subtitleFontSizePx}
                oninput={(e) => patch({ subtitleFontSizePx: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
            <label class="mps-field">
              <span>字幕距底部边距（{prefs.subtitleBottomMarginPx}px）</span>
              <input
                type="range"
                min="8"
                max="140"
                step="4"
                aria-label="调整字幕距底部边距"
                value={prefs.subtitleBottomMarginPx}
                oninput={(e) => patch({ subtitleBottomMarginPx: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
            <label class="mps-field">
              <span>字幕底衬不透明度（{Math.round(prefs.subtitleBgOpacity * 100)}%）</span>
              <input
                type="range"
                min="0"
                max="1"
                step="0.05"
                aria-label="调整字幕底衬不透明度"
                value={prefs.subtitleBgOpacity}
                oninput={(e) => patch({ subtitleBgOpacity: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
            <label class="mps-field">
              <span>主字幕文字颜色</span>
              <input
                type="color"
                aria-label="选择主字幕颜色"
                value={prefs.subtitlePrimaryColor}
                oninput={(e) => patch({ subtitlePrimaryColor: (e.target as HTMLInputElement).value })}
              />
            </label>
            <label class="mps-field">
              <span>双语译文颜色</span>
              <input
                type="color"
                aria-label="选择双语译文颜色"
                value={prefs.subtitleSecondaryColor}
                oninput={(e) => patch({ subtitleSecondaryColor: (e.target as HTMLInputElement).value })}
              />
            </label>
          </div>

          <div class="mps-checks">
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.pauseOnWordLookup}
                onchange={(e) => patch({ pauseOnWordLookup: (e.target as HTMLInputElement).checked })}
              />
              <span>点击字幕单词查词时自动暂停播放</span>
            </label>
            <label class="mps-check">
              <input
                type="checkbox"
                checked={prefs.autoSpeakOnWordLookup}
                onchange={(e) => patch({ autoSpeakOnWordLookup: (e.target as HTMLInputElement).checked })}
              />
              <span>查词时自动美音朗读该单词</span>
            </label>
          </div>
        {:else}
          <div class="mps-shortcut-bar">
            <input
              type="text"
              placeholder="搜索快捷键或功能名（如：逐帧、倍速、均衡器、A-B、字幕…）"
              aria-label="搜索播放器快捷键"
              bind:value={shortcutSearch}
            />
            <button
              type="button"
              class="mps-btn-ghost"
              aria-label="恢复全部快捷键为默认配置"
              onclick={() => patch({ keybindings: buildDefaultKeybindings() })}
            >
              恢复默认键位
            </button>
          </div>
          <p class="mps-hint">
            提示：额外内置数字键 <code>0–9</code>（秒跳 0%–90% 进度）、<code>Home/End</code>（开头/末尾）以及系统媒体键 / 蓝牙耳机线控支持。点击任意键帽后直接按新组合键即可自定义修改。
          </p>

          {#each Object.entries(categoryLabels) as [catKey, catTitle]}
            {@const items = filteredShortcuts.filter((s) => s.category === catKey)}
            {#if items.length > 0}
              <h4 class="mps-cat-title">{catTitle}</h4>
              <div class="mps-shortcut-list">
                {#each items as item}
                  <div class="mps-shortcut-row">
                    <span class="mps-shortcut-label">{item.label}</span>
                    <div class="mps-shortcut-keys">
                      {#if item.altCombo}
                        <kbd class="mps-kbd alt">{item.altCombo}</kbd>
                      {/if}
                      <button
                        type="button"
                        class="mps-kbd-btn"
                        class:recording={recordingAction === item.action}
                        aria-label={`自定义快捷键 ${item.label}`}
                        onclick={() => (recordingAction = recordingAction === item.action ? null : item.action)}
                      >
                        {recordingAction === item.action
                          ? '请按下新按键 (Esc取消)…'
                          : prefs.keybindings[item.action] ?? item.defaultCombo}
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          {/each}
        {/if}
      </div>

      <footer class="mps-foot">
        <button
          type="button"
          class="mps-btn-ghost"
          class:mps-btn-danger={resetAllArmed}
          aria-label={resetAllArmed ? '再次点击确认重置全部播放偏好' : '重置全部播放偏好为出厂默认'}
          onclick={handleResetAllClick}
        >
          {resetAllArmed ? '再次点击确认重置？' : '重置全部播放设置'}
        </button>
        <button type="button" class="mps-btn-primary" aria-label="完成并关闭" onclick={onClose}>
          完成
        </button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .mps-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(8px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .mps-modal {
    width: min(760px, 96vw);
    max-height: 86vh;
    background: var(--bg-card);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    animation: mps-modal-in 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes mps-modal-in {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.985);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .mps-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .mps-head h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
  }

  .mps-head p {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .mps-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    flex-shrink: 0;
  }

  .mps-close:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .mps-tabs {
    display: flex;
    gap: 6px;
    padding: 10px 20px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    flex-wrap: wrap;
  }

  .mps-tab {
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    padding: 6px 12px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .mps-tab:hover:not(.active) {
    background: var(--bg-card-hover);
    color: var(--text-primary);
  }

  .mps-tab.active {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: var(--brand-ring);
  }

  .mps-body {
    flex: 1;
    overflow-y: auto;
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    scrollbar-width: thin;
    scrollbar-color: var(--border-strong) transparent;
  }

  .mps-body::-webkit-scrollbar {
    width: 6px;
  }

  .mps-body::-webkit-scrollbar-track {
    background: transparent;
  }

  .mps-body::-webkit-scrollbar-thumb {
    border-radius: 999px;
    background: var(--border-strong);
  }

  .mps-body::-webkit-scrollbar-thumb:hover {
    background: var(--text-muted);
  }

  .mps-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .mps-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .mps-field select,
  .mps-field input[type='number'] {
    height: 34px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .mps-checks {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 4px;
  }

  .mps-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .mps-preset-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .mps-chip {
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    border-radius: 999px;
    padding: 5px 12px;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }

  .mps-chip:hover:not(.active) {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .mps-chip.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .mps-eq-stage {
    position: relative;
    display: grid;
    grid-template-columns: repeat(10, minmax(38px, 1fr));
    gap: 6px;
    padding: 16px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background:
      linear-gradient(
        to bottom,
        transparent calc(50% - 0.5px),
        var(--border-subtle) calc(50% - 0.5px),
        var(--border-subtle) calc(50% + 0.5px),
        transparent calc(50% + 0.5px)
      ),
      var(--bg-surface-subtle);
    overflow-x: auto;
  }

  .mps-eq-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .mps-eq-db,
  .mps-eq-hz {
    font-size: 10.5px;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .mps-eq-slider {
    writing-mode: vertical-lr;
    direction: rtl;
    height: 110px;
    width: 24px;
    cursor: pointer;
  }

  .mps-shortcut-bar {
    display: flex;
    gap: 8px;
  }

  .mps-shortcut-bar input {
    flex: 1;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .mps-hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .mps-cat-title {
    margin: 8px 0 2px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .mps-shortcut-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .mps-shortcut-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: var(--bg-surface-subtle);
  }

  .mps-shortcut-row:hover {
    border-color: var(--border-subtle);
    background: var(--bg-card-hover);
  }

  .mps-shortcut-label {
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .mps-shortcut-keys {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .mps-kbd,
  .mps-kbd-btn {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11.5px;
    padding: 3px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    color: var(--text-primary);
  }

  .mps-kbd.alt {
    opacity: 0.7;
  }

  .mps-kbd-btn {
    cursor: pointer;
  }

  .mps-kbd-btn:hover:not(.recording) {
    border-color: var(--brand-text);
    background: var(--bg-card-hover);
  }

  .mps-kbd-btn.recording {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .mps-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .mps-btn-ghost {
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }

  .mps-btn-ghost:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .mps-theme-section {
    margin-bottom: 14px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .mps-theme-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .mps-theme-head strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .mps-theme-head span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .mps-theme-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  .mps-theme-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.14s, box-shadow 0.14s, transform 0.12s;
  }

  .mps-theme-card:hover {
    border-color: var(--border-strong);
    transform: translateY(-1px);
  }

  .mps-theme-card.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-ring);
    background: var(--brand-soft);
  }

  .mps-theme-swatch {
    width: 24px;
    height: 24px;
    border-radius: 7px;
    flex-shrink: 0;
    border: 1px solid rgba(148, 163, 184, 0.3);
  }

  .mps-theme-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .mps-theme-meta strong {
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mps-theme-meta small {
    font-size: 10px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mps-custom-bg-row {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .mps-custom-bg-lead {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .mps-custom-bg-thumb,
  .mps-custom-bg-placeholder {
    width: 44px;
    height: 30px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .mps-custom-bg-thumb {
    object-fit: cover;
  }

  .mps-custom-bg-placeholder {
    display: grid;
    place-items: center;
    background: var(--bg-card);
    color: var(--text-muted);
  }

  .mps-custom-bg-ops {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .mps-custom-bg-presets {
    margin-top: 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .mps-custom-bg-sliders {
    margin-top: 10px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  @media (max-width: 720px) {
    .mps-theme-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  .mps-btn-primary {
    border: none;
    background: var(--brand-primary);
    color: var(--text-on-brand);
    padding: 7px 18px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .mps-btn-primary:hover {
    background: var(--brand-hover);
  }

  @media (max-width: 640px) {
    .mps-grid {
      grid-template-columns: 1fr;
    }

    .mps-head,
    .mps-tabs,
    .mps-body,
    .mps-foot {
      padding-left: 14px;
      padding-right: 14px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .mps-modal {
      animation: none;
    }
    .mps-theme-card {
      transition: none;
    }
  }
</style>
