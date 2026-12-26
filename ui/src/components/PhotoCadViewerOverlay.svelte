<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import { copyTextToClipboard, isTauriRuntime } from '../lib/api';
  import {
    exportPhotoCadVector,
    filterCadSceneByLayoutAndLayers,
    photoParseCadSceneV17,
    pickCadVectorSavePathV18,
    type CadEntityV17,
    type CadHatchRegionV17,
    type CadLayerInfoV17,
    type CadTextItemV17,
    type CadVectorSceneV17,
  } from '../lib/apiPhotoV17';

  export type CadLayerInfo = CadLayerInfoV17;
  export type CadEntity = CadEntityV17;
  export type CadTextItem = CadTextItemV17;
  export type CadHatchRegion = CadHatchRegionV17;
  export type CadVectorScene = CadVectorSceneV17;

  interface Props {
    filePath: string;
    fileName: string;
    onNotify: (message: string) => void;
    onClose?: () => void;
  }

  let { filePath, fileName, onNotify, onClose }: Props = $props();

  let scene = $state<CadVectorScene | null>(null);
  let loading = $state(false);
  let loadErr = $state('');
  let backdropImg = $state<HTMLImageElement | null>(null);
  let lightPaper = $state(false);
  let showGrid = $state(true);
  let showLayerDrawer = $state(true);
  let showSearchDrawer = $state(false);

  // Layer visibility map & Model / Paper-Space layout tabs
  let layerVisibility = $state<Record<string, boolean>>({});
  let activeLayout = $state<string>('Model');
  let exportingVector = $state<'svg' | 'pdf' | null>(null);

  const availableLayouts = $derived.by(() => {
    const raw = scene?.layouts;
    if (raw && raw.length > 0) return raw;
    return ['Model'];
  });

  const visibleSceneItems = $derived.by(() => {
    const sc = scene;
    if (!sc) {
      return {
        entities: [] as CadEntity[],
        texts: [] as CadTextItem[],
        hatches: [] as CadHatchRegion[],
      };
    }
    return filterCadSceneByLayoutAndLayers(sc, activeLayout, layerVisibility);
  });

  // Text search & locator state
  let searchQuery = $state('');
  let activeTextIdx = $state<number | null>(null);

  // Two-point distance & angle measurement ruler
  let rulerActive = $state(false);
  let measurePtA = $state<{ x: number; y: number } | null>(null);
  let measurePtB = $state<{ x: number; y: number } | null>(null);
  let hoverWorldPt = $state<{ x: number; y: number; snapped: boolean } | null>(null);

  // Canvas & camera transform (world -> screen: sx = offsetX + (wx - minX) * scale, sy = offsetY + (maxY - wy) * scale)
  let hostEl = $state<HTMLDivElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let viewW = $state(920);
  let viewH = $state(640);
  let camScale = $state(1);
  let camOffsetX = $state(40);
  let camOffsetY = $state(40);
  let panning = false;
  let panStart = { x: 0, y: 0, ox: 0, oy: 0 };
  let rafId: number | null = null;

  const matchedTexts = $derived.by(() => {
    const sc = scene;
    if (!sc) return [] as Array<{ index: number; item: CadTextItem }>;
    const q = searchQuery.trim().toLowerCase();
    const targetLay = activeLayout.trim().toLowerCase();
    const out: Array<{ index: number; item: CadTextItem }> = [];
    sc.texts.forEach((item, index) => {
      if (layerVisibility[item.layer] === false) return;
      const tLay = (sc.textLayouts?.[index] ?? 'Model').trim().toLowerCase();
      if (targetLay && targetLay !== 'all' && tLay !== targetLay) return;
      if (!q || item.text.toLowerCase().includes(q)) {
        out.push({ index, item });
      }
    });
    return out;
  });

  const measurementStats = $derived.by(() => {
    if (!measurePtA) return null;
    const target = measurePtB ?? hoverWorldPt;
    if (!target) return null;
    const dx = target.x - measurePtA.x;
    const dy = target.y - measurePtA.y;
    const dist = Math.hypot(dx, dy);
    const angleDeg = (Math.atan2(dy, dx) * 180) / Math.PI;
    return {
      dx,
      dy,
      dist,
      angleDeg,
      confirmed: Boolean(measurePtB),
      endX: target.x,
      endY: target.y,
    };
  });

  function worldToScreen(wx: number, wy: number): { x: number; y: number } {
    const maxY = scene?.maxY ?? 100;
    const minX = scene?.minX ?? 0;
    return {
      x: camOffsetX + (wx - minX) * camScale,
      y: camOffsetY + (maxY - wy) * camScale,
    };
  }

  function screenToWorld(sx: number, sy: number): { x: number; y: number } {
    const maxY = scene?.maxY ?? 100;
    const minX = scene?.minX ?? 0;
    const safeScale = Math.max(1e-6, camScale);
    return {
      x: minX + (sx - camOffsetX) / safeScale,
      y: maxY - (sy - camOffsetY) / safeScale,
    };
  }

  function fitDrawingToViewport(): void {
    const sc = scene;
    if (!sc) return;
    const spanX = Math.max(1e-3, sc.maxX - sc.minX);
    const spanY = Math.max(1e-3, sc.maxY - sc.minY);
    const pad = 48;
    const availW = Math.max(120, viewW - pad * 2);
    const availH = Math.max(120, viewH - pad * 2);
    const s = Math.min(availW / spanX, availH / spanY);
    camScale = Math.max(1e-4, s);
    camOffsetX = (viewW - spanX * camScale) * 0.5;
    camOffsetY = (viewH - spanY * camScale) * 0.5;
    scheduleDraw();
  }

  function zoomAtScreenPoint(factor: number, sx: number, sy: number): void {
    const before = screenToWorld(sx, sy);
    const nextScale = Math.min(5000, Math.max(1e-4, camScale * factor));
    const minX = scene?.minX ?? 0;
    const maxY = scene?.maxY ?? 100;
    camScale = nextScale;
    camOffsetX = sx - (before.x - minX) * nextScale;
    camOffsetY = sy - (maxY - before.y) * nextScale;
    scheduleDraw();
  }

  function focusOnTextItem(index: number, item: CadTextItem): void {
    activeTextIdx = index;
    const sc = scene;
    if (!sc) return;
    const span = Math.max(sc.maxX - sc.minX, sc.maxY - sc.minY, 1);
    const targetWindow = Math.max(item.height * 18, span * 0.14, 10);
    const nextScale = Math.min(2000, Math.max(camScale, Math.min(viewW, viewH) / targetWindow));
    camScale = nextScale;
    camOffsetX = viewW * 0.5 - (item.x - sc.minX) * nextScale;
    camOffsetY = viewH * 0.5 - (sc.maxY - item.y) * nextScale;
    scheduleDraw();
  }

  function findSnapWorldPoint(sx: number, sy: number): { x: number; y: number; snapped: boolean } {
    const raw = screenToWorld(sx, sy);
    const sc = scene;
    if (!sc || !sc.hasVectorEntities) {
      return { ...raw, snapped: false };
    }
    let bestDistPx = 11;
    let bestPt: { x: number; y: number } | null = null;
    const testCandidate = (wx: number, wy: number) => {
      const sp = worldToScreen(wx, wy);
      const d = Math.hypot(sp.x - sx, sp.y - sy);
      if (d < bestDistPx) {
        bestDistPx = d;
        bestPt = { x: wx, y: wy };
      }
    };
    for (const ent of visibleSceneItems.entities) {
      if (ent.kind === 'line') {
        testCandidate(ent.x1, ent.y1);
        testCandidate(ent.x2, ent.y2);
        testCandidate((ent.x1 + ent.x2) * 0.5, (ent.y1 + ent.y2) * 0.5);
      } else if (ent.kind === 'polyline') {
        for (const p of ent.points) {
          testCandidate(p[0], p[1]);
        }
      } else if (ent.kind === 'circle' || ent.kind === 'arc') {
        testCandidate(ent.cx, ent.cy);
      }
    }
    return bestPt ? { ...(bestPt as { x: number; y: number }), snapped: true } : { ...raw, snapped: false };
  }

  function scheduleDraw(): void {
    if (rafId !== null) return;
    rafId = requestAnimationFrame(() => {
      rafId = null;
      drawSceneNow();
    });
  }

  function adaptStrokeForPaper(hex: string): string {
    if (!lightPaper) return hex;
    const upper = hex.toUpperCase();
    if (upper === '#E2EEFF' || upper === '#FFFFFF' || upper === '#F8FAFC') {
      return '#0F172A';
    }
    if (upper === '#FACC15') {
      return '#B45309';
    }
    return hex;
  }

  function drawSceneNow(): void {
    const canvas = canvasEl;
    const sc = scene;
    if (!canvas) return;
    const dpr = Math.min(2.5, window.devicePixelRatio || 1);
    const targetW = Math.max(1, Math.round(viewW * dpr));
    const targetH = Math.max(1, Math.round(viewH * dpr));
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.fillStyle = lightPaper ? '#F8FAFC' : '#0B1220';
    ctx.fillRect(0, 0, viewW, viewH);

    // Engineering grid
    if (showGrid) {
      const gridStepPx = 48;
      ctx.strokeStyle = lightPaper ? 'rgba(148, 163, 184, 0.24)' : 'rgba(56, 189, 248, 0.08)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      const startX = ((camOffsetX % gridStepPx) + gridStepPx) % gridStepPx;
      const startY = ((camOffsetY % gridStepPx) + gridStepPx) % gridStepPx;
      for (let gx = startX; gx < viewW; gx += gridStepPx) {
        ctx.moveTo(gx, 0);
        ctx.lineTo(gx, viewH);
      }
      for (let gy = startY; gy < viewH; gy += gridStepPx) {
        ctx.moveTo(0, gy);
        ctx.lineTo(viewW, gy);
      }
      ctx.stroke();
    }

    if (!sc) {
      ctx.restore();
      return;
    }

    // DWG high-resolution embedded preview backdrop
    if (backdropImg) {
      const tl = worldToScreen(sc.minX, sc.maxY);
      const br = worldToScreen(sc.maxX, sc.minY);
      const dw = Math.max(1, br.x - tl.x);
      const dh = Math.max(1, br.y - tl.y);
      ctx.drawImage(backdropImg, tl.x, tl.y, dw, dh);
    }

    // Translucent HATCH boundary fill regions (active layout + visible layers)
    if (visibleSceneItems.hatches.length > 0) {
      ctx.save();
      for (const hatch of visibleSceneItems.hatches) {
        ctx.fillStyle = adaptStrokeForPaper(hatch.colorHex);
        ctx.globalAlpha = hatch.solidFill ? 0.22 : 0.12;
        for (const loop of hatch.loops) {
          if (loop.length < 3) continue;
          ctx.beginPath();
          const p0 = worldToScreen(loop[0][0], loop[0][1]);
          ctx.moveTo(p0.x, p0.y);
          for (let i = 1; i < loop.length; i++) {
            const pi = worldToScreen(loop[i][0], loop[i][1]);
            ctx.lineTo(pi.x, pi.y);
          }
          ctx.closePath();
          ctx.fill();
        }
      }
      ctx.restore();
    }

    // Vector CAD entities (active layout + visible layers)
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.lineWidth = 1.25;

    for (const ent of visibleSceneItems.entities) {
      ctx.strokeStyle = adaptStrokeForPaper(ent.colorHex);
      ctx.beginPath();
      if (ent.kind === 'line') {
        const p1 = worldToScreen(ent.x1, ent.y1);
        const p2 = worldToScreen(ent.x2, ent.y2);
        ctx.moveTo(p1.x, p1.y);
        ctx.lineTo(p2.x, p2.y);
      } else if (ent.kind === 'polyline') {
        if (ent.points.length >= 2) {
          const p0 = worldToScreen(ent.points[0][0], ent.points[0][1]);
          ctx.moveTo(p0.x, p0.y);
          for (let i = 1; i < ent.points.length; i++) {
            const pi = worldToScreen(ent.points[i][0], ent.points[i][1]);
            ctx.lineTo(pi.x, pi.y);
          }
          if (ent.closed) {
            ctx.closePath();
          }
        }
      } else if (ent.kind === 'circle') {
        const c = worldToScreen(ent.cx, ent.cy);
        const rPx = Math.max(0.5, ent.r * camScale);
        ctx.arc(c.x, c.y, rPx, 0, Math.PI * 2);
      } else if (ent.kind === 'arc') {
        const c = worldToScreen(ent.cx, ent.cy);
        const rPx = Math.max(0.5, ent.r * camScale);
        // World Y points up, screen Y points down -> screen angle = -worldDeg in radians, counterclockwise = true
        const startRad = (-ent.startDeg * Math.PI) / 180;
        const endRad = (-ent.endDeg * Math.PI) / 180;
        ctx.arc(c.x, c.y, rPx, startRad, endRad, true);
      }
      ctx.stroke();
    }

    // CAD Text labels & search highlight beacons
    const q = searchQuery.trim().toLowerCase();
    const targetLay = activeLayout.trim().toLowerCase();
    sc.texts.forEach((item, idx) => {
      if (layerVisibility[item.layer] === false) return;
      const tLay = (sc.textLayouts?.[idx] ?? 'Model').trim().toLowerCase();
      if (targetLay && targetLay !== 'all' && tLay !== targetLay) return;
      const pt = worldToScreen(item.x, item.y);
      const fontPx = Math.min(44, Math.max(9, item.height * camScale));
      const isHit = Boolean(q && item.text.toLowerCase().includes(q));
      const isFocused = activeTextIdx === idx;

      if (sc.hasVectorEntities && fontPx >= 7.5 && pt.x > -240 && pt.x < viewW + 240 && pt.y > -80 && pt.y < viewH + 80) {
        ctx.save();
        ctx.translate(pt.x, pt.y);
        if (Math.abs(item.rotationDeg) > 0.1) {
          ctx.rotate((-item.rotationDeg * Math.PI) / 180);
        }
        ctx.font = `600 ${fontPx.toFixed(1)}px system-ui, "Microsoft YaHei", sans-serif`;
        ctx.fillStyle = isFocused || isHit ? '#F59E0B' : adaptStrokeForPaper(item.colorHex);
        ctx.fillText(item.text, 0, 0);
        ctx.restore();
      }

      if (isHit || isFocused) {
        ctx.save();
        const boxW = Math.max(36, item.text.length * Math.max(11, fontPx * 0.65));
        const boxH = Math.max(18, fontPx + 8);
        ctx.strokeStyle = isFocused ? '#F59E0B' : '#38BDF8';
        ctx.fillStyle = isFocused ? 'rgba(245, 158, 11, 0.20)' : 'rgba(56, 189, 248, 0.16)';
        ctx.lineWidth = isFocused ? 2.2 : 1.6;
        ctx.beginPath();
        ctx.roundRect(pt.x - 5, pt.y - boxH + 4, boxW + 10, boxH + 4, 6);
        ctx.fill();
        ctx.stroke();
        if (!sc.hasVectorEntities) {
          ctx.font = '600 12px system-ui, "Microsoft YaHei", sans-serif';
          ctx.fillStyle = '#FDE68A';
          ctx.fillText(item.text, pt.x + 2, pt.y - 2);
        }
        ctx.restore();
      }
    });

    // Two-point distance & angle measurement overlay
    if (rulerActive && hoverWorldPt && !measurePtB) {
      const hp = worldToScreen(hoverWorldPt.x, hoverWorldPt.y);
      ctx.save();
      ctx.strokeStyle = hoverWorldPt.snapped ? '#22C55E' : '#38BDF8';
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.arc(hp.x, hp.y, hoverWorldPt.snapped ? 6 : 4, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }

    if (measurePtA) {
      const a = worldToScreen(measurePtA.x, measurePtA.y);
      ctx.save();
      ctx.fillStyle = '#22D3EE';
      ctx.beginPath();
      ctx.arc(a.x, a.y, 4.5, 0, Math.PI * 2);
      ctx.fill();

      const stats = measurementStats;
      if (stats) {
        const b = worldToScreen(stats.endX, stats.endY);
        // Orthogonal ΔX / ΔY legs
        ctx.setLineDash([5, 4]);
        ctx.strokeStyle = 'rgba(148, 163, 184, 0.65)';
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();

        // Main distance vector
        ctx.setLineDash([]);
        ctx.strokeStyle = '#22D3EE';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();

        ctx.fillStyle = stats.confirmed ? '#F59E0B' : '#22D3EE';
        ctx.beginPath();
        ctx.arc(b.x, b.y, 4.5, 0, Math.PI * 2);
        ctx.fill();

        const midX = (a.x + b.x) * 0.5;
        const midY = (a.y + b.y) * 0.5 - 10;
        const label = `L=${stats.dist.toFixed(2)}  ∠${stats.angleDeg.toFixed(1)}°`;
        ctx.font = '600 12px ui-monospace, SFMono-Regular, Menlo, monospace';
        const tw = ctx.measureText(label).width + 14;
        ctx.fillStyle = 'rgba(15, 23, 42, 0.90)';
        ctx.strokeStyle = '#22D3EE';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.roundRect(midX - tw * 0.5, midY - 14, tw, 22, 6);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = '#ECFEFF';
        ctx.fillText(label, midX - tw * 0.5 + 7, midY + 1);
      }
      ctx.restore();
    }

    ctx.restore();
  }

  async function loadCadFile(targetPath: string): Promise<void> {
    if (!targetPath || !isTauriRuntime()) return;
    loading = true;
    loadErr = '';
    backdropImg = null;
    measurePtA = null;
    measurePtB = null;
    activeTextIdx = null;
    try {
      const parsed = await photoParseCadSceneV17(targetPath);
      const vis: Record<string, boolean> = {};
      for (const layer of parsed.layers) {
        vis[layer.name] = layer.visible;
      }
      layerVisibility = vis;
      activeLayout = parsed.layouts && parsed.layouts.length > 0 ? parsed.layouts[0] : 'Model';
      scene = parsed;

      if (parsed.backdropPngDataUrl) {
        const img = new Image();
        await new Promise<void>((resolve) => {
          img.onload = () => resolve();
          img.onerror = () => resolve();
          img.src = parsed.backdropPngDataUrl!;
        });
        if (img.naturalWidth > 0) {
          backdropImg = img;
        }
      }
      await tick();
      fitDrawingToViewport();
    } catch (err) {
      loadErr = err instanceof Error ? err.message : String(err);
    } finally {
      loading = false;
    }
  }

  function onCanvasWheel(e: WheelEvent): void {
    e.preventDefault();
    const rect = canvasEl?.getBoundingClientRect();
    if (!rect) return;
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    zoomAtScreenPoint(e.deltaY < 0 ? 1.18 : 0.85, sx, sy);
  }

  function onCanvasPointerDown(e: PointerEvent): void {
    if (e.button !== 0 || !canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;

    if (rulerActive) {
      const pt = findSnapWorldPoint(sx, sy);
      if (!measurePtA || measurePtB) {
        measurePtA = { x: pt.x, y: pt.y };
        measurePtB = null;
      } else {
        measurePtB = { x: pt.x, y: pt.y };
      }
      scheduleDraw();
      return;
    }

    panning = true;
    panStart = { x: e.clientX, y: e.clientY, ox: camOffsetX, oy: camOffsetY };
    canvasEl.setPointerCapture(e.pointerId);
  }

  function onCanvasPointerMove(e: PointerEvent): void {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;

    if (rulerActive) {
      hoverWorldPt = findSnapWorldPoint(sx, sy);
      scheduleDraw();
    }

    if (!panning) return;
    camOffsetX = panStart.ox + (e.clientX - panStart.x);
    camOffsetY = panStart.oy + (e.clientY - panStart.y);
    scheduleDraw();
  }

  function onCanvasPointerUp(): void {
    panning = false;
  }

  function toggleAllLayers(visible: boolean): void {
    if (!scene) return;
    const next: Record<string, boolean> = {};
    for (const l of scene.layers) {
      next[l.name] = visible;
    }
    layerVisibility = next;
    scheduleDraw();
  }

  function selectLayoutTab(layoutName: string): void {
    activeLayout = layoutName;
    measurePtA = null;
    measurePtB = null;
    activeTextIdx = null;
    scheduleDraw();
  }

  async function handleExportCadVector(format: 'svg' | 'pdf'): Promise<void> {
    if (!scene || exportingVector) return;
    const stem = fileName.replace(/\.[^.]+$/, '') || 'drawing';
    const layoutSuffix = activeLayout === 'Model' ? '' : `_${activeLayout}`;
    const targetPath = await pickCadVectorSavePathV18(format, `${stem}${layoutSuffix}.${format}`);
    if (!targetPath) return;

    const visibleLayers = scene.layers
      .filter((l) => layerVisibility[l.name] !== false)
      .map((l) => l.name);

    exportingVector = format;
    try {
      const res = await exportPhotoCadVector({
        filePath,
        outputFormat: format,
        activeLayout,
        visibleLayers,
        lightPaper,
        targetPath,
      });
      onNotify(
        `已按当前布局 (${activeLayout}) 与可见图层无损导出矢量 ${res.format}：${res.savedPath}`
      );
    } catch (err) {
      onNotify(
        `导出矢量 ${format.toUpperCase()} 失败：${err instanceof Error ? err.message : String(err)}`
      );
    } finally {
      exportingVector = null;
    }
  }

  async function copyMeasurement(): Promise<void> {
    if (!measurementStats) return;
    const text = `距离 L=${measurementStats.dist.toFixed(3)}，ΔX=${measurementStats.dx.toFixed(3)}，ΔY=${measurementStats.dy.toFixed(3)}，角度=${measurementStats.angleDeg.toFixed(2)}°`;
    await copyTextToClipboard(text);
    onNotify(`已复制测量数据：${text}`);
  }

  $effect(() => {
    const p = filePath;
    if (p) {
      void loadCadFile(p);
    }
  });

  onMount(() => {
    let ro: ResizeObserver | null = null;
    if (hostEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          viewW = Math.max(260, Math.round(entry.contentRect.width));
          viewH = Math.max(220, Math.round(entry.contentRect.height));
          scheduleDraw();
        }
      });
      ro.observe(hostEl);
    }
    return () => {
      ro?.disconnect();
    };
  });

  onDestroy(() => {
    if (rafId !== null) cancelAnimationFrame(rafId);
  });
