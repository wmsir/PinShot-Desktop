#!/usr/bin/env node
/**
 * 瞬贴 PinShot Desktop — Production Ed25519 License Server (Zero Dependencies, Node.js >= 20)
 *
 * Cryptographically matches `crates/pinshot-core/src/license.rs` byte-for-byte:
 *   Token format:  PINSHOT1.<base64url(payload_json)>.<base64url(64_byte_ed25519_sig)>
 *   Signing input: UTF-8 bytes of "PINSHOT1." + base64url(payload_json)
 *
 * Endpoints:
 *   GET  /healthz                    - Service liveness, public key & ledger count
 *   POST /api/v1/license/issue       - (Admin Bearer) Mint ProLifetime / ProYearly license code (default maxDevices=3)
 *   POST /api/v1/license/activate    - Bind deviceId (max 3 devices), return signed offline PINSHOT1 token
 *   POST /api/v1/license/deactivate  - Unbind a device cleanly for machine transfer
 *   POST /api/v1/license/revoke      - (Admin Bearer) Refund / chargeback revocation
 *   POST /api/v1/license/verify      - Online Ed25519 signature + revocation / expiry / device-binding check
 *
 * CLI utility:
 *   node server/license_server.mjs --keygen
 *
 * Environment variables:
 *   HOST                            - Bind address (default: 127.0.0.1)
 *   PORT                            - Listening port (default: 8788)
 *   PINSHOT_ADMIN_TOKEN             - Required admin Bearer token for /issue and /revoke
 *   PINSHOT_ED25519_PRIVATE_KEY_PEM - Ed25519 PKCS#8 PEM private key (supports escaped \n)
 *   PINSHOT_ED25519_PRIVATE_KEY_PATH- Path to Ed25519 PKCS#8 PEM private key file
 *   PINSHOT_ED25519_SEED_HEX        - Alternative 64-char hex raw 32-byte Ed25519 seed
 *   PINSHOT_ED25519_SEED_B64        - Alternative Base64/Base64URL raw 32-byte Ed25519 seed
 *   PINSHOT_LICENSE_STORE_PATH      - Atomic JSON ledger file path (default: ./data/licenses.json)
 *   PINSHOT_TRUST_PROXY             - Set to "1" when behind HTTPS reverse proxy (Nginx/Caddy)
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

export const SERVER_VERSION = '1.0.4';
export const LICENSE_PREFIX = 'PINSHOT1';
export const PRODUCT_ID_LIFETIME = 'cn.fwpt.pinshot.pro.lifetime';
export const PRODUCT_ID_YEARLY = 'cn.fwpt.pinshot.pro.yearly';
export const DEFAULT_MAX_DEVICES = 3;
export const MAX_DEVICES_CAP = 50;
export const MAX_BODY_BYTES = 128 * 1024;
export const MS_PER_DAY = 24 * 60 * 60 * 1000;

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

export function productIdForTier(tier) {
  const norm = normalizeTier(tier);
  if (norm === 'pro_lifetime') return PRODUCT_ID_LIFETIME;
  if (norm === 'pro_yearly') return PRODUCT_ID_YEARLY;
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
  const productId = String(payload?.productId || productIdForTier(tier)).trim();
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
  if (payload?.deviceId && String(payload.deviceId).trim()) {
    canonical.deviceId = String(payload.deviceId).trim();
  }
  if (payload?.licenseeHint && String(payload.licenseeHint).trim()) {
    canonical.licenseeHint = String(payload.licenseeHint).trim();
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
export function verifyLicenseToken(token, publicKey, { deviceId = '', nowMs = Date.now() } = {}) {
  const trimmed = String(token || '').trim();
  const parts = trimmed.split('.');
  if (parts.length !== 3 || parts[0] !== LICENSE_PREFIX) {
    return { valid: false, errorCode: 'INVALID_FORMAT', reason: '授权码格式无效（需以 PINSHOT1. 开头）' };
  }

  const [, payloadB64, sigB64] = parts;
  if (!payloadB64 || !sigB64 || !BASE64URL_RE.test(payloadB64) || !BASE64URL_RE.test(sigB64)) {
    return { valid: false, errorCode: 'INVALID_ENCODING', reason: '授权码 Base64URL 编码无效' };
  }

  let sigBytes;
  try {
    sigBytes = Buffer.from(sigB64, 'base64url');
  } catch {
    return { valid: false, errorCode: 'INVALID_SIGNATURE', reason: '授权签名 Base64 解码失败' };
  }
  if (sigBytes.length !== 64) {
    return { valid: false, errorCode: 'INVALID_SIGNATURE_LENGTH', reason: 'Ed25519 签名长度无效（需为 64 字节）' };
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
    return { valid: false, errorCode: 'SIGNATURE_MISMATCH', reason: '授权码数字签名核验失败' };
  }

  let payload;
  try {
    const payloadJson = Buffer.from(payloadB64, 'base64url').toString('utf8');
    payload = JSON.parse(payloadJson);
  } catch {
    return { valid: false, errorCode: 'INVALID_PAYLOAD_JSON', reason: '授权载荷 JSON 解析失败' };
  }

  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
    return { valid: false, errorCode: 'INVALID_PAYLOAD', reason: '授权载荷格式无效' };
  }
  if (!String(payload.licenseId || '').trim() || !String(payload.productId || '').trim()) {
    return { valid: false, errorCode: 'MISSING_FIELDS', reason: '授权载荷缺少必要标识字段' };
  }

  const boundDevice = String(payload.deviceId || '').trim();
  const reqDevice = String(deviceId || '').trim();
  if (boundDevice && reqDevice && boundDevice !== reqDevice) {
    return { valid: false, errorCode: 'DEVICE_MISMATCH', reason: '该授权码已绑定至其他设备', payload };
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
    return { valid: false, errorCode: 'UNSUPPORTED_TIER', reason: '授权等级不支持作为付费凭证' };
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

function extractAdminToken(req) {
  const auth = String(req.headers.authorization || '').trim();
  if (auth.toLowerCase().startsWith('bearer ')) {
    return auth.slice(7).trim();
  }
  const headerToken = req.headers['x-admin-token'];
  if (typeof headerToken === 'string' && headerToken.trim()) {
    return headerToken.trim();
  }
  return '';
}

/**
 * Atomic JSON file ledger for desktop licenses.
 * Never writes raw plaintext license codes, raw device IDs, or admin secrets to disk.
 */
