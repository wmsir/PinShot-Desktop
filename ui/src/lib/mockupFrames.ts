/**
 * 高清矢量截图样机与窗口外壳渲染引擎（零外部图片资源、任意高分屏无损缩放）
 * 支持 8 款桌面窗口 / 浏览器 / 旗舰手机 / 笔记本 / 平板 / 悬浮磨砂玻璃外壳 + 无外壳直出，
 * 支持自定义窗口标题栏或网址文本、投影强度、外边距留白与渐变衬底。
 */

export type MockupFrameId =
  | 'none'
  | 'macos_window_light'
  | 'macos_window_dark'
  | 'win11_mica'
  | 'minimal_browser'
  | 'flagship_phone'
  | 'ultrabook_laptop'
  | 'ipad_tablet'
  | 'floating_glass';

export type MockupBackdropStyle =
  | 'transparent'
  | 'gradient_ocean'
  | 'gradient_aurora'
  | 'gradient_warm'
  | 'solid_dark'
  | 'solid_light';

export interface MockupFrameConfig {
  frameId: MockupFrameId;
  titleText: string;
  shadowStrength: number;
  paddingPx: number;
  backdropStyle: MockupBackdropStyle;
}

export interface MockupFramePreset {
  id: MockupFrameId;
  name: string;
  badge: string;
  defaultTitle: string;
  isUrlTitle: boolean;
}

export interface MockupLayoutMetrics {
  totalWidth: number;
  totalHeight: number;
  frameX: number;
  frameY: number;
  frameWidth: number;
  frameHeight: number;
  contentX: number;
  contentY: number;
  contentWidth: number;
  contentHeight: number;
  outerRadius: number;
  contentRadius: number;
  topBarHeight: number;
  bottomDeckHeight: number;
}

export const MOCKUP_FRAME_PRESETS: readonly MockupFramePreset[] = [
  {
    id: 'none',
    name: '无外壳',
    badge: '原图',
    defaultTitle: '',
    isUrlTitle: false,
  },
  {
    id: 'macos_window_light',
    name: '经典浅色窗口',
    badge: '桌面',
    defaultTitle: '瞬贴高清标注预览',
    isUrlTitle: false,
  },
  {
    id: 'macos_window_dark',
    name: '曜石深色窗口',
    badge: '桌面',
    defaultTitle: '瞬贴高清标注预览',
    isUrlTitle: false,
  },
  {
    id: 'win11_mica',
    name: '现代云母窗口',
    badge: '桌面',
    defaultTitle: '产品方案评审稿',
    isUrlTitle: false,
  },
  {
    id: 'minimal_browser',
    name: '极简浏览器框',
    badge: '网页',
    defaultTitle: 'https://fwpt.cn/workspace',
    isUrlTitle: true,
  },
  {
    id: 'flagship_phone',
    name: '全面屏旗舰手机',
    badge: '移动',
    defaultTitle: '09:41',
    isUrlTitle: false,
  },
  {
    id: 'ultrabook_laptop',
    name: '超薄笔记本电脑',
    badge: '设备',
    defaultTitle: '产品演示画布',
    isUrlTitle: false,
  },
  {
    id: 'ipad_tablet',
    name: '窄边触控平板',
    badge: '设备',
    defaultTitle: '',
    isUrlTitle: false,
  },
  {
    id: 'floating_glass',
    name: '悬浮磨砂玻璃卡',
    badge: '海报',
    defaultTitle: '瞬贴精选展示',
    isUrlTitle: false,
  },
];

export const MOCKUP_BACKDROP_OPTIONS: ReadonlyArray<{
  id: MockupBackdropStyle;
  label: string;
  previewCss: string;
}> = [
  {
    id: 'transparent',
    label: '透明底',
    previewCss: 'repeating-conic-gradient(#cbd5e1 0% 25%, #f8fafc 0% 50%) 50% / 12px 12px',
  },
  {
    id: 'gradient_ocean',
    label: '深海蓝青',
    previewCss: 'linear-gradient(135deg, #1e3a8a 0%, #0ea5e9 100%)',
  },
  {
    id: 'gradient_aurora',
    label: '极光紫蓝',
    previewCss: 'linear-gradient(135deg, #4f46e5 0%, #a855f7 52%, #ec4899 100%)',
  },
  {
    id: 'gradient_warm',
    label: '暖阳琥珀',
    previewCss: 'linear-gradient(135deg, #f97316 0%, #fb7185 100%)',
  },
  {
    id: 'solid_dark',
    label: '暗夜纯黑',
    previewCss: '#0f172a',
  },
  {
    id: 'solid_light',
    label: '柔和云白',
    previewCss: '#f1f5f9',
  },
];

