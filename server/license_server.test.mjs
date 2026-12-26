import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  AUTO_UPGRADE_LIFETIME_YEARS,
  BACKUP_RETENTION_DAYS,
  COMMERCIAL_PLANS,
  DEFAULT_MAX_DEVICES,
  DEFAULT_OFFLINE_LEASE_DAYS,
  DEFAULT_VAULT_FREE_QUOTA_BYTES,
  DEFAULT_VAULT_PRO_QUOTA_BYTES,
  LEASE_DURATION_MS,
  LICENSE_PREFIX,
  LIFETIME_PRICE_YUAN,
  MAX_BATCH_ISSUE_QUANTITY,
  MAX_VAULT_CHUNKED_FILE_BYTES,
  MAX_VAULT_EVENTS_PER_ACCOUNT,
  MAX_VAULT_OCR_TEXT_BYTES,
  MAX_VAULT_UPLOAD_BYTES,
  MAX_VAULT_VERSIONS_PER_ITEM,
  MS_PER_DAY,
  ORDER_EXPIRY_MS,
  PRODUCT_ID_ALL_LIFETIME,
  PRODUCT_ID_ALL_YEARLY,
  PRODUCT_ID_LIFETIME,
  PRODUCT_ID_YEARLY,
  SERVER_VERSION,
  UNBIND_LIMIT_30D,
  VAULT_CHUNK_SIZE_BYTES,
  YEARLY_PRICE_YUAN,
  YEAR_DURATION_DAYS,
  LicenseLedgerStore,
  PersonalVaultStore,
  buildZipArchive,
  computeCrc32,
  computeEffectiveStatus,
  createLicenseServer,
  ed25519KeysFromSeed,
  ed25519PublicKeyFromRaw,
  formatRustPublicKeyArray,
  inferDevicePlatform,
  looksLikeUnexpiredJwt,
  maskSensitiveId,
  normalizeVaultFolderPath,
  resolveCommercialPlan,
  sanitizeVaultFileName,
  signLicenseToken,
  verifyLicenseToken,
} from './license_server.mjs';

const ADMIN_TOKEN = 'test-admin-secret-token-pinshot-2026';
const WEBHOOK_SECRET = 'test-webhook-hmac-secret-pinshot-2026';
const TEST_ISSUER = 'https://fwpt.cn/auth';

function createTestRsaKey(kid = 'fwpt-test-key-1') {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const jwk = publicKey.export({ format: 'jwk' });
  return {
    kid,
    privateKey,
    publicKey,
    jwk: { ...jwk, kid, use: 'sig', alg: 'RS256' },
  };
}

function signTestOneIdJwt(rsaKey, claims = {}) {
  const nowSec = Math.floor((claims._nowMs ?? Date.now()) / 1000);
  const header = { alg: 'RS256', typ: 'JWT', kid: rsaKey.kid };
  const payload = {
    iss: TEST_ISSUER,
    sub: 'usr_alice_001',
    aud: ['pinshot-desktop', 'fwpt-all'],
    name: 'Alice',
    email: 'alice@fwpt.cn',
    role: 'user',
    client_id: 'pinshot-desktop',
    iat: nowSec - 5,
    nbf: nowSec - 5,
    exp: nowSec + 900,
    ...claims,
  };
  delete payload._nowMs;
  const headerB64 = Buffer.from(JSON.stringify(header), 'utf8').toString('base64url');
  const payloadB64 = Buffer.from(JSON.stringify(payload), 'utf8').toString('base64url');
  const sig = crypto.sign('RSA-SHA256', Buffer.from(`${headerB64}.${payloadB64}`, 'utf8'), rsaKey.privateKey);
  return `${headerB64}.${payloadB64}.${sig.toString('base64url')}`;
}

async function startTestServer(options = {}) {
  const tmpDir = options.tmpDir || fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-lic-test-'));
  const storePath = options.storePath || path.join(tmpDir, 'licenses.json');
  const seed = options.seed || Buffer.alloc(32, 42);
  const app = createLicenseServer({
    seed,
    adminToken: options.adminToken ?? ADMIN_TOKEN,
    paymentWebhookSecret: options.paymentWebhookSecret ?? WEBHOOK_SECRET,
    huaweiIapPublicKeyPem: options.huaweiIapPublicKeyPem ?? '',
    huaweiIapBridgeSecret: options.huaweiIapBridgeSecret ?? '',
    storePath,
    sharesDir: options.sharesDir,
    maxShareUploadBytes: options.maxShareUploadBytes,
    maxShareTotalBytes: options.maxShareTotalBytes,
    vaultDir: options.vaultDir,
    maxVaultUploadBytes: options.maxVaultUploadBytes,
    maxVaultChunkedFileBytes: options.maxVaultChunkedFileBytes,
    vaultChunkSizeBytes: options.vaultChunkSizeBytes,
    vaultFreeQuotaBytes: options.vaultFreeQuotaBytes,
    vaultProQuotaBytes: options.vaultProQuotaBytes,
    publicShareBaseUrl: options.publicShareBaseUrl,
    now: options.now,
    authIssuer: options.authIssuer ?? TEST_ISSUER,
    jwksProvider: options.jwksProvider,
    authPublicKeys: options.authPublicKeys,
    portalProfileUrl: options.portalProfileUrl ?? '',
    portalProfileVerifier: options.portalProfileVerifier,
    fwptInquiryUrl: options.fwptInquiryUrl ?? '',
    fwptInquiryFetcher: options.fwptInquiryFetcher,
    disableRateLimit: options.disableRateLimit ?? true,
    rateLimits: options.rateLimits,
  });

  await new Promise((resolve) => app.server.listen(0, '127.0.0.1', resolve));
  const addr = app.server.address();
  const baseUrl = `http://127.0.0.1:${addr.port}`;

  async function requestJson(method, route, body = undefined, headers = {}) {
    const rawBody = body !== undefined ? (typeof body === 'string' ? body : JSON.stringify(body)) : undefined;
    const res = await fetch(`${baseUrl}${route}`, {
      method,
      headers: {
        ...(rawBody !== undefined ? { 'Content-Type': 'application/json' } : {}),
        ...headers,
      },
      body: rawBody,
    });
    const text = await res.text();
    let json = null;
    try {
      json = text ? JSON.parse(text) : null;
    } catch {
      json = null;
    }
    return { status: res.status, json, text, headers: res.headers };
  }

  async function close() {
    await new Promise((resolve) => app.server.close(resolve));
    if (!options.keepTmpDir) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  }

  return { app, baseUrl, tmpDir, storePath, requestJson, close };
}

test('Ed25519 token format matches crates/pinshot-core/src/license.rs byte-for-byte including 30d lease', () => {
  const seed = Buffer.alloc(32, 42);
  const kp = ed25519KeysFromSeed(seed);
  const now = 1_765_000_000_000;

  assert.equal(kp.publicKeyRaw.length, 32);
  assert.match(formatRustPublicKeyArray(kp.publicKeyRaw), /pub const DEFAULT_LICENSE_PUBLIC_KEY: \[u8; 32\]/);

  const token = signLicenseToken(
    {
      licenseId: 'LIC-2026-0001',
      productId: PRODUCT_ID_LIFETIME,
      tier: 'pro_lifetime',
      issuedAt: now,
      expiresAt: 0,
      deviceId: 'dev-abc',
    },
    kp.privateKey
  );

  const parts = token.split('.');
  assert.equal(parts.length, 3);
  assert.equal(parts[0], LICENSE_PREFIX);
  assert.doesNotMatch(parts[1], /[+/=]/);
  assert.doesNotMatch(parts[2], /[+/=]/);

  const sigBytes = Buffer.from(parts[2], 'base64url');
  assert.equal(sigBytes.length, 64);

  const pubKeyFromRaw = ed25519PublicKeyFromRaw(kp.publicKeyRaw);
  const rawVerified = crypto.verify(
    null,
    Buffer.from(`${LICENSE_PREFIX}.${parts[1]}`, 'utf8'),
    pubKeyFromRaw,
    sigBytes
  );
  assert.equal(rawVerified, true);

  const decodedPayload = JSON.parse(Buffer.from(parts[1], 'base64url').toString('utf8'));
  assert.deepEqual(decodedPayload, {
    licenseId: 'LIC-2026-0001',
    productId: PRODUCT_ID_LIFETIME,
    tier: 'pro_lifetime',
    issuedAt: now,
    expiresAt: 0,
    deviceId: 'dev-abc',
  });

  const ok = verifyLicenseToken(token, kp.publicKeyRaw, { deviceId: 'dev-abc', nowMs: now });
  assert.equal(ok.valid, true);
  assert.equal(ok.payload.tier, 'pro_lifetime');

  const wrongDev = verifyLicenseToken(token, kp.publicKeyRaw, { deviceId: 'dev-other', nowMs: now });
  assert.equal(wrongDev.valid, false);
  assert.equal(wrongDev.errorCode, 'DEVICE_MISMATCH');

  const flippedChar = parts[1][0] === 'e' ? 'f' : 'e';
  const tamperedToken = `${parts[0]}.${flippedChar}${parts[1].slice(1)}.${parts[2]}`;
  const tamperedRes = verifyLicenseToken(tamperedToken, kp.publicKeyRaw, { deviceId: 'dev-abc', nowMs: now });
  assert.equal(tamperedRes.valid, false);
  assert.equal(tamperedRes.errorCode, 'SIGNATURE_MISMATCH');

  // 30-day rolling lease verification
  const leased = signLicenseToken(
    {
      licenseId: 'LIC-2026-LEASE',
      productId: PRODUCT_ID_ALL_LIFETIME,
      tier: 'pro_lifetime',
      issuedAt: now,
      expiresAt: 0,
      leaseExpiresAt: now + LEASE_DURATION_MS,
      planScope: 'all_platforms',
      accountId: 'usr_1',
      maxDevices: 5,
      deviceId: 'hw2-11112222333344445555666677778888',
    },
    kp.privateKey
  );
  const leaseOk = verifyLicenseToken(leased, kp.publicKeyRaw, {
    deviceId: 'hw2-11112222333344445555666677778888',
    nowMs: now + 15 * MS_PER_DAY,
  });
  assert.equal(leaseOk.valid, true);
  assert.equal(leaseOk.payload.planScope, 'all_platforms');
  assert.equal(leaseOk.payload.maxDevices, 5);

  const leaseExpired = verifyLicenseToken(leased, kp.publicKeyRaw, {
    deviceId: 'hw2-11112222333344445555666677778888',
    nowMs: now + LEASE_DURATION_MS + 1,
  });
  assert.equal(leaseExpired.valid, false);
  assert.equal(leaseExpired.errorCode, 'LEASE_EXPIRED');

  assert.equal(maskSensitiveId('LIC-2026-0001'), '***0001');
  assert.equal(maskSensitiveId('abc'), '****');
  assert.equal(maskSensitiveId(''), '<empty>');
});

test('GET /healthz, GET /api/v1/plans, CORS allowlist, and admin Bearer auth on /issue & /revoke', async () => {
  const srv = await startTestServer();
  try {
    const health = await srv.requestJson('GET', '/healthz');
    assert.equal(health.status, 200);
    assert.equal(health.json.ok, true);
    assert.equal(health.json.version, SERVER_VERSION);
    assert.equal(health.json.version, '1.18.0');
    assert.equal(health.json.publicKeyHex.length, 64);
    assert.equal(health.json.recordCount, 0);
    assert.equal(health.json.orderCount, 0);

    // 2 Unified Commercial Plans catalog (¥11/年 + ¥30 永久 + 满 3 年自动永久; legacy aliases supported)
    const plansRes = await srv.requestJson('GET', '/api/v1/plans', undefined, { Origin: 'https://fwpt.cn' });
    assert.equal(plansRes.status, 200);
    assert.equal(plansRes.headers.get('access-control-allow-origin'), 'https://fwpt.cn');
    assert.match(plansRes.headers.get('access-control-allow-headers') || '', /X-Order-Token/);
    assert.equal(plansRes.json.autoUpgradeYears, AUTO_UPGRADE_LIFETIME_YEARS);
    assert.equal(plansRes.json.yearlyPriceYuan, YEARLY_PRICE_YUAN);
    assert.equal(plansRes.json.lifetimePriceYuan, LIFETIME_PRICE_YUAN);
    assert.equal(plansRes.json.plans.length, 2);
    assert.deepEqual(
      plansRes.json.plans.map((p) => [p.planId, p.priceFen, p.maxDevices, p.planScope]),
      [
        ['pro_yearly', 1100, 3, 'desktop'],
        ['pro_lifetime', 3000, 3, 'desktop'],
      ]
    );
    assert.equal(COMMERCIAL_PLANS.length, 2);
    for (const p of plansRes.json.plans) {
      assert.equal(p.description.includes('租约'), false);
      assert.equal(p.description.includes('Linux'), false);
      if (p.tier === 'pro_lifetime') {
        assert.match(p.v2UpgradePolicy, /5 折/);
      }
    }
    // Legacy v1.1-v1.3.6 plan aliases resolve seamlessly to unified ¥11/¥30 plans
    for (const alias of ['pro_yearly', 'desktop_yearly', 'all_yearly', 'yearly', 'yearly_1y']) {
      assert.equal(resolveCommercialPlan(alias)?.planId, 'pro_yearly');
      assert.equal(resolveCommercialPlan(alias)?.priceYuan, 11);
    }
    for (const alias of ['pro_lifetime', 'desktop_lifetime', 'all_lifetime', 'lifetime']) {
      assert.equal(resolveCommercialPlan(alias)?.planId, 'pro_lifetime');
      assert.equal(resolveCommercialPlan(alias)?.priceYuan, 30);
    }
    assert.equal(resolveCommercialPlan('unknown_plan'), null);

    // CORS preflight allowed for tauri://localhost, omitted for evil origin
    const preflightOk = await srv.requestJson('OPTIONS', '/api/v1/account/entitlements', undefined, {
      Origin: 'tauri://localhost',
    });
    assert.equal(preflightOk.status, 204);
    assert.equal(preflightOk.headers.get('access-control-allow-origin'), 'tauri://localhost');

    const preflightBad = await srv.requestJson('OPTIONS', '/api/v1/plans', undefined, {
      Origin: 'https://evil.example.com',
    });
    assert.equal(preflightBad.status, 204);
    assert.equal(preflightBad.headers.get('access-control-allow-origin'), null);

    // Missing/wrong admin token -> 401
    const noAuth = await srv.requestJson('POST', '/api/v1/license/issue', { tier: 'ProLifetime' });
    assert.equal(noAuth.status, 401);
    assert.equal(noAuth.json.errorCode, 'ADMIN_UNAUTHORIZED');

    const badAuth = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'ProLifetime' },
      { Authorization: 'Bearer wrong-token' }
    );
    assert.equal(badAuth.status, 401);

    const badYearly = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'ProYearly' },
      { Authorization: `Bearer ${ADMIN_TOKEN}` }
    );
    assert.equal(badYearly.status, 400);
    assert.equal(badYearly.json.errorCode, 'MISSING_YEARLY_EXPIRY');

    const unauthRevoke = await srv.requestJson('POST', '/api/v1/license/revoke', { licenseId: 'LIC-X' });
    assert.equal(unauthRevoke.status, 401);
  } finally {
    await srv.close();
  }
});

test('Backward-compatible /license/* lifecycle: issue -> activate 3 devices -> 4th blocked -> deactivate -> transfer -> verify -> revoke', async () => {
  const baseTime = 1_765_000_000_000;
  let clockMs = baseTime;
  const srv = await startTestServer({ now: () => clockMs });
  const authHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };

  try {
    const issued = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      {
        tier: 'ProLifetime',
        licenseeHint: 'u***@fwpt.cn',
        orderRef: 'ORD-2026-998877',
      },
      authHeaders
    );
    assert.equal(issued.status, 201);
    assert.equal(issued.json.ok, true);
    assert.equal(issued.json.tier, 'pro_lifetime');
    assert.equal(issued.json.productId, PRODUCT_ID_LIFETIME);
    assert.equal(issued.json.maxDevices, DEFAULT_MAX_DEVICES);
    assert.equal(issued.json.expiresAt, 0);
    assert.match(issued.json.licenseCode, /^PS-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/);
    assert.equal(issued.json.offlineToken, null, 'unbound issue must not emit an unguarded offlineToken');
    assert.equal(issued.json.activeDeviceCount, 0);

    const { licenseCode, licenseId } = issued.json;

    const act1 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'win-desktop-001',
      deviceLabel: 'Studio PC',
    });
    assert.equal(act1.status, 200);
    assert.equal(act1.json.activated, true);
    assert.equal(act1.json.activeDeviceCount, 1);
    assert.equal(act1.json.maxDevices, 3);
    assert.equal(act1.json.leaseExpiresAt, baseTime + LEASE_DURATION_MS);
    assert.equal(act1.json.licenseToken, act1.json.token);

    const sigCheck1 = verifyLicenseToken(act1.json.licenseToken, srv.app.publicKeyRaw, {
      deviceId: 'win-desktop-001',
      nowMs: clockMs,
    });
    assert.equal(sigCheck1.valid, true);
    assert.equal(sigCheck1.payload.licenseId, licenseId);
    assert.equal(sigCheck1.payload.deviceId, 'win-desktop-001');
    assert.equal(sigCheck1.payload.leaseExpiresAt, baseTime + LEASE_DURATION_MS);

    // Same-device re-activation is 100% idempotent
    const act1Again = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: licenseCode.toLowerCase(),
      deviceId: 'win-desktop-001',
    });
    assert.equal(act1Again.status, 200);
    assert.equal(act1Again.json.activeDeviceCount, 1);

    const act2 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'mac-mbp-002',
    });
    assert.equal(act2.status, 200);
    assert.equal(act2.json.activeDeviceCount, 2);

    const act3 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'win-laptop-003',
    });
    assert.equal(act3.status, 200);
    assert.equal(act3.json.activeDeviceCount, 3);

    const act4Blocked = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'mac-mini-004',
    });
    assert.equal(act4Blocked.status, 409);
    assert.equal(act4Blocked.json.errorCode, 'DEVICE_LIMIT_REACHED');

    const badDeact = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'win-desktop-001',
    });
    assert.equal(badDeact.status, 401);
    assert.equal(badDeact.json.errorCode, 'DEVICE_MISMATCH');

    const deact2 = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'mac-mbp-002',
    });
    assert.equal(deact2.status, 200);
    assert.equal(deact2.json.removed, true);
    assert.equal(deact2.json.activeDeviceCount, 2);
    assert.equal(deact2.json.remainingUnbinds30d, UNBIND_LIMIT_30D - 1);

    const verifyDev2 = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'mac-mbp-002',
    });
    assert.equal(verifyDev2.status, 200);
    assert.equal(verifyDev2.json.valid, false);
    assert.equal(verifyDev2.json.errorCode, 'DEVICE_NOT_BOUND');

    const act4Ok = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'mac-mini-004',
    });
    assert.equal(act4Ok.status, 200);
    assert.equal(act4Ok.json.activeDeviceCount, 3);

    const verifyDev4 = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: act4Ok.json.licenseToken,
      deviceId: 'mac-mini-004',
    });
    assert.equal(verifyDev4.status, 200);
    assert.equal(verifyDev4.json.valid, true);
    assert.equal(verifyDev4.json.tier, 'pro_lifetime');

    const revoked = await srv.requestJson(
      'POST',
      '/api/v1/license/revoke',
      { licenseId, reason: 'user_refund_approved' },
      authHeaders
    );
    assert.equal(revoked.status, 200);
    assert.equal(revoked.json.revoked, true);

    const actAfterRevoke = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'win-desktop-001',
    });
    assert.equal(actAfterRevoke.status, 403);
    assert.equal(actAfterRevoke.json.errorCode, 'LICENSE_REVOKED');

    const verifyAfterRevoke = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: act4Ok.json.licenseToken,
      deviceId: 'mac-mini-004',
    });
    assert.equal(verifyAfterRevoke.status, 200);
    assert.equal(verifyAfterRevoke.json.valid, false);
    assert.equal(verifyAfterRevoke.json.revoked, true);
  } finally {
    await srv.close();
  }
});

