/**
 * 瞬贴 PinShot Desktop — Portrait Beauty, Spot Blemish Heal & ID-Photo Attire Engine
 *
 * Pure client-side pixel & vector algorithms:
 * - YCbCr skin-tone segmentation with smooth soft mask
 * - Edge-preserving surface blur (preserves hair, eyes, eyebrows & edges while smoothing skin)
 * - Highlight-safe skin brightening, rosy warmth & subtle eye clarity
 * - Perimeter-interpolated circular blemish spot healer
 * - Symmetrical vector ID-photo formal attire overlays
 */

export type IdPhotoOutfitPreset = 'none' | 'suit_dark' | 'shirt_white' | 'blazer_navy';

export interface PortraitBeautyConfig {
  smooth: number; // 0..100
  whiten: number; // 0..100
  rosy: number; // 0..100
  eyeBrighten: number; // 0..100
  outfitPreset: IdPhotoOutfitPreset;
}

export interface SpotHealStroke {
  x: number;
  y: number;
  radius: number;
}

export interface IdPhotoOutfitOption {
  id: IdPhotoOutfitPreset;
  label: string;
  desc: string;
  swatch: string;
}

export const ID_PHOTO_OUTFIT_OPTIONS: readonly IdPhotoOutfitOption[] = [
  { id: 'none', label: '不换装', desc: '保持原人像服装', swatch: 'transparent' },
  { id: 'suit_dark', label: '深色正装西服', desc: '商务白衬衫搭配经典领带', swatch: '#1E2430' },
  { id: 'shirt_white', label: '清爽白衬衫', desc: '简洁立领通勤衬衣', swatch: '#F8FAFC' },
  { id: 'blazer_navy', label: '藏青职业西装', desc: '干练优雅职业小西装', swatch: '#172B4D' },
];

export function createDefaultPortraitBeautyConfig(): PortraitBeautyConfig {
  return {
    smooth: 0,
    whiten: 0,
    rosy: 0,
    eyeBrighten: 0,
    outfitPreset: 'none',
  };
}

function clampByte(v: number): number {
  if (v <= 0) return 0;
  if (v >= 255) return 255;
  return Math.round(v);
}

