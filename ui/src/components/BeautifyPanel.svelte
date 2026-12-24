<script lang="ts">
  import {
    DEFAULT_BEAUTIFY_PRESETS,
    type BeautifyAspectRatio,
    type BeautifyConfig,
    type BeautifyPreset,
  } from '../lib/types';

  interface Props {
    config: BeautifyConfig;
    onChange: (next: BeautifyConfig) => void;
    onClose: () => void;
  }

  let { config, onChange, onClose }: Props = $props();

  const ASPECT_RATIOS: Array<{ id: BeautifyAspectRatio; label: string }> = [
    { id: 'auto', label: '自适应' },
    { id: '16:9', label: '16:9' },
    { id: '4:3', label: '4:3' },
    { id: '3:4', label: '3:4 竖版' },
    { id: '1:1', label: '1:1' },
  ];

  const WATERMARK_POSITIONS: Array<{ id: string; label: string }> = [
    { id: 'bottom_right', label: '右下角' },
    { id: 'bottom_left', label: '左下角' },
    { id: 'top_right', label: '右上角' },
    { id: 'center_tile', label: '居中平铺' },
  ];

  function selectPreset(preset: BeautifyPreset): void {
    onChange({
      ...config,
      enabled: true,
      autoEdgeGradient: false,
      presetId: preset.id,
      gradientStart: preset.gradientStart,
      gradientEnd: preset.gradientEnd,
      angleDeg: preset.angleDeg,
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
    <span class="title">✨ 截图美化与水印</span>
    <button
      type="button"
      class="close-btn"
      aria-label="关闭截图美化面板"
      onclick={onClose}
    >
      ✕
    </button>
  </div>

  <div class="section">
    <div class="label">渐变背景预设</div>
    <div class="presets">
      {#each DEFAULT_BEAUTIFY_PRESETS as preset}
        <button
          type="button"
          class="preset-chip"
          class:active={config.presetId === preset.id}
          aria-label={`选择美化预设 ${preset.name}`}
          onclick={() => selectPreset(preset)}
        >
          <span
            class="grad-dot"
            style:background={`linear-gradient(${preset.angleDeg}deg, ${preset.gradientStart}, ${preset.gradientEnd})`}
          ></span>
          <span>{preset.name}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="section">
    <div class="label">画幅比例（社媒 / 汇报适配）</div>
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
    <label class="toggle-row">
      <input
        type="checkbox"
        checked={Boolean(config.autoEdgeGradient)}
        aria-label="自动吸取截图边缘主色调生成渐变衬底"
        onchange={(e) => updateField('autoEdgeGradient', e.currentTarget.checked)}
      />
      <span>自动吸取截图边缘主色衬底</span>
    </label>
  </div>

  <div class="section sliders">
    <label class="slider-row">
      <span>边距</span>
      <input
        type="range"
        min="16"
        max="96"
        step="4"
        value={config.paddingPx}
        aria-label="设置美化外边距像素"
        oninput={(e) => updateField('paddingPx', Number(e.currentTarget.value))}
      />
      <span class="mono val">{config.paddingPx}px</span>
    </label>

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

    <label class="toggle-row">
      <input
        type="checkbox"
        checked={config.showWindowChrome}
        aria-label="显示桌面窗口标题栏装饰"
        onchange={(e) => updateField('showWindowChrome', e.currentTarget.checked)}
      />
      <span>显示桌面窗口标题栏</span>
    </label>
  </div>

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
        {#each WATERMARK_POSITIONS as pos}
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
    width: 288px;
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 12px 14px;
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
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
    gap: 8px;
  }

  .label {
    font-size: 11px;
    color: #cbd5e1;
    font-weight: 600;
  }

  .presets {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 6px;
  }

  .preset-chip {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-radius: 7px;
    font-size: 11.5px;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid transparent;
  }

  .preset-chip:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .preset-chip.active {
    border-color: #38bdf8;
    background: rgba(56, 189, 248, 0.18);
  }

  .grad-dot {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    flex-shrink: 0;
  }

  .slider-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: #cbd5e1;
  }

  .slider-row input[type='range'] {
    flex: 1;
    accent-color: #38bdf8;
  }

  .val {
    width: 38px;
    text-align: right;
    font-size: 11px;
    color: #f8fafc;
  }

  .toggle-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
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
  }

  .pos-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }
</style>
