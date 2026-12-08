import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  DEFAULT_MAX_DEVICES,
  LICENSE_PREFIX,
  PRODUCT_ID_LIFETIME,
  PRODUCT_ID_YEARLY,
  SERVER_VERSION,
  createLicenseServer,
  ed25519KeysFromSeed,
  ed25519PublicKeyFromRaw,
  formatRustPublicKeyArray,
  maskSensitiveId,
  signLicenseToken,
  verifyLicenseToken,
} from './license_server.mjs';

const ADMIN_TOKEN = 'test-admin-secret-token-pinshot-2026';

async function startTestServer(options = {}) {
  const tmpDir = options.tmpDir || fs.mkdtempSync(path.join(os.tmpdir(), 'pinshot-lic-test-'));
  const storePath = options.storePath || path.join(tmpDir, 'licenses.json');
  const seed = options.seed || Buffer.alloc(32, 42); // Deterministic seed matching crates/pinshot-core/src/license.rs tests
  const app = createLicenseServer({
    seed,
    adminToken: options.adminToken ?? ADMIN_TOKEN,
    storePath,
    now: options.now,
  });

  await new Promise((resolve) => app.server.listen(0, '127.0.0.1', resolve));
  const addr = app.server.address();
  const baseUrl = `http://127.0.0.1:${addr.port}`;

  async function requestJson(method, route, body = undefined, headers = {}) {
    const res = await fetch(`${baseUrl}${route}`, {
      method,
      headers: {
        ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
        ...headers,
      },
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const json = await res.json();
    return { status: res.status, json, headers: res.headers };
  }

  async function close() {
    await new Promise((resolve) => app.server.close(resolve));
    if (!options.keepTmpDir) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  }

  return { app, baseUrl, tmpDir, storePath, requestJson, close };
}

test('Ed25519 token format matches crates/pinshot-core/src/license.rs byte-for-byte', () => {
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

  // Verify exact 3-part PINSHOT1.<b64url_json>.<b64url_64b_sig> structure
  const parts = token.split('.');
  assert.equal(parts.length, 3);
  assert.equal(parts[0], LICENSE_PREFIX);
  assert.doesNotMatch(parts[1], /[+/=]/);
  assert.doesNotMatch(parts[2], /[+/=]/);

  const sigBytes = Buffer.from(parts[2], 'base64url');
  assert.equal(sigBytes.length, 64);

  // Direct raw Ed25519 verification over UTF-8("PINSHOT1." + payload_b64) using raw 32-byte pubkey
  const pubKeyFromRaw = ed25519PublicKeyFromRaw(kp.publicKeyRaw);
  const rawVerified = crypto.verify(
    null,
    Buffer.from(`${LICENSE_PREFIX}.${parts[1]}`, 'utf8'),
    pubKeyFromRaw,
    sigBytes
  );
  assert.equal(rawVerified, true);

  // Payload JSON exact camelCase fields matching LicensePayload in license.rs
  const decodedPayload = JSON.parse(Buffer.from(parts[1], 'base64url').toString('utf8'));
  assert.deepEqual(decodedPayload, {
    licenseId: 'LIC-2026-0001',
    productId: PRODUCT_ID_LIFETIME,
    tier: 'pro_lifetime',
    issuedAt: now,
    expiresAt: 0,
    deviceId: 'dev-abc',
  });

  // Bound device succeeds; wrong device rejected; tampered payload rejected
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

  // Masking parity with license.rs::mask_sensitive_id
  assert.equal(maskSensitiveId('LIC-2026-0001'), '***0001');
  assert.equal(maskSensitiveId('abc'), '****');
  assert.equal(maskSensitiveId(''), '<empty>');
});

test('GET /healthz returns service metadata and enforces admin Bearer auth on /issue and /revoke', async () => {
  const srv = await startTestServer();
  try {
    const health = await srv.requestJson('GET', '/healthz');
    assert.equal(health.status, 200);
    assert.equal(health.json.ok, true);
    assert.equal(health.json.version, SERVER_VERSION);
    assert.equal(health.json.publicKeyHex.length, 64);
    assert.equal(health.json.recordCount, 0);

    // Missing admin token -> 401
    const noAuth = await srv.requestJson('POST', '/api/v1/license/issue', { tier: 'ProLifetime' });
    assert.equal(noAuth.status, 401);
    assert.equal(noAuth.json.errorCode, 'UNAUTHORIZED');

    // Wrong admin token -> 401
    const badAuth = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'ProLifetime' },
      { Authorization: 'Bearer wrong-token' }
    );
    assert.equal(badAuth.status, 401);

    // ProYearly missing expiresAt -> 400
    const badYearly = await srv.requestJson(
      'POST',
      '/api/v1/license/issue',
      { tier: 'ProYearly' },
      { Authorization: `Bearer ${ADMIN_TOKEN}` }
    );
    assert.equal(badYearly.status, 400);
    assert.equal(badYearly.json.errorCode, 'MISSING_YEARLY_EXPIRY');

    // Unauthenticated revoke -> 401
    const unauthRevoke = await srv.requestJson('POST', '/api/v1/license/revoke', { licenseId: 'LIC-X' });
    assert.equal(unauthRevoke.status, 401);
  } finally {
    await srv.close();
  }
});

