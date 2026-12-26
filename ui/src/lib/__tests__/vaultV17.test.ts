import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import {
  DEFAULT_VAULT_SERVER_URL,
  DEFAULT_VAULT_WEB_PORTAL_URL,
  VAULT_V17_CHUNK_SIZE_BYTES,
  VAULT_V17_MAX_FILE_BYTES,
  computeSha256Hex,
  createVaultEventPoller,
  formatVaultBytes,
  splitHighlightSegments,
  vaultV17BatchZip,
  vaultV17CreateShare,
  vaultV17GetEvents,
  vaultV17GetVersions,
  vaultV17Move,
  vaultV17Rename,
  vaultV17RestoreVersion,
  vaultV17Search,
  vaultV17UpdateOcrIndex,
  vaultV17UploadChunked,
  type VaultV17Item,
  type VaultV17Quota,
  type VaultV17UploadProgress,
} from '../apiVaultV17';

const SAMPLE_QUOTA: VaultV17Quota = {
  isPro: true,
  usedBytes: 12_000,
  quotaBytes: 5 * 1024 * 1024 * 1024,
  itemCount: 3,
  trashCount: 0,
};

function makeSampleItem(overrides: Partial<VaultV17Item> = {}): VaultV17Item {
  return {
    id: 'vlt_abc12345678901',
    name: '合同扫描件.pdf',
    folderPath: '/合同中心',
    mimeType: 'application/pdf',
    sizeBytes: 10_000,
    sha256: 'a'.repeat(64),
    createdAt: 1_767_000_000_000,
    updatedAt: 1_767_000_000_000,
    trashedAt: null,
    ocrText: '甲方与乙方签署年度服务合同',
    tags: ['合同', '2026'],
    sourceDevice: 'Windows-PC',
    versionCount: 0,
    versions: [],
    ...overrides,
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('apiVaultV17 client & CloudVaultProDrawer compliance', () => {
  it('enforces zero Array.from(), zero <a download>, and zero tech-stack / competitor copy', () => {
    const apiSrc = readFileSync(resolve(__dirname, '../apiVaultV17.ts'), 'utf8');
    const drawerSrc = readFileSync(
      resolve(__dirname, '../../components/CloudVaultProDrawer.svelte'),
      'utf8'
    );

    expect(apiSrc).not.toContain('Array.from(');
    expect(drawerSrc).not.toContain('Array.from(');
    expect(apiSrc).not.toMatch(/\.download\s*=|<a[^>]+download\b/i);
    expect(drawerSrc).not.toMatch(/\.download\s*=|<a[^>]+download\b/i);

    const drawerUserCopy = drawerSrc
      .replace(/^\s*import\s+.*$/gm, '')
      .replace(/<svelte:window[^>]*>/g, '');
    const forbidden = new RegExp(
      [
        'Rust\\b',
        'Tauri\\b',
        'Svelte\\b',
        'React\\b',
        'Vue\\s*3',
        'Flutter',
        'Electron',
        'ArkTS',
        'WebCrypto',
        'WebAssembly',
        'Chromium',
        'Node\\.js',
        'Sni' + 'paste',
        'Clean' + 'Shot',
        'Cam' + 'Scanner',
        '扫描全' + '能王',
        '白' + '描',
        '夸' + '克',
        'OneID',
        'Ed25519',
        'PKCE',
      ].join('|'),
      'i'
    );
    expect(drawerUserCopy).not.toMatch(forbidden);
    expect(DEFAULT_VAULT_SERVER_URL).toBe('https://fwpt.cn/pinshot-api');
    expect(DEFAULT_VAULT_WEB_PORTAL_URL).toBe('https://fwpt.cn/pinshot-vault.html');
    expect(VAULT_V17_CHUNK_SIZE_BYTES).toBe(4 * 1024 * 1024);
    expect(VAULT_V17_MAX_FILE_BYTES).toBe(500 * 1024 * 1024);
  });

  it('computes accurate SHA-256 hex digest and formats sizes & search highlight segments safely', async () => {
    const bytes = new TextEncoder().encode('pinshot-vault-v17');
    const digest = await computeSha256Hex(bytes);
    expect(digest).toMatch(/^[a-f0-9]{64}$/);
    expect(await computeSha256Hex(new Blob([bytes]))).toBe(digest);

    expect(formatVaultBytes(0)).toBe('0 B');
    expect(formatVaultBytes(512)).toBe('512 B');
    expect(formatVaultBytes(2048)).toBe('2.0 KB');
    expect(formatVaultBytes(4 * 1024 * 1024)).toBe('4.00 MB');

    const segs = splitHighlightSegments('甲方签署年度采购合同，合同编号 2026', '合同 2026');
    expect(segs.filter((s) => s.highlighted).map((s) => s.text)).toEqual(['合同', '合同', '2026']);
    expect(segs.map((s) => s.text).join('')).toBe('甲方签署年度采购合同，合同编号 2026');
  });

  it('performs SHA-256 instant deduplication (秒传) with zero chunk transfers', async () => {
    const data = new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]);
    const item = makeSampleItem({ sizeBytes: data.byteLength });
    const calls: string[] = [];

    const mockFetch: typeof fetch = vi.fn(async (input) => {
      const url = String(input);
      calls.push(url);
      if (url.endsWith('/api/v1/vault/upload/init')) {
        return jsonResponse({ ok: true, instantDedup: true, item, quota: SAMPLE_QUOTA }, 201);
      }
      throw new Error(`Unexpected call: ${url}`);
    }) as unknown as typeof fetch;

    const phases: VaultV17UploadProgress['phase'][] = [];
    const res = await vaultV17UploadChunked(
      { accessToken: 'tok_demo', serverUrl: 'https://fwpt.cn/pinshot-api', fetchImpl: mockFetch },
      {
        file: data,
        fileName: '合同扫描件.pdf',
        folder: '/合同中心',
        onProgress: (p) => phases.push(p.phase),
      }
    );

    expect(res.instantDedup).toBe(true);
    expect(res.item.id).toBe(item.id);
    expect(calls).toHaveLength(1);
    expect(phases).toContain('instant_dedup');
  });

  it('resumes multi-chunk upload skipping already receivedChunks and retries transient chunk error', async () => {
    const data = new Uint8Array(10_000);
    for (let i = 0; i < data.length; i++) data[i] = i & 0xff;
    const item = makeSampleItem({ sizeBytes: data.byteLength });
    const uploadedChunkIndices: number[] = [];
    let chunk1Attempts = 0;

    const mockFetch: typeof fetch = vi.fn(async (input, init) => {
      const url = String(input);
      if (url.endsWith('/api/v1/vault/upload/init')) {
        return jsonResponse({
          ok: true,
          instantDedup: false,
          resumed: true,
          uploadId: 'upl_resume123456',
          chunkSize: 4096,
          totalChunks: 3,
          receivedChunks: [0],
        });
      }
      const chunkMatch = /\/api\/v1\/vault\/upload\/chunk\/upl_resume123456\/(\d+)$/.exec(url);
      if (chunkMatch) {
        const idx = Number(chunkMatch[1]);
        expect(init?.method).toBe('PUT');
        const headers = init?.headers as Record<string, string>;
        expect(headers['X-Chunk-Sha256']).toMatch(/^[a-f0-9]{64}$/);
        if (idx === 1 && chunk1Attempts === 0) {
          chunk1Attempts += 1;
          return jsonResponse({ ok: false, error: 'temporary hiccup' }, 502);
        }
        uploadedChunkIndices.push(idx);
        return jsonResponse({
          ok: true,
          uploadId: 'upl_resume123456',
          chunkIndex: idx,
          receivedChunks: [0, ...uploadedChunkIndices],
          totalChunks: 3,
        });
      }
      if (url.endsWith('/api/v1/vault/upload/complete/upl_resume123456')) {
        return jsonResponse({ ok: true, item, quota: SAMPLE_QUOTA }, 201);
      }
      throw new Error(`Unexpected call: ${url}`);
    }) as unknown as typeof fetch;

    const res = await vaultV17UploadChunked(
      { accessToken: 'tok_demo', fetchImpl: mockFetch },
      {
        file: data,
        fileName: '合同扫描件.pdf',
        folder: '/合同中心',
        ocrText: '年度采购合同',
        tags: ['合同'],
        sourceDevice: 'Win11-Pro',
      }
    );

    expect(res.instantDedup).toBe(false);
    expect(res.resumed).toBe(true);
    expect(uploadedChunkIndices).toEqual([1, 2]);
    expect(chunk1Attempts).toBe(1);
  });

  it('calls rename, move, batch-zip, versions/rollback, share, ocr-index, search, and delta event poller cleanly', async () => {
    const item = makeSampleItem();
    let eventPollCount = 0;

    const mockFetch: typeof fetch = vi.fn(async (input, init) => {
      const url = String(input);
      if (url.includes('/api/v1/vault/rename/')) {
        const body = JSON.parse(String(init?.body || '{}')) as { newName: string };
        return jsonResponse({ ok: true, item: { ...item, name: body.newName } });
      }
      if (url.endsWith('/api/v1/vault/move')) {
        return jsonResponse({
          ok: true,
          targetFolder: '/归档',
          movedCount: 1,
          items: [{ ...item, folderPath: '/归档' }],
          allFolders: ['/', '/归档'],
        });
      }
      if (url.endsWith('/api/v1/vault/batch-zip')) {
        return new Response(new Uint8Array([0x50, 0x4b, 0x03, 0x04]), {
          status: 200,
          headers: { 'Content-Type': 'application/zip' },
        });
      }
      if (url.includes('/api/v1/vault/versions/') && url.includes('/restore/')) {
        return jsonResponse({
          ok: true,
          restoredVersionId: 'ver_111122223333',
          item,
          quota: SAMPLE_QUOTA,
        });
      }
      if (url.includes('/api/v1/vault/versions/')) {
        return jsonResponse({
          ok: true,
          itemId: item.id,
          current: {
            name: item.name,
            folderPath: item.folderPath,
            sizeBytes: item.sizeBytes,
            sha256: item.sha256,
            updatedAt: item.updatedAt,
          },
          versions: [
            {
              versionId: 'ver_111122223333',
              sizeBytes: 9000,
              sha256: 'b'.repeat(64),
              createdAt: 1_766_999_000_000,
              blobName: 'ver_111122223333.bin',
            },
          ],
        });
      }
      if (url.includes('/api/v1/vault/share/')) {
        return jsonResponse(
          {
            ok: true,
            shareId: 'sh_abc12345',
            shortId: 'sh_abc12345',
            shareUrl: 'https://fwpt.cn/pinshot-api/s/sh_abc12345',
            rawUrl: 'https://fwpt.cn/pinshot-api/s/sh_abc12345/raw',
            expiresAt: 1_767_500_000_000,
            hasPassword: true,
            maxViews: 5,
            manageToken: 'mgmt_123',
          },
          201
        );
      }
      if (url.includes('/api/v1/vault/ocr-index/')) {
        return jsonResponse({ ok: true, item: { ...item, ocrText: '更新后正文' } });
      }
      if (url.includes('/api/v1/vault/search?')) {
        return jsonResponse({
          ok: true,
          query: '合同',
          folder: '/',
          total: 1,
          results: [
            {
              ...item,
              score: 90,
              matchField: 'ocrText',
              matchFields: ['fileName', 'ocrText'],
              matchSnippet: '甲方与乙方签署年度服务合同',
            },
          ],
        });
      }
      if (url.includes('/api/v1/vault/events?')) {
        eventPollCount += 1;
        if (eventPollCount === 1) {
          return jsonResponse({ ok: true, cursor: 5, events: [] });
        }
        return jsonResponse({
          ok: true,
          cursor: 6,
          events: [
            {
              seq: 6,
              type: 'upload',
              itemId: item.id,
              itemName: '新扫描件.pdf',
              folderPath: '/扫描归档',
              sourceDevice: 'HarmonyOS-Pad',
              createdAt: 1_767_001_000_000,
            },
          ],
        });
      }
      throw new Error(`Unexpected request: ${url}`);
    }) as unknown as typeof fetch;

    const cfg = { accessToken: 'tok_demo', fetchImpl: mockFetch };

    const renamed = await vaultV17Rename(cfg, item.id, '终版合同.pdf');
    expect(renamed.item.name).toBe('终版合同.pdf');

    const moved = await vaultV17Move(cfg, [item.id], '/归档');
    expect(moved.targetFolder).toBe('/归档');

    const zipBytes = await vaultV17BatchZip(cfg, [item.id]);
    expect(zipBytes[0]).toBe(0x50);
    expect(zipBytes[1]).toBe(0x4b);

    const vers = await vaultV17GetVersions(cfg, item.id);
    expect(vers.versions).toHaveLength(1);

    const rolled = await vaultV17RestoreVersion(cfg, item.id, 'ver_111122223333');
    expect(rolled.restoredVersionId).toBe('ver_111122223333');

    const shared = await vaultV17CreateShare(cfg, item.id, {
      password: 'abc',
      expiresInHours: 24,
      maxViews: 5,
    });
    expect(shared.hasPassword).toBe(true);
    expect(shared.shareUrl).toContain('/s/sh_abc12345');

    const indexed = await vaultV17UpdateOcrIndex(cfg, item.id, { ocrText: '更新后正文', tags: ['重要'] });
    expect(indexed.item.ocrText).toBe('更新后正文');

    const searched = await vaultV17Search(cfg, '合同', '/');
    expect(searched.total).toBe(1);
    expect(searched.results[0].matchSnippet).toContain('合同');

    const directEvents = await vaultV17GetEvents(cfg, 0);
    expect(directEvents.cursor).toBe(5);

    const receivedBatches: number[] = [];
    const poller = createVaultEventPoller(cfg, {
      initialCursor: 5,
      onEvents: (evs, nextCursor) => {
        receivedBatches.push(evs.length, nextCursor);
      },
    });
    await poller.pollOnce();
    expect(poller.getCursor()).toBe(6);
    expect(receivedBatches).toEqual([1, 6]);
  });
});