export class LicenseLedgerStore {
  constructor(storePath) {
    this.storePath = path.resolve(storePath);
    this.records = new Map(); // licenseId -> record
    this.codeHashIndex = new Map(); // codeHash -> licenseId
    this.load();
  }

  load() {
    this.records.clear();
    this.codeHashIndex.clear();
    if (!fs.existsSync(this.storePath)) {
      return;
    }
    const raw = fs.readFileSync(this.storePath, 'utf8').trim();
    if (!raw) return;
    const parsed = JSON.parse(raw);
    const list = Array.isArray(parsed?.records) ? parsed.records : [];
    for (const rec of list) {
      if (!rec || typeof rec !== 'object' || !rec.licenseId) continue;
      const normalized = {
        licenseId: String(rec.licenseId),
        codeHash: String(rec.codeHash || ''),
        codeMasked: String(rec.codeMasked || '****'),
        productId: String(rec.productId || PRODUCT_ID_LIFETIME),
        tier: normalizeTier(rec.tier) || 'pro_lifetime',
        issuedAt: Number(rec.issuedAt || 0),
        expiresAt: Number(rec.expiresAt || 0),
        maxDevices: Math.max(1, Math.min(MAX_DEVICES_CAP, Math.trunc(Number(rec.maxDevices || DEFAULT_MAX_DEVICES)))),
        activeDevices: Array.isArray(rec.activeDevices)
          ? rec.activeDevices
              .filter((d) => d && typeof d.deviceIdHash === 'string' && d.deviceIdHash.length === 64)
              .map((d) => ({
                deviceIdHash: d.deviceIdHash,
                deviceIdMasked: String(d.deviceIdMasked || '****'),
                deviceLabel: String(d.deviceLabel || '').slice(0, 64),
                activatedAt: Number(d.activatedAt || 0),
                lastSeenAt: Number(d.lastSeenAt || d.activatedAt || 0),
              }))
          : [],
        status: rec.status === 'revoked' ? 'revoked' : 'active',
        revokedAt: Number(rec.revokedAt || 0),
        revokedReason: String(rec.revokedReason || ''),
        licenseeHint: String(rec.licenseeHint || ''),
        orderRefMasked: String(rec.orderRefMasked || ''),
        updatedAt: Number(rec.updatedAt || rec.issuedAt || 0),
      };
      this.records.set(normalized.licenseId, normalized);
      if (normalized.codeHash) {
        this.codeHashIndex.set(normalized.codeHash, normalized.licenseId);
      }
    }
  }

