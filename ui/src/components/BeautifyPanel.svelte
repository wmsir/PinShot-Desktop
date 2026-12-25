<script lang="ts">
  import {
    DEFAULT_BEAUTIFY_PRESETS,
    type BeautifyAlignment,
    type BeautifyAspectRatio,
    type BeautifyConfig,
    type BeautifyFrameStyle,
    type BeautifyPreset,
  } from '../lib/types';

  interface Props {
    config: BeautifyConfig;
    onChange: (next: BeautifyConfig) => void;
    onClose: () => void;
  }

  let { config, onChange, onClose }: Props = $props();

  type BgMode = 'gradient' | 'solid' | 'transparent';

  const bgMode = $derived<BgMode>(
    config.transparentBg ? 'transparent' : config.presetId === 'solid' ? 'solid' : 'gradient'
  );

  const activeFrameStyle = $derived<BeautifyFrameStyle>(
    config.frameStyle ?? (config.showWindowChrome ? 'macos_dark' : 'none')
  );

  const activeAlignment = $derived<BeautifyAlignment>(config.alignment ?? 'center');
  const activeInsetPx = $derived(config.insetPx ?? 0);
  const activeInsetAuto = $derived(config.insetColorAuto ?? true);
  const activeSolidColor = $derived(config.solidBgColor || '#F1F5F9');

  const SOLID_BG_SWATCHES: readonly string[] = [
    '#F8FAFC',
    '#E2E8F0',
    '#0F172A',
    '#1E293B',
    '#0EA5E9',
    '#6366F1',
    '#10B981',
    '#F59E0B',
  ];

  const ASPECT_RATIOS: Array<{ id: BeautifyAspectRatio; label: string }> = [
    { id: 'auto', label: '自适应' },
    { id: '16:9', label: '16:9' },
    { id: '4:3', label: '4:3' },
    { id: '3:4', label: '3:4' },
    { id: '1:1', label: '1:1' },
  ];

  const ALIGNMENTS: Array<{ id: BeautifyAlignment; label: string }> = [
    { id: 'center', label: '居中' },
    { id: 'top', label: '贴顶' },
    { id: 'bottom', label: '贴底' },
  ];

  const FRAME_STYLES: Array<{ id: BeautifyFrameStyle; label: string }> = [
    { id: 'none', label: '无边框' },
    { id: 'macos_dark', label: '深色窗框' },
    { id: 'macos_light', label: '浅色窗框' },
    { id: 'minimal_border', label: '极简描边' },
    { id: 'glass_frame', label: '磨砂玻璃' },
  ];

  const WATERMARK_POSITIONS: Array<{ id: string; label: string }> = [
    { id: 'bottom_right', label: '右下角' },
    { id: 'bottom_left', label: '左下角' },
    { id: 'top_right', label: '右上角' },
    { id: 'center_tile', label: '居中平铺' },
  ];

  function setBgMode(mode: BgMode): void {
    if (mode === 'transparent') {
      onChange({
        ...config,
        enabled: true,
        transparentBg: true,
        autoEdgeGradient: false,
      });
    } else if (mode === 'solid') {
      onChange({
        ...config,
        enabled: true,
        transparentBg: false,
        autoEdgeGradient: false,
        presetId: 'solid',
        solidBgColor: config.solidBgColor || '#F1F5F9',
      });
    } else {
      const fallback = DEFAULT_BEAUTIFY_PRESETS[0];
      const nextPresetId = config.presetId === 'solid' ? fallback.id : config.presetId || fallback.id;
      onChange({
        ...config,
        enabled: true,
        transparentBg: false,
        presetId: nextPresetId,
      });
    }
  }

  function selectPreset(preset: BeautifyPreset): void {
    onChange({
      ...config,
      enabled: true,
      transparentBg: false,
      autoEdgeGradient: false,
      presetId: preset.id,
      gradientStart: preset.gradientStart,
      gradientEnd: preset.gradientEnd,
      angleDeg: preset.angleDeg,
    });
  }

  function selectSolidColor(hex: string): void {
    onChange({
      ...config,
      enabled: true,
      transparentBg: false,
      autoEdgeGradient: false,
      presetId: 'solid',
      solidBgColor: hex,
    });
  }

  function selectFrameStyle(style: BeautifyFrameStyle): void {
    onChange({
      ...config,
      enabled: true,
      frameStyle: style,
      showWindowChrome: style === 'macos_dark' || style === 'macos_light',
    });
  }

  function applyTimestampProofWatermark(): void {
    const now = new Date();
    const pad = (n: number): string => String(n).padStart(2, '0');
    const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
    onChange({
      ...config,
      enabled: true,
      watermark: {
        ...config.watermark,
        enabled: true,
        text: `瞬贴 PinShot · ${stamp} 存证`,
        position: 'bottom_right',
        opacity: Math.max(0.32, config.watermark.opacity),
      },
    });
  }

  function updateField<K extends keyof BeautifyConfig>(key: K, value: BeautifyConfig[K]): void {
    onChange({ ...config, enabled: true, [key]: value });
  }

  function updateWatermark<K extends keyof BeautifyConfig['watermark']>(
    key: K,
    value: BeautifyConfig['watermark'][K]
  ): void {
    onChange({
      ...config,
      enabled: true,
      watermark: { ...config.watermark, [key]: value },
    });
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside
  class="panel hud-glass"
  aria-label="截图美化与水印设置面板"
  onmousedown={(e) => e.stopPropagation()}
  oncontextmenu={(e) => e.stopPropagation()}
>
  <div class="header">
    <span class="title">✨ 专业级截图美化</span>
    <button
      type="button"
      class="close-btn"
      aria-label="关闭截图美化面板"
      onclick={onClose}
    >
      ✕
    </button>
  </div>

  <!-- Background Mode Switch -->
  <div class="section">
    <div class="label">衬底背景模式</div>
    <div class="mode-tabs" role="group" aria-label="选择衬底背景模式">
      <button
        type="button"
        class="pos-btn"
        class:active={bgMode === 'gradient'}
        aria-label="渐变背景模式"
        onclick={() => setBgMode('gradient')}
      >
        渐变画布
      </button>
      <button
        type="button"
        class="pos-btn"
        class:active={bgMode === 'solid'}
        aria-label="纯色背景模式"
        onclick={() => setBgMode('solid')}
      >
        纯色背景
      </button>
      <button
        type="button"
        class="pos-btn"
        class:active={bgMode === 'transparent'}
        aria-label="透明背景仅保留柔和阴影"
        onclick={() => setBgMode('transparent')}
      >
        透明阴影 PNG
      </button>
    </div>

    {#if bgMode === 'gradient'}
      <div class="presets">
        {#each DEFAULT_BEAUTIFY_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="preset-chip"
            class:active={!config.autoEdgeGradient && config.presetId === preset.id}
            aria-label={`选择美化预设 ${preset.name}`}
            onclick={() => selectPreset(preset)}
          >
            <span
              class="grad-dot"
              style:background={`linear-gradient(${preset.angleDeg}deg, ${preset.gradientStart}, ${preset.gradientEnd})`}
            ></span>
            <span class="preset-name">{preset.name}</span>
          </button>
        {/each}
      </div>
      <label class="toggle-row">
        <input
          type="checkbox"
          checked={Boolean(config.autoEdgeGradient)}
          aria-label="自动吸取截图边缘主色调生成渐变衬底"
          onchange={(e) => updateField('autoEdgeGradient', e.currentTarget.checked)}
        />
        <span>自动吸取截图边缘主色衬底</span>
      </label>
    {:else if bgMode === 'solid'}
      <div class="solid-row">
        {#each SOLID_BG_SWATCHES as hex (hex)}
          <button
            type="button"
            class="solid-dot"
            class:active={activeSolidColor.toUpperCase() === hex.toUpperCase()}
            style:background={hex}
            aria-label={`选择纯色衬底 ${hex}`}
            onclick={() => selectSolidColor(hex)}
          ></button>
        {/each}
        <label class="color-picker-wrap" title="自定义纯色">
          <input
            type="color"
            value={activeSolidColor}
            aria-label="自定义纯色衬底颜色"
            oninput={(e) => selectSolidColor(e.currentTarget.value)}
          />
        </label>
      </div>
    {:else}
      <p class="hint-note">导出透明通道 PNG，仅保留圆角与柔和悬浮阴影，适合直接贴入 PPT 与设计文档。</p>
    {/if}
  </div>

  <!-- Window Frame Style -->
  <div class="section">
    <div class="label">装饰边框风格</div>
    <div class="frame-grid">
      {#each FRAME_STYLES as fs (fs.id)}
        <button
          type="button"
          class="pos-btn"
          class:active={activeFrameStyle === fs.id}
          aria-label={`设置边框风格为 ${fs.label}`}
          onclick={() => selectFrameStyle(fs.id)}
        >
          {fs.label}
        </button>
      {/each}
    </div>
  </div>

  <!-- Aspect Ratio & Alignment -->
  <div class="section">
    <div class="label">画幅比例与画布对齐</div>
    <div class="ratio-row">
      {#each ASPECT_RATIOS as ratio (ratio.id)}
        <button
          type="button"
          class="pos-btn"
          class:active={(config.aspectRatio ?? 'auto') === ratio.id}
          aria-label={`设置美化画幅比例 ${ratio.label}`}
          onclick={() => updateField('aspectRatio', ratio.id)}
        >
          {ratio.label}
        </button>
      {/each}
    </div>
    <div class="align-row">
      {#each ALIGNMENTS as al (al.id)}
        <button
          type="button"
          class="pos-btn"
          class:active={activeAlignment === al.id}
          aria-label={`设置截图画布对齐方式为 ${al.label}`}
          onclick={() => updateField('alignment', al.id)}
        >
          {al.label}
        </button>
      {/each}
    </div>
  </div>

  <!-- Padding, Auto-Balance Inset, Radius & Shadow -->
  <div class="section sliders">
    <label class="slider-row">
      <span>外边距</span>
      <input
        type="range"
        min="0"
        max="96"
        step="4"
        value={config.paddingPx}
        aria-label="设置美化外边距像素"
        oninput={(e) => updateField('paddingPx', Number(e.currentTarget.value))}
      />
      <span class="mono val">{config.paddingPx}px</span>
    </label>

    <label class="slider-row" title="在截图内部自动扩展同色留白，视觉比例更平衡">
      <span>智能内距</span>
      <input
        type="range"
        min="0"
        max="64"
        step="4"
        value={activeInsetPx}
        aria-label="设置智能平衡内边距像素"
        oninput={(e) => updateField('insetPx', Number(e.currentTarget.value))}
      />
      <span class="mono val">{activeInsetPx}px</span>
    </label>

    {#if activeInsetPx > 0}
      <div class="inset-opt-row">
        <label class="toggle-row">
          <input
            type="checkbox"
            checked={activeInsetAuto}
            aria-label="自动吸取截图边缘色填充智能内边距"
            onchange={(e) => updateField('insetColorAuto', e.currentTarget.checked)}
          />
          <span>自动吸色填充内距</span>
        </label>
        {#if !activeInsetAuto}
          <input
            type="color"
            class="mini-color"
            value={config.insetColor || '#FFFFFF'}
            aria-label="自定义智能内边距填充颜色"
            oninput={(e) => updateField('insetColor', e.currentTarget.value)}
          />
        {/if}
      </div>
    {/if}

    <label class="slider-row">
      <span>圆角</span>
      <input
        type="range"
        min="0"
        max="28"
        step="2"
        value={config.cornerRadiusPx}
        aria-label="设置截图圆角半径"
        oninput={(e) => updateField('cornerRadiusPx', Number(e.currentTarget.value))}
      />
      <span class="mono val">{config.cornerRadiusPx}px</span>
    </label>

    <label class="slider-row">
      <span>阴影</span>
      <input
        type="range"
        min="0"
        max="48"
        step="4"
        value={config.shadowBlurPx}
        aria-label="设置截图阴影羽化"
        oninput={(e) => updateField('shadowBlurPx', Number(e.currentTarget.value))}
      />
      <span class="mono val">{config.shadowBlurPx}px</span>
    </label>
  </div>

  <!-- Watermark -->
  <div class="section wm">
    <div class="wm-head-row">
      <label class="toggle-row">
        <input
          type="checkbox"
          checked={config.watermark.enabled}
          aria-label="启用自定义文字水印"
          onchange={(e) => updateWatermark('enabled', e.currentTarget.checked)}
        />
        <span>启用自定义文字水印</span>
      </label>
      <button
        type="button"
        class="stamp-btn"
        title="自动填充当前精确时间生成防伪存证水印"
        aria-label="一键填入当前时间戳存证水印"
        onclick={applyTimestampProofWatermark}
      >
        🕒 时间戳存证
      </button>
    </div>

    {#if config.watermark.enabled}
      <input
        type="text"
        class="wm-input"
        value={config.watermark.text}
        maxlength="48"
        placeholder="输入水印文字，例如：瞬贴 PinShot · 内部参考"
        aria-label="自定义水印文字内容"
        oninput={(e) => updateWatermark('text', e.currentTarget.value)}
      />

      <div class="pos-row">
        {#each WATERMARK_POSITIONS as pos (pos.id)}
          <button
            type="button"
            class="pos-btn"
            class:active={config.watermark.position === pos.id}
            aria-label={`水印位置：${pos.label}`}
            onclick={() => updateWatermark('position', pos.id)}
          >
            {pos.label}
          </button>
        {/each}
      </div>

      <label class="slider-row">
        <span>透明</span>
        <input
          type="range"
          min="10"
          max="80"
          step="2"
          value={Math.round(config.watermark.opacity * 100)}
          aria-label="设置水印不透明度"
          oninput={(e) => updateWatermark('opacity', Number(e.currentTarget.value) / 100)}
        />
        <span class="mono val">{Math.round(config.watermark.opacity * 100)}%</span>
      </label>
    {/if}
  </div>
</aside>

<style>
  .panel {
    position: fixed;
    top: 16px;
    right: 16px;
    z-index: 55;
    width: 304px;
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 12px 14px;
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    gap: 11px;
    color: #f8fafc;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .title {
    font-size: 13px;
    font-weight: 700;
  }

  .close-btn {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    color: #cbd5e1;
  }

  .close-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .section.sliders {
    gap: 7px;
  }

  .label {
    font-size: 11px;
    color: #cbd5e1;
    font-weight: 600;
  }

  .mode-tabs,
  .align-row {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }

  .frame-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }

  .presets {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 5px;
  }

  .preset-chip {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 6px;
    border-radius: 6px;
    font-size: 10.5px;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid transparent;
    min-width: 0;
  }

  .preset-chip:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .preset-chip.active {
    border-color: #38bdf8;
    background: rgba(56, 189, 248, 0.2);
  }

  .preset-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .grad-dot {
    width: 13px;
    height: 13px;
    border-radius: 4px;
    flex-shrink: 0;
  }

  .solid-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .solid-dot {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    border: 1.5px solid rgba(255, 255, 255, 0.42);
    padding: 0;
  }

  .solid-dot.active {
    border: 2px solid #38bdf8;
    box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.35);
    transform: scale(1.1);
  }

  .color-picker-wrap input[type='color'],
  .mini-color {
    width: 24px;
    height: 22px;
    padding: 0;
    border: 1px solid rgba(255, 255, 255, 0.3);
    border-radius: 5px;
    background: transparent;
    cursor: pointer;
  }

  .hint-note {
    margin: 0;
    font-size: 11px;
    line-height: 1.45;
    color: #cbd5e1;
  }

  .inset-opt-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-left: 2px;
  }

  .slider-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: #cbd5e1;
  }

  .slider-row > span:first-child {
    min-width: 48px;
  }

  .slider-row input[type='range'] {
    flex: 1;
    accent-color: #38bdf8;
  }

  .val {
    width: 36px;
    text-align: right;
    font-size: 11px;
    color: #f8fafc;
  }

  .toggle-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    color: #f1f5f9;
    cursor: pointer;
  }

  .wm {
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.12);
  }

  .wm-input {
    width: 100%;
    height: 30px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.22);
    background: rgba(0, 0, 0, 0.28);
    color: #ffffff;
    font-size: 12px;
  }

  .pos-row {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
  }

  .ratio-row {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 4px;
  }

  .wm-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .stamp-btn {
    height: 22px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    color: #7dd3fc;
    background: rgba(56, 189, 248, 0.16);
    border: 1px solid rgba(56, 189, 248, 0.35);
    white-space: nowrap;
  }

  .stamp-btn:hover {
    background: rgba(56, 189, 248, 0.28);
  }

  .pos-btn {
    height: 24px;
    border-radius: 5px;
    font-size: 10.5px;
    color: #cbd5e1;
    background: rgba(255, 255, 255, 0.08);
    padding: 0 4px;
    white-space: nowrap;
  }

  .pos-btn:hover {
    background: rgba(255, 255, 255, 0.16);
  }

  .pos-btn.active {
    background: #1d5ce0;
    color: #ffffff;
    font-weight: 600;
  }
</style>
