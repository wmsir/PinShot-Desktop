import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  BACKUP_RETENTION_DAYS,
  COMMERCIAL_PLANS,
  DEFAULT_MAX_DEVICES,
  DEFAULT_OFFLINE_LEASE_DAYS,
  LEASE_DURATION_MS,
  LICENSE_PREFIX,
  MS_PER_DAY,
  ORDER_EXPIRY_MS,
  PRODUCT_ID_ALL_LIFETIME,
  PRODUCT_ID_LIFETIME,
  PRODUCT_ID_YEARLY,
  SERVER_VERSION,
  UNBIND_LIMIT_30D,
  computeEffectiveStatus,
  createLicenseServer,
  ed25519KeysFromSeed,
  ed25519PublicKeyFromRaw,
  formatRustPublicKeyArray,
  inferDevicePlatform,
  looksLikeUnexpiredJwt,
  maskSensitiveId,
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
    storePath,
    now: options.now,
    authIssuer: options.authIssuer ?? TEST_ISSUER,
    jwksProvider: options.jwksProvider,
    authPublicKeys: options.authPublicKeys,
    portalProfileUrl: options.portalProfileUrl ?? '',
    portalProfileVerifier: options.portalProfileVerifier,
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
    assert.equal(health.json.version, '1.3.0');
    assert.equal(health.json.publicKeyHex.length, 64);
    assert.equal(health.json.recordCount, 0);
    assert.equal(health.json.orderCount, 0);

    // 4 Commercial Plans catalog (plain language, no Linux/租约 jargon, explicit v2 policy on lifetime)
    const plansRes = await srv.requestJson('GET', '/api/v1/plans', undefined, { Origin: 'https://fwpt.cn' });
    assert.equal(plansRes.status, 200);
    assert.equal(plansRes.headers.get('access-control-allow-origin'), 'https://fwpt.cn');
    assert.match(plansRes.headers.get('access-control-allow-headers') || '', /X-Order-Token/);
    assert.equal(plansRes.json.plans.length, 4);
    assert.deepEqual(
      plansRes.json.plans.map((p) => [p.planId, p.priceFen, p.maxDevices, p.planScope]),
      [
        ['desktop_yearly', 1800, 3, 'desktop'],
        ['desktop_lifetime', 4800, 3, 'desktop'],
        ['all_yearly', 2800, 5, 'all_platforms'],
        ['all_lifetime', 6800, 5, 'all_platforms'],
      ]
    );
    assert.equal(COMMERCIAL_PLANS.length, 4);
    for (const p of plansRes.json.plans) {
      assert.equal(p.description.includes('租约'), false);
      assert.equal(p.description.includes('Linux'), false);
      if (p.tier === 'pro_lifetime') {
        assert.match(p.v2UpgradePolicy, /5 折/);
      }
    }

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

    // 3. Alice creates checkout order for all_lifetime (¥68, 5 devices)
    const ordCreate = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'all_lifetime', payChannel: 'wechat' },
      { Authorization: `Bearer ${aliceJwt()}` }
    );
    assert.equal(ordCreate.status, 201);
    assert.equal(ordCreate.json.order.planId, 'all_lifetime');
    assert.equal(ordCreate.json.order.amountFen, 6800);
    assert.equal(ordCreate.json.order.maxDevices, 5);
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
    assert.equal(confirm1.json.license.planScope, 'all_platforms');
    assert.equal(confirm1.json.license.maxDevices, 5);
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
    assert.equal(actDev1.json.planScope, 'all_platforms');
    assert.equal(actDev1.json.maxDevices, 5);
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
  const srv = await startTestServer({
    now: () => clockMs,
    authPublicKeys: { [rsaKey.kid]: rsaKey.publicKey },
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

    const hwAll = await srv.requestJson(
      'POST',
      '/api/v1/iap/huawei/sync',
      {
        purchaseToken: 'hw-secret-purchase-token-all-002',
        productId: PRODUCT_ID_ALL_LIFETIME,
        orderId: 'HW-ORD-1002',
      },
      { Authorization: `Bearer ${bobJwt}` }
    );
    assert.equal(hwAll.status, 200);
    assert.equal(hwAll.json.crossPlatformGranted, true);
    assert.equal(hwAll.json.license.maxDevices, 5);
    assert.equal(hwAll.json.license.planScope, 'all_platforms');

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
      { tier: 'ProYearly', durationDays: 30, maxDevices: 2 },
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

    // 3. Guest checkout (#2 / #3): POST /api/v1/orders/create without Authorization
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
    assert.equal(guestCreate.json.order.amountYuan, 48);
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
    assert.equal(okOneId.json.serverVersion, '1.3.0');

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

    // (b) Expired standalone yearly license (duration 5 days -> expired by day0)
    const expIssued = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'pro_yearly', durationDays: 5, licenseeHint: 'expired@example.com' },
      staticAdminHeaders
    );
    assert.equal(expIssued.status, 201);

    // (c) Yesterday (UTC+8) paid order for Alice (all_yearly, ¥28, 5 seats)
    clockMs = day0Ms - 1 * MS_PER_DAY;
    const ordAlice1 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'all_yearly', payChannel: 'wechat' },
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

    // Bind 1 HarmonyOS device to Alice's all_yearly license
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

    // (d) Today (UTC+8) paid order for Alice (desktop_lifetime, ¥48, 3 seats) — SAME accountId!
    clockMs = day0Ms;
    const ordAlice2 = await srv.requestJson(
      'POST',
      '/api/v1/orders/create',
      { planId: 'desktop_lifetime', payChannel: 'alipay' },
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

    // Bind 2 devices (Windows + macOS) to Alice's desktop_lifetime license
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

    // (e) Refunded order (desktop_yearly, ¥18 -> creates revoked license)
    const ordRefund = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'desktop_yearly',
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

    // (f) Pending guest order (all_lifetime, ¥68)
    const ordPending = await srv.requestJson('POST', '/api/v1/orders/create', {
      planId: 'all_lifetime',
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
    assert.equal(s.expiredLicenses, 1);
    assert.equal(s.revokedLicenses, 1);
    assert.equal(s.lifetimeLicenses, 2);
    assert.equal(s.yearlyLicenses, 1);
    assert.equal(s.desktopLicenses, 2);
    assert.equal(s.allPlatformLicenses, 1);
    assert.equal(s.totalBoundDevices, 4);
    assert.equal(s.totalDeviceSeats, 11);
    assert.equal(s.seatUtilizationPct, 36.4);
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
    assert.equal(s.paidRevenueFen, 7600);
    assert.equal(s.paidRevenueYuan, 76);
    assert.equal(s.todayPaidOrders, 1);
    assert.equal(s.todayRevenueYuan, 48);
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
