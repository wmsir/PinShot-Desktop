<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeCameraBubble,
    getCameraBubbleConfig,
    getRecordingState,
    startWindowDragFromEvent,
    subscribeEvent,
    updateCameraBubble,
  } from '../lib/api';
  import {
    saveCameraPipSidecar,
    type CameraBokehMode,
    type CameraPipRecordingSyncPayload,
    type CameraPipVisualShape,
  } from '../lib/apiCaptureUltimate';
  import {
    createDefaultCameraBubbleConfig,
    type CameraBubbleConfig,
    type CameraBubbleCorner,
    type CameraBubbleShape,
    type CameraBubbleSize,
  } from '../lib/types';

  let config = $state<CameraBubbleConfig>(createDefaultCameraBubbleConfig());
  let videoEl = $state<HTMLVideoElement | null>(null);
  let stageCanvasEl = $state<HTMLCanvasElement | null>(null);
  let devices = $state<MediaDeviceInfo[]>([]);
  let streamError = $state('');
  let loadingCam = $state(true);
  let hovered = $state(false);
  let bokehMode = $state<CameraBokehMode>('bokeh');
  let beautyEnabled = $state(true);
  let visualShape = $state<CameraPipVisualShape>('circle');
  let pipRecordingActive = $state(false);
  let pipRecordingPaused = $state(false);

  let activeStream: MediaStream | null = null;
  let bubbleDisposed = false;
  let cameraReqSeq = 0;

  // Offscreen real-time 24-30fps portrait matte & bokeh buffers
  const MATTE_W = 128;
  const MATTE_H = 96;
  const RENDER_INTERVAL_MS = 36; // ~28 fps
  let renderRafId = 0;
  let lastRenderAt = 0;
  let matteCanvas: HTMLCanvasElement | null = null;
  let maskCanvas: HTMLCanvasElement | null = null;
  let fgCanvas: HTMLCanvasElement | null = null;
  let blurMidCanvas: HTMLCanvasElement | null = null;
  let blurTinyCanvas: HTMLCanvasElement | null = null;
  let beautyCanvas: HTMLCanvasElement | null = null;
  let temporalMatte = new Float32Array(MATTE_W * MATTE_H);
  let scratchAlphaA = new Float32Array(MATTE_W * MATTE_H);
  let scratchAlphaB = new Float32Array(MATTE_W * MATTE_H);

  // Synchronized Camera PiP MediaRecorder state
  let pipRecorder: MediaRecorder | null = null;
  let pipChunks: Blob[] = [];
  let pipTargetVideoPath = '';
  let pipStartedAtMs = 0;

  function syncVisualShapeFromConfig(shape: CameraBubbleShape): void {
    if (shape === 'circle') visualShape = 'circle';
    else if (shape === 'rounded') visualShape = 'superellipse';
    else visualShape = 'portrait';
  }

  function ensureOffscreenCanvases(outW: number, outH: number): void {
    if (!matteCanvas) {
      matteCanvas = document.createElement('canvas');
      matteCanvas.width = MATTE_W;
      matteCanvas.height = MATTE_H;
    }
    if (!maskCanvas) {
      maskCanvas = document.createElement('canvas');
      maskCanvas.width = MATTE_W;
      maskCanvas.height = MATTE_H;
    }
    if (!fgCanvas) {
      fgCanvas = document.createElement('canvas');
    }
    if (fgCanvas.width !== outW || fgCanvas.height !== outH) {
      fgCanvas.width = outW;
      fgCanvas.height = outH;
    }
    if (!blurMidCanvas) {
      blurMidCanvas = document.createElement('canvas');
      blurMidCanvas.width = 64;
      blurMidCanvas.height = 48;
    }
    if (!blurTinyCanvas) {
      blurTinyCanvas = document.createElement('canvas');
      blurTinyCanvas.width = 28;
      blurTinyCanvas.height = 21;
    }
    if (!beautyCanvas) {
      beautyCanvas = document.createElement('canvas');
      beautyCanvas.width = 96;
      beautyCanvas.height = 72;
    }
  }

  function rgbToYCbCr(r: number, g: number, b: number): [number, number, number] {
    const y = 0.299 * r + 0.587 * g + 0.114 * b;
    const cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b;
    const cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b;
    return [y, cb, cr];
  }

  function updatePortraitMatte(vid: HTMLVideoElement, mirrored: boolean): void {
    if (!matteCanvas || !maskCanvas) return;
    const mctx = matteCanvas.getContext('2d', { willReadFrequently: true });
    const kctx = maskCanvas.getContext('2d');
    if (!mctx || !kctx) return;

    mctx.save();
    if (mirrored) {
      mctx.translate(MATTE_W, 0);
      mctx.scale(-1, 1);
    }
    mctx.drawImage(vid, 0, 0, MATTE_W, MATTE_H);
    mctx.restore();

    const img = mctx.getImageData(0, 0, MATTE_W, MATTE_H);
    const data = img.data;

    // Sample adaptive reference colors around face center (0.50, 0.38) and torso center (0.50, 0.80)
    const samplePatch = (cxNorm: number, cyNorm: number): [number, number, number] => {
      const cx = Math.round(cxNorm * (MATTE_W - 1));
      const cy = Math.round(cyNorm * (MATTE_H - 1));
      let sr = 0;
      let sg = 0;
      let sb = 0;
      let cnt = 0;
      for (let dy = -3; dy <= 3; dy += 2) {
        for (let dx = -3; dx <= 3; dx += 2) {
          const px = Math.max(0, Math.min(MATTE_W - 1, cx + dx));
          const py = Math.max(0, Math.min(MATTE_H - 1, cy + dy));
          const off = (py * MATTE_W + px) * 4;
          sr += data[off];
          sg += data[off + 1];
          sb += data[off + 2];
          cnt += 1;
        }
      }
      return rgbToYCbCr(sr / cnt, sg / cnt, sb / cnt);
    };

    const [faceY, faceCb, faceCr] = samplePatch(0.5, 0.38);
    const [torY, torCb, torCr] = samplePatch(0.5, 0.8);

    for (let gy = 0; gy < MATTE_H; gy += 1) {
      const ny = (gy + 0.5) / MATTE_H;
      const dyHead = (ny - 0.39) / 0.27;
      const dyTorso = (ny - 0.89) / 0.35;
      for (let gx = 0; gx < MATTE_W; gx += 1) {
        const idx = gy * MATTE_W + gx;
        const off = idx * 4;
        const r = data[off];
        const g = data[off + 1];
        const b = data[off + 2];
        const [y, cb, cr] = rgbToYCbCr(r, g, b);

        const nx = (gx + 0.5) / MATTE_W;
        const dxHead = (nx - 0.5) / 0.235;
        const dxTorso = (nx - 0.5) / 0.44;
        const dHead = dxHead * dxHead + dyHead * dyHead;
        const dTorso = dxTorso * dxTorso + dyTorso * dyTorso;
        const dAnat = Math.min(dHead, dTorso);

        // Skin chromaticity likelihood
        const skinDist = Math.hypot((cb - 104) / 24, (cr - 152) / 22);
        const skinScore = Math.max(0, Math.min(1, 1.25 - skinDist * 0.72));

        // Adaptive face/hair & torso color affinity
        const faceDist =
          Math.hypot(cb - faceCb, cr - faceCr) * 1.15 + Math.abs(y - faceY) * 0.32;
        const torDist =
          Math.hypot(cb - torCb, cr - torCr) * 1.1 + Math.abs(y - torY) * 0.28;
        const bestDist = ny < 0.62 ? Math.min(faceDist, torDist * 1.15) : Math.min(torDist, faceDist);
        const affinityScore = Math.max(0, Math.min(1, 1.15 - bestDist / 54));

        // Edge gradient awareness to snap cleanly at head/shoulder silhouette
        let grad = 0;
        if (gx > 0 && gx < MATTE_W - 1 && gy > 0 && gy < MATTE_H - 1) {
          const leftOff = off - 4;
          const rightOff = off + 4;
          const upOff = off - MATTE_W * 4;
          const downOff = off + MATTE_W * 4;
          const gxDiff = Math.abs(data[rightOff] - data[leftOff]) + Math.abs(data[rightOff + 1] - data[leftOff + 1]);
          const gyDiff = Math.abs(data[downOff] - data[upOff]) + Math.abs(data[downOff + 1] - data[upOff + 1]);
          grad = Math.min(1, (gxDiff + gyDiff) / 170);
        }

        const spatialPrior = Math.max(0, Math.min(1, 1.34 - Math.sqrt(dAnat) * 0.92));
        const colorCue = Math.max(skinScore * 0.92, affinityScore * 0.85);
        let rawAlpha = spatialPrior * 0.64 + colorCue * 0.44 - grad * (dAnat > 0.85 ? 0.18 : 0);
        if (dAnat < 0.46) {
          rawAlpha = Math.max(rawAlpha, 0.96);
        } else if (dAnat > 1.72) {
          rawAlpha *= 0.18;
        }
        const clamped = rawAlpha <= 0.34 ? 0 : rawAlpha >= 0.72 ? 1 : (rawAlpha - 0.34) / 0.38;
        const prev = temporalMatte[idx];
        const smoothed = prev > 0 ? prev * 0.66 + clamped * 0.34 : clamped;
        temporalMatte[idx] = smoothed;
        scratchAlphaA[idx] = smoothed;
      }
    }

    // 2-pass separable [1, 2, 1]/4 feathering for silky anti-aliased hair & shoulder edges
    for (let y = 0; y < MATTE_H; y += 1) {
      const row = y * MATTE_W;
      for (let x = 0; x < MATTE_W; x += 1) {
        const xm = x > 0 ? x - 1 : 0;
        const xp = x < MATTE_W - 1 ? x + 1 : MATTE_W - 1;
        scratchAlphaB[row + x] =
          (scratchAlphaA[row + xm] + scratchAlphaA[row + x] * 2 + scratchAlphaA[row + xp]) * 0.25;
      }
    }
    const maskImg = kctx.createImageData(MATTE_W, MATTE_H);
    const mOut = maskImg.data;
    for (let y = 0; y < MATTE_H; y += 1) {
      const ym = (y > 0 ? y - 1 : 0) * MATTE_W;
      const yc = y * MATTE_W;
      const yp = (y < MATTE_H - 1 ? y + 1 : MATTE_H - 1) * MATTE_W;
      for (let x = 0; x < MATTE_W; x += 1) {
        const a = (scratchAlphaB[ym + x] + scratchAlphaB[yc + x] * 2 + scratchAlphaB[yp + x]) * 0.25;
        const p = (yc + x) * 4;
        mOut[p] = 255;
        mOut[p + 1] = 255;
        mOut[p + 2] = 255;
        mOut[p + 3] = Math.max(0, Math.min(255, Math.round(a * 255)));
      }
    }
    kctx.putImageData(maskImg, 0, 0);
  }

  function drawCoverVideo(
    ctx: CanvasRenderingContext2D,
    src: CanvasImageSource,
    srcW: number,
    srcH: number,
    dstW: number,
    dstH: number,
    mirrored: boolean
  ): void {
    const scale = Math.max(dstW / Math.max(1, srcW), dstH / Math.max(1, srcH));
    const sw = dstW / scale;
    const sh = dstH / scale;
    const sx = (srcW - sw) * 0.5;
    const sy = (srcH - sh) * 0.5;
    ctx.save();
    if (mirrored) {
      ctx.translate(dstW, 0);
      ctx.scale(-1, 1);
    }
    ctx.drawImage(src, sx, sy, sw, sh, 0, 0, dstW, dstH);
    ctx.restore();
  }

  function renderCompositeFrame(nowMs: number): void {
    renderRafId = 0;
    if (bubbleDisposed) return;
    renderRafId = requestAnimationFrame(renderCompositeFrame);
    if (nowMs - lastRenderAt < RENDER_INTERVAL_MS) return;
    lastRenderAt = nowMs;

    if (!stageCanvasEl || !videoEl || videoEl.readyState < 2 || videoEl.videoWidth <= 0) {
      return;
    }

    const targetW = visualShape === 'portrait' ? 384 : 420;
    const targetH = visualShape === 'portrait' ? 480 : 420;
    if (stageCanvasEl.width !== targetW || stageCanvasEl.height !== targetH) {
      stageCanvasEl.width = targetW;
      stageCanvasEl.height = targetH;
    }
    ensureOffscreenCanvases(targetW, targetH);

    const ctx = stageCanvasEl.getContext('2d');
    if (!ctx) return;
    const vw = videoEl.videoWidth;
    const vh = videoEl.videoHeight;
    const mirrored = config.mirrored;

    if (bokehMode === 'off') {
      drawCoverVideo(ctx, videoEl, vw, vh, targetW, targetH, mirrored);
    } else {
      updatePortraitMatte(videoEl, mirrored);

      // 1. Draw blurred optical bokeh OR virtual studio backdrop
      if (bokehMode === 'bokeh' && blurMidCanvas && blurTinyCanvas) {
        const midCtx = blurMidCanvas.getContext('2d');
        const tinyCtx = blurTinyCanvas.getContext('2d');
        if (midCtx && tinyCtx) {
          midCtx.imageSmoothingEnabled = true;
          drawCoverVideo(midCtx, videoEl, vw, vh, blurMidCanvas.width, blurMidCanvas.height, mirrored);
          tinyCtx.imageSmoothingEnabled = true;
          tinyCtx.drawImage(blurMidCanvas, 0, 0, blurTinyCanvas.width, blurTinyCanvas.height);
          ctx.save();
          ctx.imageSmoothingEnabled = true;
          ctx.imageSmoothingQuality = 'high';
          ctx.drawImage(blurTinyCanvas, 0, 0, targetW, targetH);
          ctx.fillStyle = 'rgba(15, 23, 42, 0.16)';
          ctx.fillRect(0, 0, targetW, targetH);
          ctx.restore();
        }
      } else if (bokehMode === 'studio_dark') {
        const grad = ctx.createRadialGradient(
          targetW * 0.5,
          targetH * 0.36,
          targetW * 0.08,
          targetW * 0.5,
          targetH * 0.5,
          targetW * 0.72
        );
        grad.addColorStop(0, '#334155');
        grad.addColorStop(0.55, '#0f172a');
        grad.addColorStop(1, '#020617');
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, targetW, targetH);
      } else {
        const grad = ctx.createLinearGradient(0, 0, targetW, targetH);
        grad.addColorStop(0, '#1e1b4b');
        grad.addColorStop(0.5, '#0f172a');
        grad.addColorStop(1, '#0369a1');
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, targetW, targetH);
      }

      // 2. Composite edge-guided foreground portrait matte
      if (fgCanvas && maskCanvas) {
        const fctx = fgCanvas.getContext('2d');
        if (fctx) {
          fctx.clearRect(0, 0, targetW, targetH);
          drawCoverVideo(fctx, videoEl, vw, vh, targetW, targetH, mirrored);
          fctx.save();
          fctx.globalCompositeOperation = 'destination-in';
          fctx.imageSmoothingEnabled = true;
          fctx.imageSmoothingQuality = 'high';
          fctx.drawImage(maskCanvas, 0, 0, targetW, targetH);
          fctx.restore();
          ctx.drawImage(fgCanvas, 0, 0);
        }
      }
    }

    // 3. Optional studio beauty soft-light luminescence
    if (beautyEnabled && beautyCanvas) {
      const bctx = beautyCanvas.getContext('2d');
      if (bctx) {
        bctx.imageSmoothingEnabled = true;
        bctx.drawImage(stageCanvasEl, 0, 0, beautyCanvas.width, beautyCanvas.height);
        ctx.save();
        ctx.globalCompositeOperation = 'screen';
        ctx.globalAlpha = 0.14;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = 'high';
        ctx.drawImage(beautyCanvas, 0, 0, targetW, targetH);
        ctx.globalCompositeOperation = 'soft-light';
        ctx.globalAlpha = 0.16;
        ctx.fillStyle = '#ffe4d6';
        ctx.fillRect(0, 0, targetW, targetH);
        ctx.restore();
      }
    }
  }

  function startRenderLoop(): void {
    if (!renderRafId && !bubbleDisposed) {
      renderRafId = requestAnimationFrame(renderCompositeFrame);
    }
  }

  function stopRenderLoop(): void {
    if (renderRafId) {
      cancelAnimationFrame(renderRafId);
      renderRafId = 0;
    }
  }

  function pickRecorderMimeType(): string {
    if (typeof MediaRecorder === 'undefined') return '';
    const candidates = [
      'video/webm;codecs=vp9',
      'video/webm;codecs=vp8',
      'video/webm',
    ];
    for (const mime of candidates) {
      if (typeof MediaRecorder.isTypeSupported !== 'function' || MediaRecorder.isTypeSupported(mime)) {
        return mime;
      }
    }
    return '';
  }

  function blobToDataUrl(blob: Blob): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === 'string') resolve(reader.result);
        else reject(new Error('编码摄像头画中画数据失败'));
      };
      reader.onerror = () => reject(reader.error ?? new Error('读取摄像头录制流失败'));
      reader.readAsDataURL(blob);
    });
  }

  function startPipSidecarRecording(videoPath: string, startedAt?: number): void {
    if (
      pipRecorder ||
      !stageCanvasEl ||
      typeof MediaRecorder === 'undefined' ||
      typeof stageCanvasEl.captureStream !== 'function'
    ) {
      return;
    }
    try {
      const stream = stageCanvasEl.captureStream(24);
      const mimeType = pickRecorderMimeType();
      const rec = mimeType
        ? new MediaRecorder(stream, { mimeType, videoBitsPerSecond: 2_200_000 })
        : new MediaRecorder(stream, { videoBitsPerSecond: 2_200_000 });
      pipChunks = [];
      pipTargetVideoPath = videoPath || pipTargetVideoPath;
      pipStartedAtMs = startedAt && startedAt > 0 ? startedAt : Date.now();
      rec.ondataavailable = (ev) => {
        if (ev.data && ev.data.size > 0) {
          pipChunks.push(ev.data);
        }
      };
      rec.start(400);
      pipRecorder = rec;
      pipRecordingActive = true;
      pipRecordingPaused = false;
    } catch {
      pipRecorder = null;
      pipRecordingActive = false;
    }
  }

  async function stopPipSidecarRecording(canceled: boolean, targetVideoPath?: string): Promise<void> {
    const rec = pipRecorder;
    pipRecorder = null;
    pipRecordingActive = false;
    pipRecordingPaused = false;
    if (!rec) return;

    const finalPath = targetVideoPath || pipTargetVideoPath;
    const elapsedMs = Math.max(500, Date.now() - (pipStartedAtMs || Date.now()));
    const snapshotCorner = config.corner;
    const snapshotScale =
      config.size === 'large' ? 1.25 : config.size === 'small' ? 0.8 : 1.0;
    const snapshotShape = visualShape;
    const snapshotMirrored = config.mirrored;
    const snapshotBokeh = bokehMode;
    const snapshotBeauty = beautyEnabled;

    const blob = await new Promise<Blob | null>((resolve) => {
      rec.onstop = () => {
        const out = pipChunks.length > 0 ? new Blob(pipChunks, { type: 'video/webm' }) : null;
        pipChunks = [];
        resolve(out);
      };
      try {
        if (rec.state !== 'inactive') {
          rec.stop();
        } else {
          const out = pipChunks.length > 0 ? new Blob(pipChunks, { type: 'video/webm' }) : null;
          pipChunks = [];
          resolve(out);
        }
      } catch {
        pipChunks = [];
        resolve(null);
      }
    });

    if (canceled || !blob || blob.size < 256) {
      return;
    }
    try {
      const dataUrl = await blobToDataUrl(blob);
      await saveCameraPipSidecar({
        videoPath: finalPath || null,
        webmBase64: dataUrl,
        corner: snapshotCorner,
        scale: snapshotScale,
        shape: snapshotShape,
        mirrored: snapshotMirrored,
        bokehMode: snapshotBokeh,
        beautyEnabled: snapshotBeauty,
        durationMs: elapsedMs,
      });
    } catch {
      // Non-fatal sidecar save failure
    }
  }

  function handlePipRecordingSync(payload: CameraPipRecordingSyncPayload): void {
    if (!payload) return;
    if (payload.videoPath) {
      pipTargetVideoPath = payload.videoPath;
    }
    if (payload.active && !payload.canceled) {
      if (!pipRecorder) {
        startPipSidecarRecording(payload.videoPath, payload.startedAt);
      } else if (payload.paused && pipRecorder.state === 'recording') {
        try {
          pipRecorder.pause();
          pipRecordingPaused = true;
        } catch {
          // ignore
        }
      } else if (!payload.paused && pipRecorder.state === 'paused') {
        try {
          pipRecorder.resume();
          pipRecordingPaused = false;
        } catch {
          // ignore
        }
      }
    } else if (pipRecorder) {
      void stopPipSidecarRecording(Boolean(payload.canceled), payload.videoPath);
    }
  }

  function stopStream(): void {
    cameraReqSeq += 1;
    if (activeStream) {
      for (const track of activeStream.getTracks()) {
        track.stop();
      }
      activeStream = null;
    }
    if (videoEl) {
      videoEl.srcObject = null;
    }
  }

  async function startCamera(deviceId?: string | null): Promise<void> {
    loadingCam = true;
    streamError = '';
    stopStream();
    const seq = ++cameraReqSeq;
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      loadingCam = false;
      streamError = '当前环境未检测到可用摄像头接口';
      return;
    }
    try {
      const constraints: MediaStreamConstraints = {
        video: deviceId
          ? { deviceId: { exact: deviceId }, width: { ideal: 1280 }, height: { ideal: 720 } }
          : { width: { ideal: 1280 }, height: { ideal: 720 }, facingMode: 'user' },
        audio: false,
      };
      const stream = await navigator.mediaDevices.getUserMedia(constraints);
      if (bubbleDisposed || seq !== cameraReqSeq) {
        for (const track of stream.getTracks()) {
          track.stop();
        }
        return;
      }
      activeStream = stream;
      temporalMatte.fill(0);
      if (videoEl) {
        videoEl.srcObject = stream;
        await videoEl.play().catch(() => {});
      }
      startRenderLoop();
      const all = await navigator.mediaDevices.enumerateDevices().catch(() => []);
      if (!bubbleDisposed && seq === cameraReqSeq) {
        devices = all.filter((d) => d.kind === 'videoinput');
      }
    } catch (err) {
      if (bubbleDisposed || seq !== cameraReqSeq) return;
      const msg = err instanceof Error ? err.message : String(err);
      streamError = msg.includes('NotAllowed') || msg.includes('Permission')
        ? '未授予摄像头访问权限'
        : '未检测到摄像头设备或被其他软件占用';
    } finally {
      if (!bubbleDisposed && seq === cameraReqSeq) {
        loadingCam = false;
      }
    }
  }

  async function patchConfig(partial: Partial<CameraBubbleConfig>): Promise<void> {
    const prevDev = config.deviceId ?? null;
    const next: CameraBubbleConfig = {
      ...config,
      ...partial,
      enabled: true,
    };
    config = next;
    try {
      config = await updateCameraBubble(next);
    } catch {
      // Keep local preview state responsive
    }
    if ((next.deviceId ?? null) !== prevDev) {
      await startCamera(next.deviceId);
    }
  }

  function cycleShape(): void {
    const order: CameraPipVisualShape[] = ['circle', 'superellipse', 'portrait'];
    const idx = order.indexOf(visualShape);
    const nextVisual = order[(idx + 1) % order.length];
    visualShape = nextVisual;
    const mappedShape: CameraBubbleShape =
      nextVisual === 'circle' ? 'circle' : nextVisual === 'superellipse' ? 'rounded' : 'wide';
    void patchConfig({ shape: mappedShape });
  }

  function cycleBokehMode(): void {
    const order: CameraBokehMode[] = ['bokeh', 'studio_dark', 'studio_aurora', 'off'];
    const idx = order.indexOf(bokehMode);
    bokehMode = order[(idx + 1) % order.length];
  }

  function cycleSize(): void {
    const order: CameraBubbleSize[] = ['small', 'medium', 'large'];
    const idx = order.indexOf(config.size);
    void patchConfig({ size: order[(idx + 1) % order.length] });
  }

  function cycleCorner(): void {
    const order: CameraBubbleCorner[] = ['bottom_left', 'bottom_right', 'top_right', 'top_left'];
    const idx = order.indexOf(config.corner);
    void patchConfig({ corner: order[(idx + 1) % order.length] });
  }

  function cycleDevice(): void {
    if (devices.length <= 1) return;
    const curIdx = devices.findIndex((d) => d.deviceId === (config.deviceId ?? ''));
    const nextDev = devices[(curIdx + 1) % devices.length];
    void patchConfig({ deviceId: nextDev?.deviceId ?? null });
  }

  async function handleClose(): Promise<void> {
    if (pipRecorder) {
      await stopPipSidecarRecording(false);
    }
    stopRenderLoop();
    stopStream();
    await closeCameraBubble();
  }

  onMount(() => {
    let disposed = false;
    bubbleDisposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenPipSync: (() => void) | null = null;

    void (async () => {
      // Subscribe BEFORE awaiting getCameraBubbleConfig/startCamera (which can pause on an OS
      // permission prompt) so close/reconfigure events never get missed during initialization.
      const fn = await subscribeEvent<CameraBubbleConfig>('camera-bubble-updated', (next) => {
        if (disposed || !next) return;
        const devChanged = (next.deviceId ?? null) !== (config.deviceId ?? null);
        const wasEnabled = config.enabled;
        config = next;
        syncVisualShapeFromConfig(next.shape);
        if (!next.enabled) {
          stopStream();
        } else if (!wasEnabled || devChanged || !activeStream) {
          void startCamera(next.deviceId);
        }
      });
      const fnSync = await subscribeEvent<CameraPipRecordingSyncPayload>(
        'camera-pip-recording-sync',
        (payload) => {
          if (!disposed && payload) {
            handlePipRecordingSync(payload);
          }
        }
      );
      if (disposed) {
        fn();
        fnSync();
        return;
      }
      unlisten = fn;
      unlistenPipSync = fnSync;

      try {
        const cfg = await getCameraBubbleConfig();
        if (!disposed) {
          config = cfg;
          syncVisualShapeFromConfig(cfg.shape);
        }
      } catch {
        // Default config
      }
      if (!disposed && config.enabled) {
        await startCamera(config.deviceId);
        const recState = await getRecordingState().catch(() => null);
        if (
          !disposed &&
          recState &&
          (recState.status === 'recording' || recState.status === 'paused')
        ) {
          startPipSidecarRecording(
            recState.outputFilePath,
            recState.startedAt > 0 ? recState.startedAt : Date.now() - recState.elapsedSec * 1000
          );
        }
      }
    })();

    return () => {
      disposed = true;
      bubbleDisposed = true;
      if (pipRecorder) {
        void stopPipSidecarRecording(false);
      }
      stopRenderLoop();
      stopStream();
      if (unlisten) unlisten();
      if (unlistenPipSync) unlistenPipSync();
    };
  });

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleClose();
    }
  }

  const shapeLabel = $derived(
    visualShape === 'circle'
      ? '圆形'
      : visualShape === 'superellipse'
        ? '超椭圆圆角'
        : '竖屏半身'
  );
  const bokehLabel = $derived(
    bokehMode === 'bokeh'
      ? '人像虚化'
      : bokehMode === 'studio_dark'
        ? '暗调影棚'
        : bokehMode === 'studio_aurora'
          ? '极光演播'
          : '原画背景'
  );
  const sizeLabel = $derived(
    config.size === 'small' ? '小' : config.size === 'large' ? '大' : '中'
  );