function clamp01(v: number): number {
  if (v <= 0) return 0;
  if (v >= 1) return 1;
  return v;
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  if (edge1 <= edge0) return x >= edge1 ? 1 : 0;
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

/**
 * Computes YCbCr skin-tone membership in `[0, 1]` using the canonical `77 <= Cb <= 127`
 * and `133 <= Cr <= 173` chroma window with smooth 5-unit boundary feathering so non-skin
 * backgrounds (blue/red/white backdrops, dark clothing) stay strictly `0`.
 */
export function computeSkinMaskWeight(r: number, g: number, b: number): number {
  const y = 0.299 * r + 0.587 * g + 0.114 * b;
  if (y < 32) return 0;
  const cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b;
  const cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b;

  if (cb < 77 || cb > 127 || cr < 133 || cr > 173) {
    return 0;
  }

  const cbEdge = Math.min(smoothstep(77, 83, cb), 1 - smoothstep(121, 127, cb));
  const crEdge = Math.min(smoothstep(133, 139, cr), 1 - smoothstep(167, 173, cr));
  const lumGate = smoothstep(32, 52, y);
  return clamp01(cbEdge * crEdge * lumGate);
}

/** Strict boolean YCbCr skin-tone predicate (`77 <= Cb <= 127 && 133 <= Cr <= 173`). */
export function isSkinTonePixel(r: number, g: number, b: number): boolean {
  return computeSkinMaskWeight(r, g, b) > 0;
}

/**
 * Applies edge-preserving skin smoothing, highlight-safe skin brightening, rosy warmth,
 * and subtle eye-zone clarity directly to an RGBA8 pixel buffer in place.
 * Non-skin pixels outside the YCbCr skin window are never modified.
 */
export function applyPortraitBeautyToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  cfg: PortraitBeautyConfig
): void {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) return;
  const smooth = clamp01((cfg.smooth || 0) / 100);
  const whiten = clamp01((cfg.whiten || 0) / 100);
  const rosy = clamp01((cfg.rosy || 0) / 100);
  const eyeBrighten = clamp01((cfg.eyeBrighten || 0) / 100);

  if (smooth <= 0 && whiten <= 0 && rosy <= 0 && eyeBrighten <= 0) {
    return;
  }

  const pxCount = width * height;
  const src = new Uint8ClampedArray(rgba.subarray(0, pxCount * 4));
  const skinMask = new Float32Array(pxCount);
  let hasSkin = false;

  for (let i = 0; i < pxCount; i++) {
    const o = i * 4;
    if (src[o + 3] === 0) continue;
    const w = computeSkinMaskWeight(src[o], src[o + 1], src[o + 2]);
    skinMask[i] = w;
    if (w > 0) hasSkin = true;
  }

  if (!hasSkin) return;

  // Radius scales smoothly from 2..4 px while preserving edges via color-range sigma
  const radius = smooth > 0 ? Math.max(2, Math.min(4, Math.round(1.5 + smooth * 2.5))) : 0;
  const step = radius >= 4 ? 2 : 1;
  const rangeSigma = 18 + smooth * 22;
  const invTwoSigmaSq = 1 / (2 * rangeSigma * rangeSigma);

  for (let y = 0; y < height; y++) {
    const rowOff = y * width;
    for (let x = 0; x < width; x++) {
      const idx = rowOff + x;
      const o = idx * 4;
      if (src[o + 3] === 0) continue;

      const skinW = skinMask[idx];
      if (skinW <= 0) {
        // Optional subtle eye specular & dark-iris clarity ONLY when tightly surrounded by skin pixels
        if (eyeBrighten > 0 && x >= 2 && y >= 2 && x + 2 < width && y + 2 < height) {
          const nearSkin =
            skinMask[idx - 2] +
            skinMask[idx + 2] +
            skinMask[idx - width * 2] +
            skinMask[idx + width * 2];
          if (nearSkin >= 1.6) {
            const cr = src[o];
            const cg = src[o + 1];
            const cb = src[o + 2];
            const luma = 0.299 * cr + 0.587 * cg + 0.114 * cb;
            // Brighten sclera/specular highlights and gently deepen dark iris contrast
            const boost = luma > 135 ? eyeBrighten * 18 : luma < 75 ? -eyeBrighten * 8 : eyeBrighten * 6;
            rgba[o] = clampByte(cr + boost);
            rgba[o + 1] = clampByte(cg + boost);
            rgba[o + 2] = clampByte(cb + boost * 1.05);
          }
        }
        continue;
      }

      let r = src[o];
      let g = src[o + 1];
      let b = src[o + 2];

      // 1. Edge-preserving surface blur on skin pixels
      if (smooth > 0 && radius > 0) {
        let sumR = r;
        let sumG = g;
        let sumB = b;
        let wSum = 1;

        const yMin = Math.max(0, y - radius);
        const yMax = Math.min(height - 1, y + radius);
        const xMin = Math.max(0, x - radius);
        const xMax = Math.min(width - 1, x + radius);

        for (let ny = yMin; ny <= yMax; ny += step) {
          const nRow = ny * width;
          for (let nx = xMin; nx <= xMax; nx += step) {
            if (nx === x && ny === y) continue;
            const nIdx = nRow + nx;
            if (skinMask[nIdx] <= 0.05) continue;
            const no = nIdx * 4;
            const dr = src[no] - r;
            const dg = src[no + 1] - g;
            const db = src[no + 2] - b;
            const distColorSq = dr * dr + dg * dg + db * db;
            const rangeW = Math.exp(-distColorSq * invTwoSigmaSq);
            const wt = rangeW * skinMask[nIdx];
            if (wt > 0.01) {
              sumR += src[no] * wt;
              sumG += src[no + 1] * wt;
              sumB += src[no + 2] * wt;
              wSum += wt;
            }
          }
        }

        const blurR = sumR / wSum;
        const blurG = sumG / wSum;
        const blurB = sumB / wSum;
        const mix = smooth * 0.85 * skinW;
        r = r + (blurR - r) * mix;
        g = g + (blurG - g) * mix;
        b = b + (blurB - b) * mix;
      }

      // 2. Highlight-preserving gentle luminance lift (whiten)
      if (whiten > 0) {
        const lift = whiten * 0.26 * skinW;
        r = r + (255 - r) * lift;
        g = g + (255 - g) * lift * 0.98;
        b = b + (255 - b) * lift * 0.95;
      }

      // 3. Natural healthy rosy warmth on midtone skin
      if (rosy > 0) {
        const luma = 0.299 * r + 0.587 * g + 0.114 * b;
        const midFactor = 1 - Math.abs(luma - 155) / 155;
        const warm = rosy * skinW * Math.max(0.2, midFactor);
        r += warm * 16;
        g += warm * 2.5;
        b += warm * 4.5;
      }

      rgba[o] = clampByte(r);
      rgba[o + 1] = clampByte(g);
      rgba[o + 2] = clampByte(b);
    }
  }
}