test('Full lifecycle: issue -> activate 3 devices -> 4th rejected -> deactivate -> transfer to 4th -> Ed25519 verify -> refund revoke', async () => {
  const baseTime = 1_765_000_000_000;
  let clockMs = baseTime;
  const srv = await startTestServer({ now: () => clockMs });
  const authHeaders = { Authorization: `Bearer ${ADMIN_TOKEN}` };

  try {
    // 1. Issue ProLifetime license with default maxDevices = 3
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
    assert.ok(issued.json.offlineToken.startsWith('PINSHOT1.'));

    const { licenseCode, licenseId } = issued.json;

    // 2. Activate Device 1
    const act1 = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'win-desktop-001',
      deviceLabel: 'Studio PC',
    });
    assert.equal(act1.status, 200);
    assert.equal(act1.json.activated, true);
    assert.equal(act1.json.activeDeviceCount, 1);
    assert.equal(act1.json.maxDevices, 3);
    assert.equal(act1.json.licenseToken, act1.json.token);

    // Verify signed Ed25519 token offline against server raw public key
    const sigCheck1 = verifyLicenseToken(act1.json.licenseToken, srv.app.publicKeyRaw, {
      deviceId: 'win-desktop-001',
      nowMs: clockMs,
    });
    assert.equal(sigCheck1.valid, true);
    assert.equal(sigCheck1.payload.licenseId, licenseId);
    assert.equal(sigCheck1.payload.deviceId, 'win-desktop-001');

    // Re-activating same Device 1 is idempotent (still 1/3)
    const act1Again = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: licenseCode.toLowerCase(),
      deviceId: 'win-desktop-001',
    });
    assert.equal(act1Again.status, 200);
    assert.equal(act1Again.json.activeDeviceCount, 1);

    // 3. Activate Device 2 & Device 3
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

    // 4. 4th distinct device MUST be rejected with 409 DEVICE_LIMIT_REACHED
    const act4Blocked = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'mac-mini-004',
    });
    assert.equal(act4Blocked.status, 409);
    assert.equal(act4Blocked.json.ok, false);
    assert.equal(act4Blocked.json.errorCode, 'DEVICE_LIMIT_REACHED');
    assert.equal(act4Blocked.json.activeDeviceCount, 3);

    // 5. Reject unauthorized cross-device deactivate attempt using Device 2's token against Device 1
    const badDeact = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'win-desktop-001',
    });
    assert.equal(badDeact.status, 401);
    assert.equal(badDeact.json.errorCode, 'DEVICE_MISMATCH');

    // 6. Cleanly deactivate Device 2 using its signed offline token (transfer seat)
    const deact2 = await srv.requestJson('POST', '/api/v1/license/deactivate', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'mac-mbp-002',
    });
    assert.equal(deact2.status, 200);
    assert.equal(deact2.json.deactivated, true);
    assert.equal(deact2.json.removed, true);
    assert.equal(deact2.json.activeDeviceCount, 2);

    // Online verify on deactivated Device 2 reports DEVICE_NOT_BOUND
    const verifyDev2 = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: act2.json.licenseToken,
      deviceId: 'mac-mbp-002',
    });
    assert.equal(verifyDev2.status, 200);
    assert.equal(verifyDev2.json.valid, false);
    assert.equal(verifyDev2.json.deviceBound, false);
    assert.equal(verifyDev2.json.errorCode, 'DEVICE_NOT_BOUND');

    // 7. Transfer seat to Device 4 now SUCCEEDS!
    const act4Ok = await srv.requestJson('POST', '/api/v1/license/activate', {
      licenseCode,
      deviceId: 'mac-mini-004',
    });
    assert.equal(act4Ok.status, 200);
    assert.equal(act4Ok.json.activated, true);
    assert.equal(act4Ok.json.activeDeviceCount, 3);

    // Online verify on Device 4 succeeds
    const verifyDev4 = await srv.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: act4Ok.json.licenseToken,
      deviceId: 'mac-mini-004',
    });
    assert.equal(verifyDev4.status, 200);
    assert.equal(verifyDev4.json.valid, true);
    assert.equal(verifyDev4.json.verifiedBySignature, true);
    assert.equal(verifyDev4.json.revoked, false);
    assert.equal(verifyDev4.json.tier, 'pro_lifetime');

    // 8. Admin refund revocation blocks both future /activate AND online /verify for issued tokens!
    const revoked = await srv.requestJson(
      'POST',
      '/api/v1/license/revoke',
      { licenseId, reason: 'user_refund_approved' },
      authHeaders
    );
    assert.equal(revoked.status, 200);
    assert.equal(revoked.json.revoked, true);
    assert.equal(revoked.json.status, 'revoked');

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
    assert.equal(verifyAfterRevoke.json.errorCode, 'LICENSE_REVOKED');
  } finally {
    await srv.close();
  }
});