test('RS256 JWKS auth, order checkout -> admin confirm -> auto-activate -> heartbeat refresh -> remote unbind cap (2/30d)', async () => {
  const baseTime = 1_765_000_000_000;
  let clockMs = baseTime;
  const rsaKey1 = createTestRsaKey('fwpt-k1');
  const rsaKey2 = createTestRsaKey('fwpt-k2');
  let activeJwks = [rsaKey1.jwk];
  let jwksFetchCount = 0;

  const srv = await startTestServer({
    now: () => clockMs,
    jwksProvider: async () => {
      jwksFetchCount++;
      return { keys: activeJwks };
    },
  });

  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const aliceJwt = () => signTestOneIdJwt(rsaKey1, { sub: 'usr_alice', name: 'Alice', email: 'alice@fwpt.cn', _nowMs: clockMs });
  const bobJwt = () => signTestOneIdJwt(rsaKey1, { sub: 'usr_bob', name: 'Bob', email: 'bob@fwpt.cn', _nowMs: clockMs });

  try {
    // 1. Reject invalid/wrong-aud/expired JWTs
    const noJwt = await srv.requestJson('GET', '/api/v1/account/entitlements');
    assert.equal(noJwt.status, 401);

    const badAudJwt = signTestOneIdJwt(rsaKey1, { aud: ['some-other-app'], _nowMs: clockMs });
    const badAudRes = await srv.requestJson('GET', '/api/v1/account/entitlements', undefined, {
      Authorization: `Bearer ${badAudJwt}`,
    });
    assert.equal(badAudRes.status, 401);

    const expiredJwt = signTestOneIdJwt(rsaKey1, { exp: Math.floor(clockMs / 1000) - 60, _nowMs: clockMs });
    const expiredRes = await srv.requestJson('GET', '/api/v1/account/entitlements', undefined, {
      Authorization: `Bearer ${expiredJwt}`,
    });
    assert.equal(expiredRes.status, 401);

    // 2. Free user starts with 0 licenses; auto-activate returns activated: false cleanly
    const freeAct = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-aaaa1111222233334444555566667777', deviceLabel: 'Alice Win11', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(freeAct.status, 200);
    assert.equal(freeAct.json.ok, true);
    assert.equal(freeAct.json.activated, false);
    assert.equal(freeAct.json.hasActiveLicense, false);

    // 3. Alice creates checkout order using legacy alias `all_lifetime` -> resolves to unified `pro_lifetime` (¥30, 3 devices)
    const ordCreate = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'all_lifetime', payChannel: 'wechat' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(ordCreate.status, 201);
    assert.equal(ordCreate.json.order.planId, 'pro_lifetime');
    assert.equal(ordCreate.json.order.amountFen, 3000);
    assert.equal(ordCreate.json.order.maxDevices, 3);
    assert.equal(ordCreate.json.order.status, 'pending');
    assert.match(ordCreate.json.order.orderId, /^ORD-\d{8}-[A-F0-9]{6}$/);
    const { orderId } = ordCreate.json.order;

    // Owner can read order; Bob gets 403
    const ordAlice = await srv.requestJson('GET', `/api/v1/orders/${orderId}`, undefined, {
      Authorization: `Bearer ${aliceJwt()}`,
    });
    assert.equal(ordAlice.status, 200);
    assert.equal(ordAlice.json.order.status, 'pending');

    const ordBob = await srv.requestJson('GET', `/api/v1/orders/${orderId}`, undefined, {
      Authorization: `Bearer ${bobJwt()}`,
    });
    assert.equal(ordBob.status, 403);

    // 4. Admin confirms order -> auto-mints & binds license directly to Alice (and 2nd confirm is idempotent!)
    const confirm1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId, externalTxnId: 'WX-420000123456789' },
      adminHeaders
    );
    assert.equal(confirm1.status, 200);
    assert.equal(confirm1.json.idempotent, false);
    assert.equal(confirm1.json.order.status, 'paid');
    assert.equal(confirm1.json.license.planScope, 'desktop');
    assert.equal(confirm1.json.license.maxDevices, 3);
    const mintedLicenseId = confirm1.json.license.licenseId;

    const confirm2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId, externalTxnId: 'WX-420000123456789' },
      adminHeaders
    );
    assert.equal(confirm2.status, 200);
    assert.equal(confirm2.json.idempotent, true);
    assert.equal(confirm2.json.license.licenseId, mintedLicenseId);

    // 5. Key rotation test: sign JWT with new kid fwpt-k2 -> server auto-refreshes JWKS and accepts!
    activeJwks = [rsaKey1.jwk, rsaKey2.jwk];
    const aliceJwtK2 = signTestOneIdJwt(rsaKey2, { sub: 'usr_alice', name: 'Alice', email: 'alice@fwpt.cn', _nowMs: clockMs });
    const beforeCount = jwksFetchCount;
    const actDev1 = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-dev10000000000000000000000000001', deviceLabel: 'Alice Win11', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwtK2}` }
    );
    assert.equal(actDev1.status, 200);
    assert.ok(jwksFetchCount > beforeCount, 'unknown kid must trigger JWKS refresh');
    assert.equal(actDev1.json.activated, true);
    assert.equal(actDev1.json.planScope, 'desktop');
    assert.equal(actDev1.json.maxDevices, 3);
    assert.equal(actDev1.json.activeDeviceCount, 1);
    const dev1Token = actDev1.json.licenseToken;

    // Same device re-activate is idempotent (still 1/5)
    const actDev1Again = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-dev10000000000000000000000000001', deviceLabel: 'Alice Win11 Pro', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwtK2}` }
    );
    assert.equal(actDev1Again.status, 200);
    assert.equal(actDev1Again.json.activeDeviceCount, 1);

    // Activate Dev 2 & Dev 3
    const actDev2 = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-dev20000000000000000000000000002', deviceLabel: 'Alice Mac', platform: 'macos' },
      { Authorization: `Bearer ${aliceJwtK2}` }
    );
    assert.equal(actDev2.status, 200);
    assert.equal(actDev2.json.activeDeviceCount, 2);
    const dev2Token = actDev2.json.licenseToken;

    const actDev3 = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-dev30000000000000000000000000003', deviceLabel: 'Alice Office', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwtK2}` }
    );
    assert.equal(actDev3.status, 200);
    assert.equal(actDev3.json.activeDeviceCount, 3);

    // 6. Heartbeat on Day 35 (past initial 30d lease!) seamlessly refreshes a new 30d lease for bound Dev 1
    clockMs = baseTime + 35 * MS_PER_DAY;
    const hbRefresh = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: dev1Token,
      deviceId: 'hw2-dev10000000000000000000000000001',
      deviceLabel: 'Alice Win11',
    });
    assert.equal(hbRefresh.status, 200);
    assert.equal(hbRefresh.json.action, 'refresh');
    assert.equal(hbRefresh.json.leaseExpiresAt, clockMs + LEASE_DURATION_MS);
    const verifyFresh = verifyLicenseToken(hbRefresh.json.licenseToken, srv.app.publicKeyRaw, {
      deviceId: 'hw2-dev10000000000000000000000000001',
      nowMs: clockMs,
    });
    assert.equal(verifyFresh.valid, true);

    // 7. Remote unbind Dev 2 -> succeeds (remaining 1/2), and Dev 2's next heartbeat IMMEDIATELY revokes!
    const entSnap = await srv.requestJson(
      'GET',
      '/api/v1/account/entitlements?deviceId=hw2-dev10000000000000000000000000001',
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(entSnap.status, 200);
    assert.equal(entSnap.json.licenses[0].devices.length, 3);
    assert.equal(entSnap.json.licenses[0].devices.find((d) => d.isCurrentDevice).deviceLabel, 'Alice Win11');
    const dev2Hash = entSnap.json.licenses[0].devices.find((d) => d.deviceLabel === 'Alice Mac').deviceIdHash;
    const dev3Hash = entSnap.json.licenses[0].devices.find((d) => d.deviceLabel === 'Alice Office').deviceIdHash;
    const dev1Hash = entSnap.json.licenses[0].devices.find((d) => d.deviceLabel === 'Alice Win11').deviceIdHash;

    const unbind1 = await srv.requestJson(
      'POST',
      '/api/v1/account/unbind-device',
      { licenseId: mintedLicenseId, deviceIdHash: dev2Hash },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(unbind1.status, 200);
    assert.equal(unbind1.json.removed, true);
    assert.equal(unbind1.json.remainingUnbinds30d, 1);

    const hbDev2AfterUnbind = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: dev2Token,
      deviceId: 'hw2-dev20000000000000000000000000002',
    });
    assert.equal(hbDev2AfterUnbind.status, 200);
    assert.equal(hbDev2AfterUnbind.json.action, 'revoke');
    assert.equal(hbDev2AfterUnbind.json.errorCode, 'DEVICE_UNBOUND');

    // 8. 2nd unbind succeeds (remaining 0/2); 3rd unbind within 30d returns HTTP 429 UNBIND_RATE_LIMITED!
    const unbind2 = await srv.requestJson(
      'POST',
      '/api/v1/account/unbind-device',
      { licenseId: mintedLicenseId, deviceIdHash: dev3Hash },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(unbind2.status, 200);
    assert.equal(unbind2.json.remainingUnbinds30d, 0);

    const unbind3Blocked = await srv.requestJson(
      'POST',
      '/api/v1/account/unbind-device',
      { licenseId: mintedLicenseId, deviceIdHash: dev1Hash },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(unbind3Blocked.status, 429);
    assert.equal(unbind3Blocked.json.errorCode, 'UNBIND_RATE_LIMITED');
    assert.ok(unbind3Blocked.json.nextAvailableAt > clockMs);

    // Advance 31 days -> sliding window resets and unbind succeeds again
    clockMs += 31 * MS_PER_DAY;
    const unbind3Ok = await srv.requestJson(
      'POST',
      '/api/v1/account/unbind-device',
      { licenseId: mintedLicenseId, deviceIdHash: dev1Hash },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(unbind3Ok.status, 200);
    assert.equal(unbind3Ok.json.removed, true);
  } finally {
    await srv.close();
  }
});

test('Webhook HMAC paid & refund auto-revoke, standalone claim-code anti-hijack, Huawei IAP sync & rate limiter', async () => {
  const baseTime = 1_765_000_000_000;
  const clockMs = baseTime;
  const rsaKey = createTestRsaKey('fwpt-wh');
  const huaweiPubPem = rsaKey.publicKey.export({ format: 'pem', type: 'spki' }).toString();
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
    huaweiIapPublicKeyPem: huaweiPubPem,
    disableRateLimit: false,
    rateLimits: { generalPerMin: 50, sensitivePerMin: 20 },
  });

  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const aliceJwt = signTestOneIdJwt(rsaKey, { sub: 'usr_alice', email: 'alice@fwpt.cn', _nowMs: clockMs });
  const bobJwt = signTestOneIdJwt(rsaKey, { sub: 'usr_bob', email: 'bob@fwpt.cn', _nowMs: clockMs });

  try {
    // 1. Webhook HMAC paid -> auto-mint -> activate -> Webhook HMAC refund -> auto-revoke!
    const ordRes = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'desktop_yearly', payChannel: 'alipay' },
      { Authorization: `Bearer ${aliceJwt}` }
    );
    assert.equal(ordRes.status, 201);
    const { orderId } = ordRes.json.order;

    const paidPayload = JSON.stringify({ event: 'paid', orderId, externalTxnId: 'ALI-999888777' });
    const badSigRes = await srv.requestJson('POST', '/api/v1/webhooks/payment', paidPayload, {
      'X-PinShot-Signature': 'sha256=' + '0'.repeat(64),
    });
    assert.equal(badSigRes.status, 401);

    const paidSig = crypto.createHmac('sha256', WEBHOOK_SECRET).update(paidPayload).digest('hex');
    const paidWebhook = await srv.requestJson('POST', '/api/v1/webhooks/payment', paidPayload, {
      'X-PinShot-Signature': `sha256=${paidSig}`,
    });
    assert.equal(paidWebhook.status, 200);
    assert.equal(paidWebhook.json.order.status, 'paid');

    const actRes = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-whdev000000000000000000000000001', deviceLabel: 'Webhook PC', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwt}` }
    );
    assert.equal(actRes.status, 200);
    assert.equal(actRes.json.activated, true);
    const activeTok = actRes.json.licenseToken;

    const refundPayload = JSON.stringify({ event: 'refund', orderId, reason: 'chargeback_test' });
    const refundSig = crypto.createHmac('sha256', WEBHOOK_SECRET).update(refundPayload).digest('hex');
    const refundWebhook = await srv.requestJson('POST', '/api/v1/webhooks/payment', refundPayload, {
      'X-PinShot-Signature': `sha256=${refundSig}`,
    });
    assert.equal(refundWebhook.status, 200);
    assert.equal(refundWebhook.json.refunded, true);
    assert.equal(refundWebhook.json.order.status, 'refunded');

    const hbAfterRefund = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: activeTok,
      deviceId: 'hw2-whdev000000000000000000000000001',
    });
    assert.equal(hbAfterRefund.status, 200);
    assert.equal(hbAfterRefund.json.action, 'revoke');
    assert.equal(hbAfterRefund.json.errorCode, 'LICENSE_REVOKED');

    // 2. Claim standalone PS-XXXX code to Alice; reject Bob hijack (409)
    const standalone = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { planId: 'desktop_lifetime' },
      adminHeaders
    );
    assert.equal(standalone.status, 201);
    const { licenseCode } = standalone.json;

    const claimAlice = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode },
      { Authorization: `Bearer ${aliceJwt}` }
    );
    assert.equal(claimAlice.status, 200);
    assert.equal(claimAlice.json.claimed, true);

    const claimBob = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(claimBob.status, 409);
    assert.equal(claimBob.json.errorCode, 'LICENSE_ALREADY_CLAIMED');

    // 3. Huawei IAP sync: Harmony-only SKU stays transparent; all_platforms SKU grants 5-device cross-platform access
    const hwOnly = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'hw-secret-purchase-token-only-001',
        productId: PRODUCT_ID_LIFETIME,
        orderId: 'HW-ORD-1001',
      },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(hwOnly.status, 200);
    assert.equal(hwOnly.json.crossPlatformGranted, false);
    assert.equal(hwOnly.json.scope, 'harmony_iap_only');

    // Forged unsigned all_platforms Huawei IAP request MUST be rejected with 401
    const forgedHwAll = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'hw-forged-unsigned-token-999',
        productId: PRODUCT_ID_ALL_LIFETIME,
        orderId: 'HW-ORD-FORGED',
      },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(forgedHwAll.status, 401);
    assert.equal(forgedHwAll.json.errorCode, 'INVALID_IAP_SIGNATURE');

    const hwSignedData = JSON.stringify({
      purchaseToken: 'hw-secret-purchase-token-all-002',
      productId: PRODUCT_ID_ALL_LIFETIME,
      orderId: 'HW-ORD-1002',
      purchaseState: 0,
    });
    const hwSignedSig = crypto
      .sign('RSA-SHA256', Buffer.from(hwSignedData, 'utf8'), rsaKey.privateKey)
      .toString('base64');

    const hwAll = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'hw-secret-purchase-token-all-002',
        productId: PRODUCT_ID_ALL_LIFETIME,
        orderId: 'HW-ORD-1002',
        inAppPurchaseData: hwSignedData,
        inAppDataSignature: hwSignedSig,
      },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(hwAll.status, 200);
    assert.equal(hwAll.json.crossPlatformGranted, true);
    assert.equal(hwAll.json.license.maxDevices, 5);
    assert.equal(hwAll.json.license.planScope, 'all_platforms');

    // Yearly SKU cannot be escalated via caller-supplied tier or expiresAt
    const hwYearlyData = JSON.stringify({
      purchaseToken: 'hw-secret-purchase-token-yearly-003',
      productId: PRODUCT_ID_ALL_YEARLY,
      orderId: 'HW-ORD-1003',
      purchaseState: 0,
    });
    const hwYearlySig = crypto
      .sign('RSA-SHA256', Buffer.from(hwYearlyData, 'utf8'), rsaKey.privateKey)
      .toString('base64');
    const hwYearly = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'hw-secret-purchase-token-yearly-003',
        productId: PRODUCT_ID_ALL_YEARLY,
        orderId: 'HW-ORD-1003',
        tier: 'pro_lifetime',
        expiresAt: clockMs + 50_000 * MS_PER_DAY,
        inAppPurchaseData: hwYearlyData,
        inAppDataSignature: hwYearlySig,
      },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(hwYearly.status, 200);
    assert.equal(hwYearly.json.license.tier, 'pro_yearly');
    assert.equal(hwYearly.json.license.expiresAt, clockMs + YEAR_DURATION_DAYS * MS_PER_DAY);

    // Ensure raw Huawei purchaseToken NEVER hits disk
    const rawDisk = fs.readFileSync(srv.storePath, 'utf8');
    assert.equal(rawDisk.includes('hw-secret-purchase-token-all-002'), false);
    assert.equal(rawDisk.includes('hw-secret-purchase-token-only-001'), false);
  } finally {
    await srv.close();
  }
});

test('ProYearly expiry enforcement, sliding-window rate limiter, and atomic ledger restart persistence with zero plaintext secrets', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-lic-persist-'));
  const storePath = path.join(tmpDir, 'licenses.json');
  const startMs = 1_765_000_000_000;
  let clockMs = startMs;
  const authHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };

  const srv1 = await startTestServer({
    tmpDir,
    storePath,
    keepTmpDir: true,
    now: () => clockMs,
    disableRateLimit: false,
    rateLimits: { generalPerMin: 30, sensitivePerMin: 3 },
  });

  let yearlyCode = '';
  let yearlyToken = '';
  const deviceId = 'secret-device-fingerprint-987654';

  try {
    const issued = await srv1.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'ProYearly', durationDays: 30, maxDevices: 2, startOnFirstActivation: false },
      authHeaders
    );
    assert.equal(issued.status, 201);
    assert.equal(issued.json.tier, 'pro_yearly');
    assert.equal(issued.json.productId, PRODUCT_ID_YEARLY);
    assert.equal(issued.json.expiresAt, startMs + 30 * MS_PER_DAY);
    yearlyCode = issued.json.licenseCode;

    const act = await srv1.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: yearlyCode,
      deviceId,
    });
    assert.equal(act.status, 200);
    yearlyToken = act.json.licenseToken;

    // Rate limit test on sensitive route (limit=3/min; 1 used above, 2 more succeed, 4th returns 429)
    await srv1.requestJson('POST', '/api/v1/license/activate', { licenseCode: yearlyCode, deviceId });
    await srv1.requestJson('POST', '/api/v1/license/activate', { licenseCode: yearlyCode, deviceId });
    const limited = await srv1.requestJson('POST', '/api/v1/license/activate', { licenseCode: yearlyCode, deviceId });
    assert.equal(limited.status, 429);
    assert.equal(limited.json.errorCode, 'RATE_LIMITED');

    const rawDisk = fs.readFileSync(storePath, 'utf8');
    assert.equal(rawDisk.includes(yearlyCode), false, 'raw licenseCode must never be stored in plaintext');
    assert.equal(rawDisk.includes(deviceId), false, 'raw deviceId must never be stored in plaintext');
    assert.equal(rawDisk.includes(ADMIN_TOKEN), false, 'admin token must never be persisted');
    assert.equal(rawDisk.includes(WEBHOOK_SECRET), false, 'webhook secret must never be persisted');
  } finally {
    await srv1.close();
  }

  const srv2 = await startTestServer({
    tmpDir,
    storePath,
    now: () => clockMs,
  });
  try {
    const okBefore = await srv2.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: yearlyToken,
      deviceId,
    });
    assert.equal(okBefore.status, 200);
    assert.equal(okBefore.json.valid, true);
    assert.equal(okBefore.json.tier, 'pro_yearly');

    clockMs = startMs + 31 * MS_PER_DAY;

    const expiredVerify = await srv2.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: yearlyToken,
      deviceId,
    });
    assert.equal(expiredVerify.status, 200);
    assert.equal(expiredVerify.json.valid, false);
    assert.equal(expiredVerify.json.expired, true);

    const expiredActivate = await srv2.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: yearlyCode,
      deviceId: 'another-device-002',
    });
    assert.equal(expiredActivate.status, 403);
    assert.equal(expiredActivate.json.errorCode, 'LICENSE_EXPIRED');
  } finally {
    await srv2.close();
  }
});

test('v1.2.0 anti-sharing /license/issue device-bound offlineToken, guest order checkout + polling auto-unlock, and rolling daily backups', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-lic-v120-'));
  const storePath = path.join(tmpDir, 'licenses.json');
  const startMs = Date.UTC(2026, 4, 1, 8, 0, 0); // 2026-05-01T08:00:00Z
  let clockMs = startMs;
  const authHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };

  const srv1 = await startTestServer({
    tmpDir,
    storePath,
    keepTmpDir: true,
    now: () => clockMs,
  });

  let guestOrderId = '';
  let guestToken = '';
  let confirmedCode = '';

  try {
    // 1. Anti-sharing #20: /license/issue WITHOUT deviceId -> offlineToken === null
    const unbound = await srv1.requestJson(
      'POST',
      '/api/v1/license/issue',
      { planId: 'desktop_lifetime' },
      authHeaders
    );
    assert.equal(unbound.status, 201);
    assert.equal(unbound.json.offlineToken, null);
    assert.equal(unbound.json.leaseExpiresAt, 0);
    assert.equal(unbound.json.activeDeviceCount, 0);

    // 2. Anti-sharing #20: /license/issue WITH deviceId -> device-bound + 90d leased offlineToken & bound seat
    const boundDeviceId = 'hw2-airgapped-workstation-001';
    const bound = await srv1.requestJson(
      'POST',
      '/api/v1/license/issue',
      {
        planId: 'desktop_lifetime',
        deviceId: boundDeviceId,
        deviceLabel: 'Airgapped Lab PC',
        platform: 'windows',
      },
      authHeaders
    );
    assert.equal(bound.status, 201);
    assert.ok(bound.json.offlineToken.startsWith('PINSHOT1.'));
    assert.equal(bound.json.activeDeviceCount, 1);
    assert.equal(bound.json.leaseExpiresAt, startMs + DEFAULT_OFFLINE_LEASE_DAYS * MS_PER_DAY);

    const checkGoodDev = verifyLicenseToken(bound.json.offlineToken, srv1.app.publicKeyRaw, {
      deviceId: boundDeviceId,
      nowMs: startMs + 30 * MS_PER_DAY,
    });
    assert.equal(checkGoodDev.valid, true);
    assert.equal(checkGoodDev.payload.deviceId, boundDeviceId);

    const checkOtherDev = verifyLicenseToken(bound.json.offlineToken, srv1.app.publicKeyRaw, {
      deviceId: 'hw2-stolen-other-pc',
      nowMs: startMs + 1 * MS_PER_DAY,
    });
    assert.equal(checkOtherDev.valid, false);
    assert.equal(checkOtherDev.errorCode, 'DEVICE_MISMATCH');

    const checkPastLease = verifyLicenseToken(bound.json.offlineToken, srv1.app.publicKeyRaw, {
      deviceId: boundDeviceId,
      nowMs: startMs + (DEFAULT_OFFLINE_LEASE_DAYS + 1) * MS_PER_DAY,
    });
    assert.equal(checkPastLease.valid, false);
    assert.equal(checkPastLease.errorCode, 'LEASE_EXPIRED');
    assert.equal(checkPastLease.reason.includes('租约'), false);

    // Explicit allowUnboundedOffline: true with deviceId produces device-bound token with leaseExpiresAt === 0
    const unbounded = await srv1.requestJson(
      'POST',
      '/api/v1/license/issue',
      {
        planId: 'desktop_lifetime',
        deviceId: 'hw2-offline-forever-002',
        allowUnboundedOffline: true,
      },
      authHeaders
    );
    assert.equal(unbounded.status, 201);
    assert.ok(unbounded.json.offlineToken.startsWith('PINSHOT1.'));
    assert.equal(unbounded.json.leaseExpiresAt, 0);

    // 3. Guest checkout (#2 / #3): POST /api/v1/orders/create without Authorization (legacy alias -> ¥30 unified)
    const guestCreate = await srv1.requestJson('POST', '/api/v1/orders/create', {
      planId: 'desktop_lifetime',
      payChannel: 'wechat',
      contactEmail: 'buyer.guest@example.com',
    });
    assert.equal(guestCreate.status, 201);
    assert.equal(guestCreate.json.ok, true);
    assert.match(guestCreate.json.guestAccessToken, /^[a-f0-9]{48}$/);
    assert.equal(guestCreate.json.order.guestAccessToken, guestCreate.json.guestAccessToken);
    assert.equal(guestCreate.json.order.isGuest, true);
    assert.equal(guestCreate.json.order.status, 'pending');
    assert.equal(guestCreate.json.order.planId, 'pro_lifetime');
    assert.equal(guestCreate.json.order.amountYuan, 30);
    assert.equal(guestCreate.json.order.contactEmailMasked, 'b***@example.com');
    assert.equal(guestCreate.json.order.expiresAt, startMs + ORDER_EXPIRY_MS);
    assert.equal('guestTokenHash' in guestCreate.json.order, false);
    assert.equal('issuedLicenseCodeEnc' in guestCreate.json.order, false);

    guestOrderId = guestCreate.json.order.orderId;
    guestToken = guestCreate.json.guestAccessToken;

    // Malformed percent-encoding in orderId -> 400 INVALID_ORDER_ID (never 500)
    const pollMalformed = await srv1.requestJson('GET', '/api/v1/orders/%ZZ', undefined, {
      'X-Order-Token': guestToken,
    });
    assert.equal(pollMalformed.status, 400);
    assert.equal(pollMalformed.json.errorCode, 'INVALID_ORDER_ID');

    // Missing token -> 401; wrong token -> 401
    const pollNoAuth = await srv1.requestJson('GET', `/api/v1/orders/${guestOrderId}`);
    assert.equal(pollNoAuth.status, 401);

    const pollWrongTok = await srv1.requestJson('GET', `/api/v1/orders/${guestOrderId}`, undefined, {
      'X-Order-Token': '0'.repeat(48),
    });
    assert.equal(pollWrongTok.status, 401);
    assert.equal(pollWrongTok.json.errorCode, 'INVALID_ORDER_TOKEN');

    // Valid token while pending -> 200, no licenseCode, no guestAccessToken echoed back
    const pollPending = await srv1.requestJson('GET', `/api/v1/orders/${guestOrderId}`, undefined, {
      'X-Order-Token': guestToken,
    });
    assert.equal(pollPending.status, 200);
    assert.equal(pollPending.json.order.status, 'pending');
    assert.equal(pollPending.json.order.licenseCode, undefined);
    assert.equal(pollPending.json.order.guestAccessToken, undefined);
    assert.equal('guestTokenHash' in pollPending.json.order, false);

    // Admin confirms guest order -> mints code
    const confirmGuest = await srv1.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId: guestOrderId, externalTxnId: 'WX-GUEST-888888' },
      authHeaders
    );
    assert.equal(confirmGuest.status, 200);
    assert.equal(confirmGuest.json.order.status, 'paid');
    assert.match(confirmGuest.json.licenseCode, /^PS-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/);
    confirmedCode = confirmGuest.json.licenseCode;

    // Guest polls via X-Order-Token (and via ?token= query param) -> receives licenseCode and activates!
    const pollPaidHeader = await srv1.requestJson('GET', `/api/v1/orders/${guestOrderId}`, undefined, {
      'X-Order-Token': guestToken,
    });
    assert.equal(pollPaidHeader.status, 200);
    assert.equal(pollPaidHeader.json.order.status, 'paid');
    assert.equal(pollPaidHeader.json.order.licenseCode, confirmedCode);
    assert.equal(pollPaidHeader.json.licenseCode, confirmedCode);

    const pollPaidQuery = await srv1.requestJson(
      'GET',
      `/api/v1/orders/${guestOrderId}?token=${encodeURIComponent(guestToken)}`
    );
    assert.equal(pollPaidQuery.status, 200);
    assert.equal(pollPaidQuery.json.order.licenseCode, confirmedCode);

    const guestActivate = await srv1.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: confirmedCode,
      deviceId: 'hw2-guest-laptop-009',
      deviceLabel: 'Guest Laptop',
      platform: 'macos',
    });
    assert.equal(guestActivate.status, 200);
    assert.equal(guestActivate.json.activated, true);
    assert.ok(guestActivate.json.licenseToken.startsWith('PINSHOT1.'));

    // Disk privacy & zero-plaintext-secret check + daily backup verification (#21)
    const rawDisk = fs.readFileSync(storePath, 'utf8');
    assert.equal(rawDisk.includes(guestToken), false, 'raw guestAccessToken must NEVER hit disk');
    assert.equal(rawDisk.includes(confirmedCode), false, 'raw licenseCode must NEVER hit disk');
    assert.equal(rawDisk.includes('buyer.guest@example.com'), false, 'raw email must NEVER hit disk');

    const backupDir = path.join(tmpDir, 'backups');
    const day1Backup = path.join(backupDir, 'licenses-2026-05-01.json');
    assert.equal(fs.existsSync(day1Backup), true, 'daily rolling backup must be written');
    const backupContent = fs.readFileSync(day1Backup, 'utf8');
    assert.equal(backupContent.includes(guestToken), false);
    assert.equal(backupContent.includes(confirmedCode), false);
    assert.doesNotThrow(() => JSON.parse(backupContent));

    // Advance clock across 32 UTC days -> verify rolling backup prunes to BACKUP_RETENTION_DAYS (30)
    for (let d = 1; d <= 32; d++) {
      clockMs = startMs + d * MS_PER_DAY;
      await srv1.requestJson(
        'POST',
        '/api/v1/orders/create',
        { planId: 'desktop_yearly', payChannel: 'alipay' }
      );
    }
    const backupFiles = fs
      .readdirSync(backupDir)
      .filter((name) => /^licenses-\d{4}-\d{2}-\d{2}\.json$/.test(name))
      .sort();
    assert.equal(backupFiles.length, BACKUP_RETENTION_DAYS);
    assert.equal(backupFiles.includes('licenses-2026-05-01.json'), false, 'oldest backup must be pruned');
    assert.equal(backupFiles[backupFiles.length - 1], 'licenses-2026-06-02.json');
  } finally {
    await srv1.close();
  }

  // Restart server from disk with same seed -> guest order still decrypts licenseCode, and refund clears it
  const srv2 = await startTestServer({
    tmpDir,
    storePath,
    now: () => clockMs,
  });
  try {
    const pollAfterRestart = await srv2.requestJson('GET', `/api/v1/orders/${guestOrderId}`, undefined, {
      'X-Order-Token': guestToken,
    });
    assert.equal(pollAfterRestart.status, 200);
    assert.equal(pollAfterRestart.json.order.status, 'paid');
    assert.equal(pollAfterRestart.json.order.licenseCode, confirmedCode);

    const refundPayload = JSON.stringify({ event: 'refund', orderId: guestOrderId, reason: 'guest_refund' });
    const refundSig = crypto.createHmac('sha256', WEBHOOK_SECRET).update(refundPayload).digest('hex');
    const refunded = await srv2.requestJson('POST', '/api/v1/webhooks/payment', refundPayload, {
      'X-PinShot-Signature': `sha256=${refundSig}`,
    });
    assert.equal(refunded.status, 200);
    assert.equal(refunded.json.order.status, 'refunded');

    const pollAfterRefund = await srv2.requestJson('GET', `/api/v1/orders/${guestOrderId}`, undefined, {
      'X-Order-Token': guestToken,
    });
    assert.equal(pollAfterRefund.status, 200);
    assert.equal(pollAfterRefund.json.order.status, 'refunded');
    assert.equal(pollAfterRefund.json.order.licenseCode, undefined);
  } finally {
    await srv2.close();
  }
});