</script>

<div class="cad-shell" bind:this={hostEl} aria-label={`图纸交互查看器：${fileName}`}>
  <!-- Top CAD Engineering Toolbar -->
  <header class="cad-toolbar">
    <div class="cad-meta">
      <span class="cad-badge mono">{scene?.formatVersion ?? 'CAD 图纸'}</span>
      <strong class="cad-title">{fileName}</strong>
      {#if scene}
        <span class="cad-stat mono">
          {scene.layers.length} 图层 · {scene.entities.length} 图元 · {scene.texts.length} 文字
          {#if scene.insertsExpanded > 0}
            · 块展开 {scene.insertsExpanded}
          {/if}
          {#if scene.hatches.length > 0}
            · 填充 {scene.hatches.length}
          {/if}
        </span>
      {/if}
    </div>

    <div class="cad-tools">
      <button
        type="button"
        class="btn btn-sm"
        class:btn-primary={showLayerDrawer}
        class:btn-secondary={!showLayerDrawer}
        aria-label="展开或收起图纸图层开关面板"
        onclick={() => (showLayerDrawer = !showLayerDrawer)}
      >
        <Icon name="layers" size={13} />
        图层 ({scene?.layers.length ?? 0})
      </button>

      <button
        type="button"
        class="btn btn-sm"
        class:btn-primary={rulerActive}
        class:btn-secondary={!rulerActive}
        aria-label="开启或关闭两点测距与角度标尺"
        onclick={() => {
          rulerActive = !rulerActive;
          if (!rulerActive) {
            measurePtA = null;
            measurePtB = null;
          } else {
            onNotify('已开启图纸两点测距标尺：依次点击起点与终点即可自动捕捉端点测量距离与夹角');
          }
          scheduleDraw();
        }}
      >
        <Icon name="sliders" size={13} />
        两点测距标尺
      </button>

      <button
        type="button"
        class="btn btn-sm"
        class:btn-primary={showSearchDrawer}
        class:btn-secondary={!showSearchDrawer}
        aria-label="展开或收起图纸文字搜索定位面板"
        onclick={() => (showSearchDrawer = !showSearchDrawer)}
      >
        <Icon name="search" size={13} />
        文字搜索 ({scene?.texts.length ?? 0})
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="缩放图纸以完整适应当前视口"
        onclick={fitDrawingToViewport}
      >
        <Icon name="maximize" size={13} />
        全图居中
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="切换深色蓝图或浅色白纸背景"
        onclick={() => {
          lightPaper = !lightPaper;
          scheduleDraw();
        }}
      >
        <Icon name="palette" size={13} />
        {lightPaper ? '白纸底' : '深蓝底'}
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="显示或隐藏坐标参考网格"
        onclick={() => {
          showGrid = !showGrid;
          scheduleDraw();
        }}
      >
        <Icon name="grid" size={13} />
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!scene || exportingVector !== null}
        aria-label="将当前布局与可见图层无损导出为矢量 SVG 文件"
        onclick={() => void handleExportCadVector('svg')}
      >
        <Icon name="download" size={13} />
        {exportingVector === 'svg' ? '导出 SVG…' : '导出矢量 SVG'}
      </button>

      <button
        type="button"
        class="btn btn-sm btn-primary"
        disabled={!scene || exportingVector !== null}
        aria-label="将当前布局与可见图层无损导出为矢量 PDF 文件"
        onclick={() => void handleExportCadVector('pdf')}
      >
        <Icon name="file-text" size={13} />
        {exportingVector === 'pdf' ? '导出 PDF…' : '导出矢量 PDF'}
      </button>

      {#if onClose}
        <button
          type="button"
          class="btn btn-sm btn-ghost"
          aria-label="切换到普通位图预览模式"
          onclick={onClose}
        >
          <Icon name="x" size={14} />
          位图模式
        </button>
      {/if}
    </div>
  </header>

  {#if scene}
    <div class="cad-layout-bar" role="tablist" aria-label="图纸模型空间与布局空间页签">
      <span class="cad-layout-label">空间布局：</span>
      {#each availableLayouts as layoutName (layoutName)}
        <button
          type="button"
          role="tab"
          aria-selected={activeLayout === layoutName}
          aria-label={`切换到图纸空间布局 ${layoutName}`}
          class="cad-layout-tab"
          class:active={activeLayout === layoutName}
          onclick={() => selectLayoutTab(layoutName)}
        >
          {layoutName === 'Model' ? '模型 (Model)' : layoutName}
        </button>
      {/each}
    </div>
  {/if}

  <div class="cad-stage-wrap">
    {#if loading}
      <div class="cad-center-card">
        <Icon name="loader" size={24} />
        <strong>正在解析图纸图层、矢量图元与文字坐标…</strong>
      </div>
    {:else if loadErr}
      <div class="cad-center-card">
        <Icon name="alert-triangle" size={22} />
        <strong>{loadErr}</strong>
      </div>
    {/if}

    <canvas
      bind:this={canvasEl}
      class="cad-canvas"
      class:is-ruler={rulerActive}
      aria-label="矢量图纸交互画布"
      onwheel={onCanvasWheel}
      onpointerdown={onCanvasPointerDown}
      onpointermove={onCanvasPointerMove}
      onpointerup={onCanvasPointerUp}
      onpointercancel={onCanvasPointerUp}
    ></canvas>

    <!-- Left Floating Layer Switch Panel -->
    {#if showLayerDrawer && scene}
      <aside class="cad-side-card left" aria-label="图纸图层显示开关">
        <div class="cad-card-head">
          <strong>图层开关</strong>
          <div class="cad-mini-acts">
            <button type="button" class="cad-link-btn" onclick={() => toggleAllLayers(true)}>全显</button>
            <button type="button" class="cad-link-btn" onclick={() => toggleAllLayers(false)}>全隐</button>
          </div>
        </div>
        <div class="cad-layer-list">
          {#each scene.layers as layer (layer.name)}
            {@const vis = layerVisibility[layer.name] !== false}
            <label class="cad-layer-row" class:off={!vis}>
              <input
                type="checkbox"
                checked={vis}
                aria-label={`勾选显示或隐藏图层 ${layer.name}`}
                onchange={() => {
                  layerVisibility = { ...layerVisibility, [layer.name]: !vis };
                  scheduleDraw();
                }}
              />
              <span class="cad-layer-dot" style:background={layer.colorHex}></span>
              <span class="cad-layer-name" title={layer.name}>{layer.name}</span>
              <span class="cad-layer-cnt mono">{layer.entityCount}</span>
              <Icon name={vis ? 'eye' : 'eye-off'} size={12} />
            </label>
          {/each}
        </div>
      </aside>
    {/if}

    <!-- Right Floating Text Search & Highlight Locator Panel -->
    {#if showSearchDrawer && scene}
      <aside class="cad-side-card right" aria-label="图纸文字搜索与定位">
        <div class="cad-card-head">
          <strong>图纸文字定位</strong>
          <span class="mono cad-hit-count">{matchedTexts.length} 处</span>
        </div>
        <div class="cad-search-box">
          <Icon name="search" size={13} />
          <input
            type="search"
            bind:value={searchQuery}
            placeholder="输入房间名、标注或编号…"
            aria-label="搜索图纸内的标注文字并自动定位高亮"
            oninput={() => scheduleDraw()}
          />
        </div>
        <div class="cad-text-list">
          {#if matchedTexts.length === 0}
            <div class="cad-empty-note">未找到匹配的图纸文字标注</div>
          {:else}
            {#each matchedTexts.slice(0, 120) as hit (hit.index)}
              <button
                type="button"
                class="cad-text-hit"
                class:active={activeTextIdx === hit.index}
                onclick={() => focusOnTextItem(hit.index, hit.item)}
              >
                <span class="cad-hit-txt">{hit.item.text}</span>
                <span class="cad-hit-sub mono">{hit.item.layer} · ({hit.item.x.toFixed(1)}, {hit.item.y.toFixed(1)})</span>
              </button>
            {/each}
          {/if}
        </div>
      </aside>
    {/if}

    <!-- Live Distance & Angle Measurement Readout Pill -->
    {#if rulerActive}
      <div class="cad-measure-bar" role="status">
        {#if measurementStats}
          <span class="mono">距离 L = <strong>{measurementStats.dist.toFixed(3)}</strong></span>
          <span class="mono">ΔX = {measurementStats.dx.toFixed(2)}</span>
          <span class="mono">ΔY = {measurementStats.dy.toFixed(2)}</span>
          <span class="mono">夹角 = <strong>{measurementStats.angleDeg.toFixed(2)}°</strong></span>
          <button type="button" class="btn btn-sm btn-primary" onclick={() => void copyMeasurement()}>
            <Icon name="copy" size={11} />
            复制数据
          </button>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            onclick={() => {
              measurePtA = null;
              measurePtB = null;
              scheduleDraw();
            }}
          >
            重测
          </button>
        {:else}
          <span>请在图纸上点击测量起点（自动吸附端点与圆心）</span>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .cad-shell {
    position: absolute;
    inset: 0;
    z-index: 32;
    display: flex;
    flex-direction: column;
    background: #0b1220;
    color: #e2e8f0;
    contain: layout style paint;
  }

  .cad-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 12px;
    background: var(--bg-card);
    color: var(--text-primary);
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
    flex-wrap: wrap;
  }

  .cad-meta,
  .cad-tools {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .cad-badge {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .cad-title {
    font-size: 12.5px;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cad-stat {
    font-size: 11px;
    color: var(--text-muted);
  }

  .cad-layout-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    background: var(--bg-surface-subtle);
    border-bottom: 1px solid var(--border-subtle);
    overflow-x: auto;
    flex-shrink: 0;
  }

  .cad-layout-label {
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .cad-layout-tab {
    padding: 3px 10px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }

  .cad-layout-tab.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #fff;
  }

  .cad-stage-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .cad-canvas {
    width: 100%;
    height: 100%;
    display: block;
    cursor: grab;
    touch-action: none;
  }

  .cad-canvas:active {
    cursor: grabbing;
  }

  .cad-canvas.is-ruler {
    cursor: crosshair;
  }

  .cad-center-card {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px;
    border-radius: 12px;
    background: rgba(15, 23, 42, 0.92);
    border: 1px solid rgba(148, 163, 184, 0.25);
    color: #f8fafc;
    font-size: 13px;
  }

  .cad-side-card {
    position: absolute;
    top: 12px;
    width: 232px;
    max-height: calc(100% - 76px);
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: 11px;
    background: rgba(15, 23, 42, 0.9);
    border: 1px solid rgba(148, 163, 184, 0.24);
    backdrop-filter: blur(10px);
    color: #f1f5f9;
    z-index: 8;
  }

  .cad-side-card.left {
    left: 12px;
  }

  .cad-side-card.right {
    right: 12px;
    width: 256px;
  }

  .cad-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
  }

  .cad-mini-acts {
    display: flex;
    gap: 6px;
  }

  .cad-link-btn {
    border: none;
    background: rgba(255, 255, 255, 0.1);
    color: #bae6fd;
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 5px;
    cursor: pointer;
  }

  .cad-layer-list,
  .cad-text-list {
    overflow-y: auto;
    overscroll-behavior: contain;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .cad-layer-row {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 5px 7px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.05);
    color: #f1f5f9;
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
  }

  .cad-layer-row.off {
    opacity: 0.45;
  }

  .cad-layer-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .cad-layer-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cad-layer-cnt,
  .cad-hit-count {
    font-size: 10.5px;
    color: #94a3b8;
  }

  .cad-search-box {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    height: 30px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.85);
    border: 1px solid rgba(148, 163, 184, 0.34);
  }

  .cad-search-box input {
    flex: 1;
    border: none;
    outline: none;
    background: transparent;
    color: #f8fafc;
    font-size: 12px;
  }

  .cad-text-hit {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 6px 8px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.05);
    color: #f8fafc;
    cursor: pointer;
    text-align: left;
  }

  .cad-text-hit.active {
    border-color: #f59e0b;
    background: rgba(245, 158, 11, 0.16);
  }

  .cad-hit-txt {
    font-size: 12px;
    font-weight: 600;
  }

  .cad-hit-sub {
    font-size: 10px;
    color: #94a3b8;
  }

  .cad-empty-note {
    padding: 12px 6px;
    text-align: center;
    font-size: 11.5px;
    color: #94a3b8;
  }

  .cad-measure-bar {
    position: absolute;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 10;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 7px 14px;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.94);
    border: 1px solid rgba(34, 211, 238, 0.45);
    color: #ecfeff;
    font-size: 12px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.42);
  }
</style>