export function createDefaultMockupFrameConfig(): MockupFrameConfig {
  return {
    frameId: 'none',
    titleText: '瞬贴高清标注预览',
    shadowStrength: 0.55,
    paddingPx: 52,
    backdropStyle: 'gradient_ocean',
  };
}

function clampNum(val: number, min: number, max: number): number {
  if (!Number.isFinite(val)) return min;
  return Math.max(min, Math.min(max, val));
}

function traceRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  rTopLeft: number,
  rTopRight = rTopLeft,
  rBottomRight = rTopLeft,
  rBottomLeft = rTopLeft
): void {
  const maxR = Math.max(0, Math.min(w / 2, h / 2));
  const tl = clampNum(rTopLeft, 0, maxR);
  const tr = clampNum(rTopRight, 0, maxR);
  const br = clampNum(rBottomRight, 0, maxR);
  const bl = clampNum(rBottomLeft, 0, maxR);

  ctx.beginPath();
  ctx.moveTo(x + tl, y);
  ctx.lineTo(x + w - tr, y);
  if (tr > 0) ctx.quadraticCurveTo(x + w, y, x + w, y + tr);
  ctx.lineTo(x + w, y + h - br);
  if (br > 0) ctx.quadraticCurveTo(x + w, y + h, x + w - br, y + h);
  ctx.lineTo(x + bl, y + h);
  if (bl > 0) ctx.quadraticCurveTo(x, y + h, x, y + h - bl);
  ctx.lineTo(x, y + tl);
  if (tl > 0) ctx.quadraticCurveTo(x, y, x + tl, y);
  ctx.closePath();
}

export function computeMockupLayout(
  rawContentW: number,
  rawContentH: number,
  config: MockupFrameConfig
): MockupLayoutMetrics {
  const cw = Math.max(1, Math.round(rawContentW));
  const ch = Math.max(1, Math.round(rawContentH));

  if (config.frameId === 'none') {
    return {
      totalWidth: cw,
      totalHeight: ch,
      frameX: 0,
      frameY: 0,
      frameWidth: cw,
      frameHeight: ch,
      contentX: 0,
      contentY: 0,
      contentWidth: cw,
      contentHeight: ch,
      outerRadius: 0,
      contentRadius: 0,
      topBarHeight: 0,
      bottomDeckHeight: 0,
    };
  }

  const refEdge = clampNum(Math.min(cw, ch), 240, 1600);
  const uiScale = clampNum(refEdge / 720, 0.78, 1.85);
  const shadowAllowance = Math.round(clampNum(config.shadowStrength, 0, 1) * 34 * uiScale);
  const pad = Math.max(shadowAllowance, Math.round(clampNum(config.paddingPx, 0, 220)));

  let bezelLeft = 0;
  let bezelRight = 0;
  let bezelTop = 0;
  let bezelBottom = 0;
  let topBarHeight = 0;
  let bottomDeckHeight = 0;
  let outerRadius = Math.round(14 * uiScale);
  let contentRadius = 0;
  let laptopBaseExtraX = 0;

  switch (config.frameId) {
    case 'macos_window_light':
    case 'macos_window_dark': {
      topBarHeight = Math.round(38 * uiScale);
      bezelTop = topBarHeight;
      outerRadius = Math.round(13 * uiScale);
      contentRadius = 0;
      break;
    }
    case 'win11_mica': {
      topBarHeight = Math.round(36 * uiScale);
      bezelTop = topBarHeight;
      outerRadius = Math.round(10 * uiScale);
      contentRadius = 0;
      break;
    }
    case 'minimal_browser': {
      topBarHeight = Math.round(48 * uiScale);
      bezelTop = topBarHeight;
      outerRadius = Math.round(14 * uiScale);
      contentRadius = 0;
      break;
    }
    case 'flagship_phone': {
      const sideBezel = Math.max(12, Math.round(16 * uiScale));
      const topInset = Math.max(30, Math.round(38 * uiScale));
      const botInset = Math.max(20, Math.round(24 * uiScale));
      bezelLeft = sideBezel;
      bezelRight = sideBezel;
      bezelTop = sideBezel + topInset;
      bezelBottom = sideBezel + botInset;
      topBarHeight = topInset;
      outerRadius = Math.round(40 * uiScale);
      contentRadius = Math.round(26 * uiScale);
      break;
    }
    case 'ultrabook_laptop': {
      const lidSide = Math.max(14, Math.round(18 * uiScale));
      const lidTop = Math.max(24, Math.round(30 * uiScale));
      const lidChin = Math.max(18, Math.round(22 * uiScale));
      bottomDeckHeight = Math.max(16, Math.round(22 * uiScale));
      laptopBaseExtraX = Math.max(28, Math.round(cw * 0.075));
      bezelLeft = lidSide;
      bezelRight = lidSide;
      bezelTop = lidTop;
      bezelBottom = lidChin;
      outerRadius = Math.round(18 * uiScale);
      contentRadius = Math.round(4 * uiScale);
      break;
    }
    case 'ipad_tablet': {
      const tabBezel = Math.max(18, Math.round(24 * uiScale));
      bezelLeft = tabBezel;
      bezelRight = tabBezel;
      bezelTop = tabBezel;
      bezelBottom = tabBezel;
      outerRadius = Math.round(28 * uiScale);
      contentRadius = Math.round(14 * uiScale);
      break;
    }
    case 'floating_glass': {
      const glassRim = Math.max(14, Math.round(20 * uiScale));
      const hasCaption = config.titleText.trim().length > 0;
      topBarHeight = hasCaption ? Math.round(30 * uiScale) : 0;
      bezelLeft = glassRim;
      bezelRight = glassRim;
      bezelTop = glassRim + topBarHeight;
      bezelBottom = glassRim;
      outerRadius = Math.round(22 * uiScale);
      contentRadius = Math.round(12 * uiScale);
      break;
    }
  }

  const frameWidth = cw + bezelLeft + bezelRight;
  const frameHeight = ch + bezelTop + bezelBottom;
  const padX = pad + laptopBaseExtraX;
  const padTop = pad;
  const padBottom = pad + bottomDeckHeight + Math.round(shadowAllowance * 0.35);

  const frameX = padX;
  const frameY = padTop;
  const contentX = frameX + bezelLeft;
  const contentY = frameY + bezelTop;
  const totalWidth = frameWidth + padX * 2;
  const totalHeight = frameHeight + padTop + padBottom;

  return {
    totalWidth,
    totalHeight,
    frameX,
    frameY,
    frameWidth,
    frameHeight,
    contentX,
    contentY,
    contentWidth: cw,
    contentHeight: ch,
    outerRadius,
    contentRadius,
    topBarHeight,
    bottomDeckHeight,
  };
}

