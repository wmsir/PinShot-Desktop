<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
  import Icon from './Icon.svelte';
  import {
    isTauriRuntime,
    packBinaryCommandPayload,
    subscribeEvent,
  } from '../lib/api';

  export type VisionPackId = 'super_res' | 'portrait_matte' | 'smart_inpaint';

  export interface VisionPackStatus {
    id: VisionPackId;
    displayName: string;
    description: string;
    sizeLabel: string;
    fileName: string;
    downloadUrl: string;
    installed: boolean;
    runtimeReady: boolean;
    diskBytes: number;
    filePath: string;
    sha256: string;
    installedAt: number;
  }

  export interface VisionPackDownloadProgress {
    packId: VisionPackId;
    stage: string;
    downloadedBytes: number;
    totalBytes: number;
    percent: number;
    message: string;
  }

  export interface PhotoAiProcessResult {
    frameId: string;
    pngDataUrl: string;
    width: number;
    height: number;
    usedAiPack: boolean;
    elapsedMs: number;
    modeLabel: string;
  }

  export interface PhotoAiAppliedPayload {
    frameId: string;
    pngDataUrl: string;
    width: number;
    height: number;
    usedAiPack: boolean;
    actionLabel: string;
    elapsedMs: number;
  }

  interface Props {
    getCurrentRgba: () => Promise<{ rgba: Uint8Array; width: number; height: number } | null>;
    currentWidth?: number;
    currentHeight?: number;
    onApplyResult: (result: PhotoAiAppliedPayload) => void;
    onActivateInpaintTool?: () => void;
    onNotify: (message: string) => void;
    onClose?: () => void;
  }

  let {
    getCurrentRgba,
    currentWidth = 0,
    currentHeight = 0,
    onApplyResult,
    onActivateInpaintTool,
    onNotify,
    onClose,
  }: Props = $props();

  const FALLBACK_PACKS: VisionPackStatus[] = [
    {
      id: 'super_res',
      displayName: '画质超清放大包',
      description: '画质超清放大（2× / 4×）与模糊细节修复，放大后纹理更清晰自然',
      sizeLabel: '5.2 MB',
      fileName: '',
      downloadUrl: '',
      installed: false,
      runtimeReady: false,
      diskBytes: 0,
      filePath: '',
      sha256: '',
      installedAt: 0,
    },
    {
      id: 'portrait_matte',
      displayName: '发丝级智能抠图包',
      description: '发丝级人像/商品抠图，精细保留发丝、透明玻璃与复杂边缘',
      sizeLabel: '4.4 MB',
      fileName: '',
      downloadUrl: '',
      installed: false,
      runtimeReady: false,
      diskBytes: 0,
      filePath: '',
      sha256: '',
      installedAt: 0,
    },
    {
      id: 'smart_inpaint',
      displayName: '复杂背景无痕消除包',
      description: '复杂背景无痕消除，自然补全水印、路人与杂物遮挡区域',
      sizeLabel: '28.2 MB',
      fileName: '',
      downloadUrl: '',
      installed: false,
      runtimeReady: false,
      diskBytes: 0,
      filePath: '',
      sha256: '',
      installedAt: 0,
    },
  ];

  let packs = $state<VisionPackStatus[]>(FALLBACK_PACKS);
  let loadingPacks = $state(false);
  let busyAction = $state('');
  let sharpenPct = $state(35);
  let featherPx = $state(2.0);
  let oldRemoveScratches = $state(true);
  let oldColorize = $state(true);
  let oldWarmth = $state(25);
  let errorNotice = $state('');
  let downloadProgress = $state<Record<string, VisionPackDownloadProgress>>({});
  let lastSummary = $state<{
    actionLabel: string;
    beforeW: number;
    beforeH: number;
    afterW: number;
    afterH: number;
    modeLabel: string;
    elapsedMs: number;
  } | null>(null);

  const readyCount = $derived(packs.filter((p) => p.installed && p.runtimeReady).length);

  function friendlySize(pack: VisionPackStatus): string {
    if (pack.installed && pack.diskBytes > 0) {
      const mb = pack.diskBytes / (1024 * 1024);
      return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.max(1, Math.round(pack.diskBytes / 1024))} KB`;
    }
    const label = (pack.sizeLabel ?? '').trim();
    if (label) return label;
    if (pack.id === 'portrait_matte') return '4.4 MB';
    if (pack.id === 'super_res') return '5.2 MB';
    if (pack.id === 'smart_inpaint') return '28.2 MB';
    return '离线包';
  }

  function progressStageLabel(stage: string): string {
    switch (stage) {
      case 'manifest':
        return '准备清单';
      case 'runtime':
        return '配置组件';
      case 'downloading':
        return '下载中';
      case 'installing':
        return '校验启用';
      case 'done':
        return '已就绪';
      default:
        return '处理中';
    }
  }

  async function refreshPacks(): Promise<void> {
    if (!isTauriRuntime()) {
      packs = FALLBACK_PACKS;
      return;
    }
    loadingPacks = true;
    try {
      const list = await invoke<VisionPackStatus[]>('get_vision_ai_packs');
      if (Array.isArray(list) && list.length > 0) {
        packs = list;
      }
    } catch {
      // Keep fallback metadata so the panel remains fully usable
    } finally {
      loadingPacks = false;
    }
  }

  $effect(() => {
    void refreshPacks();
    let disposed = false;
    let unlistenProgress: (() => void) | null = null;
    let unlistenUpdated: (() => void) | null = null;

    void (async () => {
      const u1 = await subscribeEvent<VisionPackDownloadProgress>(
        'vision-pack-progress',
        (payload) => {
          if (disposed) return;
          downloadProgress = {
            ...downloadProgress,
            [payload.packId]: payload,
          };
          if (payload.stage === 'done' || payload.stage === 'error') {
            setTimeout(() => {
              if (disposed) return;
              const next = { ...downloadProgress };
              delete next[payload.packId];
              downloadProgress = next;
            }, 2200);
          }
        }
      );
      const u2 = await subscribeEvent<VisionPackStatus[]>(
        'vision-packs-updated',
        (list) => {
          if (!disposed && Array.isArray(list) && list.length > 0) {
            packs = list;
          }
        }
      );
      if (disposed) {
        u1();
        u2();
      } else {
        unlistenProgress = u1;
        unlistenUpdated = u2;
      }
    })();

    return () => {
      disposed = true;
      unlistenProgress?.();
      unlistenUpdated?.();
    };
  });

  async function runSuperResolution(scale: 1 | 2 | 4, actionLabel: string): Promise<void> {
    if (busyAction) return;
    errorNotice = '';
    if (!isTauriRuntime()) {
      onNotify('请在桌面客户端中使用离线画质超清放大功能');
      return;
    }
    busyAction = actionLabel;
    try {
      const src = await getCurrentRgba();
      if (!src || src.width <= 0 || src.height <= 0) {
        errorNotice = '请先打开一张图片后再执行画质增强';
        return;
      }
      const sharpenAmount = scale === 1 ? Math.max(0.55, sharpenPct / 100) : sharpenPct / 100;
      const body = packBinaryCommandPayload(
        {
          pixelFormat: 'rgba',
          width: src.width,
          height: src.height,
          scale,
          sharpenAmount,
        },
        src.rgba
      );
      const res = await invoke<PhotoAiProcessResult>('photo_ai_super_res', body);
      lastSummary = {
        actionLabel,
        beforeW: src.width,
        beforeH: src.height,
        afterW: res.width,
        afterH: res.height,
        modeLabel: res.modeLabel,
        elapsedMs: res.elapsedMs,
      };
      onApplyResult({
        frameId: res.frameId,
        pngDataUrl: res.pngDataUrl,
        width: res.width,
        height: res.height,
        usedAiPack: res.usedAiPack,
        actionLabel,
        elapsedMs: res.elapsedMs,
      });
      onNotify(`${actionLabel}完成（${res.width} × ${res.height}，${res.modeLabel}）`);
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    } finally {
      busyAction = '';
    }
  }

  async function runSmartCutout(): Promise<void> {
    if (busyAction) return;
    errorNotice = '';
    if (!isTauriRuntime()) {
      onNotify('请在桌面客户端中使用离线发丝级抠图功能');
      return;
    }
    busyAction = '发丝级智能抠图';
    try {
      const src = await getCurrentRgba();
      if (!src || src.width <= 0 || src.height <= 0) {
        errorNotice = '请先打开一张图片后再执行抠图';
        return;
      }
      const body = packBinaryCommandPayload(
        {
          pixelFormat: 'rgba',
          width: src.width,
          height: src.height,
          featherPx,
        },
        src.rgba
      );
      const res = await invoke<PhotoAiProcessResult>('photo_ai_smart_cutout', body);
      lastSummary = {
        actionLabel: '发丝级智能抠图',
        beforeW: src.width,
        beforeH: src.height,
        afterW: res.width,
        afterH: res.height,
        modeLabel: res.modeLabel,
        elapsedMs: res.elapsedMs,
      };
      onApplyResult({
        frameId: res.frameId,
        pngDataUrl: res.pngDataUrl,
        width: res.width,
        height: res.height,
        usedAiPack: res.usedAiPack,
        actionLabel: '发丝级智能抠图',
        elapsedMs: res.elapsedMs,
      });
      onNotify(`发丝级智能抠图已完成（${res.modeLabel}）`);
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    } finally {
      busyAction = '';
    }
  }

  async function runOldPhotoRestore(onlyScratches = false): Promise<void> {
    if (busyAction) return;
    errorNotice = '';
    if (!isTauriRuntime()) {
      onNotify('请在桌面客户端中使用离线老照片修复与智能上色功能');
      return;
    }
    const removeScratches = onlyScratches ? true : oldRemoveScratches;
    const colorize = onlyScratches ? false : oldColorize;
    if (!removeScratches && !colorize) {
      errorNotice = '请至少勾选「修复折痕与划痕」或「黑白老照片自然上色」中的一项';
      return;
    }
    const actionLabel = onlyScratches
      ? '老照片折痕划痕修复'
      : colorize && removeScratches
        ? '老照片修复与智能上色'
        : '黑白老照片智能上色';
    busyAction = actionLabel;
    try {
      const src = await getCurrentRgba();
      if (!src || src.width <= 0 || src.height <= 0) {
        errorNotice = '请先打开一张老照片后再执行修复上色';
        return;
      }
      const body = packBinaryCommandPayload(
        {
          pixelFormat: 'rgba',
          width: src.width,
          height: src.height,
          removeScratches,
          colorize,
          warmth: oldWarmth / 100,
        },
        src.rgba
      );
      const res = await invoke<PhotoAiProcessResult>('photo_ai_restore_old_photo', body);
      lastSummary = {
        actionLabel,
        beforeW: src.width,
        beforeH: src.height,
        afterW: res.width,
        afterH: res.height,
        modeLabel: res.modeLabel,
        elapsedMs: res.elapsedMs,
      };
      onApplyResult({
        frameId: res.frameId,
        pngDataUrl: res.pngDataUrl,
        width: res.width,
        height: res.height,
        usedAiPack: res.usedAiPack,
        actionLabel,
        elapsedMs: res.elapsedMs,
      });
      onNotify(`${actionLabel}已完成（${res.modeLabel}）`);
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    } finally {
      busyAction = '';
    }
  }

  async function handleDownloadPack(pack: VisionPackStatus): Promise<void> {
    errorNotice = '';
    if (!isTauriRuntime()) {
      onNotify('仅在桌面端支持下载离线增强包');
      return;
    }
    try {
      const updated = await invoke<VisionPackStatus>('download_vision_ai_pack', {
        packId: pack.id,
      });
      await refreshPacks();
      onNotify(
        updated.installed && updated.runtimeReady
          ? `「${updated.displayName}」已就绪，可立即离线加速处理`
          : `「${updated.displayName}」已安装完成`
      );
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleImportPack(pack: VisionPackStatus): Promise<void> {
    errorNotice = '';
    if (!isTauriRuntime()) {
      onNotify('仅在桌面端支持导入本地增强包');
      return;
    }
    try {
      const picked = await openFileDialog({
        title: `选择本地「${pack.displayName}」文件`,
        multiple: false,
        directory: false,
      });
      const localPath = typeof picked === 'string' ? picked : '';
      if (!localPath) return;
      const updated = await invoke<VisionPackStatus>('import_vision_ai_pack_file', {
        packId: pack.id,
        localPath,
      });
      packs = packs.map((p) => (p.id === updated.id ? updated : p));
      onNotify(`已导入「${updated.displayName}」`);
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleUninstallPack(pack: VisionPackStatus): Promise<void> {
    errorNotice = '';
    if (!isTauriRuntime()) return;
    try {
      const updated = await invoke<VisionPackStatus>('uninstall_vision_ai_pack', {
        packId: pack.id,
      });
      packs = packs.map((p) => (p.id === updated.id ? updated : p));
      onNotify(`已释放「${updated.displayName}」占用空间`);
    } catch (err) {
      errorNotice = err instanceof Error ? err.message : String(err);
    }
  }
</script>

<section class="ai-panel" aria-label="本地智能画质增强面板">
  <header class="ai-head">
    <div class="ai-head-title">
      <Icon name="sparkles" size={15} />
      <h3>智能画质增强</h3>
      <span class="ai-offline-pill">
        <Icon name="shield-check" size={11} />
        本机离线
      </span>
    </div>
    {#if onClose}
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭智能画质增强面板"
        onclick={onClose}
      >
        <Icon name="x" size={14} />
      </button>
    {/if}
  </header>

  <div class="ai-body">
    {#if errorNotice}
      <div class="ai-alert" role="status">
        <Icon name="alert-triangle" size={14} />
        <span>{errorNotice}</span>
      </div>
    {/if}

    <!-- Section 1: Super-Resolution & Detail Recovery -->
    <div class="ai-card">
      <div class="ai-sec-head">
        <span class="ai-sec-title">
          <Icon name="maximize" size={13} />
          画质超清放大
        </span>
        {#if currentWidth > 0 && currentHeight > 0}
          <span class="ai-dim-pill mono">{currentWidth} × {currentHeight}</span>
        {/if}
      </div>
      <p class="ai-sec-desc">
        画质超清放大（2× / 4×）与模糊修复，自动保护边缘细节并抑制噪点与白边。
      </p>

      <div class="ai-btn-grid">
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={Boolean(busyAction)}
          aria-label="将当前图片进行 2 倍清晰放大"
          onclick={() => runSuperResolution(2, '2× 清晰放大')}
        >
          {#if busyAction === '2× 清晰放大'}
            <Icon name="loader" size={13} />
          {:else}
            <Icon name="zap" size={13} />
          {/if}
          2× 清晰放大
        </button>

        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={Boolean(busyAction)}
          aria-label="将当前图片进行 4 倍超清放大"
          onclick={() => runSuperResolution(4, '4× 超清放大')}
        >
          {#if busyAction === '4× 超清放大'}
            <Icon name="loader" size={13} />
          {:else}
            <Icon name="sparkles" size={13} />
          {/if}
          4× 超清放大
        </button>

        <button
          type="button"
          class="btn btn-sm btn-soft ai-span-2"
          disabled={Boolean(busyAction)}
          aria-label="保持原图尺寸进行模糊修复与细节增强"
          onclick={() => runSuperResolution(1, '模糊修复增强')}
        >
          {#if busyAction === '模糊修复增强'}
            <Icon name="loader" size={13} />
          {:else}
            <Icon name="sliders" size={13} />
          {/if}
          模糊修复增强
        </button>
      </div>

      <label class="ai-slider-row">
        <span class="ai-slider-meta">
          <span>细节清晰度</span>
          <span class="mono">{sharpenPct}%</span>
        </span>
        <input
          type="range"
          min="10"
          max="100"
          step="5"
          bind:value={sharpenPct}
          aria-label="调节放大后的细节清晰度"
        />
      </label>

      {#if lastSummary}
        <div class="ai-result-badge">
          <div class="ai-result-top">
            <span class="ai-ok-tag">
              <Icon name="check" size={11} />
              {lastSummary.actionLabel}
            </span>
            <span class="ai-mode-tag">{lastSummary.modeLabel}</span>
          </div>
          <div class="ai-result-meta mono">
            {lastSummary.beforeW}×{lastSummary.beforeH} → {lastSummary.afterW}×{lastSummary.afterH}
            · {lastSummary.elapsedMs} ms
          </div>
        </div>
      {/if}
    </div>

    <!-- Section 2: Hair-Level Smart Cutout & Complex Background Removal -->
    <div class="ai-card">
      <div class="ai-sec-head">
        <span class="ai-sec-title">
          <Icon name="user" size={13} />
          发丝级智能抠图
        </span>
        <span class="ai-hint-tag">透明背景</span>
      </div>
      <p class="ai-sec-desc">
        发丝级人像/商品抠图，自动柔化边缘过渡并去除背景杂色溢边。
      </p>

      <label class="ai-slider-row">
        <span class="ai-slider-meta">
          <span>边缘羽化</span>
          <span class="mono">{featherPx.toFixed(1)} px</span>
        </span>
        <input
          type="range"
          min="0"
          max="10"
          step="0.5"
          bind:value={featherPx}
          aria-label="调节抠图边缘羽化像素值"
        />
      </label>

      <button
        type="button"
        class="btn btn-sm btn-primary ai-full-btn"
        disabled={Boolean(busyAction)}
        aria-label="执行一键发丝级智能抠图"
        onclick={runSmartCutout}
      >
        {#if busyAction === '发丝级智能抠图'}
          <Icon name="loader" size={13} />
          正在精细分离主体…
        {:else}
          <Icon name="scissors" size={13} />
          一键发丝级抠图
        {/if}
      </button>

      {#if onActivateInpaintTool}
        <button
          type="button"
          class="btn btn-sm btn-secondary ai-full-btn"
          disabled={Boolean(busyAction)}
          aria-label="切换到消除笔进行复杂背景无痕消除"
          onclick={onActivateInpaintTool}
        >
          <Icon name="sparkles" size={13} />
          复杂背景无痕消除笔
        </button>
      {/if}
    </div>

    <!-- Section 2.5: Old-Photo Crease/Scratch Restoration & Perceptual Colorization -->
    <div class="ai-card">
      <div class="ai-sec-head">
        <span class="ai-sec-title">
          <Icon name="camera" size={13} />
          老照片修复与智能上色
        </span>
        <span class="ai-hint-tag">划痕还原</span>
      </div>
      <p class="ai-sec-desc">
        自动识别并抚平纸质老照片的白折痕、细微划痕与霉点，为黑白或泛黄褪色照片还原自然肤色与景物色彩。
      </p>

      <label class="ai-check-line">
        <input
          type="checkbox"
          bind:checked={oldRemoveScratches}
          aria-label="启用老照片折痕与划痕自动修补"
        />
        <span>自动修补白折痕、黑划痕与尘点</span>
      </label>

      <label class="ai-check-line">
        <input
          type="checkbox"
          bind:checked={oldColorize}
          aria-label="启用黑白老照片自然上色"
        />
        <span>黑白 / 褪色老照片自然还原上色</span>
      </label>

      {#if oldColorize}
        <label class="ai-slider-row">
          <span class="ai-slider-meta">
            <span>怀旧冷暖色调</span>
            <span class="mono">{oldWarmth > 0 ? `+${oldWarmth}` : oldWarmth}</span>
          </span>
          <input
            type="range"
            min="-60"
            max="80"
            step="5"
            bind:value={oldWarmth}
            aria-label="调节老照片上色后的冷暖氛围"
          />
        </label>
      {/if}

      <div class="ai-btn-grid">
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={Boolean(busyAction)}
          aria-label="一键修复老照片划痕并自然上色"
          onclick={() => void runOldPhotoRestore(false)}
        >
          {#if busyAction === '老照片修复与智能上色' || busyAction === '黑白老照片智能上色'}
            <Icon name="loader" size={13} />
          {:else}
            <Icon name="sparkles" size={13} />
          {/if}
          一键修复上色
        </button>

        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={Boolean(busyAction)}
          aria-label="仅修复老照片折痕与划痕不改变原有色彩"
          onclick={() => void runOldPhotoRestore(true)}
        >
          {#if busyAction === '老照片折痕划痕修复'}
            <Icon name="loader" size={13} />
          {:else}
            <Icon name="refresh" size={13} />
          {/if}
          仅去折痕划痕
        </button>
      </div>
    </div>

    <!-- Section 3: On-Demand Local Enhancement Packs Manager -->
    <div class="ai-card">
      <div class="ai-sec-head">
        <span class="ai-sec-title">
          <Icon name="download" size={13} />
          增强包管理
        </span>
        <div class="ai-sec-right">
          <span class="ai-count-tag mono">{readyCount}/{packs.length} 已就绪</span>
          <button
            type="button"
            class="btn-icon ai-mini-icon"
            disabled={loadingPacks}
            aria-label="刷新本地增强包状态"
            onclick={refreshPacks}
          >
            <Icon name={loadingPacks ? 'loader' : 'refresh'} size={12} />
          </button>
        </div>
      </div>
      <p class="ai-sec-desc">
        默认内置极速引擎开箱即用；点击「一键下载」自动配置离线加速包，无需任何手动设置。
      </p>

      <div class="ai-pack-list">
        {#each packs as pack (pack.id)}
          {@const prog = downloadProgress[pack.id]}
          {@const isDownloading = Boolean(prog && prog.stage !== 'error' && prog.stage !== 'done')}
          <div class="ai-pack-item" class:ai-pack-ready={pack.installed && pack.runtimeReady}>
            <div class="ai-pack-top">
              <strong class="ai-pack-name">{pack.displayName}</strong>
              <span class="ai-pack-size mono">{friendlySize(pack)}</span>
            </div>
            <p class="ai-pack-desc">{pack.description}</p>

            {#if prog && prog.stage !== 'error'}
              <div class="ai-prog-wrap" role="status" aria-live="polite">
                <div class="ai-prog-head">
                  <span class="ai-prog-stage">{progressStageLabel(prog.stage)}</span>
                  <span class="ai-prog-pct mono">{prog.percent}%</span>
                </div>
                <div class="ai-prog-bar">
                  <div class="ai-prog-fill" style={`width: ${prog.percent}%`}></div>
                </div>
                <span class="ai-prog-text">{prog.message}</span>
              </div>
            {/if}

            <div class="ai-pack-acts">
              {#if pack.installed && pack.runtimeReady}
                <span class="ai-installed-pill">
                  <Icon name="shield-check" size={11} />
                  已就绪 · 离线加速
                </span>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={isDownloading}
                  aria-label={`重新导入本地${pack.displayName}`}
                  onclick={() => handleImportPack(pack)}
                >
                  <Icon name="upload" size={11} />
                  导入本地包
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  disabled={isDownloading}
                  aria-label={`卸载${pack.displayName}并释放磁盘空间`}
                  onclick={() => handleUninstallPack(pack)}
                >
                  <Icon name="trash" size={11} />
                  释放空间
                </button>
              {:else if pack.installed && !pack.runtimeReady}
                <span class="ai-pending-pill">
                  <Icon name="alert-triangle" size={11} />
                  待补全组件
                </span>
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  disabled={isDownloading}
                  aria-label={`一键补全并启用${pack.displayName}`}
                  onclick={() => handleDownloadPack(pack)}
                >
                  <Icon name={isDownloading ? 'loader' : 'download'} size={11} />
                  一键补全启用
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  disabled={isDownloading}
                  aria-label={`卸载${pack.displayName}并释放磁盘空间`}
                  onclick={() => handleUninstallPack(pack)}
                >
                  <Icon name="trash" size={11} />
                  释放空间
                </button>
              {:else}
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  disabled={isDownloading}
                  aria-label={`一键下载并启用${pack.displayName}`}
                  onclick={() => handleDownloadPack(pack)}
                >
                  <Icon name={isDownloading ? 'loader' : 'download'} size={11} />
                  {isDownloading ? '正在配置…' : '一键下载'}
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={isDownloading}
                  aria-label={`从本机导入${pack.displayName}`}
                  onclick={() => handleImportPack(pack)}
                >
                  <Icon name="folder" size={11} />
                  导入本地包
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  </div>
</section>

<style>
  .ai-panel {
    display: flex;
    flex-direction: column;
    background: var(--bg-card);
    color: var(--text-primary);
    height: 100%;
    overflow: hidden;
  }

  .ai-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .ai-head-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .ai-head-title h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
  }

  .ai-offline-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .ai-body {
    flex: 1;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .ai-alert {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--status-warning-bg);
    color: var(--status-warning);
    font-size: 11.5px;
    line-height: 1.45;
  }

  .ai-card {
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding: 11px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .ai-sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .ai-sec-title {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .ai-sec-right {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .ai-dim-pill,
  .ai-count-tag,
  .ai-hint-tag,
  .ai-pack-size {
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    background: var(--bg-card);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  .ai-sec-desc {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .ai-btn-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .ai-span-2 {
    grid-column: span 2;
  }

  .ai-full-btn {
    width: 100%;
    justify-content: center;
  }

  .ai-slider-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ai-check-line {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .ai-slider-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .ai-slider-row input[type='range'] {
    width: 100%;
    margin: 0;
  }

  .ai-result-badge {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 9px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .ai-result-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .ai-ok-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    font-weight: 700;
    color: var(--status-success);
  }

  .ai-mode-tag {
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    font-size: 10px;
    font-weight: 600;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .ai-result-meta {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .ai-mini-icon {
    width: 24px;
    height: 24px;
  }

  .ai-pack-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ai-pack-item {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 9px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    transition: border-color 150ms ease;
  }

  .ai-pack-item.ai-pack-ready {
    border-color: color-mix(in srgb, var(--status-success) 38%, var(--border-subtle));
  }

  .ai-pack-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .ai-pack-name {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .ai-pack-desc {
    margin: 0;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .ai-prog-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px;
    border-radius: var(--radius-xs);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .ai-prog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 10.5px;
    font-weight: 600;
  }

  .ai-prog-stage {
    color: var(--brand-text);
  }

  .ai-prog-pct {
    color: var(--text-secondary);
  }

  .ai-prog-bar {
    width: 100%;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    overflow: hidden;
  }

  .ai-prog-fill {
    height: 100%;
    background: var(--brand-primary);
    border-radius: var(--radius-pill);
    transition: width 160ms ease;
  }

  .ai-prog-text {
    font-size: 10.5px;
    color: var(--text-secondary);
    line-height: 1.35;
  }

  .ai-pack-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ai-installed-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .ai-pending-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }
</style>