test('Super-Admin Console Auth (Static / OneID Admin / FWPT Portal JWT + 60s cache) & /api/v1/admin/* analytics + management', async () => {
  const rsaKey = createTestRsaKey('fwpt-admin-k1');
  // 2026-06-15 10:00:00 UTC+8 (= 2026-06-15 02:00:00 UTC)
  const day0Ms = Date.UTC(2026, 5, 15, 2, 0, 0);
  let clockMs = day0Ms;

  let portalVerifyCalls = 0;
  const portalProfileVerifier = async (token) => {
    portalVerifyCalls++;
    if (token === 'portal.super.admin.jwt') {
      return { code: '00000', data: { id: 1, username: 'admin', role: 'SUPER_ADMIN' } };
    }
    if (token === 'portal.regular.user.jwt') {
      return { code: '00000', data: { id: 9, username: 'normal', role: 'USER' } };
    }
    return { code: '40100', message: 'invalid token' };
  };

  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
    portalProfileVerifier,
  });

  const staticAdminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const portalAdminHeaders = { Authorization: 'Bearer portal.super.admin.jwt' };
  const portalUserHeaders = { Authorization: 'Bearer portal.regular.user.jwt' };
  const portalBadHeaders = { Authorization: 'Bearer portal.expired.jwt' };
  const oneIdAdminJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_super', role: 'ADMIN', _nowMs: clockMs });
  const oneIdUserJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_alice', role: 'user', email: 'alice@fwpt.cn', _nowMs: clockMs });

  try {
    // Platform & status helpers
    assert.equal(inferDevicePlatform({ platform: 'win32' }), 'windows');
    assert.equal(inferDevicePlatform({ deviceLabel: 'MacBook Pro M3' }), 'macos');
    assert.equal(inferDevicePlatform({ platform: 'HarmonyOS PC' }), 'harmonyos');
    assert.equal(inferDevicePlatform({ platform: 'ubuntu' }), 'linux');
    assert.equal(inferDevicePlatform({}), 'unknown');
    assert.equal(computeEffectiveStatus({ status: 'revoked', tier: 'pro_lifetime' }, clockMs), 'revoked');

    // 1. Auth matrix on /api/v1/admin/overview
    const unauth = await srv.requestJson('GET', '/api/v1/admin/overview');
    assert.equal(unauth.status, 401);
    assert.equal(unauth.json.errorCode, 'ADMIN_UNAUTHORIZED');

    const badPortal = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalBadHeaders);
    assert.equal(badPortal.status, 401);
    assert.equal(badPortal.json.errorCode, 'ADMIN_UNAUTHORIZED');

    const userOneId = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${oneIdUserJwt()}`,
    });
    assert.equal(userOneId.status, 403);
    assert.equal(userOneId.json.errorCode, 'ADMIN_FORBIDDEN');

    const userPortal = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalUserHeaders);
    assert.equal(userPortal.status, 403);
    assert.equal(userPortal.json.errorCode, 'ADMIN_FORBIDDEN');

    const okOneId = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${oneIdAdminJwt()}`,
    });
    assert.equal(okOneId.status, 200);
    assert.equal(okOneId.json.serverVersion, '1.18.0');

    // Portal Super-Admin JWT succeeds & is cached for 60s (failures above were NOT cached)
    const beforeCalls = portalVerifyCalls;
    const okPortal1 = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalAdminHeaders);
    assert.equal(okPortal1.status, 200);
    assert.equal(portalVerifyCalls, beforeCalls + 1);

    clockMs = day0Ms + 30_000;
    const okPortalCached = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalAdminHeaders);
    assert.equal(okPortalCached.status, 200);
    assert.equal(portalVerifyCalls, beforeCalls + 1, 'valid portal admin JWT must be cached for 60s');

    clockMs = day0Ms + 61_000;
    const okPortalRefreshed = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalAdminHeaders);
    assert.equal(okPortalRefreshed.status, 200);
    assert.equal(portalVerifyCalls, beforeCalls + 2, 'portal admin cache must expire after 60s');

    // Reset clock for deterministic day/window math
    clockMs = day0Ms - 10 * MS_PER_DAY;

    // 2. Seed rich dataset:
    // (a) Standalone guest active lifetime license with 1 Windows device active 10 days ago (in 30d, outside 7d)
    const guestIssued = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { planId: 'desktop_lifetime', licenseeHint: 'guest@example.com' },
      staticAdminHeaders
    );
    assert.equal(guestIssued.status, 201);
    const guestCode = guestIssued.json.licenseCode;
    const guestAct = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: guestCode,
      deviceId: 'hw2-guest-win-old-001',
      deviceLabel: 'Guest Office Win11',
      platform: 'windows',
    });
    assert.equal(guestAct.status, 200);

    // (b) Expired standalone yearly license (duration 5 days, immediate start -> expired by day0)
    const expIssued = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_yearly', durationDays: 5, startOnFirstActivation: false, licenseeHint: 'expired@example.com' },
      staticAdminHeaders
    );
    assert.equal(expIssued.status, 201);

    // (c) Yesterday (UTC+8) paid order for Alice (pro_yearly, ¥11, 3 seats)
    clockMs = day0Ms - 1 * MS_PER_DAY;
    const ordAlice1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${oneIdUserJwt()}` }
    );
    assert.equal(ordAlice1.status, 201);
    const confAlice1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId: ordAlice1.json.order.orderId, externalTxnId: 'WX-YEST-001' },
      portalAdminHeaders
    );
    assert.equal(confAlice1.status, 200);
    const aliceAllLicId = confAlice1.json.license.licenseId;

    // Bind 1 HarmonyOS device to Alice's yearly license
    const actAliceHarmony = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      {
        licenseId: aliceAllLicId,
        deviceId: 'hw2-alice-harmony-001',
        deviceLabel: 'MateBook HarmonyOS',
        platform: 'harmonyos',
      },
      { Authorization: `Bearer ${oneIdUserJwt()}` }
    );
    assert.equal(actAliceHarmony.status, 200);

    // (d) Today (UTC+8) paid order for Alice (pro_lifetime, ¥30, 3 seats) — SAME accountId!
    clockMs = day0Ms;
    const ordAlice2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_lifetime', payChannel: 'alipay' },
      { Authorization: `Bearer ${oneIdUserJwt()}` }
    );
    assert.equal(ordAlice2.status, 201);
    const confAlice2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId: ordAlice2.json.order.orderId, externalTxnId: 'ALI-TODAY-002' },
      portalAdminHeaders
    );
    assert.equal(confAlice2.status, 200);
    const aliceDeskLicId = confAlice2.json.license.licenseId;

    // Bind 2 devices (Windows + macOS) to Alice's pro_lifetime license
    const actAliceWin = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      {
        licenseId: aliceDeskLicId,
        deviceId: 'hw2-alice-win-002',
        deviceLabel: 'Alice Studio Win11',
        platform: 'windows',
      },
      { Authorization: `Bearer ${oneIdUserJwt()}` }
    );
    assert.equal(actAliceWin.status, 200);

    const actAliceMac = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      {
        licenseId: aliceDeskLicId,
        deviceId: 'hw2-alice-mac-003',
        deviceLabel: 'Alice MacBook Pro',
        platform: 'macos',
      },
      { Authorization: `Bearer ${oneIdUserJwt()}` }
    );
    assert.equal(actAliceMac.status, 200);

    // (e) Refunded order (pro_yearly, ¥11 -> creates revoked license)
    const ordRefund = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'pro_yearly',
      payChannel: 'wechat',
      contactEmail: 'refund@example.com',
    });
    assert.equal(ordRefund.status, 201);
    const confRefund = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId: ordRefund.json.order.orderId },
      portalAdminHeaders
    );
    assert.equal(confRefund.status, 200);
    const doRefund = await srv.requestJson(
      'POST',
      '/api/v1/webhooks/payment',
      { event: 'refund', orderId: ordRefund.json.order.orderId, reason: '7d_refund' },
      portalAdminHeaders
    );
    assert.equal(doRefund.status, 200);

    // (f) Pending guest order (pro_lifetime, ¥30)
    const ordPending = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'pro_lifetime',
      payChannel: 'wechat',
      contactEmail: 'pending.buyer@example.com',
    });
    assert.equal(ordPending.status, 201);
    const pendingOrderId = ordPending.json.order.orderId;

    // 3. Verify GET /api/v1/admin/overview exact aggregates!
    const ov = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, portalAdminHeaders);
    assert.equal(ov.status, 200);
    const s = ov.json.summary;
    assert.equal(s.paidCustomerCount, 3, 'Alice (2 licenses deduped=1) + guest active (1) + expired standalone (1)');
    assert.equal(s.activePaidCustomerCount, 2, 'Alice (1) + guest active (1)');
    assert.equal(s.totalLicenses, 5);
    assert.equal(s.activeLicenses, 3);
    assert.equal(s.unactivatedLicenses, 0);
    assert.equal(s.mergedLicenses, 0);
    assert.equal(s.expiredLicenses, 1);
    assert.equal(s.revokedLicenses, 1);
    assert.equal(s.lifetimeLicenses, 2);
    assert.equal(s.autoUpgradedLifetimeLicenses, 0);
    assert.equal(s.yearlyLicenses, 1);
    assert.equal(s.desktopLicenses, 3);
    assert.equal(s.allPlatformLicenses, 0);
    assert.equal(s.totalBoundDevices, 4);
    assert.equal(s.totalDeviceSeats, 9);
    assert.equal(s.seatUtilizationPct, 44.4);
    assert.equal(s.activeDevices7d, 3);
    assert.equal(s.activeDevices30d, 4);
    assert.deepEqual(s.platformBreakdown, {
      windows: 2,
      macos: 1,
      harmonyos: 1,
      linux: 0,
      unknown: 0,
    });
    assert.equal(s.totalOrders, 4);
    assert.equal(s.pendingOrders, 1);
    assert.equal(s.paidOrders, 2);
    assert.equal(s.refundedOrders, 1);
    assert.equal(s.paidRevenueFen, 4100);
    assert.equal(s.paidRevenueYuan, 41);
    assert.equal(s.todayPaidOrders, 1);
    assert.equal(s.todayRevenueYuan, 30);
    assert.equal(s.totalUnbinds30d, 0);
    assert.equal(s.licensesAtUnbindCap, 0);

    // 4. Verify GET /api/v1/admin/licenses search & filtering (including searching by bound machine label!)
    const licByMachine = await srv.requestJson(
      'GET',
      '/api/v1/admin/licenses?status=active&q=MacBook%20Pro',
      undefined,
      portalAdminHeaders
    );
    assert.equal(licByMachine.status, 200);
    assert.equal(licByMachine.json.total, 5);
    assert.equal(licByMachine.json.filtered, 1);
    assert.equal(licByMachine.json.licenses[0].licenseId, aliceDeskLicId);
    assert.equal(licByMachine.json.licenses[0].devices.length, 2);
    assert.equal(licByMachine.json.licenses[0].remainingUnbinds30d, 2);
    assert.equal(licByMachine.text.includes(guestCode), false, 'raw license code must never appear in admin list');
    assert.equal(licByMachine.text.includes('hw2-alice-mac-003'), false, 'raw deviceId must never appear in admin list');

    const macDeviceHash = licByMachine.json.licenses[0].devices.find((d) => d.deviceLabel === 'Alice MacBook Pro').deviceIdHash;

    // 5. Verify POST /api/v1/admin/devices/unbind does NOT consume customer's 30d quota by default
    const adminUnbind = await srv.requestJson(
      'POST',
      '/api/v1/admin/devices/unbind',
      { licenseId: aliceDeskLicId, deviceIdHash: macDeviceHash },
      portalAdminHeaders
    );
    assert.equal(adminUnbind.status, 200);
    assert.equal(adminUnbind.json.activeDevicesCount, 1);
    assert.equal(adminUnbind.json.license.remainingUnbinds30d, 2, 'admin unbind must NOT penalize customer quota by default');
    assert.equal(adminUnbind.json.license.unbindsUsed30d, 0);

    // 6. Verify GET /api/v1/admin/orders filtering + zero guestTokenHash / plaintext licenseCode leak
    const ordPendingList = await srv.requestJson(
      'GET',
      `/api/v1/admin/orders?status=pending&q=${encodeURIComponent(pendingOrderId)}`,
      undefined,
      portalAdminHeaders
    );
    assert.equal(ordPendingList.status, 200);
    assert.equal(ordPendingList.json.total, 4);
    assert.equal(ordPendingList.json.filtered, 1);
    assert.equal(ordPendingList.json.orders[0].orderId, pendingOrderId);
    assert.equal(ordPendingList.json.orders[0].isGuest, true);
    assert.equal('guestTokenHash' in ordPendingList.json.orders[0], false);
    assert.equal('licenseCode' in ordPendingList.json.orders[0], false);

    // 7. Super-Admin Portal JWT confirms pending order & revokes license
    const confPending = await srv.requestJson(
      'POST',
      '/api/v1/orders/confirm',
      { orderId: pendingOrderId, externalTxnId: 'WX-ADMIN-CONF-999' },
      portalAdminHeaders
    );
    assert.equal(confPending.status, 200);
    assert.equal(confPending.json.order.status, 'paid');
    const newLicId = confPending.json.license.licenseId;

    const revByPortalAdmin = await srv.requestJson(
      'POST',
      '/api/v1/license/revoke',
      { licenseId: newLicId, reason: 'admin_console_revoke_test' },
      portalAdminHeaders
    );
    assert.equal(revByPortalAdmin.status, 200);
    assert.equal(revByPortalAdmin.json.revoked, true);
  } finally {
    await srv.close();
  }
});

test('Portal JWT pre-check blocks upstream fetch amplification & admin routes enforce sensitive rate-limiting', async () => {
  const nowMs = 1_776_000_000_000;
  const nowSec = Math.floor(nowMs / 1000);
  const makeFakeJwt = (header, payload, sig = 'c2lnbmF0dXJlMTIz') => {
    const h = Buffer.from(JSON.stringify(header), 'utf8').toString('base64url');
    const p = Buffer.from(JSON.stringify(payload), 'utf8').toString('base64url');
    return `${h}.${p}.${sig}`;
  };

  const validPortalJwt = makeFakeJwt({ alg: 'HS256', typ: 'JWT' }, { sub: 'admin-1', exp: nowSec + 600 });
  const expiredPortalJwt = makeFakeJwt({ alg: 'HS256', typ: 'JWT' }, { sub: 'admin-1', exp: nowSec - 10 });
  const noneAlgJwt = makeFakeJwt({ alg: 'none', typ: 'JWT' }, { sub: 'admin-1', exp: nowSec + 600 });
  const missingAlgJwt = makeFakeJwt({ typ: 'JWT' }, { sub: 'admin-1', exp: nowSec + 600 });
  const badExpJwt = makeFakeJwt({ alg: 'HS256', typ: 'JWT' }, { sub: 'admin-1', exp: 'never' });
  const noExpJwt = makeFakeJwt({ alg: 'HS256', typ: 'JWT' }, { sub: 'admin-1' });
  const oversizedJwt = makeFakeJwt(
    { alg: 'HS256', typ: 'JWT' },
    { sub: 'admin-1', pad: 'x'.repeat(4200), exp: nowSec + 600 }
  );

  // Direct unit checks for looksLikeUnexpiredJwt
  assert.equal(looksLikeUnexpiredJwt('a.b.c', nowMs), false);
  assert.equal(looksLikeUnexpiredJwt('not-a-jwt', nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(`${validPortalJwt}=`, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(expiredPortalJwt, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(noneAlgJwt, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(missingAlgJwt, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(badExpJwt, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(oversizedJwt, nowMs), false);
  assert.equal(looksLikeUnexpiredJwt(validPortalJwt, nowMs), true);
  assert.equal(looksLikeUnexpiredJwt(noExpJwt, nowMs), true);

  // Spin up a real local mock portalProfileUrl server to count upstream HTTP hits
  let upstreamHits = 0;
  const mockPortal = http.createServer((req, res) => {
    upstreamHits++;
    const auth = String(req.headers.authorization || '');
    if (auth === `Bearer ${validPortalJwt}`) {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          code: '00000',
          data: { id: 'admin-1', username: 'portal-super', role: 'SUPER_ADMIN' },
        })
      );
      return;
    }
    res.writeHead(401, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ code: 'A0230', message: 'invalid token' }));
  });
  await new Promise((resolve) => mockPortal.listen(0, '127.0.0.1', resolve));
  const mockPortalUrl = `http://127.0.0.1:${mockPortal.address().port}/api/v1/user/profile`;

  const rsaKey = createTestRsaKey('fwpt-precheck-key');
  const expiredOneIdJwt = signTestOneIdJwt(rsaKey, {
    sub: 'usr_expired_01',
    role: 'user',
    exp: nowSec - 60,
    _nowMs: nowMs,
  });

  // Server 1: verify 0 upstream fetches for malformed/expired tokens & 1 hit + cache for valid Portal JWT
  const srv = await startTestServer({
    now: () => nowMs,
    portalProfileUrl: mockPortalUrl,
    jwksProvider: async () => ({ keys: [rsaKey.jwk] }),
    disableRateLimit: true,
  });
  // Server 2: verify sensitive rate-limiting on unauthenticated admin routes vs bypass for static & cached portal admins
  const rlSrv = await startTestServer({
    now: () => nowMs,
    portalProfileUrl: mockPortalUrl,
    jwksProvider: async () => ({ keys: [rsaKey.jwk] }),
    disableRateLimit: false,
    rateLimits: { generalPerMin: 60, sensitivePerMin: 3 },
  });

  try {
    for (const badToken of ['a.b.c', 'random-garbage', expiredPortalJwt, noneAlgJwt, missingAlgJwt, oversizedJwt]) {
      const r = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, {
        Authorization: `Bearer ${badToken}`,
      });
      assert.equal(r.status, 401);
      assert.equal(r.json.errorCode, 'ADMIN_UNAUTHORIZED');
    }
    // Expired OneID JWT hitting GET /api/v1/orders/:orderId must also NOT amplify to portalProfileUrl
    const expOrderReq = await srv.requestJson('GET', '/api/v1/orders/ORD-20260413-NOPE01', undefined, {
      Authorization: `Bearer ${expiredOneIdJwt}`,
    });
    assert.equal(expOrderReq.status, 401);
    assert.equal(upstreamHits, 0, 'malformed and expired tokens must trigger 0 upstream portal HTTP requests');

    // Valid unexpired Portal Super-Admin JWT triggers exactly 1 upstream fetch and caches for 60s
    const ok1 = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${validPortalJwt}`,
    });
    assert.equal(ok1.status, 200);
    assert.equal(upstreamHits, 1);

    const ok2 = await srv.requestJson('GET', '/api/v1/admin/licenses', undefined, {
      Authorization: `Bearer ${validPortalJwt}`,
    });
    assert.equal(ok2.status, 200);
    assert.equal(upstreamHits, 1, 'second call within 60s must hit cache without upstream HTTP');

    // Sensitive rate-limit check on unauthenticated admin probes (sensitivePerMin = 3 << generalPerMin = 60)
    // First populate rlSrv portal cache with validPortalJwt (1 slot used)
    const primePortal = await rlSrv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${validPortalJwt}`,
    });
    assert.equal(primePortal.status, 200);
    assert.equal(upstreamHits, 2);

    // Next 2 unauthenticated admin probes consume slots 2 and 3 -> 401
    const p2 = await rlSrv.requestJson('GET', '/api/v1/admin/licenses');
    assert.equal(p2.status, 401);
    const p3 = await rlSrv.requestJson('POST', '/api/v1/orders/confirm', { orderId: 'ORD-FAKE' });
    assert.equal(p3.status, 401);

    // 4th unauthenticated probe across sensitive admin routes MUST hit 429 RATE_LIMITED!
    const p4 = await rlSrv.requestJson('POST', '/api/v1/license/issue', { tier: 'pro_lifetime' });
    assert.equal(p4.status, 429);
    assert.equal(p4.json.errorCode, 'RATE_LIMITED');

    const p5 = await rlSrv.requestJson('POST', '/api/v1/license/revoke', { licenseId: 'LIC-FAKE' });
    assert.equal(p5.status, 429);

    const p6 = await rlSrv.requestJson('GET', '/api/v1/admin/orders');
    assert.equal(p6.status, 429);

    const p7 = await rlSrv.requestJson('POST', '/api/v1/admin/devices/unbind', {
      licenseId: 'LIC-FAKE',
      deviceIdHash: 'a'.repeat(64),
    });
    assert.equal(p7.status, 429);

    // Static admin and cached portal super-admin MUST still bypass rate limits cleanly
    const staticOk = await rlSrv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${ADMIN_TOKEN}`,
    });
    assert.equal(staticOk.status, 200);

    const cachedPortalOk = await rlSrv.requestJson('GET', '/api/v1/admin/overview', undefined, {
      Authorization: `Bearer ${validPortalJwt}`,
    });
    assert.equal(cachedPortalOk.status, 200);
    assert.equal(upstreamHits, 2, 'cached portal admin bypasses both upstream fetch and rate limit');
  } finally {
    await rlSrv.close();
    await srv.close();
    await new Promise((resolve) => mockPortal.close(resolve));
  }
});

test('v1.4.0 Multi-year & batch code issuance (1y/2y/3y-auto-lifetime/strict-3y/batch-5) & first-activation countdown', async () => {
  const startMs = Date.UTC(2026, 6, 1, 0, 0, 0);
  let clockMs = startMs;
  const srv = await startTestServer({ now: () => clockMs });
  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };

  try {
    // 1. 1-year code defaults to startOnFirstActivation=true (unactivated, expiresAt=0)
    const y1 = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 1 }, adminHeaders);
    assert.equal(y1.status, 201);
    assert.equal(y1.json.quantity, 1);
    assert.equal(y1.json.tier, 'pro_yearly');
    assert.equal(y1.json.status, 'unactivated');
    assert.equal(y1.json.durationYears, 1);
    assert.equal(y1.json.durationDays, YEAR_DURATION_DAYS);
    assert.equal(y1.json.cumulativeYears, 1);
    assert.equal(y1.json.autoUpgradedToLifetime, false);
    assert.equal(y1.json.startOnFirstActivation, true);
    assert.equal(y1.json.expiresAt, 0);
    assert.equal(y1.json.codes.length, 1);

    // /license/verify clearly reports unactivated stock code
    const verUnact = await srv.requestJson('POST', '/api/v1/license/verify', { licenseCode: y1.json.licenseCode });
    assert.equal(verUnact.status, 200);
    assert.equal(verUnact.json.valid, true);
    assert.equal(verUnact.json.unactivated, true);
    assert.equal(verUnact.json.status, 'unactivated');
    assert.equal(verUnact.json.expiresAt, 0);

    // Advance 40 days BEFORE first activation -> countdown starts on Day 40, NOT Day 0!
    clockMs = startMs + 40 * MS_PER_DAY;
    const act1 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: y1.json.licenseCode,
      deviceId: 'hw2-countdown-dev-1',
    });
    assert.equal(act1.status, 200);
    assert.equal(act1.json.activated, true);
    assert.equal(act1.json.firstActivatedAt, clockMs);
    const anchoredExpiry = clockMs + YEAR_DURATION_DAYS * MS_PER_DAY;
    assert.equal(act1.json.expiresAt, anchoredExpiry);
    const tok1 = verifyLicenseToken(act1.json.licenseToken, srv.app.publicKeyRaw, {
      deviceId: 'hw2-countdown-dev-1',
      nowMs: clockMs,
    });
    assert.equal(tok1.valid, true);
    assert.equal(tok1.payload.durationYears, 1);
    assert.equal(tok1.payload.cumulativeYears, 1);

    // Advance 20 more days -> 2nd device activating same code does NOT reset anchored expiry!
    clockMs = startMs + 60 * MS_PER_DAY;
    const act2 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: y1.json.licenseCode,
      deviceId: 'hw2-countdown-dev-2',
    });
    assert.equal(act2.status, 200);
    assert.equal(act2.json.expiresAt, anchoredExpiry);
    assert.equal(act2.json.activeDeviceCount, 2);

    // 2. 2-year code (730d unactivated)
    const y2 = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 2 }, adminHeaders);
    assert.equal(y2.status, 201);
    assert.equal(y2.json.tier, 'pro_yearly');
    assert.equal(y2.json.durationYears, 2);
    assert.equal(y2.json.durationDays, 730);
    assert.equal(y2.json.status, 'unactivated');

    // 3. 3-year code with default autoUpgradeOnThreeYears=true -> minted directly as pro_lifetime!
    const y3Auto = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 3 }, adminHeaders);
    assert.equal(y3Auto.status, 201);
    assert.equal(y3Auto.json.tier, 'pro_lifetime');
    assert.equal(y3Auto.json.productId, PRODUCT_ID_LIFETIME);
    assert.equal(y3Auto.json.expiresAt, 0);
    assert.equal(y3Auto.json.durationYears, 3);
    assert.equal(y3Auto.json.cumulativeYears, 3);
    assert.equal(y3Auto.json.autoUpgradedToLifetime, true);
    assert.equal(y3Auto.json.startOnFirstActivation, false);
    assert.equal(y3Auto.json.status, 'active');

    // 4. Strict 3-year code with autoUpgradeOnThreeYears=false -> stays pro_yearly (1095d)!
    const y3Strict = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { durationYears: 3, autoUpgradeOnThreeYears: false },
      adminHeaders
    );
    assert.equal(y3Strict.status, 201);
    assert.equal(y3Strict.json.tier, 'pro_yearly');
    assert.equal(y3Strict.json.durationYears, 3);
    assert.equal(y3Strict.json.durationDays, 1095);
    assert.equal(y3Strict.json.autoUpgradedToLifetime, false);
    assert.equal(y3Strict.json.status, 'unactivated');

    // 5. Batch generation (quantity = 5) & validation rejections
    const badBatchDev = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { durationYears: 1, quantity: 3, deviceId: 'hw2-not-allowed' },
      adminHeaders
    );
    assert.equal(badBatchDev.status, 400);
    assert.equal(badBatchDev.json.errorCode, 'INVALID_BATCH_OPTIONS');

    const badBatchCap = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { durationYears: 1, quantity: MAX_BATCH_ISSUE_QUANTITY + 1 },
      adminHeaders
    );
    assert.equal(badBatchCap.status, 400);
    assert.equal(badBatchCap.json.errorCode, 'INVALID_QUANTITY');

    const batch5 = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { durationYears: 1, quantity: 5, licenseeHint: 'batch-promo' },
      adminHeaders
    );
    assert.equal(batch5.status, 201);
    assert.equal(batch5.json.quantity, 5);
    assert.equal(batch5.json.codes.length, 5);
    const uniqueCodes = new Set(batch5.json.codes.map((c) => c.licenseCode));
    const uniqueIds = new Set(batch5.json.codes.map((c) => c.licenseId));
    assert.equal(uniqueCodes.size, 5);
    assert.equal(uniqueIds.size, 5);
    assert.equal(batch5.json.licenseCode, batch5.json.codes[0].licenseCode);
  } finally {
    await srv.close();
  }
});

test('v1.4.0 Path 1 Account order stacking (1y+1y+1y -> auto-permanent) + expired-token heartbeat refresh + refund rollback', async () => {
  const startMs = Date.UTC(2026, 7, 1, 0, 0, 0);
  let clockMs = startMs;
  const rsaKey = createTestRsaKey('fwpt-stack-1');
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
  });
  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const aliceJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_stack_alice', email: 'stack@fwpt.cn', _nowMs: clockMs });

  try {
    // Year 1 order
    const o1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(o1.status, 201);
    assert.equal(o1.json.order.amountFen, 1100);
    const c1 = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: o1.json.order.orderId }, adminHeaders);
    assert.equal(c1.status, 200);
    assert.equal(c1.json.stacked, false);
    assert.equal(c1.json.license.tier, 'pro_yearly');
    assert.equal(c1.json.license.cumulativeYears, 1);
    const primaryLicId = c1.json.license.licenseId;
    const year1Expiry = c1.json.license.expiresAt;

    // Bind Alice's laptop -> receives 1-year token
    const devAct = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-stack-laptop-1', deviceLabel: 'Alice Laptop', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(devAct.status, 200);
    const oldYear1Token = devAct.json.licenseToken;

    // Year 2 order (10 days later) -> stacks onto SAME licenseId, extends to 2 years!
    clockMs = startMs + 10 * MS_PER_DAY;
    const o2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'alipay' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    const c2 = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: o2.json.order.orderId }, adminHeaders);
    assert.equal(c2.status, 200);
    assert.equal(c2.json.stacked, true);
    assert.equal(c2.json.upgradedToLifetime, false);
    assert.equal(c2.json.license.licenseId, primaryLicId);
    assert.equal(c2.json.license.tier, 'pro_yearly');
    assert.equal(c2.json.license.cumulativeYears, 2);
    assert.equal(c2.json.license.expiresAt, year1Expiry + YEAR_DURATION_DAYS * MS_PER_DAY);

    // Year 3 order (400 days later — AFTER oldYear1Token's expiresAt!) -> AUTO-UPGRADES to pro_lifetime!
    clockMs = startMs + 400 * MS_PER_DAY;
    const o3 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    const c3 = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: o3.json.order.orderId }, adminHeaders);
    assert.equal(c3.status, 200);
    assert.equal(c3.json.stacked, true);
    assert.equal(c3.json.upgradedToLifetime, true);
    assert.equal(c3.json.order.upgradedToLifetime, true);
    assert.equal(c3.json.order.cumulativeYearsAfter, 3);
    assert.equal(c3.json.license.licenseId, primaryLicId);
    assert.equal(c3.json.license.tier, 'pro_lifetime');
    assert.equal(c3.json.license.expiresAt, 0);
    assert.equal(c3.json.license.autoUpgradedToLifetime, true);
    assert.equal(c3.json.license.cumulativeYears, 3);

    // Heartbeat using EXPIRED oldYear1Token refreshes seamlessly into pro_lifetime instead of revoking!
    const hbUpgraded = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: oldYear1Token,
      deviceId: 'hw2-stack-laptop-1',
    });
    assert.equal(hbUpgraded.status, 200);
    assert.equal(hbUpgraded.json.action, 'refresh');
    assert.equal(hbUpgraded.json.tier, 'pro_lifetime');
    assert.equal(hbUpgraded.json.autoUpgradedToLifetime, true);
    assert.equal(hbUpgraded.json.cumulativeYears, 3);
    const verUpgraded = verifyLicenseToken(hbUpgraded.json.licenseToken, srv.app.publicKeyRaw, {
      deviceId: 'hw2-stack-laptop-1',
      nowMs: clockMs,
    });
    assert.equal(verUpgraded.valid, true);
    assert.equal(verUpgraded.payload.tier, 'pro_lifetime');
    assert.equal(verUpgraded.payload.autoUpgradedToLifetime, true);
    assert.equal(verUpgraded.payload.cumulativeYears, 3);

    // Refund 3rd order -> cleanly reverts from pro_lifetime back to 2-year pro_yearly (keeps device bound)!
    const ref3 = await srv.requestJson(
      'POST',
      '/api/v1/webhooks/payment',
      { event: 'refund', orderId: o3.json.order.orderId, reason: 'user_refund_3rd' },
      adminHeaders
    );
    assert.equal(ref3.status, 200);
    assert.equal(ref3.json.downgradedFromLifetime, true);
    assert.equal(ref3.json.revokedLicenseId, '');
    assert.equal(ref3.json.license.tier, 'pro_yearly');
    assert.equal(ref3.json.license.autoUpgradedToLifetime, false);
    assert.equal(ref3.json.license.cumulativeYears, 2);
    assert.equal(ref3.json.license.expiresAt, startMs + 730 * MS_PER_DAY);
    assert.equal(ref3.json.license.activeDevicesCount, 1);

    // Next heartbeat reflects reverted 2y pro_yearly cleanly
    const hbReverted = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: hbUpgraded.json.licenseToken,
      deviceId: 'hw2-stack-laptop-1',
    });
    assert.equal(hbReverted.status, 200);
    assert.equal(hbReverted.json.action, 'refresh');
    assert.equal(hbReverted.json.tier, 'pro_yearly');
    assert.equal(hbReverted.json.cumulativeYears, 2);

    // Refund 2nd and 1st orders -> full revoke once 0 active contributions remain
    const ref2 = await srv.requestJson(
      'POST',
      '/api/v1/webhooks/payment',
      { event: 'refund', orderId: o2.json.order.orderId },
      adminHeaders
    );
    assert.equal(ref2.status, 200);
    assert.equal(ref2.json.license.cumulativeYears, 1);
    assert.equal(ref2.json.revokedLicenseId, '');

    const ref1 = await srv.requestJson(
      'POST',
      '/api/v1/webhooks/payment',
      { event: 'refund', orderId: o1.json.order.orderId },
      adminHeaders
    );
    assert.equal(ref1.status, 200);
    assert.equal(ref1.json.revokedLicenseId, primaryLicId);
    assert.equal(ref1.json.license.status, 'revoked');
  } finally {
    await srv.close();
  }
});

test('v1.4.0 Path 2 Account claim-code stacking (1y + 2y -> auto-permanent) & Path 3 Guest existingLicenseToken stacking + Admin telemetry', async () => {
  const startMs = Date.UTC(2026, 8, 1, 0, 0, 0);
  let clockMs = startMs;
  const rsaKey = createTestRsaKey('fwpt-stack-2');
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
  });
  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const bobJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_stack_bob', email: 'bob@fwpt.cn', _nowMs: clockMs });

  try {
    // --- Path 2: Account claim-code stacking (1y + 2y = 3y -> pro_lifetime) ---
    const code1y = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 1 }, adminHeaders);
    const code2y = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 2 }, adminHeaders);

    // Activate code2y on a laptop first to verify device carry-over during merge
    const act2y = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: code2y.json.licenseCode,
      deviceId: 'hw2-bob-carried-dev',
      deviceLabel: 'Bob Studio Mac',
      platform: 'macos',
    });
    assert.equal(act2y.status, 200);
    const carriedToken = act2y.json.licenseToken;

    // Claim 1y code into Bob's account (stays unactivated until activated or upgraded)
    const claim1 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: code1y.json.licenseCode },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(claim1.status, 200);
    assert.equal(claim1.json.merged, false);
    assert.equal(claim1.json.license.status, 'unactivated');

    // Claim 2y code into Bob's account -> merges into primary 1y, reaches 3y -> AUTO-UPGRADES to pro_lifetime!
    const claim2 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: code2y.json.licenseCode },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(claim2.status, 200);
    assert.equal(claim2.json.merged, true);
    assert.equal(claim2.json.autoUpgradedToLifetime, true);
    assert.equal(claim2.json.cumulativeYears, 3);
    assert.equal(claim2.json.license.tier, 'pro_lifetime');
    assert.equal(claim2.json.license.activeDevicesCount, 1, 'bound device must carry over on merge');
    assert.match(claim2.json.message, /自动升级为永久专业版/);

    // Merged code cannot be reclaimed or reactivated (409 LICENSE_ALREADY_MERGED)
    const reclaimMerged = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: code2y.json.licenseCode },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(reclaimMerged.status, 409);
    assert.equal(reclaimMerged.json.errorCode, 'LICENSE_ALREADY_MERGED');

    const reactivateMerged = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: code2y.json.licenseCode,
      deviceId: 'hw2-random-pc',
    });
    assert.equal(reactivateMerged.status, 409);
    assert.equal(reactivateMerged.json.errorCode, 'LICENSE_ALREADY_MERGED');

    // /license/verify clearly reports merged code
    const verMerged = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseCode: code2y.json.licenseCode,
    });
    assert.equal(verMerged.status, 200);
    assert.equal(verMerged.json.valid, false);
    assert.equal(verMerged.json.merged, true);
    assert.equal(verMerged.json.status, 'merged');
    assert.equal(verMerged.json.mergedIntoLicenseId, code1y.json.licenseId);

    // Heartbeat from carried-over device follows mergedIntoLicenseId and refreshes as pro_lifetime!
    const hbCarried = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: carriedToken,
      deviceId: 'hw2-bob-carried-dev',
    });
    assert.equal(hbCarried.status, 200);
    assert.equal(hbCarried.json.action, 'refresh');
    assert.equal(hbCarried.json.licenseId, code1y.json.licenseId);
    assert.equal(hbCarried.json.tier, 'pro_lifetime');

    // --- Path 3: Guest device stacking via existingLicenseToken (1y + 1y + 1y -> pro_lifetime) ---
    const gBatch = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { durationYears: 1, quantity: 3 },
      adminHeaders
    );
    const [gCode1, gCode2, gCode3] = gBatch.json.codes.map((c) => c.licenseCode);
    const guestDev = 'hw2-guest-stack-pc-1';

    const gAct1 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: gCode1,
      deviceId: guestDev,
    });
    assert.equal(gAct1.status, 200);
    assert.equal(gAct1.json.stacked, false);
    assert.equal(gAct1.json.cumulativeYears, 1);

    // Idempotent re-entry of SAME code with existingLicenseToken must NEVER double-stack!
    const gAct1Replay = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: gCode1,
      deviceId: guestDev,
      existingLicenseToken: gAct1.json.licenseToken,
    });
    assert.equal(gAct1Replay.status, 200);
    assert.equal(gAct1Replay.json.stacked, false);
    assert.equal(gAct1Replay.json.cumulativeYears, 1);

    // Enter 2nd 1y code with existingLicenseToken -> stacks to 2y!
    const gAct2 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: gCode2,
      deviceId: guestDev,
      existingLicenseToken: gAct1.json.licenseToken,
    });
    assert.equal(gAct2.status, 200);
    assert.equal(gAct2.json.stacked, true);
    assert.equal(gAct2.json.autoUpgradedToLifetime, false);
    assert.equal(gAct2.json.cumulativeYears, 2);
    assert.equal(gAct2.json.licenseId, gAct1.json.licenseId);

    // Enter 3rd 1y code with existingLicenseToken -> AUTO-UPGRADES to pro_lifetime!
    const gAct3 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: gCode3,
      deviceId: guestDev,
      existingLicenseToken: gAct2.json.licenseToken,
    });
    assert.equal(gAct3.status, 200);
    assert.equal(gAct3.json.stacked, true);
    assert.equal(gAct3.json.autoUpgradedToLifetime, true);
    assert.equal(gAct3.json.cumulativeYears, 3);
    assert.equal(gAct3.json.tier, 'pro_lifetime');
    assert.equal(gAct3.json.expiresAt, 0);
    assert.match(gAct3.json.message, /自动升级为永久专业版/);

    // Also mint 2 unactivated stock codes to verify Admin Overview & status filters
    await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 1, quantity: 2 }, adminHeaders);

    const ov = await srv.requestJson('GET', '/api/v1/admin/overview', undefined, adminHeaders);
    assert.equal(ov.status, 200);
    const s = ov.json.summary;
    assert.equal(s.totalLicenses, 7);
    assert.equal(s.activeLicenses, 2);
    assert.equal(s.unactivatedLicenses, 2);
    assert.equal(s.mergedLicenses, 3);
    assert.equal(s.autoUpgradedLifetimeLicenses, 2);
    assert.equal(s.paidCustomerCount, 2, 'merged & unactivated stock codes must not double-count paid customers');
    assert.equal(s.activePaidCustomerCount, 2);

    const unactList = await srv.requestJson('GET', '/api/v1/admin/licenses?status=unactivated', undefined, adminHeaders);
    assert.equal(unactList.status, 200);
    assert.equal(unactList.json.filtered, 2);

    const mergedList = await srv.requestJson('GET', '/api/v1/admin/licenses?status=merged', undefined, adminHeaders);
    assert.equal(mergedList.status, 200);
    assert.equal(mergedList.json.filtered, 3);

    // Account activate-device on an unactivated claimed yearly code starts countdown from activation time
    const charlieJwt = signTestOneIdJwt(rsaKey, { sub: 'usr_charlie', email: 'c@fwpt.cn', _nowMs: clockMs });
    const unactForCharlie = await srv.requestJson('POST', '/api/v1/license/issue', { durationYears: 1 }, adminHeaders);
    assert.equal(unactForCharlie.json.status, 'unactivated');
    await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: unactForCharlie.json.licenseCode },
      { Authorization: `Bearer ${charlieJwt}` }
    );
    clockMs = startMs + 15 * MS_PER_DAY;
    const charlieJwtLater = signTestOneIdJwt(rsaKey, { sub: 'usr_charlie', email: 'c@fwpt.cn', _nowMs: clockMs });
    const charlieAct = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'hw2-charlie-pc-1', deviceLabel: 'Charlie PC', platform: 'windows' },
      { Authorization: `Bearer ${charlieJwtLater}` }
    );
    assert.equal(charlieAct.status, 200);
    assert.equal(charlieAct.json.activated, true);
    assert.equal(charlieAct.json.firstActivatedAt, clockMs);
    assert.equal(charlieAct.json.expiresAt, clockMs + YEAR_DURATION_DAYS * MS_PER_DAY);

    // Regression #1 (P1): Custom-days code (180d) claimed to account emits integer u32 durationYears/cumulativeYears for Rust serde
    const custom180 = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_yearly', durationDays: 180 },
      adminHeaders
    );
    assert.equal(custom180.status, 201);
    const danaJwt = signTestOneIdJwt(rsaKey, { sub: 'usr_dana', email: 'dana@fwpt.cn', _nowMs: clockMs });
    const claim180 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: custom180.json.licenseCode },
      { Authorization: `Bearer ${danaJwt}` }
    );
    assert.equal(claim180.status, 200);
    assert.equal(Number.isInteger(claim180.json.license.durationYears), true);
    assert.equal(Number.isInteger(claim180.json.license.cumulativeYears), true);
    assert.equal(claim180.json.license.durationYears, 0);
    assert.equal(claim180.json.license.cumulativeYears, 0);
    assert.equal(claim180.json.license.durationDays, 180);

    // Regression #2 (P1): Non-contiguous gap renewal (Year 1 in 2026 -> gap -> Year 2 in 2028 -> Year 3 in 2028 -> refund Year 3)
    // must keep paid 2028->2029 Year 2 active instead of anchoring to 2026 + 730d!
    const gapJwt = () =>
      signTestOneIdJwt(rsaKey, { sub: 'usr_gap_renew', email: 'gap@fwpt.cn', _nowMs: clockMs });
    const gapStart = Date.UTC(2026, 0, 1, 0, 0, 0);
    clockMs = gapStart;
    const go1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${gapJwt()}` }
    );
    await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: go1.json.order.orderId }, adminHeaders);

    // Skip 2027 (Year 1 expired at gapStart + 365d), renew Year 2 at gapStart + 730d (valid until gapStart + 1095d)
    const gapRenewMs = gapStart + 730 * MS_PER_DAY;
    clockMs = gapRenewMs;
    const go2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${gapJwt()}` }
    );
    const gc2 = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: go2.json.order.orderId }, adminHeaders);
    assert.equal(gc2.json.license.expiresAt, gapRenewMs + YEAR_DURATION_DAYS * MS_PER_DAY);

    // Buy Year 3 ten days later -> auto-upgrades to permanent, then refund Year 3
    clockMs = gapRenewMs + 10 * MS_PER_DAY;
    const go3 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'pro_yearly', payChannel: 'wechat' },
      { Authorization: `Bearer ${gapJwt()}` }
    );
    const gc3 = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: go3.json.order.orderId }, adminHeaders);
    assert.equal(gc3.json.upgradedToLifetime, true);

    const gRef3 = await srv.requestJson(
      'POST',
      '/api/v1/webhooks/payment',
      { event: 'refund', orderId: go3.json.order.orderId, reason: 'gap_refund_3rd' },
      adminHeaders
    );
    assert.equal(gRef3.status, 200);
    assert.equal(gRef3.json.downgradedFromLifetime, true);
    assert.equal(gRef3.json.license.tier, 'pro_yearly');
    assert.equal(gRef3.json.license.status, 'active');
    assert.equal(
      gRef3.json.license.expiresAt,
      gapRenewMs + YEAR_DURATION_DAYS * MS_PER_DAY,
      'gap renewal refund must preserve paid 2028->2029 Year 2 expiry'
    );

    // Regression #3 (P2): /api/v1/license/deactivate with ONLY a merged licenseCode follows mergedIntoLicenseId to unbind primary!
    const deactViaMergedCode = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseCode: gCode3,
      deviceId: guestDev,
    });
    assert.equal(deactViaMergedCode.status, 200);
    assert.equal(deactViaMergedCode.json.removed, true);
    assert.equal(deactViaMergedCode.json.licenseId, gAct1.json.licenseId);
    assert.equal(deactViaMergedCode.json.activeDeviceCount, 0);
  } finally {
    await srv.close();
  }

  // Backward compatibility: loading a legacy v1.3 licenses.json lacking v1.4.0 fields populates safe defaults
  const legacyDir = fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-legacy-v13-'));
  const legacyPath = path.join(legacyDir, 'licenses.json');
  const legacyStart = Date.UTC(2026, 5, 1, 0, 0, 0);
  const legacyCode = 'PS-LEGC-1234-ABCD-5678';
  const legacyCodeHash = crypto.createHash('sha256').update(legacyCode).digest('hex');
  fs.writeFileSync(
    legacyPath,
    JSON.stringify({
      schemaVersion: 2,
      serverVersion: '1.3.0',
      updatedAt: legacyStart,
      records: [
        {
          licenseId: 'LIC-2026-LEGACY01',
          codeHash: legacyCodeHash,
          codeMasked: '***5678',
          productId: PRODUCT_ID_YEARLY,
          tier: 'pro_yearly',
          planScope: 'desktop',
          accountId: 'usr_legacy',
          source: 'order',
          issuedAt: legacyStart,
          expiresAt: legacyStart + 365 * MS_PER_DAY,
          maxDevices: 3,
          activeDevices: [],
          unbindHistory: [],
          status: 'active',
          revokedAt: 0,
          revokedReason: '',
          licenseeHint: 'legacy@fwpt.cn',
          orderRefMasked: '***0001',
          orderId: 'ORD-20260601-LEG001',
          huaweiPurchaseHash: '',
          updatedAt: legacyStart,
        },
      ],
      orders: [],
    }),
    'utf8'
  );
  const legacySrv = await startTestServer({
    tmpDir: legacyDir,
    storePath: legacyPath,
    now: () => legacyStart + 10 * MS_PER_DAY,
  });
  try {
    const rec = legacySrv.app.store.getById('LIC-2026-LEGACY01');
    assert.ok(rec);
    assert.equal(rec.durationYears, 1);
    assert.equal(rec.durationDays, 365);
    assert.equal(rec.cumulativeYears, 1);
    assert.equal(rec.autoUpgradedToLifetime, false);
    assert.equal(rec.autoUpgradeOnThreeYears, true);
    assert.equal(rec.startOnFirstActivation, false);
    assert.equal(rec.mergedIntoLicenseId, '');
    assert.deepEqual(rec.contributions, []);
  } finally {
    await legacySrv.close();
  }
});

test('v1.8.4 security: unconfigured Huawei IAP verifier rejects with 503 and merged license unbind resolves cleanly for admin & account', async () => {
  const clockMs = 1_766_000_000_000;
  const rsaKey = createTestRsaKey('fwpt-sec-184');
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
  });
  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const userJwt = signTestOneIdJwt(rsaKey, { sub: 'usr_merge_unbind', email: 'merge@fwpt.cn', _nowMs: clockMs });

  try {
    // 1. Without PINSHOT_HUAWEI_IAP_PUBLIC_KEY_PEM / BRIDGE_SECRET, cross-platform IAP sync fails closed (503)
    const noVerifierRes = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'arbitrary-token-should-fail-closed',
        productId: PRODUCT_ID_ALL_LIFETIME,
        orderId: 'HW-NO-CONF',
      },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(noVerifierRes.status, 503);
    assert.equal(noVerifierRes.json.errorCode, 'IAP_VERIFIER_NOT_CONFIGURED');
    assert.equal(srv.app.store.size(), 0);

    // 2. Issue two yearly codes, claim both onto the same account so code2 merges into code1, bind 2 devices
    const issue1 = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_yearly', durationYears: 1 },
      adminHeaders
    );
    assert.equal(issue1.status, 201);
    const issue2 = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_yearly', durationYears: 1 },
      adminHeaders
    );
    assert.equal(issue2.status, 201);

    const claim1 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: issue1.json.licenseCode },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(claim1.status, 200);
    const primaryLicId = claim1.json.license.licenseId;

    const claim2 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: issue2.json.licenseCode },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(claim2.status, 200);
    const mergedLicId = issue2.json.licenseId;
    assert.equal(srv.app.store.getById(mergedLicId)?.status, 'merged');
    assert.equal(srv.app.store.getById(mergedLicId)?.mergedIntoLicenseId, primaryLicId);

    const actA = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'dev-merge-a', deviceName: 'PC-A' },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(actA.status, 200);
    const actB = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: 'dev-merge-b', deviceName: 'PC-B' },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(actB.status, 200);

    const primaryRec = srv.app.store.getById(primaryLicId);
    assert.equal(primaryRec.activeDevices.length, 2);
    const hashA = primaryRec.activeDevices[0].deviceIdHash;
    const hashB = primaryRec.activeDevices[1].deviceIdHash;

    // 3. Admin unbind via merged licenseId must NOT throw 500 TypeError
    const adminUnbind = await srv.requestJson(
      'POST',
      '/api/v1/admin/devices/unbind',
      { licenseId: mergedLicId, deviceIdHash: hashA },
      adminHeaders
    );
    assert.equal(adminUnbind.status, 200);
    assert.equal(adminUnbind.json.ok, true);

    // 4. Account unbind via merged licenseId must follow merge pointer cleanly
    const acctUnbind = await srv.requestJson(
      'POST',
      '/api/v1/account/unbind-device',
      { licenseId: mergedLicId, deviceIdHash: hashB },
      { Authorization: `Bearer ${userJwt}` }
    );
    assert.equal(acctUnbind.status, 200);
    assert.equal(acctUnbind.json.removed, true);
    assert.equal(acctUnbind.json.licenseId, primaryLicId);
    assert.equal(srv.app.store.getById(primaryLicId).activeDevices.length, 0);
  } finally {
    await srv.close();
  }
});

test('ledger: touch() coalesces heartbeat writes, flushPending() persists them, orders indexed by account', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-ledger-touch-'));
  const storePath = path.join(dir, 'licenses.json');
  try {
    const store = new LicenseLedgerStore(storePath, () => 1_765_000_000_000, { deferredSaveMs: 60_000 });
    const record = {
      licenseId: 'lic_touch_1',
      tier: 'pro_lifetime',
      status: 'active',
      codeHash: 'hash_touch_1',
      activeDevices: [{ deviceIdHash: 'a'.repeat(64), deviceIdMasked: 'dev***1', lastSeenAt: 1 }],
      updatedAt: 1,
    };
    store.upsert(record);
    const writtenAfterUpsert = fs.readFileSync(storePath, 'utf8');

    // Heartbeat-style bookkeeping: memory updated, disk untouched until flush.
    record.activeDevices[0].lastSeenAt = 42;
    store.touch(record);
    assert.equal(store.hasPendingSave(), true);
    assert.equal(fs.readFileSync(storePath, 'utf8'), writtenAfterUpsert);

    store.flushPending();
    assert.equal(store.hasPendingSave(), false);
    const reloaded = new LicenseLedgerStore(storePath);
    assert.equal(reloaded.getById('lic_touch_1').activeDevices[0].lastSeenAt, 42);

    // A full save (any grant/revoke) also covers held-back bookkeeping and cancels the timer.
    record.activeDevices[0].lastSeenAt = 43;
    store.touch(record);
    store.upsertOrder({ orderId: 'ord_a1', accountId: 'acct_a', createdAt: 10, status: 'pending' });
    assert.equal(store.hasPendingSave(), false);
    assert.equal(new LicenseLedgerStore(storePath).getById('lic_touch_1').activeDevices[0].lastSeenAt, 43);

    // Per-account order index: new, moved and reloaded orders.
    store.upsertOrder({ orderId: 'ord_a2', accountId: 'acct_a', createdAt: 20, status: 'pending' });
    store.upsertOrder({ orderId: 'ord_b1', accountId: 'acct_b', createdAt: 15, status: 'pending' });
    assert.deepEqual(store.listOrdersByAccountId('acct_a').map((o) => o.orderId), ['ord_a2', 'ord_a1']);
    store.upsertOrder({ orderId: 'ord_b1', accountId: 'acct_a', createdAt: 15, status: 'paid' });
    assert.deepEqual(store.listOrdersByAccountId('acct_a').map((o) => o.orderId), ['ord_a2', 'ord_b1', 'ord_a1']);
    assert.deepEqual(store.listOrdersByAccountId('acct_b'), []);
    const inPlace = store.getOrderById('ord_a2');
    inPlace.accountId = 'acct_c';
    store.setOrder(inPlace);
    assert.deepEqual(store.listOrdersByAccountId('acct_a').map((o) => o.orderId), ['ord_b1', 'ord_a1']);
    assert.deepEqual(store.listOrdersByAccountId('acct_c').map((o) => o.orderId), ['ord_a2']);
    store.saveAtomic();
    const reloadedOrders = new LicenseLedgerStore(storePath);
    assert.deepEqual(reloadedOrders.listOrdersByAccountId('acct_a').map((o) => o.orderId), ['ord_b1', 'ord_a1']);
    assert.deepEqual(reloadedOrders.listOrdersByAccountId('acct_c').map((o) => o.orderId), ['ord_a2']);
    assert.deepEqual(reloadedOrders.listOrdersByAccountId(''), []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('v1.11.0 super-admin full activation code custody (zero disk plaintext), includeCode orders, bind-code & rotate-code', async () => {
  const srv = await startTestServer({ disableRateLimit: true });
  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  try {
    // 1. Newly issued manual license stores encrypted code (zero plaintext on disk) & returns full code to super-admin
    const issued = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_lifetime', maxDevices: 3, licenseeHint: 'custody@fwpt.cn' },
      adminHeaders
    );
    assert.equal(issued.status, 201);
    const fullCode = issued.json.licenseCode;
    const licId = issued.json.licenseId;
    const diskRaw = fs.readFileSync(srv.storePath, 'utf8');
    assert.equal(diskRaw.includes(fullCode), false, 'plaintext licenseCode must never be written to disk');

    const adminList = await srv.requestJson('GET', '/api/v1/admin/licenses', undefined, adminHeaders);
    assert.equal(adminList.status, 200);
    const found = adminList.json.licenses.find((l) => l.licenseId === licId);
    assert.ok(found);
    assert.equal(found.licenseCode, fullCode);
    assert.equal(found.hasFullCode, true);

    // Search by full licenseCode works
    const searchRes = await srv.requestJson(
      'GET',
      `/api/v1/admin/licenses?q=${encodeURIComponent(fullCode)}`,
      undefined,
      adminHeaders
    );
    assert.equal(searchRes.json.licenses.length, 1);
    assert.equal(searchRes.json.licenses[0].licenseId, licId);

    // 2. Paid order exposes full licenseCode only when includeCode=1 is passed
    const ordCreate = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'pro_lifetime',
      payChannel: 'wechat',
      contactEmail: 'buyer@fwpt.cn',
    });
    const orderId = ordCreate.json.order.orderId;
    const ordConfirm = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId }, adminHeaders);
    assert.equal(ordConfirm.status, 200);
    const ordCode = ordConfirm.json.licenseCode;

    const ordNoCode = await srv.requestJson('GET', `/api/v1/admin/orders?q=${orderId}`, undefined, adminHeaders);
    assert.equal('licenseCode' in ordNoCode.json.orders[0], false);
    const ordWithCode = await srv.requestJson(
      'GET',
      `/api/v1/admin/orders?includeCode=1&q=${orderId}`,
      undefined,
      adminHeaders
    );
    assert.equal(ordWithCode.json.orders[0].licenseCode, ordCode);

    // 3. Simulate legacy hash-only record (licenseCodeEnc stripped) -> bind-code verifies SHA-256 & restores full code
    const rawRec = srv.app.store.getById(licId);
    rawRec.licenseCodeEnc = '';
    srv.app.store.upsert(rawRec);
    const beforeBind = await srv.requestJson('GET', `/api/v1/admin/licenses?q=${licId}`, undefined, adminHeaders);
    assert.equal(beforeBind.json.licenses[0].licenseCode, '');
    assert.equal(beforeBind.json.licenses[0].hasFullCode, false);

    const badBind = await srv.requestJson(
      'POST',
      '/api/v1/admin/licenses/bind-code',
      { licenseId: licId, licenseCode: 'PS-WRONG-CODE-1234-5678' },
      adminHeaders
    );
    assert.equal(badBind.status, 400);

    const okBind = await srv.requestJson(
      'POST',
      '/api/v1/admin/licenses/bind-code',
      { licenseId: licId, licenseCode: fullCode },
      adminHeaders
    );
    assert.equal(okBind.status, 200);
    assert.equal(okBind.json.license.licenseCode, fullCode);

    // 4. Bind a device, then rotate-code keeps the device bound while issuing a new full code
    const actRes = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: fullCode,
      deviceId: 'WIN-ROTATE-TEST-DEVICE-001',
      deviceLabel: 'Workstation-01',
      platform: 'windows',
    });
    assert.equal(actRes.status, 200);

    const rotated = await srv.requestJson(
      'POST',
      '/api/v1/admin/licenses/rotate-code',
      { licenseId: licId },
      adminHeaders
    );
    assert.equal(rotated.status, 200);
    assert.notEqual(rotated.json.licenseCode, fullCode);
    assert.match(rotated.json.licenseCode, /^PS-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/);
    assert.equal(rotated.json.license.activeDevicesCount, 1);
    assert.equal(rotated.json.license.devices[0].deviceLabel, 'Workstation-01');
    assert.equal(fs.readFileSync(srv.storePath, 'utf8').includes(rotated.json.licenseCode), false);

    // 5. v1.12.0 update-customer persists customer attribution & searchable via q
    const custUpd = await srv.requestJson(
      'POST',
      '/api/v1/admin/licenses/update-customer',
      {
        licenseId: licId,
        customerName: '王总',
        customerCompany: '福旺科技',
        customerContact: '13800138000 / wechat_wang',
        customerNote: '企业10台年付',
        accountId: 'usr_oneid_10',
      },
      adminHeaders
    );
    assert.equal(custUpd.status, 200);
    assert.equal(custUpd.json.license.customerName, '王总');
    assert.equal(custUpd.json.license.customerCompany, '福旺科技');
    assert.equal(custUpd.json.license.accountId, 'usr_oneid_10');

    const byCompany = await srv.requestJson(
      'GET',
      `/api/v1/admin/licenses?q=${encodeURIComponent('福旺科技')}`,
      undefined,
      adminHeaders
    );
    assert.equal(byCompany.json.licenses.length, 1);
    assert.equal(byCompany.json.licenses[0].licenseId, licId);

    // 6. v1.12.0 rotate-legacy-all converts all hash-only records to full PS- codes keeping devices intact
    const recToLegacy = srv.app.store.getById(licId);
    recToLegacy.licenseCodeEnc = '';
    srv.app.store.upsert(recToLegacy);
    const batchRot = await srv.requestJson(
      'POST',
      '/api/v1/admin/licenses/rotate-legacy-all',
      {},
      adminHeaders
    );
    assert.equal(batchRot.status, 200);
    assert.equal(batchRot.json.rotatedCount, 1);
    assert.match(batchRot.json.rotated[0].licenseCode, /^PS-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/);
    assert.equal(batchRot.json.rotated[0].activeDevicesCount, 1);
    assert.equal(batchRot.json.rotated[0].license.customerName, '王总');
  } finally {
    await srv.close();
  }
});

test('FWPT Unified Suite Pass (FWP-): activate, rolling heartbeat refresh/revoke, and token/code deactivate', async () => {
  const startMs = 1_765_000_000_000;
  let clockMs = startMs;
  const suiteState = {
    licenseId: 'ULIC-FWP-20261218-TEST01',
    revoked: false,
    boundDevices: new Set(),
    maxDevices: 5,
  };
  const srv = await startTestServer({
    now: () => clockMs,
    fwptInquiryFetcher: async (apiPath, payload) => {
      assert.equal(payload.appKey, 'pinshot');
      if (apiPath === '/api/v1/inquiry/license/activate') {
        if (payload.licenseCode !== 'FWP-PASS-TEST-1234-5678') {
          return { ok: false, networkError: false, statusCode: 400, message: '秘钥不存在或不属于当前软件', data: null };
        }
        if (suiteState.revoked) {
          return { ok: false, networkError: false, statusCode: 400, message: '该秘钥已被吊销', data: null };
        }
        suiteState.boundDevices.add(payload.deviceId);
        return {
          ok: true,
          networkError: false,
          statusCode: 200,
          data: {
            activated: true,
            licenseId: suiteState.licenseId,
            appKey: 'pinshot',
            edition: 'suite_life',
            isSuitePass: true,
            customerName: '全家桶用户',
            maxDevices: suiteState.maxDevices,
            activeDevices: suiteState.boundDevices.size,
            expiresAt: null,
          },
        };
      }
      if (apiPath === '/api/v1/inquiry/license/verify') {
        if (suiteState.revoked) {
          return {
            ok: true,
            networkError: false,
            statusCode: 200,
            data: { valid: false, revoked: true, reason: '管理员吊销', licenseId: suiteState.licenseId },
          };
        }
        return {
          ok: true,
          networkError: false,
          statusCode: 200,
          data: {
            valid: true,
            licenseId: suiteState.licenseId,
            isSuitePass: true,
            maxDevices: suiteState.maxDevices,
            activeDevices: suiteState.boundDevices.size,
            deviceBound: suiteState.boundDevices.has(payload.deviceId),
            expiresAt: null,
            customerName: '全家桶用户',
          },
        };
      }
      if (apiPath === '/api/v1/inquiry/license/deactivate') {
        const removed = suiteState.boundDevices.delete(payload.deviceId);
        return {
          ok: true,
          networkError: false,
          statusCode: 200,
          data: {
            deactivated: true,
            removed,
            licenseId: suiteState.licenseId,
            activeDevices: suiteState.boundDevices.size,
          },
        };
      }
      throw new Error(`Unexpected path: ${apiPath}`);
    },
  });
  try {
    const devId = 'hw2-fwpsuite000000000000000000000001';
    const act = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: 'FWP-PASS-TEST-1234-5678',
      deviceId: devId,
      deviceLabel: 'Workstation-A',
      platform: 'windows',
    });
    assert.equal(act.status, 200);
    assert.equal(act.json.ok, true);
    assert.equal(act.json.isSuitePass, true);
    assert.equal(act.json.tier, 'pro_lifetime');
    assert.equal(act.json.planScope, 'all_platforms');
    assert.equal(act.json.maxDevices, 5);
    assert.ok(act.json.licenseToken.startsWith('PINSHOT1.'));
    const tok1 = act.json.licenseToken;

    // Heartbeat 10 days later refreshes rolling 30d lease
    clockMs += 10 * MS_PER_DAY;
    const hb1 = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: tok1,
      deviceId: devId,
    });
    assert.equal(hb1.status, 200);
    assert.equal(hb1.json.action, 'refresh');
    assert.equal(hb1.json.isSuitePass, true);
    assert.ok(hb1.json.leaseExpiresAt > act.json.leaseExpiresAt);

    // Token-based deactivate unbinds seat in inquiry_service
    const deact = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseToken: hb1.json.licenseToken,
      deviceId: devId,
    });
    assert.equal(deact.status, 200);
    assert.equal(deact.json.deactivated, true);
    assert.equal(deact.json.removed, true);
    assert.equal(deact.json.activeDeviceCount, 0);

    // Heartbeat after unbind returns DEVICE_UNBOUND revoke
    const hbAfterUnbind = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: hb1.json.licenseToken,
      deviceId: devId,
    });
    assert.equal(hbAfterUnbind.status, 200);
    assert.equal(hbAfterUnbind.json.action, 'revoke');
    assert.equal(hbAfterUnbind.json.errorCode, 'DEVICE_UNBOUND');

    // Invalid FWP code returns 404
    const bad = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: 'FWP-INVALID-CODE-9999',
      deviceId: devId,
    });
    assert.equal(bad.status, 404);
  } finally {
    await srv.close();
  }
});

test('FWPT Unified Suite Pass (FWP- / FWPT-): account claim-code, anti-hijack, activate-device & heartbeat bridge', async () => {
  const startMs = 1_765_000_000_000;
  let clockMs = startMs;
  const rsaKey = createTestRsaKey('fwpt-suite-claim-k1');
  const suiteCodes = new Map([
    [
      'FWP-SUITE-CLAIM-1111-2222',
      { licenseId: 'ULIC-FWP-CLAIM-001', revoked: false, maxDevices: 5, boundDevices: new Set(), customerName: '全家桶用户A' },
    ],
    [
      'FWPT-SUITE-CLAIM-3333-4444',
      { licenseId: 'ULIC-FWP-CLAIM-002', revoked: false, maxDevices: 5, boundDevices: new Set(), customerName: '全家桶用户B' },
    ],
    [
      'FWP-REVOKED-9999-0000',
      { licenseId: 'ULIC-FWP-REVOKED-003', revoked: true, maxDevices: 5, boundDevices: new Set(), customerName: '已吊销用户' },
    ],
  ]);
  let inquiryOffline = false;
  const srv = await startTestServer({
    now: () => clockMs,
    jwksProvider: async () => ({ keys: [rsaKey.jwk] }),
    fwptInquiryFetcher: async (apiPath, payload) => {
      assert.equal(payload.appKey, 'pinshot');
      if (inquiryOffline) {
        return { ok: false, networkError: true, statusCode: 503, message: '全家桶授权中心连接超时', data: null };
      }
      if (apiPath === '/api/v1/inquiry/license/verify') {
        const entry = payload.licenseCode
          ? suiteCodes.get(String(payload.licenseCode).toUpperCase())
          : [...suiteCodes.values()].find((e) => e.licenseId === payload.licenseId);
        if (!entry) {
          return { ok: true, networkError: false, statusCode: 200, data: { valid: false, reason: '秘钥无效或不属于当前软件' } };
        }
        if (entry.revoked) {
          return {
            ok: true,
            networkError: false,
            statusCode: 200,
            data: { valid: false, revoked: true, reason: '该秘钥已被吊销', licenseId: entry.licenseId },
          };
        }
        return {
          ok: true,
          networkError: false,
          statusCode: 200,
          data: {
            valid: true,
            licenseId: entry.licenseId,
            isSuitePass: true,
            status: 'active',
            maxDevices: entry.maxDevices,
            activeDevices: entry.boundDevices.size,
            deviceBound: payload.deviceId ? entry.boundDevices.has(payload.deviceId) : false,
            expiresAt: null,
            customerName: entry.customerName,
          },
        };
      }
      if (apiPath === '/api/v1/inquiry/license/activate') {
        const entry = suiteCodes.get(String(payload.licenseCode || '').toUpperCase());
        if (!entry) {
          return { ok: false, networkError: false, statusCode: 400, message: '秘钥不存在或不属于当前软件', data: null };
        }
        if (entry.revoked) {
          return { ok: false, networkError: false, statusCode: 400, message: '该秘钥已被吊销', data: null };
        }
        entry.boundDevices.add(payload.deviceId);
        return {
          ok: true,
          networkError: false,
          statusCode: 200,
          data: {
            activated: true,
            licenseId: entry.licenseId,
            appKey: 'pinshot',
            edition: 'suite_all',
            isSuitePass: true,
            customerName: entry.customerName,
            maxDevices: entry.maxDevices,
            activeDevices: entry.boundDevices.size,
            expiresAt: null,
          },
        };
      }
      throw new Error(`Unexpected inquiry path: ${apiPath}`);
    },
  });

  try {
    const aliceJwt = () => signTestOneIdJwt(rsaKey, { sub: 'usr_suite_alice', name: 'Alice', email: 'alice@fwpt.cn', _nowMs: clockMs });
    const bobJwt = () => signTestOneIdJwt(rsaKey, { sub: 'usr_suite_bob', name: 'Bob', email: 'bob@fwpt.cn', _nowMs: clockMs });

    // 1. Alice claims FWP- Unified Suite Pass to her FWPT account
    const claim1 = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'fwp-suite-claim-1111-2222' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(claim1.status, 200);
    assert.equal(claim1.json.ok, true);
    assert.equal(claim1.json.claimed, true);
    assert.equal(claim1.json.isSuitePass, true);
    assert.equal(claim1.json.license.licenseId, 'ULIC-FWP-CLAIM-001');
    assert.equal(claim1.json.license.planScope, 'all_platforms');
    assert.equal(claim1.json.license.isSuitePass, true);

    // 2. Idempotent re-claim by Alice succeeds cleanly
    const claimAgain = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWP-SUITE-CLAIM-1111-2222' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(claimAgain.status, 200);
    assert.equal(claimAgain.json.idempotent, true);

    // 3. Anti-hijack: Bob cannot claim Alice's already-claimed FWP- code (409)
    const hijack = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWP-SUITE-CLAIM-1111-2222' },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(hijack.status, 409);
    assert.equal(hijack.json.errorCode, 'LICENSE_ALREADY_CLAIMED');

    // 4. Bob claims FWPT- prefixed Unified Suite Pass (also supported!)
    const claimFwpt = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWPT-SUITE-CLAIM-3333-4444' },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(claimFwpt.status, 200);
    assert.equal(claimFwpt.json.isSuitePass, true);
    assert.equal(claimFwpt.json.license.licenseId, 'ULIC-FWP-CLAIM-002');

    // 5. Alice activates her desktop via account/activate-device -> bridges seat to inquiry service!
    const aliceDev = 'hw2-alice-suite-device-0000000001';
    const accAct = await srv.requestJson(
      'POST',
      '/api/v1/account/activate-device',
      { deviceId: aliceDev, deviceLabel: 'Alice-PC', platform: 'windows' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(accAct.status, 200);
    assert.equal(accAct.json.activated, true);
    assert.equal(accAct.json.isSuitePass, true);
    assert.ok(accAct.json.licenseToken.startsWith('PINSHOT1.'));
    assert.ok(suiteCodes.get('FWP-SUITE-CLAIM-1111-2222').boundDevices.has(aliceDev));

    // 6. Heartbeat for Alice's account-activated Suite Pass refreshes cleanly (deviceBound=true!)
    clockMs += 5 * MS_PER_DAY;
    const hb = await srv.requestJson('POST', '/api/v1/license/heartbeat', {
      licenseToken: accAct.json.licenseToken,
      deviceId: aliceDev,
    });
    assert.equal(hb.status, 200);
    assert.equal(hb.json.action, 'refresh');
    assert.equal(hb.json.isSuitePass, true);

    // 7. Direct FWPT- activate with mobile device_id field works too
    const mobileAct = await srv.requestJson('POST', '/api/v1/license/activate', {
      code: 'FWPT-SUITE-CLAIM-3333-4444',
      device_id: 'android-device-000000000001',
      platform: 'android',
    });
    assert.equal(mobileAct.status, 200);
    assert.equal(mobileAct.json.activated, true);
    assert.equal(mobileAct.json.isSuitePass, true);

    // 8. Error handling: revoked (403), missing (404), and inquiry offline (503)
    const revClaim = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWP-REVOKED-9999-0000' },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(revClaim.status, 403);
    assert.equal(revClaim.json.errorCode, 'LICENSE_REVOKED');

    const missClaim = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWP-DOES-NOT-EXIST-9999' },
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(missClaim.status, 404);
    assert.equal(missClaim.json.errorCode, 'LICENSE_NOT_FOUND');

    inquiryOffline = true;
    const offlineClaim = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: 'FWP-SUITE-CLAIM-1111-2222' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(offlineClaim.status, 503);
    assert.equal(offlineClaim.json.errorCode, 'SUITE_SERVICE_UNAVAILABLE');
  } finally {
    await srv.close();
  }
});

test('Super-Admin order edit & delete endpoints validate updates and guard paid orders', async () => {
  const srv = await startTestServer();
  const adminHeaders = { 'X-Admin-Token': ADMIN_TOKEN };
  try {
    // 1. Create a pending guest order
    const created = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'pro_lifetime',
      payChannel: 'wechat',
      contactEmail: 'guest@example.com',
    });
    assert.equal(created.status, 201);
    const orderId = created.json.order.orderId;

    // 2. Edit pending order metadata, amount, channel, status, and note
    const upd = await srv.requestJson(
      'POST',
      '/api/v1/admin/orders/update',
      {
        orderId,
        planName: '专业版 · 渠道特惠买断',
        amountYuan: 25.5,
        payChannel: 'alipay',
        contactEmailMasked: 'vip@example.com',
        accountNameMasked: '王先生',
        externalTxnId: 'ALI-20261219-001',
        adminNote: '客服核对后调整金额',
      },
      adminHeaders
    );
    assert.equal(upd.status, 200);
    assert.equal(upd.json.ok, true);
    assert.equal(upd.json.order.planName, '专业版 · 渠道特惠买断');
    assert.equal(upd.json.order.amountFen, 2550);
    assert.equal(upd.json.order.amountYuan, 25.5);
    assert.equal(upd.json.order.payChannel, 'alipay');
    assert.equal(upd.json.order.contactEmailMasked, 'vip@example.com');
    assert.equal(upd.json.order.adminNote, '客服核对后调整金额');

    // 3. Reject marking pending order as paid via raw edit (must use confirm)
    const badPaid = await srv.requestJson(
      'POST',
      '/api/v1/admin/orders/update',
      { orderId, status: 'paid' },
      adminHeaders
    );
    assert.equal(badPaid.status, 400);
    assert.equal(badPaid.json.errorCode, 'USE_CONFIRM_ORDER');

    // 4. Delete pending order succeeds cleanly
    const delPending = await srv.requestJson('POST', '/api/v1/admin/orders/delete', { orderId }, adminHeaders);
    assert.equal(delPending.status, 200);
    assert.equal(delPending.json.deleted, true);

    const listAfterDel = await srv.requestJson('GET', '/api/v1/admin/orders', undefined, adminHeaders);
    assert.equal(listAfterDel.json.orders.some((o) => o.orderId === orderId), false);

    // 5. Paid order with license is protected from accidental delete unless force=true
    const created2 = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'pro_lifetime',
      payChannel: 'wechat',
    });
    const orderId2 = created2.json.order.orderId;
    const conf = await srv.requestJson('POST', '/api/v1/orders/confirm', { orderId: orderId2 }, adminHeaders);
    assert.equal(conf.status, 200);

    const delGuard = await srv.requestJson('POST', '/api/v1/admin/orders/delete', { orderId: orderId2 }, adminHeaders);
    assert.equal(delGuard.status, 409);
    assert.equal(delGuard.json.errorCode, 'ORDER_PAID_HAS_LICENSE');

    const delForce = await srv.requestJson(
      'POST',
      '/api/v1/admin/orders/delete',
      { orderId: orderId2, force: true },
      adminHeaders
    );
    assert.equal(delForce.status, 200);
    assert.equal(delForce.json.deleted, true);
  } finally {
    await srv.close();
  }
});

test('Official Hosted Cloud Share Hub: upload JSON & binary, view analytics, preview=1, spatial pin comments, CSP/XSS safety, team folders & manageToken/OneID delete', async () => {
  let clockMs = 1_766_000_000_000;
  const rsaKey = createTestRsaKey('fwpt-share-key');
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
  });

  try {
    // 1x1 PNG sample bytes
    const pngBytes = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
      'base64'
    );

    // 1. Upload public share with XSS attempt in title & team folderSlug + X-Forwarded-Proto/Host
    const up = await srv.requestJson(
      'POST',
      '/api/v1/shares/upload',
      {
        title: '首页走查 <script>alert("xss")</script>',
        mimeType: 'image/png',
        dataBase64: pngBytes.toString('base64'),
        expiresHours: 24,
        allowDownload: true,
        folderSlug: 'design-sprint-12',
        width: 1920,
        height: 1080,
      },
      {
        'X-Forwarded-Proto': 'https',
        'X-Forwarded-Host': 'fwpt.cn',
      }
    );
    assert.equal(up.status, 201);
    assert.equal(up.json.ok, true);
    assert.match(up.json.shortId, /^[a-zA-Z0-9_-]{8,16}$/);
    assert.equal(up.json.shareUrl, `https://fwpt.cn/pinshot-api/s/${up.json.shortId}`);
    assert.equal(up.json.rawUrl, `https://fwpt.cn/pinshot-api/s/${up.json.shortId}/raw`);
    assert.equal(up.json.folderUrl, 'https://fwpt.cn/pinshot-api/f/design-sprint-12');
    assert.ok(up.json.manageToken.length >= 20);
    assert.equal(up.json.expiresAt, clockMs + 24 * 60 * 60 * 1000);
    const { shortId, manageToken } = up.json;

    // 2. ?preview=1 does NOT increment viewCount; normal GET /s/:id and /pinshot-api/s/:id DO increment
    const prevRes = await fetch(`${srv.baseUrl}/s/${shortId}?preview=1`);
    assert.equal(prevRes.status, 200);
    const prevHtml = await prevRes.text();
    assert.ok(!prevHtml.includes('<script>alert("xss")</script>'), 'XSS title must be escaped');
    assert.ok(prevHtml.includes('&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;'));
    assert.match(prevRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);

    let stats = await srv.requestJson('GET', `/api/v1/shares/${shortId}/stats`);
    assert.equal(stats.status, 200);
    assert.equal(stats.json.viewCount, 0);

    const view1 = await fetch(`${srv.baseUrl}/s/${shortId}`);
    assert.equal(view1.status, 200);
    const view2 = await fetch(`${srv.baseUrl}/pinshot-api/s/${shortId}`);
    assert.equal(view2.status, 200);

    stats = await srv.requestJson('GET', `/api/v1/shares/${shortId}/stats`);
    assert.equal(stats.json.viewCount, 2);

    // 3. Raw media endpoint enforces CSP sandbox + nosniff and serves exact bytes (+ HTTP 206 Range)
    const rawRes = await fetch(`${srv.baseUrl}/s/${shortId}/raw`);
    assert.equal(rawRes.status, 200);
    assert.equal(rawRes.headers.get('content-security-policy'), 'sandbox');
    assert.equal(rawRes.headers.get('x-content-type-options'), 'nosniff');
    assert.equal(rawRes.headers.get('content-type'), 'image/png');
    const fetchedBuf = Buffer.from(await rawRes.arrayBuffer());
    assert.deepEqual(fetchedBuf, pngBytes);

    const rangeRes = await fetch(`${srv.baseUrl}/pinshot-api/s/${shortId}/raw`, {
      headers: { Range: 'bytes=0-15' },
    });
    assert.equal(rangeRes.status, 206);
    assert.equal((await rangeRes.arrayBuffer()).byteLength, 16);

    // 4. Post spatial pin comments (#1, #2) and verify coordinates & XSS safety
    const cmt1 = await srv.requestJson('POST', `/api/v1/shares/${shortId}/comments`, {
      author: '李设计师',
      text: '此处按钮间距建议调整为 12px',
      xPct: 34.56,
      yPct: 78.12,
    });
    assert.equal(cmt1.status, 201);
    assert.equal(cmt1.json.comment.pinNumber, 1);
    assert.equal(cmt1.json.comment.xPct, 34.56);
    assert.equal(cmt1.json.comment.yPct, 78.12);

    const cmt2 = await srv.requestJson('POST', `/api/v1/shares/${shortId}/comments`, {
      author: '测试<b>注入</b>',
      text: '底部对齐检查 </script><img src=x onerror=alert(1)>',
      xPct: 62.5,
      yPct: 91.0,
    });
    assert.equal(cmt2.status, 201);
    assert.equal(cmt2.json.comment.pinNumber, 2);
    assert.equal(cmt2.json.commentCount, 2);

    // Reject out-of-range coordinates
    const badCoord = await srv.requestJson('POST', `/api/v1/shares/${shortId}/comments`, {
      author: 'Bob',
      text: 'invalid coords',
      xPct: 140,
      yPct: -5,
    });
    assert.equal(badCoord.status, 400);
    assert.equal(badCoord.json.errorCode, 'INVALID_PIN_COORDS');

    // Verify rendered HTML safely escapes comment script breakouts
    const pageWithCmts = await (await fetch(`${srv.baseUrl}/s/${shortId}?preview=1`)).text();
    assert.ok(!pageWithCmts.includes('</script><img src=x'));

    // 5. Binary upload with OneID Bearer + allowDownload=false in same team folder
    const aliceToken = signTestOneIdJwt(rsaKey, { sub: 'usr_share_owner', _nowMs: clockMs });
    const binRes = await fetch(
      `${srv.baseUrl}/api/v1/shares/upload?folderSlug=design-sprint-12&allowDownload=false&expiresHours=48`,
      {
        method: 'POST',
        headers: {
          Authorization: `Bearer ${aliceToken}`,
          'Content-Type': 'video/mp4',
          'X-Share-Title': encodeURIComponent('动效录屏走查'),
        },
        body: Buffer.from('00000018667479706d703432', 'hex'),
      }
    );
    assert.equal(binRes.status, 201);
    const binJson = await binRes.json();
    assert.equal(binJson.ok, true);

    // Download blocked when allowDownload=false, while inline preview succeeds
    const dlBlocked = await fetch(`${srv.baseUrl}/s/${binJson.shortId}/raw?download=1`);
    assert.equal(dlBlocked.status, 403);
    const inlineOk = await fetch(`${srv.baseUrl}/s/${binJson.shortId}/raw`);
    assert.equal(inlineOk.status, 200);

    // 6. Team Folder JSON API & HTML gallery page
    const folderApi = await srv.requestJson('GET', '/api/v1/shares/folders/design-sprint-12');
    assert.equal(folderApi.status, 200);
    assert.equal(folderApi.json.itemCount, 2);
    assert.equal(folderApi.json.totalViews, 2);

    const folderHtmlRes = await fetch(`${srv.baseUrl}/f/design-sprint-12`);
    assert.equal(folderHtmlRes.status, 200);
    const folderHtml = await folderHtmlRes.text();
    assert.ok(folderHtml.includes('design-sprint-12'));
    assert.ok(folderHtml.includes('动效录屏走查'));

    // 7. DELETE authorization: forbidden without token, allowed with X-Manage-Token or OneID owner
    const delForbidden = await srv.requestJson('DELETE', `/api/v1/shares/${shortId}`);
    assert.equal(delForbidden.status, 403);

    const delByToken = await srv.requestJson('DELETE', `/api/v1/shares/${shortId}`, undefined, {
      'X-Manage-Token': manageToken,
    });
    assert.equal(delByToken.status, 200);
    assert.equal(delByToken.json.deleted, true);

    const afterDel = await fetch(`${srv.baseUrl}/s/${shortId}`);
    assert.equal(afterDel.status, 404);

    // OneID owner can delete their own share without X-Manage-Token
    const delByOwner = await srv.requestJson('DELETE', `/api/v1/shares/${binJson.shortId}`, undefined, {
      Authorization: `Bearer ${aliceToken}`,
    });
    assert.equal(delByOwner.status, 200);
    assert.equal(delByOwner.json.deleted, true);
  } finally {
    await srv.close();
  }
});