function drawBackdrop(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  style: MockupBackdropStyle
): void {
  if (style === 'transparent') return;
  ctx.save();
  if (style === 'solid_dark') {
    ctx.fillStyle = '#0F172A';
    ctx.fillRect(0, 0, w, h);
  } else if (style === 'solid_light') {
    ctx.fillStyle = '#F1F5F9';
    ctx.fillRect(0, 0, w, h);
  } else {
    const grad = ctx.createLinearGradient(0, 0, w, h);
    if (style === 'gradient_aurora') {
      grad.addColorStop(0, '#4338CA');
      grad.addColorStop(0.52, '#7E22CE');
      grad.addColorStop(1, '#DB2777');
    } else if (style === 'gradient_warm') {
      grad.addColorStop(0, '#EA580C');
      grad.addColorStop(0.5, '#F43F5E');
      grad.addColorStop(1, '#BE123C');
    } else {
      grad.addColorStop(0, '#0F172A');
      grad.addColorStop(0.48, '#1E3A8A');
      grad.addColorStop(1, '#0284C7');
    }
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);

    // Soft ambient radial glow for studio polish
    const glow = ctx.createRadialGradient(
      w * 0.25,
      h * 0.2,
      Math.min(w, h) * 0.05,
      w * 0.5,
      h * 0.5,
      Math.max(w, h) * 0.75
    );
    glow.addColorStop(0, 'rgba(255, 255, 255, 0.14)');
    glow.addColorStop(1, 'rgba(255, 255, 255, 0)');
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, w, h);
  }
  ctx.restore();
}

function applyFrameDropShadow(
  ctx: CanvasRenderingContext2D,
  strength: number,
  uiScale: number
): void {
  const s = clampNum(strength, 0, 1);
  if (s <= 0.01) {
    ctx.shadowColor = 'transparent';
    ctx.shadowBlur = 0;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    return;
  }
  ctx.shadowColor = `rgba(2, 6, 23, ${(0.18 + s * 0.42).toFixed(3)})`;
  ctx.shadowBlur = Math.round((16 + s * 46) * uiScale);
  ctx.shadowOffsetX = 0;
  ctx.shadowOffsetY = Math.round((8 + s * 18) * uiScale);
}