  saveAtomic() {
    const dir = path.dirname(this.storePath);
    fs.mkdirSync(dir, { recursive: true });
    const payload = {
      schemaVersion: 1,
      serverVersion: SERVER_VERSION,
      updatedAt: Date.now(),
      records: Array.from(this.records.values()),
    };
    const serialized = `${JSON.stringify(payload, null, 2)}\n`;
    const tmpPath = `${this.storePath}.${process.pid}.${crypto.randomBytes(6).toString('hex')}.tmp`;
    fs.writeFileSync(tmpPath, serialized, { encoding: 'utf8', mode: 0o600 });
    try {
      fs.renameSync(tmpPath, this.storePath);
    } catch (err) {
      // Windows antivirus / lock fallback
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
  }

  size() {
    return this.records.size;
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

  upsert(record) {
    this.records.set(record.licenseId, record);
    if (record.codeHash) {
      this.codeHashIndex.set(record.codeHash, record.licenseId);
    }
    this.saveAtomic();
    return record;
  }
}

function sendJson(res, statusCode, body) {
  const payload = JSON.stringify(body);
  res.writeHead(statusCode, {
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Length': Buffer.byteLength(payload, 'utf8'),
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
  });
  res.end(payload);
}

function readJsonBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    let settled = false;

    req.on('data', (chunk) => {
      if (settled) return;
      total += chunk.length;
      if (total > MAX_BODY_BYTES) {
        settled = true;
        const err = new Error('Request body too large');
        err.statusCode = 413;
        err.errorCode = 'PAYLOAD_TOO_LARGE';
        reject(err);
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });

    req.on('end', () => {
      if (settled) return;
      settled = true;
      const raw = Buffer.concat(chunks).toString('utf8').trim();
      if (!raw) {
        resolve({});
        return;
      }
      try {
        const parsed = JSON.parse(raw);
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
          const err = new Error('JSON body must be an object');
          err.statusCode = 400;
          err.errorCode = 'INVALID_JSON';
          reject(err);
          return;
        }
        resolve(parsed);
      } catch {
        const err = new Error('Invalid JSON request body');
        err.statusCode = 400;
        err.errorCode = 'INVALID_JSON';
        reject(err);
      }
    });

    req.on('error', (err) => {
      if (settled) return;
      settled = true;
      reject(err);
    });
  });
}