test('Official Hosted Cloud Share Hub: PBKDF2 password gate, expiry sweep, path sanitization, MIME whitelist & size/cap guards', async () => {
  let clockMs = 1_766_500_000_000;
  const srv = await startTestServer({
    now: () => clockMs,
    maxShareUploadBytes: 4096,
    maxShareTotalBytes: 6144,
    publicShareBaseUrl: 'https://fwpt.cn/pinshot-api',
  });

  try {
    // 1. Reject disallowed executable/script MIME types (e.g. application/x-msdownload or application/javascript) and invalid folder traversal slugs
    const exeReject = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'exe payload',
      mimeType: 'application/x-msdownload',
      dataBase64: Buffer.from('MZ\x90\x00').toString('base64'),
    });
    assert.equal(exeReject.status, 415);
    assert.equal(exeReject.json.errorCode, 'UNSUPPORTED_MEDIA_TYPE');

    const jsReject = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'js payload',
      mimeType: 'application/javascript',
      dataBase64: Buffer.from('alert(1)').toString('base64'),
    });
    assert.equal(jsReject.status, 415);
    assert.equal(jsReject.json.errorCode, 'UNSUPPORTED_MEDIA_TYPE');

    const slugReject = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'bad folder',
      mimeType: 'image/png',
      dataBase64: Buffer.alloc(64, 1).toString('base64'),
      folderSlug: '../etc/passwd',
    });
    assert.equal(slugReject.status, 400);
    assert.equal(slugReject.json.errorCode, 'INVALID_FOLDER_SLUG');

    // 2. Reject single file exceeding maxShareUploadBytes (4096 B)
    const tooBig = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'too large',
      mimeType: 'application/pdf',
      dataBase64: Buffer.alloc(5000, 7).toString('base64'),
    });
    assert.equal(tooBig.status, 413);

    // 3. Password-protected share lifecycle (PBKDF2 disk safety + HMAC unlock cookie/token)
    const payloadA = Buffer.alloc(3000, 0x41);
    const prot = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: '内部架构评审图',
      mimeType: 'image/webp',
      dataBase64: payloadA.toString('base64'),
      password: 'PinShot#2026',
      expiresHours: 2,
    });
    assert.equal(prot.status, 201);
    assert.equal(prot.json.shareUrl, `https://fwpt.cn/pinshot-api/s/${prot.json.shortId}`);
    const sid = prot.json.shortId;

    // Verify plaintext password & manageToken are NEVER written to metadata JSON on disk
    const metaOnDisk = fs.readFileSync(path.join(srv.tmpDir, 'shares', `${sid}.json`), 'utf8');
    assert.equal(metaOnDisk.includes('PinShot#2026'), false);
    assert.equal(metaOnDisk.includes(prot.json.manageToken), false);

    // Locked share blocks page content (401 password gate), /raw (403), comments (403), and stats (403)
    const lockedPage = await fetch(`${srv.baseUrl}/s/${sid}`);
    assert.equal(lockedPage.status, 401);
    assert.ok((await lockedPage.text()).includes('请输入访问密码'));

    const lockedRaw = await fetch(`${srv.baseUrl}/s/${sid}/raw`);
    assert.equal(lockedRaw.status, 403);

    const lockedCmt = await srv.requestJson('POST', `/api/v1/shares/${sid}/comments`, {
      text: 'blocked',
      xPct: 10,
      yPct: 10,
    });
    assert.equal(lockedCmt.status, 403);

    const lockedStats = await srv.requestJson('GET', `/api/v1/shares/${sid}/stats`);
    assert.equal(lockedStats.status, 403);

    // ManageToken allows creator to query stats directly inside PinShot client without interactive unlock
    const creatorStats = await srv.requestJson('GET', `/api/v1/shares/${sid}/stats`, undefined, {
      'X-Manage-Token': prot.json.manageToken,
    });
    assert.equal(creatorStats.status, 200);
    assert.equal(creatorStats.json.viewCount, 0);

    // Wrong password rejected (401); correct password issues HttpOnly cookie & unlockToken
    const wrongUnlock = await srv.requestJson('POST', `/api/v1/shares/${sid}/unlock`, {
      password: 'wrong',
    });
    assert.equal(wrongUnlock.status, 401);

    const okUnlock = await srv.requestJson('POST', `/api/v1/shares/${sid}/unlock`, {
      password: 'PinShot#2026',
    });
    assert.equal(okUnlock.status, 200);
    const cookieHeader = (okUnlock.headers.get('set-cookie') || '').split(';')[0];
    assert.match(cookieHeader, /^ps_share_/);

    // With unlock cookie, viewer page (200), /raw (200), and spatial pin comment (201) all succeed!
    // Also verify Nginx stripped-prefix mount (GET /s/:id with publicShareBaseUrl=/pinshot-api) prefixes asset & API URLs with /pinshot-api
    const unlockedView = await fetch(`${srv.baseUrl}/s/${sid}`, {
      headers: { Cookie: cookieHeader },
    });
    assert.equal(unlockedView.status, 200);
    const unlockedHtml = await unlockedView.text();
    assert.ok(unlockedHtml.includes(`/pinshot-api/s/${sid}/raw`));
    assert.ok(unlockedHtml.includes(`/pinshot-api/api/v1/shares/${sid}/comments`));

    const unlockedRaw = await fetch(`${srv.baseUrl}/s/${sid}/raw`, {
      headers: { Cookie: cookieHeader },
    });
    assert.equal(unlockedRaw.status, 200);
    assert.deepEqual(Buffer.from(await unlockedRaw.arrayBuffer()), payloadA);

    const unlockedCmt = await srv.requestJson(
      'POST',
      `/api/v1/shares/${sid}/comments`,
      { author: '评审员', text: '解锁后打点通过', xPct: 50, yPct: 50 },
      { Cookie: cookieHeader }
    );
    assert.equal(unlockedCmt.status, 201);

    // 4. Total storage cap guard (maxTotalBytes = 6144, current = 3000 -> 3500 B rejected with 507)
    const capBlocked = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'exceeds total cap',
      mimeType: 'image/jpeg',
      dataBase64: Buffer.alloc(3500, 0x42).toString('base64'),
      expiresHours: 24,
    });
    assert.equal(capBlocked.status, 507);
    assert.equal(capBlocked.json.errorCode, 'SHARE_STORAGE_CAP_REACHED');

    // 5. Advance clock past 2-hour expiry -> expired item is swept from disk, freeing storage cap!
    clockMs += 3 * 60 * 60 * 1000;
    const expiredPage = await fetch(`${srv.baseUrl}/s/${sid}`);
    assert.equal(expiredPage.status, 410);
    assert.equal(fs.existsSync(path.join(srv.tmpDir, 'shares', `${sid}.bin`)), false);

    const afterSweepOk = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'fits after expiry sweep',
      mimeType: 'image/jpeg',
      dataBase64: Buffer.alloc(3500, 0x42).toString('base64'),
      expiresHours: 24,
    });
    assert.equal(afterSweepOk.status, 201);

    // Path traversal IDs rejected cleanly
    const travRes = await fetch(`${srv.baseUrl}/s/..%2Flicenses`);
    assert.equal(travRes.status, 400);
  } finally {
    await srv.close();
  }
});