/**
 * Clean circular perimeter-interpolated spot blemish healer.
 * Samples healthy pixels around a ring immediately outside `spot.radius` and fills the interior
 * via inverse-distance weighting with smooth radial boundary feathering.
 */
export function applySpotHealToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  spot: SpotHealStroke
): void {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) return;
  const cx = Math.round(spot.x);
  const cy = Math.round(spot.y);
  const radius = Math.max(2, Math.min(120, Math.round(spot.radius)));

  if (cx + radius < 0 || cy + radius < 0 || cx - radius >= width || cy - radius >= height) {
    return;
  }

  // Sample 24 clean perimeter anchor points just outside the blemish boundary
  const ringSamples: Array<{ x: number; y: number; r: number; g: number; b: number }> = [];
  const sampleRingR = radius + Math.max(2, Math.round(radius * 0.2));
  const ringCount = 24;
  for (let i = 0; i < ringCount; i++) {
    const angle = (i / ringCount) * Math.PI * 2;
    const sx = Math.max(0, Math.min(width - 1, Math.round(cx + Math.cos(angle) * sampleRingR)));
    const sy = Math.max(0, Math.min(height - 1, Math.round(cy + Math.sin(angle) * sampleRingR)));
    const off = (sy * width + sx) * 4;
    if (rgba[off + 3] > 0) {
      ringSamples.push({
        x: sx,
        y: sy,
        r: rgba[off],
        g: rgba[off + 1],
        b: rgba[off + 2],
      });
    }
  }
  if (ringSamples.length === 0) return;

  const yMin = Math.max(0, cy - radius);
  const yMax = Math.min(height - 1, cy + radius);
  const xMin = Math.max(0, cx - radius);
  const xMax = Math.min(width - 1, cx + radius);
  const rSq = radius * radius;

  for (let y = yMin; y <= yMax; y++) {
    const dy = y - cy;
    for (let x = xMin; x <= xMax; x++) {
      const dx = x - cx;
      const dSq = dx * dx + dy * dy;
      if (dSq > rSq) continue;

      const off = (y * width + x) * 4;
      if (rgba[off + 3] === 0) continue;

      let accR = 0;
      let accG = 0;
      let accB = 0;
      let accW = 0;
      for (const s of ringSamples) {
        const sdx = x - s.x;
        const sdy = y - s.y;
        const w = 1 / (sdx * sdx + sdy * sdy + 4);
        accR += s.r * w;
        accG += s.g * w;
        accB += s.b * w;
        accW += w;
      }

      const targetR = accR / accW;
      const targetG = accG / accW;
      const targetB = accB / accW;
      const normDist = Math.sqrt(dSq) / radius;
      const blend = 1 - smoothstep(0.68, 1.0, normDist);

      rgba[off] = clampByte(rgba[off] + (targetR - rgba[off]) * blend);
      rgba[off + 1] = clampByte(rgba[off + 1] + (targetG - rgba[off + 1]) * blend);
      rgba[off + 2] = clampByte(rgba[off + 2] + (targetB - rgba[off + 2]) * blend);
    }
  }
}

/**
 * Draws a clean symmetrical formal attire vector overlay aligned to the bottom shoulder/collar
 * region of an ID photo or portrait canvas.
 */