</script>

<svelte:window onkeydown={handleWindowKeyDown} oncontextmenu={(e) => e.preventDefault()} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="bubble-shell"
  class:shape-circle={visualShape === 'circle'}
  class:shape-superellipse={visualShape === 'superellipse'}
  class:shape-portrait={visualShape === 'portrait'}
  role="region"
  aria-label="摄像头画中画悬浮窗"
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
  onmousedown={startWindowDragFromEvent}
>
  <div class="video-frame">
    <!-- Hidden raw webcam decode feed driving real-time portrait bokeh/cutout canvas -->
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={videoEl}
      class="cam-video-src"
      autoplay
      playsinline
      muted
    ></video>

    <canvas
      bind:this={stageCanvasEl}
      class="cam-stage-canvas"
      aria-label="摄像头实时人像虚化与美颜画布"
    ></canvas>

    {#if loadingCam}
      <div class="cam-fallback">
        <Icon name="loader" size={22} />
        <span>正在打开摄像头…</span>
      </div>
    {:else if streamError}
      <div class="cam-fallback">
        <Icon name="camera" size={22} />
        <span>{streamError}</span>
        <button
          type="button"
          class="retry-btn"
          aria-label="重新尝试打开摄像头"
          onmousedown={(e) => e.stopPropagation()}
          onclick={() => void startCamera(config.deviceId)}
        >
          重试
        </button>
      </div>
    {/if}

    {#if pipRecordingActive}
      <span class="pip-rec-badge" title="正在同步录制独立摄像头画中画轨道，录屏结束后可在演播室自由调位置与分段隐藏">
        <span class="rec-dot" class:paused={pipRecordingPaused}></span>
        <span>{pipRecordingPaused ? '画中画已暂停' : '画中画轨同步'}</span>
      </span>
    {:else if config.excludeFromCapture}
      <span class="stealth-badge" title="当前摄像头仅自己可见，独立画中画轨可在演播室后期合成">隐形轨</span>
    {/if}
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="hover-bar"
    class:visible={hovered || Boolean(streamError)}
    role="group"
    aria-label="摄像头画中画控制栏"
    onmousedown={(e) => e.stopPropagation()}
  >
    <button
      type="button"
      class="mini-btn"
      title={`切换画面形状：圆形 / 超椭圆圆角 / 竖屏半身（当前：${shapeLabel}）`}
      aria-label={`切换摄像头形状，当前为${shapeLabel}`}
      onclick={cycleShape}
    >
      {shapeLabel}
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={bokehMode !== 'off'}
      title={`切换人像背景虚化或虚拟演播厅衬底（当前：${bokehLabel}）`}
      aria-label={`切换人像背景效果，当前为${bokehLabel}`}
      onclick={cycleBokehMode}
    >
      {bokehLabel}
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={beautyEnabled}
      aria-pressed={beautyEnabled}
      title="开关人像柔光美颜补光"
      aria-label={beautyEnabled ? '关闭柔光美颜' : '开启柔光美颜'}
      onclick={() => (beautyEnabled = !beautyEnabled)}
    >
      柔光
    </button>
    <button
      type="button"
      class="mini-btn"
      title={`切换尺寸（当前：${sizeLabel}）`}
      aria-label={`切换摄像头尺寸，当前为${sizeLabel}`}
      onclick={cycleSize}
    >
      {sizeLabel}
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={config.mirrored}
      title="水平镜像翻转画面"
      aria-label={config.mirrored ? '关闭摄像头镜像翻转' : '开启摄像头镜像翻转'}
      onclick={() => void patchConfig({ mirrored: !config.mirrored })}
    >
      镜像
    </button>
    <button
      type="button"
      class="mini-btn"
      title="切换停靠角落"
      aria-label="切换摄像头停靠角落"
      onclick={cycleCorner}
    >
      贴角
    </button>
    <button
      type="button"
      class="mini-btn"
      class:active={config.excludeFromCapture}
      title={config.excludeFromCapture ? '当前不录进视频，点击改为随画面一起录制' : '当前会录进视频，点击设为仅自己可见'}
      aria-label={config.excludeFromCapture ? '允许摄像头录进视频' : '隐藏摄像头不录进视频'}
      onclick={() => void patchConfig({ excludeFromCapture: !config.excludeFromCapture })}
    >
      <Icon name={config.excludeFromCapture ? 'eye-off' : 'eye'} size={11} />
    </button>
    {#if devices.length > 1}
      <button
        type="button"
        class="mini-btn"
        title="切换摄像头设备"
        aria-label="切换摄像头设备"
        onclick={cycleDevice}
      >
        <Icon name="refresh" size={11} />
      </button>
    {/if}
    <button
      type="button"
      class="mini-btn danger"
      title="关闭摄像头画中画"
      aria-label="关闭摄像头画中画"
      onclick={() => void handleClose()}
    >
      <Icon name="x" size={11} />
    </button>
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    overflow: hidden;
    background: #0f172a;
  }

  .bubble-shell {
    position: relative;
    width: 100%;
    height: 100%;
    padding: 6px;
    box-sizing: border-box;
    background: radial-gradient(circle at 30% 20%, #1e293b 0%, #0f172a 100%);
    cursor: grab;
    user-select: none;
  }

  .video-frame {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #020617;
    border: 2px solid rgba(255, 255, 255, 0.22);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
    box-sizing: border-box;
  }

  .shape-circle .video-frame {
    border-radius: 9999px;
  }

  .shape-superellipse .video-frame {
    border-radius: 30% / 30%;
  }

  .shape-portrait {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .shape-portrait .video-frame {
    width: 82%;
    height: 98%;
    border-radius: 22px;
  }

  .cam-video-src {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .cam-stage-canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .pip-rec-badge {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.84);
    border: 1px solid rgba(248, 113, 113, 0.5);
    color: #fecaca;
    font-size: 9.5px;
    font-weight: 700;
    white-space: nowrap;
    pointer-events: none;
  }

  .rec-dot {
    width: 6px;
    height: 6px;
    border-radius: 99px;
    background: #ef4444;
  }

  .rec-dot.paused {
    background: #f59e0b;
  }

  .cam-fallback {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 12px;
    text-align: center;
    color: #cbd5e1;
    font-size: 11px;
    background: rgba(15, 23, 42, 0.9);
  }

  .retry-btn {
    padding: 3px 10px;
    border-radius: 99px;
    border: 1px solid rgba(148, 163, 184, 0.4);
    background: rgba(59, 130, 246, 0.35);
    color: #fff;
    font-size: 11px;
    cursor: pointer;
  }

  .stealth-badge {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    padding: 1px 7px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.8);
    border: 1px solid rgba(148, 163, 184, 0.35);
    color: #94a3b8;
    font-size: 10px;
    font-weight: 600;
  }

  .hover-bar {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 3px;
    padding: 4px 5px;
    border-radius: 99px;
    background: rgba(15, 23, 42, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.16);
    opacity: 0;
    pointer-events: none;
    transition: opacity 140ms ease;
  }

  .hover-bar.visible,
  .bubble-shell:focus-within .hover-bar {
    opacity: 1;
    pointer-events: auto;
  }

  .mini-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 20px;
    padding: 0 6px;
    border-radius: 99px;
    border: none;
    background: rgba(255, 255, 255, 0.12);
    color: #f8fafc;
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
  }

  .mini-btn:hover {
    background: rgba(255, 255, 255, 0.25);
  }

  .mini-btn.active {
    background: #2563eb;
    color: #fff;
  }

  .mini-btn.danger {
    background: rgba(239, 68, 68, 0.35);
    color: #fecaca;
  }

  .mini-btn.danger:hover {
    background: #dc2626;
    color: #fff;
  }
</style>