test('Official Zero-Config OneID Personal Cloud Vault (/api/v1/vault/* & /pinshot-api/api/v1/vault/*): Free/Pro quota, mkdir, upload (JSON & binary), download CSP/nosniff, account isolation, trash/restore/purge', async () => {
  const baseTime = 1_766_000_000_000;
  let clockMs = baseTime;
  const rsaKey = createTestRsaKey('fwpt-vault-k1');

  assert.equal(MAX_VAULT_UPLOAD_BYTES, 25 * 1024 * 1024);
  assert.equal(DEFAULT_VAULT_FREE_QUOTA_BYTES, 500 * 1024 * 1024);
  assert.equal(DEFAULT_VAULT_PRO_QUOTA_BYTES, 5 * 1024 * 1024 * 1024);
  assert.equal(normalizeVaultFolderPath('  /扫描归档//2026合同/ '), '/扫描归档/2026合同');
  assert.throws(() => normalizeVaultFolderPath('/扫描归档/../etc'), /上级跳转/);
  assert.throws(() => sanitizeVaultFileName('../secret.pdf'), /非法字符/);
  assert.throws(() => sanitizeVaultFileName('payload.exe'), /不支持/);
  assert.ok(PersonalVaultStore);

  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
    vaultFreeQuotaBytes: 4096,
    vaultProQuotaBytes: 32768,
  });

  const adminHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };
  const aliceJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_vault_alice', name: 'Alice', email: 'alice@fwpt.cn', _nowMs: clockMs });
  const bobJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_vault_bob', name: 'Bob', email: 'bob@fwpt.cn', _nowMs: clockMs });

  try {
    // 1. Unauthenticated requests are rejected with 401
    const unauthQuota = await srv.requestJson('GET', '/api/v1/vault/quota');
    assert.equal(unauthQuota.status, 401);

    // 2. Free user starts with Free quota (4096 B configured in test; 500 MB default in prod)
    const freeQuota = await srv.requestJson('GET', '/api/v1/vault/quota', undefined, {
      Authorization: `Bearer ${aliceJwt()}`,
    });
    assert.equal(freeQuota.status, 200);
    assert.equal(freeQuota.json.ok, true);
    assert.equal(freeQuota.json.isPro, false);
    assert.equal(freeQuota.json.usedBytes, 0);
    assert.equal(freeQuota.json.quotaBytes, 4096);
    assert.equal(freeQuota.json.itemCount, 0);
    assert.equal(freeQuota.json.trashCount, 0);

    // 3. Create nested Chinese folder via /pinshot-api/api/v1/vault/mkdir & reject traversal
    const badMkdir = await srv.requestJson(
      'POST',
      '/api/v1/vault/mkdir',
      { folderPath: '/扫描归档/../越权目录' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(badMkdir.status, 400);

    const mkdirRes = await srv.requestJson(
      'POST',
      '/pinshot-api/api/v1/vault/mkdir',
      { folderPath: '/扫描归档/2026合同' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(mkdirRes.status, 201);
    assert.equal(mkdirRes.json.folderPath, '/扫描归档/2026合同');
    assert.deepEqual(mkdirRes.json.allFolders, ['/', '/扫描归档', '/扫描归档/2026合同']);

    // 4. Upload PDF via JSON dataBase64 + VCF via raw binary body
    const pdfBytes = Buffer.from('%PDF-1.4\n% PinShot Official Cloud Vault Contract Test\n%%EOF\n', 'utf8');
    const pdfSha = crypto.createHash('sha256').update(pdfBytes).digest('hex');

    const upPdf = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      {
        name: '采购主合同_2026.pdf',
        folderPath: '/扫描归档/2026合同',
        dataBase64: pdfBytes.toString('base64'),
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(upPdf.status, 201);
    assert.equal(upPdf.json.item.name, '采购主合同_2026.pdf');
    assert.equal(upPdf.json.item.folderPath, '/扫描归档/2026合同');
    assert.equal(upPdf.json.item.mimeType, 'application/pdf');
    assert.equal(upPdf.json.item.sizeBytes, pdfBytes.length);
    assert.equal(upPdf.json.item.sha256, pdfSha);
    assert.equal(upPdf.json.item.trashedAt, null);
    const pdfItemId = upPdf.json.item.id;

    // Verify atomic persistence under <shareDir>/../vault/<sha256(accountId)>/
    const aliceHash = crypto.createHash('sha256').update('usr_vault_alice', 'utf8').digest('hex');
    const expectedDiskBlob = path.join(srv.tmpDir, 'vault', aliceHash, `${pdfItemId}.bin`);
    assert.equal(fs.existsSync(expectedDiskBlob), true);

    // Binary body upload via /pinshot-api/api/v1/vault/upload
    const vcfBytes = Buffer.from('BEGIN:VCARD\r\nVERSION:3.0\r\nFN:张三\r\nEND:VCARD\r\n', 'utf8');
    const binRes = await fetch(`${srv.baseUrl}/pinshot-api/api/v1/vault/upload?folderPath=%2F%E6%89%AB%E6%8F%8F%E5%BD%92%E6%A1%A3`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${aliceJwt()}`,
        'Content-Type': 'application/octet-stream',
        'X-Vault-Filename': encodeURIComponent('客户名片.vcf'),
      },
      body: vcfBytes,
    });
    assert.equal(binRes.status, 201);
    const binJson = await binRes.json();
    assert.equal(binJson.item.name, '客户名片.vcf');
    assert.equal(binJson.item.folderPath, '/扫描归档');
    const vcfItemId = binJson.item.id;

    // Unsupported extension rejected (415)
    const badExt = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      { name: 'malware.bat', folderPath: '/', dataBase64: Buffer.from('echo hi').toString('base64') },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(badExt.status, 415);

    // 5. Exceeding Free quota (4096 B) returns 507; upgrading Alice to Pro expands quota to 32768 B!
    const largeDocx = Buffer.alloc(4200, 0x50);
    const overFree = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      { name: '大型报告.docx', folderPath: '/', dataBase64: largeDocx.toString('base64') },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(overFree.status, 507);
    assert.equal(overFree.json.errorCode, 'VAULT_QUOTA_EXCEEDED');

    // Mint & claim Pro license to Alice -> quota immediately upgrades to Pro quota!
    const issued = await srv.requestJson('POST', '/api/v1/license/issue', { planId: 'pro_lifetime' }, adminHeaders);
    assert.equal(issued.status, 201);
    const claimed = await srv.requestJson(
      'POST',
      '/api/v1/account/claim-code',
      { licenseCode: issued.json.licenseCode },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(claimed.status, 200);

    const proQuota = await srv.requestJson('GET', '/pinshot-api/api/v1/vault/quota', undefined, {
      Authorization: `Bearer ${aliceJwt()}`,
    });
    assert.equal(proQuota.status, 200);
    assert.equal(proQuota.json.isPro, true);
    assert.equal(proQuota.json.quotaBytes, 32768);

    const okAfterPro = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      { name: '大型报告.docx', folderPath: '/', dataBase64: largeDocx.toString('base64') },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(okAfterPro.status, 201);

    // 6. List folder tree & verify cross-account isolation (Bob sees empty vault and 404 on Alice's item)
    const listSub = await srv.requestJson(
      'GET',
      `/api/v1/vault/list?folder=${encodeURIComponent('/扫描归档/2026合同')}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(listSub.status, 200);
    assert.equal(listSub.json.items.length, 1);
    assert.equal(listSub.json.items[0].id, pdfItemId);

    const bobDownloadAttempt = await fetch(`${srv.baseUrl}/api/v1/vault/download/${pdfItemId}`, {
      headers: { Authorization: `Bearer ${bobJwt()}` },
    });
    assert.equal(bobDownloadAttempt.status, 404);

    // 7. Alice downloads binary with nosniff + sandbox CSP
    const dlRes = await fetch(`${srv.baseUrl}/pinshot-api/api/v1/vault/download/${pdfItemId}`, {
      headers: { Authorization: `Bearer ${aliceJwt()}` },
    });
    assert.equal(dlRes.status, 200);
    assert.equal(dlRes.headers.get('x-content-type-options'), 'nosniff');
    assert.equal(dlRes.headers.get('content-security-policy'), 'sandbox');
    assert.equal(dlRes.headers.get('x-vault-sha256'), pdfSha);
    assert.deepEqual(Buffer.from(await dlRes.arrayBuffer()), pdfBytes);

    // 8. Soft-delete trash -> hidden when includeTrash=0, visible when includeTrash=1 -> restore -> permanent purge
    const trashRes = await srv.requestJson(
      'POST',
      `/api/v1/vault/trash/${vcfItemId}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(trashRes.status, 200);
    assert.equal(trashRes.json.trashed, true);
    assert.ok(Number(trashRes.json.item.trashedAt) > 0);
    assert.equal(trashRes.json.trashCount, 1);

    const listWithoutTrash = await srv.requestJson(
      'GET',
      `/api/v1/vault/list?folder=${encodeURIComponent('/扫描归档')}&includeTrash=0`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(listWithoutTrash.json.items.length, 0);

    const listWithTrash = await srv.requestJson(
      'GET',
      `/api/v1/vault/list?folder=${encodeURIComponent('/扫描归档')}&includeTrash=1`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(listWithTrash.json.items.length, 1);
    assert.equal(listWithTrash.json.items[0].id, vcfItemId);

    const restoreRes = await srv.requestJson(
      'POST',
      `/api/v1/vault/restore/${vcfItemId}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(restoreRes.status, 200);
    assert.equal(restoreRes.json.item.trashedAt, null);
    assert.equal(restoreRes.json.trashCount, 0);

    const purgeRes = await srv.requestJson(
      'DELETE',
      `/pinshot-api/api/v1/vault/purge/${pdfItemId}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(purgeRes.status, 200);
    assert.equal(purgeRes.json.purged, true);
    assert.equal(fs.existsSync(expectedDiskBlob), false);
  } finally {
    await srv.close();
  }
});

test('v1.17.0 Personal Cloud Vault Pro: Chunked resumable upload, SHA-256 instant dedup (秒传), rename, move, batch-ZIP (UTF-8+CRC32), 5-version rollback, vault-to-share, OCR full-text search & delta events', async () => {
  const baseTime = 1_767_000_000_000;
  let clockMs = baseTime;
  const rsaKey = createTestRsaKey('fwpt-vault-v17');

  assert.equal(MAX_VAULT_CHUNKED_FILE_BYTES, 500 * 1024 * 1024);
  assert.equal(VAULT_CHUNK_SIZE_BYTES, 4 * 1024 * 1024);
  assert.equal(MAX_VAULT_VERSIONS_PER_ITEM, 5);
  assert.equal(MAX_VAULT_EVENTS_PER_ACCOUNT, 100);
  assert.equal(MAX_VAULT_OCR_TEXT_BYTES, 64 * 1024);
  assert.ok(typeof buildZipArchive === 'function');
  assert.ok(typeof computeCrc32 === 'function');

  // Use 4096 B chunk size in test to thoroughly exercise multi-chunk upload & resume
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
    vaultChunkSizeBytes: 4096,
    vaultFreeQuotaBytes: 2 * 1024 * 1024,
    vaultProQuotaBytes: 10 * 1024 * 1024,
    publicShareBaseUrl: 'https://fwpt.cn/pinshot-api',
  });

  const aliceJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_v17_alice', name: 'Alice V17', email: 'alice17@fwpt.cn', _nowMs: clockMs });
  const bobJwt = () =>
    signTestOneIdJwt(rsaKey, { sub: 'usr_v17_bob', name: 'Bob V17', email: 'bob17@fwpt.cn', _nowMs: clockMs });

  try {
    // CORS preflight allows PUT and chunk SHA-256 headers
    const preflight = await srv.requestJson('OPTIONS', '/api/v1/vault/upload/chunk/upl_x/0', undefined, {
      Origin: 'https://fwpt.cn',
    });
    assert.equal(preflight.status, 204);
    assert.match(preflight.headers.get('access-control-allow-methods') || '', /PUT/);
    assert.match(preflight.headers.get('access-control-allow-headers') || '', /X-Chunk-Sha256/);

    // 1. Multi-chunk resumable upload (3 chunks: 4096 + 4096 + 1808 = 10000 bytes)
    const bigPdf = Buffer.concat([
      Buffer.from('%PDF-1.7\n% 瞬贴云文档大文件分片上传测试\n', 'utf8'),
      crypto.randomBytes(10_000 - Buffer.byteLength('%PDF-1.7\n% 瞬贴云文档大文件分片上传测试\n', 'utf8')),
    ]);
    assert.equal(bigPdf.length, 10_000);
    const bigSha = crypto.createHash('sha256').update(bigPdf).digest('hex');

    const init1 = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload/init',
      {
        folder: '/财务档案/2026',
        fileName: '年度审计报告.pdf',
        mimeType: 'application/pdf',
        totalBytes: bigPdf.length,
        sha256: bigSha,
        ocrText: '甲方与乙方签署年度财务审计报告，核定金额 880,000 元，编号 FIN-2026-8899。',
        tags: ['财务', '审计', '2026'],
        sourceDevice: 'MacBook-Pro-M4',
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(init1.status, 200);
    assert.equal(init1.json.instantDedup, false);
    assert.equal(init1.json.chunkSize, 4096);
    assert.equal(init1.json.totalChunks, 3);
    assert.deepEqual(init1.json.receivedChunks, []);
    const { uploadId } = init1.json;

    // Upload chunk 0 via PUT raw binary with valid X-Chunk-Sha256
    const chunk0 = bigPdf.subarray(0, 4096);
    const chunk0Sha = crypto.createHash('sha256').update(chunk0).digest('hex');
    const badChunk0 = await fetch(`${srv.baseUrl}/api/v1/vault/upload/chunk/${uploadId}/0`, {
      method: 'PUT',
      headers: {
        Authorization: `Bearer ${aliceJwt()}`,
        'Content-Type': 'application/octet-stream',
        'X-Chunk-Sha256': '0'.repeat(64),
      },
      body: chunk0,
    });
    assert.equal(badChunk0.status, 400);
    assert.equal((await badChunk0.json()).errorCode, 'CHUNK_HASH_MISMATCH');

    const putChunk0 = await fetch(`${srv.baseUrl}/api/v1/vault/upload/chunk/${uploadId}/0`, {
      method: 'PUT',
      headers: {
        Authorization: `Bearer ${aliceJwt()}`,
        'Content-Type': 'application/octet-stream',
        'X-Chunk-Sha256': chunk0Sha,
      },
      body: chunk0,
    });
    assert.equal(putChunk0.status, 200);
    const putChunk0Json = await putChunk0.json();
    assert.deepEqual(putChunk0Json.receivedChunks, [0]);
    assert.equal(putChunk0Json.totalChunks, 3);

    // Simulate network interruption -> re-init SAME file resumes session with receivedChunks: [0]!
    const initResume = await srv.requestJson(
      'POST',
      '/pinshot-api/api/v1/vault/upload/init',
      {
        folder: '/财务档案/2026',
        fileName: '年度审计报告.pdf',
        totalBytes: bigPdf.length,
        sha256: bigSha,
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(initResume.status, 200);
    assert.equal(initResume.json.instantDedup, false);
    assert.equal(initResume.json.resumed, true);
    assert.equal(initResume.json.uploadId, uploadId);
    assert.deepEqual(initResume.json.receivedChunks, [0]);

    // Attempting complete before all chunks uploaded fails cleanly with missingChunks: [1, 2]
    const earlyComplete = await srv.requestJson(
      'POST',
      `/api/v1/vault/upload/complete/${uploadId}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(earlyComplete.status, 400);
    assert.equal(earlyComplete.json.errorCode, 'INCOMPLETE_UPLOAD');
    assert.deepEqual(earlyComplete.json.missingChunks, [1, 2]);

    // Upload chunk 1 via JSON base64 POST & chunk 2 via /pinshot-api binary PUT
    const chunk1 = bigPdf.subarray(4096, 8192);
    const chunk1Sha = crypto.createHash('sha256').update(chunk1).digest('hex');
    const postChunk1 = await srv.requestJson(
      'POST',
      `/pinshot-api/api/v1/vault/upload/chunk/${uploadId}/1`,
      { dataBase64: chunk1.toString('base64'), chunkSha256: chunk1Sha },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(postChunk1.status, 200);
    assert.deepEqual(postChunk1.json.receivedChunks, [0, 1]);

    const chunk2 = bigPdf.subarray(8192);
    const putChunk2 = await fetch(`${srv.baseUrl}/pinshot-api/api/v1/vault/upload/chunk/${uploadId}/2`, {
      method: 'PUT',
      headers: {
        Authorization: `Bearer ${aliceJwt()}`,
        'Content-Type': 'application/octet-stream',
      },
      body: chunk2,
    });
    assert.equal(putChunk2.status, 200);
    assert.deepEqual((await putChunk2.json()).receivedChunks, [0, 1, 2]);

    // Complete upload -> assembled bytes verified & upload session cleaned up
    const completed = await srv.requestJson(
      'POST',
      `/api/v1/vault/upload/complete/${uploadId}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(completed.status, 201);
    assert.equal(completed.json.item.name, '年度审计报告.pdf');
    assert.equal(completed.json.item.folderPath, '/财务档案/2026');
    assert.equal(completed.json.item.sha256, bigSha);
    assert.equal(completed.json.item.sizeBytes, bigPdf.length);
    assert.equal(completed.json.item.sourceDevice, 'MacBook-Pro-M4');
    assert.deepEqual(completed.json.item.tags, ['财务', '审计', '2026']);
    assert.equal(completed.json.quota.usedBytes, bigPdf.length);
    const mainItemId = completed.json.item.id;

    // Verify temporary uploads/<uploadId> folder was removed
    const aliceHash = crypto.createHash('sha256').update('usr_v17_alice', 'utf8').digest('hex');
    assert.equal(fs.existsSync(path.join(srv.tmpDir, 'vault', aliceHash, 'uploads', uploadId)), false);

    // Download assembled file and verify exact byte match
    const dlBig = await fetch(`${srv.baseUrl}/api/v1/vault/download/${mainItemId}`, {
      headers: { Authorization: `Bearer ${aliceJwt()}` },
    });
    assert.equal(dlBig.status, 200);
    assert.deepEqual(Buffer.from(await dlBig.arrayBuffer()), bigPdf);

    // 2. SHA-256 Instant Deduplication (秒传) into another folder -> 0-byte upload!
    clockMs += 1000;
    const dedupInit = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload/init',
      {
        folder: '/备份归档',
        fileName: '审计报告_秒传副本.pdf',
        totalBytes: bigPdf.length,
        sha256: bigSha,
        sourceDevice: 'Windows-Studio',
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(dedupInit.status, 201);
    assert.equal(dedupInit.json.instantDedup, true);
    assert.equal(dedupInit.json.item.folderPath, '/备份归档');
    assert.equal(dedupInit.json.item.sha256, bigSha);
    assert.notEqual(dedupInit.json.item.id, mainItemId);
    const copyItemId = dedupInit.json.item.id;

    // 3. Rename & Move Folder + Conflict Checks
    clockMs += 1000;
    const renamed = await srv.requestJson(
      'POST',
      `/api/v1/vault/rename/${copyItemId}`,
      { newName: '审计报告_归档终版.pdf' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(renamed.status, 200);
    assert.equal(renamed.json.item.name, '审计报告_归档终版.pdf');

    const badRename = await srv.requestJson(
      'POST',
      `/api/v1/vault/rename/${copyItemId}`,
      { newName: 'evil.exe' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(badRename.status, 415);

    const moved = await srv.requestJson(
      'POST',
      '/pinshot-api/api/v1/vault/move',
      { itemIds: [copyItemId], targetFolder: '/已归档/财务' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(moved.status, 200);
    assert.equal(moved.json.targetFolder, '/已归档/财务');
    assert.equal(moved.json.movedCount, 1);
    assert.equal(moved.json.items[0].folderPath, '/已归档/财务');

    // 4. Upload Markdown note + Batch Multi-File ZIP Download (UTF-8 flag 0x0800 + CRC32)
    clockMs += 1000;
    const mdContent = Buffer.from('# 会议纪要\n\n关键词：瞬贴文档云同步与合同复核。\n'.repeat(20), 'utf8');
    const upMd = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      {
        name: '项目复盘笔记.md',
        folderPath: '/工作笔记',
        dataBase64: mdContent.toString('base64'),
        ocrText: '会议纪要：瞬贴文档云同步方案确定，下周交付测试。',
        tags: ['笔记', '复盘'],
        sourceDevice: 'HarmonyOS-Pad',
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(upMd.status, 201);
    const mdItemId = upMd.json.item.id;

    const zipRes = await fetch(`${srv.baseUrl}/pinshot-api/api/v1/vault/batch-zip`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${aliceJwt()}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ itemIds: [mainItemId, mdItemId] }),
    });
    assert.equal(zipRes.status, 200);
    assert.equal(zipRes.headers.get('content-type'), 'application/zip');
    assert.equal(zipRes.headers.get('content-disposition'), 'attachment; filename="pinshot-vault-batch.zip"');
    const zipBuf = Buffer.from(await zipRes.arrayBuffer());
    // Verify ZIP magic header (PK\x03\x04), UTF-8 general purpose bit flag (0x0800), and EOCD (PK\x05\x06)
    assert.equal(zipBuf.readUInt32LE(0), 0x04034b50);
    assert.equal(zipBuf.readUInt16LE(6) & 0x0800, 0x0800);
    assert.ok(zipBuf.includes(Buffer.from('财务档案/2026/年度审计报告.pdf', 'utf8')));
    assert.ok(zipBuf.includes(Buffer.from('工作笔记/项目复盘笔记.md', 'utf8')));
    assert.equal(zipBuf.readUInt32LE(zipBuf.length - 22), 0x06054b50);
    assert.equal(zipBuf.readUInt16LE(zipBuf.length - 12), 2); // 2 entries in EOCD

    // 5. File Version History (Last 5 Revisions) & 1-Click Rollback
    const versionBodies = [];
    for (let v = 1; v <= 7; v++) {
      clockMs += 1000;
      const body = Buffer.from(`合同正文修订版 V${v} — 金额 ${v * 10000} 元`, 'utf8');
      versionBodies.push(body);
      const upVer = await srv.requestJson(
        'POST',
        '/api/v1/vault/upload',
        {
          name: '采购合同草案.txt',
          folderPath: '/合同中心',
          dataBase64: body.toString('base64'),
        },
        { Authorization: `Bearer ${aliceJwt()}` }
      );
      assert.equal(upVer.status, 201);
    }
    const contractList = await srv.requestJson(
      'GET',
      `/api/v1/vault/list?folder=${encodeURIComponent('/合同中心')}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    const contractItem = contractList.json.items.find((i) => i.name === '采购合同草案.txt');
    assert.ok(contractItem);

    const verList = await srv.requestJson(
      'GET',
      `/api/v1/vault/versions/${contractItem.id}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(verList.status, 200);
    assert.equal(verList.json.versions.length, 5, 'must retain strictly last 5 historical revisions');
    // Newest historical revision is V6; oldest retained is V2 (V1 was pruned!)
    const v6Sha = crypto.createHash('sha256').update(versionBodies[5]).digest('hex');
    const v2Sha = crypto.createHash('sha256').update(versionBodies[1]).digest('hex');
    assert.equal(verList.json.versions[0].sha256, v6Sha);
    assert.equal(verList.json.versions[4].sha256, v2Sha);

    // Roll back to V2!
    const targetV2Id = verList.json.versions[4].versionId;
    clockMs += 1000;
    const rollbackRes = await srv.requestJson(
      'POST',
      `/pinshot-api/api/v1/vault/versions/${contractItem.id}/restore/${targetV2Id}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(rollbackRes.status, 200);
    assert.equal(rollbackRes.json.restoredVersionId, targetV2Id);
    assert.equal(rollbackRes.json.item.sha256, v2Sha);
    const dlRolled = await fetch(`${srv.baseUrl}/api/v1/vault/download/${contractItem.id}`, {
      headers: { Authorization: `Bearer ${aliceJwt()}` },
    });
    assert.equal(await dlRolled.text(), versionBodies[1].toString('utf8'));

    // 6. 1-Click Cloud-Vault-to-Public-Share-Link (0 client re-upload + password + maxViews: 1)
    clockMs += 1000;
    const shareRes = await srv.requestJson(
      'POST',
      `/api/v1/vault/share/${mainItemId}`,
      {
        password: 'VaultShare#88',
        expiresInHours: 12,
        maxViews: 1,
        title: '审计报告外发审阅版',
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(shareRes.status, 201);
    assert.equal(shareRes.json.hasPassword, true);
    assert.equal(shareRes.json.maxViews, 1);
    assert.equal(shareRes.json.shareUrl, `https://fwpt.cn/pinshot-api/s/${shareRes.json.shareId}`);
    const shareId = shareRes.json.shareId;

    // Locked initially (401); unlock with password -> 1st view 200 + /raw 200 -> 2nd view 410 (maxViews reached)!
    assert.equal((await fetch(`${srv.baseUrl}/s/${shareId}`)).status, 401);
    const unlockRes = await srv.requestJson('POST', `/api/v1/shares/${shareId}/unlock`, {
      password: 'VaultShare#88',
    });
    assert.equal(unlockRes.status, 200);
    const shareCookie = (unlockRes.headers.get('set-cookie') || '').split(';')[0];

    const firstView = await fetch(`${srv.baseUrl}/s/${shareId}`, { headers: { Cookie: shareCookie } });
    assert.equal(firstView.status, 200);
    const firstRaw = await fetch(`${srv.baseUrl}/s/${shareId}/raw`, { headers: { Cookie: shareCookie } });
    assert.equal(firstRaw.status, 200);
    assert.deepEqual(Buffer.from(await firstRaw.arrayBuffer()), bigPdf);

    const secondView = await fetch(`${srv.baseUrl}/s/${shareId}`, { headers: { Cookie: shareCookie } });
    assert.equal(secondView.status, 410);

    // 7. Global Cross-Folder Filename + Tags + OCR Full-Text Search Index
    clockMs += 1000;
    const idxUpdate = await srv.requestJson(
      'POST',
      `/api/v1/vault/ocr-index/${contractItem.id}`,
      {
        ocrText: '本协议约定供应商交货周期为 15 个工作日，违约金比例千分之五，专属流水号 CT-99102。',
        tags: ['法务', '核心合同'],
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(idxUpdate.status, 200);
    assert.deepEqual(idxUpdate.json.item.tags, ['法务', '核心合同']);

    // Search by OCR token across all folders
    const ocrSearch = await srv.requestJson(
      'GET',
      `/api/v1/vault/search?q=${encodeURIComponent('CT-99102')}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(ocrSearch.status, 200);
    assert.equal(ocrSearch.json.total, 1);
    assert.equal(ocrSearch.json.results[0].id, contractItem.id);
    assert.equal(ocrSearch.json.results[0].matchField, 'ocrText');
    assert.match(ocrSearch.json.results[0].matchSnippet, /CT-99102/);

    // Search scoped to folder '/财务档案' returns only matching PDF
    const scopedSearch = await srv.requestJson(
      'GET',
      `/pinshot-api/api/v1/vault/search?q=${encodeURIComponent('FIN-2026-8899')}&folder=${encodeURIComponent('/财务档案')}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(scopedSearch.status, 200);
    assert.equal(scopedSearch.json.total, 1);
    assert.equal(scopedSearch.json.results[0].id, mainItemId);

    // Cross-account isolation: Bob sees 0 search results and 404 on Alice's versions/share
    const bobSearch = await srv.requestJson(
      'GET',
      `/api/v1/vault/search?q=${encodeURIComponent('CT-99102')}`,
      undefined,
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(bobSearch.status, 200);
    assert.equal(bobSearch.json.total, 0);

    const bobVers = await srv.requestJson(
      'GET',
      `/api/v1/vault/versions/${contractItem.id}`,
      undefined,
      { Authorization: `Bearer ${bobJwt()}` }
    );
    assert.equal(bobVers.status, 404);

    // 8. Monotonic Cross-Device Delta Events Cursor
    const allEvents = await srv.requestJson(
      'GET',
      '/api/v1/vault/events?since=0',
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(allEvents.status, 200);
    assert.ok(allEvents.json.cursor >= 10);
    const eventTypes = new Set(allEvents.json.events.map((e) => e.type));
    for (const expectedType of ['upload', 'rename', 'move', 'restore_version', 'share']) {
      assert.ok(eventTypes.has(expectedType), `expected event type ${expectedType}`);
    }
    const cursorBeforeTrash = allEvents.json.cursor;

    // Trash an item -> delta poll with since=cursorBeforeTrash returns ONLY the new 'trash' event!
    clockMs += 1000;
    const tr = await srv.requestJson(
      'POST',
      `/api/v1/vault/trash/${mdItemId}`,
      {},
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(tr.status, 200);

    const deltaEvents = await srv.requestJson(
      'GET',
      `/pinshot-api/api/v1/vault/events?since=${cursorBeforeTrash}`,
      undefined,
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(deltaEvents.status, 200);
    assert.equal(deltaEvents.json.cursor, cursorBeforeTrash + 1);
    assert.equal(deltaEvents.json.events.length, 1);
    assert.equal(deltaEvents.json.events[0].type, 'trash');
    assert.equal(deltaEvents.json.events[0].itemId, mdItemId);
  } finally {
    await srv.close();
  }
});

test('v1.18 (#17 & #19): Expanded Vault & Share Whitelists, Sandboxed XSS Headers for .svg/.html, and Folder Collection Share Lifecycle + ZIP Archive', async () => {
  let clockMs = 1_767_500_000_000;
  const rsaKey = createTestRsaKey('fwpt-vault-v18');
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
    publicShareBaseUrl: 'https://fwpt.cn/pinshot-api',
  });

  const aliceJwt = () =>
    signTestOneIdJwt(rsaKey, {
      sub: 'user-alice-col-v18',
      name: 'Alice',
      email: 'alice18@fwpt.cn',
      _nowMs: clockMs,
    });
  const bobJwt = () =>
    signTestOneIdJwt(rsaKey, {
      sub: 'user-bob-col-v18',
      name: 'Bob',
      email: 'bob18@fwpt.cn',
      _nowMs: clockMs,
    });

  try {
    // 1. Verify #17 expanded Vault whitelist across Archives, Design/CAD/RAW, Docs/Books, Audio/Video
    const samples = [
      'archive.7z',
      'backup.rar',
      'bundle.tar',
      'log.tgz',
      'design.psd',
      'banner.psb',
      'floorplan.dwg',
      'sketch.dxf',
      'photo.heic',
      'hdr.avif',
      'icon.ico',
      'vector.svg',
      'camera.cr3',
      'camera.dng',
      'camera.nef',
      'camera.arw',
      'camera.raf',
      'invoice.ofd',
      'legacy.doc',
      'sheet.xls',
      'deck.ppt',
      'doc.wps',
      'table.et',
      'slides.dps',
      'notes.rtf',
      'book.epub',
      'page.html',
      'song.mp3',
      'lossless.flac',
      'voice.m4a',
      'studio.wav',
      'track.ogg',
      'chat.opus',
      'clip.webm',
      'movie.mov',
      'cinema.mkv',
    ];
    for (const name of samples) {
      const parsed = sanitizeVaultFileName(name);
      assert.equal(parsed.fileName, name);
      assert.ok(parsed.mimeType.length > 0);
    }
    assert.throws(() => sanitizeVaultFileName('malware.exe'), /不支持/);
    assert.throws(() => sanitizeVaultFileName('script.sh'), /不支持/);

    // 2. Active formats (.svg & .html) accepted in Official Share Hub but MUST force sandbox + nosniff + attachment!
    const svgUpload = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'vector-logo.svg',
      mimeType: 'image/svg+xml',
      dataBase64: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>').toString('base64'),
    });
    assert.equal(svgUpload.status, 201);
    const svgRaw = await fetch(`${srv.baseUrl}/s/${svgUpload.json.shortId}/raw`);
    assert.equal(svgRaw.status, 200);
    assert.equal(svgRaw.headers.get('content-security-policy'), 'sandbox');
    assert.equal(svgRaw.headers.get('x-content-type-options'), 'nosniff');
    assert.match(svgRaw.headers.get('content-disposition') || '', /^attachment;/i);

    const htmlUpload = await srv.requestJson('POST', '/api/v1/shares/upload', {
      title: 'export-report.html',
      mimeType: 'text/html',
      dataBase64: Buffer.from('<html><body><script>alert(1)</script></body></html>').toString('base64'),
    });
    assert.equal(htmlUpload.status, 201);
    const htmlRaw = await fetch(`${srv.baseUrl}/s/${htmlUpload.json.shortId}/raw`);
    assert.equal(htmlRaw.status, 200);
    assert.equal(htmlRaw.headers.get('content-security-policy'), 'sandbox');
    assert.equal(htmlRaw.headers.get('x-content-type-options'), 'nosniff');
    assert.match(htmlRaw.headers.get('content-disposition') || '', /^attachment;/i);

    // 3. Upload multi-format files into Alice's Cloud Vault folder '/设计交付' (+ a separate private file in '/私密')
    const dxfBody = Buffer.from('0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n', 'utf8');
    const upDxf = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      {
        name: '平面图.dxf',
        folderPath: '/设计交付',
        dataBase64: dxfBody.toString('base64'),
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(upDxf.status, 201);
    const dxfId = upDxf.json.item.id;

    const svgBody = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><circle cx="10" cy="10" r="8"/></svg>', 'utf8');
    const upSvg = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      {
        name: '品牌图标.svg',
        folderPath: '/设计交付/素材',
        dataBase64: svgBody.toString('base64'),
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(upSvg.status, 201);
    const svgId = upSvg.json.item.id;

    const upPrivate = await srv.requestJson(
      'POST',
      '/api/v1/vault/upload',
      {
        name: '私密备忘.txt',
        folderPath: '/私密',
        dataBase64: Buffer.from('TOP_SECRET_DATA', 'utf8').toString('base64'),
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(upPrivate.status, 201);
    const privateId = upPrivate.json.item.id;

    // 4. Create password-protected Folder Collection Share
    const colCreate = await srv.requestJson(
      'POST',
      '/pinshot-api/api/v1/vault/collections/share',
      {
        folderPath: '/设计交付',
        title: 'Q4 设计交付包',
        password: 'Code#2026',
        expiresInHours: 48,
      },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(colCreate.status, 201);
    assert.equal(colCreate.json.hasPassword, true);
    assert.equal(colCreate.json.itemCount, 2);
    assert.equal(
      colCreate.json.shareUrl,
      `https://fwpt.cn/pinshot-vault.html?collection=${colCreate.json.shareId}`
    );
    const colId = colCreate.json.shareId;

    // Verify owner list + cross-account isolation
    const aliceCols = await srv.requestJson('GET', '/api/v1/vault/collections', undefined, {
      Authorization: `Bearer ${aliceJwt()}`,
    });
    assert.equal(aliceCols.status, 200);
    assert.equal(aliceCols.json.collections.length, 1);
    assert.equal(aliceCols.json.collections[0].shareId, colId);

    const bobCols = await srv.requestJson('GET', '/api/v1/vault/collections', undefined, {
      Authorization: `Bearer ${bobJwt()}`,
    });
    assert.equal(bobCols.status, 200);
    assert.equal(bobCols.json.collections.length, 0);

    // 5. Public viewer sees locked metadata only (no items leaked!) & content/archive blocked with 403
    const lockedMeta = await srv.requestJson('GET', `/api/v1/vault/collections/${colId}`);
    assert.equal(lockedMeta.status, 200);
    assert.equal(lockedMeta.json.hasPassword, true);
    assert.equal(lockedMeta.json.unlocked, false);
    assert.deepEqual(lockedMeta.json.items, []);

    const lockedItem = await fetch(`${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${dxfId}/content`);
    assert.equal(lockedItem.status, 403);
    const lockedZip = await fetch(`${srv.baseUrl}/api/v1/vault/collections/${colId}/archive.zip`);
    assert.equal(lockedZip.status, 403);

    // 6. Wrong extraction password -> 401; correct extraction password -> signed unlockToken
    const badUnlock = await srv.requestJson('POST', `/api/v1/vault/collections/${colId}/unlock`, {
      password: 'WrongPassword',
    });
    assert.equal(badUnlock.status, 401);

    const okUnlock = await srv.requestJson('POST', `/api/v1/vault/collections/${colId}/unlock`, {
      password: 'Code#2026',
    });
    assert.equal(okUnlock.status, 200);
    const unlockTok = okUnlock.json.unlockToken;
    assert.ok(unlockTok && unlockTok.includes('.'));

    // 7. Unlocked metadata, item content (with sandbox + attachment for SVG), IDOR defense on privateId, and standard ZIP archive!
    const unlockedMeta = await srv.requestJson('GET', `/api/v1/vault/collections/${colId}`, undefined, {
      'X-Collection-Unlock': unlockTok,
    });
    assert.equal(unlockedMeta.status, 200);
    assert.equal(unlockedMeta.json.unlocked, true);
    assert.equal(unlockedMeta.json.items.length, 2);

    // 7b. Unlock token header & query aliases (x-collection-token, x-vault-collection-token, x-share-unlock, Authorization: Bearer, ?unlock=, ?token=) + CORS preflight
    for (const aliasHeaders of [
      { 'X-Collection-Token': unlockTok },
      { 'X-Vault-Collection-Token': unlockTok },
      { 'X-Share-Unlock': unlockTok },
      { Authorization: `Bearer ${unlockTok}` },
    ]) {
      const aliasMeta = await srv.requestJson('GET', `/api/v1/vault/collections/${colId}`, undefined, aliasHeaders);
      assert.equal(aliasMeta.status, 200);
      assert.equal(aliasMeta.json.unlocked, true);
    }
    for (const qs of [`unlock=${encodeURIComponent(unlockTok)}`, `token=${encodeURIComponent(unlockTok)}`]) {
      const qsMeta = await srv.requestJson('GET', `/api/v1/vault/collections/${colId}?${qs}`);
      assert.equal(qsMeta.status, 200);
      assert.equal(qsMeta.json.unlocked, true);
      const qsContent = await fetch(
        `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${dxfId}/content?${qs}`
      );
      assert.equal(qsContent.status, 200);
      assert.equal(qsContent.headers.get('content-security-policy'), 'sandbox');
      assert.equal(qsContent.headers.get('x-content-type-options'), 'nosniff');
    }
    const corsPreflight = await fetch(`${srv.baseUrl}/api/v1/vault/collections/${colId}`, {
      method: 'OPTIONS',
      headers: {
        Origin: 'https://fwpt.cn',
        'Access-Control-Request-Method': 'GET',
        'Access-Control-Request-Headers': 'X-Collection-Unlock, X-Collection-Token, X-Vault-Collection-Token, X-Share-Unlock, Authorization',
      },
    });
    const allowHdrs = (corsPreflight.headers.get('access-control-allow-headers') || '').toLowerCase();
    for (const requiredHdr of [
      'x-collection-unlock',
      'x-collection-token',
      'x-vault-collection-token',
      'x-share-unlock',
      'authorization',
    ]) {
      assert.ok(allowHdrs.includes(requiredHdr), `missing CORS header ${requiredHdr}`);
    }

    const dxfContent = await fetch(
      `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${dxfId}/content`,
      { headers: { 'X-Collection-Unlock': unlockTok } }
    );
    assert.equal(dxfContent.status, 200);
    assert.equal(dxfContent.headers.get('content-security-policy'), 'sandbox');
    assert.equal(dxfContent.headers.get('x-content-type-options'), 'nosniff');
    assert.equal(await dxfContent.text(), dxfBody.toString('utf8'));

    // Active format (.svg) inside collection MUST force attachment on raw content endpoint
    const svgContent = await fetch(
      `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${svgId}/content`,
      { headers: { 'X-Collection-Unlock': unlockTok } }
    );
    assert.equal(svgContent.status, 200);
    assert.equal(svgContent.headers.get('content-security-policy'), 'sandbox');
    assert.match(svgContent.headers.get('content-disposition') || '', /^attachment;/i);

    // IDOR guard: item outside the shared folder MUST return 404 even with valid unlock token
    const idorAttempt = await fetch(
      `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${privateId}/content`,
      { headers: { 'X-Collection-Unlock': unlockTok } }
    );
    assert.equal(idorAttempt.status, 404);

    // Real zero-dep ZIP archive stream
    const archiveRes = await fetch(`${srv.baseUrl}/pinshot-api/api/v1/vault/collections/${colId}/archive.zip`, {
      headers: { 'X-Collection-Unlock': unlockTok },
    });
    assert.equal(archiveRes.status, 200);
    assert.equal(archiveRes.headers.get('content-type'), 'application/zip');
    const archiveBuf = Buffer.from(await archiveRes.arrayBuffer());
    assert.equal(archiveBuf.readUInt32LE(0), 0x04034b50); // ZIP local header
    assert.equal(archiveBuf.readUInt32LE(archiveBuf.length - 22), 0x06054b50); // EOCD
    assert.equal(archiveBuf.readUInt16LE(archiveBuf.length - 12), 2); // 2 files
    assert.ok(archiveBuf.includes(Buffer.from('平面图.dxf', 'utf8')));
    assert.ok(archiveBuf.includes(Buffer.from('素材/品牌图标.svg', 'utf8')));

    // 7c. Newly allowed lossless audio, cursor, zstd & comic archive extensions (.ape, .wv, .cur, .zst, .cbz, .cbr) preserve CSP sandbox + nosniff
    const newExtSamples = [
      '无损母带.ape',
      '母带分轨.wv',
      '指针图标.cur',
      '归档备份.zst',
      '漫画第1卷.cbz',
      '漫画第2卷.cbr',
    ];
    for (let idx = 0; idx < newExtSamples.length; idx++) {
      const sampleName = newExtSamples[idx];
      const parsed = sanitizeVaultFileName(sampleName);
      assert.equal(parsed.fileName, sampleName);
      assert.ok(parsed.mimeType.length > 0);
      const payload = Buffer.from(`sample-bytes:${sampleName}`, 'utf8');
      const up = await srv.requestJson(
        'POST',
        '/api/v1/vault/upload',
        {
          name: sampleName,
          folderPath: '/设计交付',
          dataBase64: payload.toString('base64'),
        },
        { Authorization: `Bearer ${aliceJwt()}` }
      );
      assert.equal(up.status, 201, `expected 201 for ${sampleName}`);
      const itemId = up.json.item.id;
      const unlockVariants = [
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content`, headers: { 'X-Collection-Unlock': unlockTok } },
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content`, headers: { 'X-Collection-Token': unlockTok } },
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content`, headers: { 'X-Vault-Collection-Token': unlockTok } },
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content`, headers: { 'X-Share-Unlock': unlockTok } },
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content`, headers: { Authorization: `Bearer ${unlockTok}` } },
        { url: `${srv.baseUrl}/api/v1/vault/collections/${colId}/items/${itemId}/content?token=${encodeURIComponent(unlockTok)}`, headers: {} },
      ];
      const variant = unlockVariants[idx % unlockVariants.length];
      const dl = await fetch(variant.url, { headers: variant.headers });
      assert.equal(dl.status, 200, `expected 200 downloading ${sampleName}`);
      assert.equal(dl.headers.get('content-security-policy'), 'sandbox');
      assert.equal(dl.headers.get('x-content-type-options'), 'nosniff');
      assert.deepEqual(Buffer.from(await dl.arrayBuffer()), payload);
    }

    // 8. Bob cannot revoke Alice's collection; Alice revokes -> viewer gets 404
    const bobRevoke = await srv.requestJson('DELETE', `/api/v1/vault/collections/${colId}`, undefined, {
      Authorization: `Bearer ${bobJwt()}`,
    });
    assert.equal(bobRevoke.status, 404);

    const aliceRevoke = await srv.requestJson('DELETE', `/api/v1/vault/collections/${colId}`, undefined, {
      Authorization: `Bearer ${aliceJwt()}`,
    });
    assert.equal(aliceRevoke.status, 200);
    assert.equal(aliceRevoke.json.revoked, true);

    const afterRevoke = await srv.requestJson('GET', `/api/v1/vault/collections/${colId}`);
    assert.equal(afterRevoke.status, 404);
  } finally {
    await srv.close();
  }
});