export function drawIdPhotoOutfitOverlay(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  outfit: PortraitBeautyConfig['outfitPreset']
): void {
  if (outfit === 'none' || width <= 0 || height <= 0) return;

  const cx = width * 0.5;
  const shoulderTopY = height * 0.72;
  const neckY = height * 0.67;
  const neckHalfW = width * 0.13;
  const shoulderHalfW = width * 0.48;

  ctx.save();
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';

  if (outfit === 'suit_dark') {
    // 1. Tailored charcoal-black suit shoulders & torso
    ctx.beginPath();
    ctx.moveTo(cx - shoulderHalfW, height);
    ctx.quadraticCurveTo(cx - shoulderHalfW * 0.94, shoulderTopY + height * 0.04, cx - neckHalfW * 1.15, shoulderTopY);
    ctx.lineTo(cx, height * 0.91);
    ctx.lineTo(cx + neckHalfW * 1.15, shoulderTopY);
    ctx.quadraticCurveTo(cx + shoulderHalfW * 0.94, shoulderTopY + height * 0.04, cx + shoulderHalfW, height);
    ctx.closePath();
    ctx.fillStyle = '#1E2430';
    ctx.fill();

    // 2. Crisp white inner dress shirt V-neck
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.05, neckY);
    ctx.lineTo(cx, height * 0.91);
    ctx.lineTo(cx + neckHalfW * 1.05, neckY);
    ctx.quadraticCurveTo(cx, neckY + height * 0.055, cx - neckHalfW * 1.05, neckY);
    ctx.closePath();
    ctx.fillStyle = '#F8FAFC';
    ctx.fill();

    // 3. Symmetrical shirt collar flaps
    ctx.fillStyle = '#E2E8F0';
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.05, neckY);
    ctx.lineTo(cx - neckHalfW * 0.22, neckY + height * 0.075);
    ctx.lineTo(cx - neckHalfW * 0.98, neckY + height * 0.095);
    ctx.closePath();
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(cx + neckHalfW * 1.05, neckY);
    ctx.lineTo(cx + neckHalfW * 0.22, neckY + height * 0.075);
    ctx.lineTo(cx + neckHalfW * 0.98, neckY + height * 0.095);
    ctx.closePath();
    ctx.fill();

    // 4. Classic navy-slate Windsor tie
    const knotY = neckY + height * 0.055;
    ctx.fillStyle = '#1D3557';
    ctx.beginPath();
    ctx.moveTo(cx - width * 0.032, knotY);
    ctx.lineTo(cx + width * 0.032, knotY);
    ctx.lineTo(cx + width * 0.022, knotY + height * 0.045);
    ctx.lineTo(cx - width * 0.022, knotY + height * 0.045);
    ctx.closePath();
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(cx - width * 0.021, knotY + height * 0.045);
    ctx.lineTo(cx + width * 0.021, knotY + height * 0.045);
    ctx.lineTo(cx + width * 0.045, height);
    ctx.lineTo(cx - width * 0.045, height);
    ctx.closePath();
    ctx.fill();

    // 5. Suit notched lapels
    ctx.fillStyle = '#2C3445';
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.15, shoulderTopY);
    ctx.lineTo(cx - neckHalfW * 1.65, shoulderTopY + height * 0.07);
    ctx.lineTo(cx - neckHalfW * 1.25, shoulderTopY + height * 0.11);
    ctx.lineTo(cx - neckHalfW * 1.55, shoulderTopY + height * 0.14);
    ctx.lineTo(cx, height * 0.92);
    ctx.closePath();
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(cx + neckHalfW * 1.15, shoulderTopY);
    ctx.lineTo(cx + neckHalfW * 1.65, shoulderTopY + height * 0.07);
    ctx.lineTo(cx + neckHalfW * 1.25, shoulderTopY + height * 0.11);
    ctx.lineTo(cx + neckHalfW * 1.55, shoulderTopY + height * 0.14);
    ctx.lineTo(cx, height * 0.92);
    ctx.closePath();
    ctx.fill();
  } else if (outfit === 'shirt_white') {
    // 1. Crisp white dress shirt torso
    ctx.beginPath();
    ctx.moveTo(cx - shoulderHalfW * 0.96, height);
    ctx.quadraticCurveTo(cx - shoulderHalfW * 0.9, shoulderTopY + height * 0.04, cx - neckHalfW * 1.05, neckY);
    ctx.quadraticCurveTo(cx, neckY + height * 0.06, cx + neckHalfW * 1.05, neckY);
    ctx.quadraticCurveTo(cx + shoulderHalfW * 0.9, shoulderTopY + height * 0.04, cx + shoulderHalfW * 0.96, height);
    ctx.closePath();
    ctx.fillStyle = '#F8FAFC';
    ctx.fill();
    ctx.strokeStyle = '#CBD5E1';
    ctx.lineWidth = Math.max(1.5, width * 0.004);
    ctx.stroke();

    // 2. Center button placket & top buttons
    const placketW = Math.max(4, width * 0.032);
    ctx.fillStyle = '#F1F5F9';
    ctx.fillRect(cx - placketW * 0.5, neckY + height * 0.06, placketW, height);
    ctx.strokeStyle = '#CBD5E1';
    ctx.lineWidth = Math.max(1, width * 0.0025);
    ctx.beginPath();
    ctx.moveTo(cx - placketW * 0.5, neckY + height * 0.06);
    ctx.lineTo(cx - placketW * 0.5, height);
    ctx.moveTo(cx + placketW * 0.5, neckY + height * 0.06);
    ctx.lineTo(cx + placketW * 0.5, height);
    ctx.stroke();

    ctx.fillStyle = '#94A3B8';
    for (const frac of [0.8, 0.9]) {
      ctx.beginPath();
      ctx.arc(cx, height * frac, Math.max(2, width * 0.009), 0, Math.PI * 2);
      ctx.fill();
    }

    // 3. Pointed symmetrical collar flaps
    ctx.fillStyle = '#FFFFFF';
    ctx.strokeStyle = '#CBD5E1';
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.08, neckY);
    ctx.lineTo(cx - neckHalfW * 0.14, neckY + height * 0.07);
    ctx.lineTo(cx - neckHalfW * 1.25, neckY + height * 0.11);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    ctx.beginPath();
    ctx.moveTo(cx + neckHalfW * 1.08, neckY);
    ctx.lineTo(cx + neckHalfW * 0.14, neckY + height * 0.07);
    ctx.lineTo(cx + neckHalfW * 1.25, neckY + height * 0.11);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  } else if (outfit === 'blazer_navy') {
    // 1. Clean ivory inner blouse round-neck
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.25, shoulderTopY);
    ctx.quadraticCurveTo(cx, shoulderTopY + height * 0.075, cx + neckHalfW * 1.25, shoulderTopY);
    ctx.lineTo(cx + neckHalfW * 1.3, height);
    ctx.lineTo(cx - neckHalfW * 1.3, height);
    ctx.closePath();
    ctx.fillStyle = '#F8FAFC';
    ctx.fill();

    // 2. Deep-navy tailored blazer jacket
    ctx.beginPath();
    ctx.moveTo(cx - shoulderHalfW, height);
    ctx.quadraticCurveTo(cx - shoulderHalfW * 0.92, shoulderTopY + height * 0.035, cx - neckHalfW * 1.12, shoulderTopY);
    ctx.lineTo(cx - neckHalfW * 0.35, height);
    ctx.closePath();
    ctx.fillStyle = '#172B4D';
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(cx + shoulderHalfW, height);
    ctx.quadraticCurveTo(cx + shoulderHalfW * 0.92, shoulderTopY + height * 0.035, cx + neckHalfW * 1.12, shoulderTopY);
    ctx.lineTo(cx + neckHalfW * 0.35, height);
    ctx.closePath();
    ctx.fillStyle = '#172B4D';
    ctx.fill();

    // 3. Satin-sheen symmetrical lapels
    ctx.fillStyle = '#243E6B';
    ctx.beginPath();
    ctx.moveTo(cx - neckHalfW * 1.12, shoulderTopY);
    ctx.lineTo(cx - neckHalfW * 1.65, shoulderTopY + height * 0.085);
    ctx.lineTo(cx - neckHalfW * 1.32, shoulderTopY + height * 0.12);
    ctx.lineTo(cx - neckHalfW * 0.45, height);
    ctx.lineTo(cx - neckHalfW * 0.35, height);
    ctx.closePath();
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(cx + neckHalfW * 1.12, shoulderTopY);
    ctx.lineTo(cx + neckHalfW * 1.65, shoulderTopY + height * 0.085);
    ctx.lineTo(cx + neckHalfW * 1.32, shoulderTopY + height * 0.12);
    ctx.lineTo(cx + neckHalfW * 0.45, height);
    ctx.lineTo(cx + neckHalfW * 0.35, height);
    ctx.closePath();
    ctx.fill();
  }

  ctx.restore();
}