/**
 * Creates a configured PinShot Desktop Ed25519 license HTTP server instance.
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
  const storePath = options.storePath || path.join(__dirname, 'data', 'licenses.json');
  const store = new LicenseLedgerStore(storePath);

  function requireAdmin(req, res) {
    if (!adminToken) {
      sendJson(res, 503, {
        ok: false,
        errorCode: 'ADMIN_NOT_CONFIGURED',
        error: '服务端未配置 PINSHOT_ADMIN_TOKEN，管理接口已安全关闭',
      });
      return false;
    }
    const provided = extractAdminToken(req);
    if (!timingSafeTokenMatch(provided, adminToken)) {
      sendJson(res, 401, {
        ok: false,
        errorCode: 'UNAUTHORIZED',
        error: '管理员凭据无效或缺失',
      });
      return false;
    }
    return true;
  }

  async function handleRequest(req, res) {
    const parsedUrl = new URL(req.url || '/', 'http://127.0.0.1');
    const pathname = parsedUrl.pathname;
    const method = (req.method || 'GET').toUpperCase();

    if (pathname === '/healthz') {
      if (method !== 'GET') {
        sendJson(res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 GET' });
        return;
      }
      sendJson(res, 200, {
        ok: true,
        service: 'pinshot-desktop-license-server',
        version: SERVER_VERSION,
        publicKeyHex: keypair.publicKeyHex,
        publicKeyBase64: keypair.publicKeyBase64,
        recordCount: store.size(),
        uptimeSec: Math.max(0, Math.floor((nowFn() - startedAt) / 1000)),
      });
      return;
    }

    const postRoutes = new Set([
      '/api/v1/license/issue',
      '/api/v1/license/activate',
      '/api/v1/license/deactivate',
      '/api/v1/license/revoke',
      '/api/v1/license/verify',
    ]);
    if (!postRoutes.has(pathname)) {
      sendJson(res, 404, { ok: false, errorCode: 'NOT_FOUND', error: '接口不存在' });
      return;
    }
    if (method !== 'POST') {
      sendJson(res, 405, { ok: false, errorCode: 'METHOD_NOT_ALLOWED', error: '仅支持 POST' });
      return;
    }

    let body;
    try {
      body = await readJsonBody(req);
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        ok: false,
        errorCode: err.errorCode || 'INVALID_JSON',
        error: err.message || '请求体解析失败',
      });
      return;
    }

    const nowMs = nowFn();

    // ------------------------------------------------------------------------
    // POST /api/v1/license/issue (Admin Bearer protected)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/issue') {
      if (!requireAdmin(req, res)) return;

      const tier = normalizeTier(body.tier);
      if (!tier) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_TIER',
          error: 'tier 必须为 pro_lifetime（ProLifetime）或 pro_yearly（ProYearly）',
        });
        return;
      }

      const maxDevicesRaw = body.maxDevices === undefined ? DEFAULT_MAX_DEVICES : Number(body.maxDevices);
      if (!Number.isInteger(maxDevicesRaw) || maxDevicesRaw < 1 || maxDevicesRaw > MAX_DEVICES_CAP) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_MAX_DEVICES',
          error: `maxDevices 必须为 1..=${MAX_DEVICES_CAP} 的整数`,
        });
        return;
      }

      let expiresAt = 0;
      if (tier === 'pro_yearly') {
        if (body.expiresAt !== undefined && body.expiresAt !== null && body.expiresAt !== '') {
          expiresAt = Math.trunc(Number(body.expiresAt));
        } else if (body.durationDays !== undefined) {
          const days = Number(body.durationDays);
          if (!Number.isFinite(days) || days <= 0 || days > 3650) {
            sendJson(res, 400, {
              ok: false,
              errorCode: 'INVALID_DURATION',
              error: 'durationDays 必须在 1..=3650 之间',
            });
            return;
          }
          expiresAt = nowMs + Math.trunc(days * MS_PER_DAY);
        }
        if (!Number.isSafeInteger(expiresAt) || expiresAt <= nowMs) {
          sendJson(res, 400, {
            ok: false,
            errorCode: 'MISSING_YEARLY_EXPIRY',
            error: '按年订阅授权必须提供大于当前时间的 expiresAt（毫秒时间戳）或 durationDays',
          });
          return;
        }
      }

      const licenseId = String(body.licenseId || '').trim() || generateLicenseId(nowMs);
      if (store.getById(licenseId)) {
        sendJson(res, 409, {
          ok: false,
          errorCode: 'DUPLICATE_LICENSE_ID',
          error: 'licenseId 已存在',
        });
        return;
      }

      const rawCode = String(body.licenseCode || '').trim() || generateLicenseCode();
      const normCode = normalizeLicenseCode(rawCode);
      if (normCode.length < 8) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_LICENSE_CODE',
          error: 'licenseCode 长度不得少于 8 位',
        });
        return;
      }
      if (store.getByLicenseCode(normCode)) {
        sendJson(res, 409, {
          ok: false,
          errorCode: 'DUPLICATE_LICENSE_CODE',
          error: 'licenseCode 已存在',
        });
        return;
      }

      const productId = productIdForTier(tier);
      const licenseeHint = String(body.licenseeHint || '').trim().slice(0, 64);
      const orderRefMasked = body.orderRef ? maskSensitiveId(body.orderRef) : '';

      const record = {
        licenseId,
        codeHash: sha256Hex(normCode),
        codeMasked: maskSensitiveId(normCode),
        productId,
        tier,
        issuedAt: nowMs,
        expiresAt,
        maxDevices: maxDevicesRaw,
        activeDevices: [],
        status: 'active',
        revokedAt: 0,
        revokedReason: '',
        licenseeHint,
        orderRefMasked,
        updatedAt: nowMs,
      };
      store.upsert(record);

      // Optional unbound offline token (for offline-only delivery when desired)
      const offlineToken = signLicenseToken(
        {
          licenseId,
          productId,
          tier,
          issuedAt: nowMs,
          expiresAt,
          licenseeHint: licenseeHint || undefined,
        },
        keypair.privateKey
      );

      sendJson(res, 201, {
        ok: true,
        licenseId,
        licenseCode: normCode,
        productId,
        tier,
        issuedAt: nowMs,
        expiresAt,
        maxDevices: maxDevicesRaw,
        offlineToken,
        publicKeyHex: keypair.publicKeyHex,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/activate
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/activate') {
      const rawCode = String(body.licenseCode ?? body.licenseKey ?? body.code ?? '').trim();
      const deviceId = String(body.deviceId || '').trim();
      const deviceLabel = String(body.deviceLabel || '').trim().slice(0, 64);

      if (!rawCode || !deviceId) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'licenseCode 与 deviceId 均为必填项',
        });
        return;
      }

      const record = store.getByLicenseCode(rawCode);
      if (!record) {
        sendJson(res, 404, {
          ok: false,
          errorCode: 'LICENSE_NOT_FOUND',
          error: '授权码不存在或输入有误',
        });
        return;
      }

      if (record.status === 'revoked') {
        sendJson(res, 403, {
          ok: false,
          errorCode: 'LICENSE_REVOKED',
          error: '该授权码已因退款或合规原因撤销',
          licenseId: record.licenseId,
        });
        return;
      }

      if (record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt)) {
        sendJson(res, 403, {
          ok: false,
          errorCode: 'LICENSE_EXPIRED',
          error: '该按年订阅授权已过期，请续费后再激活',
          licenseId: record.licenseId,
          expiresAt: record.expiresAt,
        });
        return;
      }

      const devHash = sha256Hex(deviceId);
      const existing = record.activeDevices.find((d) => d.deviceIdHash === devHash);
      if (existing) {
        existing.lastSeenAt = nowMs;
        if (deviceLabel) existing.deviceLabel = deviceLabel;
      } else {
        if (record.activeDevices.length >= record.maxDevices) {
          sendJson(res, 409, {
            ok: false,
            errorCode: 'DEVICE_LIMIT_REACHED',
            error: `该授权码已达到最大激活设备数上限（${record.maxDevices} 台），请先在旧设备解绑后再激活`,
            licenseId: record.licenseId,
            activeDeviceCount: record.activeDevices.length,
            maxDevices: record.maxDevices,
          });
          return;
        }
        record.activeDevices.push({
          deviceIdHash: devHash,
          deviceIdMasked: maskSensitiveId(deviceId),
          deviceLabel,
          activatedAt: nowMs,
          lastSeenAt: nowMs,
        });
      }

      record.updatedAt = nowMs;
      store.upsert(record);

      const signedToken = signLicenseToken(
        {
          licenseId: record.licenseId,
          productId: record.productId,
          tier: record.tier,
          issuedAt: record.issuedAt,
          expiresAt: record.expiresAt,
          deviceId,
          licenseeHint: record.licenseeHint || undefined,
        },
        keypair.privateKey
      );

      sendJson(res, 200, {
        ok: true,
        activated: true,
        licenseId: record.licenseId,
        productId: record.productId,
        tier: record.tier,
        issuedAt: record.issuedAt,
        expiresAt: record.expiresAt,
        activeDeviceCount: record.activeDevices.length,
        maxDevices: record.maxDevices,
        licenseToken: signedToken,
        token: signedToken,
        offlineToken: signedToken,
      });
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

      if (!deviceId) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: 'deviceId 为必填项',
        });
        return;
      }

      let record = null;
      const isAdmin = Boolean(adminToken && timingSafeTokenMatch(extractAdminToken(req), adminToken));

      const tokenCandidate =
        rawToken && rawToken.startsWith(`${LICENSE_PREFIX}.`)
          ? rawToken
          : rawCode && rawCode.startsWith(`${LICENSE_PREFIX}.`)
            ? rawCode
            : '';

      if (tokenCandidate) {
        const verified = verifyLicenseToken(tokenCandidate, keypair.publicKey, { deviceId, nowMs });
        const tokenBoundDevice = String(verified.payload?.deviceId || '').trim();
        if (
          (!verified.valid && verified.errorCode !== 'LICENSE_EXPIRED') ||
          (tokenBoundDevice && tokenBoundDevice !== deviceId)
        ) {
          sendJson(res, 401, {
            ok: false,
            errorCode: verified.errorCode || 'INVALID_TOKEN',
            error: verified.reason || '授权令牌验签失败，无法解绑设备',
          });
          return;
        }
        record = store.getById(verified.payload?.licenseId);
      } else if (rawCode) {
        record = store.getByLicenseCode(rawCode);
      } else if (rawLicenseId) {
        if (!isAdmin) {
          sendJson(res, 401, {
            ok: false,
            errorCode: 'AUTH_REQUIRED',
            error: '仅凭 licenseId 解绑需要管理员鉴权，请提供 licenseCode 或已签发的 licenseToken',
          });
          return;
        }
        record = store.getById(rawLicenseId);
      } else {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: '请提供 licenseCode 或已签发的 licenseToken',
        });
        return;
      }

      if (!record) {
        sendJson(res, 404, {
          ok: false,
          errorCode: 'LICENSE_NOT_FOUND',
          error: '未找到对应的授权记录',
        });
        return;
      }

      const devHash = sha256Hex(deviceId);
      const before = record.activeDevices.length;
      record.activeDevices = record.activeDevices.filter((d) => d.deviceIdHash !== devHash);
      const removed = record.activeDevices.length < before;

      if (removed) {
        record.updatedAt = nowMs;
        store.upsert(record);
      }

      sendJson(res, 200, {
        ok: true,
        deactivated: true,
        removed,
        licenseId: record.licenseId,
        activeDeviceCount: record.activeDevices.length,
        maxDevices: record.maxDevices,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/revoke (Admin Bearer protected — refund / chargeback)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/revoke') {
      if (!requireAdmin(req, res)) return;

      const rawCode = String(body.licenseCode ?? body.licenseKey ?? '').trim();
      const rawLicenseId = String(body.licenseId || '').trim();
      const reason = String(body.reason || 'refund_revoked').trim().slice(0, 128);

      let record = null;
      if (rawLicenseId) {
        record = store.getById(rawLicenseId);
      } else if (rawCode) {
        record = store.getByLicenseCode(rawCode);
      } else {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: '请提供 licenseId 或 licenseCode',
        });
        return;
      }

      if (!record) {
        sendJson(res, 404, {
          ok: false,
          errorCode: 'LICENSE_NOT_FOUND',
          error: '未找到对应的授权记录',
        });
        return;
      }

      record.status = 'revoked';
      record.revokedAt = nowMs;
      record.revokedReason = reason || 'refund_revoked';
      record.activeDevices = [];
      record.updatedAt = nowMs;
      store.upsert(record);

      sendJson(res, 200, {
        ok: true,
        revoked: true,
        licenseId: record.licenseId,
        status: record.status,
        revokedAt: record.revokedAt,
        revokedReason: record.revokedReason,
      });
      return;
    }

    // ------------------------------------------------------------------------
    // POST /api/v1/license/verify (Online signature + revocation + expiry check)
    // ------------------------------------------------------------------------
    if (pathname === '/api/v1/license/verify') {
      const rawToken = String(body.licenseToken ?? body.token ?? '').trim();
      const rawCode = String(body.licenseCode ?? body.licenseKey ?? '').trim();
      const deviceId = String(body.deviceId || '').trim();

      const candidateToken = rawToken || (rawCode.startsWith(`${LICENSE_PREFIX}.`) ? rawCode : '');

      if (candidateToken) {
        const verified = verifyLicenseToken(candidateToken, keypair.publicKey, { deviceId, nowMs });
        if (!verified.valid) {
          sendJson(res, 200, {
            ok: true,
            valid: false,
            verifiedBySignature: verified.errorCode === 'LICENSE_EXPIRED' || verified.errorCode === 'DEVICE_MISMATCH',
            revoked: false,
            expired: verified.errorCode === 'LICENSE_EXPIRED',
            errorCode: verified.errorCode,
            reason: verified.reason,
          });
          return;
        }

        const payload = verified.payload;
        const record = store.getById(payload.licenseId);
        if (record) {
          if (record.status === 'revoked') {
            sendJson(res, 200, {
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
          if (record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt)) {
            sendJson(res, 200, {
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
              sendJson(res, 200, {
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

        sendJson(res, 200, {
          ok: true,
          valid: true,
          verifiedBySignature: true,
          revoked: false,
          expired: false,
          deviceBound: Boolean(deviceId ? record?.activeDevices.some((d) => d.deviceIdHash === sha256Hex(deviceId)) : true),
          licenseId: payload.licenseId,
          productId: payload.productId,
          tier: payload.tier,
          issuedAt: payload.issuedAt,
          expiresAt: payload.expiresAt,
          activeDeviceCount: record ? record.activeDevices.length : 0,
          maxDevices: record ? record.maxDevices : DEFAULT_MAX_DEVICES,
        });
        return;
      }

      if (!rawCode) {
        sendJson(res, 400, {
          ok: false,
          errorCode: 'INVALID_REQUEST',
          error: '请提供 licenseToken 或 licenseCode',
        });
        return;
      }

      const record = store.getByLicenseCode(rawCode);
      if (!record) {
        sendJson(res, 200, {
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
        sendJson(res, 200, {
          ok: true,
          valid: false,
          revoked: true,
          expired: false,
          errorCode: 'LICENSE_REVOKED',
          reason: record.revokedReason || '该授权已退款撤销',
          licenseId: record.licenseId,
          tier: record.tier,
        });
        return;
      }

      const expired = record.tier === 'pro_yearly' && (record.expiresAt <= 0 || nowMs > record.expiresAt);
      if (expired) {
        sendJson(res, 200, {
          ok: true,
          valid: false,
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

      let deviceBound = true;
      if (deviceId) {
        const devHash = sha256Hex(deviceId);
        deviceBound = record.activeDevices.some((d) => d.deviceIdHash === devHash);
      }

      sendJson(res, 200, {
        ok: true,
        valid: deviceBound,
        revoked: false,
        expired: false,
        deviceBound,
        errorCode: deviceBound ? undefined : 'DEVICE_NOT_BOUND',
        reason: deviceBound ? undefined : '当前设备尚未绑定该授权码',
        licenseId: record.licenseId,
        productId: record.productId,
        tier: record.tier,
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
        sendJson(res, 500, {
          ok: false,
          errorCode: 'INTERNAL_ERROR',
          error: '服务内部异常',
        });
      }
    });
  });

  server.requestTimeout = 15_000;
  server.headersTimeout = 10_000;

  return {
    server,
    store,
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

  const keyOpts = {
    privateKeyPem: process.env.PINSHOT_ED25519_PRIVATE_KEY_PEM || undefined,
    privateKeyPath: process.env.PINSHOT_ED25519_PRIVATE_KEY_PATH || undefined,
    seedHex: process.env.PINSHOT_ED25519_SEED_HEX || undefined,
    seedB64: process.env.PINSHOT_ED25519_SEED_B64 || undefined,
    allowEphemeralKey: !isProd,
    adminToken,
    storePath,
  };

  if (isProd && !adminToken) {
    console.error('[pinshot-license-server] ERROR: PINSHOT_ADMIN_TOKEN must be set when NODE_ENV=production');
    process.exit(1);
  }

  const usingEphemeral =
    !keyOpts.privateKeyPem && !keyOpts.privateKeyPath && !keyOpts.seedHex && !keyOpts.seedB64;

  const app = createLicenseServer(keyOpts);
  app.server.listen(port, host, () => {
    console.log(
      `[pinshot-license-server] v${SERVER_VERSION} listening on http://${host}:${port} (records=${app.store.size()}, pubkey=${app.publicKeyHex.slice(0, 16)}...)`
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
