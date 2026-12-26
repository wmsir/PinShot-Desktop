#!/usr/bin/env node
/**
 * 瞬贴 PinShot Desktop — Production Unified License, Account & Order Server (Zero Dependencies, Node.js >= 20)
 *
 * Cryptographically matches `crates/pinshot-core/src/license.rs` byte-for-byte:
 *   Token format:  PINSHOT1.<base64url(payload_json)>.<base64url(64_byte_ed25519_sig)>
 *   Signing input: UTF-8 bytes of "PINSHOT1." + base64url(payload_json)
 *
 * Endpoints:
 *   GET  /healthz                       - Service liveness, public key, ledger & order counts
 *   GET  /api/v1/plans                  - Unified commercial pricing catalog (¥11/年 & ¥30 永久 + 满3年自动永久)
 *   POST /api/v1/orders/create          - (Optional OneID Bearer or Guest) Create WeChat/Alipay checkout order
 *   GET  /api/v1/orders/:orderId        - (OneID owner, Guest X-Order-Token, or Admin) Query order & license code
 *   POST /api/v1/orders/confirm         - (Admin Bearer) Idempotently confirm order & auto-mint license
 *   POST /api/v1/webhooks/payment       - (HMAC X-PinShot-Signature or Admin) Paid auto-mint / Refund auto-revoke
 *   POST /api/v1/iap/huawei/sync        - (OneID Bearer) Record HarmonyOS AppGallery IAP purchase bridge
 *   GET  /api/v1/account/entitlements   - (OneID Bearer) Account licenses, devices, unbind quota & recent orders
 *   POST /api/v1/account/claim-code     - (OneID Bearer) Bind standalone PS-XXXX or FWPT Suite Pass (FWP-/FWPT-) code to account
 *   POST /api/v1/account/activate-device- (OneID Bearer) Activate/refresh current device & return 30d leased token
 *   POST /api/v1/account/unbind-device  - (OneID Bearer) Remote unbind device (2/30d & 6/365d anti-abuse cap)
 *   POST /api/v1/license/heartbeat      - Rolling 30-day lease refresh / immediate remote-unbind & refund revoke
 *   GET  /api/v1/admin/overview         - (Super-Admin Token / OneID / Portal JWT) Live customer, device, revenue & risk KPIs
 *   GET  /api/v1/admin/licenses         - (Super-Admin) Search & filter paid licenses with bound machines
 *   GET  /api/v1/admin/orders           - (Super-Admin) Search & filter online orders (guest + account)
 *   POST /api/v1/admin/devices/unbind   - (Super-Admin) Force-unbind a bound machine (default: preserves customer quota)
 *   POST /api/v1/license/issue          - (Admin Auth) Mint license code (offlineToken only when deviceId provided)
 *   POST /api/v1/license/activate       - Activate by licenseCode + deviceId (returns 30d leased PINSHOT1 token)
 *   POST /api/v1/license/deactivate     - Unbind device (enforces 2/30d & 6/365d anti-abuse cap)
 *   POST /api/v1/license/revoke         - (Admin Bearer) Refund / chargeback revocation
 *   POST /api/v1/license/verify         - Online Ed25519 signature + lease / revocation / expiry / device check
 *
 * CLI utility:
 *   node server/license_server.mjs --keygen
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

export const SERVER_VERSION = '1.18.0';
export const LICENSE_PREFIX = 'PINSHOT1';
export const PRODUCT_ID_LIFETIME = 'cn.fwpt.pinshot.pro.lifetime';
export const PRODUCT_ID_YEARLY = 'cn.fwpt.pinshot.pro.yearly';
export const PRODUCT_ID_ALL_LIFETIME = 'cn.fwpt.pinshot.pro.all.lifetime';
export const PRODUCT_ID_ALL_YEARLY = 'cn.fwpt.pinshot.pro.all.yearly';
export const AUTO_UPGRADE_LIFETIME_YEARS = 3;
export const YEAR_DURATION_DAYS = 365;
export const YEARLY_PRICE_YUAN = 11;
export const LIFETIME_PRICE_YUAN = 30;
export const MAX_BATCH_ISSUE_QUANTITY = 50;
export const DEFAULT_MAX_DEVICES = 3;
export const MAX_DEVICES_CAP = 50;
export const MAX_BODY_BYTES = 128 * 1024;
export const MAX_SHARE_UPLOAD_BYTES = 20 * 1024 * 1024;
export const DEFAULT_MAX_SHARE_TOTAL_BYTES = 5 * 1024 * 1024 * 1024;
export const MAX_VAULT_UPLOAD_BYTES = 25 * 1024 * 1024;
export const MAX_VAULT_CHUNKED_FILE_BYTES = 500 * 1024 * 1024;
export const VAULT_CHUNK_SIZE_BYTES = 4 * 1024 * 1024;
export const MAX_VAULT_VERSIONS_PER_ITEM = 5;
export const MAX_VAULT_EVENTS_PER_ACCOUNT = 100;
export const MAX_VAULT_OCR_TEXT_BYTES = 64 * 1024;
export const MAX_VAULT_BATCH_ZIP_BYTES = 200 * 1024 * 1024;
export const MAX_VAULT_BATCH_ZIP_ITEMS = 100;
export const DEFAULT_VAULT_FREE_QUOTA_BYTES = 500 * 1024 * 1024;
export const DEFAULT_VAULT_PRO_QUOTA_BYTES = 5 * 1024 * 1024 * 1024;
export const VAULT_ALLOWED_EXT_MIMES = Object.freeze({
  // Archives
  zip: 'application/zip',
  '7z': 'application/x-7z-compressed',
  rar: 'application/vnd.rar',
  tar: 'application/x-tar',
  gz: 'application/gzip',
  tgz: 'application/gzip',
  zst: 'application/zstd',
  cbz: 'application/vnd.comicbook+zip',
  cbr: 'application/vnd.comicbook-rar',
  // Design / CAD / RAW / Photo
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
  gif: 'image/gif',
  psd: 'image/vnd.adobe.photoshop',
  psb: 'application/x-photoshop-large',
  dwg: 'image/vnd.dwg',
  dxf: 'image/vnd.dxf',
  heic: 'image/heic',
  heif: 'image/heif',
  avif: 'image/avif',
  jxl: 'image/jxl',
  svg: 'image/svg+xml',
  ico: 'image/x-icon',
  cur: 'image/x-win-bitmap',
  tiff: 'image/tiff',
  tif: 'image/tiff',
  bmp: 'image/bmp',
  exr: 'image/x-exr',
  hdr: 'image/vnd.radiance',
  dng: 'image/x-adobe-dng',
  cr2: 'image/x-canon-cr2',
  cr3: 'image/x-canon-cr3',
  nef: 'image/x-nikon-nef',
  arw: 'image/x-sony-arw',
  orf: 'image/x-olympus-orf',
  rw2: 'image/x-panasonic-rw2',
  raf: 'image/x-fuji-raf',
  // Docs / Books
  pdf: 'application/pdf',
  ofd: 'application/ofd',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  doc: 'application/msword',
  xls: 'application/vnd.ms-excel',
  ppt: 'application/vnd.ms-powerpoint',
  wps: 'application/vnd.ms-works',
  et: 'application/vnd.ms-excel.et',
  dps: 'application/vnd.ms-powerpoint.dps',
  rtf: 'application/rtf',
  epub: 'application/epub+zip',
  html: 'text/html; charset=utf-8',
  txt: 'text/plain; charset=utf-8',
  md: 'text/markdown; charset=utf-8',
  csv: 'text/csv; charset=utf-8',
  vcf: 'text/vcard; charset=utf-8',
  // Audio / Video
  mp3: 'audio/mpeg',
  flac: 'audio/flac',
  m4a: 'audio/mp4',
  wav: 'audio/wav',
  ogg: 'audio/ogg',
  opus: 'audio/opus',
  ape: 'audio/x-ape',
  wv: 'audio/wavpack',
  mp4: 'video/mp4',
  webm: 'video/webm',
  mov: 'video/quicktime',
  mkv: 'video/x-matroska',
});
const VAULT_ITEM_ID_RE = /^vlt_[a-zA-Z0-9_-]{10,24}$/;
const VAULT_UPLOAD_ID_RE = /^upl_[a-zA-Z0-9_-]{8,32}$/;
const VAULT_VERSION_ID_RE = /^ver_[a-zA-Z0-9_-]{8,32}$/;
const VAULT_COLLECTION_ID_RE = /^col_[a-zA-Z0-9_-]{8,24}$/;
const VAULT_SHA256_RE = /^[a-f0-9]{64}$/i;
export const DEFAULT_SHARE_EXPIRES_HOURS = 168;
export const MIN_SHARE_EXPIRES_HOURS = 1;
export const MAX_SHARE_EXPIRES_HOURS = 720;
export const MAX_COMMENTS_PER_SHARE = 200;
export const ALLOWED_SHARE_MIMES = Object.freeze([
  ...new Set([
    ...Object.values(VAULT_ALLOWED_EXT_MIMES),
    'text/html',
    'text/plain',
    'text/markdown',
    'text/csv',
    'text/vcard',
    'text/rtf',
    'application/x-rar-compressed',
    'application/x-gzip',
    'application/x-zip-compressed',
    'application/dxf',
    'application/acad',
    'application/vnd.wps-office.wps',
    'application/vnd.wps-office.et',
    'application/vnd.wps-office.dps',
    'application/kswps',
    'application/kset',
    'application/ksdps',
    'image/vnd.microsoft.icon',
    'image/x-photoshop',
    'audio/x-m4a',
    'audio/x-wav',
    'audio/x-flac',
    'audio/ogg',
    'audio/opus',
    'audio/ape',
    'audio/x-wavpack',
    'application/x-zstd',
    'application/x-cbz',
    'application/x-cbr',
  ]),
]);
const ALLOWED_SHARE_MIME_SET = new Set(ALLOWED_SHARE_MIMES);
const ALLOWED_VAULT_SHARE_MIME_SET = new Set(ALLOWED_SHARE_MIMES);
const ACTIVE_SANDBOXED_BASE_MIMES = new Set([
  'image/svg+xml',
  'text/html',
  'application/xhtml+xml',
]);

export function isActiveSandboxedMime(mime) {
  const base = String(mime || '').split(';')[0].trim().toLowerCase();
  return ACTIVE_SANDBOXED_BASE_MIMES.has(base);
}
const SHARE_SHORT_ID_RE = /^[a-zA-Z0-9_-]{8,16}$/;
const SHARE_FOLDER_SLUG_RE = /^[a-zA-Z0-9_-]{2,48}$/;
export const MS_PER_DAY = 24 * 60 * 60 * 1000;
export const LEASE_DURATION_DAYS = 30;
export const LEASE_DURATION_MS = LEASE_DURATION_DAYS * MS_PER_DAY;
export const DEFAULT_OFFLINE_LEASE_DAYS = 90;
export const ORDER_EXPIRY_MS = 30 * 60 * 1000;
export const BACKUP_RETENTION_DAYS = 30;
export const UNBIND_LIMIT_30D = 2;
export const UNBIND_LIMIT_365D = 6;
export const DEFAULT_AUTH_ISSUER = 'https://fwpt.cn/auth';
export const DEFAULT_PORTAL_PROFILE_URL = 'https://fwpt.cn/api/v1/user/profile';
export const JWKS_CACHE_TTL_MS = 5 * 60 * 1000;
const ADMIN_PORTAL_CACHE_TTL_MS = 60 * 1000;
const ADMIN_PORTAL_CACHE_MAX_ENTRIES = 200;
const CHINA_TZ_OFFSET_MS = 8 * 60 * 60 * 1000;

export const COMMERCIAL_PLANS = Object.freeze([
  Object.freeze({
    planId: 'pro_yearly',
    name: '专业版 · 按年订阅',
    priceFen: 1100,
    priceYuan: YEARLY_PRICE_YUAN,
    priceLabel: '¥11 / 年',
    tier: 'pro_yearly',
    planScope: 'desktop',
    maxDevices: 3,
    durationDays: YEAR_DURATION_DAYS,
    durationYears: 1,
    autoUpgradeThresholdYears: AUTO_UPGRADE_LIFETIME_YEARS,
    productId: PRODUCT_ID_YEARLY,
    description: 'Windows & macOS 桌面全功能，最多绑定 3 台电脑，累计满 3 年自动升级为永久专业版',
  }),
  Object.freeze({
    planId: 'pro_lifetime',
    name: '专业版 · 永久买断',
    priceFen: 3000,
    priceYuan: LIFETIME_PRICE_YUAN,
    priceLabel: '¥30',
    tier: 'pro_lifetime',
    planScope: 'desktop',
    maxDevices: 3,
    durationDays: 0,
    durationYears: 0,
    productId: PRODUCT_ID_LIFETIME,
    badge: '推荐 · 最划算',
    description: '一次买断永久使用，比连买 3 年立省 ¥3，最多绑定 3 台电脑，含全部 v1.x 更新',
    v2UpgradePolicy: 'v1.x 永久免费更新，未来 v2 大版本老用户享 5 折优惠升级',
  }),
]);

export const COMMERCIAL_PLANS_BY_ID = new Map(COMMERCIAL_PLANS.map((p) => [p.planId, p]));

const PLAN_ALIAS_MAP = new Map([
  ['pro_yearly', 'pro_yearly'],
  ['desktop_yearly', 'pro_yearly'],
  ['all_yearly', 'pro_yearly'],
  ['yearly', 'pro_yearly'],
  ['yearly_1y', 'pro_yearly'],
  ['pro_lifetime', 'pro_lifetime'],
  ['desktop_lifetime', 'pro_lifetime'],
  ['all_lifetime', 'pro_lifetime'],
  ['lifetime', 'pro_lifetime'],
]);

/**
 * Resolves canonical (`pro_yearly` / `pro_lifetime`) and legacy v1.1–v1.3.6 plan IDs
 * so older desktop clients seamlessly inherit the unified ¥11/年 & ¥30 永久 pricing.
 */
export function resolveCommercialPlan(planId) {
  const key = String(planId || '').trim().toLowerCase();
  if (!key) return null;
  const canonicalId = PLAN_ALIAS_MAP.get(key);
  return canonicalId ? COMMERCIAL_PLANS_BY_ID.get(canonicalId) || null : null;
}

function roundYears(val) {
  const n = Number(val || 0);
  if (!Number.isFinite(n) || n <= 0) return 0;
  const rounded = Math.round(n * 100) / 100;
  return Math.abs(rounded - Math.round(rounded)) < 1e-9 ? Math.round(rounded) : rounded;
}

function isUnactivatedYearlyRecord(record) {
  return (
    record?.status === 'active' &&
    record?.tier === 'pro_yearly' &&
    Number(record.expiresAt || 0) <= 0 &&
    Number(record.durationDays || 0) > 0 &&
    Number(record.firstActivatedAt || 0) <= 0
  );
}

function activateCountdownIfUnactivated(record, nowMs) {
  if (isUnactivatedYearlyRecord(record)) {
    record.firstActivatedAt = nowMs;
    record.expiresAt = nowMs + Math.trunc(Number(record.durationDays)) * MS_PER_DAY;
    return true;
  }
  return false;
}

function computeRecordContributionStats(record) {
  const days =
    Number(record.durationDays || 0) > 0
      ? Math.trunc(Number(record.durationDays))
      : record.expiresAt > record.issuedAt
        ? Math.max(1, Math.round((record.expiresAt - record.issuedAt) / MS_PER_DAY))
        : YEAR_DURATION_DAYS;
  const years =
    Number(record.cumulativeYears || 0) > 0
      ? roundYears(record.cumulativeYears)
      : Number(record.durationYears || 0) > 0
        ? roundYears(record.durationYears)
        : roundYears(days / YEAR_DURATION_DAYS) || 1;
  return { years, days };
}

/**
 * Stacks a yearly order or activation code onto `targetRecord` and automatically upgrades it
 * to `pro_lifetime` once cumulative active years reach `AUTO_UPGRADE_LIFETIME_YEARS` (3 years).
 */
export function applyYearlyStack(
  targetRecord,
  { id, kind = 'manual', years, days, nowMs = Date.now(), allowAutoUpgrade = true }
) {
  if (!Array.isArray(targetRecord.contributions)) {
    targetRecord.contributions = [];
  }
  if (targetRecord.contributions.length === 0 && targetRecord.tier === 'pro_yearly') {
    const init = computeRecordContributionStats(targetRecord);
    targetRecord.contributions.push({
      id: targetRecord.orderId || targetRecord.licenseId,
      kind: targetRecord.source === 'order' ? 'order' : 'manual',
      years: init.years,
      days: init.days,
      addedAt: Number(targetRecord.issuedAt || nowMs),
      status: 'active',
    });
  }

  const addDays = Math.max(
    1,
    Math.trunc(Number(days || 0)) || Math.round(Number(years || 1) * YEAR_DURATION_DAYS)
  );
  const addYears =
    Number(years || 0) > 0 ? roundYears(years) : roundYears(addDays / YEAR_DURATION_DAYS);

  targetRecord.contributions.push({
    id: String(id || generateLicenseId(nowMs)),
    kind: ['order', 'code', 'manual'].includes(kind) ? kind : 'manual',
    years: addYears,
    days: addDays,
    addedAt: nowMs,
    status: 'active',
  });

  const activeContribs = targetRecord.contributions.filter((c) => c.status === 'active');
  const cumulativeYears = roundYears(
    activeContribs.reduce((sum, c) => sum + Number(c.years || 0), 0)
  );
  const totalActiveDays = activeContribs.reduce(
    (sum, c) => sum + Math.trunc(Number(c.days || 0)),
    0
  );

  targetRecord.cumulativeYears = cumulativeYears;

  if (targetRecord.tier === 'pro_lifetime') {
    targetRecord.updatedAt = nowMs;
    return {
      upgraded: false,
      alreadyLifetime: true,
      cumulativeYears,
      expiresAt: 0,
    };
  }

  const shouldUpgrade =
    allowAutoUpgrade &&
    targetRecord.autoUpgradeOnThreeYears !== false &&
    (cumulativeYears >= AUTO_UPGRADE_LIFETIME_YEARS ||
      totalActiveDays >= AUTO_UPGRADE_LIFETIME_YEARS * YEAR_DURATION_DAYS);

  if (shouldUpgrade) {
    targetRecord.tier = 'pro_lifetime';
    targetRecord.productId = productIdForTier('pro_lifetime', targetRecord.planScope || 'desktop');
    targetRecord.expiresAt = 0;
    targetRecord.autoUpgradedToLifetime = true;
    targetRecord.upgradedAt = nowMs;
    targetRecord.durationYears = cumulativeYears;
    targetRecord.durationDays = 0;
    targetRecord.startOnFirstActivation = false;
    targetRecord.updatedAt = nowMs;
    return {
      upgraded: true,
      alreadyLifetime: false,
      cumulativeYears,
      expiresAt: 0,
    };
  }

  if (Number(targetRecord.expiresAt || 0) <= 0 && Number(targetRecord.firstActivatedAt || 0) <= 0) {
    targetRecord.durationDays = Math.trunc(Number(targetRecord.durationDays || 0)) + addDays;
    targetRecord.durationYears = cumulativeYears;
  } else {
    const baseMs = Math.max(nowMs, Number(targetRecord.expiresAt || 0));
    targetRecord.expiresAt = baseMs + addDays * MS_PER_DAY;
    targetRecord.durationDays = Math.trunc(Number(targetRecord.durationDays || 0)) + addDays;
    targetRecord.durationYears = cumulativeYears;
  }
  targetRecord.updatedAt = nowMs;
  return {
    upgraded: false,
    alreadyLifetime: false,
    cumulativeYears,
    expiresAt: targetRecord.expiresAt,
  };
}

// RFC 8410 DER wrappers for raw 32-byte Ed25519 keys
const ED25519_PKCS8_PREFIX = Buffer.from('302e020100300506032b657004220420', 'hex');
const ED25519_SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex');
const BASE64URL_RE = /^[A-Za-z0-9_-]+$/;
const CODE_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';

/**
 * Masks sensitive IDs, codes, or device fingerprints before any log or ledger metadata output.
 * Matches `crates/pinshot-core/src/license.rs::mask_sensitive_id`.
 */
export function maskSensitiveId(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return '<empty>';
  const chars = Array.from(trimmed);
  if (chars.length <= 4) return '****';
  return `***${chars.slice(-4).join('')}`;
}

export function maskEmail(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return '';
  const at = trimmed.indexOf('@');
  if (at <= 0 || at >= trimmed.length - 1) return maskSensitiveId(trimmed);
  const local = Array.from(trimmed.slice(0, at));
  const domain = trimmed.slice(at + 1);
  return `${local[0] || '*'}***@${domain}`;
}

export function sha256Hex(raw) {
  return crypto.createHash('sha256').update(String(raw || ''), 'utf8').digest('hex');
}

export function normalizeLicenseCode(raw) {
  return String(raw || '').trim().toUpperCase();
}

export function normalizeTier(raw) {
  const s = String(raw || '').trim();
  if (!s) return null;
  const lower = s.toLowerCase();
  if (lower === 'pro_lifetime' || lower === 'prolifetime' || lower === 'lifetime') {
    return 'pro_lifetime';
  }
  if (lower === 'pro_yearly' || lower === 'proyearly' || lower === 'yearly') {
    return 'pro_yearly';
  }
  return null;
}

export function normalizePlanScope(raw) {
  const lower = String(raw || '').trim().toLowerCase();
  if (lower === 'all_platforms' || lower === 'all' || lower === 'cross_platform') {
    return 'all_platforms';
  }
  return 'desktop';
}

export function productIdForTier(tier, planScope = 'desktop') {
  const norm = normalizeTier(tier);
  const scope = normalizePlanScope(planScope);
  if (norm === 'pro_lifetime') {
    return scope === 'all_platforms' ? PRODUCT_ID_ALL_LIFETIME : PRODUCT_ID_LIFETIME;
  }
  if (norm === 'pro_yearly') {
    return scope === 'all_platforms' ? PRODUCT_ID_ALL_YEARLY : PRODUCT_ID_YEARLY;
  }
  throw new Error(`Unsupported license tier: ${tier}`);
}

export function generateLicenseCode() {
  const groups = [];
  for (let g = 0; g < 4; g++) {
    const bytes = crypto.randomBytes(4);
    let chunk = '';
    for (let i = 0; i < 4; i++) {
      chunk += CODE_ALPHABET[bytes[i] % CODE_ALPHABET.length];
    }
    groups.push(chunk);
  }
  return `PS-${groups.join('-')}`;
}

export function generateLicenseId(nowMs = Date.now()) {
  const year = new Date(nowMs).getUTCFullYear();
  const suffix = crypto.randomBytes(4).toString('hex').toUpperCase();
  return `LIC-${year}-${suffix}`;
}

export function generateOrderId(nowMs = Date.now()) {
  const d = new Date(nowMs);
  const yyyy = d.getUTCFullYear();
  const mm = String(d.getUTCMonth() + 1).padStart(2, '0');
  const dd = String(d.getUTCDate()).padStart(2, '0');
  const suffix = crypto.randomBytes(3).toString('hex').toUpperCase();
  return `ORD-${yyyy}${mm}${dd}-${suffix}`;
}

export function extractRawEd25519PublicKey(publicKey) {
  const spki = publicKey.export({ format: 'der', type: 'spki' });
  if (spki.length < 32) {
    throw new Error('Invalid Ed25519 SPKI public key');
  }
  return Buffer.from(spki.subarray(spki.length - 32));
}

export function formatRustPublicKeyArray(raw32) {
  const bytes = Buffer.from(raw32);
  if (bytes.length !== 32) {
    throw new Error(`Expected 32-byte Ed25519 public key, got ${bytes.length}`);
  }
  const line1 = Array.from(bytes.subarray(0, 16))
    .map((b) => `0x${b.toString(16).padStart(2, '0')}`)
    .join(', ');
  const line2 = Array.from(bytes.subarray(16, 32))
    .map((b) => `0x${b.toString(16).padStart(2, '0')}`)
    .join(', ');
  return `pub const DEFAULT_LICENSE_PUBLIC_KEY: [u8; 32] = [\n    ${line1},\n    ${line2},\n];`;
}

/**
 * Constructs Node.js Ed25519 KeyObjects from a raw 32-byte seed (identical to ed25519_dalek::SigningKey::from_bytes).
 */
export function ed25519KeysFromSeed(seedBytes) {
  const seed = Buffer.from(seedBytes);
  if (seed.length !== 32) {
    throw new Error(`Ed25519 seed must be exactly 32 bytes (got ${seed.length})`);
  }
  const pkcs8Der = Buffer.concat([ED25519_PKCS8_PREFIX, seed]);
  const privateKey = crypto.createPrivateKey({ key: pkcs8Der, format: 'der', type: 'pkcs8' });
  const publicKey = crypto.createPublicKey(privateKey);
  const publicKeyRaw = extractRawEd25519PublicKey(publicKey);
  return {
    privateKey,
    publicKey,
    publicKeyRaw,
    publicKeyHex: publicKeyRaw.toString('hex'),
    publicKeyBase64: publicKeyRaw.toString('base64'),
    privateKeyPem: privateKey.export({ format: 'pem', type: 'pkcs8' }).toString('utf8'),
    publicKeyPem: publicKey.export({ format: 'pem', type: 'spki' }).toString('utf8'),
  };
}

/**
 * Constructs a Node.js Ed25519 public KeyObject from raw 32 bytes (matching DEFAULT_LICENSE_PUBLIC_KEY in license.rs).
 */
export function ed25519PublicKeyFromRaw(rawBytes) {
  const raw = Buffer.from(rawBytes);
  if (raw.length !== 32) {
    throw new Error(`Ed25519 public key must be exactly 32 bytes (got ${raw.length})`);
  }
  const spkiDer = Buffer.concat([ED25519_SPKI_PREFIX, raw]);
  return crypto.createPublicKey({ key: spkiDer, format: 'der', type: 'spki' });
}

export function generateEd25519Keypair() {
  return ed25519KeysFromSeed(crypto.randomBytes(32));
}

export function loadKeypairFromOptions(options = {}) {
  if (options.privateKey) {
    const privateKey =
      typeof options.privateKey === 'string' || Buffer.isBuffer(options.privateKey)
        ? crypto.createPrivateKey(options.privateKey)
        : options.privateKey;
    const publicKey = crypto.createPublicKey(privateKey);
    const publicKeyRaw = extractRawEd25519PublicKey(publicKey);
    return {
      privateKey,
      publicKey,
      publicKeyRaw,
      publicKeyHex: publicKeyRaw.toString('hex'),
      publicKeyBase64: publicKeyRaw.toString('base64'),
    };
  }
  if (options.seed) {
    return ed25519KeysFromSeed(options.seed);
  }
  if (options.privateKeyPem) {
    const pem = String(options.privateKeyPem).replace(/\\n/g, '\n');
    return loadKeypairFromOptions({ privateKey: pem });
  }
  if (options.privateKeyPath) {
    const pem = fs.readFileSync(options.privateKeyPath, 'utf8');
    return loadKeypairFromOptions({ privateKey: pem });
  }
  if (options.seedHex) {
    const buf = Buffer.from(String(options.seedHex).trim(), 'hex');
    return ed25519KeysFromSeed(buf);
  }
  if (options.seedB64) {
    const norm = String(options.seedB64).trim().replace(/-/g, '+').replace(/_/g, '/');
    const pad = (4 - (norm.length % 4)) % 4;
    const buf = Buffer.from(norm + '='.repeat(pad), 'base64');
    return ed25519KeysFromSeed(buf);
  }
  return null;
}

export function computeLeaseExpiresAt(record, nowMs = Date.now()) {
  let lease = nowMs + LEASE_DURATION_MS;
  if (record?.tier === 'pro_yearly' && Number(record.expiresAt) > 0) {
    lease = Math.min(lease, Math.trunc(Number(record.expiresAt)));
  }
  return lease;
}

/**
 * Signs a canonical LicensePayload into `PINSHOT1.<base64url(json)>.<base64url(ed25519_sig)>`.
 * Matches `crates/pinshot-core/src/license.rs::verify_license_token` byte-for-byte.
 */
export function signLicenseToken(payload, privateKey) {
  const tier = normalizeTier(payload?.tier);
  if (!tier) {
    throw new Error('授权等级必须是 pro_lifetime 或 pro_yearly');
  }
  const licenseId = String(payload?.licenseId || '').trim();
  const productId = String(payload?.productId || productIdForTier(tier, payload?.planScope)).trim();
  const issuedAt = Math.trunc(Number(payload?.issuedAt ?? Date.now()));
  const expiresAt = tier === 'pro_lifetime' ? 0 : Math.trunc(Number(payload?.expiresAt || 0));

  if (!licenseId || !productId) {
    throw new Error('授权载荷缺少 licenseId 或 productId');
  }
  if (!Number.isSafeInteger(issuedAt) || issuedAt <= 0) {
    throw new Error('issuedAt 必须是有效的正毫秒时间戳');
  }
  if (tier === 'pro_yearly') {
    if (!Number.isSafeInteger(expiresAt) || expiresAt <= issuedAt) {
      throw new Error('按年订阅授权必须提供大于签发时间的有效到期时间戳 expiresAt');
    }
  }

  const canonical = {
    licenseId,
    productId,
    tier,
    issuedAt,
    expiresAt,
  };
  const leaseExpiresAt = Math.trunc(Number(payload?.leaseExpiresAt || 0));
  if (Number.isSafeInteger(leaseExpiresAt) && leaseExpiresAt > 0) {
    canonical.leaseExpiresAt = leaseExpiresAt;
  }
  if (payload?.planScope && String(payload.planScope).trim()) {
    canonical.planScope = normalizePlanScope(payload.planScope);
  }
  if (payload?.accountId && String(payload.accountId).trim()) {
    canonical.accountId = String(payload.accountId).trim();
  }
  if (Number.isInteger(payload?.maxDevices) && payload.maxDevices > 0) {
    canonical.maxDevices = payload.maxDevices;
  }
  if (payload?.deviceId && String(payload.deviceId).trim()) {
    canonical.deviceId = String(payload.deviceId).trim();
  }
  if (payload?.licenseeHint && String(payload.licenseeHint).trim()) {
    canonical.licenseeHint = String(payload.licenseeHint).trim();
  }
  const durationYearsInt = Math.trunc(Number(payload?.durationYears || 0));
  if (Number.isInteger(durationYearsInt) && durationYearsInt > 0) {
    canonical.durationYears = durationYearsInt;
  }
  const cumulativeYearsInt = Math.trunc(Number(payload?.cumulativeYears || 0));
  if (Number.isInteger(cumulativeYearsInt) && cumulativeYearsInt > 0) {
    canonical.cumulativeYears = cumulativeYearsInt;
  }
  if (payload?.autoUpgradedToLifetime === true) {
    canonical.autoUpgradedToLifetime = true;
  }

  const payloadB64 = Buffer.from(JSON.stringify(canonical), 'utf8').toString('base64url');
  const signingInput = `${LICENSE_PREFIX}.${payloadB64}`;
  const sigBytes = crypto.sign(null, Buffer.from(signingInput, 'utf8'), privateKey);
  if (sigBytes.length !== 64) {
    throw new Error(`Invalid Ed25519 signature length: ${sigBytes.length}`);
  }
  const sigB64 = sigBytes.toString('base64url');
  return `${LICENSE_PREFIX}.${payloadB64}.${sigB64}`;
}

/**
 * Cryptographically verifies a `PINSHOT1.<payload_b64>.<sig_b64>` offline token.
 * Mirrors `crates/pinshot-core/src/license.rs::verify_license_token`.
 */
export function verifyLicenseToken(
  token,
  publicKey,
  { deviceId = '', nowMs = Date.now(), ignoreLeaseExpiry = false } = {}
) {
  const trimmed = String(token || '').trim();
  const parts = trimmed.split('.');
  if (parts.length !== 3 || parts[0] !== LICENSE_PREFIX) {
    return { valid: false, errorCode: 'INVALID_FORMAT', reason: '离线授权凭据格式无效，请检查是否完整复制' };
  }

  const [, payloadB64, sigB64] = parts;
  if (!payloadB64 || !sigB64 || !BASE64URL_RE.test(payloadB64) || !BASE64URL_RE.test(sigB64)) {
    return { valid: false, errorCode: 'INVALID_ENCODING', reason: '离线授权凭据内容损坏，请重新获取' };
  }

  let sigBytes;
  try {
    sigBytes = Buffer.from(sigB64, 'base64url');
  } catch {
    return { valid: false, errorCode: 'INVALID_SIGNATURE', reason: '离线授权凭据校验信息损坏，请重新获取' };
  }
  if (sigBytes.length !== 64) {
    return { valid: false, errorCode: 'INVALID_SIGNATURE_LENGTH', reason: '离线授权凭据长度异常，请重新获取' };
  }

  const pubKeyObj =
    publicKey instanceof Uint8Array || Buffer.isBuffer(publicKey)
      ? ed25519PublicKeyFromRaw(publicKey)
      : publicKey;

  const signingInput = `${LICENSE_PREFIX}.${payloadB64}`;
  let sigOk = false;
  try {
    sigOk = crypto.verify(null, Buffer.from(signingInput, 'utf8'), pubKeyObj, sigBytes);
  } catch {
    sigOk = false;
  }
  if (!sigOk) {
    return { valid: false, errorCode: 'SIGNATURE_MISMATCH', reason: '授权凭据核验未通过，请确认来源正确' };
  }

  let payload;
  try {
    const payloadJson = Buffer.from(payloadB64, 'base64url').toString('utf8');
    payload = JSON.parse(payloadJson);
  } catch {
    return { valid: false, errorCode: 'INVALID_PAYLOAD_JSON', reason: '授权内容解析失败，请重新获取' };
  }

  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
    return { valid: false, errorCode: 'INVALID_PAYLOAD', reason: '授权内容格式无效' };
  }
  if (!String(payload.licenseId || '').trim() || !String(payload.productId || '').trim()) {
    return { valid: false, errorCode: 'MISSING_FIELDS', reason: '授权信息不完整' };
  }

  const boundDevice = String(payload.deviceId || '').trim();
  const reqDevice = String(deviceId || '').trim();
  if (boundDevice && reqDevice && boundDevice !== reqDevice) {
    return { valid: false, errorCode: 'DEVICE_MISMATCH', reason: '该授权已绑定至其他设备', payload };
  }

  if (payload.tier === 'pro_lifetime') {
    // Valid permanent tier
  } else if (payload.tier === 'pro_yearly') {
    const exp = Number(payload.expiresAt || 0);
    if (!Number.isFinite(exp) || exp <= 0) {
      return { valid: false, errorCode: 'MISSING_EXPIRY', reason: '按年订阅授权缺少有效到期时间' };
    }
    if (nowMs > exp) {
      return { valid: false, errorCode: 'LICENSE_EXPIRED', reason: '按年订阅授权已过期', payload };
    }
  } else {
    return { valid: false, errorCode: 'UNSUPPORTED_TIER', reason: '授权类型无效' };
  }

  const leaseExp = Number(payload.leaseExpiresAt || 0);
  if (!ignoreLeaseExpiry && Number.isFinite(leaseExp) && leaseExp > 0 && nowMs > leaseExp) {
    return {
      valid: false,
      errorCode: 'LEASE_EXPIRED',
      reason: '离线有效期已超过 30 天，请联网同步刷新授权后继续使用',
      payload,
    };
  }

  return {
    valid: true,
    verifiedBySignature: true,
    payload,
  };
}

function timingSafeTokenMatch(provided, expected) {
  if (!provided || !expected) return false;
  const a = crypto.createHash('sha256').update(String(provided), 'utf8').digest();
  const b = crypto.createHash('sha256').update(String(expected), 'utf8').digest();
  return crypto.timingSafeEqual(a, b);
}

function extractBearerToken(req) {
  const auth = String(req.headers.authorization || '').trim();
  if (auth.toLowerCase().startsWith('bearer ')) {
    return auth.slice(7).trim();
  }
  return '';
}

function extractAdminToken(req) {
  const bearer = extractBearerToken(req);
  if (bearer) return bearer;
  const headerToken = req.headers['x-admin-token'];
  if (typeof headerToken === 'string' && headerToken.trim()) {
    return headerToken.trim();
  }
  return '';
}

export function verifyWebhookHmacSignature(rawBodyBuffer, signatureHeader, secret) {
  if (!secret || !signatureHeader) return false;
  const trimmed = String(signatureHeader).trim();
  const providedHex = trimmed.toLowerCase().startsWith('sha256=') ? trimmed.slice(7).trim() : trimmed;
  if (!/^[a-fA-F0-9]{64}$/.test(providedHex)) return false;
  const expectedHex = crypto.createHmac('sha256', String(secret)).update(rawBodyBuffer).digest('hex');
  return crypto.timingSafeEqual(Buffer.from(providedHex, 'hex'), Buffer.from(expectedHex, 'hex'));
}

export function isAllowedCorsOrigin(origin, extraOrigins = []) {
  const trimmed = String(origin || '').trim();
  if (!trimmed || /[\r\n\0\\]/.test(trimmed)) return false;
  let parsed;
  try {
    parsed = new URL(trimmed);
  } catch {
    return false;
  }
  if (
    !parsed.protocol ||
    !parsed.host ||
    parsed.username ||
    parsed.password ||
    (parsed.pathname !== '' && parsed.pathname !== '/') ||
    parsed.search ||
    parsed.hash
  ) {
    return false;
  }
  const lower = trimmed.toLowerCase();
  if (
    lower === 'https://fwpt.cn' ||
    lower === 'tauri://localhost' ||
    lower === 'http://tauri.localhost' ||
    lower === 'https://localhost'
  ) {
    return true;
  }
  if (parsed.protocol === 'http:') {
    const host = parsed.hostname.toLowerCase();
    if (host === 'localhost' || host === '127.0.0.1') {
      return true;
    }
  }
  for (const extra of extraOrigins) {
    const cand = String(extra || '').trim().replace(/\/+$/, '').toLowerCase();
    if (cand && cand === lower) return true;
  }
  return false;
}

/**
 * Evaluates sliding-window unbind quota: max 2 unbinds / 30 days and max 6 unbinds / 365 days.
 */
export function evaluateUnbindQuota(unbindHistory, nowMs = Date.now()) {
  const history = Array.isArray(unbindHistory)
    ? unbindHistory
        .map((n) => Number(n))
        .filter((n) => Number.isFinite(n) && n > 0 && nowMs - n < 365 * MS_PER_DAY)
        .sort((a, b) => a - b)
    : [];
  const recent30d = history.filter((t) => nowMs - t < 30 * MS_PER_DAY);
  const remaining30d = Math.max(0, UNBIND_LIMIT_30D - recent30d.length);
  const remaining365d = Math.max(0, UNBIND_LIMIT_365D - history.length);

  if (recent30d.length >= UNBIND_LIMIT_30D) {
    const nextAvailableAt = recent30d[0] + 30 * MS_PER_DAY;
    return {
      allowed: false,
      remaining30d: 0,
      remaining365d,
      max30d: UNBIND_LIMIT_30D,
      max365d: UNBIND_LIMIT_365D,
      nextAvailableAt,
      prunedHistory: history,
      reason: `近 30 天内换机解绑次数已达上限（${UNBIND_LIMIT_30D} 次），下次可解绑时间：${new Date(nextAvailableAt).toISOString().slice(0, 10)}`,
    };
  }
  if (history.length >= UNBIND_LIMIT_365D) {
    const nextAvailableAt = history[0] + 365 * MS_PER_DAY;
    return {
      allowed: false,
      remaining30d,
      remaining365d: 0,
      max30d: UNBIND_LIMIT_30D,
      max365d: UNBIND_LIMIT_365D,
      nextAvailableAt,
      prunedHistory: history,
      reason: `近 365 天内换机解绑次数已达上限（${UNBIND_LIMIT_365D} 次），请联系客服 admin@fwpt.cn 协助处理`,
    };
  }
  return {
    allowed: true,
    remaining30d,
    remaining365d,
    max30d: UNBIND_LIMIT_30D,
    max365d: UNBIND_LIMIT_365D,
    nextAvailableAt: 0,
    prunedHistory: history,
    reason: '',
  };
}

/**
 * RS256 JWKS verifier for FWPT OneID 2.0 access tokens.
 */
export class OneIdJwtVerifier {
  constructor(options = {}) {
    this.issuer = String(options.authIssuer || DEFAULT_AUTH_ISSUER).replace(/\/+$/, '');
    this.jwksUrl = String(options.authJwksUrl || `${this.issuer}/.well-known/jwks.json`).trim();
    this.allowedAudiences = new Set(
      Array.isArray(options.authAllowedAudiences) && options.authAllowedAudiences.length > 0
        ? options.authAllowedAudiences
        : ['pinshot-desktop', 'fwpt-all']
    );
    this.jwksProvider = typeof options.jwksProvider === 'function' ? options.jwksProvider : null;
    this.staticKeys = new Map();
    if (options.authPublicKeys) {
      const entries =
        options.authPublicKeys instanceof Map
          ? Array.from(options.authPublicKeys.entries())
          : Object.entries(options.authPublicKeys);
      for (const [kid, val] of entries) {
        const keyObj = this._toPublicKeyObject(val);
        if (keyObj) this.staticKeys.set(String(kid), keyObj);
      }
    }
    this.cachedKeys = new Map();
    this.cachedAt = 0;
    this.lastForceRefreshAt = 0;
    this.nowFn = typeof options.now === 'function' ? options.now : () => Date.now();
  }

  _toPublicKeyObject(val) {
    if (!val) return null;
    if (val instanceof crypto.KeyObject) return val;
    if (typeof val === 'string' || Buffer.isBuffer(val)) {
      return crypto.createPublicKey(val);
    }
    if (typeof val === 'object' && val.kty === 'RSA') {
      return crypto.createPublicKey({ key: val, format: 'jwk' });
    }
    return null;
  }

  async _loadJwks(forceRefresh = false) {
    const now = this.nowFn();
    if (this.staticKeys.size > 0 && !this.jwksProvider) {
      return this.staticKeys;
    }
    if (!forceRefresh && this.cachedKeys.size > 0 && now - this.cachedAt < JWKS_CACHE_TTL_MS) {
      return this.cachedKeys;
    }
    if (forceRefresh && !this.jwksProvider && now - this.lastForceRefreshAt < 10_000 && this.cachedKeys.size > 0) {
      return this.cachedKeys;
    }
    if (forceRefresh) {
      this.lastForceRefreshAt = now;
    }

    let jwksDoc;
    if (this.jwksProvider) {
      jwksDoc = await this.jwksProvider();
    } else {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 6000);
      try {
        const resp = await fetch(this.jwksUrl, {
          method: 'GET',
          headers: { Accept: 'application/json' },
          signal: controller.signal,
        });
        if (!resp.ok) {
          throw new Error(`JWKS HTTP ${resp.status}`);
        }
        jwksDoc = await resp.json();
      } finally {
        clearTimeout(timer);
      }
    }

    const keys = Array.isArray(jwksDoc?.keys) ? jwksDoc.keys : [];
    const nextMap = new Map(this.staticKeys);
    for (const jwk of keys) {
      if (!jwk || jwk.kty !== 'RSA') continue;
      try {
        const keyObj = crypto.createPublicKey({ key: jwk, format: 'jwk' });
        const kid = String(jwk.kid || 'default');
        nextMap.set(kid, keyObj);
      } catch {
        // skip malformed JWK entry
      }
    }
    if (nextMap.size === 0) {
      throw new Error('JWKS 中未包含有效的 RSA 公钥');
    }
    this.cachedKeys = nextMap;
    this.cachedAt = now;
    return this.cachedKeys;
  }

  async verifyAccessToken(rawToken) {
    const token = String(rawToken || '').trim();
    const parts = token.split('.');
    if (parts.length !== 3 || !parts.every((p) => p && BASE64URL_RE.test(p))) {
      throw new Error('FWPT 账号登录状态无效，请重新登录');
    }
    const [headerB64, payloadB64, sigB64] = parts;

    let header;
    let payload;
    try {
      header = JSON.parse(Buffer.from(headerB64, 'base64url').toString('utf8'));
      payload = JSON.parse(Buffer.from(payloadB64, 'base64url').toString('utf8'));
    } catch {
      throw new Error('FWPT 账号登录状态异常，请重新登录');
    }

    if (!header || header.alg !== 'RS256') {
      throw new Error('FWPT 账号登录凭据不支持，请重新登录');
    }
    if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
      throw new Error('FWPT 账号登录信息无效，请重新登录');
    }

    const iss = String(payload.iss || '').replace(/\/+$/, '');
    if (iss !== this.issuer) {
      throw new Error('FWPT 账号登录来源不匹配，请重新登录');
    }

    const sub = String(payload.sub || '').trim();
    if (!sub) {
      throw new Error('FWPT 账号信息不完整，请重新登录');
    }

    const nowSec = Math.floor(this.nowFn() / 1000);
    const exp = Number(payload.exp);
    if (!Number.isFinite(exp) || nowSec > exp + 10) {
      throw new Error('FWPT 账号登录已过期，请重新登录');
    }
    if (payload.nbf !== undefined) {
      const nbf = Number(payload.nbf);
      if (!Number.isFinite(nbf) || nowSec + 10 < nbf) {
        throw new Error('FWPT 账号登录状态尚未生效，请检查系统时间');
      }
    }

    const audList = Array.isArray(payload.aud)
      ? payload.aud.map((a) => String(a))
      : typeof payload.aud === 'string'
        ? [payload.aud]
        : [];
    const audOk = audList.some((a) => this.allowedAudiences.has(a));
    if (!audOk) {
      throw new Error('当前账号未授权访问瞬贴服务，请重新登录');
    }

    const kid = String(header.kid || '').trim();
    let keys = await this._loadJwks(false);
    let pubKey = kid ? keys.get(kid) : keys.size === 1 ? Array.from(keys.values())[0] : null;
    if (!pubKey && kid) {
      keys = await this._loadJwks(true);
      pubKey = keys.get(kid);
    }
    if (!pubKey) {
      throw new Error('无法校验 FWPT 账号登录状态，请稍后重试');
    }

    const sigBytes = Buffer.from(sigB64, 'base64url');
    const verified = crypto.verify(
      'RSA-SHA256',
      Buffer.from(`${headerB64}.${payloadB64}`, 'utf8'),
      pubKey,
      sigBytes
    );
    if (!verified) {
      throw new Error('FWPT 账号登录验证失败，请重新登录');
    }

    return {
      sub,
      name: String(payload.name || '').trim(),
      email: String(payload.email || '').trim(),
      role: String(payload.role || 'user').trim(),
      clientId: String(payload.client_id || '').trim(),
      exp,
    };
  }
}

class SlidingWindowRateLimiter {
  constructor(nowFn) {
    this.nowFn = nowFn;
    this.buckets = new Map();
    this.opsSinceSweep = 0;
  }

  check(key, limit, windowMs = 60_000) {
    if (!limit || limit <= 0) {
      return { allowed: true, retryAfterSec: 0 };
    }
    const now = this.nowFn();
    const cutoff = now - windowMs;
    const arr = (this.buckets.get(key) || []).filter((ts) => ts > cutoff);
    if (arr.length >= limit) {
      this.buckets.set(key, arr);
      const retryAfterSec = Math.max(1, Math.ceil((arr[0] + windowMs - now) / 1000));
      return { allowed: false, retryAfterSec };
    }
    arr.push(now);
    this.buckets.set(key, arr);

    this.opsSinceSweep++;
    if (this.opsSinceSweep >= 256) {
      this.opsSinceSweep = 0;
      for (const [k, list] of this.buckets.entries()) {
        const fresh = list.filter((ts) => ts > cutoff);
        if (fresh.length === 0) {
          this.buckets.delete(k);
        } else {
          this.buckets.set(k, fresh);
        }
      }
    }
    return { allowed: true, retryAfterSec: 0 };
  }
}

/**
 * Atomic JSON file ledger for desktop licenses & checkout orders.
 * Never writes raw plaintext license codes, raw device IDs, raw purchase tokens, or admin secrets to disk.
 */
export class LicenseLedgerStore {
  /**
   * @param {string} storePath
   * @param {() => number} [nowFn]
   * @param {{ deferredSaveMs?: number }} [options] deferredSaveMs: how long `touch()` may hold
   *   bookkeeping-only changes (heartbeat lastSeenAt / device label) in memory before writing.
   */
  constructor(storePath, nowFn = () => Date.now(), options = {}) {
    this.storePath = path.resolve(storePath);
    this.nowFn = typeof nowFn === 'function' ? nowFn : () => Date.now();
    this.records = new Map(); // licenseId -> record
    this.codeHashIndex = new Map(); // codeHash -> licenseId
    this.orders = new Map(); // orderId -> order
    this.ordersByAccount = new Map(); // accountId -> Set<orderId>
    this.huaweiPurchaseIndex = new Map(); // purchaseTokenHash -> licenseId
    const deferredMs = Number(options?.deferredSaveMs);
    this.deferredSaveMs = Number.isFinite(deferredMs) && deferredMs >= 0 ? deferredMs : 5000;
    this._deferredSaveTimer = null;
    this.load();
  }

  _indexOrder(order, previous = null) {
    const prevAccount = previous?.accountId || '';
    const nextAccount = order?.accountId || '';
    if (prevAccount && prevAccount !== nextAccount) {
      const set = this.ordersByAccount.get(prevAccount);
      if (set) {
        set.delete(order.orderId);
        if (set.size === 0) this.ordersByAccount.delete(prevAccount);
      }
    }
    if (nextAccount) {
      let set = this.ordersByAccount.get(nextAccount);
      if (!set) {
        set = new Set();
        this.ordersByAccount.set(nextAccount, set);
      }
      set.add(order.orderId);
    }
  }

  _indexRecord(record) {
    this.records.set(record.licenseId, record);
    if (record.codeHash) {
      this.codeHashIndex.set(record.codeHash, record.licenseId);
    }
    if (record.huaweiPurchaseHash) {
      this.huaweiPurchaseIndex.set(record.huaweiPurchaseHash, record.licenseId);
    }
  }

  load() {
    this.records.clear();
    this.codeHashIndex.clear();
    this.orders.clear();
    this.ordersByAccount.clear();
    this.huaweiPurchaseIndex.clear();
    if (!fs.existsSync(this.storePath)) {
      return;
    }
    const raw = fs.readFileSync(this.storePath, 'utf8').trim();
    if (!raw) return;
    const parsed = JSON.parse(raw);

    const list = Array.isArray(parsed?.records) ? parsed.records : [];
    for (const rec of list) {
      if (!rec || typeof rec !== 'object' || !rec.licenseId) continue;
      const tier = normalizeTier(rec.tier) || 'pro_lifetime';
      const planScope = normalizePlanScope(
        rec.planScope || (String(rec.productId || '').includes('.all.') ? 'all_platforms' : 'desktop')
      );
      const issuedAt = Number(rec.issuedAt || 0);
      const expiresAt = Number(rec.expiresAt || 0);
      const defaultDurationDays =
        tier === 'pro_yearly'
          ? expiresAt > issuedAt
            ? Math.max(1, Math.round((expiresAt - issuedAt) / MS_PER_DAY))
            : YEAR_DURATION_DAYS
          : 0;
      const durationDays =
        rec.durationDays !== undefined && rec.durationDays !== null
          ? Math.max(0, Math.trunc(Number(rec.durationDays) || 0))
          : defaultDurationDays;
      const defaultDurationYears = tier === 'pro_yearly' ? 1 : 0;
      const durationYears =
        rec.durationYears !== undefined && rec.durationYears !== null
          ? Math.max(0, roundYears(rec.durationYears))
          : defaultDurationYears;
      const cumulativeYears =
        rec.cumulativeYears !== undefined && rec.cumulativeYears !== null
          ? Math.max(0, roundYears(rec.cumulativeYears))
          : tier === 'pro_yearly'
            ? Math.max(1, durationYears)
            : 0;
      const contributions = Array.isArray(rec.contributions)
        ? rec.contributions
            .filter((c) => c && typeof c === 'object')
            .map((c) => ({
              id: String(c.id || ''),
              kind: ['order', 'code', 'manual'].includes(c.kind) ? c.kind : 'manual',
              years: Math.max(0, roundYears(c.years)),
              days: Math.max(0, Math.trunc(Number(c.days || 0))),
              addedAt: Number(c.addedAt || 0),
              status: c.status === 'refunded' ? 'refunded' : 'active',
            }))
        : [];
      const normalized = {
        licenseId: String(rec.licenseId),
        codeHash: String(rec.codeHash || ''),
        codeMasked: String(rec.codeMasked || '****'),
        licenseCodeEnc: String(rec.licenseCodeEnc || ''),
        productId: String(rec.productId || productIdForTier(tier, planScope)),
        tier,
        planScope,
        accountId: String(rec.accountId || '').trim(),
        source: ['manual', 'order', 'huawei_iap', 'fwpt_suite'].includes(rec.source) ? rec.source : 'manual',
        issuedAt,
        expiresAt,
        durationYears,
        durationDays,
        cumulativeYears,
        autoUpgradedToLifetime: Boolean(rec.autoUpgradedToLifetime),
        upgradedAt: Number(rec.upgradedAt || 0),
        autoUpgradeOnThreeYears: rec.autoUpgradeOnThreeYears !== false,
        startOnFirstActivation: Boolean(rec.startOnFirstActivation),
        firstActivatedAt: Number(rec.firstActivatedAt || 0),
        mergedIntoLicenseId: String(rec.mergedIntoLicenseId || '').trim(),
        contributions,
        maxDevices: Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(rec.maxDevices || DEFAULT_MAX_DEVICES)))),
        activeDevices: Array.isArray(rec.activeDevices)
          ? rec.activeDevices
              .filter((d) => d && typeof d.deviceIdHash === 'string' && d.deviceIdHash.length === 64)
              .map((d) => ({
                deviceIdHash: d.deviceIdHash,
                deviceIdMasked: String(d.deviceIdMasked || '****'),
                deviceLabel: String(d.deviceLabel || '').slice(0, 64),
                platform: String(d.platform || '').slice(0, 32),
                activatedAt: Number(d.activatedAt || 0),
                lastSeenAt: Number(d.lastSeenAt || d.activatedAt || 0),
              }))
          : [],
        unbindHistory: Array.isArray(rec.unbindHistory)
          ? rec.unbindHistory.map((n) => Number(n)).filter((n) => Number.isFinite(n) && n > 0)
          : [],
        status: ['revoked', 'merged'].includes(rec.status) ? rec.status : 'active',
        revokedAt: Number(rec.revokedAt || 0),
        revokedReason: String(rec.revokedReason || ''),
        licenseeHint: String(rec.licenseeHint || ''),
        customerName: String(rec.customerName || '').trim().slice(0, 80),
        customerCompany: String(rec.customerCompany || '').trim().slice(0, 100),
        customerContact: String(rec.customerContact || '').trim().slice(0, 100),
        customerNote: String(rec.customerNote || '').trim().slice(0, 240),
        salesChannel: String(rec.salesChannel || '').trim().slice(0, 32),
        externalOrderNo: String(rec.externalOrderNo || '').trim().slice(0, 80),
        paidAmountCents: Math.max(0, Math.trunc(Number(rec.paidAmountCents || 0))),
        orderRefMasked: String(rec.orderRefMasked || ''),
        orderId: String(rec.orderId || ''),
        huaweiPurchaseHash: String(rec.huaweiPurchaseHash || ''),
        updatedAt: Number(rec.updatedAt || issuedAt || 0),
      };
      this.records.set(normalized.licenseId, normalized);
      if (normalized.codeHash) {
        this.codeHashIndex.set(normalized.codeHash, normalized.licenseId);
      }
      if (normalized.huaweiPurchaseHash) {
        this.huaweiPurchaseIndex.set(normalized.huaweiPurchaseHash, normalized.licenseId);
      }
    }

    const orderList = Array.isArray(parsed?.orders) ? parsed.orders : [];
    for (const ord of orderList) {
      if (!ord || typeof ord !== 'object' || !ord.orderId) continue;
      const normalizedOrder = {
        orderId: String(ord.orderId),
        accountId: String(ord.accountId || ''),
        accountNameMasked: String(ord.accountNameMasked || ''),
        isGuest: Boolean(ord.isGuest || !ord.accountId),
        guestTokenHash: String(ord.guestTokenHash || ''),
        contactEmailMasked: String(ord.contactEmailMasked || ''),
        planId: String(ord.planId || ''),
        planName: String(ord.planName || ''),
        productId: String(ord.productId || ''),
        tier: normalizeTier(ord.tier) || 'pro_lifetime',
        planScope: normalizePlanScope(ord.planScope),
        maxDevices: Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(ord.maxDevices || DEFAULT_MAX_DEVICES)))),
        durationDays: Math.max(0, Math.trunc(Number(ord.durationDays || 0))),
        durationYears: Math.max(0, roundYears(ord.durationYears || (ord.tier === 'pro_yearly' ? 1 : 0))),
        amountFen: Math.max(0, Math.trunc(Number(ord.amountFen || 0))),
        amountYuan: Number(ord.amountYuan || 0),
        currency: String(ord.currency || 'CNY'),
        payChannel: ['wechat', 'alipay', 'manual'].includes(ord.payChannel) ? ord.payChannel : 'wechat',
        status: ['pending', 'paid', 'refunded', 'cancelled'].includes(ord.status) ? ord.status : 'pending',
        createdAt: Number(ord.createdAt || 0),
        expiresAt: Number(ord.expiresAt || 0),
        paidAt: Number(ord.paidAt || 0),
        refundedAt: Number(ord.refundedAt || 0),
        externalTxnIdMasked: String(ord.externalTxnIdMasked || ''),
        adminNote: String(ord.adminNote || '').trim().slice(0, 240),
        licenseId: String(ord.licenseId || ''),
        codeMasked: String(ord.codeMasked || ''),
        upgradedToLifetime: Boolean(ord.upgradedToLifetime),
        cumulativeYearsAfter: Math.max(0, roundYears(ord.cumulativeYearsAfter || 0)),
        issuedLicenseCodeEnc: String(ord.issuedLicenseCodeEnc || ''),
        updatedAt: Number(ord.updatedAt || ord.createdAt || 0),
      };
      this.orders.set(normalizedOrder.orderId, normalizedOrder);
      this._indexOrder(normalizedOrder);
    }
  }

  _writeDailyBackupIfMissing(dir, serialized, nowMs) {
    try {
      const backupDir = path.join(dir, 'backups');
      const dateStr = new Date(nowMs).toISOString().slice(0, 10);
      const backupPath = path.join(backupDir, `licenses-${dateStr}.json`);
      if (fs.existsSync(backupPath)) {
        return;
      }
      fs.mkdirSync(backupDir, { recursive: true });
      const tmpBackup = `${backupPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
      fs.writeFileSync(tmpBackup, serialized, { encoding: 'utf8', mode: 0o600 });
      try {
        fs.renameSync(tmpBackup, backupPath);
      } catch {
        try {
          fs.copyFileSync(tmpBackup, backupPath);
        } finally {
          try {
            fs.unlinkSync(tmpBackup);
          } catch {
            // ignore cleanup failure
          }
        }
      }

      const entries = fs
        .readdirSync(backupDir)
        .filter((name) => /^licenses-\d{4}-\d{2}-\d{2}\.json$/.test(name))
        .sort();
      if (entries.length > BACKUP_RETENTION_DAYS) {
        const toDelete = entries.slice(0, entries.length - BACKUP_RETENTION_DAYS);
        for (const name of toDelete) {
          try {
            fs.unlinkSync(path.join(backupDir, name));
          } catch {
            // ignore pruning failure
          }
        }
      }
    } catch {
      // Rolling backup is best-effort and must never fail the primary atomic ledger write
    }
  }

  saveAtomic() {
    // A full write also covers anything `touch()` was holding back.
    this._cancelDeferredSave();
    const dir = path.dirname(this.storePath);
    fs.mkdirSync(dir, { recursive: true });
    const nowMs = this.nowFn();
    const payload = {
      schemaVersion: 2,
      serverVersion: SERVER_VERSION,
      updatedAt: nowMs,
      records: Array.from(this.records.values()),
      orders: Array.from(this.orders.values()),
    };
    const serialized = `${JSON.stringify(payload, null, 2)}\n`;
    const tmpPath = `${this.storePath}.${process.pid}.${crypto.randomBytes(6).toString('hex')}.tmp`;
    fs.writeFileSync(tmpPath, serialized, { encoding: 'utf8', mode: 0o600 });
    try {
      fs.renameSync(tmpPath, this.storePath);
    } catch (err) {
      try {
        fs.copyFileSync(tmpPath, this.storePath);
      } finally {
        try {
          fs.unlinkSync(tmpPath);
        } catch {
          // ignore cleanup failure
        }
      }
      if (!fs.existsSync(this.storePath)) {
        throw err;
      }
    }
    this._writeDailyBackupIfMissing(dir, serialized, nowMs);
  }

  size() {
    return this.records.size;
  }

  orderCount() {
    return this.orders.size;
  }

  getById(licenseId) {
    return this.records.get(String(licenseId || '').trim()) || null;
  }

  getByLicenseCode(rawCode) {
    const norm = normalizeLicenseCode(rawCode);
    if (!norm) return null;
    const hash = sha256Hex(norm);
    const id = this.codeHashIndex.get(hash);
    return id ? this.records.get(id) || null : null;
  }

  getByHuaweiPurchaseHash(purchaseHash) {
    const id = this.huaweiPurchaseIndex.get(String(purchaseHash || ''));
    return id ? this.records.get(id) || null : null;
  }

  listByAccountId(accountId) {
    const sub = String(accountId || '').trim();
    if (!sub) return [];
    const list = [];
    for (const rec of this.records.values()) {
      if (rec.accountId === sub) {
        list.push(rec);
      }
    }
    return list;
  }

  upsert(record) {
    this._indexRecord(record);
    this.saveAtomic();
    return record;
  }

  /**
   * Stores a record whose change is bookkeeping only (heartbeat lastSeenAt, device label /
   * platform) and coalesces the disk write. Every desktop and HarmonyOS client heartbeats, and
   * each one used to rewrite (pretty-printed, synchronously) the whole ledger, blocking the event
   * loop for every other request. Anything that grants, revokes or binds must still use
   * `upsert()` so it is on disk before the response goes out.
   */
  touch(record) {
    this._indexRecord(record);
    this._scheduleDeferredSave();
    return record;
  }

  hasPendingSave() {
    return this._deferredSaveTimer !== null;
  }

  /** Writes changes held back by `touch()` now (server close, SIGTERM). */
  flushPending() {
    if (this._deferredSaveTimer !== null) {
      this.saveAtomic();
    }
  }

  _scheduleDeferredSave() {
    if (this._deferredSaveTimer !== null) return;
    this._deferredSaveTimer = setTimeout(() => {
      this._deferredSaveTimer = null;
      try {
        this.saveAtomic();
      } catch (err) {
        console.error('[pinshot-license-server] deferred ledger save failed:', err?.message || err);
        this._scheduleDeferredSave();
      }
    }, this.deferredSaveMs);
    if (typeof this._deferredSaveTimer?.unref === 'function') {
      this._deferredSaveTimer.unref();
    }
  }

  _cancelDeferredSave() {
    if (this._deferredSaveTimer !== null) {
      clearTimeout(this._deferredSaveTimer);
      this._deferredSaveTimer = null;
    }
  }

  getOrderById(orderId) {
    return this.orders.get(String(orderId || '').trim()) || null;
  }

  listOrdersByAccountId(accountId, limit = 20) {
    const sub = String(accountId || '').trim();
    if (!sub) return [];
    const ids = this.ordersByAccount.get(sub);
    if (!ids) return [];
    const list = [];
    for (const id of ids) {
      const order = this.orders.get(id);
      // Orders are sometimes edited in place (accountId bound after checkout) before upsertOrder;
      // re-check so a stale index entry never leaks another account's order.
      if (order && order.accountId === sub) list.push(order);
    }
    return list.sort((a, b) => b.createdAt - a.createdAt).slice(0, limit);
  }

  /** Puts an order in memory (and the per-account index) without writing; pair with saveAtomic(). */
  setOrder(order) {
    const previous = this.orders.get(order.orderId) || null;
    this.orders.set(order.orderId, order);
    this._indexOrder(order, previous === order ? null : previous);
    return order;
  }

  upsertOrder(order) {
    this.setOrder(order);
    this.saveAtomic();
    return order;
  }

  deleteOrder(orderId) {
    const id = String(orderId || '').trim();
    if (!id) return null;
    const existing = this.orders.get(id);
    if (!existing) return null;
    this.orders.delete(id);
    if (existing.accountId) {
      const set = this.ordersByAccount.get(existing.accountId);
      if (set) {
        set.delete(id);
        if (set.size === 0) this.ordersByAccount.delete(existing.accountId);
      }
    }
    this.saveAtomic();
    return existing;
  }
}

export function inferDevicePlatform(device) {
  const raw = `${String(device?.platform || '')} ${String(device?.deviceLabel || '')}`.toLowerCase();
  if (raw.includes('harmony') || raw.includes('ohos') || raw.includes('openharmony') || raw.includes('鸿蒙')) {
    return 'harmonyos';
  }
  if (raw.includes('win') || raw.includes('windows')) {
    return 'windows';
  }
  if (raw.includes('mac') || raw.includes('darwin') || raw.includes('osx') || raw.includes('macos')) {
    return 'macos';
  }
  if (raw.includes('linux') || raw.includes('ubuntu') || raw.includes('debian') || raw.includes('fedora')) {
    return 'linux';
  }
  return 'unknown';
}

export function computeEffectiveStatus(record, nowMs = Date.now()) {
  if (record?.status === 'revoked') return 'revoked';
  if (record?.status === 'merged') return 'merged';
  if (
    record?.tier === 'pro_yearly' &&
    Number(record.expiresAt || 0) <= 0 &&
    Number(record.durationDays || 0) > 0 &&
    Number(record.firstActivatedAt || 0) <= 0
  ) {
    return 'unactivated';
  }
  if (record?.tier === 'pro_yearly' && (Number(record.expiresAt || 0) <= 0 || nowMs > Number(record.expiresAt))) {
    return 'expired';
  }
  return 'active';
}

export function looksLikeUnexpiredJwt(token, nowMs = Date.now()) {
  const raw = String(token || '').trim();
  if (!raw || raw.length > 4096) return false;
  const parts = raw.split('.');
  if (parts.length !== 3) return false;
  if (!parts[0] || !parts[1] || !parts[2]) return false;
  if (!BASE64URL_RE.test(parts[0]) || !BASE64URL_RE.test(parts[1]) || !BASE64URL_RE.test(parts[2])) {
    return false;
  }
  try {
    const header = JSON.parse(Buffer.from(parts[0], 'base64url').toString('utf8'));
    if (!header || typeof header !== 'object' || Array.isArray(header)) return false;
    const alg = typeof header.alg === 'string' ? header.alg.trim() : '';
    if (!alg || alg.toLowerCase() === 'none') return false;

    const payload = JSON.parse(Buffer.from(parts[1], 'base64url').toString('utf8'));
    if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return false;

    if (payload.exp !== undefined) {
      if (typeof payload.exp !== 'number' || !Number.isFinite(payload.exp)) return false;
      if (payload.exp * 1000 <= nowMs) return false;
    }
    return true;
  } catch {
    return false;
  }
}

function recomputeExpiresAtFromContributions(remainingActive, record, nowMs) {
  if (!Array.isArray(remainingActive) || remainingActive.length === 0) return 0;
  const ordered = [...remainingActive].sort((a, b) => Number(a.addedAt || 0) - Number(b.addedAt || 0));
  let exp = 0;
  for (const c of ordered) {
    const days = Math.max(
      1,
      Math.trunc(Number(c.days || 0)) || Math.round(Number(c.years || 1) * YEAR_DURATION_DAYS)
    );
    const addedAt = Number(c.addedAt || record.issuedAt || nowMs);
    const start =
      exp > 0
        ? Math.max(exp, addedAt)
        : Math.max(Number(record.firstActivatedAt || 0), addedAt);
    exp = start + days * MS_PER_DAY;
  }
  return Math.max(0, exp);
}

function summarizeLicenseForAccount(record, currentDeviceHash, nowMs) {
  const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
  const status = computeEffectiveStatus(record, nowMs);
  return {
    licenseId: record.licenseId,
    codeMasked: record.codeMasked,
    productId: record.productId,
    tier: record.tier,
    planScope: record.planScope || 'desktop',
    status,
    issuedAt: record.issuedAt,
    expiresAt: record.expiresAt,
    durationYears: Math.max(0, Math.floor(Number(record.durationYears || 0))),
    durationDays: Math.max(0, Math.trunc(Number(record.durationDays || 0))),
    cumulativeYears: Math.max(0, Math.floor(Number(record.cumulativeYears || 0))),
    autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
    upgradedAt: Number(record.upgradedAt || 0),
    firstActivatedAt: Number(record.firstActivatedAt || 0),
    startOnFirstActivation: Boolean(record.startOnFirstActivation),
    mergedIntoLicenseId: String(record.mergedIntoLicenseId || ''),
    autoUpgradeThresholdYears: AUTO_UPGRADE_LIFETIME_YEARS,
    maxDevices: record.maxDevices,
    activeDevicesCount: record.activeDevices.length,
    remainingUnbinds30d: quota.remaining30d,
    maxUnbinds30d: UNBIND_LIMIT_30D,
    isSuitePass: Boolean(
      record.source === 'fwpt_suite' ||
        String(record.productId || '').includes('fwpt_suite') ||
        String(record.licenseId || '').startsWith('ULIC-FWP-')
    ),
    devices: record.activeDevices.map((d) => ({
      deviceIdHash: d.deviceIdHash,
      deviceIdMasked: d.deviceIdMasked,
      deviceLabel: d.deviceLabel,
      platform: d.platform || '',
      activatedAt: d.activatedAt,
      lastSeenAt: d.lastSeenAt,
      isCurrentDevice: Boolean(currentDeviceHash && d.deviceIdHash === currentDeviceHash),
    })),
  };
}

function summarizeLicenseForAdmin(record, nowMs, { licenseCode = '' } = {}) {
  const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
  const status = computeEffectiveStatus(record, nowMs);
  const unbindsUsed30d = quota.prunedHistory.filter((t) => nowMs - t < 30 * MS_PER_DAY).length;
  const unbindsUsed365d = quota.prunedHistory.length;
  return {
    licenseId: record.licenseId,
    codeMasked: record.codeMasked,
    licenseCode: String(licenseCode || ''),
    hasFullCode: Boolean(licenseCode),
    productId: record.productId,
    tier: record.tier,
    planScope: record.planScope || 'desktop',
    status,
    source: record.source || 'manual',
    accountId: record.accountId || '',
    licenseeHint: record.licenseeHint || '',
    customerName: record.customerName || '',
    customerCompany: record.customerCompany || '',
    customerContact: record.customerContact || '',
    customerNote: record.customerNote || '',
    salesChannel: record.salesChannel || '',
    externalOrderNo: record.externalOrderNo || '',
    paidAmountCents: Number(record.paidAmountCents || 0),
    orderRefMasked: record.orderRefMasked || '',
    orderId: record.orderId || '',
    issuedAt: record.issuedAt,
    expiresAt: record.expiresAt,
    durationYears: Number(record.durationYears || 0),
    durationDays: Number(record.durationDays || 0),
    cumulativeYears: Number(record.cumulativeYears || 0),
    autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
    upgradedAt: Number(record.upgradedAt || 0),
    firstActivatedAt: Number(record.firstActivatedAt || 0),
    startOnFirstActivation: Boolean(record.startOnFirstActivation),
    mergedIntoLicenseId: String(record.mergedIntoLicenseId || ''),
    contributions: Array.isArray(record.contributions) ? record.contributions : [],
    unbindHistory: Array.isArray(record.unbindHistory) ? record.unbindHistory : [],
    autoUpgradeThresholdYears: AUTO_UPGRADE_LIFETIME_YEARS,
    updatedAt: record.updatedAt || record.issuedAt,
    revokedAt: record.revokedAt || 0,
    revokedReason: record.revokedReason || '',
    maxDevices: record.maxDevices,
    activeDevicesCount: record.activeDevices.length,
    remainingUnbinds30d: quota.remaining30d,
    maxUnbinds30d: UNBIND_LIMIT_30D,
    unbindsUsed30d,
    unbindsUsed365d,
    devices: record.activeDevices.map((d) => ({
      deviceIdHash: d.deviceIdHash,
      deviceIdMasked: d.deviceIdMasked,
      deviceLabel: d.deviceLabel || '',
      platform: inferDevicePlatform(d),
      activatedAt: d.activatedAt || 0,
      lastSeenAt: d.lastSeenAt || d.activatedAt || 0,
    })),
  };
}

function rankLicenseForAutoActivate(record, effStatus) {
  const scopeScore = record.planScope === 'all_platforms' ? 20 : 10;
  if (record.tier === 'pro_lifetime') return 300 + scopeScore;
  if (effStatus === 'active') return 200 + scopeScore;
  return 100 + scopeScore;
}

function selectBestActiveLicense(records, nowMs) {
  const eligible = [];
  for (const rec of records) {
    const eff = computeEffectiveStatus(rec, nowMs);
    if (eff === 'active' || eff === 'unactivated') {
      eligible.push({ rec, eff });
    }
  }
  eligible.sort((a, b) => {
    const rankDiff =
      rankLicenseForAutoActivate(b.rec, b.eff) - rankLicenseForAutoActivate(a.rec, a.eff);
    if (rankDiff !== 0) return rankDiff;
    if (b.rec.expiresAt !== a.rec.expiresAt) return b.rec.expiresAt - a.rec.expiresAt;
    if ((b.rec.durationDays || 0) !== (a.rec.durationDays || 0)) {
      return (b.rec.durationDays || 0) - (a.rec.durationDays || 0);
    }
    return b.rec.issuedAt - a.rec.issuedAt;
  });
  return eligible[0]?.rec || null;
}

function findStackableAccountYearlyLicense(records, nowMs, excludeLicenseId = '') {
  const candidates = records.filter(
    (rec) =>
      rec.licenseId !== excludeLicenseId &&
      rec.status === 'active' &&
      rec.tier === 'pro_yearly'
  );
  if (candidates.length === 0) return null;
  const statusRank = (rec) => {
    const eff = computeEffectiveStatus(rec, nowMs);
    if (eff === 'active') return 3;
    if (eff === 'unactivated') return 2;
    return 1; // expired yearly can still be stacked/renewed
  };
  candidates.sort((a, b) => {
    const sr = statusRank(b) - statusRank(a);
    if (sr !== 0) return sr;
    if (b.expiresAt !== a.expiresAt) return b.expiresAt - a.expiresAt;
    return b.issuedAt - a.issuedAt;
  });
  return candidates[0];
}

function readRawBody(req, maxBytes = MAX_BODY_BYTES) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    let settled = false;

    req.on('data', (chunk) => {
      if (settled) return;
      total += chunk.length;
      if (total > maxBytes) {
        settled = true;
        chunks.length = 0;
        const err = new Error('上传内容超过单次体积上限');
        err.statusCode = 413;
        err.errorCode = 'PAYLOAD_TOO_LARGE';
        // Resume draining remaining bytes without buffering so HTTP 413 flushes cleanly before close
        req.resume();
        reject(err);
        return;
      }
      chunks.push(chunk);
    });

    req.on('end', () => {
      if (settled) return;
      settled = true;
      resolve(Buffer.concat(chunks));
    });

    req.on('error', (err) => {
      if (settled) return;
      settled = true;
      reject(err);
    });
  });
}

function escapeHtmlText(raw) {
  const str = String(raw ?? '');
  let out = '';
  for (let i = 0; i < str.length; i++) {
    const ch = str[i];
    if (ch === '&') out += '&amp;';
    else if (ch === '<') out += '&lt;';
    else if (ch === '>') out += '&gt;';
    else if (ch === '"') out += '&quot;';
    else if (ch === "'") out += '&#39;';
    else out += ch;
  }
  return out;
}

function serializeSafeScriptJson(val) {
  return JSON.stringify(val)
    .replace(/&/g, '\\u0026')
    .replace(/</g, '\\u003c')
    .replace(/>/g, '\\u003e')
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029');
}

function stripControlChars(raw, maxLen = 200) {
  return String(raw ?? '')
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, '')
    .trim()
    .slice(0, maxLen);
}

export function isValidShareShortId(raw) {
  return SHARE_SHORT_ID_RE.test(String(raw || '').trim());
}

export function isValidShareFolderSlug(raw) {
  return SHARE_FOLDER_SLUG_RE.test(String(raw || '').trim());
}

function extForShareMime(mime) {
  const norm = String(mime || '').toLowerCase();
  const base = norm.split(';')[0].trim();
  switch (base) {
    case 'image/png': return 'png';
    case 'image/jpeg': return 'jpg';
    case 'image/webp': return 'webp';
    case 'image/gif': return 'gif';
    case 'image/svg+xml': return 'svg';
    case 'image/x-icon':
    case 'image/vnd.microsoft.icon': return 'ico';
    case 'image/heic': return 'heic';
    case 'image/heif': return 'heif';
    case 'image/avif': return 'avif';
    case 'image/jxl': return 'jxl';
    case 'image/tiff': return 'tiff';
    case 'image/bmp': return 'bmp';
    case 'image/vnd.adobe.photoshop':
    case 'image/x-photoshop': return 'psd';
    case 'application/x-photoshop-large': return 'psb';
    case 'image/vnd.dwg':
    case 'application/acad': return 'dwg';
    case 'image/vnd.dxf':
    case 'application/dxf': return 'dxf';
    case 'image/x-exr': return 'exr';
    case 'image/vnd.radiance': return 'hdr';
    case 'image/x-adobe-dng': return 'dng';
    case 'image/x-canon-cr2': return 'cr2';
    case 'image/x-canon-cr3': return 'cr3';
    case 'image/x-nikon-nef': return 'nef';
    case 'image/x-sony-arw': return 'arw';
    case 'image/x-olympus-orf': return 'orf';
    case 'image/x-panasonic-rw2': return 'rw2';
    case 'image/x-fuji-raf': return 'raf';
    case 'application/pdf': return 'pdf';
    case 'application/ofd': return 'ofd';
    case 'application/vnd.openxmlformats-officedocument.wordprocessingml.document': return 'docx';
    case 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet': return 'xlsx';
    case 'application/vnd.openxmlformats-officedocument.presentationml.presentation': return 'pptx';
    case 'application/msword': return 'doc';
    case 'application/vnd.ms-excel': return 'xls';
    case 'application/vnd.ms-powerpoint': return 'ppt';
    case 'application/vnd.ms-works':
    case 'application/vnd.wps-office.wps':
    case 'application/kswps': return 'wps';
    case 'application/vnd.ms-excel.et':
    case 'application/vnd.wps-office.et':
    case 'application/kset': return 'et';
    case 'application/vnd.ms-powerpoint.dps':
    case 'application/vnd.wps-office.dps':
    case 'application/ksdps': return 'dps';
    case 'application/rtf':
    case 'text/rtf': return 'rtf';
    case 'application/epub+zip': return 'epub';
    case 'text/html': return 'html';
    case 'text/plain': return 'txt';
    case 'text/markdown': return 'md';
    case 'text/csv': return 'csv';
    case 'text/vcard': return 'vcf';
    case 'application/zip':
    case 'application/x-zip-compressed': return 'zip';
    case 'application/x-7z-compressed': return '7z';
    case 'application/vnd.rar':
    case 'application/x-rar-compressed': return 'rar';
    case 'application/x-tar': return 'tar';
    case 'application/gzip':
    case 'application/x-gzip': return 'gz';
    case 'audio/mpeg': return 'mp3';
    case 'audio/flac':
    case 'audio/x-flac': return 'flac';
    case 'audio/mp4':
    case 'audio/x-m4a': return 'm4a';
    case 'audio/wav':
    case 'audio/x-wav': return 'wav';
    case 'audio/ogg': return 'ogg';
    case 'audio/opus': return 'opus';
    case 'video/mp4':
    case 'video/x-m4v': return 'mp4';
    case 'video/webm': return 'webm';
    case 'video/quicktime': return 'mov';
    case 'video/x-matroska': return 'mkv';
    default: return 'bin';
  }
}

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) !== 0 ? (0xedb88320 ^ (c >>> 1)) >>> 0 : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

export function computeCrc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    crc = CRC32_TABLE[(crc ^ buf[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function toDosTimeDate(ms = Date.now()) {
  const d = new Date(Number.isFinite(ms) && ms > 0 ? ms : Date.now());
  const year = Math.max(1980, Math.min(2107, d.getUTCFullYear()));
  const dosDate = (((year - 1980) & 0x7f) << 9) | (((d.getUTCMonth() + 1) & 0x0f) << 5) | (d.getUTCDate() & 0x1f);
  const dosTime =
    ((d.getUTCHours() & 0x1f) << 11) |
    ((d.getUTCMinutes() & 0x3f) << 5) |
    ((Math.floor(d.getUTCSeconds() / 2)) & 0x1f);
  return { dosTime, dosDate };
}

/**
 * Pure-Node zero-dependency ZIP builder with UTF-8 filename flag (0x0800), IEEE CRC32,
 * and automatic Deflate/Store selection per entry.
 */
export function buildZipArchive(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const entry of entries) {
    const rawName = String(entry.name || 'file.bin').replace(/^\/+/, '').replace(/\\/g, '/');
    const nameBuf = Buffer.from(rawName, 'utf8');
    const dataBuf = Buffer.isBuffer(entry.data) ? entry.data : Buffer.from(entry.data || []);
    const crc = computeCrc32(dataBuf);
    const { dosTime, dosDate } = toDosTimeDate(entry.mtimeMs);

    let method = 0; // Store
    let payloadBuf = dataBuf;
    if (dataBuf.length >= 64) {
      try {
        const deflated = zlib.deflateRawSync(dataBuf, { level: 6 });
        if (deflated.length < dataBuf.length) {
          method = 8; // Deflate
          payloadBuf = deflated;
        }
      } catch {
        method = 0;
        payloadBuf = dataBuf;
      }
    }

    const gpFlag = 0x0800; // UTF-8 filename encoding
    const localHeader = Buffer.alloc(30);
    localHeader.writeUInt32LE(0x04034b50, 0);
    localHeader.writeUInt16LE(20, 4); // version needed 2.0
    localHeader.writeUInt16LE(gpFlag, 6);
    localHeader.writeUInt16LE(method, 8);
    localHeader.writeUInt16LE(dosTime, 10);
    localHeader.writeUInt16LE(dosDate, 12);
    localHeader.writeUInt32LE(crc, 14);
    localHeader.writeUInt32LE(payloadBuf.length, 18);
    localHeader.writeUInt32LE(dataBuf.length, 22);
    localHeader.writeUInt16LE(nameBuf.length, 26);
    localHeader.writeUInt16LE(0, 28); // extra len

    localParts.push(localHeader, nameBuf, payloadBuf);

    const centralHeader = Buffer.alloc(46);
    centralHeader.writeUInt32LE(0x02014b50, 0);
    centralHeader.writeUInt16LE(0x0314, 4); // version made by: Unix / 2.0
    centralHeader.writeUInt16LE(20, 6); // version needed 2.0
    centralHeader.writeUInt16LE(gpFlag, 8);
    centralHeader.writeUInt16LE(method, 10);
    centralHeader.writeUInt16LE(dosTime, 12);
    centralHeader.writeUInt16LE(dosDate, 14);
    centralHeader.writeUInt32LE(crc, 16);
    centralHeader.writeUInt32LE(payloadBuf.length, 20);
    centralHeader.writeUInt32LE(dataBuf.length, 24);
    centralHeader.writeUInt16LE(nameBuf.length, 28);
    centralHeader.writeUInt16LE(0, 30); // extra len
    centralHeader.writeUInt16LE(0, 32); // comment len
    centralHeader.writeUInt16LE(0, 34); // disk start
    centralHeader.writeUInt16LE(0, 36); // internal attrs
    centralHeader.writeUInt32LE(0, 38); // external attrs
    centralHeader.writeUInt32LE(offset, 42); // local header offset

    centralParts.push(centralHeader, nameBuf);
    offset += localHeader.length + nameBuf.length + payloadBuf.length;
  }

  const centralDirBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4); // disk number
  eocd.writeUInt16LE(0, 6); // start disk
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralDirBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20); // comment len

  return Buffer.concat([...localParts, centralDirBuf, eocd]);
}

function generateShareShortId() {
  let candidate = '';
  while (!SHARE_SHORT_ID_RE.test(candidate)) {
    candidate = crypto.randomBytes(9).toString('base64url').slice(0, 11);
  }
  return candidate;
}

function hashSharePassword(password, saltHex) {
  const salt = Buffer.from(saltHex, 'hex');
  return crypto.pbkdf2Sync(String(password), salt, 120_000, 32, 'sha256').toString('hex');
}

function verifySharePassword(password, saltHex, expectedHashHex) {
  if (!password || !saltHex || !expectedHashHex) return false;
  try {
    const actualHex = hashSharePassword(password, saltHex);
    const a = Buffer.from(actualHex, 'hex');
    const b = Buffer.from(expectedHashHex, 'hex');
    return a.length === b.length && crypto.timingSafeEqual(a, b);
  } catch {
    return false;
  }
}

function parseCookies(cookieHeader) {
  const map = new Map();
  const raw = String(cookieHeader || '');
  if (!raw) return map;
  for (const part of raw.split(';')) {
    const eq = part.indexOf('=');
    if (eq <= 0) continue;
    const k = part.slice(0, eq).trim();
    const v = part.slice(eq + 1).trim();
    if (k) {
      try {
        map.set(k, decodeURIComponent(v));
      } catch {
        map.set(k, v);
      }
    }
  }
  return map;
}

function parseUrlEncodedForm(rawBuf) {
  const params = new URLSearchParams(rawBuf.toString('utf8'));
  const obj = {};
  for (const [k, v] of params.entries()) {
    obj[k] = v;
  }
  return obj;
}

/**
 * Disk-safe hosted cloud share storage under `${dataDir}/shares/` with automatic expired-item
 * sweeping, max per-file & total byte caps, PBKDF2 password hashing, and spatial pin comments.
 */
export class CloudShareStore {
  constructor(sharesDir, nowFn = () => Date.now(), options = {}) {
    this.sharesDir = path.resolve(sharesDir);
    this.nowFn = typeof nowFn === 'function' ? nowFn : () => Date.now();
    this.maxUploadBytes = Math.max(
      1024,
      Math.trunc(Number(options.maxUploadBytes || MAX_SHARE_UPLOAD_BYTES))
    );
    this.maxTotalBytes = Math.max(
      this.maxUploadBytes,
      Math.trunc(Number(options.maxTotalBytes || DEFAULT_MAX_SHARE_TOTAL_BYTES))
    );
    this.items = new Map(); // shortId -> metadata object
    this.totalBytes = 0;
    fs.mkdirSync(this.sharesDir, { recursive: true });
    this.load();
  }

  _safeFilePair(shortId) {
    const clean = String(shortId || '').trim();
    if (!SHARE_SHORT_ID_RE.test(clean)) {
      return null;
    }
    const metaPath = path.resolve(this.sharesDir, `${clean}.json`);
    const binPath = path.resolve(this.sharesDir, `${clean}.bin`);
    const prefix = this.sharesDir.endsWith(path.sep) ? this.sharesDir : `${this.sharesDir}${path.sep}`;
    if (!metaPath.startsWith(prefix) || !binPath.startsWith(prefix)) {
      return null;
    }
    return { shortId: clean, metaPath, binPath };
  }

  load() {
    this.items.clear();
    this.totalBytes = 0;
    if (!fs.existsSync(this.sharesDir)) return;
    const nowMs = this.nowFn();
    const entries = fs.readdirSync(this.sharesDir);
    const seenBins = new Set();

    for (const name of entries) {
      if (!name.endsWith('.json')) continue;
      const shortId = name.slice(0, -5);
      const pair = this._safeFilePair(shortId);
      if (!pair) continue;
      try {
        const raw = fs.readFileSync(pair.metaPath, 'utf8');
        const meta = JSON.parse(raw);
        if (!meta || typeof meta !== 'object' || !SHARE_SHORT_ID_RE.test(String(meta.shortId || ''))) {
          continue;
        }
        if (!fs.existsSync(pair.binPath)) {
          fs.rmSync(pair.metaPath, { force: true });
          continue;
        }
        const stat = fs.statSync(pair.binPath);
        const expiresAt = Math.trunc(Number(meta.expiresAt || 0));
        if (expiresAt > 0 && nowMs >= expiresAt) {
          fs.rmSync(pair.metaPath, { force: true });
          fs.rmSync(pair.binPath, { force: true });
          continue;
        }
        const normalized = {
          shortId: pair.shortId,
          title: stripControlChars(meta.title || '瞬贴云端分享', 120) || '瞬贴云端分享',
          mimeType:
            ALLOWED_SHARE_MIME_SET.has(meta.mimeType) || ALLOWED_VAULT_SHARE_MIME_SET.has(meta.mimeType)
              ? meta.mimeType
              : 'image/png',
          sizeBytes: stat.size,
          width: Math.max(0, Math.trunc(Number(meta.width || 0))),
          height: Math.max(0, Math.trunc(Number(meta.height || 0))),
          createdAt: Math.trunc(Number(meta.createdAt || nowMs)),
          expiresAt,
          maxViews: Math.max(0, Math.trunc(Number(meta.maxViews || 0))),
          allowDownload: meta.allowDownload !== false,
          folderSlug: isValidShareFolderSlug(meta.folderSlug) ? String(meta.folderSlug).trim() : '',
          passwordSaltHex: String(meta.passwordSaltHex || ''),
          passwordHashHex: String(meta.passwordHashHex || ''),
          manageTokenHash: String(meta.manageTokenHash || ''),
          ownerAccountId: String(meta.ownerAccountId || ''),
          viewCount: Math.max(0, Math.trunc(Number(meta.viewCount || 0))),
          lastViewedAt: Math.max(0, Math.trunc(Number(meta.lastViewedAt || 0))),
          comments: Array.isArray(meta.comments)
            ? meta.comments
                .filter((c) => c && typeof c === 'object' && typeof c.text === 'string')
                .slice(0, MAX_COMMENTS_PER_SHARE)
                .map((c, idx) => ({
                  id: stripControlChars(c.id || `cmt_${idx + 1}`, 48),
                  pinNumber: Math.max(1, Math.trunc(Number(c.pinNumber || idx + 1))),
                  author: stripControlChars(c.author || '访客', 40) || '访客',
                  text: stripControlChars(c.text, 800),
                  xPct:
                    c.xPct !== null && c.xPct !== undefined && Number.isFinite(Number(c.xPct))
                      ? Math.max(0, Math.min(100, Math.round(Number(c.xPct) * 100) / 100))
                      : null,
                  yPct:
                    c.yPct !== null && c.yPct !== undefined && Number.isFinite(Number(c.yPct))
                      ? Math.max(0, Math.min(100, Math.round(Number(c.yPct) * 100) / 100))
                      : null,
                  createdAt: Math.trunc(Number(c.createdAt || nowMs)),
                }))
            : [],
        };
        this.items.set(pair.shortId, normalized);
        this.totalBytes += stat.size;
        seenBins.add(`${pair.shortId}.bin`);
      } catch {
        // Skip corrupted share metadata file
      }
    }

    // Remove any orphan .bin payloads without valid .json metadata
    for (const name of entries) {
      if (name.endsWith('.bin') && !seenBins.has(name)) {
        const shortId = name.slice(0, -4);
        const pair = this._safeFilePair(shortId);
        if (pair) {
          try {
            fs.rmSync(pair.binPath, { force: true });
          } catch {
            // ignore
          }
        }
      }
    }
  }

  _writeMetaAtomic(record) {
    const pair = this._safeFilePair(record.shortId);
    if (!pair) throw new Error('Invalid share shortId');
    fs.mkdirSync(this.sharesDir, { recursive: true });
    const serialized = `${JSON.stringify(record, null, 2)}\n`;
    const tmp = `${pair.metaPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmp, serialized, { encoding: 'utf8', mode: 0o600 });
    try {
      fs.renameSync(tmp, pair.metaPath);
    } catch {
      fs.copyFileSync(tmp, pair.metaPath);
      fs.rmSync(tmp, { force: true });
    }
  }

  sweepExpired(nowMs = this.nowFn()) {
    let removed = 0;
    for (const [shortId, rec] of Array.from(this.items.entries())) {
      if (rec.expiresAt > 0 && nowMs >= rec.expiresAt) {
        this.deleteShare(shortId);
        removed++;
      }
    }
    return removed;
  }

  getActive(shortId, nowMs = this.nowFn()) {
    const pair = this._safeFilePair(shortId);
    if (!pair) return { status: 'invalid', record: null };
    const rec = this.items.get(pair.shortId);
    if (!rec) return { status: 'not_found', record: null };
    if (rec.expiresAt > 0 && nowMs >= rec.expiresAt) {
      this.deleteShare(pair.shortId);
      return { status: 'expired', record: null };
    }
    return { status: 'ok', record: rec, binPath: pair.binPath };
  }

  createShare({
    title,
    mimeType,
    mediaBuffer,
    password = '',
    expiresHours = DEFAULT_SHARE_EXPIRES_HOURS,
    maxViews = 0,
    allowDownload = true,
    folderSlug = '',
    width = 0,
    height = 0,
    ownerAccountId = '',
    allowVaultDocTypes = false,
    nowMs = this.nowFn(),
  }) {
    this.sweepExpired(nowMs);

    const normMime = String(mimeType || '').trim().toLowerCase();
    const baseMime = normMime.split(';')[0].trim();
    const mimeOk =
      ALLOWED_SHARE_MIME_SET.has(normMime) ||
      ALLOWED_SHARE_MIME_SET.has(baseMime) ||
      (allowVaultDocTypes &&
        (ALLOWED_VAULT_SHARE_MIME_SET.has(normMime) || ALLOWED_VAULT_SHARE_MIME_SET.has(baseMime)));
    if (!mimeOk) {
      const err = new Error(
        '不支持的分享文件类型，仅支持受信任的图片/设计/CAD/RAW、办公文档/电子书、音视频与压缩归档格式'
      );
      err.statusCode = 415;
      err.errorCode = 'UNSUPPORTED_MEDIA_TYPE';
      throw err;
    }

    if (!Buffer.isBuffer(mediaBuffer) || mediaBuffer.length === 0) {
      const err = new Error('分享文件内容不能为空');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_SHARE_PAYLOAD';
      throw err;
    }
    const perFileLimit = allowVaultDocTypes
      ? Math.max(this.maxUploadBytes, MAX_VAULT_CHUNKED_FILE_BYTES)
      : this.maxUploadBytes;
    if (mediaBuffer.length > perFileLimit) {
      const err = new Error(`单个分享文件不能超过 ${Math.round(perFileLimit / (1024 * 1024))} MB`);
      err.statusCode = 413;
      err.errorCode = 'SHARE_FILE_TOO_LARGE';
      throw err;
    }
    if (this.totalBytes + mediaBuffer.length > this.maxTotalBytes) {
      const err = new Error('云端分享存储空间已达上限，请清理旧分享或稍后再试');
      err.statusCode = 507;
      err.errorCode = 'SHARE_STORAGE_CAP_REACHED';
      throw err;
    }

    const cleanFolder = String(folderSlug || '').trim();
    if (cleanFolder && !isValidShareFolderSlug(cleanFolder)) {
      const err = new Error('团队文件夹标识仅允许使用 2–48 位英文字母、数字、连字符或下划线');
      err.statusCode = 400;
      err.errorCode = 'INVALID_FOLDER_SLUG';
      throw err;
    }

    const hrsNum = Number(expiresHours);
    if (!Number.isFinite(hrsNum) || hrsNum < MIN_SHARE_EXPIRES_HOURS || hrsNum > MAX_SHARE_EXPIRES_HOURS) {
      const err = new Error(`分享有效期必须在 ${MIN_SHARE_EXPIRES_HOURS} 至 ${MAX_SHARE_EXPIRES_HOURS} 小时之间`);
      err.statusCode = 400;
      err.errorCode = 'INVALID_EXPIRES_HOURS';
      throw err;
    }
    const expiresAt = nowMs + Math.round(hrsNum * 60 * 60 * 1000);
    const maxViewsNum = Math.trunc(Number(maxViews || 0));
    const safeMaxViews = Number.isFinite(maxViewsNum) && maxViewsNum > 0 ? Math.min(1_000_000, maxViewsNum) : 0;

    let shortId = generateShareShortId();
    while (this.items.has(shortId)) {
      shortId = generateShareShortId();
    }
    const pair = this._safeFilePair(shortId);
    if (!pair) {
      throw new Error('Failed to allocate safe share ID');
    }

    const cleanPwd = String(password || '').trim();
    let passwordSaltHex = '';
    let passwordHashHex = '';
    if (cleanPwd) {
      if (cleanPwd.length > 128) {
        const err = new Error('访问密码长度不能超过 128 位');
        err.statusCode = 400;
        err.errorCode = 'INVALID_PASSWORD';
        throw err;
      }
      passwordSaltHex = crypto.randomBytes(16).toString('hex');
      passwordHashHex = hashSharePassword(cleanPwd, passwordSaltHex);
    }

    const manageToken = crypto.randomBytes(24).toString('base64url');
    const record = {
      shortId,
      title: stripControlChars(title || '瞬贴云端分享', 120) || '瞬贴云端分享',
      mimeType: normMime,
      sizeBytes: mediaBuffer.length,
      width: Math.max(0, Math.trunc(Number(width || 0))),
      height: Math.max(0, Math.trunc(Number(height || 0))),
      createdAt: nowMs,
      expiresAt,
      maxViews: safeMaxViews,
      allowDownload: Boolean(allowDownload),
      folderSlug: cleanFolder,
      passwordSaltHex,
      passwordHashHex,
      manageTokenHash: sha256Hex(manageToken),
      ownerAccountId: String(ownerAccountId || '').trim(),
      viewCount: 0,
      lastViewedAt: 0,
      comments: [],
    };

    fs.mkdirSync(this.sharesDir, { recursive: true });
    const tmpBin = `${pair.binPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmpBin, mediaBuffer, { mode: 0o600 });
    try {
      fs.renameSync(tmpBin, pair.binPath);
    } catch {
      fs.copyFileSync(tmpBin, pair.binPath);
      fs.rmSync(tmpBin, { force: true });
    }
    this._writeMetaAtomic(record);

    this.items.set(shortId, record);
    this.totalBytes += mediaBuffer.length;
    return { record, manageToken };
  }

  incrementView(shortId, nowMs = this.nowFn()) {
    const { status, record } = this.getActive(shortId, nowMs);
    if (status !== 'ok' || !record) return null;
    record.viewCount += 1;
    record.lastViewedAt = nowMs;
    this._writeMetaAtomic(record);
    return record;
  }

  addComment(shortId, { author, text, xPct, yPct, nowMs = this.nowFn() }) {
    const { status, record } = this.getActive(shortId, nowMs);
    if (status !== 'ok' || !record) return { status, comment: null };

    const cleanText = stripControlChars(text, 800);
    if (!cleanText) {
      const err = new Error('批注内容不能为空');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_COMMENT';
      throw err;
    }
    if (record.comments.length >= MAX_COMMENTS_PER_SHARE) {
      const err = new Error('当前分享页批注数量已达上限');
      err.statusCode = 409;
      err.errorCode = 'COMMENT_LIMIT_REACHED';
      throw err;
    }

    let normX = null;
    let normY = null;
    if (xPct !== undefined && xPct !== null && xPct !== '' && yPct !== undefined && yPct !== null && yPct !== '') {
      const xn = Number(xPct);
      const yn = Number(yPct);
      if (!Number.isFinite(xn) || !Number.isFinite(yn) || xn < 0 || xn > 100 || yn < 0 || yn > 100) {
        const err = new Error('空间定点批注坐标必须在 0–100 百分比范围内');
        err.statusCode = 400;
        err.errorCode = 'INVALID_PIN_COORDS';
        throw err;
      }
      normX = Math.round(xn * 100) / 100;
      normY = Math.round(yn * 100) / 100;
    }

    const pinNumber = record.comments.length + 1;
    const comment = {
      id: `cmt_${crypto.randomBytes(6).toString('hex')}`,
      pinNumber,
      author: stripControlChars(author || '访客', 40) || '访客',
      text: cleanText,
      xPct: normX,
      yPct: normY,
      createdAt: nowMs,
    };
    record.comments.push(comment);
    this._writeMetaAtomic(record);
    return { status: 'ok', comment, record };
  }

  listByFolder(folderSlug, nowMs = this.nowFn()) {
    const clean = String(folderSlug || '').trim();
    if (!isValidShareFolderSlug(clean)) return null;
    this.sweepExpired(nowMs);
    const list = [];
    for (const rec of this.items.values()) {
      if (rec.folderSlug === clean) {
        list.push(rec);
      }
    }
    list.sort((a, b) => b.createdAt - a.createdAt);
    return list;
  }

  deleteShare(shortId) {
    const pair = this._safeFilePair(shortId);
    if (!pair) return false;
    const existing = this.items.get(pair.shortId);
    if (existing) {
      this.totalBytes = Math.max(0, this.totalBytes - Number(existing.sizeBytes || 0));
      this.items.delete(pair.shortId);
    }
    let removedDisk = false;
    for (const p of [pair.metaPath, pair.binPath]) {
      try {
        if (fs.existsSync(p)) {
          fs.rmSync(p, { force: true });
          removedDisk = true;
        }
      } catch {
        // ignore
      }
    }
    return Boolean(existing || removedDisk);
  }
}

export function normalizeVaultFolderPath(rawPath) {
  const raw = String(rawPath ?? '').trim();
  if (!raw || raw === '/') return '/';
  if (/[\u0000-\u001f\u007f\\<>:"|?*]/.test(raw)) {
    const err = new Error('文件夹路径包含非法字符');
    err.statusCode = 400;
    err.errorCode = 'INVALID_VAULT_FOLDER';
    throw err;
  }
  const rawParts = raw.split('/');
  const segments = [];
  for (const part of rawParts) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    if (trimmed === '.' || trimmed === '..') {
      const err = new Error('文件夹路径不允许包含相对上级跳转');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_FOLDER';
      throw err;
    }
    if (trimmed.length > 64) {
      const err = new Error('单级文件夹名称长度不能超过 64 个字符');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_FOLDER';
      throw err;
    }
    segments.push(trimmed);
  }
  if (segments.length === 0) return '/';
  if (segments.length > 8) {
    const err = new Error('云空间文件夹层级深度最多支持 8 层');
    err.statusCode = 400;
    err.errorCode = 'VAULT_FOLDER_TOO_DEEP';
    throw err;
  }
  const normalized = `/${segments.join('/')}`;
  if (normalized.length > 240) {
    const err = new Error('文件夹完整路径过长');
    err.statusCode = 400;
    err.errorCode = 'INVALID_VAULT_FOLDER';
    throw err;
  }
  return normalized;
}

export function sanitizeVaultFileName(rawName) {
  const trimmed = String(rawName ?? '').trim();
  if (
    !trimmed ||
    trimmed === '.' ||
    trimmed === '..' ||
    trimmed.includes('..') ||
    /[\u0000-\u001f\u007f/\\<>:"|?*]/.test(trimmed)
  ) {
    const err = new Error('文件名格式无效或包含非法字符');
    err.statusCode = 400;
    err.errorCode = 'INVALID_VAULT_FILENAME';
    throw err;
  }
  if (trimmed.length > 160) {
    const err = new Error('文件名长度不能超过 160 个字符');
    err.statusCode = 400;
    err.errorCode = 'INVALID_VAULT_FILENAME';
    throw err;
  }
  const dotIdx = trimmed.lastIndexOf('.');
  if (dotIdx <= 0 || dotIdx === trimmed.length - 1) {
    const err = new Error('上传文档必须包含受支持的文件扩展名');
    err.statusCode = 415;
    err.errorCode = 'UNSUPPORTED_VAULT_FILE_TYPE';
    throw err;
  }
  const ext = trimmed.slice(dotIdx + 1).toLowerCase();
  const canonicalMime = VAULT_ALLOWED_EXT_MIMES[ext];
  if (!canonicalMime) {
    const err = new Error(
      '不支持的云空间文件格式，已禁止可执行程序或脚本类型，支持主流文档、图片、设计/CAD/RAW、音视频及压缩归档格式'
    );
    err.statusCode = 415;
    err.errorCode = 'UNSUPPORTED_VAULT_FILE_TYPE';
    throw err;
  }
  return { fileName: trimmed, ext, mimeType: canonicalMime };
}

export function sanitizeVaultOcrText(rawText) {
  const cleaned = String(rawText ?? '').replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, '');
  if (!cleaned) return '';
  if (Buffer.byteLength(cleaned, 'utf8') <= MAX_VAULT_OCR_TEXT_BYTES) {
    return cleaned;
  }
  let out = '';
  let used = 0;
  for (const ch of cleaned) {
    const sz = Buffer.byteLength(ch, 'utf8');
    if (used + sz > MAX_VAULT_OCR_TEXT_BYTES) break;
    out += ch;
    used += sz;
  }
  return out;
}

export function sanitizeVaultTags(rawTags) {
  let list = [];
  if (Array.isArray(rawTags)) {
    list = rawTags;
  } else if (typeof rawTags === 'string' && rawTags.trim()) {
    list = rawTags.split(/[,，;\n]+/);
  }
  const seen = new Set();
  const out = [];
  for (const entry of list) {
    const clean = stripControlChars(entry, 32);
    if (!clean || seen.has(clean)) continue;
    seen.add(clean);
    out.push(clean);
    if (out.length >= 20) break;
  }
  return out;
}

function sanitizeVaultSourceDevice(rawDevice) {
  return stripControlChars(rawDevice, 64);
}

function generateVaultItemId() {
  let id = '';
  while (!VAULT_ITEM_ID_RE.test(id)) {
    id = `vlt_${crypto.randomBytes(10).toString('base64url').slice(0, 14)}`;
  }
  return id;
}

function generateVaultUploadId() {
  let id = '';
  while (!VAULT_UPLOAD_ID_RE.test(id)) {
    id = `upl_${crypto.randomBytes(10).toString('base64url').slice(0, 14)}`;
  }
  return id;
}

function generateVaultVersionId() {
  let id = '';
  while (!VAULT_VERSION_ID_RE.test(id)) {
    id = `ver_${crypto.randomBytes(9).toString('base64url').slice(0, 12)}`;
  }
  return id;
}

function buildSearchSnippet(text, terms, maxLen = 160) {
  const source = String(text || '').replace(/\s+/g, ' ').trim();
  if (!source) return '';
  const lower = source.toLowerCase();
  let bestIdx = -1;
  for (const term of terms) {
    if (!term) continue;
    const idx = lower.indexOf(term);
    if (idx >= 0 && (bestIdx < 0 || idx < bestIdx)) {
      bestIdx = idx;
    }
  }
  if (bestIdx < 0) {
    return source.length > maxLen ? `${source.slice(0, maxLen)}…` : source;
  }
  const contextBefore = 42;
  const start = Math.max(0, bestIdx - contextBefore);
  const end = Math.min(source.length, start + maxLen);
  const prefix = start > 0 ? '…' : '';
  const suffix = end < source.length ? '…' : '';
  return `${prefix}${source.slice(start, end)}${suffix}`;
}

/**
 * Persistent per-account Official OneID Personal Cloud Document Vault under `${vaultDir}/${sha256(accountId)}/`.
 * Supports legacy single-shot uploads, 4 MB chunked resumable uploads up to 500 MB, SHA-256 instant dedup,
 * last-5 version history & rollback, rename/move/batch-ZIP, OCR full-text search, and delta sync events.
 */
export class PersonalVaultStore {
  constructor(vaultDir, nowFn = () => Date.now(), options = {}) {
    this.vaultDir = path.resolve(vaultDir);
    this.nowFn = typeof nowFn === 'function' ? nowFn : () => Date.now();
    this.maxUploadBytes = Math.max(
      1024,
      Math.trunc(Number(options.maxUploadBytes || MAX_VAULT_UPLOAD_BYTES))
    );
    this.maxChunkedFileBytes = Math.max(
      this.maxUploadBytes,
      Math.trunc(Number(options.maxChunkedFileBytes || MAX_VAULT_CHUNKED_FILE_BYTES))
    );
    this.chunkSizeBytes = Math.max(
      1024,
      Math.trunc(Number(options.chunkSizeBytes || VAULT_CHUNK_SIZE_BYTES))
    );
    this.maxVersionsPerItem = Math.max(
      1,
      Math.trunc(Number(options.maxVersionsPerItem || MAX_VAULT_VERSIONS_PER_ITEM))
    );
    this.maxEventsPerAccount = Math.max(
      10,
      Math.trunc(Number(options.maxEventsPerAccount || MAX_VAULT_EVENTS_PER_ACCOUNT))
    );
    this.freeQuotaBytes = Math.max(
      1024,
      Math.trunc(Number(options.freeQuotaBytes || DEFAULT_VAULT_FREE_QUOTA_BYTES))
    );
    this.proQuotaBytes = Math.max(
      this.freeQuotaBytes,
      Math.trunc(Number(options.proQuotaBytes || DEFAULT_VAULT_PRO_QUOTA_BYTES))
    );
    this.userCache = new Map(); // accountHash -> { folders: Set<string>, items: Map<id, item>, eventSeq: number, events: [] }
    fs.mkdirSync(this.vaultDir, { recursive: true });
  }

  _accountDir(accountId) {
    const clean = String(accountId || '').trim();
    if (!clean) {
      const err = new Error('缺少有效的账号标识');
      err.statusCode = 401;
      err.errorCode = 'AUTH_REQUIRED';
      throw err;
    }
    const accountHash = sha256Hex(clean);
    const dir = path.resolve(this.vaultDir, accountHash);
    const prefix = this.vaultDir.endsWith(path.sep) ? this.vaultDir : `${this.vaultDir}${path.sep}`;
    if (!dir.startsWith(prefix)) {
      throw new Error('Invalid vault account directory');
    }
    return { accountHash, dir, indexPath: path.join(dir, 'index.json') };
  }

  _blobPath(accountDir, itemId) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      return null;
    }
    const binPath = path.resolve(accountDir, `${cleanId}.bin`);
    const prefix = accountDir.endsWith(path.sep) ? accountDir : `${accountDir}${path.sep}`;
    if (!binPath.startsWith(prefix)) {
      return null;
    }
    return binPath;
  }

  _versionsDir(accountDir) {
    const vDir = path.resolve(accountDir, 'versions');
    const prefix = accountDir.endsWith(path.sep) ? accountDir : `${accountDir}${path.sep}`;
    if (!vDir.startsWith(prefix)) {
      throw new Error('Invalid vault versions directory');
    }
    return vDir;
  }

  _versionBlobPath(accountDir, blobName) {
    const clean = String(blobName || '').trim();
    if (!/^ver_[a-zA-Z0-9_-]{8,32}\.bin$/.test(clean)) {
      return null;
    }
    const vDir = this._versionsDir(accountDir);
    const full = path.resolve(vDir, clean);
    const prefix = vDir.endsWith(path.sep) ? vDir : `${vDir}${path.sep}`;
    if (!full.startsWith(prefix)) {
      return null;
    }
    return full;
  }

  _uploadsRoot(accountDir) {
    const uRoot = path.resolve(accountDir, 'uploads');
    const prefix = accountDir.endsWith(path.sep) ? accountDir : `${accountDir}${path.sep}`;
    if (!uRoot.startsWith(prefix)) {
      throw new Error('Invalid vault uploads directory');
    }
    return uRoot;
  }

  _uploadSessionDir(accountDir, uploadId) {
    const clean = String(uploadId || '').trim();
    if (!VAULT_UPLOAD_ID_RE.test(clean)) {
      return null;
    }
    const uRoot = this._uploadsRoot(accountDir);
    const sDir = path.resolve(uRoot, clean);
    const prefix = uRoot.endsWith(path.sep) ? uRoot : `${uRoot}${path.sep}`;
    if (!sDir.startsWith(prefix)) {
      return null;
    }
    return sDir;
  }

  _publicItem(it) {
    const versions = Array.isArray(it.versions) ? it.versions.map((v) => ({ ...v })) : [];
    return {
      id: it.id,
      name: it.name,
      folderPath: it.folderPath,
      mimeType: it.mimeType,
      sizeBytes: it.sizeBytes,
      sha256: it.sha256,
      createdAt: it.createdAt,
      updatedAt: it.updatedAt,
      trashedAt: it.trashedAt,
      ocrText: it.ocrText || '',
      tags: Array.isArray(it.tags) ? [...it.tags] : [],
      sourceDevice: it.sourceDevice || '',
      versionCount: versions.length,
      versions,
    };
  }

  _loadAccountState(accountId) {
    const { accountHash, dir, indexPath } = this._accountDir(accountId);
    let state = this.userCache.get(accountHash);
    if (state) {
      return { state, dir, indexPath };
    }

    const folders = new Set(['/']);
    const items = new Map();
    let eventSeq = 0;
    const events = [];
    if (fs.existsSync(indexPath)) {
      try {
        const parsed = JSON.parse(fs.readFileSync(indexPath, 'utf8'));
        if (Array.isArray(parsed?.folders)) {
          for (const f of parsed.folders) {
            try {
              const nf = normalizeVaultFolderPath(f);
              this._addFolderWithAncestors(folders, nf);
            } catch {
              // ignore malformed stored folder
            }
          }
        }
        if (Array.isArray(parsed?.items)) {
          for (const raw of parsed.items) {
            if (!raw || typeof raw !== 'object') continue;
            const id = String(raw.id || '').trim();
            const binPath = this._blobPath(dir, id);
            if (!binPath || !fs.existsSync(binPath)) continue;
            try {
              const stat = fs.statSync(binPath);
              const { fileName, mimeType } = sanitizeVaultFileName(raw.name);
              const folderPath = normalizeVaultFolderPath(raw.folderPath || '/');
              this._addFolderWithAncestors(folders, folderPath);
              const trashedNum = Math.trunc(Number(raw.trashedAt || 0));
              const updatedAt = Math.trunc(Number(raw.updatedAt || this.nowFn()));
              const createdAt = Math.trunc(Number(raw.createdAt || updatedAt));
              const versions = [];
              if (Array.isArray(raw.versions)) {
                for (const v of raw.versions) {
                  if (!v || typeof v !== 'object') continue;
                  const versionId = String(v.versionId || '').trim();
                  const blobName = String(v.blobName || '').trim();
                  const vPath = this._versionBlobPath(dir, blobName);
                  if (!VAULT_VERSION_ID_RE.test(versionId) || !vPath || !fs.existsSync(vPath)) {
                    continue;
                  }
                  const vStat = fs.statSync(vPath);
                  versions.push({
                    versionId,
                    sizeBytes: vStat.size,
                    sha256: String(v.sha256 || ''),
                    createdAt: Math.trunc(Number(v.createdAt || updatedAt)),
                    blobName,
                  });
                }
              }
              items.set(id, {
                id,
                name: fileName,
                folderPath,
                mimeType: String(raw.mimeType || mimeType),
                sizeBytes: stat.size,
                sha256: String(raw.sha256 || ''),
                createdAt,
                updatedAt,
                trashedAt: trashedNum > 0 ? trashedNum : null,
                ocrText: sanitizeVaultOcrText(raw.ocrText || ''),
                tags: sanitizeVaultTags(raw.tags || []),
                sourceDevice: sanitizeVaultSourceDevice(raw.sourceDevice || ''),
                versions: versions.slice(0, this.maxVersionsPerItem),
              });
            } catch {
              // ignore malformed item entry
            }
          }
        }
        eventSeq = Math.max(0, Math.trunc(Number(parsed?.eventSeq || 0)));
        if (Array.isArray(parsed?.events)) {
          for (const ev of parsed.events.slice(-this.maxEventsPerAccount)) {
            if (!ev || typeof ev !== 'object') continue;
            const seq = Math.trunc(Number(ev.seq || 0));
            if (seq <= 0) continue;
            eventSeq = Math.max(eventSeq, seq);
            events.push({ ...ev, seq });
          }
        }
      } catch {
        // start fresh if index is corrupted
      }
    }
    state = { folders, items, eventSeq, events };
    this.userCache.set(accountHash, state);
    return { state, dir, indexPath };
  }

  _addFolderWithAncestors(folderSet, normFolder) {
    folderSet.add('/');
    if (normFolder === '/') return;
    const parts = normFolder.split('/').filter(Boolean);
    let cur = '';
    for (const seg of parts) {
      cur += `/${seg}`;
      folderSet.add(cur);
    }
  }

  _pushEvent(state, { type, itemId = '', itemName = '', folderPath = '/', sourceDevice = '', extra = null, nowMs = this.nowFn() }) {
    state.eventSeq = Math.trunc(Number(state.eventSeq || 0)) + 1;
    const event = {
      seq: state.eventSeq,
      type: String(type || 'update'),
      itemId: String(itemId || ''),
      itemName: String(itemName || ''),
      folderPath: String(folderPath || '/'),
      sourceDevice: sanitizeVaultSourceDevice(sourceDevice || ''),
      createdAt: Math.trunc(Number(nowMs || this.nowFn())),
      ...(extra && typeof extra === 'object' ? extra : {}),
    };
    state.events.push(event);
    if (state.events.length > this.maxEventsPerAccount) {
      state.events = state.events.slice(-this.maxEventsPerAccount);
    }
    return event;
  }

  _snapshotPreviousVersion(dir, item, nowMs) {
    const binPath = this._blobPath(dir, item.id);
    if (!binPath || !fs.existsSync(binPath)) return null;
    const vDir = this._versionsDir(dir);
    fs.mkdirSync(vDir, { recursive: true });
    let versionId = generateVaultVersionId();
    const existingIds = new Set((item.versions || []).map((v) => v.versionId));
    while (existingIds.has(versionId)) {
      versionId = generateVaultVersionId();
    }
    const blobName = `${versionId}.bin`;
    const dstPath = this._versionBlobPath(dir, blobName);
    if (!dstPath) return null;
    const tmpPath = `${dstPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.copyFileSync(binPath, tmpPath);
    try {
      fs.renameSync(tmpPath, dstPath);
    } catch {
      fs.copyFileSync(tmpPath, dstPath);
      fs.rmSync(tmpPath, { force: true });
    }
    const entry = {
      versionId,
      sizeBytes: Number(item.sizeBytes || fs.statSync(dstPath).size),
      sha256: String(item.sha256 || ''),
      createdAt: Math.trunc(Number(item.updatedAt || nowMs)),
      blobName,
    };
    if (!Array.isArray(item.versions)) item.versions = [];
    item.versions.unshift(entry);
    while (item.versions.length > this.maxVersionsPerItem) {
      const oldest = item.versions.pop();
      if (oldest?.blobName) {
        const oldPath = this._versionBlobPath(dir, oldest.blobName);
        if (oldPath && fs.existsSync(oldPath)) {
          try {
            fs.rmSync(oldPath, { force: true });
          } catch {
            // ignore
          }
        }
      }
    }
    return entry;
  }

  _saveAccountStateAtomic(dir, indexPath, state) {
    fs.mkdirSync(dir, { recursive: true });
    const allFolders = Array.from(state.folders).sort();
    const allItems = Array.from(state.items.values()).sort((a, b) => b.updatedAt - a.updatedAt);
    const payload = `${JSON.stringify(
      {
        version: 2,
        folders: allFolders,
        items: allItems,
        eventSeq: state.eventSeq || 0,
        events: (state.events || []).slice(-this.maxEventsPerAccount),
      },
      null,
      2
    )}\n`;
    const tmp = `${indexPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmp, payload, { encoding: 'utf8', mode: 0o600 });
    try {
      fs.renameSync(tmp, indexPath);
    } catch {
      fs.copyFileSync(tmp, indexPath);
      fs.rmSync(tmp, { force: true });
    }
  }

  _computeUsage(state) {
    let usedBytes = 0;
    let itemCount = 0;
    let trashCount = 0;
    for (const it of state.items.values()) {
      usedBytes += Number(it.sizeBytes || 0);
      if (it.trashedAt) {
        trashCount += 1;
      } else {
        itemCount += 1;
      }
    }
    return { usedBytes, itemCount, trashCount };
  }

  getQuotaSummary(accountId, isPro) {
    const { state } = this._loadAccountState(accountId);
    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;
    return {
      isPro: Boolean(isPro),
      usedBytes: usage.usedBytes,
      quotaBytes,
      itemCount: usage.itemCount,
      trashCount: usage.trashCount,
    };
  }

  listFolder(accountId, { folder = '/', includeTrash = false, trashOnly = false, isPro = false } = {}) {
    const normFolder = normalizeVaultFolderPath(folder);
    const { state } = this._loadAccountState(accountId);
    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;
    const allFolders = Array.from(state.folders).sort();

    const childFolders = [];
    const prefix = normFolder === '/' ? '/' : `${normFolder}/`;
    for (const fp of allFolders) {
      if (fp === '/' || fp === normFolder || !fp.startsWith(prefix)) continue;
      const rest = fp.slice(prefix.length);
      if (!rest.includes('/')) {
        childFolders.push({ name: rest, path: fp });
      }
    }

    const items = [];
    for (const it of state.items.values()) {
      if (trashOnly) {
        if (it.trashedAt) items.push(this._publicItem(it));
        continue;
      }
      if (!it.trashedAt) {
        if (it.folderPath === normFolder) {
          items.push(this._publicItem(it));
        }
      } else if (includeTrash) {
        if (normFolder === '/' || it.folderPath === normFolder) {
          items.push(this._publicItem(it));
        }
      }
    }
    items.sort((a, b) => b.updatedAt - a.updatedAt || a.name.localeCompare(b.name));

    return {
      folder: normFolder,
      folders: childFolders,
      allFolders,
      items,
      usedBytes: usage.usedBytes,
      quotaBytes,
      itemCount: usage.itemCount,
      trashCount: usage.trashCount,
    };
  }

  mkdir(accountId, rawFolderPath) {
    const normFolder = normalizeVaultFolderPath(rawFolderPath);
    if (normFolder === '/') {
      const { state } = this._loadAccountState(accountId);
      return { folderPath: '/', created: false, allFolders: Array.from(state.folders).sort() };
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const existed = state.folders.has(normFolder);
    this._addFolderWithAncestors(state.folders, normFolder);
    this._saveAccountStateAtomic(dir, indexPath, state);
    return {
      folderPath: normFolder,
      created: !existed,
      allFolders: Array.from(state.folders).sort(),
    };
  }

  uploadFile(
    accountId,
    {
      name,
      folderPath = '/',
      dataBuffer,
      overwrite = true,
      ocrText = undefined,
      tags = undefined,
      sourceDevice = '',
      isPro = false,
      nowMs = this.nowFn(),
    }
  ) {
    const { fileName, mimeType } = sanitizeVaultFileName(name);
    const normFolder = normalizeVaultFolderPath(folderPath);
    if (!Buffer.isBuffer(dataBuffer) || dataBuffer.length === 0) {
      const err = new Error('上传文档内容不能为空');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_VAULT_FILE';
      throw err;
    }
    if (dataBuffer.length > this.maxUploadBytes) {
      const err = new Error(
        `单个上传文档不能超过 ${Math.round(this.maxUploadBytes / (1024 * 1024))} MB`
      );
      err.statusCode = 413;
      err.errorCode = 'VAULT_FILE_TOO_LARGE';
      throw err;
    }

    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;

    let existingItem = null;
    if (overwrite !== false) {
      for (const it of state.items.values()) {
        if (!it.trashedAt && it.folderPath === normFolder && it.name === fileName) {
          existingItem = it;
          break;
        }
      }
    }

    const replacedBytes = existingItem ? Number(existingItem.sizeBytes || 0) : 0;
    if (usage.usedBytes - replacedBytes + dataBuffer.length > quotaBytes) {
      const err = new Error('个人云空间容量不足，请清理回收站或升级专业版扩容至 5 GB');
      err.statusCode = 507;
      err.errorCode = 'VAULT_QUOTA_EXCEEDED';
      throw err;
    }

    let itemId = existingItem ? existingItem.id : generateVaultItemId();
    if (!existingItem) {
      while (state.items.has(itemId)) {
        itemId = generateVaultItemId();
      }
    }
    const binPath = this._blobPath(dir, itemId);
    if (!binPath) {
      throw new Error('Failed to allocate safe vault item path');
    }

    fs.mkdirSync(dir, { recursive: true });
    if (existingItem) {
      this._snapshotPreviousVersion(dir, existingItem, nowMs);
    }

    const tmpBin = `${binPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmpBin, dataBuffer, { mode: 0o600 });
    try {
      fs.renameSync(tmpBin, binPath);
    } catch {
      fs.copyFileSync(tmpBin, binPath);
      fs.rmSync(tmpBin, { force: true });
    }

    const digest = crypto.createHash('sha256').update(dataBuffer).digest('hex');
    const cleanDevice = sanitizeVaultSourceDevice(sourceDevice || existingItem?.sourceDevice || '');
    const item = {
      id: itemId,
      name: fileName,
      folderPath: normFolder,
      mimeType,
      sizeBytes: dataBuffer.length,
      sha256: digest,
      createdAt: existingItem?.createdAt || nowMs,
      updatedAt: nowMs,
      trashedAt: null,
      ocrText:
        ocrText !== undefined
          ? sanitizeVaultOcrText(ocrText)
          : existingItem?.ocrText || '',
      tags:
        tags !== undefined
          ? sanitizeVaultTags(tags)
          : Array.isArray(existingItem?.tags)
            ? [...existingItem.tags]
            : [],
      sourceDevice: cleanDevice,
      versions: Array.isArray(existingItem?.versions) ? existingItem.versions : [],
    };
    this._addFolderWithAncestors(state.folders, normFolder);
    state.items.set(itemId, item);
    this._pushEvent(state, {
      type: 'upload',
      itemId,
      itemName: fileName,
      folderPath: normFolder,
      sourceDevice: cleanDevice,
      extra: { sizeBytes: dataBuffer.length, overwritten: Boolean(existingItem) },
      nowMs,
    });
    this._saveAccountStateAtomic(dir, indexPath, state);

    const nextUsage = this._computeUsage(state);
    return {
      item: this._publicItem(item),
      usedBytes: nextUsage.usedBytes,
      quotaBytes,
      itemCount: nextUsage.itemCount,
      trashCount: nextUsage.trashCount,
    };
  }

  _scanReceivedChunks(sessionDir, meta) {
    const received = [];
    for (let idx = 0; idx < meta.totalChunks; idx++) {
      const partPath = path.join(sessionDir, `${idx}.part`);
      if (!fs.existsSync(partPath)) continue;
      const expectedSize =
        idx === meta.totalChunks - 1
          ? meta.totalBytes - idx * meta.chunkSize
          : meta.chunkSize;
      try {
        const st = fs.statSync(partPath);
        if (st.size === expectedSize) {
          received.push(idx);
        }
      } catch {
        // ignore unreadable part
      }
    }
    return received;
  }

  _findReusableUploadSession(dir, { folder, fileName, totalBytes, sha256 }) {
    const uRoot = this._uploadsRoot(dir);
    if (!fs.existsSync(uRoot)) return null;
    let entries = [];
    try {
      entries = fs.readdirSync(uRoot);
    } catch {
      return null;
    }
    for (const uploadId of entries) {
      if (!VAULT_UPLOAD_ID_RE.test(uploadId)) continue;
      const sDir = this._uploadSessionDir(dir, uploadId);
      if (!sDir) continue;
      const metaPath = path.join(sDir, 'meta.json');
      if (!fs.existsSync(metaPath)) continue;
      try {
        const meta = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
        if (
          meta &&
          meta.uploadId === uploadId &&
          meta.folder === folder &&
          meta.fileName === fileName &&
          Number(meta.totalBytes) === totalBytes &&
          String(meta.sha256 || '').toLowerCase() === sha256
        ) {
          return { uploadId, sessionDir: sDir, metaPath, meta };
        }
      } catch {
        // skip corrupted session
      }
    }
    return null;
  }

  initChunkedUpload(
    accountId,
    {
      folder = '/',
      fileName = '',
      totalBytes = 0,
      sha256 = '',
      ocrText = undefined,
      tags = undefined,
      sourceDevice = '',
      overwrite = true,
      isPro = false,
      nowMs = this.nowFn(),
    }
  ) {
    const { fileName: safeName, mimeType } = sanitizeVaultFileName(fileName);
    const normFolder = normalizeVaultFolderPath(folder);
    const byteLen = Math.trunc(Number(totalBytes));
    if (!Number.isFinite(byteLen) || byteLen <= 0) {
      const err = new Error('上传文档体积必须为正整数');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_VAULT_FILE';
      throw err;
    }
    if (byteLen > this.maxChunkedFileBytes) {
      const err = new Error(
        `分片上传单个文件不能超过 ${Math.round(this.maxChunkedFileBytes / (1024 * 1024))} MB`
      );
      err.statusCode = 413;
      err.errorCode = 'VAULT_FILE_TOO_LARGE';
      throw err;
    }
    const normSha = String(sha256 || '').trim().toLowerCase();
    if (!VAULT_SHA256_RE.test(normSha)) {
      const err = new Error('缺少有效的 64 位 SHA-256 校验摘要');
      err.statusCode = 400;
      err.errorCode = 'INVALID_SHA256';
      throw err;
    }

    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;

    let existingTarget = null;
    if (overwrite !== false) {
      for (const it of state.items.values()) {
        if (!it.trashedAt && it.folderPath === normFolder && it.name === safeName) {
          existingTarget = it;
          break;
        }
      }
    }

    const replacedBytes = existingTarget ? Number(existingTarget.sizeBytes || 0) : 0;
    const cleanOcr = ocrText !== undefined ? sanitizeVaultOcrText(ocrText) : undefined;
    const cleanTags = tags !== undefined ? sanitizeVaultTags(tags) : undefined;
    const cleanDevice = sanitizeVaultSourceDevice(sourceDevice || '');

    // Check active verified blob for 0-byte SHA-256 instant deduplication (秒传)
    let matchedBlobItem = null;
    let matchedBlobPath = null;
    for (const it of state.items.values()) {
      if (it.trashedAt) continue;
      if (String(it.sha256 || '').toLowerCase() !== normSha || Number(it.sizeBytes) !== byteLen) {
        continue;
      }
      const p = this._blobPath(dir, it.id);
      if (!p || !fs.existsSync(p)) continue;
      try {
        if (fs.statSync(p).size === byteLen) {
          matchedBlobItem = it;
          matchedBlobPath = p;
          break;
        }
      } catch {
        // continue
      }
    }

    if (matchedBlobItem && matchedBlobPath) {
      // Exact same item & location -> update metadata in place (0 extra quota)
      if (existingTarget && existingTarget.id === matchedBlobItem.id) {
        if (cleanOcr !== undefined) existingTarget.ocrText = cleanOcr;
        if (cleanTags !== undefined) existingTarget.tags = cleanTags;
        if (cleanDevice) existingTarget.sourceDevice = cleanDevice;
        existingTarget.updatedAt = nowMs;
        this._pushEvent(state, {
          type: 'upload',
          itemId: existingTarget.id,
          itemName: existingTarget.name,
          folderPath: existingTarget.folderPath,
          sourceDevice: existingTarget.sourceDevice,
          extra: { sizeBytes: existingTarget.sizeBytes, instantDedup: true },
          nowMs,
        });
        this._saveAccountStateAtomic(dir, indexPath, state);
        return {
          instantDedup: true,
          item: this._publicItem(existingTarget),
          quota: this.getQuotaSummary(accountId, isPro),
        };
      }

      if (usage.usedBytes - replacedBytes + byteLen > quotaBytes) {
        const err = new Error('个人云空间容量不足，请清理回收站或升级专业版扩容至 5 GB');
        err.statusCode = 507;
        err.errorCode = 'VAULT_QUOTA_EXCEEDED';
        throw err;
      }

      let itemId = existingTarget ? existingTarget.id : generateVaultItemId();
      if (!existingTarget) {
        while (state.items.has(itemId)) {
          itemId = generateVaultItemId();
        }
      }
      const targetBinPath = this._blobPath(dir, itemId);
      if (!targetBinPath) {
        throw new Error('Failed to allocate safe vault item path');
      }
      fs.mkdirSync(dir, { recursive: true });
      if (existingTarget) {
        this._snapshotPreviousVersion(dir, existingTarget, nowMs);
      }
      const tmpBin = `${targetBinPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
      fs.copyFileSync(matchedBlobPath, tmpBin);
      try {
        fs.renameSync(tmpBin, targetBinPath);
      } catch {
        fs.copyFileSync(tmpBin, targetBinPath);
        fs.rmSync(tmpBin, { force: true });
      }
      const item = {
        id: itemId,
        name: safeName,
        folderPath: normFolder,
        mimeType,
        sizeBytes: byteLen,
        sha256: normSha,
        createdAt: existingTarget?.createdAt || nowMs,
        updatedAt: nowMs,
        trashedAt: null,
        ocrText: cleanOcr !== undefined ? cleanOcr : matchedBlobItem.ocrText || '',
        tags: cleanTags !== undefined ? cleanTags : [...(matchedBlobItem.tags || [])],
        sourceDevice: cleanDevice || existingTarget?.sourceDevice || '',
        versions: Array.isArray(existingTarget?.versions) ? existingTarget.versions : [],
      };
      this._addFolderWithAncestors(state.folders, normFolder);
      state.items.set(itemId, item);
      this._pushEvent(state, {
        type: 'upload',
        itemId,
        itemName: safeName,
        folderPath: normFolder,
        sourceDevice: item.sourceDevice,
        extra: { sizeBytes: byteLen, instantDedup: true },
        nowMs,
      });
      this._saveAccountStateAtomic(dir, indexPath, state);
      return {
        instantDedup: true,
        item: this._publicItem(item),
        quota: this.getQuotaSummary(accountId, isPro),
      };
    }

    if (usage.usedBytes - replacedBytes + byteLen > quotaBytes) {
      const err = new Error('个人云空间容量不足，请清理回收站或升级专业版扩容至 5 GB');
      err.statusCode = 507;
      err.errorCode = 'VAULT_QUOTA_EXCEEDED';
      throw err;
    }

    // Resume matching incomplete session if present
    const reusable = this._findReusableUploadSession(dir, {
      folder: normFolder,
      fileName: safeName,
      totalBytes: byteLen,
      sha256: normSha,
    });
    if (reusable) {
      if (cleanOcr !== undefined) reusable.meta.ocrText = cleanOcr;
      if (cleanTags !== undefined) reusable.meta.tags = cleanTags;
      if (cleanDevice) reusable.meta.sourceDevice = cleanDevice;
      reusable.meta.updatedAt = nowMs;
      fs.writeFileSync(reusable.metaPath, `${JSON.stringify(reusable.meta, null, 2)}\n`, {
        encoding: 'utf8',
        mode: 0o600,
      });
      const receivedChunks = this._scanReceivedChunks(reusable.sessionDir, reusable.meta);
      return {
        instantDedup: false,
        resumed: true,
        uploadId: reusable.uploadId,
        chunkSize: reusable.meta.chunkSize,
        totalChunks: reusable.meta.totalChunks,
        receivedChunks,
      };
    }

    const chunkSize = this.chunkSizeBytes;
    const totalChunks = Math.ceil(byteLen / chunkSize);
    const uRoot = this._uploadsRoot(dir);
    fs.mkdirSync(uRoot, { recursive: true });
    let uploadId = generateVaultUploadId();
    while (fs.existsSync(path.join(uRoot, uploadId))) {
      uploadId = generateVaultUploadId();
    }
    const sessionDir = this._uploadSessionDir(dir, uploadId);
    fs.mkdirSync(sessionDir, { recursive: true });
    const meta = {
      uploadId,
      folder: normFolder,
      fileName: safeName,
      mimeType,
      totalBytes: byteLen,
      sha256: normSha,
      chunkSize,
      totalChunks,
      overwrite: overwrite !== false,
      ocrText: cleanOcr,
      tags: cleanTags,
      sourceDevice: cleanDevice,
      createdAt: nowMs,
      updatedAt: nowMs,
    };
    const metaPath = path.join(sessionDir, 'meta.json');
    fs.writeFileSync(metaPath, `${JSON.stringify(meta, null, 2)}\n`, {
      encoding: 'utf8',
      mode: 0o600,
    });

    return {
      instantDedup: false,
      resumed: false,
      uploadId,
      chunkSize,
      totalChunks,
      receivedChunks: [],
    };
  }

  saveUploadChunk(accountId, { uploadId, chunkIndex, chunkBuffer, chunkSha256 = '', nowMs = this.nowFn() }) {
    const { dir } = this._loadAccountState(accountId);
    const sessionDir = this._uploadSessionDir(dir, uploadId);
    if (!sessionDir) {
      const err = new Error('上传会话标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_UPLOAD_ID';
      throw err;
    }
    const metaPath = path.join(sessionDir, 'meta.json');
    if (!fs.existsSync(metaPath)) {
      const err = new Error('未找到对应的分片上传会话，请重新初始化上传');
      err.statusCode = 404;
      err.errorCode = 'UPLOAD_SESSION_NOT_FOUND';
      throw err;
    }
    const meta = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
    const idx = Number(chunkIndex);
    if (!Number.isInteger(idx) || idx < 0 || idx >= meta.totalChunks) {
      const err = new Error('分片序号超出范围');
      err.statusCode = 400;
      err.errorCode = 'INVALID_CHUNK_INDEX';
      throw err;
    }
    if (!Buffer.isBuffer(chunkBuffer) || chunkBuffer.length === 0) {
      const err = new Error('分片内容不能为空');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_CHUNK';
      throw err;
    }
    const expectedBytes =
      idx === meta.totalChunks - 1
        ? meta.totalBytes - idx * meta.chunkSize
        : meta.chunkSize;
    if (chunkBuffer.length !== expectedBytes) {
      const err = new Error(`分片 #${idx} 大小不匹配（预期 ${expectedBytes} 字节，实际 ${chunkBuffer.length} 字节）`);
      err.statusCode = 400;
      err.errorCode = 'INVALID_CHUNK_SIZE';
      throw err;
    }
    const normChunkSha = String(chunkSha256 || '').trim().toLowerCase();
    if (normChunkSha) {
      if (!VAULT_SHA256_RE.test(normChunkSha)) {
        const err = new Error('分片校验摘要格式无效');
        err.statusCode = 400;
        err.errorCode = 'INVALID_CHUNK_SHA256';
        throw err;
      }
      const actualSha = crypto.createHash('sha256').update(chunkBuffer).digest('hex');
      if (actualSha !== normChunkSha) {
        const err = new Error(`分片 #${idx} 完整性校验未通过，请重试该分片`);
        err.statusCode = 400;
        err.errorCode = 'CHUNK_HASH_MISMATCH';
        throw err;
      }
    }

    const partPath = path.join(sessionDir, `${idx}.part`);
    const tmpPart = `${partPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmpPart, chunkBuffer, { mode: 0o600 });
    try {
      fs.renameSync(tmpPart, partPath);
    } catch {
      fs.copyFileSync(tmpPart, partPath);
      fs.rmSync(tmpPart, { force: true });
    }
    meta.updatedAt = nowMs;
    try {
      fs.writeFileSync(metaPath, `${JSON.stringify(meta, null, 2)}\n`, { encoding: 'utf8', mode: 0o600 });
    } catch {
      // non-fatal timestamp touch
    }

    const receivedChunks = this._scanReceivedChunks(sessionDir, meta);
    return {
      uploadId: meta.uploadId,
      chunkIndex: idx,
      receivedChunks,
      totalChunks: meta.totalChunks,
    };
  }

  completeChunkedUpload(accountId, { uploadId, isPro = false, nowMs = this.nowFn() }) {
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const sessionDir = this._uploadSessionDir(dir, uploadId);
    if (!sessionDir) {
      const err = new Error('上传会话标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_UPLOAD_ID';
      throw err;
    }
    const metaPath = path.join(sessionDir, 'meta.json');
    if (!fs.existsSync(metaPath)) {
      const err = new Error('未找到对应的分片上传会话');
      err.statusCode = 404;
      err.errorCode = 'UPLOAD_SESSION_NOT_FOUND';
      throw err;
    }
    const meta = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
    const received = new Set(this._scanReceivedChunks(sessionDir, meta));
    const missingChunks = [];
    for (let idx = 0; idx < meta.totalChunks; idx++) {
      if (!received.has(idx)) missingChunks.push(idx);
    }
    if (missingChunks.length > 0) {
      const err = new Error(`尚有 ${missingChunks.length} 个分片未上传完成`);
      err.statusCode = 400;
      err.errorCode = 'INCOMPLETE_UPLOAD';
      err.missingChunks = missingChunks;
      throw err;
    }

    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;
    let existingTarget = null;
    if (meta.overwrite !== false) {
      for (const it of state.items.values()) {
        if (!it.trashedAt && it.folderPath === meta.folder && it.name === meta.fileName) {
          existingTarget = it;
          break;
        }
      }
    }
    const replacedBytes = existingTarget ? Number(existingTarget.sizeBytes || 0) : 0;
    if (usage.usedBytes - replacedBytes + meta.totalBytes > quotaBytes) {
      const err = new Error('个人云空间容量不足，请清理回收站或升级专业版扩容至 5 GB');
      err.statusCode = 507;
      err.errorCode = 'VAULT_QUOTA_EXCEEDED';
      throw err;
    }

    // Stream chunks sequentially into temp file while computing SHA-256 (O(chunkSize) RAM)
    fs.mkdirSync(dir, { recursive: true });
    const tmpAssembled = path.join(
      dir,
      `.assemble_${meta.uploadId}_${process.pid}_${crypto.randomBytes(4).toString('hex')}.tmp`
    );
    const hasher = crypto.createHash('sha256');
    let assembledBytes = 0;
    let fd = null;
    try {
      fd = fs.openSync(tmpAssembled, 'w', 0o600);
      for (let idx = 0; idx < meta.totalChunks; idx++) {
        const partBuf = fs.readFileSync(path.join(sessionDir, `${idx}.part`));
        hasher.update(partBuf);
        fs.writeSync(fd, partBuf, 0, partBuf.length);
        assembledBytes += partBuf.length;
      }
    } catch (err) {
      if (fd !== null) {
        try {
          fs.closeSync(fd);
        } catch {
          // ignore
        }
      }
      try {
        fs.rmSync(tmpAssembled, { force: true });
      } catch {
        // ignore
      }
      throw err;
    }
    fs.closeSync(fd);

    const finalDigest = hasher.digest('hex');
    if (assembledBytes !== meta.totalBytes || finalDigest !== String(meta.sha256).toLowerCase()) {
      try {
        fs.rmSync(tmpAssembled, { force: true });
      } catch {
        // ignore
      }
      const err = new Error('合并后的文件完整性校验失败，请重新上传');
      err.statusCode = 400;
      err.errorCode = 'VAULT_HASH_MISMATCH';
      throw err;
    }

    let itemId = existingTarget ? existingTarget.id : generateVaultItemId();
    if (!existingTarget) {
      while (state.items.has(itemId)) {
        itemId = generateVaultItemId();
      }
    }
    const binPath = this._blobPath(dir, itemId);
    if (!binPath) {
      fs.rmSync(tmpAssembled, { force: true });
      throw new Error('Failed to allocate safe vault item path');
    }

    if (existingTarget) {
      this._snapshotPreviousVersion(dir, existingTarget, nowMs);
    }

    try {
      fs.renameSync(tmpAssembled, binPath);
    } catch {
      fs.copyFileSync(tmpAssembled, binPath);
      fs.rmSync(tmpAssembled, { force: true });
    }

    const item = {
      id: itemId,
      name: meta.fileName,
      folderPath: meta.folder,
      mimeType: meta.mimeType,
      sizeBytes: assembledBytes,
      sha256: finalDigest,
      createdAt: existingTarget?.createdAt || nowMs,
      updatedAt: nowMs,
      trashedAt: null,
      ocrText:
        meta.ocrText !== undefined
          ? sanitizeVaultOcrText(meta.ocrText)
          : existingTarget?.ocrText || '',
      tags:
        meta.tags !== undefined
          ? sanitizeVaultTags(meta.tags)
          : Array.isArray(existingTarget?.tags)
            ? [...existingTarget.tags]
            : [],
      sourceDevice: sanitizeVaultSourceDevice(meta.sourceDevice || existingTarget?.sourceDevice || ''),
      versions: Array.isArray(existingTarget?.versions) ? existingTarget.versions : [],
    };
    this._addFolderWithAncestors(state.folders, meta.folder);
    state.items.set(itemId, item);
    this._pushEvent(state, {
      type: 'upload',
      itemId,
      itemName: item.name,
      folderPath: item.folderPath,
      sourceDevice: item.sourceDevice,
      extra: { sizeBytes: assembledBytes, chunked: true, overwritten: Boolean(existingTarget) },
      nowMs,
    });
    this._saveAccountStateAtomic(dir, indexPath, state);

    try {
      fs.rmSync(sessionDir, { recursive: true, force: true });
    } catch {
      // best-effort cleanup
    }

    return {
      item: this._publicItem(item),
      quota: this.getQuotaSummary(accountId, isPro),
    };
  }

  renameItem(accountId, itemId, newName, { nowMs = this.nowFn() } = {}) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      const err = new Error('文档标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_ITEM_ID';
      throw err;
    }
    const { fileName: safeNewName, mimeType } = sanitizeVaultFileName(newName);
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item || item.trashedAt) {
      const err = new Error('未找到对应的云空间文档');
      err.statusCode = 404;
      err.errorCode = 'VAULT_ITEM_NOT_FOUND';
      throw err;
    }
    for (const other of state.items.values()) {
      if (
        other.id !== item.id &&
        !other.trashedAt &&
        other.folderPath === item.folderPath &&
        other.name === safeNewName
      ) {
        const err = new Error(`当前目录下已存在同名文档「${safeNewName}」`);
        err.statusCode = 409;
        err.errorCode = 'VAULT_NAME_CONFLICT';
        throw err;
      }
    }
    const oldName = item.name;
    item.name = safeNewName;
    item.mimeType = mimeType;
    item.updatedAt = nowMs;
    this._pushEvent(state, {
      type: 'rename',
      itemId: item.id,
      itemName: safeNewName,
      folderPath: item.folderPath,
      sourceDevice: item.sourceDevice,
      extra: { oldName, newName: safeNewName },
      nowMs,
    });
    this._saveAccountStateAtomic(dir, indexPath, state);
    return { item: this._publicItem(item) };
  }

  moveItems(accountId, itemIds, targetFolder, { nowMs = this.nowFn() } = {}) {
    const normTarget = normalizeVaultFolderPath(targetFolder);
    const rawList = Array.isArray(itemIds) ? itemIds : [];
    const uniqueIds = [...new Set(rawList.map((id) => String(id || '').trim()).filter(Boolean))];
    if (uniqueIds.length === 0) {
      const err = new Error('请选择至少一个要移动的文档');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_ITEM_LIST';
      throw err;
    }
    for (const id of uniqueIds) {
      if (!VAULT_ITEM_ID_RE.test(id)) {
        const err = new Error(`无效的文档标识：${id}`);
        err.statusCode = 400;
        err.errorCode = 'INVALID_VAULT_ITEM_ID';
        throw err;
      }
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const targetItems = [];
    for (const id of uniqueIds) {
      const it = state.items.get(id);
      if (!it || it.trashedAt) {
        const err = new Error('所选文档不存在或已在回收站中');
        err.statusCode = 404;
        err.errorCode = 'VAULT_ITEM_NOT_FOUND';
        throw err;
      }
      targetItems.push(it);
    }

    const movingIdSet = new Set(uniqueIds);
    const occupiedNames = new Set();
    for (const existing of state.items.values()) {
      if (!existing.trashedAt && existing.folderPath === normTarget && !movingIdSet.has(existing.id)) {
        occupiedNames.add(existing.name);
      }
    }
    for (const it of targetItems) {
      if (occupiedNames.has(it.name)) {
        const err = new Error(`目标目录「${normTarget}」下已存在同名文档「${it.name}」`);
        err.statusCode = 409;
        err.errorCode = 'VAULT_NAME_CONFLICT';
        throw err;
      }
      occupiedNames.add(it.name);
    }

    this._addFolderWithAncestors(state.folders, normTarget);
    const moved = [];
    for (const it of targetItems) {
      const fromFolder = it.folderPath;
      it.folderPath = normTarget;
      it.updatedAt = nowMs;
      moved.push(this._publicItem(it));
      this._pushEvent(state, {
        type: 'move',
        itemId: it.id,
        itemName: it.name,
        folderPath: normTarget,
        sourceDevice: it.sourceDevice,
        extra: { fromFolder, targetFolder: normTarget },
        nowMs,
      });
    }
    this._saveAccountStateAtomic(dir, indexPath, state);
    return {
      targetFolder: normTarget,
      movedCount: moved.length,
      items: moved,
      allFolders: Array.from(state.folders).sort(),
    };
  }

  buildBatchZip(accountId, itemIds) {
    const rawList = Array.isArray(itemIds) ? itemIds : [];
    const uniqueIds = [...new Set(rawList.map((id) => String(id || '').trim()).filter(Boolean))];
    if (uniqueIds.length === 0) {
      const err = new Error('请选择至少一个要打包下载的文档');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_ITEM_LIST';
      throw err;
    }
    if (uniqueIds.length > MAX_VAULT_BATCH_ZIP_ITEMS) {
      const err = new Error(`单次批量打包最多支持 ${MAX_VAULT_BATCH_ZIP_ITEMS} 个文档`);
      err.statusCode = 400;
      err.errorCode = 'BATCH_ZIP_TOO_MANY_ITEMS';
      throw err;
    }
    const { state, dir } = this._loadAccountState(accountId);
    const entries = [];
    const usedArchiveNames = new Set();
    let totalBytes = 0;

    for (const id of uniqueIds) {
      if (!VAULT_ITEM_ID_RE.test(id)) {
        const err = new Error('文档标识无效');
        err.statusCode = 400;
        err.errorCode = 'INVALID_VAULT_ITEM_ID';
        throw err;
      }
      const it = state.items.get(id);
      if (!it) continue;
      const binPath = this._blobPath(dir, id);
      if (!binPath || !fs.existsSync(binPath)) continue;
      const buf = fs.readFileSync(binPath);
      totalBytes += buf.length;
      if (totalBytes > MAX_VAULT_BATCH_ZIP_BYTES) {
        const err = new Error(
          `批量打包总大小不能超过 ${Math.round(MAX_VAULT_BATCH_ZIP_BYTES / (1024 * 1024))} MB`
        );
        err.statusCode = 413;
        err.errorCode = 'BATCH_ZIP_TOO_LARGE';
        throw err;
      }

      const relPrefix = it.folderPath && it.folderPath !== '/' ? `${it.folderPath.replace(/^\/+/, '')}/` : '';
      let archiveName = `${relPrefix}${it.name}`;
      if (usedArchiveNames.has(archiveName)) {
        const dotIdx = it.name.lastIndexOf('.');
        const stem = dotIdx > 0 ? it.name.slice(0, dotIdx) : it.name;
        const ext = dotIdx > 0 ? it.name.slice(dotIdx) : '';
        let n = 2;
        while (usedArchiveNames.has(`${relPrefix}${stem} (${n})${ext}`)) n += 1;
        archiveName = `${relPrefix}${stem} (${n})${ext}`;
      }
      usedArchiveNames.add(archiveName);
      entries.push({ name: archiveName, data: buf, mtimeMs: it.updatedAt });
    }

    if (entries.length === 0) {
      const err = new Error('未找到可打包的云空间文档');
      err.statusCode = 404;
      err.errorCode = 'VAULT_ITEM_NOT_FOUND';
      throw err;
    }

    const zipBuffer = buildZipArchive(entries);
    return { zipBuffer, fileCount: entries.length, totalBytes };
  }

  listVersions(accountId, itemId) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      const err = new Error('文档标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_ITEM_ID';
      throw err;
    }
    const { state } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      const err = new Error('未找到对应的云空间文档');
      err.statusCode = 404;
      err.errorCode = 'VAULT_ITEM_NOT_FOUND';
      throw err;
    }
    return {
      itemId: item.id,
      current: {
        name: item.name,
        folderPath: item.folderPath,
        sizeBytes: item.sizeBytes,
        sha256: item.sha256,
        updatedAt: item.updatedAt,
      },
      versions: (item.versions || []).map((v) => ({ ...v })),
    };
  }

  restoreVersion(accountId, itemId, versionId, { isPro = false, nowMs = this.nowFn() } = {}) {
    const cleanId = String(itemId || '').trim();
    const cleanVerId = String(versionId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      const err = new Error('文档标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_ITEM_ID';
      throw err;
    }
    if (!VAULT_VERSION_ID_RE.test(cleanVerId)) {
      const err = new Error('历史版本标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VERSION_ID';
      throw err;
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      const err = new Error('未找到对应的云空间文档');
      err.statusCode = 404;
      err.errorCode = 'VAULT_ITEM_NOT_FOUND';
      throw err;
    }
    const targetVer = (item.versions || []).find((v) => v.versionId === cleanVerId);
    if (!targetVer) {
      const err = new Error('未找到指定的历史版本记录');
      err.statusCode = 404;
      err.errorCode = 'VAULT_VERSION_NOT_FOUND';
      throw err;
    }
    const verPath = this._versionBlobPath(dir, targetVer.blobName);
    const binPath = this._blobPath(dir, cleanId);
    if (!verPath || !fs.existsSync(verPath) || !binPath) {
      const err = new Error('历史版本文件已失效或不存在');
      err.statusCode = 404;
      err.errorCode = 'VAULT_VERSION_NOT_FOUND';
      throw err;
    }

    // Copy target revision bytes before snapshotting (in case pruning evicts the oldest revision)
    const tmpRestore = `${binPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.restore.tmp`;
    fs.copyFileSync(verPath, tmpRestore);
    const restoredSize = fs.statSync(tmpRestore).size;
    const usage = this._computeUsage(state);
    const quotaBytes = isPro ? this.proQuotaBytes : this.freeQuotaBytes;
    if (usage.usedBytes - Number(item.sizeBytes || 0) + restoredSize > quotaBytes) {
      fs.rmSync(tmpRestore, { force: true });
      const err = new Error('个人云空间容量不足，无法回滚到该历史版本');
      err.statusCode = 507;
      err.errorCode = 'VAULT_QUOTA_EXCEEDED';
      throw err;
    }

    this._snapshotPreviousVersion(dir, item, nowMs);
    try {
      fs.renameSync(tmpRestore, binPath);
    } catch {
      fs.copyFileSync(tmpRestore, binPath);
      fs.rmSync(tmpRestore, { force: true });
    }
    const restoredBuf = fs.readFileSync(binPath);
    item.sizeBytes = restoredBuf.length;
    item.sha256 = crypto.createHash('sha256').update(restoredBuf).digest('hex');
    item.updatedAt = nowMs;
    item.trashedAt = null;
    this._pushEvent(state, {
      type: 'restore_version',
      itemId: item.id,
      itemName: item.name,
      folderPath: item.folderPath,
      sourceDevice: item.sourceDevice,
      extra: { restoredVersionId: cleanVerId },
      nowMs,
    });
    this._saveAccountStateAtomic(dir, indexPath, state);
    return {
      restoredVersionId: cleanVerId,
      item: this._publicItem(item),
      quota: this.getQuotaSummary(accountId, isPro),
    };
  }

  recordShareEvent(accountId, itemId, { shareId, shareUrl, expiresAt, hasPassword, nowMs = this.nowFn() }) {
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(String(itemId || '').trim());
    if (!item) return;
    this._pushEvent(state, {
      type: 'share',
      itemId: item.id,
      itemName: item.name,
      folderPath: item.folderPath,
      sourceDevice: item.sourceDevice,
      extra: { shareId, shareUrl, expiresAt, hasPassword: Boolean(hasPassword) },
      nowMs,
    });
    this._saveAccountStateAtomic(dir, indexPath, state);
  }

  updateOcrIndex(accountId, itemId, { ocrText = undefined, tags = undefined, sourceDevice = undefined, nowMs = this.nowFn() }) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      const err = new Error('文档标识无效');
      err.statusCode = 400;
      err.errorCode = 'INVALID_VAULT_ITEM_ID';
      throw err;
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      const err = new Error('未找到对应的云空间文档');
      err.statusCode = 404;
      err.errorCode = 'VAULT_ITEM_NOT_FOUND';
      throw err;
    }
    if (ocrText !== undefined) {
      item.ocrText = sanitizeVaultOcrText(ocrText);
    }
    if (tags !== undefined) {
      item.tags = sanitizeVaultTags(tags);
    }
    if (sourceDevice !== undefined) {
      item.sourceDevice = sanitizeVaultSourceDevice(sourceDevice);
    }
    item.updatedAt = nowMs;
    this._saveAccountStateAtomic(dir, indexPath, state);
    return { item: this._publicItem(item) };
  }

  searchItems(accountId, { query = '', folder = '/', includeTrash = false } = {}) {
    const cleanQuery = stripControlChars(query, 200);
    const normFolder = normalizeVaultFolderPath(folder || '/');
    const { state } = this._loadAccountState(accountId);
    const terms = cleanQuery
      .toLowerCase()
      .split(/\s+/)
      .map((s) => s.trim())
      .filter(Boolean);

    if (terms.length === 0) {
      return { query: cleanQuery, folder: normFolder, total: 0, results: [] };
    }

    const folderPrefix = normFolder === '/' ? '/' : `${normFolder}/`;
    const scored = [];

    for (const it of state.items.values()) {
      if (it.trashedAt && !includeTrash) continue;
      if (normFolder !== '/' && it.folderPath !== normFolder && !it.folderPath.startsWith(folderPrefix)) {
        continue;
      }

      const nameLower = it.name.toLowerCase();
      const tagsList = Array.isArray(it.tags) ? it.tags : [];
      const tagsLower = tagsList.map((t) => t.toLowerCase());
      const ocrLower = String(it.ocrText || '').toLowerCase();

      let score = 0;
      let matchedAllTerms = true;
      const matchFields = new Set();

      for (const term of terms) {
        let termMatched = false;
        if (nameLower === term) {
          score += 120;
          matchFields.add('fileName');
          termMatched = true;
        } else if (nameLower.startsWith(term)) {
          score += 85;
          matchFields.add('fileName');
          termMatched = true;
        } else if (nameLower.includes(term)) {
          score += 55;
          matchFields.add('fileName');
          termMatched = true;
        }

        for (const t of tagsLower) {
          if (t === term) {
            score += 50;
            matchFields.add('tags');
            termMatched = true;
          } else if (t.includes(term)) {
            score += 35;
            matchFields.add('tags');
            termMatched = true;
          }
        }

        if (ocrLower && ocrLower.includes(term)) {
          score += 25;
          // Small frequency boost capped at +15
          let count = 0;
          let pos = 0;
          while (count < 5) {
            const found = ocrLower.indexOf(term, pos);
            if (found < 0) break;
            count += 1;
            pos = found + term.length;
          }
          score += Math.min(15, (count - 1) * 4);
          matchFields.add('ocrText');
          termMatched = true;
        }

        if (!termMatched) {
          matchedAllTerms = false;
          break;
        }
      }

      if (!matchedAllTerms || score <= 0) continue;

      let matchSnippet = '';
      if (matchFields.has('ocrText')) {
        matchSnippet = buildSearchSnippet(it.ocrText, terms, 160);
      } else if (matchFields.has('tags')) {
        matchSnippet = `标签：${tagsList.join(' / ')}`;
      } else {
        matchSnippet = it.ocrText ? buildSearchSnippet(it.ocrText, terms, 120) : it.name;
      }

      scored.push({
        ...this._publicItem(it),
        score,
        matchField: matchFields.has('fileName')
          ? 'fileName'
          : matchFields.has('tags')
            ? 'tags'
            : 'ocrText',
        matchFields: [...matchFields],
        matchSnippet,
      });
    }

    scored.sort((a, b) => b.score - a.score || b.updatedAt - a.updatedAt || a.name.localeCompare(b.name));
    return {
      query: cleanQuery,
      folder: normFolder,
      total: scored.length,
      results: scored.slice(0, 100),
    };
  }

  getEvents(accountId, { since = 0 } = {}) {
    const cursorFloor = Math.max(0, Math.trunc(Number(since || 0)));
    const { state } = this._loadAccountState(accountId);
    const events = (state.events || [])
      .filter((ev) => Number(ev.seq || 0) > cursorFloor)
      .map((ev) => ({ ...ev }));
    return {
      cursor: Math.trunc(Number(state.eventSeq || 0)),
      events,
    };
  }

  resolveDownload(accountId, itemId) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      return { status: 'invalid', item: null, binPath: null };
    }
    const { state, dir } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      return { status: 'not_found', item: null, binPath: null };
    }
    const binPath = this._blobPath(dir, cleanId);
    if (!binPath || !fs.existsSync(binPath)) {
      return { status: 'not_found', item: null, binPath: null };
    }
    return { status: 'ok', item: this._publicItem(item), binPath };
  }

  trashItem(accountId, itemId, { isPro = false, nowMs = this.nowFn() } = {}) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      return { status: 'invalid' };
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      return { status: 'not_found' };
    }
    if (!item.trashedAt) {
      item.trashedAt = nowMs;
      item.updatedAt = nowMs;
      this._pushEvent(state, {
        type: 'trash',
        itemId: item.id,
        itemName: item.name,
        folderPath: item.folderPath,
        sourceDevice: item.sourceDevice,
        nowMs,
      });
      this._saveAccountStateAtomic(dir, indexPath, state);
    }
    const usage = this._computeUsage(state);
    return {
      status: 'ok',
      item: this._publicItem(item),
      usedBytes: usage.usedBytes,
      quotaBytes: isPro ? this.proQuotaBytes : this.freeQuotaBytes,
      itemCount: usage.itemCount,
      trashCount: usage.trashCount,
    };
  }

  restoreItem(accountId, itemId, { isPro = false, nowMs = this.nowFn() } = {}) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      return { status: 'invalid' };
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      return { status: 'not_found' };
    }
    if (item.trashedAt) {
      item.trashedAt = null;
      item.updatedAt = nowMs;
      this._addFolderWithAncestors(state.folders, item.folderPath);
      this._pushEvent(state, {
        type: 'restore',
        itemId: item.id,
        itemName: item.name,
        folderPath: item.folderPath,
        sourceDevice: item.sourceDevice,
        nowMs,
      });
      this._saveAccountStateAtomic(dir, indexPath, state);
    }
    const usage = this._computeUsage(state);
    return {
      status: 'ok',
      item: this._publicItem(item),
      usedBytes: usage.usedBytes,
      quotaBytes: isPro ? this.proQuotaBytes : this.freeQuotaBytes,
      itemCount: usage.itemCount,
      trashCount: usage.trashCount,
    };
  }

  purgeItem(accountId, itemId, { isPro = false } = {}) {
    const cleanId = String(itemId || '').trim();
    if (!VAULT_ITEM_ID_RE.test(cleanId)) {
      return { status: 'invalid' };
    }
    const { state, dir, indexPath } = this._loadAccountState(accountId);
    const item = state.items.get(cleanId);
    if (!item) {
      return { status: 'not_found' };
    }
    state.items.delete(cleanId);
    const binPath = this._blobPath(dir, cleanId);
    if (binPath && fs.existsSync(binPath)) {
      try {
        fs.rmSync(binPath, { force: true });
      } catch {
        // ignore
      }
    }
    if (Array.isArray(item.versions)) {
      for (const v of item.versions) {
        const vPath = this._versionBlobPath(dir, v?.blobName);
        if (vPath && fs.existsSync(vPath)) {
          try {
            fs.rmSync(vPath, { force: true });
          } catch {
            // ignore
          }
        }
      }
    }
    this._saveAccountStateAtomic(dir, indexPath, state);
    const usage = this._computeUsage(state);
    return {
      status: 'ok',
      itemId: cleanId,
      usedBytes: usage.usedBytes,
      quotaBytes: isPro ? this.proQuotaBytes : this.freeQuotaBytes,
      itemCount: usage.itemCount,
      trashCount: usage.trashCount,
    };
  }
}

export class VaultCollectionShareStore {
  constructor(vaultDir, vaultStore, nowFn = () => Date.now(), options = {}) {
    this.vaultDir = path.resolve(vaultDir);
    this.vaultStore = vaultStore;
    this.nowFn = typeof nowFn === 'function' ? nowFn : () => Date.now();
    this.publicVaultPageUrl = String(
      options.publicVaultPageUrl || 'https://fwpt.cn/pinshot-vault.html'
    )
      .trim()
      .replace(/\?.*$/, '');
    this.collectionsPath = path.join(this.vaultDir, 'collections.json');
    this.collections = new Map(); // shareId -> record
    fs.mkdirSync(this.vaultDir, { recursive: true });
    this._load();
  }

  _generateShareId() {
    let id = '';
    while (!VAULT_COLLECTION_ID_RE.test(id) || this.collections.has(id)) {
      id = `col_${crypto.randomBytes(9).toString('base64url').slice(0, 12)}`;
    }
    return id;
  }

  _load() {
    this.collections.clear();
    if (!fs.existsSync(this.collectionsPath)) return;
    try {
      const parsed = JSON.parse(fs.readFileSync(this.collectionsPath, 'utf8'));
      const list = Array.isArray(parsed?.collections) ? parsed.collections : [];
      const nowMs = this.nowFn();
      for (const raw of list) {
        if (!raw || typeof raw !== 'object') continue;
        const shareId = String(raw.shareId || '').trim();
        if (!VAULT_COLLECTION_ID_RE.test(shareId)) continue;
        const expiresAt = Math.trunc(Number(raw.expiresAt || 0));
        if (expiresAt > 0 && nowMs >= expiresAt) continue;
        let folderPath = '/';
        try {
          folderPath = normalizeVaultFolderPath(raw.folderPath || '/');
        } catch {
          folderPath = '/';
        }
        const itemIds = Array.isArray(raw.itemIds)
          ? raw.itemIds
              .map((x) => String(x || '').trim())
              .filter((x) => VAULT_ITEM_ID_RE.test(x))
          : null;
        this.collections.set(shareId, {
          shareId,
          ownerAccountId: String(raw.ownerAccountId || '').trim(),
          folderPath,
          itemIds: itemIds && itemIds.length > 0 ? itemIds : null,
          title: stripControlChars(raw.title || '瞬贴云空间合集分享', 120) || '瞬贴云空间合集分享',
          passwordSaltHex: String(raw.passwordSaltHex || ''),
          passwordHashHex: String(raw.passwordHashHex || ''),
          createdAt: Math.trunc(Number(raw.createdAt || nowMs)),
          expiresAt,
          viewCount: Math.max(0, Math.trunc(Number(raw.viewCount || 0))),
        });
      }
    } catch {
      // ignore corrupted collections index
    }
  }

  _saveAtomic() {
    fs.mkdirSync(this.vaultDir, { recursive: true });
    const payload = {
      version: 1,
      collections: Array.from(this.collections.values()),
    };
    const serialized = `${JSON.stringify(payload, null, 2)}\n`;
    const tmp = `${this.collectionsPath}.${process.pid}.${crypto.randomBytes(4).toString('hex')}.tmp`;
    fs.writeFileSync(tmp, serialized, { encoding: 'utf8', mode: 0o600 });
    try {
      fs.renameSync(tmp, this.collectionsPath);
    } catch {
      fs.copyFileSync(tmp, this.collectionsPath);
      fs.rmSync(tmp, { force: true });
    }
  }

  sweepExpired(nowMs = this.nowFn()) {
    let changed = false;
    for (const [id, rec] of Array.from(this.collections.entries())) {
      if (rec.expiresAt > 0 && nowMs >= rec.expiresAt) {
        this.collections.delete(id);
        changed = true;
      }
    }
    if (changed) this._saveAtomic();
  }

  buildShareUrl(shareId) {
    return `${this.publicVaultPageUrl}?collection=${encodeURIComponent(shareId)}`;
  }

  resolveItems(record) {
    const { state, dir } = this.vaultStore._loadAccountState(record.ownerAccountId);
    const out = [];
    const baseFolder = record.folderPath || '/';
    const basePrefix = baseFolder === '/' ? '/' : `${baseFolder}/`;

    const makeEntry = (it) => {
      const binPath = this.vaultStore._blobPath(dir, it.id);
      if (!binPath || !fs.existsSync(binPath)) return null;
      let relFolder = '';
      if (baseFolder === '/') {
        relFolder = it.folderPath === '/' ? '' : it.folderPath.replace(/^\/+/, '');
      } else if (it.folderPath === baseFolder) {
        relFolder = '';
      } else if (it.folderPath.startsWith(basePrefix)) {
        relFolder = it.folderPath.slice(basePrefix.length);
      } else {
        relFolder = it.folderPath === '/' ? '' : it.folderPath.replace(/^\/+/, '');
      }
      const relativePath = relFolder ? `${relFolder}/${it.name}` : it.name;
      return { item: it, binPath, relativePath };
    };

    if (Array.isArray(record.itemIds) && record.itemIds.length > 0) {
      for (const id of record.itemIds) {
        const it = state.items.get(id);
        if (!it || it.trashedAt) continue;
        const ent = makeEntry(it);
        if (ent) out.push(ent);
      }
    } else {
      for (const it of state.items.values()) {
        if (it.trashedAt) continue;
        if (
          baseFolder === '/' ||
          it.folderPath === baseFolder ||
          it.folderPath.startsWith(basePrefix)
        ) {
          const ent = makeEntry(it);
          if (ent) out.push(ent);
        }
      }
      out.sort((a, b) => a.relativePath.localeCompare(b.relativePath, 'zh-CN'));
    }
    return out;
  }

  createCollection(
    ownerAccountId,
    { folderPath = '/', itemIds = null, title = '', password = '', expiresInHours = DEFAULT_SHARE_EXPIRES_HOURS, nowMs = this.nowFn() } = {}
  ) {
    this.sweepExpired(nowMs);
    const normFolder = normalizeVaultFolderPath(folderPath || '/');
    const hrsNum = Number(expiresInHours ?? DEFAULT_SHARE_EXPIRES_HOURS);
    if (!Number.isFinite(hrsNum) || hrsNum < MIN_SHARE_EXPIRES_HOURS || hrsNum > MAX_SHARE_EXPIRES_HOURS) {
      const err = new Error(`分享有效期必须在 ${MIN_SHARE_EXPIRES_HOURS} 至 ${MAX_SHARE_EXPIRES_HOURS} 小时之间`);
      err.statusCode = 400;
      err.errorCode = 'INVALID_EXPIRES_HOURS';
      throw err;
    }

    let cleanItemIds = null;
    if (Array.isArray(itemIds) && itemIds.length > 0) {
      const unique = [...new Set(itemIds.map((x) => String(x || '').trim()).filter(Boolean))];
      if (unique.length > 500) {
        const err = new Error('单次合集分享最多包含 500 个文档');
        err.statusCode = 400;
        err.errorCode = 'COLLECTION_TOO_MANY_ITEMS';
        throw err;
      }
      for (const id of unique) {
        if (!VAULT_ITEM_ID_RE.test(id)) {
          const err = new Error('文档标识无效');
          err.statusCode = 400;
          err.errorCode = 'INVALID_VAULT_ITEM_ID';
          throw err;
        }
      }
      cleanItemIds = unique;
    }

    const cleanPwd = String(password || '').trim();
    let passwordSaltHex = '';
    let passwordHashHex = '';
    if (cleanPwd) {
      if (cleanPwd.length > 128) {
        const err = new Error('提取码长度不能超过 128 位');
        err.statusCode = 400;
        err.errorCode = 'INVALID_PASSWORD';
        throw err;
      }
      passwordSaltHex = crypto.randomBytes(16).toString('hex');
      passwordHashHex = hashSharePassword(cleanPwd, passwordSaltHex);
    }

    const defaultTitle =
      cleanItemIds && cleanItemIds.length > 0
        ? `云空间合集（${cleanItemIds.length} 份文档）`
        : normFolder === '/'
          ? '云空间根目录合集'
          : `${normFolder.split('/').filter(Boolean).pop()} 文件夹合集`;

    const shareId = this._generateShareId();
    const record = {
      shareId,
      ownerAccountId: String(ownerAccountId || '').trim(),
      folderPath: normFolder,
      itemIds: cleanItemIds,
      title: stripControlChars(title || defaultTitle, 120) || defaultTitle,
      passwordSaltHex,
      passwordHashHex,
      createdAt: nowMs,
      expiresAt: nowMs + Math.round(hrsNum * 60 * 60 * 1000),
      viewCount: 0,
    };

    const resolved = this.resolveItems(record);
    if (resolved.length === 0) {
      const err = new Error('所选文件夹或合集中暂无可分享的文档');
      err.statusCode = 400;
      err.errorCode = 'EMPTY_COLLECTION';
      throw err;
    }

    this.collections.set(shareId, record);
    this._saveAtomic();

    return {
      shareId,
      shareUrl: this.buildShareUrl(shareId),
      title: record.title,
      folderPath: record.folderPath,
      hasPassword: Boolean(record.passwordHashHex),
      createdAt: record.createdAt,
      expiresAt: record.expiresAt,
      itemCount: resolved.length,
    };
  }

  listByOwner(ownerAccountId, nowMs = this.nowFn()) {
    this.sweepExpired(nowMs);
    const out = [];
    for (const rec of this.collections.values()) {
      if (rec.ownerAccountId !== ownerAccountId) continue;
      const items = this.resolveItems(rec);
      out.push({
        shareId: rec.shareId,
        shareUrl: this.buildShareUrl(rec.shareId),
        title: rec.title,
        folderPath: rec.folderPath,
        hasPassword: Boolean(rec.passwordHashHex),
        createdAt: rec.createdAt,
        expiresAt: rec.expiresAt,
        itemCount: items.length,
        viewCount: rec.viewCount,
      });
    }
    out.sort((a, b) => b.createdAt - a.createdAt);
    return out;
  }

  revoke(ownerAccountId, shareId) {
    const cleanId = String(shareId || '').trim();
    if (!VAULT_COLLECTION_ID_RE.test(cleanId)) {
      return { status: 'invalid' };
    }
    const rec = this.collections.get(cleanId);
    if (!rec || rec.ownerAccountId !== ownerAccountId) {
      return { status: 'not_found' };
    }
    this.collections.delete(cleanId);
    this._saveAtomic();
    return { status: 'ok', shareId: cleanId };
  }

  getActive(shareId, nowMs = this.nowFn()) {
    const cleanId = String(shareId || '').trim();
    if (!VAULT_COLLECTION_ID_RE.test(cleanId)) {
      return { status: 'invalid', record: null };
    }
    const rec = this.collections.get(cleanId);
    if (!rec) return { status: 'not_found', record: null };
    if (rec.expiresAt > 0 && nowMs >= rec.expiresAt) {
      this.collections.delete(cleanId);
      this._saveAtomic();
      return { status: 'expired', record: null };
    }
    return { status: 'ok', record: rec };
  }

  incrementView(record) {
    if (!record) return;
    record.viewCount += 1;
    this._saveAtomic();
  }

  buildArchiveZip(record) {
    const resolved = this.resolveItems(record);
    if (resolved.length === 0) {
      const err = new Error('该分享合集中暂无可打包的文档');
      err.statusCode = 404;
      err.errorCode = 'EMPTY_COLLECTION';
      throw err;
    }
    if (resolved.length > MAX_VAULT_BATCH_ZIP_ITEMS) {
      const err = new Error(`单次打包最多支持 ${MAX_VAULT_BATCH_ZIP_ITEMS} 个文档`);
      err.statusCode = 400;
      err.errorCode = 'BATCH_ZIP_TOO_MANY_ITEMS';
      throw err;
    }
    const entries = [];
    const usedNames = new Set();
    let totalBytes = 0;
    for (const { item, binPath, relativePath } of resolved) {
      const buf = fs.readFileSync(binPath);
      totalBytes += buf.length;
      if (totalBytes > MAX_VAULT_BATCH_ZIP_BYTES) {
        const err = new Error(
          `合集打包总大小不能超过 ${Math.round(MAX_VAULT_BATCH_ZIP_BYTES / (1024 * 1024))} MB`
        );
        err.statusCode = 413;
        err.errorCode = 'BATCH_ZIP_TOO_LARGE';
        throw err;
      }
      let archiveName = relativePath;
      if (usedNames.has(archiveName)) {
        const dotIdx = archiveName.lastIndexOf('.');
        const stem = dotIdx > 0 ? archiveName.slice(0, dotIdx) : archiveName;
        const ext = dotIdx > 0 ? archiveName.slice(dotIdx) : '';
        let n = 2;
        while (usedNames.has(`${stem} (${n})${ext}`)) n += 1;
        archiveName = `${stem} (${n})${ext}`;
      }
      usedNames.add(archiveName);
      entries.push({ name: archiveName, data: buf, mtimeMs: item.updatedAt });
    }
    const zipBuffer = buildZipArchive(entries);
    return { zipBuffer, fileCount: entries.length, totalBytes };
  }
}

function parseJsonObjectBuffer(rawBuf) {
  const raw = rawBuf.toString('utf8').trim();
  if (!raw) return {};
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch {
    const err = new Error('Invalid JSON request body');
    err.statusCode = 400;
    err.errorCode = 'INVALID_JSON';
    throw err;
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    const err = new Error('JSON body must be an object');
    err.statusCode = 400;
    err.errorCode = 'INVALID_JSON';
    throw err;
  }
  return parsed;
}

/**
 * Creates a configured PinShot Desktop unified license & order HTTP server instance.
 * Exported for both production launch and isolated unit/integration tests.
 */
export function createLicenseServer(options = {}) {
  const nowFn = typeof options.now === 'function' ? options.now : () => Date.now();
  const startedAt = nowFn();

  const keypair =
    loadKeypairFromOptions(options) ||
    (options.allowEphemeralKey ? generateEd25519Keypair() : null);
  if (!keypair) {
    throw new Error(
      'Ed25519 signing key is required (pass privateKey / seed, or set PINSHOT_ED25519_PRIVATE_KEY_PEM / PINSHOT_ED25519_SEED_HEX)'
    );
  }

  const adminToken = String(options.adminToken || '').trim();
  const paymentWebhookSecret = String(options.paymentWebhookSecret || '').trim();
  const huaweiIapPublicKeyPem = String(
    options.huaweiIapPublicKeyPem ?? process.env.PINSHOT_HUAWEI_IAP_PUBLIC_KEY_PEM ?? ''
  ).trim();
  const huaweiIapBridgeSecret = String(
    options.huaweiIapBridgeSecret ?? process.env.PINSHOT_HUAWEI_IAP_BRIDGE_SECRET ?? ''
  ).trim();
  const portalProfileUrl = String(
    options.portalProfileUrl ?? process.env.PINSHOT_PORTAL_PROFILE_URL ?? DEFAULT_PORTAL_PROFILE_URL
  ).trim();
  const portalProfileVerifier =
    typeof options.portalProfileVerifier === 'function' ? options.portalProfileVerifier : null;
  const fwptInquiryUrl = String(
    options.fwptInquiryUrl ?? process.env.PINSHOT_FWPT_INQUIRY_URL ?? process.env.FWPT_INQUIRY_URL ?? 'http://172.17.0.1:8089'
  )
    .trim()
    .replace(/\/+$/, '');
  const fwptInquiryFetcher =
    typeof options.fwptInquiryFetcher === 'function' ? options.fwptInquiryFetcher : null;
  const FWPT_SUITE_PRODUCT_ID = 'cn.fwpt.pinshot.all.fwpt_suite';

  function isFwptSuiteCode(code) {
    return /^(?:FWP|FWPT)-[A-Z0-9-]{8,}$/i.test(String(code || '').trim());
  }

  function isFwptSuitePayload(payload) {
    if (!payload) return false;
    const pid = String(payload.productId || '').trim();
    const lid = String(payload.licenseId || '').trim();
    return pid.includes('fwpt_suite') || lid.startsWith('ULIC-FWP-');
  }

  function parseFwptExpiryMs(expiresAtStr) {
    const raw = String(expiresAtStr || '').trim();
    if (!raw) return 0;
    const iso = /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(raw)
      ? `${raw.replace(' ', 'T')}+08:00`
      : raw;
    const ms = Date.parse(iso);
    return Number.isFinite(ms) && ms > 0 ? ms : 0;
  }

  async function callFwptInquiry(apiPath, payload) {
    if (fwptInquiryFetcher) {
      return fwptInquiryFetcher(apiPath, payload);
    }
    if (!fwptInquiryUrl) {
      return { ok: false, networkError: true, statusCode: 503, message: '未配置 FWPT 全家桶授权中心地址', data: null };
    }
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 8000);
    try {
      const resp = await fetch(`${fwptInquiryUrl}${apiPath}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
        signal: ctrl.signal,
      });
      const json = await resp.json().catch(() => ({}));
      return {
        ok: resp.ok && json.code === '00000',
        networkError: false,
        statusCode: resp.status,
        code: String(json.code || ''),
        message: String(json.message || ''),
        data: json.data || null,
      };
    } catch (err) {
      return {
        ok: false,
        networkError: true,
        statusCode: 503,
        message: err?.message || '全家桶授权中心连接超时',
        data: null,
      };
    } finally {
      clearTimeout(timer);
    }
  }
  const adminPortalCache = new Map(); // sha256(token) -> { expiresAt, role, actor }
  const trustProxy = Boolean(options.trustProxy ?? process.env.PINSHOT_TRUST_PROXY === '1');
  const extraCorsOrigins = Array.isArray(options.corsOrigins)
    ? options.corsOrigins
    : String(process.env.PINSHOT_CORS_ORIGINS || '')
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean);
  const storePath = options.storePath || path.join(__dirname, 'data', 'licenses.json');
  const store = new LicenseLedgerStore(storePath, nowFn, {
    deferredSaveMs: options.ledgerDeferredSaveMs ?? process.env.PINSHOT_LEDGER_DEFERRED_SAVE_MS,
  });
  const sharesDir =
    options.sharesDir ||
    process.env.PINSHOT_SHARES_DIR ||
    path.join(path.dirname(path.resolve(storePath)), 'shares');
  const shareStore = new CloudShareStore(sharesDir, nowFn, {
    maxUploadBytes:
      options.maxShareUploadBytes ??
      Number(process.env.PINSHOT_SHARE_MAX_UPLOAD_BYTES || MAX_SHARE_UPLOAD_BYTES),
    maxTotalBytes:
      options.maxShareTotalBytes ??
      Number(process.env.PINSHOT_SHARE_MAX_TOTAL_BYTES || DEFAULT_MAX_SHARE_TOTAL_BYTES),
  });
  const vaultDir =
    options.vaultDir ||
    process.env.PINSHOT_VAULT_DIR ||
    path.join(path.dirname(path.resolve(sharesDir)), 'vault');
  const vaultStore = new PersonalVaultStore(vaultDir, nowFn, {
    maxUploadBytes:
      options.maxVaultUploadBytes ??
      Number(process.env.PINSHOT_VAULT_MAX_UPLOAD_BYTES || MAX_VAULT_UPLOAD_BYTES),
    maxChunkedFileBytes:
      options.maxVaultChunkedFileBytes ??
      Number(process.env.PINSHOT_VAULT_MAX_CHUNKED_FILE_BYTES || MAX_VAULT_CHUNKED_FILE_BYTES),
    chunkSizeBytes:
      options.vaultChunkSizeBytes ??
      Number(process.env.PINSHOT_VAULT_CHUNK_SIZE_BYTES || VAULT_CHUNK_SIZE_BYTES),
    freeQuotaBytes:
      options.vaultFreeQuotaBytes ??
      Number(process.env.PINSHOT_VAULT_FREE_QUOTA_BYTES || DEFAULT_VAULT_FREE_QUOTA_BYTES),
    proQuotaBytes:
      options.vaultProQuotaBytes ??
      Number(process.env.PINSHOT_VAULT_PRO_QUOTA_BYTES || DEFAULT_VAULT_PRO_QUOTA_BYTES),
  });
  const collectionStore = new VaultCollectionShareStore(vaultDir, vaultStore, nowFn, {
    publicVaultPageUrl: options.publicVaultPageUrl ?? process.env.PUBLIC_VAULT_PAGE_URL,
  });

  function hasActiveProEntitlementForAccount(accountId, nowMs = nowFn()) {
    const clean = String(accountId || '').trim();
    if (!clean) return false;
    const records = store.listByAccountId(clean);
    return records.some((rec) => computeEffectiveStatus(rec, nowMs) === 'active');
  }
  const configuredPublicShareBaseUrl = String(
    options.publicShareBaseUrl ?? process.env.PUBLIC_SHARE_BASE_URL ?? ''
  ).trim();
  const shareUnlockHmacKey = crypto
    .createHash('sha256')
    .update('pinshot-share-unlock-v1:')
    .update(keypair.privateKey.export({ format: 'der', type: 'pkcs8' }))
    .digest();

  function resolvePublicShareBaseUrl(req) {
    if (configuredPublicShareBaseUrl) {
      const trimmed = configuredPublicShareBaseUrl.replace(/\/+$/, '');
      try {
        const u = new URL(trimmed);
        if (!u.pathname || u.pathname === '/') {
          return `${trimmed}/pinshot-api`;
        }
        return trimmed;
      } catch {
        return trimmed;
      }
    }
    const rawProto = String(req.headers['x-forwarded-proto'] || '')
      .split(',')[0]
      .trim()
      .toLowerCase();
    const rawHost = String(req.headers['x-forwarded-host'] || req.headers.host || '127.0.0.1')
      .split(',')[0]
      .trim()
      .replace(/[\r\n\0/\\]/g, '');
    const proto =
      rawProto === 'https' || rawProto === 'http'
        ? rawProto
        : rawHost.endsWith('fwpt.cn')
          ? 'https'
          : 'http';
    return `${proto}://${rawHost || '127.0.0.1'}/pinshot-api`;
  }

  function resolveShareMountPrefix(req, pathname) {
    if (pathname === '/pinshot-api' || pathname.startsWith('/pinshot-api/')) {
      return '/pinshot-api';
    }
    const rawHost = String(req.headers['x-forwarded-host'] || req.headers.host || '')
      .split(',')[0]
      .trim()
      .toLowerCase()
      .replace(/:\d+$/, '');
    if (rawHost === 'fwpt.cn' || rawHost.endsWith('.fwpt.cn')) {
      return '/pinshot-api';
    }
    if (configuredPublicShareBaseUrl) {
      try {
        const u = new URL(configuredPublicShareBaseUrl.replace(/\/+$/, ''));
        if (u.pathname && u.pathname !== '/') {
          return u.pathname.replace(/\/+$/, '');
        }
      } catch {
        // ignore invalid URL
      }
    }
    return '';
  }

  function issueShareUnlockToken(record, nowMs = nowFn()) {
    const expMs = Math.min(
      record.expiresAt > 0 ? record.expiresAt : nowMs + MS_PER_DAY,
      nowMs + 7 * MS_PER_DAY
    );
    const sig = crypto
      .createHmac('sha256', shareUnlockHmacKey)
      .update(`${record.shortId}:${record.passwordHashHex}:${expMs}`, 'utf8')
      .digest('base64url');
    return `${expMs}.${sig}`;
  }

  function verifyShareUnlockToken(record, rawToken, nowMs = nowFn()) {
    const tok = String(rawToken || '').trim();
    const dot = tok.indexOf('.');
    if (dot <= 0) return false;
    const expMs = Number(tok.slice(0, dot));
    const sigB64 = tok.slice(dot + 1);
    if (!Number.isFinite(expMs) || expMs <= nowMs || !sigB64 || !BASE64URL_RE.test(sigB64)) {
      return false;
    }
    const expected = crypto
      .createHmac('sha256', shareUnlockHmacKey)
      .update(`${record.shortId}:${record.passwordHashHex}:${expMs}`, 'utf8')
      .digest();
    let provided;
    try {
      provided = Buffer.from(sigB64, 'base64url');
    } catch {
      return false;
    }
    return provided.length === expected.length && crypto.timingSafeEqual(provided, expected);
  }

  function issueCollectionUnlockToken(record, nowMs = nowFn()) {
    const expMs = Math.min(
      record.expiresAt > 0 ? record.expiresAt : nowMs + 6 * 60 * 60 * 1000,
      nowMs + 6 * 60 * 60 * 1000
    );
    const sig = crypto
      .createHmac('sha256', shareUnlockHmacKey)
      .update(`col:${record.shareId}:${record.passwordHashHex}:${expMs}`, 'utf8')
      .digest('base64url');
    return { token: `${expMs}.${sig}`, expiresAt: expMs };
  }

  function verifyCollectionUnlockToken(record, rawToken, nowMs = nowFn()) {
    const tok = String(rawToken || '').trim();
    const dot = tok.indexOf('.');
    if (dot <= 0) return false;
    const expMs = Number(tok.slice(0, dot));
    const sigB64 = tok.slice(dot + 1);
    if (!Number.isFinite(expMs) || expMs <= nowMs || !sigB64 || !BASE64URL_RE.test(sigB64)) {
      return false;
    }
    const expected = crypto
      .createHmac('sha256', shareUnlockHmacKey)
      .update(`col:${record.shareId}:${record.passwordHashHex}:${expMs}`, 'utf8')
      .digest();
    let provided;
    try {
      provided = Buffer.from(sigB64, 'base64url');
    } catch {
      return false;
    }
    return provided.length === expected.length && crypto.timingSafeEqual(provided, expected);
  }

  function isCollectionRequestUnlocked(req, parsedUrl, record, nowMs = nowFn()) {
    if (!record.passwordHashHex) return true;
    const cookies = parseCookies(req.headers.cookie);
    const cookieTok = cookies.get(`ps_col_${record.shareId}`) || '';
    if (cookieTok && verifyCollectionUnlockToken(record, cookieTok, nowMs)) return true;
    const rawAuth = String(req.headers.authorization || '').trim();
    const bearerMatch = /^Bearer\s+(\S+)$/i.exec(rawAuth);
    const candidates = [
      req.headers['x-collection-unlock'],
      req.headers['x-collection-token'],
      req.headers['x-vault-collection-token'],
      req.headers['x-share-unlock'],
      bearerMatch ? bearerMatch[1] : '',
      parsedUrl.searchParams.get('unlock'),
      parsedUrl.searchParams.get('token'),
    ];
    for (const candidate of candidates) {
      const tok = String(candidate || '').trim();
      if (tok && verifyCollectionUnlockToken(record, tok, nowMs)) return true;
    }
    return false;
  }

  function hasValidManageToken(req, parsedUrl, record) {
    const provided = String(
      req.headers['x-manage-token'] || parsedUrl.searchParams.get('manageToken') || ''
    ).trim();
    if (!provided || !record?.manageTokenHash) return false;
    return timingSafeTokenMatch(sha256Hex(provided), record.manageTokenHash);
  }

  function isShareRequestUnlocked(req, parsedUrl, record, nowMs = nowFn()) {
    if (!record.passwordHashHex) return true;
    if (hasValidManageToken(req, parsedUrl, record)) return true;
    const cookies = parseCookies(req.headers.cookie);
    const cookieTok = cookies.get(`ps_share_${record.shortId}`) || '';
    if (cookieTok && verifyShareUnlockToken(record, cookieTok, nowMs)) return true;
    const headerTok = String(
      req.headers['x-share-unlock'] || parsedUrl.searchParams.get('unlock') || ''
    ).trim();
    if (headerTok && verifyShareUnlockToken(record, headerTok, nowMs)) return true;
    const headerPwd = String(req.headers['x-share-password'] || '').trim();
    if (headerPwd && verifySharePassword(headerPwd, record.passwordSaltHex, record.passwordHashHex)) {
      return true;
    }
    return false;
  }

  function sendHtmlPage(req, res, statusCode, html, nonce, extraHeaders = {}) {
    const buf = Buffer.from(html, 'utf8');
    const csp = [
      "default-src 'none'",
      "img-src 'self' data: blob:",
      "media-src 'self' blob:",
      "frame-src 'self'",
      "style-src 'unsafe-inline'",
      nonce ? `script-src 'nonce-${nonce}'` : "script-src 'none'",
      "connect-src 'self'",
      "form-action 'self'",
      "base-uri 'none'",
      "frame-ancestors 'none'",
    ].join('; ');
    const headers = {
      'Content-Type': 'text/html; charset=utf-8',
      'Content-Length': buf.length,
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      'X-Content-Type-Options': 'nosniff',
      'Referrer-Policy': 'no-referrer',
      ...extraHeaders,
    };
    applyCorsHeaders(req, headers);
    res.writeHead(statusCode, headers);
    res.end(buf);
  }

  function renderShareErrorHtml(statusTitle, statusDesc) {
    const escTitle = escapeHtmlText(statusTitle);
    const escDesc = escapeHtmlText(statusDesc);
    return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${escTitle} · 瞬贴 PinShot</title>
  <style>
    :root { --bg:#0b0f19; --card:#151b2b; --ink:#f1f5f9; --muted:#94a3b8; --line:rgba(148,163,184,.2); --brand:#2563eb; }
    * { box-sizing:border-box; }
    body { margin:0; min-height:100vh; display:flex; align-items:center; justify-content:center; padding:24px; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; }
    .card { max-width:440px; width:100%; padding:32px 28px; border-radius:18px; background:var(--card); border:1px solid var(--line); text-align:center; box-shadow:0 20px 48px rgba(0,0,0,.35); }
    h1 { margin:12px 0 8px; font-size:20px; }
    p { margin:0; font-size:14px; color:var(--muted); line-height:1.6; }
    .badge { display:inline-block; padding:4px 12px; border-radius:999px; font-size:12px; font-weight:700; background:rgba(37,99,235,.18); color:#60a5fa; }
  </style>
</head>
<body>
  <main class="card">
    <span class="badge">瞬贴 PinShot 云端分享</span>
    <h1>${escTitle}</h1>
    <p>${escDesc}</p>
  </main>
</body>
</html>`;
  }

  function renderShareUnlockHtml(record, mountPrefix, errMessage = '') {
    const escTitle = escapeHtmlText(record.title);
    const escErr = escapeHtmlText(errMessage);
    const actionUrl = escapeHtmlText(`${mountPrefix}/s/${record.shortId}/unlock`);
    return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>密码保护 · ${escTitle} · 瞬贴 PinShot</title>
  <style>
    :root { --bg:#0b0f19; --card:#151b2b; --soft:#1e263b; --ink:#f1f5f9; --muted:#94a3b8; --line:rgba(148,163,184,.22); --brand:#2563eb; --danger:#f87171; }
    * { box-sizing:border-box; }
    body { margin:0; min-height:100vh; display:flex; align-items:center; justify-content:center; padding:24px; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; }
    .card { max-width:440px; width:100%; padding:30px 26px; border-radius:18px; background:var(--card); border:1px solid var(--line); box-shadow:0 22px 50px rgba(0,0,0,.38); text-align:center; }
    .badge { display:inline-block; padding:4px 12px; border-radius:999px; font-size:12px; font-weight:700; background:rgba(37,99,235,.18); color:#60a5fa; }
    h1 { margin:14px 0 6px; font-size:19px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
    p { margin:0 0 18px; color:var(--muted); font-size:13.5px; line-height:1.55; }
    input { width:100%; height:42px; padding:0 14px; border-radius:10px; border:1px solid var(--line); background:var(--soft); color:var(--ink); font-size:14px; outline:none; }
    input:focus { border-color:#3b82f6; }
    button { margin-top:12px; width:100%; height:40px; border-radius:10px; border:none; background:var(--brand); color:#fff; font-size:14px; font-weight:700; cursor:pointer; }
    button:hover { background:#3b82f6; }
    .err { margin-top:10px; min-height:18px; color:var(--danger); font-size:12.5px; }
  </style>
</head>
<body>
  <main class="card">
    <span class="badge">瞬贴 PinShot 加密分享</span>
    <h1>🔒 ${escTitle}</h1>
    <p>该分享内容受访问密码保护，请输入密码解锁预览与空间批注。</p>
    <form method="POST" action="${actionUrl}">
      <input type="password" name="password" placeholder="请输入访问密码" aria-label="输入访问密码" autocomplete="off" required autofocus />
      <button type="submit">验证并解锁查看</button>
      ${escErr ? `<div class="err" role="alert">${escErr}</div>` : ''}
    </form>
  </main>
</body>
</html>`;
  }

  function renderInteractiveShareHtml(record, mountPrefix, nonce, unlockQueryToken = '') {
    const escTitle = escapeHtmlText(record.title);
    const rawSuffix = unlockQueryToken ? `?unlock=${encodeURIComponent(unlockQueryToken)}` : '';
    const dlSuffix = unlockQueryToken
      ? `?download=1&unlock=${encodeURIComponent(unlockQueryToken)}`
      : '?download=1';
    const rawUrl = `${mountPrefix}/s/${record.shortId}/raw${rawSuffix}`;
    const downloadUrl = `${mountPrefix}/s/${record.shortId}/raw${dlSuffix}`;
    const escRawUrl = escapeHtmlText(rawUrl);
    const escDownloadUrl = escapeHtmlText(downloadUrl);
    const folderUrl = record.folderSlug ? `${mountPrefix}/f/${record.folderSlug}` : '';
    const escFolderUrl = escapeHtmlText(folderUrl);
    const escFolderSlug = escapeHtmlText(record.folderSlug);
    const isVideo = record.mimeType.startsWith('video/');
    const isAudio = record.mimeType.startsWith('audio/');
    const isPdf = record.mimeType === 'application/pdf';
    const isActiveFmt = isActiveSandboxedMime(record.mimeType);

    const cfgJson = serializeSafeScriptJson({
      shortId: record.shortId,
      commentsApiUrl: `${mountPrefix}/api/v1/shares/${record.shortId}/comments`,
      statsApiUrl: `${mountPrefix}/api/v1/shares/${record.shortId}/stats`,
      unlockToken: unlockQueryToken || '',
      expiresAt: record.expiresAt,
      createdAt: record.createdAt,
      viewCount: record.viewCount,
      comments: record.comments,
    });

    let mediaMarkup = `<img id="share-media" src="${escRawUrl}" alt="${escTitle}" draggable="false" />`;
    if (isVideo) {
      mediaMarkup = `<video id="share-media" controls playsinline preload="metadata" src="${escRawUrl}"></video>`;
    } else if (isAudio) {
      mediaMarkup = `<div id="share-media" style="padding:36px 28px;text-align:center;max-width:480px;width:100%;">
        <div style="font-size:44px;margin-bottom:12px;">🎵</div>
        <div style="font-size:16px;font-weight:700;margin-bottom:14px;word-break:break-all;">${escTitle}</div>
        <audio controls preload="metadata" src="${escRawUrl}" style="width:100%;"></audio>
      </div>`;
    } else if (isPdf) {
      mediaMarkup = `<iframe id="share-media" class="pdf-frame" sandbox="" src="${escRawUrl}" title="${escTitle}"></iframe>`;
    } else if (isActiveFmt || !record.mimeType.startsWith('image/')) {
      const sizeKb = Math.max(1, Math.round(Number(record.sizeBytes || 0) / 1024));
      mediaMarkup = `<div id="share-media" style="padding:36px 28px;text-align:center;max-width:460px;">
        <div style="font-size:44px;margin-bottom:12px;">📄</div>
        <div style="font-size:16px;font-weight:700;margin-bottom:6px;word-break:break-all;">${escTitle}</div>
        <div style="font-size:13px;color:var(--muted);margin-bottom:18px;">云文档安全分享 · ${sizeKb} KB</div>
        ${record.allowDownload ? `<a href="${escDownloadUrl}" style="display:inline-flex;align-items:center;gap:6px;padding:10px 20px;border-radius:10px;background:var(--brand);color:#fff;text-decoration:none;font-weight:700;">安全下载原文件</a>` : ''}
      </div>`;
    }

    return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${escTitle} · 瞬贴 PinShot 云端分享</title>
  <style>
    :root { --bg:#0b0f19; --panel:#141a29; --soft:#1d2538; --ink:#f1f5f9; --muted:#94a3b8; --line:rgba(148,163,184,.18); --brand:#2563eb; --brand-hover:#3b82f6; --pin:#ef4444; --pin-draft:#f59e0b; }
    @media (prefers-color-scheme: light) { :root { --bg:#f3f6fc; --panel:#ffffff; --soft:#f1f5f9; --ink:#0f172a; --muted:#475569; --line:#e2e8f0; --brand:#1d4ed8; --brand-hover:#2563eb; } }
    * { box-sizing:border-box; }
    body { margin:0; min-height:100vh; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; display:flex; flex-direction:column; }
    .topbar { position:sticky; top:0; z-index:30; display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; padding:12px 20px; background:var(--panel); border-bottom:1px solid var(--line); }
    .title-group { display:flex; align-items:center; gap:10px; min-width:0; }
    .badge { padding:4px 10px; border-radius:999px; background:rgba(37,99,235,.16); color:var(--brand-hover); font-size:12px; font-weight:700; white-space:nowrap; }
    h1 { margin:0; font-size:16px; font-weight:700; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:48vw; }
    .meta-bar { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
    .pill { display:inline-flex; align-items:center; gap:5px; padding:4px 10px; border-radius:999px; background:var(--soft); border:1px solid var(--line); color:var(--muted); font-size:12px; font-variant-numeric:tabular-nums; text-decoration:none; }
    .btn { display:inline-flex; align-items:center; justify-content:center; gap:6px; height:32px; padding:0 13px; border-radius:8px; border:1px solid var(--line); background:var(--soft); color:var(--ink); font-size:12.5px; font-weight:600; cursor:pointer; text-decoration:none; }
    .btn.primary { background:var(--brand); border-color:var(--brand); color:#fff; }
    .btn.primary:hover { background:var(--brand-hover); }
    .layout { flex:1; width:100%; max-width:1360px; margin:0 auto; padding:18px 16px 36px; display:grid; grid-template-columns:minmax(0,1fr) 350px; gap:16px; align-items:start; }
    @media (max-width:980px) { .layout { grid-template-columns:1fr; } }
    .stage-card, .side-card { background:var(--panel); border:1px solid var(--line); border-radius:16px; overflow:hidden; box-shadow:0 12px 32px rgba(0,0,0,.16); }
    .stage-tip { padding:10px 14px; background:var(--soft); border-bottom:1px solid var(--line); display:flex; align-items:center; justify-content:space-between; gap:8px; font-size:12.5px; color:var(--muted); }
    .stage-body { padding:20px; display:flex; align-items:center; justify-content:center; min-height:360px; background:radial-gradient(circle at top, rgba(37,99,235,.08), transparent 65%); overflow:auto; }
    .spatial-wrap { position:relative; display:inline-block; max-width:100%; line-height:0; cursor:crosshair; }
    .spatial-wrap img, .spatial-wrap video { display:block; max-width:100%; max-height:76vh; border-radius:10px; box-shadow:0 10px 30px rgba(0,0,0,.26); }
    .pdf-frame { width:min(820px, 85vw); height:72vh; border:none; border-radius:10px; background:#fff; }
    .pin-layer { position:absolute; inset:0; pointer-events:none; }
    .pin-dot { position:absolute; transform:translate(-50%, -50%); width:26px; height:26px; border-radius:999px; background:var(--pin); color:#fff; border:2px solid #fff; font-size:11.5px; font-weight:800; display:flex; align-items:center; justify-content:center; box-shadow:0 4px 12px rgba(0,0,0,.38); pointer-events:auto; cursor:pointer; transition:transform 140ms ease; line-height:1; }
    .pin-dot:hover, .pin-dot.active { transform:translate(-50%, -50%) scale(1.22); background:#2563eb; z-index:10; }
    .pin-dot.draft { background:var(--pin-draft); animation:pulse 1.1s infinite; }
    @keyframes pulse { 0%,100% { box-shadow:0 0 0 0 rgba(245,158,11,.55); } 50% { box-shadow:0 0 0 8px rgba(245,158,11,0); } }
    .side-card { padding:16px; display:flex; flex-direction:column; gap:12px; }
    .side-head { display:flex; align-items:center; justify-content:space-between; }
    .side-head h2 { margin:0; font-size:14.5px; }
    .coord-pill { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:7px 10px; border-radius:9px; background:var(--soft); border:1px solid var(--line); font-size:12px; color:var(--muted); }
    .field { width:100%; padding:8px 11px; border-radius:9px; border:1px solid var(--line); background:var(--soft); color:var(--ink); font-size:13px; outline:none; font-family:inherit; }
    .field:focus { border-color:var(--brand-hover); }
    .cmt-list { display:flex; flex-direction:column; gap:8px; max-height:420px; overflow-y:auto; }
    .cmt-item { padding:10px 12px; border-radius:10px; background:var(--soft); border:1px solid var(--line); display:flex; flex-direction:column; gap:5px; cursor:pointer; }
    .cmt-item.active { border-color:var(--brand-hover); box-shadow:0 0 0 2px rgba(37,99,235,.22); }
    .cmt-top { display:flex; align-items:center; justify-content:space-between; gap:6px; font-size:12px; }
    .cmt-badge { display:inline-flex; align-items:center; gap:4px; padding:1px 7px; border-radius:999px; background:rgba(239,68,68,.18); color:#f87171; font-weight:700; font-size:11px; }
    .cmt-text { margin:0; font-size:13px; line-height:1.48; white-space:pre-wrap; word-break:break-word; }
    .status-msg { font-size:12px; color:var(--muted); min-height:16px; }
  </style>
</head>
<body>
  <header class="topbar">
    <div class="title-group">
      <span class="badge">瞬贴 PinShot</span>
      <h1>${escTitle}</h1>
    </div>
    <div class="meta-bar">
      ${folderUrl ? `<a class="pill" href="${escFolderUrl}">📁 团队空间 · ${escFolderSlug}</a>` : ''}
      <span class="pill" id="view-count-pill">👁 ${record.viewCount} 次浏览</span>
      <span class="pill" id="expiry-pill">有效期计算中…</span>
      ${record.allowDownload ? `<a class="btn primary" href="${escDownloadUrl}" download>下载原文件</a>` : ''}
    </div>
  </header>
  <main class="layout">
    <section class="stage-card" aria-label="分享媒体与空间定点批注画布">
      <div class="stage-tip">
        <span>💡 点击画面任意位置即可打点放置 #1、#2 空间坐标批注</span>
        ${record.width > 0 && record.height > 0 ? `<span>${record.width} × ${record.height}</span>` : ''}
      </div>
      <div class="stage-body">
        <div class="spatial-wrap" id="spatial-wrap">
          ${mediaMarkup}
          <div class="pin-layer" id="pin-layer"></div>
        </div>
      </div>
    </section>
    <aside class="side-card" aria-label="空间定点批注列表">
      <div class="side-head">
        <h2>空间批注 (<span id="cmt-count">${record.comments.length}</span>)</h2>
      </div>
      <form id="comment-form" style="display:flex;flex-direction:column;gap:8px;">
        <div class="coord-pill">
          <span id="coord-label">未选定点（点击左侧画面可打点）</span>
          <button type="button" class="btn" id="clear-coord-btn" style="height:24px;padding:0 8px;font-size:11px;display:none;">清除定点</button>
        </div>
        <input id="cmt-author" class="field" type="text" maxlength="40" placeholder="您的昵称（可选）" aria-label="批注署名" />
        <textarea id="cmt-text" class="field" rows="3" maxlength="800" placeholder="点击画面选择位置后输入修改意见或批注…" aria-label="批注内容" required></textarea>
        <button id="cmt-submit" class="btn primary" type="submit" style="height:36px;">发布批注</button>
        <div id="cmt-status" class="status-msg" role="status"></div>
      </form>
      <div class="cmt-list" id="cmt-list"></div>
    </aside>
  </main>
  <script nonce="${nonce}">
    (function () {
      var CFG = ${cfgJson};
      var wrap = document.getElementById('spatial-wrap');
      var pinLayer = document.getElementById('pin-layer');
      var cmtList = document.getElementById('cmt-list');
      var cmtCount = document.getElementById('cmt-count');
      var coordLabel = document.getElementById('coord-label');
      var clearBtn = document.getElementById('clear-coord-btn');
      var form = document.getElementById('comment-form');
      var authorEl = document.getElementById('cmt-author');
      var textEl = document.getElementById('cmt-text');
      var submitEl = document.getElementById('cmt-submit');
      var statusEl = document.getElementById('cmt-status');
      var expiryEl = document.getElementById('expiry-pill');

      var draftCoord = null;
      var activeCommentId = null;
      var comments = Array.isArray(CFG.comments) ? CFG.comments.slice() : [];

      function updateExpiry() {
        if (!expiryEl || !CFG.expiresAt) return;
        var rem = CFG.expiresAt - Date.now();
        if (rem <= 0) { expiryEl.textContent = '已到期'; return; }
        var h = Math.floor(rem / 3600000);
        var d = Math.floor(h / 24);
        var m = Math.floor((rem % 3600000) / 60000);
        expiryEl.textContent = d > 0 ? ('剩余 ' + d + ' 天 ' + (h % 24) + ' 小时') : ('剩余 ' + h + ' 小时 ' + m + ' 分');
      }
      updateExpiry();
      setInterval(updateExpiry, 30000);

      function setDraftCoord(pt) {
        draftCoord = pt;
        if (pt) {
          coordLabel.textContent = '定点坐标 (' + pt.xPct.toFixed(1) + '%, ' + pt.yPct.toFixed(1) + '%)';
          clearBtn.style.display = 'inline-flex';
        } else {
          coordLabel.textContent = '未选定点（点击左侧画面可打点）';
          clearBtn.style.display = 'none';
        }
        renderPins();
      }

      if (clearBtn) {
        clearBtn.addEventListener('click', function () { setDraftCoord(null); });
      }

      if (wrap) {
        wrap.addEventListener('click', function (ev) {
          if (ev.target && ev.target.classList && ev.target.classList.contains('pin-dot')) return;
          var rect = wrap.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return;
          var xPct = Math.max(0, Math.min(100, ((ev.clientX - rect.left) / rect.width) * 100));
          var yPct = Math.max(0, Math.min(100, ((ev.clientY - rect.top) / rect.height) * 100));
          setDraftCoord({ xPct: Math.round(xPct * 100) / 100, yPct: Math.round(yPct * 100) / 100 });
          if (textEl) textEl.focus();
        });
      }

      function renderPins() {
        if (!pinLayer) return;
        pinLayer.textContent = '';
        for (var i = 0; i < comments.length; i++) {
          var c = comments[i];
          if (typeof c.xPct !== 'number' || typeof c.yPct !== 'number') continue;
          (function (item) {
            var dot = document.createElement('button');
            dot.type = 'button';
            dot.className = 'pin-dot' + (activeCommentId === item.id ? ' active' : '');
            dot.style.left = item.xPct + '%';
            dot.style.top = item.yPct + '%';
            dot.textContent = '#' + item.pinNumber;
            dot.title = item.author + ': ' + item.text;
            dot.addEventListener('click', function (e) {
              e.stopPropagation();
              activeCommentId = item.id;
              renderPins();
              renderComments();
            });
            pinLayer.appendChild(dot);
          })(c);
        }
        if (draftCoord) {
          var d = document.createElement('div');
          d.className = 'pin-dot draft';
          d.style.left = draftCoord.xPct + '%';
          d.style.top = draftCoord.yPct + '%';
          d.textContent = '#' + (comments.length + 1);
          pinLayer.appendChild(d);
        }
      }

      function renderComments() {
        if (!cmtList) return;
        cmtList.textContent = '';
        if (cmtCount) cmtCount.textContent = String(comments.length);
        if (comments.length === 0) {
          var empty = document.createElement('div');
          empty.className = 'status-msg';
          empty.textContent = '暂无批注，点击左侧画面任意位置即可添加 #1 定点批注。';
          cmtList.appendChild(empty);
          return;
        }
        for (var i = 0; i < comments.length; i++) {
          (function (item) {
            var card = document.createElement('div');
            card.className = 'cmt-item' + (activeCommentId === item.id ? ' active' : '');
            var top = document.createElement('div');
            top.className = 'cmt-top';
            var left = document.createElement('div');
            var badge = document.createElement('span');
            badge.className = 'cmt-badge';
            badge.textContent = '#' + item.pinNumber + (typeof item.xPct === 'number' ? (' · ' + item.xPct.toFixed(0) + '%,' + item.yPct.toFixed(0) + '%') : '');
            var author = document.createElement('strong');
            author.style.marginLeft = '6px';
            author.textContent = item.author || '访客';
            left.appendChild(badge);
            left.appendChild(author);
            var ts = document.createElement('span');
            ts.style.color = 'var(--muted)';
            ts.textContent = new Date(item.createdAt).toLocaleString('zh-CN', { hour12: false });
            top.appendChild(left);
            top.appendChild(ts);

            var body = document.createElement('p');
            body.className = 'cmt-text';
            body.textContent = item.text;
            card.appendChild(top);
            card.appendChild(body);
            card.addEventListener('click', function () {
              activeCommentId = item.id;
              renderPins();
              renderComments();
            });
            cmtList.appendChild(card);
          })(comments[i]);
        }
      }

      renderPins();
      renderComments();

      if (form) {
        form.addEventListener('submit', function (ev) {
          ev.preventDefault();
          var text = textEl ? textEl.value.trim() : '';
          if (!text) return;
          submitEl.disabled = true;
          statusEl.textContent = '正在提交批注…';
          var headers = { 'Content-Type': 'application/json' };
          if (CFG.unlockToken) headers['X-Share-Unlock'] = CFG.unlockToken;
          fetch(CFG.commentsApiUrl, {
            method: 'POST',
            headers: headers,
            body: JSON.stringify({
              author: authorEl ? authorEl.value.trim() : '',
              text: text,
              xPct: draftCoord ? draftCoord.xPct : null,
              yPct: draftCoord ? draftCoord.yPct : null
            })
          })
            .then(function (r) { return r.json().then(function (j) { return { ok: r.ok, json: j }; }); })
            .then(function (res) {
              if (!res.ok || !res.json || !res.json.ok) {
                throw new Error((res.json && res.json.error) || '提交失败');
              }
              comments.push(res.json.comment);
              activeCommentId = res.json.comment.id;
              textEl.value = '';
              setDraftCoord(null);
              renderComments();
              statusEl.textContent = '已添加批注 #' + res.json.comment.pinNumber;
            })
            .catch(function (err) {
              statusEl.textContent = err && err.message ? err.message : '提交批注失败，请重试';
            })
            .finally(function () {
              submitEl.disabled = false;
            });
        });
      }
    })();
  </script>
</body>
</html>`;
  }

  function renderFolderGalleryHtml(folderSlug, items, mountPrefix) {
    const escSlug = escapeHtmlText(folderSlug);
    const totalViews = items.reduce((acc, it) => acc + it.viewCount, 0);
    const cardsHtml =
      items.length === 0
        ? `<div class="empty">该团队共享空间暂无未过期的分享内容。</div>`
        : items
            .map((it) => {
              const escTitle = escapeHtmlText(it.title);
              const href = escapeHtmlText(`${mountPrefix}/s/${it.shortId}`);
              const locked = Boolean(it.passwordHashHex);
              const isImg = it.mimeType.startsWith('image/');
              const thumb = !locked && isImg
                ? `<img src="${escapeHtmlText(`${mountPrefix}/s/${it.shortId}/raw`)}" alt="${escTitle}" loading="lazy" />`
                : `<div class="placeholder">${locked ? '🔒 密码保护' : it.mimeType === 'video/mp4' ? '🎬 视频录屏' : '📄 PDF 文档'}</div>`;
              return `<a class="card" href="${href}">
        <div class="thumb">${thumb}</div>
        <div class="info">
          <h3>${escTitle}</h3>
          <div class="meta">
            <span>👁 ${it.viewCount} 次浏览</span>
            <span>💬 ${it.comments.length} 条批注</span>
          </div>
        </div>
      </a>`;
            })
            .join('\n');

    return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>团队共享空间 · ${escSlug} · 瞬贴 PinShot</title>
  <style>
    :root { --bg:#0b0f19; --panel:#141a29; --soft:#1e263b; --ink:#f1f5f9; --muted:#94a3b8; --line:rgba(148,163,184,.18); --brand:#3b82f6; }
    * { box-sizing:border-box; }
    body { margin:0; min-height:100vh; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; }
    header { padding:18px 24px; background:var(--panel); border-bottom:1px solid var(--line); display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:12px; }
    h1 { margin:0; font-size:18px; }
    .stats { color:var(--muted); font-size:13px; }
    main { max-width:1240px; margin:0 auto; padding:24px 18px 48px; display:grid; grid-template-columns:repeat(auto-fill, minmax(260px, 1fr)); gap:16px; }
    .card { display:flex; flex-direction:column; border-radius:14px; overflow:hidden; background:var(--panel); border:1px solid var(--line); color:var(--ink); text-decoration:none; transition:transform 140ms ease, border-color 140ms ease; }
    .card:hover { transform:translateY(-2px); border-color:var(--brand); }
    .thumb { height:170px; background:var(--soft); display:flex; align-items:center; justify-content:center; overflow:hidden; }
    .thumb img { width:100%; height:100%; object-fit:cover; }
    .placeholder { font-size:14px; font-weight:700; color:var(--muted); }
    .info { padding:12px 14px; display:flex; flex-direction:column; gap:6px; }
    .info h3 { margin:0; font-size:14px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
    .meta { display:flex; align-items:center; justify-content:space-between; font-size:12px; color:var(--muted); }
    .empty { grid-column:1/-1; padding:48px 20px; text-align:center; color:var(--muted); background:var(--panel); border-radius:14px; border:1px solid var(--line); }
  </style>
</head>
<body>
  <header>
    <h1>📁 团队共享空间 · ${escSlug}</h1>
    <div class="stats">共 ${items.length} 项内容 · 累计 ${totalViews} 次浏览</div>
  </header>
  <main>${cardsHtml}</main>
</body>
</html>`;
  }

  // Derive a deterministic AES-256-GCM key from the server private key so paid guest order
  // license codes can survive restarts for authorized polling without ever storing plaintext on disk.
  const orderCipherKey = crypto
    .createHash('sha256')
    .update('pinshot-order-code-v1:')
    .update(keypair.privateKey.export({ format: 'der', type: 'pkcs8' }))
    .digest();

  function encryptOrderLicenseCode(plainCode) {
    const trimmed = String(plainCode || '').trim();
    if (!trimmed) return '';
    const iv = crypto.randomBytes(12);
    const cipher = crypto.createCipheriv('aes-256-gcm', orderCipherKey, iv);
    const ct = Buffer.concat([cipher.update(trimmed, 'utf8'), cipher.final()]);
    const tag = cipher.getAuthTag();
    return `enc1.${iv.toString('base64url')}.${tag.toString('base64url')}.${ct.toString('base64url')}`;
  }

  function decryptOrderLicenseCode(encValue) {
    const raw = String(encValue || '').trim();
    if (!raw) return '';
    const parts = raw.split('.');
    if (parts.length !== 4 || parts[0] !== 'enc1') return '';
    try {
      const iv = Buffer.from(parts[1], 'base64url');
      const tag = Buffer.from(parts[2], 'base64url');
      const ct = Buffer.from(parts[3], 'base64url');
      const decipher = crypto.createDecipheriv('aes-256-gcm', orderCipherKey, iv);
      decipher.setAuthTag(tag);
      return Buffer.concat([decipher.update(ct), decipher.final()]).toString('utf8');
    } catch {
      return '';
    }
  }

  function resolveAdminLicenseCode(record) {
    if (!record) return '';
    if (record.licenseCodeEnc) {
      const dec = decryptOrderLicenseCode(record.licenseCodeEnc);
      if (dec) return dec;
    }
    if (record.orderId) {
      const ord = store.getOrderById(record.orderId);
      if (ord && ord.issuedLicenseCodeEnc) {
        const dec = decryptOrderLicenseCode(ord.issuedLicenseCodeEnc);
        if (dec) return dec;
      }
    }
    return '';
  }

  function backfillEncryptedCodeIfMissing(record, rawCode) {
    if (!record || record.licenseCodeEnc) return;
    const norm = normalizeLicenseCode(rawCode);
    if (!norm || sha256Hex(norm) !== record.codeHash) return;
    record.licenseCodeEnc = encryptOrderLicenseCode(norm);
    store.touch(record);
  }

  function sanitizeOrderForResponse(order, { includeLicenseCode = false, extra = null } = {}) {
    const safe = { ...order };
    delete safe.guestTokenHash;
    delete safe.issuedLicenseCodeEnc;
    if (includeLicenseCode && order.status === 'paid') {
      let code = decryptOrderLicenseCode(order.issuedLicenseCodeEnc);
      if (!code && order.licenseId) {
        code = resolveAdminLicenseCode(store.getById(order.licenseId));
      }
      if (code) {
        safe.licenseCode = code;
      }
    }
    if (extra && typeof extra === 'object') {
      Object.assign(safe, extra);
    }
    return safe;
  }

  const jwtVerifier = new OneIdJwtVerifier({
    authIssuer: options.authIssuer || process.env.PINSHOT_AUTH_ISSUER || DEFAULT_AUTH_ISSUER,
    authJwksUrl: options.authJwksUrl || process.env.PINSHOT_AUTH_JWKS_URL || undefined,
    authAllowedAudiences: options.authAllowedAudiences,
    jwksProvider: options.jwksProvider,
    authPublicKeys: options.authPublicKeys,
    now: nowFn,
  });

  const rateLimiter = new SlidingWindowRateLimiter(nowFn);
  const rateLimits = {
    generalPerMin: options.disableRateLimit ? 0 : (options.rateLimits?.generalPerMin ?? 60),
    sensitivePerMin: options.disableRateLimit ? 0 : (options.rateLimits?.sensitivePerMin ?? 12),
  };

  let mutationQueue = Promise.resolve();
  function serializeMutation(fn) {
    const run = mutationQueue.then(fn, fn);
    mutationQueue = run.catch(() => {});
    return run;
  }

  function applyCorsHeaders(req, headers) {
    const origin = String(req.headers.origin || '').trim();
    if (origin && isAllowedCorsOrigin(origin, extraCorsOrigins)) {
      headers['Access-Control-Allow-Origin'] = origin;
      headers['Vary'] = 'Origin';
      headers['Access-Control-Allow-Methods'] = 'GET, POST, PUT, DELETE, OPTIONS';
      headers['Access-Control-Allow-Headers'] =
        'Authorization, Content-Type, X-Admin-Token, X-Order-Token, X-PinShot-Signature, X-PinShot-Device-Id, X-Manage-Token, X-Share-Unlock, X-Collection-Unlock, X-Collection-Token, X-Vault-Collection-Token, X-Share-Password, X-Share-Title, X-Share-Mime, X-Share-Expires-Hours, X-Share-Allow-Download, X-Share-Folder, X-Vault-Filename, X-Vault-Folder, X-Vault-Mime, X-Vault-Source-Device, X-Chunk-Sha256, X-Vault-Chunk-Sha256';
      headers['Access-Control-Expose-Headers'] = 'Content-Disposition, X-Vault-Sha256';
      headers['Access-Control-Max-Age'] = '600';
    }
  }

  function sendJson(req, res, statusCode, body, extraHeaders = {}) {
    const payload = JSON.stringify(body);
    const headers = {
      'Content-Type': 'application/json; charset=utf-8',
      'Content-Length': Buffer.byteLength(payload, 'utf8'),
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
      ...extraHeaders,
    };
    applyCorsHeaders(req, headers);
    res.writeHead(statusCode, headers);
    res.end(payload);
  }

  function resolveClientIp(req) {
    if (trustProxy) {
      const realIp = String(req.headers['x-real-ip'] || '').trim();
      if (realIp) return realIp;
      const xff = String(req.headers['x-forwarded-for'] || '').trim();
      if (xff) return xff.split(',')[0].trim();
    }
    return String(req.socket?.remoteAddress || '127.0.0.1');
  }

  function isAdminRole(role) {
    const upper = String(role || '').trim().toUpperCase();
    return upper === 'ADMIN' || upper === 'SUPER_ADMIN';
  }

  function isStaticAdminRequest(req) {
    return Boolean(adminToken && timingSafeTokenMatch(extractAdminToken(req), adminToken));
  }

  function isCachedPortalAdminRequest(req) {
    const bearer = extractBearerToken(req);
    if (!bearer) return false;
    const entry = adminPortalCache.get(sha256Hex(bearer));
    if (!entry) return false;
    if (entry.expiresAt <= nowFn()) {
      adminPortalCache.delete(sha256Hex(bearer));
      return false;
    }
    return true;
  }

  function cacheVerifiedPortalAdmin(tokenHash, role, actor, nowMs) {
    for (const [key, val] of adminPortalCache.entries()) {
      if (val.expiresAt <= nowMs) {
        adminPortalCache.delete(key);
      }
    }
    while (adminPortalCache.size >= ADMIN_PORTAL_CACHE_MAX_ENTRIES) {
      const oldestKey = adminPortalCache.keys().next().value;
      if (oldestKey === undefined) break;
      adminPortalCache.delete(oldestKey);
    }
    adminPortalCache.set(tokenHash, {
      expiresAt: nowMs + ADMIN_PORTAL_CACHE_TTL_MS,
      role,
      actor,
    });
  }

  async function verifyAdminRequest(req) {
    // 1. Static PINSHOT_ADMIN_TOKEN via Bearer or X-Admin-Token
    if (isStaticAdminRequest(req)) {
      return { ok: true, source: 'static_token', role: 'SUPER_ADMIN', actor: 'static-admin' };
    }

    const bearer = extractBearerToken(req);
    if (!bearer) {
      return {
        ok: false,
        statusCode: 401,
        errorCode: 'ADMIN_UNAUTHORIZED',
        error: '管理员身份验证失败',
      };
    }

    // 2. OneID 2.0 RS256 JWT with ADMIN / SUPER_ADMIN role
    try {
      const user = await jwtVerifier.verifyAccessToken(bearer);
      if (isAdminRole(user.role)) {
        return {
          ok: true,
          source: 'oneid_jwt',
          role: String(user.role || '').trim().toUpperCase(),
          actor: user.sub,
        };
      }
      return {
        ok: false,
        statusCode: 403,
        errorCode: 'ADMIN_FORBIDDEN',
        error: '当前账号无管理员权限',
      };
    } catch {
      // Not a valid OneID RS256 token; fall through to FWPT Portal Super-Admin JWT verification
    }

    // 3. FWPT Portal Super-Admin JWT verified via GET <portalProfileUrl> (60s hash-keyed cache)
    const nowMs = nowFn();
    const tokenHash = sha256Hex(bearer);
    const cached = adminPortalCache.get(tokenHash);
    if (cached) {
      if (cached.expiresAt > nowMs) {
        return { ok: true, source: 'portal_jwt_cache', role: cached.role, actor: cached.actor };
      }
      adminPortalCache.delete(tokenHash);
    }

    let profileDoc = null;
    if (portalProfileVerifier) {
      try {
        profileDoc = await portalProfileVerifier(bearer);
      } catch {
        profileDoc = null;
      }
    } else if (portalProfileUrl && looksLikeUnexpiredJwt(bearer, nowMs)) {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 5000);
      try {
        const resp = await fetch(portalProfileUrl, {
          method: 'GET',
          headers: {
            Authorization: `Bearer ${bearer}`,
            Accept: 'application/json',
          },
          signal: controller.signal,
        });
        if (resp.status === 200) {
          profileDoc = await resp.json();
        }
      } catch {
        profileDoc = null;
      } finally {
        clearTimeout(timer);
      }
    }

    if (profileDoc && (profileDoc.code === '00000' || profileDoc.success === true)) {
      const role = String(profileDoc.data?.role ?? profileDoc.role ?? '').trim().toUpperCase();
      if (isAdminRole(role)) {
        const actor = String(
          profileDoc.data?.username || profileDoc.data?.email || profileDoc.data?.id || 'portal-admin'
        );
        cacheVerifiedPortalAdmin(tokenHash, role, actor, nowMs);
        return { ok: true, source: 'portal_jwt', role, actor };
      }
      return {
        ok: false,
        statusCode: 403,
        errorCode: 'ADMIN_FORBIDDEN',
        error: '当前账号无管理员权限',
      };
    }

    return {
      ok: false,
      statusCode: 401,
      errorCode: 'ADMIN_UNAUTHORIZED',
      error: '管理员身份验证失败',
    };
  }

  async function requireAdminAuth(req, res) {
    const verdict = await verifyAdminRequest(req);
    if (!verdict.ok) {
      sendJson(req, res, verdict.statusCode, {
        ok: false,
        errorCode: verdict.errorCode,
        error: verdict.error,
      });
      return null;
    }
    return verdict;
  }

  async function requireOneIdUser(req, res) {
    const bearer = extractBearerToken(req);
    if (!bearer) {
      sendJson(req, res, 401, {
        ok: false,
        errorCode: 'AUTH_REQUIRED',
        error: '请先登录 FWPT 账号后再继续操作',
      });
      return null;
    }
    try {
      return await jwtVerifier.verifyAccessToken(bearer);
    } catch (err) {
      sendJson(req, res, 401, {
        ok: false,
        errorCode: 'INVALID_ACCESS_TOKEN',
        error: err.message || 'FWPT 账号令牌无效或已过期',
      });
      return null;
    }
  }

  function confirmOrderAndMintLicense(order, externalTxnId, nowMs) {
    if (order.status === 'refunded') {
      return {
        statusCode: 409,
        body: {
          ok: false,
          errorCode: 'ORDER_REFUNDED',
          error: '该订单已办理退款，不可重复确认',
          order: sanitizeOrderForResponse(order),
        },
      };
    }

    if (order.status === 'paid' && order.licenseId) {
      const existing = store.getById(order.licenseId);
      const safeOrder = sanitizeOrderForResponse(order, { includeLicenseCode: true });
      return {
        statusCode: 200,
        body: {
          ok: true,
          idempotent: true,
          upgradedToLifetime: Boolean(order.upgradedToLifetime),
          cumulativeYears: Number(existing?.cumulativeYears ?? order.cumulativeYearsAfter ?? 0),
          order: safeOrder,
          license: existing ? summarizeLicenseForAccount(existing, '', nowMs) : null,
          ...(safeOrder.licenseCode ? { licenseCode: safeOrder.licenseCode } : {}),
        },
      };
    }

    // Path 1: Account yearly order stacking (+ 3-year auto-upgrade to pro_lifetime)
    if (order.tier === 'pro_yearly' && order.accountId) {
      const existingYearly = findStackableAccountYearlyLicense(
        store.listByAccountId(order.accountId),
        nowMs
      );
      if (existingYearly) {
        const orderDays =
          Math.trunc(Number(order.durationDays || 0)) > 0
            ? Math.trunc(Number(order.durationDays))
            : YEAR_DURATION_DAYS;
        const orderYears =
          Number(order.durationYears || 0) > 0
            ? roundYears(order.durationYears)
            : roundYears(orderDays / YEAR_DURATION_DAYS) || 1;

        applyYearlyStack(existingYearly, {
          id: order.orderId,
          kind: 'order',
          years: orderYears,
          days: orderDays,
          nowMs,
          allowAutoUpgrade: true,
        });

        order.status = 'paid';
        order.paidAt = nowMs;
        order.externalTxnIdMasked = externalTxnId
          ? maskSensitiveId(externalTxnId)
          : order.externalTxnIdMasked;
        order.licenseId = existingYearly.licenseId;
        order.codeMasked = existingYearly.codeMasked;
        order.upgradedToLifetime = Boolean(existingYearly.autoUpgradedToLifetime);
        order.cumulativeYearsAfter = existingYearly.cumulativeYears;
        order.updatedAt = nowMs;

        store.records.set(existingYearly.licenseId, existingYearly);
        store.setOrder(order);
        store.saveAtomic();

        const safeOrder = sanitizeOrderForResponse(order, { includeLicenseCode: true });
        return {
          statusCode: 200,
          body: {
            ok: true,
            idempotent: false,
            stacked: true,
            upgradedToLifetime: Boolean(existingYearly.autoUpgradedToLifetime),
            cumulativeYears: existingYearly.cumulativeYears,
            order: safeOrder,
            license: summarizeLicenseForAccount(existingYearly, '', nowMs),
          },
        };
      }
    }

    const licenseId = generateLicenseId(nowMs);
    const normCode = generateLicenseCode();
    const isYearly = order.tier === 'pro_yearly';
    const orderDays = isYearly
      ? Math.trunc(Number(order.durationDays || 0)) || YEAR_DURATION_DAYS
      : 0;
    const orderYears = isYearly
      ? Number(order.durationYears || 0) > 0
        ? roundYears(order.durationYears)
        : roundYears(orderDays / YEAR_DURATION_DAYS) || 1
      : 0;
    const expiresAt = isYearly ? nowMs + orderDays * MS_PER_DAY : 0;

    const record = {
      licenseId,
      codeHash: sha256Hex(normCode),
      codeMasked: maskSensitiveId(normCode),
      licenseCodeEnc: encryptOrderLicenseCode(normCode),
      productId: order.productId,
      tier: order.tier,
      planScope: order.planScope || 'desktop',
      accountId: order.accountId,
      source: 'order',
      issuedAt: nowMs,
      expiresAt,
      durationYears: orderYears,
      durationDays: orderDays,
      cumulativeYears: isYearly ? orderYears : 0,
      autoUpgradedToLifetime: false,
      upgradedAt: 0,
      autoUpgradeOnThreeYears: true,
      startOnFirstActivation: false,
      firstActivatedAt: isYearly ? nowMs : 0,
      mergedIntoLicenseId: '',
      contributions: isYearly
        ? [
            {
              id: order.orderId,
              kind: 'order',
              years: orderYears,
              days: orderDays,
              addedAt: nowMs,
              status: 'active',
            },
          ]
        : [],
      maxDevices: order.maxDevices,
      activeDevices: [],
      unbindHistory: [],
      status: 'active',
      revokedAt: 0,
      revokedReason: '',
      licenseeHint: order.accountNameMasked || order.contactEmailMasked || '',
      orderRefMasked: maskSensitiveId(order.orderId),
      orderId: order.orderId,
      huaweiPurchaseHash: '',
      updatedAt: nowMs,
    };

    order.status = 'paid';
    order.paidAt = nowMs;
    order.externalTxnIdMasked = externalTxnId ? maskSensitiveId(externalTxnId) : order.externalTxnIdMasked;
    order.licenseId = record.licenseId;
    order.codeMasked = record.codeMasked;
    order.upgradedToLifetime = false;
    order.cumulativeYearsAfter = record.cumulativeYears;
    order.issuedLicenseCodeEnc = encryptOrderLicenseCode(normCode);
    order.updatedAt = nowMs;

    store.records.set(record.licenseId, record);
    store.codeHashIndex.set(record.codeHash, record.licenseId);
    store.setOrder(order);
    store.saveAtomic();

    const safeOrder = sanitizeOrderForResponse(order, { includeLicenseCode: true });
    return {
      statusCode: 200,
      body: {
        ok: true,
        idempotent: false,
        stacked: false,
        upgradedToLifetime: false,
        cumulativeYears: record.cumulativeYears,
        order: safeOrder,
        license: summarizeLicenseForAccount(record, '', nowMs),
        licenseCode: normCode,
      },
    };
  }

  function refundOrderAndRevokeLicense(order, reason, nowMs) {
    if (order.status === 'refunded') {
      const existingRec = order.licenseId ? store.getById(order.licenseId) : null;
      return {
        statusCode: 200,
        body: {
          ok: true,
          refunded: true,
          idempotent: true,
          order: sanitizeOrderForResponse(order),
          revokedLicenseId: existingRec?.status === 'revoked' ? existingRec.licenseId : '',
          ...(existingRec ? { license: summarizeLicenseForAccount(existingRec, '', nowMs) } : {}),
        },
      };
    }

    order.status = 'refunded';
    order.refundedAt = nowMs;
    order.issuedLicenseCodeEnc = '';
    order.updatedAt = nowMs;

    let revokedLicenseId = '';
    let downgradedFromLifetime = false;
    let updatedRecord = null;
    if (order.licenseId) {
      const record = store.getById(order.licenseId);
      if (record) {
        const contribs = Array.isArray(record.contributions) ? record.contributions : [];
        const matchedContrib = contribs.find(
          (c) => c.id === order.orderId && c.status === 'active'
        );
        if (matchedContrib && contribs.filter((c) => c.status === 'active').length > 1) {
          matchedContrib.status = 'refunded';
          const remainingActive = contribs.filter((c) => c.status === 'active');
          const remainingYears = roundYears(
            remainingActive.reduce((sum, c) => sum + Number(c.years || 0), 0)
          );
          const remainingDays = remainingActive.reduce(
            (sum, c) => sum + Math.trunc(Number(c.days || 0)),
            0
          );

          if (remainingActive.length === 0) {
            record.status = 'revoked';
            record.revokedAt = nowMs;
            record.revokedReason = reason || 'payment_refund';
            record.activeDevices = [];
            revokedLicenseId = record.licenseId;
          } else if (
            record.autoUpgradedToLifetime === true &&
            remainingYears < AUTO_UPGRADE_LIFETIME_YEARS &&
            remainingDays < AUTO_UPGRADE_LIFETIME_YEARS * YEAR_DURATION_DAYS
          ) {
            // Revert 3-year auto-upgrade cleanly back to pro_yearly by chronologically replaying
            // remaining active contributions (preserves non-contiguous gap renewals!).
            record.tier = 'pro_yearly';
            record.productId = productIdForTier('pro_yearly', record.planScope || 'desktop');
            record.autoUpgradedToLifetime = false;
            record.upgradedAt = 0;
            record.cumulativeYears = remainingYears;
            record.durationYears = remainingYears;
            record.durationDays = remainingDays;
            record.expiresAt = recomputeExpiresAtFromContributions(remainingActive, record, nowMs);
            downgradedFromLifetime = true;
          } else if (record.tier === 'pro_yearly') {
            record.cumulativeYears = remainingYears;
            record.durationYears = remainingYears;
            record.durationDays = remainingDays;
            if (Number(record.expiresAt || 0) > 0) {
              record.expiresAt = recomputeExpiresAtFromContributions(remainingActive, record, nowMs);
            }
          } else {
            // Still permanent (e.g. remaining active years >= 3)
            record.cumulativeYears = remainingYears;
            record.durationYears = remainingYears;
          }
          record.updatedAt = nowMs;
          store.records.set(record.licenseId, record);
          updatedRecord = record;
        } else {
          if (matchedContrib) {
            matchedContrib.status = 'refunded';
          }
          record.status = 'revoked';
          record.revokedAt = nowMs;
          record.revokedReason = reason || 'payment_refund';
          record.activeDevices = [];
          record.updatedAt = nowMs;
          store.records.set(record.licenseId, record);
          revokedLicenseId = record.licenseId;
          updatedRecord = record;
        }
      }
    }
    store.setOrder(order);
    store.saveAtomic();

    return {
      statusCode: 200,
      body: {
        ok: true,
        refunded: true,
        downgradedFromLifetime,
        order: sanitizeOrderForResponse(order),
        revokedLicenseId,
        ...(updatedRecord ? { license: summarizeLicenseForAccount(updatedRecord, '', nowMs) } : {}),
      },
    };
  }

  const sensitiveRoutes = new Set([
    '/api/v1/license/activate',
    '/api/v1/license/deactivate',
    '/api/v1/account/claim-code',
    '/api/v1/account/activate-device',
    '/api/v1/account/unbind-device',
    '/api/v1/orders/create',
    '/api/v1/admin/overview',
    '/api/v1/admin/licenses',
    '/api/v1/admin/licenses/bind-code',
    '/api/v1/admin/licenses/rotate-code',
    '/api/v1/admin/licenses/rotate-legacy-all',
    '/api/v1/admin/licenses/update-customer',
    '/api/v1/admin/licenses/update',
    '/api/v1/admin/orders',
    '/api/v1/admin/orders/update',
    '/api/v1/admin/orders/delete',
    '/api/v1/admin/devices/unbind',
    '/api/v1/orders/confirm',
    '/api/v1/license/issue',
    '/api/v1/license/revoke',
  ]);

  async function handleRequest(req, res) {
    const parsedUrl = new URL(req.url || '/', 'http://127.0.0.1');
    const pathname = parsedUrl.pathname.replace(/\/+$/, '') || '/';
    const method = (req.method || 'GET').toUpperCase();

    if (method === 'OPTIONS') {
      const headers = { 'Cache-Control': 'no-store' };
      applyCorsHeaders(req, headers);
      res.writeHead(204, headers);
      res.end();
      return;
    }

    // Per-IP sliding-window rate limit (bypassed for /healthz and verified admin requests)
    const shareNormalizedPath =
      pathname === '/pinshot-api'
        ? '/'
        : pathname.startsWith('/pinshot-api/')
          ? pathname.slice('/pinshot-api'.length)
          : pathname;
    const isSensitiveShareMutation =
      (method === 'POST' &&
        (shareNormalizedPath === '/api/v1/shares/upload' ||
          shareNormalizedPath === '/api/v1/vault/collections/share' ||
          /^\/(?:api\/v1\/shares|s)\/[^/]+\/(?:comments|unlock)$/.test(shareNormalizedPath) ||
          /^\/api\/v1\/vault\/collections\/[^/]+\/unlock$/.test(shareNormalizedPath))) ||
      (method === 'DELETE' &&
        (shareNormalizedPath.startsWith('/api/v1/shares/') ||
          shareNormalizedPath.startsWith('/api/v1/vault/collections/')));

    if (pathname !== '/healthz' && !isStaticAdminRequest(req) && !isCachedPortalAdminRequest(req)) {
      const ip = resolveClientIp(req);
      const gen = rateLimiter.check(`gen:${ip}`, rateLimits.generalPerMin);
      if (!gen.allowed) {
        sendJson(
          req,
          res,
          429,
          { ok: false, errorCode: 'RATE_LIMITED', error: '请求过于频繁，请稍后再试' },
          { 'Retry-After': String(gen.retryAfterSec) }
        );
        return;
      }
      if (sensitiveRoutes.has(pathname) || isSensitiveShareMutation) {
        const sens = rateLimiter.check(`sens:${ip}`, rateLimits.sensitivePerMin);
        if (!sens.allowed) {
          sendJson(
            req,
            res,
            429,
            { ok: false, errorCode: 'RATE_LIMITED', error: '操作过于频繁，请 1 分钟后再试' },
            { 'Retry-After': String(sens.retryAfterSec) }
          );
          return;
        }
      }
    }

    // ========================================================================
    // Cloud Vault Folder / Multi-File Collection Share (/api/v1/vault/collections*)
    // Owner creation/list/revoke requires OneID Bearer; viewer access is public + optional password
    // ========================================================================
    if (
      shareNormalizedPath === '/api/v1/vault/collections' ||
      shareNormalizedPath.startsWith('/api/v1/vault/collections/')
    ) {
      const colMountPrefix = resolveShareMountPrefix(req, pathname);
      // 1. POST /api/v1/vault/collections/share (Owner OneID Bearer)
      if (shareNormalizedPath === '/api/v1/vault/collections/share') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        const user = await requireOneIdUser(req, res);
        if (!user) return;
        let payload;
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 64 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        const createRes = await serializeMutation(() => {
          try {
            const out = collectionStore.createCollection(user.sub, {
              folderPath: payload.folderPath ?? payload.folder ?? '/',
              itemIds: Array.isArray(payload.itemIds) ? payload.itemIds : null,
              title: payload.title || '',
              password: payload.password || '',
              expiresInHours: payload.expiresInHours ?? payload.expiresHours ?? DEFAULT_SHARE_EXPIRES_HOURS,
              nowMs: nowFn(),
            });
            return { statusCode: 201, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'COLLECTION_SHARE_FAILED',
                error: err.message || '创建合集分享失败',
              },
            };
          }
        });
        sendJson(req, res, createRes.statusCode, createRes.body);
        return;
      }

      // 2. GET /api/v1/vault/collections (List owner's active collection shares)
      if (shareNormalizedPath === '/api/v1/vault/collections') {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const user = await requireOneIdUser(req, res);
        if (!user) return;
        const collections = collectionStore.listByOwner(user.sub, nowFn());
        sendJson(req, res, 200, { ok: true, collections });
        return;
      }

      const colRest = shareNormalizedPath.slice('/api/v1/vault/collections/'.length);
      const colSegs = colRest.split('/');
      let shareId = '';
      try {
        shareId = decodeURIComponent(colSegs[0] || '').trim();
      } catch {
        shareId = '';
      }

      // 3. DELETE /api/v1/vault/collections/:shareId (Revoke — Owner OneID Bearer)
      if (colSegs.length === 1 && method === 'DELETE') {
        const user = await requireOneIdUser(req, res);
        if (!user) return;
        const revRes = await serializeMutation(() => collectionStore.revoke(user.sub, shareId));
        if (revRes.status === 'invalid') {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_COLLECTION_ID', error: '合集分享标识无效' });
          return;
        }
        if (revRes.status !== 'ok') {
          sendJson(req, res, 404, { ok: false, errorCode: 'COLLECTION_NOT_FOUND', error: '未找到对应的合集分享' });
          return;
        }
        sendJson(req, res, 200, { ok: true, revoked: true, shareId: revRes.shareId });
        return;
      }

      const nowMs = nowFn();
      const lookup = collectionStore.getActive(shareId, nowMs);
      if (lookup.status === 'invalid') {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_COLLECTION_ID', error: '合集分享标识无效' });
        return;
      }
      if (lookup.status === 'expired') {
        sendJson(req, res, 410, { ok: false, errorCode: 'COLLECTION_EXPIRED', error: '该合集分享链接已过期失效' });
        return;
      }
      if (lookup.status !== 'ok' || !lookup.record) {
        sendJson(req, res, 404, { ok: false, errorCode: 'COLLECTION_NOT_FOUND', error: '该合集分享不存在或已被分享者取消' });
        return;
      }
      const colRecord = lookup.record;

      // 4. GET /api/v1/vault/collections/:shareId (Public metadata + item list when unlocked)
      if (colSegs.length === 1) {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const resolved = collectionStore.resolveItems(colRecord);
        const unlocked = isCollectionRequestUnlocked(req, parsedUrl, colRecord, nowMs);
        if (!unlocked) {
          sendJson(req, res, 200, {
            ok: true,
            shareId: colRecord.shareId,
            title: colRecord.title,
            folderPath: colRecord.folderPath,
            hasPassword: true,
            unlocked: false,
            createdAt: colRecord.createdAt,
            expiresAt: colRecord.expiresAt,
            itemCount: resolved.length,
            items: [],
          });
          return;
        }
        if (parsedUrl.searchParams.get('preview') !== '1') {
          await serializeMutation(() => {
            collectionStore.incrementView(colRecord);
          });
        }
        let totalBytes = 0;
        const items = resolved.map(({ item, relativePath }) => {
          totalBytes += Number(item.sizeBytes || 0);
          return {
            id: item.id,
            name: item.name,
            relativePath,
            folderPath: item.folderPath,
            mimeType: item.mimeType,
            sizeBytes: item.sizeBytes,
            updatedAt: item.updatedAt,
            contentUrl: `${colMountPrefix}/api/v1/vault/collections/${encodeURIComponent(colRecord.shareId)}/items/${encodeURIComponent(item.id)}/content`,
          };
        });
        sendJson(req, res, 200, {
          ok: true,
          shareId: colRecord.shareId,
          title: colRecord.title,
          folderPath: colRecord.folderPath,
          hasPassword: Boolean(colRecord.passwordHashHex),
          unlocked: true,
          createdAt: colRecord.createdAt,
          expiresAt: colRecord.expiresAt,
          viewCount: colRecord.viewCount,
          itemCount: items.length,
          totalBytes,
          archiveUrl: `${colMountPrefix}/api/v1/vault/collections/${encodeURIComponent(colRecord.shareId)}/archive.zip`,
          items,
        });
        return;
      }

      // 5. POST /api/v1/vault/collections/:shareId/unlock (Timing-safe password check -> signed unlock token)
      if (colSegs.length === 2 && colSegs[1] === 'unlock') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let bodyObj;
        try {
          bodyObj = parseJsonObjectBuffer(await readRawBody(req, 16 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, { ok: false, errorCode: 'INVALID_JSON', error: '请求格式无效' });
          return;
        }
        const pwd = String(bodyObj.password || '').trim();
        if (
          colRecord.passwordHashHex &&
          !verifySharePassword(pwd, colRecord.passwordSaltHex, colRecord.passwordHashHex)
        ) {
          sendJson(req, res, 401, {
            ok: false,
            errorCode: 'INVALID_SHARE_PASSWORD',
            error: '提取码不正确，请核对后重试',
          });
          return;
        }
        const issued = issueCollectionUnlockToken(colRecord, nowMs);
        const isHttps = String(req.headers['x-forwarded-proto'] || '')
          .toLowerCase()
          .startsWith('https');
        const cookieVal = `ps_col_${colRecord.shareId}=${encodeURIComponent(issued.token)}; HttpOnly; SameSite=Lax; Path=/; Max-Age=21600${isHttps ? '; Secure' : ''}`;
        sendJson(
          req,
          res,
          200,
          {
            ok: true,
            shareId: colRecord.shareId,
            unlockToken: issued.token,
            expiresAt: issued.expiresAt,
          },
          { 'Set-Cookie': cookieVal }
        );
        return;
      }

      // 6. GET /api/v1/vault/collections/:shareId/archive.zip (Stream standard zero-dep ZIP)
      if (colSegs.length === 2 && colSegs[1] === 'archive.zip') {
        if (method !== 'GET' && method !== 'HEAD') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        if (!isCollectionRequestUnlocked(req, parsedUrl, colRecord, nowMs)) {
          sendJson(req, res, 403, {
            ok: false,
            errorCode: 'COLLECTION_LOCKED',
            error: '该合集受提取码保护，请先输入提取码解锁',
          });
          return;
        }
        try {
          const { zipBuffer } = collectionStore.buildArchiveZip(colRecord);
          const asciiName = `pinshot_collection_${colRecord.shareId}.zip`;
          const utf8Name = encodeURIComponent(`${colRecord.title}.zip`);
          const zipHeaders = {
            'Content-Type': 'application/zip',
            'Content-Length': zipBuffer.length,
            'Content-Disposition': `attachment; filename="${asciiName}"; filename*=UTF-8''${utf8Name}`,
            'Content-Security-Policy': 'sandbox',
            'X-Content-Type-Options': 'nosniff',
            'Cross-Origin-Resource-Policy': 'same-origin',
            'Cache-Control': 'no-store',
          };
          applyCorsHeaders(req, zipHeaders);
          res.writeHead(200, zipHeaders);
          if (method === 'HEAD') {
            res.end();
          } else {
            res.end(zipBuffer);
          }
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'COLLECTION_ARCHIVE_FAILED',
            error: err.message || '打包合集下载失败',
          });
        }
        return;
      }

      // 7. GET /api/v1/vault/collections/:shareId/items/:itemId/content
      if (colSegs.length === 4 && colSegs[1] === 'items' && colSegs[3] === 'content') {
        if (method !== 'GET' && method !== 'HEAD') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        if (!isCollectionRequestUnlocked(req, parsedUrl, colRecord, nowMs)) {
          sendJson(req, res, 403, {
            ok: false,
            errorCode: 'COLLECTION_LOCKED',
            error: '该合集受提取码保护，请先输入提取码解锁',
          });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(colSegs[2] || '').trim();
        } catch {
          itemId = '';
        }
        const resolved = collectionStore.resolveItems(colRecord);
        const matched = resolved.find((e) => e.item.id === itemId);
        if (!matched) {
          sendJson(req, res, 404, {
            ok: false,
            errorCode: 'COLLECTION_ITEM_NOT_FOUND',
            error: '未在该合集中找到对应文档',
          });
          return;
        }
        let stat;
        try {
          stat = fs.statSync(matched.binPath);
        } catch {
          sendJson(req, res, 404, { ok: false, errorCode: 'COLLECTION_ITEM_NOT_FOUND', error: '文档文件不存在' });
          return;
        }
        const wantDownload = parsedUrl.searchParams.get('download') === '1';
        const forceAttachment = wantDownload || isActiveSandboxedMime(matched.item.mimeType);
        const dotIdx = matched.item.name.lastIndexOf('.');
        const ext = dotIdx > 0 ? matched.item.name.slice(dotIdx + 1).toLowerCase() : 'bin';
        const asciiFallback = `col_${matched.item.id}.${ext}`;
        const utf8Encoded = encodeURIComponent(matched.item.name);
        const disp = forceAttachment
          ? `attachment; filename="${asciiFallback}"; filename*=UTF-8''${utf8Encoded}`
          : `inline; filename="${asciiFallback}"; filename*=UTF-8''${utf8Encoded}`;
        const contentHeaders = {
          'Content-Type': matched.item.mimeType || 'application/octet-stream',
          'Content-Disposition': disp,
          'Content-Security-Policy': 'sandbox',
          'X-Content-Type-Options': 'nosniff',
          'Cross-Origin-Resource-Policy': 'same-origin',
          'Accept-Ranges': 'bytes',
          'Cache-Control': 'private, max-age=60',
          'X-Vault-Sha256': matched.item.sha256,
        };
        applyCorsHeaders(req, contentHeaders);

        const rangeHeader = String(req.headers.range || '').trim();
        if (rangeHeader.startsWith('bytes=') && stat.size > 0) {
          const m = /^bytes=(\d*)-(\d*)$/.exec(rangeHeader);
          if (m) {
            const start = m[1] ? Number(m[1]) : 0;
            const end = m[2] ? Math.min(stat.size - 1, Number(m[2])) : stat.size - 1;
            if (Number.isFinite(start) && Number.isFinite(end) && start >= 0 && start <= end && start < stat.size) {
              res.writeHead(206, {
                ...contentHeaders,
                'Content-Range': `bytes ${start}-${end}/${stat.size}`,
                'Content-Length': end - start + 1,
              });
              if (method === 'HEAD') {
                res.end();
              } else {
                fs.createReadStream(matched.binPath, { start, end }).pipe(res);
              }
              return;
            }
          }
        }

        res.writeHead(200, {
          ...contentHeaders,
          'Content-Length': stat.size,
        });
        if (method === 'HEAD') {
          res.end();
        } else {
          fs.createReadStream(matched.binPath).pipe(res);
        }
        return;
      }

      sendJson(req, res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '合集分享接口不存在' });
      return;
    }

    // ========================================================================
    // Official Zero-Config OneID Personal Cloud Document Vault (/api/v1/vault/*)
    // Also transparently mounted under /pinshot-api/api/v1/vault/*
    // ========================================================================
    if (shareNormalizedPath.startsWith('/api/v1/vault/')) {
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const accountId = user.sub;
      const nowMs = nowFn();
      const isPro = hasActiveProEntitlementForAccount(accountId, nowMs);

      // 1. GET /api/v1/vault/quota
      if (shareNormalizedPath === '/api/v1/vault/quota') {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const summary = vaultStore.getQuotaSummary(accountId, isPro);
        sendJson(req, res, 200, {
          ok: true,
          ...summary,
        });
        return;
      }

      // 2. GET /api/v1/vault/list?folder=/...&includeTrash=0|1
      if (shareNormalizedPath === '/api/v1/vault/list') {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const folderParam = parsedUrl.searchParams.get('folder') || '/';
        const incRaw = String(parsedUrl.searchParams.get('includeTrash') || '0').trim().toLowerCase();
        const includeTrash = incRaw === '1' || incRaw === 'true';
        const trashOnlyRaw = String(parsedUrl.searchParams.get('trashOnly') || '0').trim().toLowerCase();
        const trashOnly = trashOnlyRaw === '1' || trashOnlyRaw === 'true';
        try {
          const listed = vaultStore.listFolder(accountId, {
            folder: folderParam,
            includeTrash,
            trashOnly,
            isPro,
          });
          sendJson(req, res, 200, { ok: true, ...listed });
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_VAULT_FOLDER',
            error: err.message || '目录路径无效',
          });
        }
        return;
      }

      // 3. POST /api/v1/vault/mkdir
      if (shareNormalizedPath === '/api/v1/vault/mkdir') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let rawBuf;
        let payload;
        try {
          rawBuf = await readRawBody(req, 32 * 1024);
          payload = parseJsonObjectBuffer(rawBuf);
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        const rawFolder = String(payload.folderPath ?? payload.folder ?? payload.path ?? '').trim();
        if (!rawFolder) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'INVALID_VAULT_FOLDER',
            error: '请提供要创建的文件夹路径',
          });
          return;
        }
        const mkdirRes = await serializeMutation(() => {
          try {
            const out = vaultStore.mkdir(accountId, rawFolder);
            return { statusCode: out.created ? 201 : 200, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'INVALID_VAULT_FOLDER',
                error: err.message || '创建文件夹失败',
              },
            };
          }
        });
        sendJson(req, res, mkdirRes.statusCode, mkdirRes.body);
        return;
      }

      // 4a. POST /api/v1/vault/upload/init (Chunked Resumable Upload + SHA-256 Instant Dedup 秒传)
      if (shareNormalizedPath === '/api/v1/vault/upload/init') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let payload;
        try {
          const rawBuf = await readRawBody(req, 128 * 1024);
          payload = parseJsonObjectBuffer(rawBuf);
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '初始化上传请求格式无效',
          });
          return;
        }
        const initRes = await serializeMutation(() => {
          try {
            const out = vaultStore.initChunkedUpload(accountId, {
              folder: payload.folder ?? payload.folderPath ?? '/',
              fileName: payload.fileName ?? payload.name ?? '',
              totalBytes: payload.totalBytes,
              sha256: payload.sha256,
              ocrText: payload.ocrText,
              tags: payload.tags,
              sourceDevice: payload.sourceDevice ?? req.headers['x-vault-source-device'] ?? '',
              overwrite: payload.overwrite !== false,
              isPro,
              nowMs: nowFn(),
            });
            return { statusCode: out.instantDedup ? 201 : 200, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_UPLOAD_INIT_FAILED',
                error: err.message || '初始化分片上传失败',
              },
            };
          }
        });
        sendJson(req, res, initRes.statusCode, initRes.body);
        return;
      }

      // 4b. PUT / POST /api/v1/vault/upload/chunk/:uploadId/:chunkIndex
      if (shareNormalizedPath.startsWith('/api/v1/vault/upload/chunk/')) {
        if (method !== 'PUT' && method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 PUT 或 POST' });
          return;
        }
        const rest = shareNormalizedPath.slice('/api/v1/vault/upload/chunk/'.length);
        const segs = rest.split('/');
        if (segs.length !== 2) {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_CHUNK_ROUTE', error: '分片上传路径格式无效' });
          return;
        }
        let uploadId = '';
        try {
          uploadId = decodeURIComponent(segs[0]).trim();
        } catch {
          uploadId = '';
        }
        const chunkIndex = Number(segs[1]);
        if (!Number.isInteger(chunkIndex) || chunkIndex < 0) {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_CHUNK_INDEX', error: '分片序号无效' });
          return;
        }

        const ct = String(req.headers['content-type'] || '')
          .split(';')[0]
          .trim()
          .toLowerCase();
        const isJsonChunk = ct === 'application/json';
        const maxChunkWire = isJsonChunk
          ? Math.ceil(vaultStore.chunkSizeBytes * 1.38) + 32_768
          : vaultStore.chunkSizeBytes + 1024;
        let rawChunkBuf;
        try {
          rawChunkBuf = await readRawBody(req, maxChunkWire);
        } catch (err) {
          sendJson(
            req,
            res,
            err.statusCode || 413,
            {
              ok: false,
              errorCode: err.errorCode || 'CHUNK_TOO_LARGE',
              error: err.message || '分片大小超过单片上限',
            },
            { Connection: 'close' }
          );
          return;
        }

        let chunkBuffer = null;
        let chunkSha256 = '';
        if (isJsonChunk) {
          let payload;
          try {
            payload = parseJsonObjectBuffer(rawChunkBuf);
          } catch (err) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: err.errorCode || 'INVALID_JSON',
              error: '分片 JSON 请求格式无效',
            });
            return;
          }
          const rawB64 = String(payload.dataBase64 || '').trim();
          const compact = rawB64.replace(/\s+/g, '');
          if (!compact || !/^[A-Za-z0-9+/_=-]+$/.test(compact)) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: 'INVALID_BASE64',
              error: '缺少有效的分片二进制内容',
            });
            return;
          }
          chunkBuffer = Buffer.from(compact.replace(/-/g, '+').replace(/_/g, '/'), 'base64');
          chunkSha256 = String(payload.chunkSha256 || '').trim();
        } else {
          chunkBuffer = rawChunkBuf;
          chunkSha256 = String(
            req.headers['x-chunk-sha256'] ||
              req.headers['x-vault-chunk-sha256'] ||
              parsedUrl.searchParams.get('chunkSha256') ||
              ''
          ).trim();
        }

        try {
          const saved = vaultStore.saveUploadChunk(accountId, {
            uploadId,
            chunkIndex,
            chunkBuffer,
            chunkSha256,
            nowMs: nowFn(),
          });
          sendJson(req, res, 200, { ok: true, ...saved });
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'CHUNK_UPLOAD_FAILED',
            error: err.message || '保存分片失败',
          });
        }
        return;
      }

      // 4c. POST /api/v1/vault/upload/complete/:uploadId
      if (shareNormalizedPath.startsWith('/api/v1/vault/upload/complete/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let uploadId = '';
        try {
          uploadId = decodeURIComponent(
            shareNormalizedPath.slice('/api/v1/vault/upload/complete/'.length)
          ).trim();
        } catch {
          uploadId = '';
        }
        const completeRes = await serializeMutation(() => {
          try {
            const out = vaultStore.completeChunkedUpload(accountId, {
              uploadId,
              isPro,
              nowMs: nowFn(),
            });
            return { statusCode: 201, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_COMPLETE_FAILED',
                error: err.message || '合并分片文档失败',
                ...(Array.isArray(err.missingChunks) ? { missingChunks: err.missingChunks } : {}),
              },
            };
          }
        });
        sendJson(req, res, completeRes.statusCode, completeRes.body);
        return;
      }

      // 4. POST /api/v1/vault/upload (JSON dataBase64 OR raw binary body up to 25 MB)
      if (shareNormalizedPath === '/api/v1/vault/upload') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        const contentType = String(req.headers['content-type'] || '')
          .split(';')[0]
          .trim()
          .toLowerCase();
        const isJsonUpload = contentType === 'application/json' || contentType === '';
        const maxWireBytes = isJsonUpload
          ? Math.ceil(vaultStore.maxUploadBytes * 1.38) + 65_536
          : vaultStore.maxUploadBytes;

        let rawUploadBuf;
        try {
          rawUploadBuf = await readRawBody(req, maxWireBytes);
        } catch (err) {
          sendJson(
            req,
            res,
            err.statusCode || 413,
            {
              ok: false,
              errorCode: err.errorCode || 'VAULT_FILE_TOO_LARGE',
              error: err.message || '上传文档体积超过 25 MB 上限',
            },
            { Connection: 'close' }
          );
          return;
        }

        let fileName = '';
        let folderPath = '/';
        let dataBuffer = null;
        let overwrite = true;
        let ocrText = undefined;
        let tags = undefined;
        let sourceDevice = '';

        if (isJsonUpload) {
          let payload;
          try {
            payload = parseJsonObjectBuffer(rawUploadBuf);
          } catch (err) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: err.errorCode || 'INVALID_JSON',
              error: '上传 JSON 格式无效',
            });
            return;
          }
          fileName = String(payload.name ?? payload.fileName ?? '').trim();
          folderPath = String(payload.folderPath ?? payload.folder ?? '/').trim() || '/';
          overwrite = payload.overwrite !== false;
          ocrText = payload.ocrText;
          tags = payload.tags;
          sourceDevice = String(payload.sourceDevice ?? req.headers['x-vault-source-device'] ?? '');
          const rawB64 = String(payload.dataBase64 || '').trim();
          const b64Part = rawB64.includes(',') ? rawB64.slice(rawB64.indexOf(',') + 1).trim() : rawB64;
          const compactB64 = b64Part.replace(/\s+/g, '');
          if (!compactB64 || !/^[A-Za-z0-9+/_=-]+$/.test(compactB64)) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: 'INVALID_BASE64',
              error: '缺少有效的文档二进制编码内容',
            });
            return;
          }
          dataBuffer = Buffer.from(
            compactB64.replace(/-/g, '+').replace(/_/g, '/'),
            'base64'
          );
        } else {
          const decodeHdr = (val) => {
            const s = String(val || '').trim();
            if (!s) return '';
            try {
              return decodeURIComponent(s);
            } catch {
              return s;
            }
          };
          fileName =
            parsedUrl.searchParams.get('name') ||
            decodeHdr(req.headers['x-vault-filename']) ||
            '';
          folderPath =
            parsedUrl.searchParams.get('folderPath') ||
            parsedUrl.searchParams.get('folder') ||
            decodeHdr(req.headers['x-vault-folder']) ||
            '/';
          sourceDevice = decodeHdr(req.headers['x-vault-source-device']) || '';
          const owParam = parsedUrl.searchParams.get('overwrite');
          if (owParam !== null) {
            overwrite = !['0', 'false', 'no'].includes(owParam.trim().toLowerCase());
          }
          dataBuffer = rawUploadBuf;
        }

        const uploadRes = await serializeMutation(() => {
          try {
            const saved = vaultStore.uploadFile(accountId, {
              name: fileName,
              folderPath,
              dataBuffer,
              overwrite,
              ocrText,
              tags,
              sourceDevice,
              isPro,
              nowMs: nowFn(),
            });
            return { statusCode: 201, body: { ok: true, ...saved } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_UPLOAD_FAILED',
                error: err.message || '上传文档至个人云空间失败',
              },
            };
          }
        });
        sendJson(req, res, uploadRes.statusCode, uploadRes.body);
        return;
      }

      // 5. GET /api/v1/vault/download/:itemId
      if (shareNormalizedPath.startsWith('/api/v1/vault/download/')) {
        if (method !== 'GET' && method !== 'HEAD') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/download/'.length)).trim();
        } catch {
          itemId = '';
        }
        const dl = vaultStore.resolveDownload(accountId, itemId);
        if (dl.status === 'invalid') {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_VAULT_ITEM_ID', error: '文档标识无效' });
          return;
        }
        if (dl.status !== 'ok' || !dl.item || !dl.binPath) {
          sendJson(req, res, 404, { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '未找到对应的云空间文档' });
          return;
        }
        let stat;
        try {
          stat = fs.statSync(dl.binPath);
        } catch {
          sendJson(req, res, 404, { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '云空间文档文件不存在' });
          return;
        }
        const dotIdx = dl.item.name.lastIndexOf('.');
        const ext = dotIdx > 0 ? dl.item.name.slice(dotIdx + 1).toLowerCase() : 'bin';
        const asciiFallback = `vault_${dl.item.id}.${ext}`;
        const utf8Encoded = encodeURIComponent(dl.item.name);
        const dlHeaders = {
          'Content-Type': dl.item.mimeType || 'application/octet-stream',
          'Content-Length': stat.size,
          'Content-Disposition': `attachment; filename="${asciiFallback}"; filename*=UTF-8''${utf8Encoded}`,
          'Content-Security-Policy': 'sandbox',
          'X-Content-Type-Options': 'nosniff',
          'Cross-Origin-Resource-Policy': 'same-origin',
          'Cache-Control': 'no-store',
          'X-Vault-Sha256': dl.item.sha256,
        };
        applyCorsHeaders(req, dlHeaders);
        res.writeHead(200, dlHeaders);
        if (method === 'HEAD') {
          res.end();
        } else {
          fs.createReadStream(dl.binPath).pipe(res);
        }
        return;
      }

      // 6. POST /api/v1/vault/trash/:itemId
      if (shareNormalizedPath.startsWith('/api/v1/vault/trash/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/trash/'.length)).trim();
        } catch {
          itemId = '';
        }
        const out = await serializeMutation(() =>
          vaultStore.trashItem(accountId, itemId, { isPro, nowMs: nowFn() })
        );
        if (out.status === 'invalid') {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_VAULT_ITEM_ID', error: '文档标识无效' });
          return;
        }
        if (out.status !== 'ok') {
          sendJson(req, res, 404, { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '未找到对应的云空间文档' });
          return;
        }
        sendJson(req, res, 200, {
          ok: true,
          trashed: true,
          item: out.item,
          usedBytes: out.usedBytes,
          quotaBytes: out.quotaBytes,
          itemCount: out.itemCount,
          trashCount: out.trashCount,
        });
        return;
      }

      // 7. POST /api/v1/vault/restore/:itemId
      if (shareNormalizedPath.startsWith('/api/v1/vault/restore/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/restore/'.length)).trim();
        } catch {
          itemId = '';
        }
        const out = await serializeMutation(() =>
          vaultStore.restoreItem(accountId, itemId, { isPro, nowMs: nowFn() })
        );
        if (out.status === 'invalid') {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_VAULT_ITEM_ID', error: '文档标识无效' });
          return;
        }
        if (out.status !== 'ok') {
          sendJson(req, res, 404, { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '未找到对应的回收站文档' });
          return;
        }
        sendJson(req, res, 200, {
          ok: true,
          restored: true,
          item: out.item,
          usedBytes: out.usedBytes,
          quotaBytes: out.quotaBytes,
          itemCount: out.itemCount,
          trashCount: out.trashCount,
        });
        return;
      }

      // 8. DELETE /api/v1/vault/purge/:itemId (also accepts POST for strict corporate proxies)
      if (shareNormalizedPath.startsWith('/api/v1/vault/purge/')) {
        if (method !== 'DELETE' && method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 DELETE' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/purge/'.length)).trim();
        } catch {
          itemId = '';
        }
        const out = await serializeMutation(() => vaultStore.purgeItem(accountId, itemId, { isPro }));
        if (out.status === 'invalid') {
          sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_VAULT_ITEM_ID', error: '文档标识无效' });
          return;
        }
        if (out.status !== 'ok') {
          sendJson(req, res, 404, { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '未找到对应的云空间文档' });
          return;
        }
        sendJson(req, res, 200, {
          ok: true,
          purged: true,
          itemId: out.itemId,
          usedBytes: out.usedBytes,
          quotaBytes: out.quotaBytes,
          itemCount: out.itemCount,
          trashCount: out.trashCount,
        });
        return;
      }

      // 9. POST /api/v1/vault/rename/:itemId
      if (shareNormalizedPath.startsWith('/api/v1/vault/rename/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/rename/'.length)).trim();
        } catch {
          itemId = '';
        }
        let payload;
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 16 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        const renameRes = await serializeMutation(() => {
          try {
            const out = vaultStore.renameItem(accountId, itemId, payload.newName, { nowMs: nowFn() });
            return { statusCode: 200, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_RENAME_FAILED',
                error: err.message || '重命名文档失败',
              },
            };
          }
        });
        sendJson(req, res, renameRes.statusCode, renameRes.body);
        return;
      }

      // 10. POST /api/v1/vault/move
      if (shareNormalizedPath === '/api/v1/vault/move') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let payload;
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 32 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        const moveRes = await serializeMutation(() => {
          try {
            const out = vaultStore.moveItems(
              accountId,
              payload.itemIds,
              payload.targetFolder ?? payload.folder ?? '/',
              { nowMs: nowFn() }
            );
            return { statusCode: 200, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_MOVE_FAILED',
                error: err.message || '移动文档失败',
              },
            };
          }
        });
        sendJson(req, res, moveRes.statusCode, moveRes.body);
        return;
      }

      // 11. POST /api/v1/vault/batch-zip
      if (shareNormalizedPath === '/api/v1/vault/batch-zip') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let payload;
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 32 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        try {
          const { zipBuffer } = vaultStore.buildBatchZip(accountId, payload.itemIds);
          const zipHeaders = {
            'Content-Type': 'application/zip',
            'Content-Length': zipBuffer.length,
            'Content-Disposition': 'attachment; filename="pinshot-vault-batch.zip"',
            'X-Content-Type-Options': 'nosniff',
            'Cache-Control': 'no-store',
          };
          applyCorsHeaders(req, zipHeaders);
          res.writeHead(200, zipHeaders);
          res.end(zipBuffer);
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'BATCH_ZIP_FAILED',
            error: err.message || '批量打包下载失败',
          });
        }
        return;
      }

      // 12. GET /api/v1/vault/versions/:itemId & POST /api/v1/vault/versions/:itemId/restore/:versionId
      if (shareNormalizedPath.startsWith('/api/v1/vault/versions/')) {
        const rest = shareNormalizedPath.slice('/api/v1/vault/versions/'.length);
        const segs = rest.split('/');
        if (segs.length === 1) {
          if (method !== 'GET') {
            sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
            return;
          }
          let itemId = '';
          try {
            itemId = decodeURIComponent(segs[0]).trim();
          } catch {
            itemId = '';
          }
          try {
            const out = vaultStore.listVersions(accountId, itemId);
            sendJson(req, res, 200, { ok: true, ...out });
          } catch (err) {
            sendJson(req, res, err.statusCode || 400, {
              ok: false,
              errorCode: err.errorCode || 'VAULT_VERSIONS_FAILED',
              error: err.message || '读取历史版本失败',
            });
          }
          return;
        }
        if (segs.length === 3 && segs[1] === 'restore') {
          if (method !== 'POST') {
            sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
            return;
          }
          let itemId = '';
          let versionId = '';
          try {
            itemId = decodeURIComponent(segs[0]).trim();
            versionId = decodeURIComponent(segs[2]).trim();
          } catch {
            itemId = '';
            versionId = '';
          }
          const restoreRes = await serializeMutation(() => {
            try {
              const out = vaultStore.restoreVersion(accountId, itemId, versionId, {
                isPro,
                nowMs: nowFn(),
              });
              return { statusCode: 200, body: { ok: true, ...out } };
            } catch (err) {
              return {
                statusCode: err.statusCode || 400,
                body: {
                  ok: false,
                  errorCode: err.errorCode || 'VAULT_VERSION_RESTORE_FAILED',
                  error: err.message || '回滚历史版本失败',
                },
              };
            }
          });
          sendJson(req, res, restoreRes.statusCode, restoreRes.body);
          return;
        }
        sendJson(req, res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '历史版本接口路径无效' });
        return;
      }

      // 13. POST /api/v1/vault/share/:itemId (0-reupload Vault -> ShareStore link)
      if (shareNormalizedPath.startsWith('/api/v1/vault/share/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(shareNormalizedPath.slice('/api/v1/vault/share/'.length)).trim();
        } catch {
          itemId = '';
        }
        let payload = {};
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 16 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '分享参数格式无效',
          });
          return;
        }
        const shareRes = await serializeMutation(() => {
          const dl = vaultStore.resolveDownload(accountId, itemId);
          if (dl.status === 'invalid') {
            return {
              statusCode: 400,
              body: { ok: false, errorCode: 'INVALID_VAULT_ITEM_ID', error: '文档标识无效' },
            };
          }
          if (dl.status !== 'ok' || !dl.item || !dl.binPath || dl.item.trashedAt) {
            return {
              statusCode: 404,
              body: { ok: false, errorCode: 'VAULT_ITEM_NOT_FOUND', error: '未找到可分享的云空间文档' },
            };
          }
          try {
            const mediaBuffer = fs.readFileSync(dl.binPath);
            const expiresHours =
              payload.expiresInHours ?? payload.expiresHours ?? DEFAULT_SHARE_EXPIRES_HOURS;
            const created = shareStore.createShare({
              title: payload.title || dl.item.name,
              mimeType: dl.item.mimeType,
              mediaBuffer,
              password: String(payload.password || ''),
              expiresHours: Number(expiresHours),
              maxViews: Number(payload.maxViews || 0),
              allowDownload: payload.allowDownload !== false,
              ownerAccountId: accountId,
              allowVaultDocTypes: true,
              nowMs: nowFn(),
            });
            const publicBase = resolvePublicShareBaseUrl(req);
            const rec = created.record;
            const shareUrl = `${publicBase}/s/${rec.shortId}`;
            const hasPassword = Boolean(rec.passwordHashHex);
            vaultStore.recordShareEvent(accountId, dl.item.id, {
              shareId: rec.shortId,
              shareUrl,
              expiresAt: rec.expiresAt,
              hasPassword,
              nowMs: nowFn(),
            });
            return {
              statusCode: 201,
              body: {
                ok: true,
                shareId: rec.shortId,
                shortId: rec.shortId,
                shareUrl,
                rawUrl: `${publicBase}/s/${rec.shortId}/raw`,
                expiresAt: rec.expiresAt,
                hasPassword,
                maxViews: rec.maxViews,
                manageToken: created.manageToken,
              },
            };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_SHARE_FAILED',
                error: err.message || '生成云端公开分享链接失败',
              },
            };
          }
        });
        sendJson(req, res, shareRes.statusCode, shareRes.body);
        return;
      }

      // 14. POST /api/v1/vault/ocr-index/:itemId
      if (shareNormalizedPath.startsWith('/api/v1/vault/ocr-index/')) {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }
        let itemId = '';
        try {
          itemId = decodeURIComponent(
            shareNormalizedPath.slice('/api/v1/vault/ocr-index/'.length)
          ).trim();
        } catch {
          itemId = '';
        }
        let payload;
        try {
          payload = parseJsonObjectBuffer(await readRawBody(req, 128 * 1024));
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'INVALID_JSON',
            error: err.message || '请求格式无效',
          });
          return;
        }
        const idxRes = await serializeMutation(() => {
          try {
            const out = vaultStore.updateOcrIndex(accountId, itemId, {
              ocrText: payload.ocrText,
              tags: payload.tags,
              sourceDevice: payload.sourceDevice,
              nowMs: nowFn(),
            });
            return { statusCode: 200, body: { ok: true, ...out } };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'VAULT_OCR_INDEX_FAILED',
                error: err.message || '更新文档全文检索索引失败',
              },
            };
          }
        });
        sendJson(req, res, idxRes.statusCode, idxRes.body);
        return;
      }

      // 15. GET /api/v1/vault/search?q=...&folder=...
      if (shareNormalizedPath === '/api/v1/vault/search') {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const q = parsedUrl.searchParams.get('q') || '';
        const folder = parsedUrl.searchParams.get('folder') || '/';
        const incRaw = String(parsedUrl.searchParams.get('includeTrash') || '0').trim().toLowerCase();
        const includeTrash = incRaw === '1' || incRaw === 'true';
        try {
          const out = vaultStore.searchItems(accountId, { query: q, folder, includeTrash });
          sendJson(req, res, 200, { ok: true, ...out });
        } catch (err) {
          sendJson(req, res, err.statusCode || 400, {
            ok: false,
            errorCode: err.errorCode || 'VAULT_SEARCH_FAILED',
            error: err.message || '搜索个人云空间失败',
          });
        }
        return;
      }

      // 16. GET /api/v1/vault/events?since=<cursor>
      if (shareNormalizedPath === '/api/v1/vault/events') {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        const since = parsedUrl.searchParams.get('since') || '0';
        const out = vaultStore.getEvents(accountId, { since });
        sendJson(req, res, 200, { ok: true, ...out });
        return;
      }

      sendJson(req, res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '云空间接口不存在' });
      return;
    }

    // ========================================================================
    // Official Hosted Cloud Share Hub Routes (/s/*, /f/*, /api/v1/shares/*)
    // Also transparently mounted under /pinshot-api/*
    // ========================================================================
    const shareMountPrefix = resolveShareMountPrefix(req, pathname);
    if (
      shareNormalizedPath === '/api/v1/shares/upload' ||
      shareNormalizedPath.startsWith('/api/v1/shares/') ||
      shareNormalizedPath.startsWith('/s/') ||
      shareNormalizedPath.startsWith('/f/')
    ) {
      // 1. POST /api/v1/shares/upload (JSON dataBase64 OR raw binary body)
      if (shareNormalizedPath === '/api/v1/shares/upload') {
        if (method !== 'POST') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
          return;
        }

        let ownerAccountId = '';
        const bearer = extractBearerToken(req);
        if (bearer) {
          try {
            const user = await jwtVerifier.verifyAccessToken(bearer);
            ownerAccountId = user.sub;
          } catch {
            // Zero-config anonymous share upload still succeeds even if cached OneID token expired
          }
        }

        const contentType = String(req.headers['content-type'] || '')
          .split(';')[0]
          .trim()
          .toLowerCase();
        const isJsonUpload = contentType === 'application/json' || contentType === '';
        const maxWireBytes = isJsonUpload
          ? Math.ceil(shareStore.maxUploadBytes * 1.38) + 65_536
          : shareStore.maxUploadBytes;

        let rawUploadBuf;
        try {
          rawUploadBuf = await readRawBody(req, maxWireBytes);
        } catch (err) {
          sendJson(
            req,
            res,
            err.statusCode || 413,
            {
              ok: false,
              errorCode: err.errorCode || 'SHARE_FILE_TOO_LARGE',
              error: err.message || '上传文件体积超过 20 MB 上限',
            },
            { Connection: 'close' }
          );
          return;
        }

        let title = '';
        let mimeType = '';
        let mediaBuffer = null;
        let password = '';
        let expiresHours = DEFAULT_SHARE_EXPIRES_HOURS;
        let allowDownload = true;
        let folderSlug = '';
        let width = 0;
        let height = 0;

        if (isJsonUpload) {
          let payload;
          try {
            payload = parseJsonObjectBuffer(rawUploadBuf);
          } catch (err) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: err.errorCode || 'INVALID_JSON',
              error: '上传 JSON 请求格式无效',
            });
            return;
          }
          title = String(payload.title || '');
          mimeType = String(payload.mimeType || '');
          password = String(payload.password || '');
          if (payload.expiresHours !== undefined && payload.expiresHours !== null && payload.expiresHours !== '') {
            expiresHours = Number(payload.expiresHours);
          }
          allowDownload = payload.allowDownload !== false;
          folderSlug = String(payload.folderSlug || '');
          width = Number(payload.width || 0);
          height = Number(payload.height || 0);

          const rawB64 = String(payload.dataBase64 || '').trim();
          const b64Part = rawB64.includes(',') ? rawB64.slice(rawB64.indexOf(',') + 1).trim() : rawB64;
          if (!b64Part || !/^[A-Za-z0-9+/_=-]+$/.test(b64Part.replace(/\s+/g, ''))) {
            sendJson(req, res, 400, {
              ok: false,
              errorCode: 'INVALID_BASE64',
              error: '缺少有效的媒体二进制数据',
            });
            return;
          }
          mediaBuffer = Buffer.from(
            b64Part.replace(/\s+/g, '').replace(/-/g, '+').replace(/_/g, '/'),
            'base64'
          );
        } else {
          const decodeHeaderText = (val) => {
            const raw = String(val || '').trim();
            if (!raw) return '';
            try {
              return decodeURIComponent(raw);
            } catch {
              return raw;
            }
          };
          title =
            parsedUrl.searchParams.get('title') ||
            decodeHeaderText(req.headers['x-share-title']) ||
            '瞬贴云端分享';
          mimeType =
            parsedUrl.searchParams.get('mimeType') ||
            String(req.headers['x-share-mime'] || '').trim() ||
            contentType;
          password = decodeHeaderText(req.headers['x-share-password']);
          const expRaw =
            parsedUrl.searchParams.get('expiresHours') ??
            req.headers['x-share-expires-hours'];
          if (expRaw !== undefined && expRaw !== null && String(expRaw).trim() !== '') {
            expiresHours = Number(expRaw);
          }
          const dlRaw =
            parsedUrl.searchParams.get('allowDownload') ??
            req.headers['x-share-allow-download'];
          if (dlRaw !== undefined && dlRaw !== null && String(dlRaw).trim() !== '') {
            allowDownload = !['0', 'false', 'no'].includes(String(dlRaw).trim().toLowerCase());
          }
          folderSlug =
            parsedUrl.searchParams.get('folderSlug') ||
            String(req.headers['x-share-folder'] || '').trim();
          width = Number(parsedUrl.searchParams.get('width') || 0);
          height = Number(parsedUrl.searchParams.get('height') || 0);
          mediaBuffer = rawUploadBuf;
        }

        const uploadOutcome = await serializeMutation(() => {
          try {
            const created = shareStore.createShare({
              title,
              mimeType,
              mediaBuffer,
              password,
              expiresHours,
              allowDownload,
              folderSlug,
              width,
              height,
              ownerAccountId,
              nowMs: nowFn(),
            });
            const publicBase = resolvePublicShareBaseUrl(req);
            const rec = created.record;
            return {
              statusCode: 201,
              body: {
                ok: true,
                shortId: rec.shortId,
                shareUrl: `${publicBase}/s/${rec.shortId}`,
                rawUrl: `${publicBase}/s/${rec.shortId}/raw`,
                folderUrl: rec.folderSlug ? `${publicBase}/f/${rec.folderSlug}` : null,
                folderSlug: rec.folderSlug || null,
                manageToken: created.manageToken,
                expiresAt: rec.expiresAt,
                sizeBytes: rec.sizeBytes,
                mimeType: rec.mimeType,
              },
            };
          } catch (err) {
            return {
              statusCode: err.statusCode || 400,
              body: {
                ok: false,
                errorCode: err.errorCode || 'SHARE_UPLOAD_FAILED',
                error: err.message || '创建云端分享失败',
              },
            };
          }
        });
        sendJson(req, res, uploadOutcome.statusCode, uploadOutcome.body);
        return;
      }

      // 2. GET /api/v1/shares/folders/:folderSlug (Team folder JSON API)
      if (shareNormalizedPath.startsWith('/api/v1/shares/folders/')) {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        let slug = '';
        try {
          slug = decodeURIComponent(shareNormalizedPath.slice('/api/v1/shares/folders/'.length)).trim();
        } catch {
          slug = '';
        }
        const items = shareStore.listByFolder(slug, nowFn());
        if (!items) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'INVALID_FOLDER_SLUG',
            error: '团队文件夹标识格式无效',
          });
          return;
        }
        const publicBase = resolvePublicShareBaseUrl(req);
        const totalViews = items.reduce((sum, it) => sum + it.viewCount, 0);
        sendJson(req, res, 200, {
          ok: true,
          folderSlug: slug,
          folderUrl: `${publicBase}/f/${slug}`,
          itemCount: items.length,
          totalViews,
          items: items.map((it) => ({
            shortId: it.shortId,
            title: it.title,
            mimeType: it.mimeType,
            sizeBytes: it.sizeBytes,
            width: it.width,
            height: it.height,
            createdAt: it.createdAt,
            expiresAt: it.expiresAt,
            allowDownload: it.allowDownload,
            passwordProtected: Boolean(it.passwordHashHex),
            viewCount: it.viewCount,
            commentCount: it.comments.length,
            shareUrl: `${publicBase}/s/${it.shortId}`,
            rawUrl: it.passwordHashHex ? null : `${publicBase}/s/${it.shortId}/raw`,
          })),
        });
        return;
      }

      // 3. GET /f/:folderSlug (Team folder HTML gallery page)
      if (shareNormalizedPath.startsWith('/f/')) {
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        let slug = '';
        try {
          slug = decodeURIComponent(shareNormalizedPath.slice('/f/'.length)).trim();
        } catch {
          slug = '';
        }
        const items = shareStore.listByFolder(slug, nowFn());
        if (!items) {
          sendHtmlPage(
            req,
            res,
            400,
            renderShareErrorHtml('空间地址无效', '团队共享空间标识仅允许英文字母、数字、连字符与下划线。'),
            ''
          );
          return;
        }
        sendHtmlPage(req, res, 200, renderFolderGalleryHtml(slug, items, shareMountPrefix), '');
        return;
      }

      // 4. /s/:shortId, /s/:shortId/raw, /s/:shortId/unlock
      if (shareNormalizedPath.startsWith('/s/')) {
        const rest = shareNormalizedPath.slice('/s/'.length);
        const parts = rest.split('/');
        const shortId = parts[0] || '';
        const subAction = parts[1] || '';
        if (parts.length > 2 || !isValidShareShortId(shortId) || !['', 'raw', 'unlock'].includes(subAction)) {
          sendHtmlPage(
            req,
            res,
            400,
            renderShareErrorHtml('分享链接无效', '请检查短链接是否完整复制。'),
            ''
          );
          return;
        }

        const nowMs = nowFn();
        const lookup = shareStore.getActive(shortId, nowMs);
        if (lookup.status === 'expired') {
          sendHtmlPage(
            req,
            res,
            410,
            renderShareErrorHtml('此分享链接已过期', '内容已超过设定的访问有效期并已从云端安全清理。'),
            ''
          );
          return;
        }
        if (lookup.status !== 'ok' || !lookup.record) {
          sendHtmlPage(
            req,
            res,
            404,
            renderShareErrorHtml('未找到分享内容', '该分享链接不存在或已被创建者销毁。'),
            ''
          );
          return;
        }
        const record = lookup.record;

        // POST /s/:shortId/unlock
        if (subAction === 'unlock') {
          if (method !== 'POST') {
            sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
            return;
          }
          let unlockBuf;
          try {
            unlockBuf = await readRawBody(req, 16 * 1024);
          } catch (err) {
            sendJson(req, res, err.statusCode || 400, { ok: false, errorCode: 'INVALID_REQUEST', error: '请求过大' });
            return;
          }
          const ct = String(req.headers['content-type'] || '').toLowerCase();
          const wantsJson =
            ct.includes('application/json') ||
            String(req.headers.accept || '').toLowerCase().includes('application/json');
          let submittedPwd = '';
          if (ct.includes('application/json')) {
            try {
              submittedPwd = String(parseJsonObjectBuffer(unlockBuf).password || '');
            } catch {
              submittedPwd = '';
            }
          } else {
            submittedPwd = String(parseUrlEncodedForm(unlockBuf).password || '');
          }

          if (
            record.passwordHashHex &&
            !verifySharePassword(submittedPwd.trim(), record.passwordSaltHex, record.passwordHashHex)
          ) {
            if (wantsJson) {
              sendJson(req, res, 401, {
                ok: false,
                errorCode: 'INVALID_SHARE_PASSWORD',
                error: '访问密码不正确，请核对后重试',
              });
            } else {
              sendHtmlPage(
                req,
                res,
                401,
                renderShareUnlockHtml(record, shareMountPrefix, '访问密码不正确，请核对后重试'),
                ''
              );
            }
            return;
          }

          const tok = issueShareUnlockToken(record, nowMs);
          const isHttps =
            String(req.headers['x-forwarded-proto'] || '').toLowerCase().startsWith('https');
          const cookieVal = `ps_share_${record.shortId}=${encodeURIComponent(tok)}; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400${isHttps ? '; Secure' : ''}`;
          if (wantsJson) {
            sendJson(
              req,
              res,
              200,
              { ok: true, shortId: record.shortId, unlockToken: tok },
              { 'Set-Cookie': cookieVal }
            );
          } else {
            res.writeHead(303, {
              Location: `${shareMountPrefix}/s/${record.shortId}`,
              'Set-Cookie': cookieVal,
              'Cache-Control': 'no-store',
            });
            res.end();
          }
          return;
        }

        // GET /s/:shortId/raw
        if (subAction === 'raw') {
          if (method !== 'GET' && method !== 'HEAD') {
            sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
            return;
          }
          if (!isShareRequestUnlocked(req, parsedUrl, record, nowMs)) {
            sendJson(req, res, 403, {
              ok: false,
              errorCode: 'SHARE_PASSWORD_REQUIRED',
              error: '该分享内容受密码保护，请先输入访问密码解锁',
            });
            return;
          }
          if (record.maxViews > 0 && record.viewCount > record.maxViews) {
            sendJson(req, res, 410, {
              ok: false,
              errorCode: 'SHARE_MAX_VIEWS_REACHED',
              error: '此分享链接已达到最大访问次数上限',
            });
            return;
          }
          const wantDownload = parsedUrl.searchParams.get('download') === '1';
          if (wantDownload && !record.allowDownload) {
            sendJson(req, res, 403, {
              ok: false,
              errorCode: 'DOWNLOAD_DISABLED',
              error: '分享者已关闭原文件下载权限',
            });
            return;
          }

          let fileStat;
          try {
            fileStat = fs.statSync(lookup.binPath);
          } catch {
            sendJson(req, res, 404, { ok: false, errorCode: 'SHARE_NOT_FOUND', error: '媒体文件不存在' });
            return;
          }

          const ext = extForShareMime(record.mimeType);
          const asciiFile = `pinshot_${record.shortId}.${ext}`;
          const forceAttachment = wantDownload || isActiveSandboxedMime(record.mimeType);
          const disp = forceAttachment
            ? `attachment; filename="${asciiFile}"`
            : `inline; filename="${asciiFile}"`;
          const baseHeaders = {
            'Content-Type': record.mimeType,
            'Content-Disposition': disp,
            'Content-Security-Policy': 'sandbox',
            'X-Content-Type-Options': 'nosniff',
            'Cross-Origin-Resource-Policy': 'same-origin',
            'Accept-Ranges': 'bytes',
            'Cache-Control': 'private, max-age=60',
          };
          applyCorsHeaders(req, baseHeaders);

          const rangeHeader = String(req.headers.range || '').trim();
          if (rangeHeader.startsWith('bytes=') && fileStat.size > 0) {
            const m = /^bytes=(\d*)-(\d*)$/.exec(rangeHeader);
            if (m) {
              const start = m[1] ? Number(m[1]) : 0;
              const end = m[2] ? Math.min(fileStat.size - 1, Number(m[2])) : fileStat.size - 1;
              if (Number.isFinite(start) && Number.isFinite(end) && start >= 0 && start <= end && start < fileStat.size) {
                const chunkLen = end - start + 1;
                res.writeHead(206, {
                  ...baseHeaders,
                  'Content-Range': `bytes ${start}-${end}/${fileStat.size}`,
                  'Content-Length': chunkLen,
                });
                if (method === 'HEAD') {
                  res.end();
                } else {
                  fs.createReadStream(lookup.binPath, { start, end }).pipe(res);
                }
                return;
              }
            }
          }

          res.writeHead(200, {
            ...baseHeaders,
            'Content-Length': fileStat.size,
          });
          if (method === 'HEAD') {
            res.end();
          } else {
            fs.createReadStream(lookup.binPath).pipe(res);
          }
          return;
        }

        // GET /s/:shortId (Interactive web share viewer)
        if (method !== 'GET') {
          sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
          return;
        }
        if (!isShareRequestUnlocked(req, parsedUrl, record, nowMs)) {
          sendHtmlPage(
            req,
            res,
            401,
            renderShareUnlockHtml(record, shareMountPrefix, ''),
            ''
          );
          return;
        }

        const isPreview = parsedUrl.searchParams.get('preview') === '1';
        if (!isPreview) {
          if (record.maxViews > 0 && record.viewCount >= record.maxViews) {
            sendHtmlPage(
              req,
              res,
              410,
              renderShareErrorHtml('此分享链接已达到访问上限', '该分享内容已超过设定的最大访问次数限制。'),
              ''
            );
            return;
          }
          await serializeMutation(() => {
            shareStore.incrementView(record.shortId, nowMs);
          });
        }
        const nonce = crypto.randomBytes(16).toString('base64');
        const queryUnlock = String(parsedUrl.searchParams.get('unlock') || '').trim();
        const extraHeaders = {};
        if (record.passwordHashHex && !parseCookies(req.headers.cookie).has(`ps_share_${record.shortId}`)) {
          const freshTok = issueShareUnlockToken(record, nowMs);
          extraHeaders['Set-Cookie'] =
            `ps_share_${record.shortId}=${encodeURIComponent(freshTok)}; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400`;
        }
        sendHtmlPage(
          req,
          res,
          200,
          renderInteractiveShareHtml(record, shareMountPrefix, nonce, queryUnlock),
          nonce,
          extraHeaders
        );
        return;
      }

      // 5. /api/v1/shares/:shortId[/comments|/stats|/unlock] and DELETE /api/v1/shares/:shortId
      if (shareNormalizedPath.startsWith('/api/v1/shares/')) {
        const rest = shareNormalizedPath.slice('/api/v1/shares/'.length);
        const parts = rest.split('/');
        const shortId = parts[0] || '';
        const action = parts[1] || '';
        if (parts.length > 2 || !isValidShareShortId(shortId)) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'INVALID_SHARE_ID',
            error: '分享短链 ID 格式无效',
          });
          return;
        }

        // DELETE /api/v1/shares/:shortId
        if (action === '' && method === 'DELETE') {
          const nowMs = nowFn();
          const lookup = shareStore.getActive(shortId, nowMs);
          if (lookup.status === 'not_found' || lookup.status === 'expired') {
            sendJson(req, res, 404, {
              ok: false,
              errorCode: 'SHARE_NOT_FOUND',
              error: '该分享链接不存在或已过期清理',
            });
            return;
          }
          const record = lookup.record;
          let authorized = hasValidManageToken(req, parsedUrl, record);
          if (!authorized) {
            const adminVerdict = await verifyAdminRequest(req);
            if (adminVerdict.ok) {
              authorized = true;
            }
          }
          if (!authorized && record.ownerAccountId) {
            const bearer = extractBearerToken(req);
            if (bearer) {
              try {
                const user = await jwtVerifier.verifyAccessToken(bearer);
                if (user.sub === record.ownerAccountId) {
                  authorized = true;
                }
              } catch {
                // ignore invalid JWT
              }
            }
          }
          if (!authorized) {
            sendJson(req, res, 403, {
              ok: false,
              errorCode: 'SHARE_DELETE_FORBIDDEN',
              error: '缺少有效的分享管理凭证或所属账号权限，无法删除该分享',
            });
            return;
          }
          await serializeMutation(() => {
            shareStore.deleteShare(shortId);
          });
          sendJson(req, res, 200, { ok: true, deleted: true, shortId });
          return;
        }

        // POST /api/v1/shares/:shortId/unlock
        if (action === 'unlock' && method === 'POST') {
          const nowMs = nowFn();
          const lookup = shareStore.getActive(shortId, nowMs);
          if (lookup.status === 'expired') {
            sendJson(req, res, 410, { ok: false, errorCode: 'SHARE_EXPIRED', error: '分享链接已过期' });
            return;
          }
          if (lookup.status !== 'ok' || !lookup.record) {
            sendJson(req, res, 404, { ok: false, errorCode: 'SHARE_NOT_FOUND', error: '分享链接不存在' });
            return;
          }
          let rawBuf;
          try {
            rawBuf = await readRawBody(req, 16 * 1024);
          } catch (err) {
            sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: '请求无效' });
            return;
          }
          let bodyObj;
          try {
            bodyObj = parseJsonObjectBuffer(rawBuf);
          } catch {
            sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_JSON', error: 'JSON 格式无效' });
            return;
          }
          const pwd = String(bodyObj.password || '').trim();
          const record = lookup.record;
          if (
            record.passwordHashHex &&
            !verifySharePassword(pwd, record.passwordSaltHex, record.passwordHashHex)
          ) {
            sendJson(req, res, 401, {
              ok: false,
              errorCode: 'INVALID_SHARE_PASSWORD',
              error: '访问密码不正确',
            });
            return;
          }
          const tok = issueShareUnlockToken(record, nowMs);
          const cookieVal = `ps_share_${record.shortId}=${encodeURIComponent(tok)}; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400`;
          sendJson(req, res, 200, { ok: true, shortId, unlockToken: tok }, { 'Set-Cookie': cookieVal });
          return;
        }

        // GET /api/v1/shares/:shortId/stats
        if (action === 'stats' && method === 'GET') {
          const nowMs = nowFn();
          const lookup = shareStore.getActive(shortId, nowMs);
          if (lookup.status === 'expired') {
            sendJson(req, res, 410, { ok: false, errorCode: 'SHARE_EXPIRED', error: '分享链接已过期' });
            return;
          }
          if (lookup.status !== 'ok' || !lookup.record) {
            sendJson(req, res, 404, { ok: false, errorCode: 'SHARE_NOT_FOUND', error: '分享链接不存在' });
            return;
          }
          const record = lookup.record;
          let canReadStats = isShareRequestUnlocked(req, parsedUrl, record, nowMs);
          if (!canReadStats) {
            const adminVerdict = await verifyAdminRequest(req);
            if (adminVerdict.ok) canReadStats = true;
          }
          if (!canReadStats && record.ownerAccountId) {
            const bearer = extractBearerToken(req);
            if (bearer) {
              try {
                const user = await jwtVerifier.verifyAccessToken(bearer);
                if (user.sub === record.ownerAccountId) canReadStats = true;
              } catch {
                // ignore
              }
            }
          }
          if (!canReadStats) {
            sendJson(req, res, 403, {
              ok: false,
              errorCode: 'SHARE_PASSWORD_REQUIRED',
              error: '该分享受密码保护，请提供管理凭证或解锁后查看统计与批注',
            });
            return;
          }
          const publicBase = resolvePublicShareBaseUrl(req);
          sendJson(req, res, 200, {
            ok: true,
            shortId: record.shortId,
            title: record.title,
            mimeType: record.mimeType,
            sizeBytes: record.sizeBytes,
            width: record.width,
            height: record.height,
            createdAt: record.createdAt,
            expiresAt: record.expiresAt,
            allowDownload: record.allowDownload,
            passwordProtected: Boolean(record.passwordHashHex),
            folderSlug: record.folderSlug || null,
            folderUrl: record.folderSlug ? `${publicBase}/f/${record.folderSlug}` : null,
            shareUrl: `${publicBase}/s/${record.shortId}`,
            viewCount: record.viewCount,
            lastViewedAt: record.lastViewedAt,
            commentCount: record.comments.length,
            comments: record.comments,
          });
          return;
        }

        // POST /api/v1/shares/:shortId/comments
        if (action === 'comments' && method === 'POST') {
          const nowMs = nowFn();
          const lookup = shareStore.getActive(shortId, nowMs);
          if (lookup.status === 'expired') {
            sendJson(req, res, 410, { ok: false, errorCode: 'SHARE_EXPIRED', error: '分享链接已过期' });
            return;
          }
          if (lookup.status !== 'ok' || !lookup.record) {
            sendJson(req, res, 404, { ok: false, errorCode: 'SHARE_NOT_FOUND', error: '分享链接不存在' });
            return;
          }
          const record = lookup.record;
          if (!isShareRequestUnlocked(req, parsedUrl, record, nowMs)) {
            sendJson(req, res, 403, {
              ok: false,
              errorCode: 'SHARE_PASSWORD_REQUIRED',
              error: '请先输入访问密码解锁后再发表批注',
            });
            return;
          }
          let rawBuf;
          try {
            rawBuf = await readRawBody(req, 32 * 1024);
          } catch (err) {
            sendJson(req, res, 413, { ok: false, errorCode: 'PAYLOAD_TOO_LARGE', error: '批注内容过长' });
            return;
          }
          let cmtBody;
          try {
            cmtBody = parseJsonObjectBuffer(rawBuf);
          } catch {
            sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_JSON', error: '批注 JSON 格式无效' });
            return;
          }

          const addOutcome = await serializeMutation(() => {
            try {
              const resAdd = shareStore.addComment(shortId, {
                author: cmtBody.author,
                text: cmtBody.text,
                xPct: cmtBody.xPct,
                yPct: cmtBody.yPct,
                nowMs: nowFn(),
              });
              if (resAdd.status !== 'ok' || !resAdd.comment) {
                return {
                  statusCode: 404,
                  body: { ok: false, errorCode: 'SHARE_NOT_FOUND', error: '分享内容不存在或已过期' },
                };
              }
              return {
                statusCode: 201,
                body: {
                  ok: true,
                  shortId,
                  comment: resAdd.comment,
                  commentCount: resAdd.record.comments.length,
                },
              };
            } catch (err) {
              return {
                statusCode: err.statusCode || 400,
                body: {
                  ok: false,
                  errorCode: err.errorCode || 'COMMENT_FAILED',
                  error: err.message || '发布批注失败',
                },
              };
            }
          });
          sendJson(req, res, addOutcome.statusCode, addOutcome.body);
          return;
        }

        sendJson(req, res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '分享接口不存在' });
        return;
      }
    }

    // ------------------------------------------------------------------------
    // GET /healthz
    // ------------------------------------------------------------------------
    if (pathname === '/healthz') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      sendJson(req, res, 200, {
        ok: true,
        service: 'pinshot-desktop-license-server',
        version: SERVER_VERSION,
        publicKeyHex: keypair.publicKeyHex,
        publicKeyBase64: keypair.publicKeyBase64,
        recordCount: store.size(),
        orderCount: store.orderCount(),
        uptimeSec: Math.max(0, Math.floor((nowFn() - startedAt) / 1000)),
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/plans
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/plans') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      sendJson(req, res, 200, {
        ok: true,
        currency: 'CNY',
        leaseDays: LEASE_DURATION_DAYS,
        unbindLimit30d: UNBIND_LIMIT_30D,
        unbindLimit365d: UNBIND_LIMIT_365D,
        autoUpgradeYears: AUTO_UPGRADE_LIFETIME_YEARS,
        yearlyPriceYuan: YEARLY_PRICE_YUAN,
        lifetimePriceYuan: LIFETIME_PRICE_YUAN,
        plans: COMMERCIAL_PLANS,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/account/entitlements (OneID Bearer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/account/entitlements') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const nowMs = nowFn();
      const rawDeviceId = String(
        parsedUrl.searchParams.get('deviceId') || req.headers['x-pinshot-device-id'] || ''
      ).trim();
      const currentDeviceHash = rawDeviceId ? sha256Hex(rawDeviceId) : '';
      const licenses = store
        .listByAccountId(user.sub)
        .map((rec) => summarizeLicenseForAccount(rec, currentDeviceHash, nowMs));
      const orders = store
        .listOrdersByAccountId(user.sub, 20)
        .map((ord) => sanitizeOrderForResponse(ord));
      sendJson(req, res, 200, {
        ok: true,
        profile: {
          loggedIn: true,
          sub: user.sub,
          name: user.name,
          email: user.email,
          role: user.role,
          expiresAt: user.exp * 1000,
        },
        licenses,
        orders,
        unbindLimit30d: UNBIND_LIMIT_30D,
        unbindLimit365d: UNBIND_LIMIT_365D,
        syncedAt: nowMs,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/admin/overview (Super-Admin Token / OneID Admin / Portal Super-Admin JWT)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/overview') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      if (!(await requireAdminAuth(req, res))) return;

      const nowMs = nowFn();
      const paidAccountIds = new Set();
      let paidStandaloneCount = 0;
      const activeAccountIds = new Set();
      let activeStandaloneCount = 0;

      let totalLicenses = 0;
      let activeLicenses = 0;
      let unactivatedLicenses = 0;
      let mergedLicenses = 0;
      let expiredLicenses = 0;
      let revokedLicenses = 0;
      let lifetimeLicenses = 0;
      let autoUpgradedLifetimeLicenses = 0;
      let yearlyLicenses = 0;
      let desktopLicenses = 0;
      let allPlatformLicenses = 0;
      let totalBoundDevices = 0;
      let totalDeviceSeats = 0;
      let activeDevices7d = 0;
      let activeDevices30d = 0;
      let totalUnbinds30d = 0;
      let licensesAtUnbindCap = 0;
      const platformBreakdown = {
        windows: 0,
        macos: 0,
        harmonyos: 0,
        linux: 0,
        unknown: 0,
      };

      const cutoff7d = nowMs - 7 * MS_PER_DAY;
      const cutoff30d = nowMs - 30 * MS_PER_DAY;

      for (const rec of store.records.values()) {
        totalLicenses++;
        const effStatus = computeEffectiveStatus(rec, nowMs);
        const quota = evaluateUnbindQuota(rec.unbindHistory, nowMs);
        const recent30dUnbinds = quota.prunedHistory.filter((t) => nowMs - t < 30 * MS_PER_DAY).length;
        totalUnbinds30d += recent30dUnbinds;

        if (effStatus === 'revoked') {
          revokedLicenses++;
          continue;
        }
        if (effStatus === 'merged') {
          mergedLicenses++;
          continue;
        }

        const acct = String(rec.accountId || '').trim();
        if (effStatus === 'unactivated') {
          unactivatedLicenses++;
          if (acct) {
            paidAccountIds.add(acct);
          }
          continue;
        }

        if (acct) {
          paidAccountIds.add(acct);
        } else {
          paidStandaloneCount++;
        }

        if (effStatus === 'expired') {
          expiredLicenses++;
          continue;
        }

        // Active license aggregates
        activeLicenses++;
        if (acct) {
          activeAccountIds.add(acct);
        } else {
          activeStandaloneCount++;
        }
        if (rec.tier === 'pro_lifetime') {
          lifetimeLicenses++;
          if (rec.autoUpgradedToLifetime === true) {
            autoUpgradedLifetimeLicenses++;
          }
        } else if (rec.tier === 'pro_yearly') {
          yearlyLicenses++;
        }
        if ((rec.planScope || 'desktop') === 'all_platforms') {
          allPlatformLicenses++;
        } else {
          desktopLicenses++;
        }
        if (quota.remaining30d === 0) {
          licensesAtUnbindCap++;
        }

        totalDeviceSeats += Number(rec.maxDevices || 0);
        const devices = Array.isArray(rec.activeDevices) ? rec.activeDevices : [];
        totalBoundDevices += devices.length;
        for (const dev of devices) {
          const seen = Number(dev.lastSeenAt || dev.activatedAt || 0);
          if (seen >= cutoff7d) activeDevices7d++;
          if (seen >= cutoff30d) activeDevices30d++;
          const plat = inferDevicePlatform(dev);
          platformBreakdown[plat] = (platformBreakdown[plat] || 0) + 1;
        }
      }

      const seatUtilizationPct =
        totalDeviceSeats > 0 ? Math.round((totalBoundDevices / totalDeviceSeats) * 1000) / 10 : 0;

      const todayChinaDay = new Date(nowMs + CHINA_TZ_OFFSET_MS).toISOString().slice(0, 10);
      let totalOrders = 0;
      let pendingOrders = 0;
      let paidOrders = 0;
      let refundedOrders = 0;
      let paidRevenueFen = 0;
      let todayPaidOrders = 0;
      let todayRevenueFen = 0;

      for (const ord of store.orders.values()) {
        totalOrders++;
        if (ord.status === 'pending') {
          pendingOrders++;
        } else if (ord.status === 'paid') {
          paidOrders++;
          const fen = Number(ord.amountFen || 0);
          paidRevenueFen += fen;
          const paidTs = Number(ord.paidAt || ord.updatedAt || ord.createdAt || 0);
          if (paidTs > 0) {
            const ordChinaDay = new Date(paidTs + CHINA_TZ_OFFSET_MS).toISOString().slice(0, 10);
            if (ordChinaDay === todayChinaDay) {
              todayPaidOrders++;
              todayRevenueFen += fen;
            }
          }
        } else if (ord.status === 'refunded') {
          refundedOrders++;
        }
      }

      sendJson(req, res, 200, {
        ok: true,
        serverVersion: SERVER_VERSION,
        generatedAt: nowMs,
        summary: {
          paidCustomerCount: paidAccountIds.size + paidStandaloneCount,
          activePaidCustomerCount: activeAccountIds.size + activeStandaloneCount,
          totalLicenses,
          activeLicenses,
          unactivatedLicenses,
          mergedLicenses,
          expiredLicenses,
          revokedLicenses,
          lifetimeLicenses,
          autoUpgradedLifetimeLicenses,
          yearlyLicenses,
          desktopLicenses,
          allPlatformLicenses,
          totalBoundDevices,
          totalDeviceSeats,
          seatUtilizationPct,
          activeDevices7d,
          activeDevices30d,
          platformBreakdown,
          totalOrders,
          pendingOrders,
          paidOrders,
          refundedOrders,
          paidRevenueFen,
          paidRevenueYuan: Number((paidRevenueFen / 100).toFixed(2)),
          todayPaidOrders,
          todayRevenueYuan: Number((todayRevenueFen / 100).toFixed(2)),
          totalUnbinds30d,
          licensesAtUnbindCap,
        },
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/admin/licenses?status=&tier=&scope=&q= (Super-Admin)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      if (!(await requireAdminAuth(req, res))) return;

      const nowMs = nowFn();
      const statusFilter = String(parsedUrl.searchParams.get('status') || 'all').trim().toLowerCase();
      const tierFilter = String(parsedUrl.searchParams.get('tier') || 'all').trim().toLowerCase();
      const scopeFilter = String(parsedUrl.searchParams.get('scope') || 'all').trim().toLowerCase();
      const q = String(parsedUrl.searchParams.get('q') || '').trim().toLowerCase();

      const all = Array.from(store.records.values()).map((rec) =>
        summarizeLicenseForAdmin(rec, nowMs, { licenseCode: resolveAdminLicenseCode(rec) })
      );
      const filteredList = all
        .filter((lic) => {
          if (statusFilter && statusFilter !== 'all' && lic.status !== statusFilter) return false;
          if (tierFilter && tierFilter !== 'all' && lic.tier !== tierFilter) return false;
          if (scopeFilter && scopeFilter !== 'all' && lic.planScope !== scopeFilter) return false;
          if (q) {
            const fields = [
              lic.licenseId,
              lic.licenseCode,
              lic.codeMasked,
              lic.accountId,
              lic.licenseeHint,
              lic.customerName,
              lic.customerCompany,
              lic.customerContact,
              lic.customerNote,
              lic.orderId,
              lic.orderRefMasked,
              lic.mergedIntoLicenseId,
            ];
            for (const dev of lic.devices) {
              fields.push(dev.deviceLabel, dev.deviceIdMasked, dev.platform);
            }
            const matched = fields.some((val) => String(val || '').toLowerCase().includes(q));
            if (!matched) return false;
          }
          return true;
        })
        .sort((a, b) => (b.updatedAt - a.updatedAt) || (b.issuedAt - a.issuedAt));

      sendJson(req, res, 200, {
        ok: true,
        total: all.length,
        filtered: filteredList.length,
        licenses: filteredList,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/admin/orders?status=&q= (Super-Admin)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/orders') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      if (!(await requireAdminAuth(req, res))) return;

      const statusFilter = String(parsedUrl.searchParams.get('status') || 'all').trim().toLowerCase();
      const q = String(parsedUrl.searchParams.get('q') || '').trim().toLowerCase();
      const includeCode =
        parsedUrl.searchParams.get('includeCode') === '1' ||
        parsedUrl.searchParams.get('includeCode') === 'true';

      const allOrders = Array.from(store.orders.values()).map((ord) =>
        sanitizeOrderForResponse(ord, {
          includeLicenseCode: includeCode,
          extra: {
            isGuest: !ord.accountId,
            issuedLicenseId: ord.licenseId || '',
            externalTxnId: ord.externalTxnIdMasked || '',
          },
        })
      );

      const filteredList = allOrders
        .filter((ord) => {
          if (statusFilter && statusFilter !== 'all' && ord.status !== statusFilter) return false;
          if (q) {
            const fields = [
              ord.orderId,
              ord.planId,
              ord.planName,
              ord.accountId,
              ord.accountNameMasked,
              ord.contactEmailMasked,
              ord.issuedLicenseId,
              ord.licenseCode,
              ord.codeMasked,
              ord.externalTxnId,
              ord.adminNote,
            ];
            const matched = fields.some((val) => String(val || '').toLowerCase().includes(q));
            if (!matched) return false;
          }
          return true;
        })
        .sort((a, b) => b.createdAt - a.createdAt);

      sendJson(req, res, 200, {
        ok: true,
        total: allOrders.length,
        filtered: filteredList.length,
        orders: filteredList,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // GET /api/v1/orders/:orderId (Admin Auth, OneID owner, or Guest X-Order-Token / ?token=)
    // ------------------------------------------------------------------------
    if (pathname.startsWith('/api/v1/orders/') && pathname !== '/api/v1/orders/create' && pathname !== '/api/v1/orders/confirm') {
      if (method !== 'GET') {
        sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      let orderId = '';
      try {
        orderId = decodeURIComponent(pathname.slice('/api/v1/orders/'.length)).trim();
      } catch {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_ORDER_ID',
          error: '订单号格式无效',
        });
        return;
      }
      if (!orderId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_ORDER_ID',
          error: '缺少有效的订单号',
        });
        return;
      }
      const adminVerdict = await verifyAdminRequest(req);
      const adminOk = adminVerdict.ok;
      let user = null;
      const bearer = !adminOk ? extractBearerToken(req) : '';
      const rawGuestToken = String(
        req.headers['x-order-token'] || parsedUrl.searchParams.get('token') || ''
      ).trim();

      if (!adminOk && bearer) {
        try {
          user = await jwtVerifier.verifyAccessToken(bearer);
        } catch (err) {
          sendJson(req, res, 401, {
            ok: false,
            errorCode: 'INVALID_ACCESS_TOKEN',
            error: err.message || 'FWPT 账号登录状态无效或已过期，请重新登录',
          });
          return;
        }
      }

      if (!adminOk && !user && !rawGuestToken) {
        sendJson(req, res, 401, {
          ok: false,
          errorCode: 'AUTH_REQUIRED',
          error: '请先登录 FWPT 账号或提供有效的订单查询凭证',
        });
        return;
      }

      const order = store.getOrderById(orderId);
      if (!order) {
        sendJson(req, res, 404, { ok: false, errorCode: 'ORDER_NOT_FOUND', error: '订单不存在' });
        return;
      }

      const guestTokenMatched = Boolean(
        rawGuestToken &&
          order.guestTokenHash &&
          timingSafeTokenMatch(sha256Hex(rawGuestToken), order.guestTokenHash)
      );

      if (!adminOk) {
        if (user) {
          const ownerMatched = Boolean(order.accountId && order.accountId === user.sub);
          if (!ownerMatched && !guestTokenMatched) {
            sendJson(req, res, 403, { ok: false, errorCode: 'FORBIDDEN', error: '无权查看他人订单' });
            return;
          }
        } else if (!guestTokenMatched) {
          sendJson(req, res, 401, {
            ok: false,
            errorCode: 'INVALID_ORDER_TOKEN',
            error: '订单查询凭证无效或已失效',
          });
          return;
        }
      }

      const safeOrder = sanitizeOrderForResponse(order, { includeLicenseCode: true });
      sendJson(req, res, 200, {
        ok: true,
        order: safeOrder,
        ...(safeOrder.licenseCode ? { licenseCode: safeOrder.licenseCode } : {}),
      });
      return;
    }

    const postRoutes = new Set([
      '/api/v1/admin/devices/unbind',
      '/api/v1/admin/licenses/bind-code',
      '/api/v1/admin/licenses/rotate-code',
      '/api/v1/admin/licenses/rotate-legacy-all',
      '/api/v1/admin/licenses/update-customer',
      '/api/v1/admin/licenses/update',
      '/api/v1/admin/orders/update',
      '/api/v1/admin/orders/delete',
      '/api/v1/orders/create',
      '/api/v1/orders/confirm',
      '/api/v1/webhooks/payment',
      '/api/v1/iap/huawei/sync',
      '/api/v1/account/claim-code',
      '/api/v1/account/activate-device',
      '/api/v1/account/unbind-device',
      '/api/v1/license/heartbeat',
      '/api/v1/license/issue',
      '/api/v1/license/activate',
      '/api/v1/license/deactivate',
      '/api/v1/license/revoke',
      '/api/v1/license/verify',
    ]);
    if (!postRoutes.has(pathname)) {
      sendJson(req, res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '接口不存在' });
      return;
    }
    if (method !== 'POST') {
      sendJson(req, res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
      return;
    }

    let rawBodyBuf;
    let body;
    try {
      rawBodyBuf = await readRawBody(req);
      body = parseJsonObjectBuffer(rawBodyBuf);
    } catch (err) {
      sendJson(req, res, err.statusCode || 400, {
        ok: false,
        errorCode: err.errorCode || 'INVALID_JSON',
        error: err.message || '请求体解析失败',
      });
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/devices/unbind (Super-Admin — force unbind device)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/devices/unbind') {
      if (!(await requireAdminAuth(req, res))) return;
      const licenseId = String(body.licenseId || '').trim();
      const deviceIdHash = String(body.deviceIdHash || '').trim();
      const consumeQuota = body.consumeQuota === true;
      if (!licenseId || !deviceIdHash) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseId 与 deviceIdHash 均为必填项',
        });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        let record = store.getById(licenseId);
        // Follow merge pointer if caller deactivated using a merged licenseCode without licenseToken
        let mergeHops = 0;
        while (record && record.status === 'merged' && record.mergedIntoLicenseId && mergeHops < 5) {
          record = store.getById(record.mergedIntoLicenseId);
          mergeHops++;
        }

        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }
        const target = record.activeDevices.find((d) => d.deviceIdHash === deviceIdHash);
        if (!target) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'DEVICE_NOT_FOUND', error: '该设备未绑定在此授权下' },
          };
        }
        record.activeDevices = record.activeDevices.filter((d) => d.deviceIdHash !== deviceIdHash);
        if (consumeQuota) {
          const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
          record.unbindHistory = [...quota.prunedHistory, nowMs];
        }
        record.updatedAt = nowMs;
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            licenseId: record.licenseId,
            removedDeviceMasked: target.deviceIdMasked,
            activeDevicesCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: resolveAdminLicenseCode(record) }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/licenses/bind-code (Super-Admin — verify & backfill legacy hash-only code)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses/bind-code') {
      if (!(await requireAdminAuth(req, res))) return;
      const licenseId = String(body.licenseId || '').trim();
      const rawCode = String(body.licenseCode ?? body.code ?? '').trim();
      if (!licenseId || !rawCode) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseId 与 licenseCode 均为必填项',
        });
        return;
      }
      const normCode = normalizeLicenseCode(rawCode);
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getById(licenseId);
        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }
        if (sha256Hex(normCode) !== record.codeHash) {
          return {
            statusCode: 400,
            body: {
              ok: false,
              errorCode: 'CODE_HASH_MISMATCH',
              error: `输入的激活码与该授权历史哈希（尾号 ${record.codeMasked}）不匹配，请核对后重试`,
            },
          };
        }
        record.licenseCodeEnc = encryptOrderLicenseCode(normCode);
        record.updatedAt = nowMs;
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            licenseId: record.licenseId,
            licenseCode: normCode,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: normCode }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/licenses/rotate-code (Super-Admin — issue replacement code keeping bound devices/validity)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses/rotate-code') {
      if (!(await requireAdminAuth(req, res))) return;
      const licenseId = String(body.licenseId || '').trim();
      const customCode = String(body.customCode ?? body.licenseCode ?? '').trim();
      if (!licenseId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseId 为必填项',
        });
        return;
      }
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getById(licenseId);
        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }
        if (record.status === 'revoked') {
          return {
            statusCode: 409,
            body: { ok: false, errorCode: 'LICENSE_REVOKED', error: '已吊销授权不支持换发激活码' },
          };
        }
        let nextCode = '';
        if (customCode) {
          nextCode = normalizeLicenseCode(customCode);
          if (nextCode.length < 8) {
            return {
              statusCode: 400,
              body: { ok: false, errorCode: 'INVALID_LICENSE_CODE', error: '自定义激活码长度不能少于 8 位' },
            };
          }
          const dup = store.getByLicenseCode(nextCode);
          if (dup && dup.licenseId !== record.licenseId) {
            return {
              statusCode: 409,
              body: { ok: false, errorCode: 'DUPLICATE_LICENSE_CODE', error: '该自定义激活码已被其他授权占用' },
            };
          }
        } else {
          nextCode = generateLicenseCode();
          while (store.codeHashIndex.has(sha256Hex(nextCode))) {
            nextCode = generateLicenseCode();
          }
        }
        const oldHash = record.codeHash;
        if (oldHash && store.codeHashIndex.get(oldHash) === record.licenseId) {
          store.codeHashIndex.delete(oldHash);
        }
        const nextHash = sha256Hex(nextCode);
        record.codeHash = nextHash;
        record.codeMasked = maskSensitiveId(nextCode);
        record.licenseCodeEnc = encryptOrderLicenseCode(nextCode);
        record.updatedAt = nowMs;
        store.codeHashIndex.set(nextHash, record.licenseId);
        if (record.orderId) {
          const ord = store.getOrderById(record.orderId);
          if (ord && ord.licenseId === record.licenseId) {
            ord.codeMasked = record.codeMasked;
            ord.issuedLicenseCodeEnc = record.licenseCodeEnc;
            ord.updatedAt = nowMs;
            store.setOrder(ord);
          }
        }
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            licenseId: record.licenseId,
            licenseCode: nextCode,
            codeMasked: record.codeMasked,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: nextCode }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/licenses/rotate-legacy-all (Super-Admin — batch rotate all legacy hash-only records)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses/rotate-legacy-all') {
      if (!(await requireAdminAuth(req, res))) return;
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const rotated = [];
        for (const record of store.records.values()) {
          if (record.status === 'revoked' || record.status === 'merged') continue;
          if (resolveAdminLicenseCode(record)) continue;
          let nextCode = generateLicenseCode();
          while (store.codeHashIndex.has(sha256Hex(nextCode))) {
            nextCode = generateLicenseCode();
          }
          const oldMasked = record.codeMasked;
          const oldHash = record.codeHash;
          if (oldHash && store.codeHashIndex.get(oldHash) === record.licenseId) {
            store.codeHashIndex.delete(oldHash);
          }
          const nextHash = sha256Hex(nextCode);
          record.codeHash = nextHash;
          record.codeMasked = maskSensitiveId(nextCode);
          record.licenseCodeEnc = encryptOrderLicenseCode(nextCode);
          record.updatedAt = nowMs;
          store.codeHashIndex.set(nextHash, record.licenseId);
          if (record.orderId) {
            const ord = store.getOrderById(record.orderId);
            if (ord && ord.licenseId === record.licenseId) {
              ord.codeMasked = record.codeMasked;
              ord.issuedLicenseCodeEnc = record.licenseCodeEnc;
              ord.updatedAt = nowMs;
              store.setOrder(ord);
            }
          }
          store.upsert(record);
          rotated.push({
            licenseId: record.licenseId,
            oldCodeMasked: oldMasked,
            licenseCode: nextCode,
            codeMasked: record.codeMasked,
            activeDevicesCount: record.activeDevices.length,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: nextCode }),
          });
        }
        return {
          statusCode: 200,
          body: {
            ok: true,
            rotatedCount: rotated.length,
            rotated,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/licenses/update-customer (Super-Admin — set customer attribution & account binding)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses/update-customer') {
      if (!(await requireAdminAuth(req, res))) return;
      const licenseId = String(body.licenseId || '').trim();
      if (!licenseId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseId 为必填项',
        });
        return;
      }
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getById(licenseId);
        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }
        if (body.customerName !== undefined) {
          record.customerName = String(body.customerName || '').trim().slice(0, 80);
        }
        if (body.customerCompany !== undefined) {
          record.customerCompany = String(body.customerCompany || '').trim().slice(0, 100);
        }
        if (body.customerContact !== undefined) {
          record.customerContact = String(body.customerContact || '').trim().slice(0, 100);
        }
        if (body.customerNote !== undefined) {
          record.customerNote = String(body.customerNote || '').trim().slice(0, 240);
        }
        if (body.salesChannel !== undefined) {
          record.salesChannel = String(body.salesChannel || '').trim().slice(0, 32);
        }
        if (body.externalOrderNo !== undefined) {
          record.externalOrderNo = String(body.externalOrderNo || '').trim().slice(0, 80);
        }
        if (body.paidAmountCents !== undefined) {
          record.paidAmountCents = Math.max(0, Math.trunc(Number(body.paidAmountCents || 0)));
        }
        if (body.licenseeHint !== undefined) {
          record.licenseeHint = String(body.licenseeHint || '').trim().slice(0, 64);
        } else if (record.customerName && !record.licenseeHint) {
          record.licenseeHint = record.customerName.slice(0, 64);
        }
        if (body.accountId !== undefined) {
          record.accountId = String(body.accountId || '').trim().slice(0, 80);
        }
        record.updatedAt = nowMs;
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            licenseId: record.licenseId,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: resolveAdminLicenseCode(record) }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/licenses/update (Super-Admin — edit maxDevices / expiresAt / tier / status / salesChannel / customer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/licenses/update') {
      if (!(await requireAdminAuth(req, res))) return;
      const licenseId = String(body.licenseId || '').trim();
      if (!licenseId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'licenseId 为必填项' });
        return;
      }
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getById(licenseId);
        if (!record) {
          return { statusCode: 404, body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' } };
        }
        if (body.maxDevices !== undefined && body.maxDevices !== null && String(body.maxDevices) !== '') {
          const md = Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(body.maxDevices))));
          record.maxDevices = md;
        }
        if (body.tier && ['pro_lifetime', 'pro_yearly'].includes(String(body.tier))) {
          record.tier = String(body.tier);
          record.productId = productIdForTier(record.tier, record.planScope || 'desktop');
          if (record.tier === 'pro_lifetime') {
            record.expiresAt = 0;
            record.startOnFirstActivation = false;
          }
        }
        if (body.extendDays && Number(body.extendDays) > 0) {
          const base = Number(record.expiresAt || 0) > nowMs ? Number(record.expiresAt) : nowMs;
          record.expiresAt = base + Number(body.extendDays) * MS_PER_DAY;
          record.startOnFirstActivation = false;
        } else if (body.expiresAt !== undefined) {
          if (body.expiresAt === null || body.expiresAt === '' || Number(body.expiresAt) === 0) {
            record.expiresAt = 0;
            record.startOnFirstActivation = false;
          } else {
            const parsed = typeof body.expiresAt === 'number' ? body.expiresAt : Date.parse(String(body.expiresAt));
            if (!Number.isNaN(parsed) && parsed > 0) {
              record.expiresAt = parsed;
              record.startOnFirstActivation = false;
            }
          }
        }
        if (body.status === 'revoked') {
          record.status = 'revoked';
          record.revokedAt = nowMs;
          record.revokedReason = String(body.revokedReason || 'admin_revoked').trim().slice(0, 120);
        } else if (body.status === 'active') {
          record.status = 'active';
          record.revokedAt = 0;
          record.revokedReason = '';
        }
        if (body.salesChannel !== undefined) record.salesChannel = String(body.salesChannel || '').trim().slice(0, 32);
        if (body.externalOrderNo !== undefined) record.externalOrderNo = String(body.externalOrderNo || '').trim().slice(0, 80);
        if (body.paidAmountCents !== undefined) record.paidAmountCents = Math.max(0, Math.trunc(Number(body.paidAmountCents || 0)));
        if (body.customerName !== undefined) record.customerName = String(body.customerName || '').trim().slice(0, 80);
        if (body.customerCompany !== undefined) record.customerCompany = String(body.customerCompany || '').trim().slice(0, 100);
        if (body.customerContact !== undefined) record.customerContact = String(body.customerContact || '').trim().slice(0, 100);
        if (body.customerNote !== undefined) record.customerNote = String(body.customerNote || '').trim().slice(0, 240);
        if (body.licenseeHint !== undefined) record.licenseeHint = String(body.licenseeHint || '').trim().slice(0, 64);
        record.updatedAt = nowMs;
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            licenseId: record.licenseId,
            license: summarizeLicenseForAdmin(record, nowMs, { licenseCode: resolveAdminLicenseCode(record) }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/orders/update (Super-Admin — edit order metadata/plan/amount/status/note)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/orders/update') {
      if (!(await requireAdminAuth(req, res))) return;
      const orderId = String(body.orderId || '').trim();
      if (!orderId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'orderId 为必填项' });
        return;
      }
      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const order = store.getOrderById(orderId);
        if (!order) {
          return { statusCode: 404, body: { ok: false, errorCode: 'ORDER_NOT_FOUND', error: '未找到对应的订单记录' } };
        }
        if (body.planId !== undefined) {
          const nextPlanId = String(body.planId || '').trim().slice(0, 64);
          if (nextPlanId) {
            order.planId = nextPlanId;
            const matchedPlan = COMMERCIAL_PLANS.find((p) => p.planId === nextPlanId);
            if (matchedPlan) {
              if (body.planName === undefined) order.planName = matchedPlan.name;
              order.productId = matchedPlan.productId || order.productId;
              order.tier = matchedPlan.tier || order.tier;
              order.planScope = matchedPlan.planScope || order.planScope;
              order.maxDevices = matchedPlan.maxDevices || order.maxDevices;
              order.durationDays = Number(matchedPlan.durationDays || 0);
              order.durationYears = Number(matchedPlan.durationYears || 0);
            }
          }
        }
        if (body.planName !== undefined) {
          const nextPlanName = String(body.planName || '').trim().slice(0, 80);
          if (nextPlanName) order.planName = nextPlanName;
        }
        if (body.amountFen !== undefined && body.amountFen !== null && String(body.amountFen).trim() !== '') {
          const fen = Number(body.amountFen);
          if (!Number.isFinite(fen) || fen < 0 || fen > 100_000_000) {
            return { statusCode: 400, body: { ok: false, errorCode: 'INVALID_AMOUNT', error: '订单金额(分)格式无效' } };
          }
          order.amountFen = Math.round(fen);
          order.amountYuan = Number((order.amountFen / 100).toFixed(2));
        } else if (body.amountYuan !== undefined && body.amountYuan !== null && String(body.amountYuan).trim() !== '') {
          const yuan = Number(body.amountYuan);
          if (!Number.isFinite(yuan) || yuan < 0 || yuan > 1_000_000) {
            return { statusCode: 400, body: { ok: false, errorCode: 'INVALID_AMOUNT', error: '订单金额(元)格式无效' } };
          }
          order.amountFen = Math.round(yuan * 100);
          order.amountYuan = Number((order.amountFen / 100).toFixed(2));
        }
        if (body.payChannel !== undefined && String(body.payChannel).trim() !== '') {
          const ch = String(body.payChannel).trim().toLowerCase();
          if (!['wechat', 'alipay', 'manual'].includes(ch)) {
            return { statusCode: 400, body: { ok: false, errorCode: 'INVALID_PAY_CHANNEL', error: '支付渠道仅支持 wechat / alipay / manual' } };
          }
          order.payChannel = ch;
        }
        if (body.accountId !== undefined) {
          order.accountId = String(body.accountId || '').trim().slice(0, 80);
          order.isGuest = !order.accountId;
        }
        if (body.accountNameMasked !== undefined) {
          order.accountNameMasked = String(body.accountNameMasked || '').trim().slice(0, 80);
        } else if (body.accountName !== undefined) {
          order.accountNameMasked = String(body.accountName || '').trim().slice(0, 80);
        }
        if (body.contactEmailMasked !== undefined) {
          order.contactEmailMasked = String(body.contactEmailMasked || '').trim().slice(0, 120);
        } else if (body.contactEmail !== undefined) {
          order.contactEmailMasked = String(body.contactEmail || '').trim().slice(0, 120);
        }
        if (body.externalTxnId !== undefined) {
          order.externalTxnIdMasked = String(body.externalTxnId || '').trim().slice(0, 80);
        } else if (body.externalTxnIdMasked !== undefined) {
          order.externalTxnIdMasked = String(body.externalTxnIdMasked || '').trim().slice(0, 80);
        }
        if (body.adminNote !== undefined) {
          order.adminNote = String(body.adminNote || '').trim().slice(0, 240);
        } else if (body.note !== undefined) {
          order.adminNote = String(body.note || '').trim().slice(0, 240);
        }
        if (body.status !== undefined && String(body.status).trim() !== '') {
          const nextStatus = String(body.status).trim().toLowerCase();
          if (!['pending', 'paid', 'refunded', 'cancelled'].includes(nextStatus)) {
            return { statusCode: 400, body: { ok: false, errorCode: 'INVALID_ORDER_STATUS', error: '订单状态无效' } };
          }
          if (order.status === 'pending' && nextStatus === 'paid') {
            return {
              statusCode: 400,
              body: {
                ok: false,
                errorCode: 'USE_CONFIRM_ORDER',
                error: '将待确认订单标记为已支付请使用「确认收款并发码」，以自动签发激活码',
              },
            };
          }
          order.status = nextStatus;
        }
        order.updatedAt = nowMs;
        store.upsertOrder(order);
        return {
          statusCode: 200,
          body: {
            ok: true,
            orderId: order.orderId,
            order: sanitizeOrderForResponse(order, {
              includeLicenseCode: true,
              extra: {
                isGuest: !order.accountId,
                issuedLicenseId: order.licenseId || '',
                externalTxnId: order.externalTxnIdMasked || '',
              },
            }),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/admin/orders/delete (Super-Admin — delete order record safely)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/admin/orders/delete') {
      if (!(await requireAdminAuth(req, res))) return;
      const orderId = String(body.orderId || '').trim();
      const force = body.force === true;
      if (!orderId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'orderId 为必填项' });
        return;
      }
      const result = await serializeMutation(() => {
        const order = store.getOrderById(orderId);
        if (!order) {
          return { statusCode: 404, body: { ok: false, errorCode: 'ORDER_NOT_FOUND', error: '未找到对应的订单记录' } };
        }
        if (order.status === 'paid' && order.licenseId && !force) {
          return {
            statusCode: 409,
            body: {
              ok: false,
              errorCode: 'ORDER_PAID_HAS_LICENSE',
              error: '该订单已支付并关联授权，请先退款并吊销，或勾选强制删除仅清理订单记录',
            },
          };
        }
        store.deleteOrder(orderId);
        return {
          statusCode: 200,
          body: {
            ok: true,
            deleted: true,
            orderId,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/orders/create (Optional OneID Bearer OR Guest Checkout)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/orders/create') {
      let user = null;
      const bearer = extractBearerToken(req);
      if (bearer) {
        try {
          user = await jwtVerifier.verifyAccessToken(bearer);
        } catch (err) {
          sendJson(req, res, 401, {
            ok: false,
            errorCode: 'INVALID_ACCESS_TOKEN',
            error: err.message || 'FWPT 账号登录状态无效或已过期，请重新登录',
          });
          return;
        }
      }

      const planId = String(body.planId || '').trim();
      const payChannel = String(body.payChannel || '').trim().toLowerCase();
      const contactEmail = String(body.contactEmail || '').trim().slice(0, 120);
      const plan = resolveCommercialPlan(planId);
      if (!plan) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_PLAN', error: '请选择有效的订阅或买断方案' });
        return;
      }
      if (payChannel !== 'wechat' && payChannel !== 'alipay') {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_PAY_CHANNEL', error: '支付方式必须选择微信或支付宝' });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const orderId = generateOrderId(nowMs);
        const isGuest = !user;
        const guestAccessToken = isGuest ? crypto.randomBytes(24).toString('hex') : '';
        const contactEmailMasked = contactEmail ? maskEmail(contactEmail) : '';
        const expiresAt = nowMs + ORDER_EXPIRY_MS;

        const order = {
          orderId,
          accountId: user ? user.sub : '',
          accountNameMasked: user
            ? maskSensitiveId(user.email || user.name || user.sub)
            : contactEmailMasked || '访客订单',
          isGuest,
          guestTokenHash: guestAccessToken ? sha256Hex(guestAccessToken) : '',
          contactEmailMasked,
          planId: plan.planId,
          planName: plan.name,
          productId: plan.productId,
          tier: plan.tier,
          planScope: plan.planScope,
          maxDevices: plan.maxDevices,
          durationDays: plan.durationDays,
          durationYears: plan.durationYears || 0,
          amountFen: plan.priceFen,
          amountYuan: plan.priceYuan,
          currency: 'CNY',
          payChannel,
          status: 'pending',
          createdAt: nowMs,
          expiresAt,
          paidAt: 0,
          refundedAt: 0,
          externalTxnIdMasked: '',
          licenseId: '',
          codeMasked: '',
          upgradedToLifetime: false,
          cumulativeYearsAfter: 0,
          issuedLicenseCodeEnc: '',
          updatedAt: nowMs,
        };
        store.upsertOrder(order);

        const paymentTip = isGuest
          ? `请扫码支付 ¥${plan.priceYuan} 并在转账备注中填写订单号 ${orderId}，核验完成后当前页面将自动解锁专业版`
          : `请扫码支付 ¥${plan.priceYuan} 并在转账备注中填写订单号 ${orderId}，核验完成后授权将自动同步至您的 FWPT 账号`;

        const responseOrder = sanitizeOrderForResponse(order, {
          extra: {
            paymentTip,
            paymentInstruction: paymentTip,
            ...(guestAccessToken ? { guestAccessToken } : {}),
          },
        });

        return {
          statusCode: 201,
          body: {
            ok: true,
            ...(guestAccessToken ? { guestAccessToken } : {}),
            order: responseOrder,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/orders/confirm (Admin Auth)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/orders/confirm') {
      if (!(await requireAdminAuth(req, res))) return;
      const orderId = String(body.orderId || '').trim();
      const externalTxnId = String(body.externalTxnId || '').trim();
      if (!orderId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'orderId 为必填项' });
        return;
      }
      const result = await serializeMutation(() => {
        const order = store.getOrderById(orderId);
        if (!order) {
          return { statusCode: 404, body: { ok: false, errorCode: 'ORDER_NOT_FOUND', error: '订单不存在' } };
        }
        return confirmOrderAndMintLicense(order, externalTxnId, nowFn());
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/webhooks/payment (HMAC X-PinShot-Signature or Admin Auth)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/webhooks/payment') {
      const sigHeader = req.headers['x-pinshot-signature'];
      const hmacOk = paymentWebhookSecret && verifyWebhookHmacSignature(rawBodyBuf, sigHeader, paymentWebhookSecret);
      const adminOk = hmacOk ? false : (await verifyAdminRequest(req)).ok;
      if (!hmacOk && !adminOk) {
        sendJson(req, res, 401, {
          ok: false,
          errorCode: 'INVALID_WEBHOOK_SIGNATURE',
          error: '支付回调签名校验失败',
        });
        return;
      }
      const event = String(body.event || '').trim().toLowerCase();
      const orderId = String(body.orderId || '').trim();
      const externalTxnId = String(body.externalTxnId || '').trim();
      const reason = String(body.reason || 'payment_refund').trim().slice(0, 128);
      if (!orderId || (event !== 'paid' && event !== 'refund')) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_WEBHOOK_PAYLOAD',
          error: '回调必须提供 orderId 且 event 为 paid 或 refund',
        });
        return;
      }

      const result = await serializeMutation(() => {
        const order = store.getOrderById(orderId);
        if (!order) {
          return { statusCode: 404, body: { ok: false, errorCode: 'ORDER_NOT_FOUND', error: '订单不存在' } };
        }
        const nowMs = nowFn();
        if (event === 'paid') {
          return confirmOrderAndMintLicense(order, externalTxnId, nowMs);
        }
        return refundOrderAndRevokeLicense(order, reason, nowMs);
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/iap/huawei/sync (OneID Bearer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/iap/huawei/sync') {
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const purchaseToken = String(body.purchaseToken || '').trim();
      const productId = String(body.productId || '').trim();
      const orderId = String(body.orderId || '').trim();
      if (!purchaseToken || !productId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'purchaseToken 与 productId 均为必填项',
        });
        return;
      }

      const isAllPlatformsSku =
        productId === PRODUCT_ID_ALL_LIFETIME ||
        productId === PRODUCT_ID_ALL_YEARLY ||
        productId.includes('.all.');

      let verifiedOrderId = orderId;
      if (isAllPlatformsSku) {
        if (productId !== PRODUCT_ID_ALL_LIFETIME && productId !== PRODUCT_ID_ALL_YEARLY) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'UNSUPPORTED_IAP_PRODUCT',
            error: '不支持的华为应用市场全平台商品标识',
          });
          return;
        }
        const adminAuthorized = isStaticAdminRequest(req);
        const bridgeHmacOk =
          !adminAuthorized &&
          Boolean(huaweiIapBridgeSecret) &&
          verifyWebhookHmacSignature(
            rawBodyBuf,
            req.headers['x-pinshot-huawei-signature'],
            huaweiIapBridgeSecret
          );

        let rsaVerified = false;
        if (!adminAuthorized && !bridgeHmacOk) {
          if (!huaweiIapPublicKeyPem && !huaweiIapBridgeSecret) {
            sendJson(req, res, 503, {
              ok: false,
              errorCode: 'IAP_VERIFIER_NOT_CONFIGURED',
              error: '华为应用市场跨端凭证核验密钥尚未配置，暂不支持自助换取全平台授权',
            });
            return;
          }
          const inAppPurchaseData =
            typeof body.inAppPurchaseData === 'string' ? body.inAppPurchaseData : '';
          const inAppDataSignature = String(body.inAppDataSignature || '').trim();
          if (huaweiIapPublicKeyPem && inAppPurchaseData && inAppDataSignature) {
            try {
              const sigBuf = Buffer.from(inAppDataSignature, 'base64');
              const sigOk =
                sigBuf.length > 0 &&
                crypto.verify(
                  'RSA-SHA256',
                  Buffer.from(inAppPurchaseData, 'utf8'),
                  huaweiIapPublicKeyPem,
                  sigBuf
                );
              if (sigOk) {
                const signedData = JSON.parse(inAppPurchaseData);
                const signedToken = String(signedData?.purchaseToken || '').trim();
                const signedProductId = String(signedData?.productId || '').trim();
                const signedState =
                  signedData?.purchaseState === undefined ? 0 : Number(signedData.purchaseState);
                if (
                  signedToken === purchaseToken &&
                  signedProductId === productId &&
                  signedState === 0
                ) {
                  rsaVerified = true;
                  if (signedData?.orderId) {
                    verifiedOrderId = String(signedData.orderId).trim();
                  }
                }
              }
            } catch {
              rsaVerified = false;
            }
          }
          if (!rsaVerified) {
            sendJson(req, res, 401, {
              ok: false,
              errorCode: 'INVALID_IAP_SIGNATURE',
              error: '华为应用市场购买凭证签名无效或未通过校验',
            });
            return;
          }
        }
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const tokenHash = sha256Hex(purchaseToken);

        if (!isAllPlatformsSku) {
          return {
            statusCode: 200,
            body: {
              ok: true,
              synced: true,
              crossPlatformGranted: false,
              scope: 'harmony_iap_only',
              purchaseRefMasked: maskSensitiveId(verifiedOrderId || purchaseToken),
              message:
                '已登记华为应用市场鸿蒙端内购记录；鸿蒙单端内购遵循华为应用市场原生 IAP 规则，如需 Windows/macOS 桌面端授权请选择桌面版或全平台通享方案',
            },
          };
        }

        const existing = store.getByHuaweiPurchaseHash(tokenHash);
        if (existing) {
          if (existing.accountId && existing.accountId !== user.sub) {
            return {
              statusCode: 409,
              body: {
                ok: false,
                errorCode: 'IAP_ALREADY_CLAIMED',
                error: '该华为应用市场购买凭证已关联至其他 FWPT 账号',
              },
            };
          }
          return {
            statusCode: 200,
            body: {
              ok: true,
              synced: true,
              idempotent: true,
              crossPlatformGranted: true,
              scope: 'all_platforms',
              license: summarizeLicenseForAccount(existing, '', nowMs),
            },
          };
        }

        const tier = productId === PRODUCT_ID_ALL_YEARLY ? 'pro_yearly' : 'pro_lifetime';
        const expiresAt = tier === 'pro_yearly' ? nowMs + YEAR_DURATION_DAYS * MS_PER_DAY : 0;
        const licenseId = generateLicenseId(nowMs);
        const normCode = generateLicenseCode();
        const record = {
          licenseId,
          codeHash: sha256Hex(normCode),
          codeMasked: maskSensitiveId(normCode),
          licenseCodeEnc: encryptOrderLicenseCode(normCode),
          productId: productIdForTier(tier, 'all_platforms'),
          tier,
          planScope: 'all_platforms',
          accountId: user.sub,
          source: 'huawei_iap',
          issuedAt: nowMs,
          expiresAt,
          durationYears: tier === 'pro_yearly' ? 1 : 0,
          durationDays: tier === 'pro_yearly' ? YEAR_DURATION_DAYS : 0,
          cumulativeYears: tier === 'pro_yearly' ? 1 : 0,
          autoUpgradedToLifetime: false,
          upgradedAt: 0,
          autoUpgradeOnThreeYears: true,
          startOnFirstActivation: false,
          firstActivatedAt: tier === 'pro_yearly' ? nowMs : 0,
          mergedIntoLicenseId: '',
          contributions:
            tier === 'pro_yearly'
              ? [
                  {
                    id: licenseId,
                    kind: 'order',
                    years: 1,
                    days: YEAR_DURATION_DAYS,
                    addedAt: nowMs,
                    status: 'active',
                  },
                ]
              : [],
          maxDevices: 5,
          activeDevices: [],
          unbindHistory: [],
          status: 'active',
          revokedAt: 0,
          revokedReason: '',
          licenseeHint: maskSensitiveId(user.email || user.name || user.sub),
          orderRefMasked: maskSensitiveId(verifiedOrderId || purchaseToken),
          orderId: '',
          huaweiPurchaseHash: tokenHash,
          updatedAt: nowMs,
        };
        store.upsert(record);
        return {
          statusCode: 200,
          body: {
            ok: true,
            synced: true,
            idempotent: false,
            crossPlatformGranted: true,
            scope: 'all_platforms',
            license: summarizeLicenseForAccount(record, '', nowMs),
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/account/claim-code (OneID Bearer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/account/claim-code') {
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const rawCode = String(body.licenseCode ?? body.code ?? '').trim();
      if (!rawCode) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: '请输入有效的授权码' });
        return;
      }

      // FWPT Unified Suite Pass (FWP- / FWPT-) claim-code bridge via Inquiry service
      if (isFwptSuiteCode(rawCode)) {
        const normCode = normalizeLicenseCode(rawCode);
        const suiteCheck = await callFwptInquiry('/api/v1/inquiry/license/verify', {
          appKey: 'pinshot',
          licenseCode: normCode,
        });
        if (suiteCheck.networkError) {
          sendJson(req, res, 503, {
            ok: false,
            errorCode: 'SUITE_SERVICE_UNAVAILABLE',
            error: suiteCheck.message || '全家桶授权中心暂不可达，请稍后重试',
          });
          return;
        }
        const d = suiteCheck.data || {};
        if (!suiteCheck.ok || !d.valid) {
          const msg = String(d.reason || suiteCheck.message || '全家桶通票无效或不含瞬贴');
          const statusCode =
            d.revoked || d.expired || /吊销|过期|不含/.test(msg) ? 403 : 404;
          const errorCode = d.revoked
            ? 'LICENSE_REVOKED'
            : d.expired
              ? 'LICENSE_EXPIRED'
              : /不含/.test(msg)
                ? 'SUITE_APP_NOT_COVERED'
                : 'LICENSE_NOT_FOUND';
          sendJson(req, res, statusCode, { ok: false, errorCode, error: msg });
          return;
        }

        const suiteResult = await serializeMutation(() => {
          const nowMs = nowFn();
          const suiteLicenseId =
            String(d.licenseId || '').trim() || `ULIC-FWP-${sha256Hex(normCode).slice(0, 12).toUpperCase()}`;
          const expMs = parseFwptExpiryMs(d.expiresAt);
          const durationDays = Math.max(0, Math.trunc(Number(d.durationDays || 0)));
          const isUnactivatedDuration =
            !expMs && durationDays > 0 && String(d.status || '').toLowerCase() === 'unactivated';
          const tier = expMs > nowMs || isUnactivatedDuration ? 'pro_yearly' : 'pro_lifetime';
          const maxDevices = Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(d.maxDevices || 5))));
          const encryptedCode = encryptOrderLicenseCode(normCode);
          const hint = String(d.customerName || maskSensitiveId(user.email || user.name || user.sub)).slice(0, 80);

          const existing = store.getByLicenseCode(normCode) || store.getById(suiteLicenseId);
          if (existing && existing.accountId && existing.accountId !== user.sub) {
            return {
              statusCode: 409,
              body: {
                ok: false,
                errorCode: 'LICENSE_ALREADY_CLAIMED',
                error: '该全家桶通票已绑定至其他 FWPT 账号，不可重复归集',
              },
            };
          }

          if (existing && existing.accountId === user.sub) {
            existing.productId = FWPT_SUITE_PRODUCT_ID;
            existing.tier = tier;
            existing.planScope = 'all_platforms';
            existing.source = 'fwpt_suite';
            existing.expiresAt = tier === 'pro_yearly' ? expMs : 0;
            existing.durationDays = durationDays;
            existing.startOnFirstActivation = isUnactivatedDuration;
            existing.maxDevices = maxDevices;
            existing.status = 'active';
            existing.codeHash = sha256Hex(normCode);
            existing.codeMasked = maskSensitiveId(normCode);
            if (encryptedCode) existing.licenseCodeEnc = encryptedCode;
            if (hint) existing.licenseeHint = hint;
            existing.updatedAt = nowMs;
            store.upsert(existing);

            const licenses = store
              .listByAccountId(user.sub)
              .map((r) => summarizeLicenseForAccount(r, '', nowMs));
            return {
              statusCode: 200,
              body: {
                ok: true,
                claimed: true,
                merged: false,
                idempotent: true,
                isSuitePass: true,
                autoUpgradedToLifetime: false,
                cumulativeYears: 0,
                license: summarizeLicenseForAccount(existing, '', nowMs),
                licenses,
                message: '该 FWPT 全家桶通票已在当前账号下',
                syncedAt: nowMs,
              },
            };
          }

          const suiteRecord = existing
            ? {
                ...existing,
                accountId: user.sub,
                productId: FWPT_SUITE_PRODUCT_ID,
                tier,
                planScope: 'all_platforms',
                source: 'fwpt_suite',
                expiresAt: tier === 'pro_yearly' ? expMs : 0,
                durationDays,
                startOnFirstActivation: isUnactivatedDuration,
                maxDevices,
                status: 'active',
                codeHash: sha256Hex(normCode),
                codeMasked: maskSensitiveId(normCode),
                licenseCodeEnc: encryptedCode || existing.licenseCodeEnc || '',
                licenseeHint: hint || existing.licenseeHint || '',
                updatedAt: nowMs,
              }
            : {
                licenseId: suiteLicenseId,
                codeHash: sha256Hex(normCode),
                codeMasked: maskSensitiveId(normCode),
                licenseCodeEnc: encryptedCode,
                productId: FWPT_SUITE_PRODUCT_ID,
                tier,
                planScope: 'all_platforms',
                accountId: user.sub,
                source: 'fwpt_suite',
                issuedAt: nowMs,
                expiresAt: tier === 'pro_yearly' ? expMs : 0,
                durationYears: 0,
                durationDays,
                cumulativeYears: 0,
                autoUpgradedToLifetime: false,
                upgradedAt: 0,
                autoUpgradeOnThreeYears: false,
                startOnFirstActivation: isUnactivatedDuration,
                firstActivatedAt: isUnactivatedDuration ? 0 : nowMs,
                mergedIntoLicenseId: '',
                contributions: [],
                maxDevices,
                activeDevices: [],
                unbindHistory: [],
                status: 'active',
                revokedAt: 0,
                revokedReason: '',
                licenseeHint: hint,
                customerName: String(d.customerName || '').trim().slice(0, 80),
                customerCompany: '',
                customerContact: '',
                customerNote: '',
                salesChannel: 'fwpt_suite',
                externalOrderNo: '',
                paidAmountCents: 0,
                orderRefMasked: '',
                orderId: '',
                huaweiPurchaseHash: '',
                updatedAt: nowMs,
              };
          store.upsert(suiteRecord);
          const licenses = store
            .listByAccountId(user.sub)
            .map((r) => summarizeLicenseForAccount(r, '', nowMs));
          return {
            statusCode: 200,
            body: {
              ok: true,
              claimed: true,
              merged: false,
              isSuitePass: true,
              autoUpgradedToLifetime: false,
              cumulativeYears: 0,
              license: summarizeLicenseForAccount(suiteRecord, '', nowMs),
              licenses,
              message: '已成功将 FWPT 全家桶通票归集至当前账号',
              syncedAt: nowMs,
            },
          };
        });
        sendJson(req, res, suiteResult.statusCode, suiteResult.body);
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getByLicenseCode(rawCode);
        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '授权码不存在或输入有误' },
          };
        }
        backfillEncryptedCodeIfMissing(record, rawCode);
        if (record.status === 'revoked') {
          return {
            statusCode: 403,
            body: { ok: false, errorCode: 'LICENSE_REVOKED', error: '该授权码已退款撤销，无法归集' },
          };
        }
        if (record.status === 'merged') {
          return {
            statusCode: 409,
            body: {
              ok: false,
              errorCode: 'LICENSE_ALREADY_MERGED',
              error: '该激活码已合并累加至您的主授权，无需重复归集',
              mergedIntoLicenseId: record.mergedIntoLicenseId || '',
            },
          };
        }
        if (record.accountId && record.accountId !== user.sub) {
          return {
            statusCode: 409,
            body: {
              ok: false,
              errorCode: 'LICENSE_ALREADY_CLAIMED',
              error: '该授权码已绑定至其他 FWPT 账号，不可重复归集',
            },
          };
        }

        // Idempotent claim when already owned by this account
        if (record.accountId === user.sub) {
          const licenses = store
            .listByAccountId(user.sub)
            .map((r) => summarizeLicenseForAccount(r, '', nowMs));
          return {
            statusCode: 200,
            body: {
              ok: true,
              claimed: true,
              merged: false,
              idempotent: true,
              autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
              cumulativeYears: Number(record.cumulativeYears || 0),
              license: summarizeLicenseForAccount(record, '', nowMs),
              licenses,
              syncedAt: nowMs,
            },
          };
        }

        // Path 2: Claiming a valid (active or unactivated) pro_yearly code into an account that already owns a pro_yearly license -> stack & merge!
        const incomingStatus = computeEffectiveStatus(record, nowMs);
        if (record.tier === 'pro_yearly' && (incomingStatus === 'active' || incomingStatus === 'unactivated')) {
          const primary = findStackableAccountYearlyLicense(
            store.listByAccountId(user.sub),
            nowMs,
            record.licenseId
          );
          if (primary) {
            const incoming = computeRecordContributionStats(record);
            applyYearlyStack(primary, {
              id: record.licenseId,
              kind: 'code',
              years: incoming.years,
              days: incoming.days,
              nowMs,
              allowAutoUpgrade: record.autoUpgradeOnThreeYears !== false,
            });

            // Carry over any non-duplicate bound devices from claimed code up to primary.maxDevices
            const existingHashes = new Set(primary.activeDevices.map((d) => d.deviceIdHash));
            for (const dev of Array.isArray(record.activeDevices) ? record.activeDevices : []) {
              if (
                !existingHashes.has(dev.deviceIdHash) &&
                primary.activeDevices.length < primary.maxDevices
              ) {
                primary.activeDevices.push({ ...dev });
                existingHashes.add(dev.deviceIdHash);
              }
            }

            record.status = 'merged';
            record.mergedIntoLicenseId = primary.licenseId;
            record.accountId = user.sub;
            record.activeDevices = [];
            record.updatedAt = nowMs;

            store.records.set(primary.licenseId, primary);
            store.records.set(record.licenseId, record);
            store.saveAtomic();

            const licenses = store
              .listByAccountId(user.sub)
              .map((r) => summarizeLicenseForAccount(r, '', nowMs));
            const message = primary.autoUpgradedToLifetime
              ? `🎉 激活码已叠加，累计满 ${AUTO_UPGRADE_LIFETIME_YEARS} 年，已自动升级为永久专业版！`
              : `已将激活码累加至您的主授权，当前已累计 ${primary.cumulativeYears} / ${AUTO_UPGRADE_LIFETIME_YEARS} 年，满 ${AUTO_UPGRADE_LIFETIME_YEARS} 年自动升级永久专业版`;

            return {
              statusCode: 200,
              body: {
                ok: true,
                claimed: true,
                merged: true,
                autoUpgradedToLifetime: Boolean(primary.autoUpgradedToLifetime),
                cumulativeYears: primary.cumulativeYears,
                mergedFromLicenseId: record.licenseId,
                license: summarizeLicenseForAccount(primary, '', nowMs),
                licenses,
                message,
                syncedAt: nowMs,
              },
            };
          }
        }

        record.accountId = user.sub;
        record.updatedAt = nowMs;
        store.upsert(record);
        const licenses = store
          .listByAccountId(user.sub)
          .map((r) => summarizeLicenseForAccount(r, '', nowMs));
        return {
          statusCode: 200,
          body: {
            ok: true,
            claimed: true,
            merged: false,
            autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
            cumulativeYears: Number(record.cumulativeYears || 0),
            license: summarizeLicenseForAccount(record, '', nowMs),
            licenses,
            syncedAt: nowMs,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/account/activate-device (OneID Bearer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/account/activate-device') {
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const deviceId = String(body.deviceId || body.device_id || '').trim();
      const deviceLabel = String(body.deviceLabel || '').trim().slice(0, 64);
      const platform = String(body.platform || '').trim().slice(0, 32);
      const requestedLicenseId = String(body.licenseId || '').trim();
      if (!deviceId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'deviceId 为必填项' });
        return;
      }

      // Pre-check if target account license is a claimed FWPT Unified Suite Pass so we bridge
      // seat activation to Inquiry Service without holding the ledger mutation lock during network I/O.
      let preSuiteSync = null;
      {
        const peekNowMs = nowFn();
        const peekRecords = store.listByAccountId(user.sub);
        const peekTarget = requestedLicenseId
          ? peekRecords.find((r) => r.licenseId === requestedLicenseId) || null
          : selectBestActiveLicense(peekRecords, peekNowMs);
        if (
          peekTarget &&
          (peekTarget.source === 'fwpt_suite' || isFwptSuitePayload(peekTarget)) &&
          peekTarget.status === 'active'
        ) {
          const suiteCode = decryptOrderLicenseCode(peekTarget.licenseCodeEnc);
          if (suiteCode) {
            const suiteResp = await callFwptInquiry('/api/v1/inquiry/license/activate', {
              appKey: 'pinshot',
              licenseCode: suiteCode.toUpperCase(),
              deviceId,
              deviceName: deviceLabel || `PinShot (${platform || 'desktop'})`,
              platform: platform || 'desktop',
            });
            if (!suiteResp.ok || !suiteResp.data?.activated) {
              const msg = suiteResp.message || '全家桶通票激活验证失败';
              const statusCode = suiteResp.networkError
                ? 503
                : /上限/.test(msg)
                  ? 409
                  : /吊销|过期|不含/.test(msg)
                    ? 403
                    : 404;
              const errorCode = suiteResp.networkError
                ? 'SUITE_SERVICE_UNAVAILABLE'
                : /上限/.test(msg)
                  ? 'DEVICE_LIMIT_REACHED'
                  : /吊销/.test(msg)
                    ? 'LICENSE_REVOKED'
                    : /过期/.test(msg)
                      ? 'LICENSE_EXPIRED'
                      : 'LICENSE_NOT_FOUND';
              sendJson(req, res, statusCode, { ok: false, errorCode, error: msg });
              return;
            }
            preSuiteSync = {
              licenseId: peekTarget.licenseId,
              data: suiteResp.data,
            };
          }
        }
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const devHash = sha256Hex(deviceId);
        const userRecords = store.listByAccountId(user.sub);

        let target = null;
        if (requestedLicenseId) {
          target = userRecords.find((r) => r.licenseId === requestedLicenseId) || null;
          if (!target) {
            return {
              statusCode: 404,
              body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未在当前账号下找到指定授权' },
            };
          }
          if (target.status === 'revoked') {
            return {
              statusCode: 403,
              body: { ok: false, errorCode: 'LICENSE_REVOKED', error: '该授权已撤销' },
            };
          }
          if (target.status === 'merged') {
            return {
              statusCode: 409,
              body: {
                ok: false,
                errorCode: 'LICENSE_ALREADY_MERGED',
                error: '该授权码已合并累加至主授权，请使用主授权激活',
                mergedIntoLicenseId: target.mergedIntoLicenseId || '',
              },
            };
          }
          if (
            !isUnactivatedYearlyRecord(target) &&
            target.tier === 'pro_yearly' &&
            (target.expiresAt <= 0 || nowMs > target.expiresAt)
          ) {
            return {
              statusCode: 403,
              body: { ok: false, errorCode: 'LICENSE_EXPIRED', error: '该按年订阅授权已过期' },
            };
          }
        } else {
          target = selectBestActiveLicense(userRecords, nowMs);
        }

        if (!target) {
          return {
            statusCode: 200,
            body: {
              ok: true,
              activated: false,
              hasActiveLicense: false,
              licenseToken: null,
              licenses: userRecords.map((r) => summarizeLicenseForAccount(r, devHash, nowMs)),
              syncedAt: nowMs,
            },
          };
        }

        if (preSuiteSync && preSuiteSync.licenseId === target.licenseId && preSuiteSync.data) {
          const sd = preSuiteSync.data;
          const expMs = parseFwptExpiryMs(sd.expiresAt);
          target.tier = expMs > nowMs ? 'pro_yearly' : 'pro_lifetime';
          target.expiresAt = target.tier === 'pro_yearly' ? expMs : 0;
          target.maxDevices = Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(sd.maxDevices || target.maxDevices || 5))));
          if (sd.customerName) {
            target.licenseeHint = String(sd.customerName).slice(0, 80);
          }
          target.startOnFirstActivation = false;
          if (!target.firstActivatedAt) target.firstActivatedAt = nowMs;
        }

        const existingDev = target.activeDevices.find((d) => d.deviceIdHash === devHash);
        if (existingDev) {
          existingDev.lastSeenAt = nowMs;
          if (deviceLabel) existingDev.deviceLabel = deviceLabel;
          if (platform) existingDev.platform = platform;
        } else {
          if (target.activeDevices.length >= target.maxDevices) {
            return {
              statusCode: 409,
              body: {
                ok: false,
                errorCode: 'DEVICE_LIMIT_REACHED',
                error: `当前授权已达到最大绑定设备数上限（${target.maxDevices} 台），请先远程解绑旧设备后再激活`,
                licenseId: target.licenseId,
                activeDeviceCount: target.activeDevices.length,
                maxDevices: target.maxDevices,
                licenses: userRecords.map((r) => summarizeLicenseForAccount(r, devHash, nowMs)),
              },
            };
          }
          target.activeDevices.push({
            deviceIdHash: devHash,
            deviceIdMasked: maskSensitiveId(deviceId),
            deviceLabel,
            platform,
            activatedAt: nowMs,
            lastSeenAt: nowMs,
          });
        }

        activateCountdownIfUnactivated(target, nowMs);
        target.updatedAt = nowMs;
        store.upsert(target);

        const leaseExpiresAt = computeLeaseExpiresAt(target, nowMs);
        const signedToken = signLicenseToken(
          {
            licenseId: target.licenseId,
            productId: target.productId,
            tier: target.tier,
            issuedAt: target.issuedAt,
            expiresAt: target.expiresAt,
            leaseExpiresAt,
            planScope: target.planScope,
            accountId: user.sub,
            maxDevices: target.maxDevices,
            deviceId,
            licenseeHint: target.licenseeHint || undefined,
            durationYears: target.durationYears > 0 ? Math.floor(target.durationYears) : undefined,
            cumulativeYears: target.cumulativeYears > 0 ? Math.floor(target.cumulativeYears) : undefined,
            autoUpgradedToLifetime: target.autoUpgradedToLifetime === true ? true : undefined,
          },
          keypair.privateKey
        );

        const licenses = store
          .listByAccountId(user.sub)
          .map((r) => summarizeLicenseForAccount(r, devHash, nowMs));

        return {
          statusCode: 200,
          body: {
            ok: true,
            activated: true,
            hasActiveLicense: true,
            isSuitePass: Boolean(target.source === 'fwpt_suite' || isFwptSuitePayload(target)),
            licenseId: target.licenseId,
            productId: target.productId,
            tier: target.tier,
            planScope: target.planScope,
            issuedAt: target.issuedAt,
            expiresAt: target.expiresAt,
            durationYears: Number(target.durationYears || 0),
            cumulativeYears: Number(target.cumulativeYears || 0),
            autoUpgradedToLifetime: Boolean(target.autoUpgradedToLifetime),
            firstActivatedAt: Number(target.firstActivatedAt || 0),
            leaseExpiresAt,
            activeDeviceCount: target.activeDevices.length,
            maxDevices: target.maxDevices,
            licenseToken: signedToken,
            token: signedToken,
            licenses,
            syncedAt: nowMs,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/account/unbind-device (OneID Bearer)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/account/unbind-device') {
      const user = await requireOneIdUser(req, res);
      if (!user) return;
      const licenseId = String(body.licenseId || '').trim();
      const rawHash = String(body.deviceIdHash || '').trim();
      const rawDeviceId = String(body.deviceId || '').trim();
      const targetHash = rawHash || (rawDeviceId ? sha256Hex(rawDeviceId) : '');
      const currentDeviceId = String(body.currentDeviceId || req.headers['x-pinshot-device-id'] || '').trim();
      const currentDeviceHash = currentDeviceId ? sha256Hex(currentDeviceId) : '';

      if (!licenseId || !targetHash) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseId 与 deviceIdHash 均为必填项',
        });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        let record = store.getById(licenseId);
        let mergeHops = 0;
        while (record && record.status === 'merged' && record.mergedIntoLicenseId && mergeHops < 5) {
          record = store.getById(record.mergedIntoLicenseId);
          mergeHops++;
        }
        if (!record) {
          return { statusCode: 404, body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '授权记录不存在' } };
        }
        if (record.accountId !== user.sub) {
          return { statusCode: 403, body: { ok: false, errorCode: 'FORBIDDEN', error: '无权操作他人账号下的授权' } };
        }

        const isBound = record.activeDevices.some((d) => d.deviceIdHash === targetHash);
        if (!isBound) {
          const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
          return {
            statusCode: 200,
            body: {
              ok: true,
              removed: false,
              licenseId: record.licenseId,
              remainingUnbinds30d: quota.remaining30d,
              maxUnbinds30d: UNBIND_LIMIT_30D,
              licenses: store
                .listByAccountId(user.sub)
                .map((r) => summarizeLicenseForAccount(r, currentDeviceHash, nowMs)),
              syncedAt: nowMs,
            },
          };
        }

        const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
        if (!quota.allowed) {
          return {
            statusCode: 429,
            body: {
              ok: false,
              errorCode: 'UNBIND_RATE_LIMITED',
              error: quota.reason,
              nextAvailableAt: quota.nextAvailableAt,
              remainingUnbinds30d: quota.remaining30d,
              maxUnbinds30d: UNBIND_LIMIT_30D,
            },
          };
        }

        record.activeDevices = record.activeDevices.filter((d) => d.deviceIdHash !== targetHash);
        record.unbindHistory = [...quota.prunedHistory, nowMs];
        record.updatedAt = nowMs;
        store.upsert(record);

        const nextQuota = evaluateUnbindQuota(record.unbindHistory, nowMs);
        return {
          statusCode: 200,
          body: {
            ok: true,
            removed: true,
            licenseId: record.licenseId,
            activeDeviceCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
            remainingUnbinds30d: nextQuota.remaining30d,
            maxUnbinds30d: UNBIND_LIMIT_30D,
            licenses: store
              .listByAccountId(user.sub)
              .map((r) => summarizeLicenseForAccount(r, currentDeviceHash, nowMs)),
            syncedAt: nowMs,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/heartbeat (Rolling 30-day lease refresh / revoke)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/heartbeat') {
      const rawToken = String(body.licenseToken ?? body.token ?? '').trim();
      const deviceId = String(body.deviceId || '').trim();
      const deviceLabel = String(body.deviceLabel || '').trim().slice(0, 64);
      const platform = String(body.platform || '').trim().slice(0, 32);

      if (!rawToken || !deviceId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseToken 与 deviceId 均为必填项',
        });
        return;
      }

      // Fast path for FWPT Unified Suite Pass (FWP-) tokens signed by this server
      const preNowMs = nowFn();
      const preVerified = verifyLicenseToken(rawToken, keypair.publicKey, {
        deviceId,
        nowMs: preNowMs,
        ignoreLeaseExpiry: true,
      });
      if (isFwptSuitePayload(preVerified.payload)) {
        if (!preVerified.valid && preVerified.errorCode !== 'LICENSE_EXPIRED') {
          sendJson(req, res, 401, {
            ok: false,
            errorCode: preVerified.errorCode || 'INVALID_TOKEN',
            error: preVerified.reason || '全家桶通票签名校验未通过，请重新激活',
          });
          return;
        }
        const suitePayload = preVerified.payload;
        const suiteCheck = await callFwptInquiry('/api/v1/inquiry/license/verify', {
          appKey: 'pinshot',
          licenseId: suitePayload.licenseId,
          deviceId,
        });
        if (suiteCheck.networkError) {
          sendJson(req, res, 200, {
            ok: true,
            action: 'keep',
            isSuitePass: true,
            leaseExpiresAt: Number(suitePayload.leaseExpiresAt || 0),
            reason: '全家桶授权中心暂不可达，保留本地离线租约',
          });
          return;
        }
        const d = suiteCheck.data || {};
        if (!suiteCheck.ok || !d.valid) {
          const errCode = d.revoked ? 'LICENSE_REVOKED' : d.expired ? 'LICENSE_EXPIRED' : 'LICENSE_INVALID';
          sendJson(req, res, 200, {
            ok: true,
            action: 'revoke',
            isSuitePass: true,
            errorCode: errCode,
            reason: d.reason || suiteCheck.message || '全家桶通票已失效或已撤销',
            licenseId: suitePayload.licenseId,
          });
          return;
        }
        if (!d.deviceBound) {
          sendJson(req, res, 200, {
            ok: true,
            action: 'revoke',
            isSuitePass: true,
            errorCode: 'DEVICE_UNBOUND',
            reason: '当前设备已在全家桶授权管理中远程解绑',
            licenseId: suitePayload.licenseId,
          });
          return;
        }
        const expMs = parseFwptExpiryMs(d.expiresAt);
        const tier = expMs > preNowMs ? 'pro_yearly' : 'pro_lifetime';
        const maxDevices = Math.max(1, Number(d.maxDevices || suitePayload.maxDevices || 5));
        const activeDeviceCount = Math.max(1, Number(d.activeDevices || 1));
        const leaseExpiresAt = computeLeaseExpiresAt({ tier, expiresAt: expMs }, preNowMs);
        const refreshedToken = signLicenseToken(
          {
            licenseId: suitePayload.licenseId,
            productId: FWPT_SUITE_PRODUCT_ID,
            tier,
            issuedAt: Number(suitePayload.issuedAt || preNowMs),
            expiresAt: tier === 'pro_yearly' ? expMs : 0,
            leaseExpiresAt,
            planScope: 'all_platforms',
            maxDevices,
            deviceId,
            licenseeHint: String(d.customerName || suitePayload.licenseeHint || 'FWPT 全家桶通票').slice(0, 80),
          },
          keypair.privateKey
        );
        sendJson(req, res, 200, {
          ok: true,
          action: 'refresh',
          isSuitePass: true,
          licenseId: suitePayload.licenseId,
          tier,
          planScope: 'all_platforms',
          expiresAt: tier === 'pro_yearly' ? expMs : 0,
          leaseExpiresAt,
          activeDeviceCount,
          maxDevices,
          licenseToken: refreshedToken,
          token: refreshedToken,
        });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        // Allow expired 30-day lease tokens (and expired yearly tokens whose ledger record was renewed/upgraded) to refresh
        const verified = verifyLicenseToken(rawToken, keypair.publicKey, {
          deviceId,
          nowMs,
          ignoreLeaseExpiry: true,
        });
        let payload = verified.payload || null;
        if (!verified.valid) {
          if (verified.errorCode === 'LICENSE_EXPIRED' && payload?.licenseId) {
            const candidate = store.getById(payload.licenseId);
            const renewedInLedger =
              candidate &&
              (candidate.status === 'merged' ||
                (candidate.status === 'active' &&
                  (candidate.tier === 'pro_lifetime' || Number(candidate.expiresAt || 0) > nowMs)));
            if (!renewedInLedger) {
              return {
                statusCode: 200,
                body: {
                  ok: true,
                  action: 'revoke',
                  errorCode: candidate?.status === 'revoked' ? 'LICENSE_REVOKED' : 'LICENSE_EXPIRED',
                  reason:
                    candidate?.status === 'revoked'
                      ? candidate.revokedReason || '该授权已因退款或合规原因撤销'
                      : '按年订阅授权已过期，请续费后继续使用',
                  ...(candidate ? { licenseId: candidate.licenseId } : {}),
                },
              };
            }
          } else if (verified.errorCode === 'LICENSE_EXPIRED') {
            return {
              statusCode: 200,
              body: {
                ok: true,
                action: 'revoke',
                errorCode: 'LICENSE_EXPIRED',
                reason: '按年订阅授权已过期，请续费后继续使用',
              },
            };
          } else {
            return {
              statusCode: 401,
              body: {
                ok: false,
                errorCode: verified.errorCode || 'INVALID_TOKEN',
                error: verified.reason || '授权状态校验未通过，请重新激活',
              },
            };
          }
        }

        let record = store.getById(payload.licenseId);
        // Follow merge pointer if this license was merged into a primary license via account stacking
        let mergeHops = 0;
        while (record && record.status === 'merged' && record.mergedIntoLicenseId && mergeHops < 5) {
          record = store.getById(record.mergedIntoLicenseId);
          mergeHops++;
        }
        if (!record) {
          // Pure legacy offline token not tracked in online ledger: keep intact without revoking
          return {
            statusCode: 200,
            body: {
              ok: true,
              action: 'keep',
              leaseExpiresAt: Number(payload.leaseExpiresAt || 0),
              reason: '离线独立签发令牌有效',
            },
          };
        }

        if (record.status === 'revoked') {
          return {
            statusCode: 200,
            body: {
              ok: true,
              action: 'revoke',
              errorCode: 'LICENSE_REVOKED',
              reason: record.revokedReason || '该授权已因退款或合规原因撤销',
              licenseId: record.licenseId,
            },
          };
        }

        if (record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt)) {
          return {
            statusCode: 200,
            body: {
              ok: true,
              action: 'revoke',
              errorCode: 'LICENSE_EXPIRED',
              reason: '按年订阅授权已过期，请续费',
              licenseId: record.licenseId,
            },
          };
        }

        const devHash = sha256Hex(deviceId);
        const bound = record.activeDevices.find((d) => d.deviceIdHash === devHash);
        if (!bound) {
          return {
            statusCode: 200,
            body: {
              ok: true,
              action: 'revoke',
              errorCode: 'DEVICE_UNBOUND',
              reason: '当前设备已在账号设备管理中远程解绑',
              licenseId: record.licenseId,
            },
          };
        }

        bound.lastSeenAt = nowMs;
        if (deviceLabel) bound.deviceLabel = deviceLabel;
        if (platform) bound.platform = platform;
        record.updatedAt = nowMs;
        // Bookkeeping only (nothing granted or revoked): coalesce the ledger write.
        store.touch(record);

        const leaseExpiresAt = computeLeaseExpiresAt(record, nowMs);
        const refreshedToken = signLicenseToken(
          {
            licenseId: record.licenseId,
            productId: record.productId,
            tier: record.tier,
            issuedAt: record.issuedAt,
            expiresAt: record.expiresAt,
            leaseExpiresAt,
            planScope: record.planScope,
            accountId: record.accountId || undefined,
            maxDevices: record.maxDevices,
            deviceId,
            licenseeHint: record.licenseeHint || undefined,
            durationYears: record.durationYears > 0 ? Math.floor(record.durationYears) : undefined,
            cumulativeYears: record.cumulativeYears > 0 ? Math.floor(record.cumulativeYears) : undefined,
            autoUpgradedToLifetime: record.autoUpgradedToLifetime === true ? true : undefined,
          },
          keypair.privateKey
        );

        return {
          statusCode: 200,
          body: {
            ok: true,
            action: 'refresh',
            licenseId: record.licenseId,
            tier: record.tier,
            planScope: record.planScope,
            expiresAt: record.expiresAt,
            durationYears: Number(record.durationYears || 0),
            cumulativeYears: Number(record.cumulativeYears || 0),
            autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
            leaseExpiresAt,
            activeDeviceCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
            licenseToken: refreshedToken,
            token: refreshedToken,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/issue (Admin Auth protected — single or batch 1..=50)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/issue') {
      if (!(await requireAdminAuth(req, res))) return;

      const rawPlanId = String(body.planId || '').trim();
      const plan = rawPlanId ? resolveCommercialPlan(rawPlanId) : null;
      if (rawPlanId && !plan) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_PLAN',
          error: '无效的方案标识 planId',
        });
        return;
      }

      const quantityRaw =
        body.quantity === undefined || body.quantity === null || body.quantity === ''
          ? 1
          : Number(body.quantity);
      if (!Number.isInteger(quantityRaw) || quantityRaw < 1 || quantityRaw > MAX_BATCH_ISSUE_QUANTITY) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_QUANTITY',
          error: `quantity 必须为 1..=${MAX_BATCH_ISSUE_QUANTITY} 的整数`,
        });
        return;
      }

      const customLicenseId = String(body.licenseId || '').trim();
      const customLicenseCode = String(body.licenseCode || '').trim();
      const bindDeviceId = String(body.deviceId || '').trim();
      if (quantityRaw > 1 && (customLicenseId || customLicenseCode || bindDeviceId)) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_BATCH_OPTIONS',
          error: '批量生成激活码（quantity > 1）时不可指定 licenseId、licenseCode 或 deviceId',
        });
        return;
      }

      const hasDurationYears =
        body.durationYears !== undefined && body.durationYears !== null && body.durationYears !== '';
      let parsedDurationYears = 0;
      if (hasDurationYears) {
        parsedDurationYears = Number(body.durationYears);
        if (!Number.isInteger(parsedDurationYears) || parsedDurationYears < 0 || parsedDurationYears > 10) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'INVALID_DURATION',
            error: 'durationYears 必须为 0（永久）或 1..=10 的整数',
          });
          return;
        }
      }

      const hasDurationDays =
        body.durationDays !== undefined && body.durationDays !== null && body.durationDays !== '';
      let parsedDurationDays = 0;
      if (hasDurationDays) {
        parsedDurationDays = Number(body.durationDays);
        if (!Number.isFinite(parsedDurationDays) || parsedDurationDays < 1 || parsedDurationDays > 3650) {
          sendJson(req, res, 400, {
            ok: false,
            errorCode: 'INVALID_DURATION',
            error: 'durationDays 必须在 1..=3650 之间',
          });
          return;
        }
      }

      const hasExplicitExpiresAt =
        body.expiresAt !== undefined && body.expiresAt !== null && body.expiresAt !== '';
      const explicitTier = normalizeTier(body.tier);
      let tier = plan ? plan.tier : explicitTier;
      if (hasDurationYears && parsedDurationYears === 0 && !explicitTier) {
        tier = 'pro_lifetime';
      } else if (!tier && hasDurationYears) {
        tier = parsedDurationYears === 0 ? 'pro_lifetime' : 'pro_yearly';
      } else if (!tier && hasDurationDays) {
        tier = 'pro_yearly';
      }
      if (!tier) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_TIER',
          error: 'tier 必须为 pro_lifetime（ProLifetime）或 pro_yearly（ProYearly），或提供有效 durationYears',
        });
        return;
      }

      const planScope = body.planScope
        ? normalizePlanScope(body.planScope)
        : plan
          ? plan.planScope
          : 'desktop';
      const defaultDevices = plan ? plan.maxDevices : planScope === 'all_platforms' ? 5 : DEFAULT_MAX_DEVICES;
      const maxDevicesRaw = body.maxDevices === undefined ? defaultDevices : Number(body.maxDevices);
      if (!Number.isInteger(maxDevicesRaw) || maxDevicesRaw < 1 || maxDevicesRaw > MAX_DEVICES_CAP) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_MAX_DEVICES',
          error: `maxDevices 必须为 1..=${MAX_DEVICES_CAP} 的整数`,
        });
        return;
      }

      const autoUpgradeOnThreeYears = body.autoUpgradeOnThreeYears !== false;

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        let finalTier = tier;
        let finalProductId = plan ? plan.productId : productIdForTier(tier, planScope);
        let finalExpiresAt = 0;
        let finalDurationYears = 0;
        let finalDurationDays = 0;
        let finalCumulativeYears = 0;
        let autoUpgradedToLifetime = false;
        let upgradedAt = 0;
        let finalStartOnFirstActivation = false;
        let finalFirstActivatedAt = bindDeviceId ? nowMs : 0;

        if (tier === 'pro_yearly') {
          let resolvedDays = 0;
          let resolvedYears = 0;
          let explicitExpiresAt = 0;

          if (hasExplicitExpiresAt) {
            explicitExpiresAt = Math.trunc(Number(body.expiresAt));
            if (!Number.isSafeInteger(explicitExpiresAt) || explicitExpiresAt <= nowMs) {
              return {
                statusCode: 400,
                body: {
                  ok: false,
                  errorCode: 'MISSING_YEARLY_EXPIRY',
                  error: '按年订阅授权必须提供大于当前时间的 expiresAt（毫秒时间戳）或 durationYears / durationDays',
                },
              };
            }
            resolvedDays = Math.max(1, Math.round((explicitExpiresAt - nowMs) / MS_PER_DAY));
            resolvedYears =
              hasDurationYears && parsedDurationYears > 0
                ? parsedDurationYears
                : roundYears(resolvedDays / YEAR_DURATION_DAYS);
          } else if (hasDurationYears && parsedDurationYears >= 1) {
            resolvedYears = parsedDurationYears;
            resolvedDays = hasDurationDays
              ? Math.trunc(parsedDurationDays)
              : parsedDurationYears * YEAR_DURATION_DAYS;
          } else if (hasDurationDays) {
            resolvedDays = Math.trunc(parsedDurationDays);
            resolvedYears = roundYears(resolvedDays / YEAR_DURATION_DAYS);
          } else if (plan && plan.durationDays > 0) {
            resolvedDays = plan.durationDays;
            resolvedYears = plan.durationYears || 1;
          } else {
            return {
              statusCode: 400,
              body: {
                ok: false,
                errorCode: 'MISSING_YEARLY_EXPIRY',
                error: '按年订阅授权必须提供大于当前时间的 expiresAt（毫秒时间戳）或 durationYears / durationDays',
              },
            };
          }

          if (
            autoUpgradeOnThreeYears &&
            (resolvedYears >= AUTO_UPGRADE_LIFETIME_YEARS ||
              resolvedDays >= AUTO_UPGRADE_LIFETIME_YEARS * YEAR_DURATION_DAYS)
          ) {
            // 3-year auto-upgrade on issue -> mint directly as permanent ProLifetime
            finalTier = 'pro_lifetime';
            finalProductId = productIdForTier('pro_lifetime', planScope);
            finalExpiresAt = 0;
            finalDurationYears = Math.max(AUTO_UPGRADE_LIFETIME_YEARS, Math.round(resolvedYears));
            finalDurationDays = 0;
            finalCumulativeYears = finalDurationYears;
            autoUpgradedToLifetime = true;
            upgradedAt = nowMs;
            finalStartOnFirstActivation = false;
            finalFirstActivatedAt = bindDeviceId ? nowMs : 0;
          } else {
            finalTier = 'pro_yearly';
            finalProductId = productIdForTier('pro_yearly', planScope);
            const defaultStartOnFirst = !bindDeviceId && !hasExplicitExpiresAt;
            finalStartOnFirstActivation =
              bindDeviceId || hasExplicitExpiresAt
                ? false
                : body.startOnFirstActivation === undefined || body.startOnFirstActivation === null
                  ? defaultStartOnFirst
                  : Boolean(body.startOnFirstActivation);
            finalDurationDays = resolvedDays;
            finalDurationYears = resolvedYears;
            finalCumulativeYears = resolvedYears;
            if (finalStartOnFirstActivation) {
              finalExpiresAt = 0;
              finalFirstActivatedAt = 0;
            } else {
              finalExpiresAt = hasExplicitExpiresAt
                ? explicitExpiresAt
                : nowMs + resolvedDays * MS_PER_DAY;
              finalFirstActivatedAt = nowMs;
            }
          }
        } else {
          finalTier = 'pro_lifetime';
          finalProductId = productIdForTier('pro_lifetime', planScope);
        }

        const customerName = String(body.customerName || '').trim().slice(0, 80);
        const customerCompany = String(body.customerCompany || '').trim().slice(0, 100);
        const customerContact = String(body.customerContact || '').trim().slice(0, 100);
        const customerNote = String(body.customerNote || '').trim().slice(0, 240);
        const salesChannel = String(body.salesChannel || '').trim().slice(0, 32);
        const externalOrderNo = String(body.externalOrderNo || '').trim().slice(0, 80);
        const paidAmountCents = Math.max(0, Math.trunc(Number(body.paidAmountCents || 0)));
        const licenseeHint = String(body.licenseeHint || customerName || '').trim().slice(0, 64);
        const orderRefMasked = body.orderRef ? maskSensitiveId(body.orderRef) : '';
        const accountId = String(body.accountId || '').trim();
        const bindDeviceLabel = String(body.deviceLabel || '').trim().slice(0, 64);
        const bindPlatform = String(body.platform || '').trim().slice(0, 32);
        const allowUnboundedOffline = body.allowUnboundedOffline === true;

        let offlineLeaseDays = DEFAULT_OFFLINE_LEASE_DAYS;
        if (body.offlineLeaseDays !== undefined && body.offlineLeaseDays !== null && body.offlineLeaseDays !== '') {
          const parsedDays = Number(body.offlineLeaseDays);
          if (!Number.isFinite(parsedDays) || parsedDays < 7 || parsedDays > 365) {
            return {
              statusCode: 400,
              body: {
                ok: false,
                errorCode: 'INVALID_OFFLINE_LEASE_DAYS',
                error: 'offlineLeaseDays 必须在 7..=365 之间',
              },
            };
          }
          offlineLeaseDays = Math.trunc(parsedDays);
        }

        if (customLicenseId && store.getById(customLicenseId)) {
          return {
            statusCode: 409,
            body: { ok: false, errorCode: 'DUPLICATE_LICENSE_ID', error: 'licenseId 已存在' },
          };
        }
        if (customLicenseCode) {
          const normCustomCode = normalizeLicenseCode(customLicenseCode);
          if (normCustomCode.length < 8) {
            return {
              statusCode: 400,
              body: { ok: false, errorCode: 'INVALID_LICENSE_CODE', error: 'licenseCode 长度不得少于 8 位' },
            };
          }
          if (store.getByLicenseCode(normCustomCode)) {
            return {
              statusCode: 409,
              body: { ok: false, errorCode: 'DUPLICATE_LICENSE_CODE', error: 'licenseCode 已存在' },
            };
          }
        }

        const createdRecords = [];
        const createdCodes = [];
        const batchIds = new Set();
        const batchCodeHashes = new Set();
        let firstOfflineToken = null;
        let firstLeaseExpiresAt = 0;

        for (let i = 0; i < quantityRaw; i++) {
          let licenseId = i === 0 && customLicenseId ? customLicenseId : generateLicenseId(nowMs);
          while (batchIds.has(licenseId) || store.getById(licenseId)) {
            licenseId = generateLicenseId(nowMs);
          }
          batchIds.add(licenseId);

          let normCode =
            i === 0 && customLicenseCode
              ? normalizeLicenseCode(customLicenseCode)
              : generateLicenseCode();
          let codeHash = sha256Hex(normCode);
          while (batchCodeHashes.has(codeHash) || store.codeHashIndex.has(codeHash)) {
            normCode = generateLicenseCode();
            codeHash = sha256Hex(normCode);
          }
          batchCodeHashes.add(codeHash);

          const activeDevices = [];
          let offlineToken = null;
          let leaseExpiresAt = 0;

          if (i === 0 && bindDeviceId) {
            activeDevices.push({
              deviceIdHash: sha256Hex(bindDeviceId),
              deviceIdMasked: maskSensitiveId(bindDeviceId),
              deviceLabel: bindDeviceLabel || '离线授权设备',
              platform: bindPlatform,
              activatedAt: nowMs,
              lastSeenAt: nowMs,
            });
            if (!allowUnboundedOffline) {
              leaseExpiresAt = nowMs + offlineLeaseDays * MS_PER_DAY;
              if (finalTier === 'pro_yearly' && finalExpiresAt > 0) {
                leaseExpiresAt = Math.min(leaseExpiresAt, finalExpiresAt);
              }
            }
            offlineToken = signLicenseToken(
              {
                licenseId,
                productId: finalProductId,
                tier: finalTier,
                issuedAt: nowMs,
                expiresAt: finalExpiresAt,
                leaseExpiresAt,
                planScope,
                accountId: accountId || undefined,
                maxDevices: maxDevicesRaw,
                deviceId: bindDeviceId,
                licenseeHint: licenseeHint || undefined,
                durationYears: finalDurationYears > 0 ? Math.floor(finalDurationYears) : undefined,
                cumulativeYears: finalCumulativeYears > 0 ? Math.floor(finalCumulativeYears) : undefined,
                autoUpgradedToLifetime: autoUpgradedToLifetime ? true : undefined,
              },
              keypair.privateKey
            );
            firstOfflineToken = offlineToken;
            firstLeaseExpiresAt = leaseExpiresAt;
          }

          const contributions =
            finalTier === 'pro_yearly' || autoUpgradedToLifetime
              ? [
                  {
                    id: licenseId,
                    kind: 'manual',
                    years: finalCumulativeYears,
                    days: finalDurationDays,
                    addedAt: nowMs,
                    status: 'active',
                  },
                ]
              : [];

          const record = {
            licenseId,
            codeHash,
            codeMasked: maskSensitiveId(normCode),
            licenseCodeEnc: encryptOrderLicenseCode(normCode),
            productId: finalProductId,
            tier: finalTier,
            planScope,
            accountId,
            source: 'manual',
            issuedAt: nowMs,
            expiresAt: finalExpiresAt,
            durationYears: finalDurationYears,
            durationDays: finalDurationDays,
            cumulativeYears: finalCumulativeYears,
            autoUpgradedToLifetime,
            upgradedAt,
            autoUpgradeOnThreeYears,
            startOnFirstActivation: finalStartOnFirstActivation,
            firstActivatedAt: finalFirstActivatedAt,
            mergedIntoLicenseId: '',
            contributions,
            maxDevices: maxDevicesRaw,
            activeDevices,
            unbindHistory: [],
            status: 'active',
            revokedAt: 0,
            revokedReason: '',
            licenseeHint,
            customerName,
            customerCompany,
            customerContact,
            customerNote,
            salesChannel,
            externalOrderNo,
            paidAmountCents,
            orderRefMasked,
            orderId: '',
            huaweiPurchaseHash: '',
            updatedAt: nowMs,
          };
          createdRecords.push(record);
          createdCodes.push({
            licenseId,
            licenseCode: normCode,
            codeMasked: record.codeMasked,
            productId: finalProductId,
            tier: finalTier,
            planScope,
            status: computeEffectiveStatus(record, nowMs),
            issuedAt: nowMs,
            expiresAt: finalExpiresAt,
            durationYears: finalDurationYears,
            durationDays: finalDurationDays,
            cumulativeYears: finalCumulativeYears,
            autoUpgradedToLifetime,
            startOnFirstActivation: finalStartOnFirstActivation,
            maxDevices: maxDevicesRaw,
          });
        }

        for (const rec of createdRecords) {
          store.records.set(rec.licenseId, rec);
          store.codeHashIndex.set(rec.codeHash, rec.licenseId);
        }
        store.saveAtomic();

        const first = createdCodes[0];
        const firstRec = createdRecords[0];

        return {
          statusCode: 201,
          body: {
            ok: true,
            quantity: quantityRaw,
            licenseId: first.licenseId,
            licenseCode: first.licenseCode,
            productId: finalProductId,
            tier: finalTier,
            planScope,
            status: first.status,
            issuedAt: nowMs,
            expiresAt: finalExpiresAt,
            durationYears: finalDurationYears,
            durationDays: finalDurationDays,
            cumulativeYears: finalCumulativeYears,
            autoUpgradedToLifetime,
            startOnFirstActivation: finalStartOnFirstActivation,
            leaseExpiresAt: firstLeaseExpiresAt,
            activeDeviceCount: firstRec.activeDevices.length,
            maxDevices: maxDevicesRaw,
            offlineToken: firstOfflineToken,
            publicKeyHex: keypair.publicKeyHex,
            codes: createdCodes,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/activate
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/activate') {
      const rawCode = String(body.licenseCode ?? body.licenseKey ?? body.code ?? '').trim();
      const deviceId = String(body.deviceId || body.device_id || '').trim();
      const deviceLabel = String(body.deviceLabel || '').trim().slice(0, 64);
      const platform = String(body.platform || '').trim().slice(0, 32);
      const rawExistingToken = String(body.existingLicenseToken || '').trim();

      if (!rawCode || !deviceId) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseCode 与 deviceId 均为必填项',
        });
        return;
      }

      // FWPT Unified Suite Pass (FWP-XXXX-XXXX-XXXX-XXXX) activation bridge
      if (isFwptSuiteCode(rawCode)) {
        const nowMs = nowFn();
        const suiteResp = await callFwptInquiry('/api/v1/inquiry/license/activate', {
          appKey: 'pinshot',
          licenseCode: rawCode.toUpperCase(),
          deviceId,
          deviceName: deviceLabel || `PinShot (${platform || 'desktop'})`,
          platform: platform || 'desktop',
        });
        if (!suiteResp.ok || !suiteResp.data?.activated) {
          const msg = suiteResp.message || '全家桶通票激活验证失败';
          const statusCode = suiteResp.networkError
            ? 503
            : /上限/.test(msg)
              ? 409
              : /吊销|过期|不含/.test(msg)
                ? 403
                : 404;
          const errorCode = suiteResp.networkError
            ? 'SUITE_SERVICE_UNAVAILABLE'
            : /上限/.test(msg)
              ? 'DEVICE_LIMIT_REACHED'
              : /吊销/.test(msg)
                ? 'LICENSE_REVOKED'
                : /过期/.test(msg)
                  ? 'LICENSE_EXPIRED'
                  : 'LICENSE_NOT_FOUND';
          sendJson(req, res, statusCode, { ok: false, errorCode, error: msg });
          return;
        }
        const d = suiteResp.data;
        const licenseId = String(d.licenseId || '').trim();
        const expMs = parseFwptExpiryMs(d.expiresAt);
        const tier = expMs > nowMs ? 'pro_yearly' : 'pro_lifetime';
        const maxDevices = Math.max(1, Number(d.maxDevices || 5));
        const activeDeviceCount = Math.max(1, Number(d.activeDevices || 1));
        const leaseExpiresAt = computeLeaseExpiresAt({ tier, expiresAt: expMs }, nowMs);
        const signedToken = signLicenseToken(
          {
            licenseId,
            productId: FWPT_SUITE_PRODUCT_ID,
            tier,
            issuedAt: nowMs,
            expiresAt: tier === 'pro_yearly' ? expMs : 0,
            leaseExpiresAt,
            planScope: 'all_platforms',
            maxDevices,
            deviceId,
            licenseeHint: String(d.customerName || 'FWPT 全家桶通票').slice(0, 80),
          },
          keypair.privateKey
        );
        sendJson(req, res, 200, {
          ok: true,
          activated: true,
          stacked: false,
          isSuitePass: true,
          durationYears: 0,
          cumulativeYears: 0,
          autoUpgradedToLifetime: false,
          firstActivatedAt: nowMs,
          licenseId,
          productId: FWPT_SUITE_PRODUCT_ID,
          tier,
          planScope: 'all_platforms',
          issuedAt: nowMs,
          expiresAt: tier === 'pro_yearly' ? expMs : 0,
          leaseExpiresAt,
          activeDeviceCount,
          maxDevices,
          licenseToken: signedToken,
          token: signedToken,
          offlineToken: signedToken,
        });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        const record = store.getByLicenseCode(rawCode);
        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '授权码不存在或输入有误' },
          };
        }
        backfillEncryptedCodeIfMissing(record, rawCode);
        if (record.status === 'revoked') {
          return {
            statusCode: 403,
            body: {
              ok: false,
              errorCode: 'LICENSE_REVOKED',
              error: '该授权码已因退款或合规原因撤销',
              licenseId: record.licenseId,
            },
          };
        }
        if (record.status === 'merged') {
          return {
            statusCode: 409,
            body: {
              ok: false,
              errorCode: 'LICENSE_ALREADY_MERGED',
              error: '该激活码已合并累加至您的主授权，无需重复激活',
              licenseId: record.licenseId,
              mergedIntoLicenseId: record.mergedIntoLicenseId || '',
            },
          };
        }

        const isUnactivated = isUnactivatedYearlyRecord(record);
        if (!isUnactivated && record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt)) {
          return {
            statusCode: 403,
            body: {
              ok: false,
              errorCode: 'LICENSE_EXPIRED',
              error: '该按年订阅授权已过期，请续费后再激活',
              licenseId: record.licenseId,
              expiresAt: record.expiresAt,
            },
          };
        }

        const devHash = sha256Hex(deviceId);

        // Path 3: Guest / direct multi-code stacking via existingLicenseToken on this device
        if (
          rawExistingToken &&
          record.tier === 'pro_yearly' &&
          record.activeDevices.length === 0 &&
          !record.accountId
        ) {
          const verifiedExisting = verifyLicenseToken(rawExistingToken, keypair.publicKey, {
            deviceId,
            nowMs,
            ignoreLeaseExpiry: true,
          });
          const sigAndDeviceOk =
            verifiedExisting.valid || verifiedExisting.errorCode === 'LICENSE_EXPIRED';
          const existingId = String(verifiedExisting.payload?.licenseId || '').trim();
          if (sigAndDeviceOk && existingId && existingId !== record.licenseId) {
            const existingRecord = store.getById(existingId);
            if (
              existingRecord &&
              existingRecord.status === 'active' &&
              existingRecord.tier === 'pro_yearly' &&
              existingRecord.activeDevices.some((d) => d.deviceIdHash === devHash)
            ) {
              const incoming = computeRecordContributionStats(record);
              applyYearlyStack(existingRecord, {
                id: record.licenseId,
                kind: 'code',
                years: incoming.years,
                days: incoming.days,
                nowMs,
                allowAutoUpgrade: record.autoUpgradeOnThreeYears !== false,
              });

              record.status = 'merged';
              record.mergedIntoLicenseId = existingRecord.licenseId;
              record.activeDevices = [];
              record.updatedAt = nowMs;

              const boundDev = existingRecord.activeDevices.find((d) => d.deviceIdHash === devHash);
              if (boundDev) {
                boundDev.lastSeenAt = nowMs;
                if (deviceLabel) boundDev.deviceLabel = deviceLabel;
                if (platform) boundDev.platform = platform;
              }

              store.records.set(existingRecord.licenseId, existingRecord);
              store.records.set(record.licenseId, record);
              store.saveAtomic();

              const leaseExpiresAt = computeLeaseExpiresAt(existingRecord, nowMs);
              const signedToken = signLicenseToken(
                {
                  licenseId: existingRecord.licenseId,
                  productId: existingRecord.productId,
                  tier: existingRecord.tier,
                  issuedAt: existingRecord.issuedAt,
                  expiresAt: existingRecord.expiresAt,
                  leaseExpiresAt,
                  planScope: existingRecord.planScope,
                  accountId: existingRecord.accountId || undefined,
                  maxDevices: existingRecord.maxDevices,
                  deviceId,
                  licenseeHint: existingRecord.licenseeHint || undefined,
                  durationYears:
                    existingRecord.durationYears > 0
                      ? Math.floor(existingRecord.durationYears)
                      : undefined,
                  cumulativeYears:
                    existingRecord.cumulativeYears > 0
                      ? Math.floor(existingRecord.cumulativeYears)
                      : undefined,
                  autoUpgradedToLifetime:
                    existingRecord.autoUpgradedToLifetime === true ? true : undefined,
                },
                keypair.privateKey
              );

              const message = existingRecord.autoUpgradedToLifetime
                ? `🎉 激活码叠加成功！累计满 ${AUTO_UPGRADE_LIFETIME_YEARS} 年，已自动升级为永久专业版！`
                : `激活码叠加成功！当前已累计 ${existingRecord.cumulativeYears} / ${AUTO_UPGRADE_LIFETIME_YEARS} 年，有效期已自动顺延`;

              return {
                statusCode: 200,
                body: {
                  ok: true,
                  activated: true,
                  stacked: true,
                  autoUpgradedToLifetime: Boolean(existingRecord.autoUpgradedToLifetime),
                  cumulativeYears: existingRecord.cumulativeYears,
                  durationYears: existingRecord.durationYears,
                  mergedFromLicenseId: record.licenseId,
                  message,
                  licenseId: existingRecord.licenseId,
                  productId: existingRecord.productId,
                  tier: existingRecord.tier,
                  planScope: existingRecord.planScope,
                  issuedAt: existingRecord.issuedAt,
                  expiresAt: existingRecord.expiresAt,
                  leaseExpiresAt,
                  activeDeviceCount: existingRecord.activeDevices.length,
                  maxDevices: existingRecord.maxDevices,
                  licenseToken: signedToken,
                  token: signedToken,
                  offlineToken: signedToken,
                },
              };
            }
          }
        }

        const existing = record.activeDevices.find((d) => d.deviceIdHash === devHash);
        if (existing) {
          existing.lastSeenAt = nowMs;
          if (deviceLabel) existing.deviceLabel = deviceLabel;
          if (platform) existing.platform = platform;
        } else {
          if (record.activeDevices.length >= record.maxDevices) {
            return {
              statusCode: 409,
              body: {
                ok: false,
                errorCode: 'DEVICE_LIMIT_REACHED',
                error: `该授权码已达到最大激活设备数上限（${record.maxDevices} 台），请先在旧设备解绑后再激活`,
                licenseId: record.licenseId,
                activeDeviceCount: record.activeDevices.length,
                maxDevices: record.maxDevices,
              },
            };
          }
          record.activeDevices.push({
            deviceIdHash: devHash,
            deviceIdMasked: maskSensitiveId(deviceId),
            deviceLabel,
            platform,
            activatedAt: nowMs,
            lastSeenAt: nowMs,
          });
        }

        // Start countdown on first activation for unactivated time-limited codes
        activateCountdownIfUnactivated(record, nowMs);
        record.updatedAt = nowMs;
        store.upsert(record);

        const leaseExpiresAt = computeLeaseExpiresAt(record, nowMs);
        const signedToken = signLicenseToken(
          {
            licenseId: record.licenseId,
            productId: record.productId,
            tier: record.tier,
            issuedAt: record.issuedAt,
            expiresAt: record.expiresAt,
            leaseExpiresAt,
            planScope: record.planScope,
            accountId: record.accountId || undefined,
            maxDevices: record.maxDevices,
            deviceId,
            licenseeHint: record.licenseeHint || undefined,
            durationYears: record.durationYears > 0 ? Math.floor(record.durationYears) : undefined,
            cumulativeYears: record.cumulativeYears > 0 ? Math.floor(record.cumulativeYears) : undefined,
            autoUpgradedToLifetime: record.autoUpgradedToLifetime === true ? true : undefined,
          },
          keypair.privateKey
        );

        return {
          statusCode: 200,
          body: {
            ok: true,
            activated: true,
            stacked: false,
            durationYears: Number(record.durationYears || 0),
            cumulativeYears: Number(record.cumulativeYears || 0),
            autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
            firstActivatedAt: Number(record.firstActivatedAt || 0),
            licenseId: record.licenseId,
            productId: record.productId,
            tier: record.tier,
            planScope: record.planScope,
            issuedAt: record.issuedAt,
            expiresAt: record.expiresAt,
            leaseExpiresAt,
            activeDeviceCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
            licenseToken: signedToken,
            token: signedToken,
            offlineToken: signedToken,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/deactivate
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/deactivate') {
      const deviceId = String(body.deviceId || '').trim();
      const rawCode = String(body.licenseCode ?? body.licenseKey ?? body.code ?? '').trim();
      const rawToken = String(body.licenseToken ?? body.token ?? '').trim();
      const rawLicenseId = String(body.licenseId || '').trim();
      const isAdmin =
        isStaticAdminRequest(req) ||
        (Boolean(rawLicenseId && !rawCode && !rawToken) ? (await verifyAdminRequest(req)).ok : false);

      if (!deviceId) {
        sendJson(req, res, 400, { ok: false, errorCode: 'INVALID_REQUEST', error: 'deviceId 为必填项' });
        return;
      }

      // FWPT Unified Suite Pass (FWP- code or suite-signed PINSHOT1 token) deactivation bridge
      const preTokCand =
        rawToken && rawToken.startsWith(`${LICENSE_PREFIX}.`)
          ? rawToken
          : rawCode && rawCode.startsWith(`${LICENSE_PREFIX}.`)
            ? rawCode
            : '';
      let suiteDeactPayload = null;
      if (isFwptSuiteCode(rawCode)) {
        suiteDeactPayload = { appKey: 'pinshot', licenseCode: rawCode.toUpperCase(), deviceId };
      } else if (preTokCand) {
        const preVer = verifyLicenseToken(preTokCand, keypair.publicKey, {
          deviceId,
          nowMs: nowFn(),
          ignoreLeaseExpiry: true,
        });
        if (isFwptSuitePayload(preVer.payload)) {
          const boundDev = String(preVer.payload?.deviceId || '').trim();
          if ((!preVer.valid && preVer.errorCode !== 'LICENSE_EXPIRED') || (boundDev && boundDev !== deviceId)) {
            sendJson(req, res, 401, {
              ok: false,
              errorCode: preVer.errorCode || 'INVALID_TOKEN',
              error: preVer.reason || '全家桶授权校验未通过，无法解绑设备',
            });
            return;
          }
          suiteDeactPayload = { appKey: 'pinshot', licenseId: preVer.payload.licenseId, deviceId };
        }
      }
      if (suiteDeactPayload) {
        const suiteDeact = await callFwptInquiry('/api/v1/inquiry/license/deactivate', suiteDeactPayload);
        if (!suiteDeact.ok) {
          sendJson(req, res, suiteDeact.networkError ? 503 : 404, {
            ok: false,
            errorCode: suiteDeact.networkError ? 'SUITE_SERVICE_UNAVAILABLE' : 'LICENSE_NOT_FOUND',
            error: suiteDeact.message || '解绑全家桶通票设备失败',
          });
          return;
        }
        sendJson(req, res, 200, {
          ok: true,
          deactivated: true,
          removed: Boolean(suiteDeact.data?.removed),
          isSuitePass: true,
          licenseId: String(suiteDeact.data?.licenseId || suiteDeactPayload.licenseId || ''),
          activeDeviceCount: Number(suiteDeact.data?.activeDevices || 0),
        });
        return;
      }

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        let record = null;
        const tokenCandidate =
          rawToken && rawToken.startsWith(`${LICENSE_PREFIX}.`)
            ? rawToken
            : rawCode && rawCode.startsWith(`${LICENSE_PREFIX}.`)
              ? rawCode
              : '';

        if (tokenCandidate) {
          const verified = verifyLicenseToken(tokenCandidate, keypair.publicKey, {
            deviceId,
            nowMs,
            ignoreLeaseExpiry: true,
          });
          const tokenBoundDevice = String(verified.payload?.deviceId || '').trim();
          if (
            (!verified.valid && verified.errorCode !== 'LICENSE_EXPIRED') ||
            (tokenBoundDevice && tokenBoundDevice !== deviceId)
          ) {
            return {
              statusCode: 401,
              body: {
                ok: false,
                errorCode: verified.errorCode || 'INVALID_TOKEN',
                error: verified.reason || '授权状态校验未通过，无法解绑设备',
              },
            };
          }
          record = store.getById(verified.payload?.licenseId);
        } else if (rawCode) {
          record = store.getByLicenseCode(rawCode);
        } else if (rawLicenseId) {
          if (!isAdmin) {
            return {
              statusCode: 401,
              body: {
                ok: false,
                errorCode: 'AUTH_REQUIRED',
                error: '仅凭 licenseId 解绑需要管理员鉴权，请提供 licenseCode 或已签发的 licenseToken',
              },
            };
          }
          record = store.getById(rawLicenseId);
        } else {
          return {
            statusCode: 400,
            body: { ok: false, errorCode: 'INVALID_REQUEST', error: '请提供 licenseCode 或已签发的 licenseToken' },
          };
        }

        // Follow merge pointer if caller deactivated using a merged licenseCode without licenseToken
        let mergeHops = 0;
        while (record && record.status === 'merged' && record.mergedIntoLicenseId && mergeHops < 5) {
          record = store.getById(record.mergedIntoLicenseId);
          mergeHops++;
        }

        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }

        if (rawCode) {
          backfillEncryptedCodeIfMissing(record, rawCode);
        }

        const devHash = sha256Hex(deviceId);
        const isBound = record.activeDevices.some((d) => d.deviceIdHash === devHash);
        if (!isBound) {
          const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
          return {
            statusCode: 200,
            body: {
              ok: true,
              deactivated: true,
              removed: false,
              licenseId: record.licenseId,
              activeDeviceCount: record.activeDevices.length,
              maxDevices: record.maxDevices,
              remainingUnbinds30d: quota.remaining30d,
              maxUnbinds30d: UNBIND_LIMIT_30D,
            },
          };
        }

        const quota = evaluateUnbindQuota(record.unbindHistory, nowMs);
        if (!isAdmin && !quota.allowed) {
          return {
            statusCode: 429,
            body: {
              ok: false,
              errorCode: 'UNBIND_RATE_LIMITED',
              error: quota.reason,
              nextAvailableAt: quota.nextAvailableAt,
              remainingUnbinds30d: quota.remaining30d,
              maxUnbinds30d: UNBIND_LIMIT_30D,
            },
          };
        }

        record.activeDevices = record.activeDevices.filter((d) => d.deviceIdHash !== devHash);
        if (!isAdmin) {
          record.unbindHistory = [...quota.prunedHistory, nowMs];
        }
        record.updatedAt = nowMs;
        store.upsert(record);

        const nextQuota = evaluateUnbindQuota(record.unbindHistory, nowMs);
        return {
          statusCode: 200,
          body: {
            ok: true,
            deactivated: true,
            removed: true,
            licenseId: record.licenseId,
            activeDeviceCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
            remainingUnbinds30d: nextQuota.remaining30d,
            maxUnbinds30d: UNBIND_LIMIT_30D,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/revoke (Admin Auth protected — refund / chargeback)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/revoke') {
      if (!(await requireAdminAuth(req, res))) return;

      const rawCode = String(body.licenseCode ?? body.licenseKey ?? '').trim();
      const rawLicenseId = String(body.licenseId || '').trim();
      const reason = String(body.reason || 'refund_revoked').trim().slice(0, 128);

      const result = await serializeMutation(() => {
        const nowMs = nowFn();
        let record = null;
        if (rawLicenseId) {
          record = store.getById(rawLicenseId);
        } else if (rawCode) {
          record = store.getByLicenseCode(rawCode);
        } else {
          return {
            statusCode: 400,
            body: { ok: false, errorCode: 'INVALID_REQUEST', error: '请提供 licenseId 或 licenseCode' },
          };
        }

        // Follow merge pointer if caller deactivated using a merged licenseCode without licenseToken
        let mergeHops = 0;
        while (record && record.status === 'merged' && record.mergedIntoLicenseId && mergeHops < 5) {
          record = store.getById(record.mergedIntoLicenseId);
          mergeHops++;
        }

        if (!record) {
          return {
            statusCode: 404,
            body: { ok: false, errorCode: 'LICENSE_NOT_FOUND', error: '未找到对应的授权记录' },
          };
        }

        record.status = 'revoked';
        record.revokedAt = nowMs;
        record.revokedReason = reason || 'refund_revoked';
        record.activeDevices = [];
        record.updatedAt = nowMs;
        store.upsert(record);

        return {
          statusCode: 200,
          body: {
            ok: true,
            revoked: true,
            licenseId: record.licenseId,
            status: record.status,
            revokedAt: record.revokedAt,
            revokedReason: record.revokedReason,
          },
        };
      });
      sendJson(req, res, result.statusCode, result.body);
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/verify (Online signature + lease + revocation + expiry check)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/verify') {
      const nowMs = nowFn();
      const rawToken = String(body.licenseToken ?? body.token ?? '').trim();
      const rawCode = String(body.licenseCode ?? body.licenseKey ?? '').trim();
      const deviceId = String(body.deviceId || '').trim();

      const candidateToken = rawToken || (rawCode.startsWith(`${LICENSE_PREFIX}.`) ? rawCode : '');

      if (candidateToken) {
        const verified = verifyLicenseToken(candidateToken, keypair.publicKey, { deviceId, nowMs });
        if (!verified.valid) {
          sendJson(req, res, 200, {
            ok: true,
            valid: false,
            verifiedBySignature:
              verified.errorCode === 'LICENSE_EXPIRED' ||
              verified.errorCode === 'LEASE_EXPIRED' ||
              verified.errorCode === 'DEVICE_MISMATCH',
            revoked: false,
            expired: verified.errorCode === 'LICENSE_EXPIRED' || verified.errorCode === 'LEASE_EXPIRED',
            errorCode: verified.errorCode,
            reason: verified.reason,
          });
          return;
        }

        const payload = verified.payload;
        const record = store.getById(payload.licenseId);
        if (record) {
          if (record.status === 'revoked') {
            sendJson(req, res, 200, {
              ok: true,
              valid: false,
              verifiedBySignature: true,
              revoked: true,
              expired: false,
              errorCode: 'LICENSE_REVOKED',
              reason: record.revokedReason || '该授权已退款撤销',
              licenseId: record.licenseId,
              tier: record.tier,
              expiresAt: record.expiresAt,
            });
            return;
          }
          if (record.status === 'merged') {
            sendJson(req, res, 200, {
              ok: true,
              valid: false,
              verifiedBySignature: true,
              revoked: false,
              expired: false,
              merged: true,
              status: 'merged',
              errorCode: 'LICENSE_MERGED',
              reason: '该授权已合并累加至主授权，请联网同步刷新最新授权',
              licenseId: record.licenseId,
              mergedIntoLicenseId: record.mergedIntoLicenseId || '',
              tier: record.tier,
            });
            return;
          }
          if (record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt)) {
            sendJson(req, res, 200, {
              ok: true,
              valid: false,
              verifiedBySignature: true,
              revoked: false,
              expired: true,
              errorCode: 'LICENSE_EXPIRED',
              reason: '按年订阅授权已过期',
              licenseId: record.licenseId,
              tier: record.tier,
              expiresAt: record.expiresAt,
            });
            return;
          }
          if (deviceId) {
            const devHash = sha256Hex(deviceId);
            const isBound = record.activeDevices.some((d) => d.deviceIdHash === devHash);
            if (!isBound) {
              sendJson(req, res, 200, {
                ok: true,
                valid: false,
                verifiedBySignature: true,
                revoked: false,
                expired: false,
                deviceBound: false,
                errorCode: 'DEVICE_NOT_BOUND',
                reason: '当前设备已解绑或未激活该授权',
                licenseId: record.licenseId,
                tier: record.tier,
                expiresAt: record.expiresAt,
              });
              return;
            }
          }
        }

        sendJson(req, res, 200, {
          ok: true,
          valid: true,
          status: record ? computeEffectiveStatus(record, nowMs) : 'active',
          verifiedBySignature: true,
          revoked: false,
          expired: false,
          deviceBound: Boolean(deviceId ? record?.activeDevices.some((d) => d.deviceIdHash === sha256Hex(deviceId)) : true),
          licenseId: payload.licenseId,
          productId: payload.productId,
          tier: payload.tier,
          planScope: payload.planScope || record?.planScope || 'desktop',
          durationYears: Number(payload.durationYears ?? record?.durationYears ?? 0),
          cumulativeYears: Number(payload.cumulativeYears ?? record?.cumulativeYears ?? 0),
          autoUpgradedToLifetime: Boolean(
            payload.autoUpgradedToLifetime ?? record?.autoUpgradedToLifetime ?? false
          ),
          issuedAt: payload.issuedAt,
          expiresAt: payload.expiresAt,
          leaseExpiresAt: Number(payload.leaseExpiresAt || 0),
          activeDeviceCount: record ? record.activeDevices.length : 0,
          maxDevices: record ? record.maxDevices : DEFAULT_MAX_DEVICES,
        });
        return;
      }

      if (!rawCode) {
        sendJson(req, res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: '请提供 licenseToken 或 licenseCode',
        });
        return;
      }

      const record = store.getByLicenseCode(rawCode);
      if (record) {
        backfillEncryptedCodeIfMissing(record, rawCode);
      }
      if (!record) {
        sendJson(req, res, 200, {
          ok: true,
          valid: false,
          revoked: false,
          expired: false,
          errorCode: 'LICENSE_NOT_FOUND',
          reason: '授权码不存在',
        });
        return;
      }

      if (record.status === 'revoked') {
        sendJson(req, res, 200, {
          ok: true,
          valid: false,
          revoked: true,
          expired: false,
          status: 'revoked',
          errorCode: 'LICENSE_REVOKED',
          reason: record.revokedReason || '该授权已退款撤销',
          licenseId: record.licenseId,
          tier: record.tier,
        });
        return;
      }

      if (record.status === 'merged') {
        sendJson(req, res, 200, {
          ok: true,
          valid: false,
          revoked: false,
          expired: false,
          merged: true,
          status: 'merged',
          errorCode: 'LICENSE_MERGED',
          reason: '该激活码已合并累加至主授权，无需重复使用',
          licenseId: record.licenseId,
          mergedIntoLicenseId: record.mergedIntoLicenseId || '',
          tier: record.tier,
        });
        return;
      }

      if (isUnactivatedYearlyRecord(record)) {
        sendJson(req, res, 200, {
          ok: true,
          valid: true,
          unactivated: true,
          status: 'unactivated',
          revoked: false,
          expired: false,
          deviceBound: false,
          reason: '该激活码尚未首次激活，有效期将自首次激活时起算',
          licenseId: record.licenseId,
          productId: record.productId,
          tier: record.tier,
          planScope: record.planScope || 'desktop',
          durationYears: Number(record.durationYears || 0),
          durationDays: Number(record.durationDays || 0),
          cumulativeYears: Number(record.cumulativeYears || 0),
          autoUpgradedToLifetime: false,
          startOnFirstActivation: true,
          issuedAt: record.issuedAt,
          expiresAt: 0,
          activeDeviceCount: 0,
          maxDevices: record.maxDevices,
        });
        return;
      }

      const expired = record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt);
      if (expired) {
        sendJson(req, res, 200, {
          ok: true,
          valid: false,
          revoked: false,
          expired: true,
          status: 'expired',
          errorCode: 'LICENSE_EXPIRED',
          reason: '按年订阅授权已过期',
          licenseId: record.licenseId,
          tier: record.tier,
          expiresAt: record.expiresAt,
        });
        return;
      }

      let deviceBound = true;
      if (deviceId) {
        const devHash = sha256Hex(deviceId);
        deviceBound = record.activeDevices.some((d) => d.deviceIdHash === devHash);
      }

      sendJson(req, res, 200, {
        ok: true,
        valid: deviceBound,
        status: computeEffectiveStatus(record, nowMs),
        revoked: false,
        expired: false,
        deviceBound,
        errorCode: deviceBound ? undefined : 'DEVICE_NOT_BOUND',
        reason: deviceBound ? undefined : '当前设备尚未绑定该授权码',
        licenseId: record.licenseId,
        productId: record.productId,
        tier: record.tier,
        planScope: record.planScope || 'desktop',
        durationYears: Number(record.durationYears || 0),
        durationDays: Number(record.durationDays || 0),
        cumulativeYears: Number(record.cumulativeYears || 0),
        autoUpgradedToLifetime: Boolean(record.autoUpgradedToLifetime),
        issuedAt: record.issuedAt,
        expiresAt: record.expiresAt,
        activeDeviceCount: record.activeDevices.length,
        maxDevices: record.maxDevices,
      });
    }
  }

  const server = http.createServer((req, res) => {
    handleRequest(req, res).catch(() => {
      if (!res.headersSent) {
        sendJson(req, res, 500, {
          ok: false,
          errorCode: 'INTERNAL_ERROR',
          error: '服务内部异常',
        });
      }
    });
  });

  server.requestTimeout = 15_000;
  server.headersTimeout = 10_000;
  // Heartbeat bookkeeping is written lazily; make sure it reaches disk when the server stops.
  server.on('close', () => store.flushPending());

  return {
    server,
    store,
    shareStore,
    vaultStore,
    publicKey: keypair.publicKey,
    publicKeyRaw: keypair.publicKeyRaw,
    publicKeyHex: keypair.publicKeyHex,
    publicKeyBase64: keypair.publicKeyBase64,
  };
}

function runCli() {
  if (process.argv.includes('--keygen')) {
    const kp = generateEd25519Keypair();
    const out = [
      '# PinShot Desktop Ed25519 Signing Keypair (KEEP PRIVATE KEY SECRET)',
      kp.privateKeyPem.trim(),
      '',
      `PUBLIC_KEY_HEX=${kp.publicKeyHex}`,
      `PUBLIC_KEY_BASE64=${kp.publicKeyBase64}`,
      '',
      '// Paste into crates/pinshot-core/src/license.rs:',
      formatRustPublicKeyArray(kp.publicKeyRaw),
      '',
    ].join('\n');
    process.stdout.write(out);
    return;
  }

  const host = process.env.HOST || '127.0.0.1';
  const port = Number(process.env.PORT || 8788);
  const isProd = process.env.NODE_ENV === 'production';
  const storePath = process.env.PINSHOT_LICENSE_STORE_PATH || path.join(__dirname, 'data', 'licenses.json');
  const adminToken = process.env.PINSHOT_ADMIN_TOKEN || '';
  const paymentWebhookSecret = process.env.PINSHOT_PAYMENT_WEBHOOK_SECRET || '';

  const keyOpts = {
    privateKeyPem: process.env.PINSHOT_ED25519_PRIVATE_KEY_PEM || undefined,
    privateKeyPath: process.env.PINSHOT_ED25519_PRIVATE_KEY_PATH || undefined,
    seedHex: process.env.PINSHOT_ED25519_SEED_HEX || undefined,
    seedB64: process.env.PINSHOT_ED25519_SEED_B64 || undefined,
    allowEphemeralKey: !isProd,
    adminToken,
    paymentWebhookSecret,
    storePath,
  };

  if (isProd && !adminToken) {
    console.error('[pinshot-license-server] ERROR: PINSHOT_ADMIN_TOKEN must be set when NODE_ENV=production');
    process.exit(1);
  }

  const usingEphemeral =
    !keyOpts.privateKeyPem && !keyOpts.privateKeyPath && !keyOpts.seedHex && !keyOpts.seedB64;

  const app = createLicenseServer(keyOpts);
  let shuttingDown = false;
  const shutdown = (signal) => {
    if (shuttingDown) return;
    shuttingDown = true;
    console.log(`[pinshot-license-server] ${signal} received, flushing ledger and closing`);
    try {
      app.store.flushPending();
    } catch (err) {
      console.error('[pinshot-license-server] ledger flush on shutdown failed:', err?.message || err);
    }
    app.server.close(() => process.exit(0));
    setTimeout(() => process.exit(0), 5000).unref();
  };
  process.on('SIGTERM', () => shutdown('SIGTERM'));
  process.on('SIGINT', () => shutdown('SIGINT'));
  app.server.listen(port, host, () => {
    console.log(
      `[pinshot-license-server] v${SERVER_VERSION} listening on http://${host}:${port} (records=${app.store.size()}, orders=${app.store.orderCount()}, pubkey=${app.publicKeyHex.slice(0, 16)}...)`
    );
    if (usingEphemeral) {
      console.warn(
        '[pinshot-license-server] WARN: running with ephemeral Ed25519 keypair; set PINSHOT_ED25519_PRIVATE_KEY_PEM or run --keygen for production.'
      );
    }
  });
}

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  runCli();
}