test('ProYearly expiry enforcement and atomic ledger restart persistence with zero plaintext secrets', async () => {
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
    assert.equal(issued.json.expiresAt, startMs + 30 * 86_400_000);
    yearlyCode = issued.json.licenseCode;

    const act = await srv1.requestJson('POST', '/api/v1/license/activate', {
      licenseCode: yearlyCode,
      deviceId,
    });
    assert.equal(act.status, 200);
    yearlyToken = act.json.licenseToken;

    // Audit raw ledger file on disk: MUST NOT contain raw licenseCode, raw deviceId, or admin token!
    const rawDisk = fs.readFileSync(storePath, 'utf8');
    assert.equal(rawDisk.includes(yearlyCode), false, 'raw licenseCode must never be stored in plaintext');
    assert.equal(rawDisk.includes(deviceId), false, 'raw deviceId must never be stored in plaintext');
    assert.equal(rawDisk.includes(ADMIN_TOKEN), false, 'admin token must never be persisted');
  } finally {
    await srv1.close();
  }

  // Restart a brand-new server instance reading the exact persisted ledger
  const srv2 = await startTestServer({
    tmpDir,
    storePath,
    now: () => clockMs,
  });
  try {
    // Still valid before expiry
    const okBefore = await srv2.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: yearlyToken,
      deviceId,
    });
    assert.equal(okBefore.status, 200);
    assert.equal(okBefore.json.valid, true);
    assert.equal(okBefore.json.tier, 'pro_yearly');

    // Advance clock past 30 days -> expired!
    clockMs = startMs + 31 * 86_400_000;

    const expiredVerify = await srv2.requestJson('POST', '/api/v1/license/verify', {
      licenseToken: yearlyToken,
      deviceId,
    });
    assert.equal(expiredVerify.status, 200);
    assert.equal(expiredVerify.json.valid, false);
    assert.equal(expiredVerify.json.expired, true);
    assert.equal(expiredVerify.json.errorCode, 'LICENSE_EXPIRED');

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