function truncateTextToWidth(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number
): string {
  const clean = text.trim();
  if (!clean || maxWidth <= 16) return '';
  if (ctx.measureText(clean).width <= maxWidth) return clean;
  let hi = clean.length;
  let lo = 1;
  let best = '…';
  while (lo <= hi) {
    const mid = Math.floor((lo + hi) / 2);
    const cand = `${clean.slice(0, mid)}…`;
    if (ctx.measureText(cand).width <= maxWidth) {
      best = cand;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return best;
}

export function drawMockupFrameToContext(
  ctx: CanvasRenderingContext2D,
  source: CanvasImageSource,
  config: MockupFrameConfig,
  layout?: MockupLayoutMetrics,
  sourceDims?: { width: number; height: number }
): MockupLayoutMetrics {
  const sw =
    sourceDims?.width ??
    (source instanceof HTMLCanvasElement
      ? source.width
      : source instanceof HTMLImageElement
        ? source.naturalWidth || source.width
        : 1);
  const sh =
    sourceDims?.height ??
    (source instanceof HTMLCanvasElement
      ? source.height
      : source instanceof HTMLImageElement
        ? source.naturalHeight || source.height
        : 1);

  const m = layout ?? computeMockupLayout(sw, sh, config);
  ctx.clearRect(0, 0, m.totalWidth, m.totalHeight);

  if (config.frameId === 'none') {
    ctx.drawImage(source, 0, 0, m.contentWidth, m.contentHeight);
    return m;
  }

  drawBackdrop(ctx, m.totalWidth, m.totalHeight, config.backdropStyle);

  const refEdge = clampNum(Math.min(m.contentWidth, m.contentHeight), 240, 1600);
  const uiScale = clampNum(refEdge / 720, 0.78, 1.85);
  const fontFamily =
    '"Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", system-ui, sans-serif';
  const titleText = config.titleText.trim();

  const { frameX: fx, frameY: fy, frameWidth: fw, frameHeight: fh, outerRadius: r } = m;

  // 1. Draw outer hardware/window body with ambient drop shadow
  if (
    config.frameId === 'macos_window_light' ||
    config.frameId === 'macos_window_dark' ||
    config.frameId === 'win11_mica' ||
    config.frameId === 'minimal_browser'
  ) {
    const isDark = config.frameId === 'macos_window_dark';
    ctx.save();
    applyFrameDropShadow(ctx, config.shadowStrength, uiScale);
    traceRoundedRect(ctx, fx, fy, fw, fh, r);
    ctx.fillStyle = isDark ? '#0F172A' : '#FFFFFF';
    ctx.fill();
    ctx.restore();

    // Clip entire window shell for crisp inner header + content
    ctx.save();
    traceRoundedRect(ctx, fx, fy, fw, fh, r);
    ctx.clip();

    // Header bar fill
    const barH = m.topBarHeight;
    const headerGrad = ctx.createLinearGradient(fx, fy, fx, fy + barH);
    if (config.frameId === 'macos_window_dark') {
      headerGrad.addColorStop(0, '#263245');
      headerGrad.addColorStop(1, '#192231');
    } else if (config.frameId === 'win11_mica') {
      headerGrad.addColorStop(0, '#F4F7FC');
      headerGrad.addColorStop(1, '#E9EFF8');
    } else if (config.frameId === 'minimal_browser') {
      headerGrad.addColorStop(0, '#F8FAFC');
      headerGrad.addColorStop(1, '#EEF2F6');
    } else {
      headerGrad.addColorStop(0, '#F8FAFC');
      headerGrad.addColorStop(1, '#EAEFF5');
    }
    ctx.fillStyle = headerGrad;
    ctx.fillRect(fx, fy, fw, barH);

    // Header divider line
    ctx.fillStyle = isDark ? 'rgba(255, 255, 255, 0.09)' : 'rgba(15, 23, 42, 0.09)';
    ctx.fillRect(fx, fy + barH - 1, fw, 1);

    const cy = fy + barH * 0.5;
    if (config.frameId === 'macos_window_light' || config.frameId === 'macos_window_dark') {
      const dotR = Math.max(4.5, 5.8 * uiScale);
      const gap = Math.max(15, 19 * uiScale);
      const startX = fx + Math.round(20 * uiScale);
      const colors = ['#FF5F56', '#FFBD2E', '#27C93F'];
      for (let i = 0; i < 3; i++) {
        ctx.beginPath();
        ctx.arc(startX + i * gap, cy, dotR, 0, Math.PI * 2);
        ctx.fillStyle = colors[i];
        ctx.fill();
        ctx.lineWidth = Math.max(0.8, 0.9 * uiScale);
        ctx.strokeStyle = 'rgba(0, 0, 0, 0.14)';
        ctx.stroke();
      }
      if (titleText) {
        ctx.font = `600 ${Math.round(12.5 * uiScale)}px ${fontFamily}`;
        ctx.fillStyle = isDark ? 'rgba(241, 245, 249, 0.88)' : 'rgba(30, 41, 59, 0.85)';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        const maxTitleW = Math.max(40, fw - Math.round(180 * uiScale));
        ctx.fillText(truncateTextToWidth(ctx, titleText, maxTitleW), fx + fw * 0.5, cy);
      }
    } else if (config.frameId === 'win11_mica') {
      // App accent tile + left title + right caption controls (minimize / maximize / close)
      const iconSz = Math.round(15 * uiScale);
      const iconX = fx + Math.round(14 * uiScale);
      const iconY = Math.round(cy - iconSz / 2);
      traceRoundedRect(ctx, iconX, iconY, iconSz, iconSz, Math.round(3.5 * uiScale));
      ctx.fillStyle = '#2563EB';
      ctx.fill();

      if (titleText) {
        ctx.font = `600 ${Math.round(12 * uiScale)}px ${fontFamily}`;
        ctx.fillStyle = '#1E293B';
        ctx.textAlign = 'left';
        ctx.textBaseline = 'middle';
        const maxTitleW = Math.max(40, fw - Math.round(190 * uiScale));
        ctx.fillText(
          truncateTextToWidth(ctx, titleText, maxTitleW),
          iconX + iconSz + Math.round(9 * uiScale),
          cy
        );
      }

      const btnSpan = Math.round(42 * uiScale);
      const glyphSz = Math.round(9.5 * uiScale);
      ctx.strokeStyle = 'rgba(30, 41, 59, 0.78)';
      ctx.lineWidth = Math.max(1.1, 1.25 * uiScale);
      // Minimize
      const minCx = fx + fw - btnSpan * 2.5;
      ctx.beginPath();
      ctx.moveTo(minCx - glyphSz * 0.5, cy);
      ctx.lineTo(minCx + glyphSz * 0.5, cy);
      ctx.stroke();
      // Maximize
      const maxCx = fx + fw - btnSpan * 1.5;
      ctx.strokeRect(
        maxCx - glyphSz * 0.46,
        cy - glyphSz * 0.46,
        glyphSz * 0.92,
        glyphSz * 0.92
      );
      // Close
      const clsCx = fx + fw - btnSpan * 0.5;
      ctx.beginPath();
      ctx.moveTo(clsCx - glyphSz * 0.46, cy - glyphSz * 0.46);
      ctx.lineTo(clsCx + glyphSz * 0.46, cy + glyphSz * 0.46);
      ctx.moveTo(clsCx + glyphSz * 0.46, cy - glyphSz * 0.46);
      ctx.lineTo(clsCx - glyphSz * 0.46, cy + glyphSz * 0.46);
      ctx.stroke();
    } else if (config.frameId === 'minimal_browser') {
      // Traffic dots + navigation chevrons + centered URL pill with lock icon
      const dotR = Math.max(4.2, 5.2 * uiScale);
      const gap = Math.max(13, 17 * uiScale);
      const startX = fx + Math.round(18 * uiScale);
      const colors = ['#FF5F56', '#FFBD2E', '#27C93F'];
      for (let i = 0; i < 3; i++) {
        ctx.beginPath();
        ctx.arc(startX + i * gap, cy, dotR, 0, Math.PI * 2);
        ctx.fillStyle = colors[i];
        ctx.fill();
      }

      // Back / Forward chevrons
      const navX = startX + gap * 3 + Math.round(8 * uiScale);
      const chev = Math.round(5 * uiScale);
      ctx.strokeStyle = '#64748B';
      ctx.lineWidth = Math.max(1.3, 1.5 * uiScale);
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.beginPath();
      ctx.moveTo(navX + chev, cy - chev);
      ctx.lineTo(navX, cy);
      ctx.lineTo(navX + chev, cy + chev);
      ctx.moveTo(navX + chev * 2.8, cy - chev);
      ctx.lineTo(navX + chev * 3.8, cy);
      ctx.lineTo(navX + chev * 2.8, cy + chev);
      ctx.stroke();

      // URL address bar pill
      const pillW = clampNum(fw * 0.54, Math.min(fw - 90 * uiScale, 150 * uiScale), fw - 180 * uiScale);
      const pillH = Math.round(27 * uiScale);
      const pillX = fx + (fw - pillW) * 0.5;
      const pillY = cy - pillH * 0.5;
      traceRoundedRect(ctx, pillX, pillY, pillW, pillH, Math.round(8 * uiScale));
      ctx.fillStyle = '#FFFFFF';
      ctx.fill();
      ctx.lineWidth = 1;
      ctx.strokeStyle = 'rgba(15, 23, 42, 0.1)';
      ctx.stroke();

      const displayUrl = titleText || 'https://fwpt.cn';
      ctx.font = `500 ${Math.round(11.8 * uiScale)}px ${fontFamily}`;
      ctx.fillStyle = '#334155';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(
        truncateTextToWidth(ctx, `🔒 ${displayUrl}`, Math.max(30, pillW - 24 * uiScale)),
        pillX + pillW * 0.5,
        cy
      );
    }

    // Draw screenshot content
    ctx.drawImage(source, m.contentX, m.contentY, m.contentWidth, m.contentHeight);
    ctx.restore();

    // Crisp outer border hairline
    ctx.save();
    traceRoundedRect(ctx, fx, fy, fw, fh, r);
    ctx.lineWidth = Math.max(1, 1.1 * uiScale);
    ctx.strokeStyle = isDark ? 'rgba(255, 255, 255, 0.16)' : 'rgba(15, 23, 42, 0.12)';
    ctx.stroke();
    ctx.restore();
    return m;
  }

  if (config.frameId === 'flagship_phone' || config.frameId === 'ipad_tablet') {
    const isPhone = config.frameId === 'flagship_phone';

    // Side hardware buttons for phone
    if (isPhone) {
      ctx.save();
      ctx.fillStyle = '#334155';
      const btnW = Math.max(3, Math.round(3.5 * uiScale));
      traceRoundedRect(
        ctx,
        fx - btnW + 1,
        fy + Math.round(fh * 0.2),
        btnW,
        Math.round(36 * uiScale),
        2
      );
      ctx.fill();
      traceRoundedRect(
        ctx,
        fx - btnW + 1,
        fy + Math.round(fh * 0.29),
        btnW,
        Math.round(52 * uiScale),
        2
      );
      ctx.fill();
      traceRoundedRect(
        ctx,
        fx + fw - 1,
        fy + Math.round(fh * 0.25),
        btnW,
        Math.round(64 * uiScale),
        2
      );
      ctx.fill();
      ctx.restore();
    }

    // Outer titanium shell with drop shadow
    ctx.save();
    applyFrameDropShadow(ctx, config.shadowStrength, uiScale);
    traceRoundedRect(ctx, fx, fy, fw, fh, r);
    const rimGrad = ctx.createLinearGradient(fx, fy, fx + fw, fy + fh);
    rimGrad.addColorStop(0, '#475569');
    rimGrad.addColorStop(0.5, '#1E293B');
    rimGrad.addColorStop(1, '#334155');
    ctx.fillStyle = rimGrad;
    ctx.fill();
    ctx.restore();

    // Inner obsidian glass bezel
    const rimInset = Math.max(3, Math.round(3.5 * uiScale));
    ctx.save();
    traceRoundedRect(
      ctx,
      fx + rimInset,
      fy + rimInset,
      fw - rimInset * 2,
      fh - rimInset * 2,
      Math.max(4, r - rimInset)
    );
    ctx.fillStyle = '#090D16';
    ctx.fill();
    ctx.restore();

    // Clip & draw screen content
    ctx.save();
    traceRoundedRect(ctx, m.contentX, m.contentY, m.contentWidth, m.contentHeight, m.contentRadius);
    ctx.clip();
    ctx.drawImage(source, m.contentX, m.contentY, m.contentWidth, m.contentHeight);
    ctx.restore();

    if (isPhone) {
      // Dynamic capsule camera island in top bezel area
      const islandW = clampNum(m.contentWidth * 0.26, 68 * uiScale, 118 * uiScale);
      const islandH = Math.max(14, Math.round(18 * uiScale));
      const islandX = fx + (fw - islandW) * 0.5;
      const topGapCenter = fy + rimInset + (m.contentY - (fy + rimInset)) * 0.5;
      const islandY = topGapCenter - islandH * 0.5;
      ctx.save();
      traceRoundedRect(ctx, islandX, islandY, islandW, islandH, islandH * 0.5);
      ctx.fillStyle = '#020617';
      ctx.fill();
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.1)';
      ctx.lineWidth = 1;
      ctx.stroke();

      // Camera lens dot inside capsule
      const lensR = Math.max(3, islandH * 0.24);
      ctx.beginPath();
      ctx.arc(islandX + islandW - islandH * 0.55, topGapCenter, lensR, 0, Math.PI * 2);
      ctx.fillStyle = '#1E3A8A';
      ctx.fill();

      // Optional status time text on left of top bar
      if (titleText) {
        ctx.font = `600 ${Math.round(11 * uiScale)}px ${fontFamily}`;
        ctx.fillStyle = 'rgba(241, 245, 249, 0.78)';
        ctx.textAlign = 'left';
        ctx.textBaseline = 'middle';
        ctx.fillText(
          truncateTextToWidth(ctx, titleText, Math.max(24, islandX - m.contentX - 10)),
          m.contentX + Math.round(8 * uiScale),
          topGapCenter
        );
      }

      // Bottom gesture indicator bar
      const barW = clampNum(m.contentWidth * 0.34, 72 * uiScale, 140 * uiScale);
      const barH = Math.max(3.5, Math.round(4.5 * uiScale));
      const botCenterY = m.contentY + m.contentHeight + (fy + fh - rimInset - (m.contentY + m.contentHeight)) * 0.5;
      traceRoundedRect(ctx, fx + (fw - barW) * 0.5, botCenterY - barH * 0.5, barW, barH, barH * 0.5);
      ctx.fillStyle = 'rgba(255, 255, 255, 0.38)';
      ctx.fill();
      ctx.restore();
    } else {
      // Tablet subtle top camera sensor dot
      ctx.save();
      const camY = fy + (m.contentY - fy) * 0.5;
      ctx.beginPath();
      ctx.arc(fx + fw * 0.5, camY, Math.max(3, 3.8 * uiScale), 0, Math.PI * 2);
      ctx.fillStyle = '#1E293B';
      ctx.fill();
      ctx.restore();
    }

    // Metallic specular highlight stroke
    ctx.save();
    traceRoundedRect(ctx, fx, fy, fw, fh, r);
    ctx.lineWidth = Math.max(1.2, 1.4 * uiScale);
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.24)';
    ctx.stroke();
    ctx.restore();
    return m;
  }

  if (config.frameId === 'ultrabook_laptop') {
    const deckH = m.bottomDeckHeight;
    const deckExtra = Math.max(24, Math.round(m.contentWidth * 0.068));
    const deckX = fx - deckExtra;
    const deckY = fy + fh - Math.round(2 * uiScale);
    const deckW = fw + deckExtra * 2;

    // 1. Display lid with shadow
    ctx.save();
    applyFrameDropShadow(ctx, config.shadowStrength, uiScale);
    traceRoundedRect(ctx, fx, fy, fw, fh, r, r, Math.round(4 * uiScale), Math.round(4 * uiScale));
    ctx.fillStyle = '#0F172A';
    ctx.fill();
    ctx.restore();

    // Lid metallic border
    ctx.save();
    traceRoundedRect(ctx, fx, fy, fw, fh, r, r, Math.round(4 * uiScale), Math.round(4 * uiScale));
    ctx.lineWidth = Math.max(1.5, 1.8 * uiScale);
    ctx.strokeStyle = '#475569';
    ctx.stroke();
    ctx.restore();

    // Top camera dot
    ctx.save();
    const camY = fy + (m.contentY - fy) * 0.5;
    ctx.beginPath();
    ctx.arc(fx + fw * 0.5, camY, Math.max(2.8, 3.6 * uiScale), 0, Math.PI * 2);
    ctx.fillStyle = '#1E3A8A';
    ctx.fill();
    ctx.restore();

    // Clip & draw screen content
    ctx.save();
    traceRoundedRect(ctx, m.contentX, m.contentY, m.contentWidth, m.contentHeight, m.contentRadius);
    ctx.clip();
    ctx.drawImage(source, m.contentX, m.contentY, m.contentWidth, m.contentHeight);
    ctx.restore();

    // Optional chin caption
    if (titleText) {
      ctx.save();
      ctx.font = `600 ${Math.round(9.5 * uiScale)}px ${fontFamily}`;
      ctx.fillStyle = 'rgba(148, 163, 184, 0.78)';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      const chinY = m.contentY + m.contentHeight + (fy + fh - (m.contentY + m.contentHeight)) * 0.5;
      ctx.fillText(truncateTextToWidth(ctx, titleText, fw * 0.5), fx + fw * 0.5, chinY);
      ctx.restore();
    }

    // 2. Aluminum keyboard base deck + center thumb notch
    ctx.save();
    applyFrameDropShadow(ctx, config.shadowStrength * 0.85, uiScale);
    traceRoundedRect(
      ctx,
      deckX,
      deckY,
      deckW,
      deckH,
      Math.round(3 * uiScale),
      Math.round(3 * uiScale),
      Math.round(12 * uiScale),
      Math.round(12 * uiScale)
    );
    const deckGrad = ctx.createLinearGradient(deckX, deckY, deckX + deckW, deckY);
    deckGrad.addColorStop(0, '#64748B');
    deckGrad.addColorStop(0.12, '#CBD5E1');
    deckGrad.addColorStop(0.5, '#E2E8F0');
    deckGrad.addColorStop(0.88, '#CBD5E1');
    deckGrad.addColorStop(1, '#64748B');
    ctx.fillStyle = deckGrad;
    ctx.fill();
    ctx.restore();

    // Center thumb lip indentation
    ctx.save();
    const lipW = clampNum(deckW * 0.14, 56 * uiScale, 128 * uiScale);
    const lipH = Math.max(4, Math.round(deckH * 0.34));
    traceRoundedRect(
      ctx,
      deckX + (deckW - lipW) * 0.5,
      deckY,
      lipW,
      lipH,
      0,
      0,
      lipH,
      lipH
    );
    ctx.fillStyle = '#94A3B8';
    ctx.fill();
    ctx.restore();
    return m;
  }

  // floating_glass
  ctx.save();
  applyFrameDropShadow(ctx, config.shadowStrength, uiScale);
  traceRoundedRect(ctx, fx, fy, fw, fh, r);
  const glassGrad = ctx.createLinearGradient(fx, fy, fx + fw, fy + fh);
  glassGrad.addColorStop(0, 'rgba(255, 255, 255, 0.34)');
  glassGrad.addColorStop(0.5, 'rgba(255, 255, 255, 0.16)');
  glassGrad.addColorStop(1, 'rgba(255, 255, 255, 0.26)');
  ctx.fillStyle = glassGrad;
  ctx.fill();
  ctx.restore();

  // Optional floating glass header caption
  if (titleText && m.topBarHeight > 0) {
    ctx.save();
    ctx.font = `600 ${Math.round(12.5 * uiScale)}px ${fontFamily}`;
    ctx.fillStyle =
      config.backdropStyle === 'solid_light' || config.backdropStyle === 'transparent'
        ? '#1E293B'
        : 'rgba(255, 255, 255, 0.94)';
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    const capY = fy + (m.contentY - fy) * 0.54;
    ctx.fillText(
      truncateTextToWidth(ctx, titleText, Math.max(40, m.contentWidth - 20)),
      m.contentX + Math.round(4 * uiScale),
      capY
    );
    ctx.restore();
  }

  // Draw rounded content inside floating glass rim
  ctx.save();
  traceRoundedRect(ctx, m.contentX, m.contentY, m.contentWidth, m.contentHeight, m.contentRadius);
  ctx.clip();
  ctx.drawImage(source, m.contentX, m.contentY, m.contentWidth, m.contentHeight);
  ctx.restore();

  // Specular outer & inner glass rim strokes
  ctx.save();
  traceRoundedRect(ctx, fx, fy, fw, fh, r);
  ctx.lineWidth = Math.max(1.2, 1.5 * uiScale);
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.48)';
  ctx.stroke();

  traceRoundedRect(ctx, m.contentX, m.contentY, m.contentWidth, m.contentHeight, m.contentRadius);
  ctx.lineWidth = 1;
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.28)';
  ctx.stroke();
  ctx.restore();

  return m;
}

export function renderMockupWrappedCanvas(
  source: HTMLCanvasElement | HTMLImageElement,
  config: MockupFrameConfig
): HTMLCanvasElement {
  const sw =
    source instanceof HTMLCanvasElement
      ? source.width
      : source.naturalWidth || source.width;
  const sh =
    source instanceof HTMLCanvasElement
      ? source.height
      : source.naturalHeight || source.height;
  const layout = computeMockupLayout(sw, sh, config);
  const out = document.createElement('canvas');
  out.width = Math.max(1, layout.totalWidth);
  out.height = Math.max(1, layout.totalHeight);
  const ctx = out.getContext('2d');
  if (ctx) {
    drawMockupFrameToContext(ctx, source, config, layout, { width: sw, height: sh });
  }
  return out;
}
