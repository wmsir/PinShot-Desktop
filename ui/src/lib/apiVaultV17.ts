/**
 * 瞬贴 PinShot — Personal Cloud Document Vault v1.17 Client
 * Supports 4 MB chunked resumable upload (up to 500 MB), SHA-256 instant dedup,
 * rename, move, batch ZIP download, 5-revision version history rollback,
 * 1-click public share links, cross-folder OCR full-text search & delta event polling.
 */

export const DEFAULT_VAULT_SERVER_URL = 'https://fwpt.cn/pinshot-api';
export const DEFAULT_VAULT_WEB_PORTAL_URL = 'https://fwpt.cn/pinshot-vault.html';
export const VAULT_V17_CHUNK_SIZE_BYTES = 4 * 1024 * 1024;
export const VAULT_V17_MAX_FILE_BYTES = 500 * 1024 * 1024;

export interface VaultV17VersionEntry {
  versionId: string;
  sizeBytes: number;
  sha256: string;
  createdAt: number;
  blobName: string;
}

export interface VaultV17Item {
  id: string;
  name: string;
  folderPath: string;
  mimeType: string;
  sizeBytes: number;
  sha256: string;
  createdAt: number;
  updatedAt: number;
  trashedAt: number | null;
  ocrText: string;
  tags: string[];
  sourceDevice: string;
  versionCount: number;
  versions: VaultV17VersionEntry[];
}

export interface VaultV17Quota {
  isPro: boolean;
  usedBytes: number;
  quotaBytes: number;
  itemCount: number;
  trashCount: number;
}

export interface VaultV17FolderNode {
  name: string;
  path: string;
}

export interface VaultV17ListResponse extends VaultV17Quota {
  ok: boolean;
  folder: string;
  folders: VaultV17FolderNode[];
  allFolders: string[];
  items: VaultV17Item[];
}

export interface VaultV17VersionsResponse {
  ok: boolean;
  itemId: string;
  current: {
    name: string;
    folderPath: string;
    sizeBytes: number;
    sha256: string;
    updatedAt: number;
  };
  versions: VaultV17VersionEntry[];
}

export interface VaultV17ShareResult {
  ok: boolean;
  shareId: string;
  shortId: string;
  shareUrl: string;
  rawUrl: string;
  expiresAt: number;
  hasPassword: boolean;
  maxViews: number;
  manageToken: string;
}

export interface VaultV17SearchHit extends VaultV17Item {
  score: number;
  matchField: 'fileName' | 'tags' | 'ocrText';
  matchFields: string[];
  matchSnippet: string;
}

export interface VaultV17SearchResponse {
  ok: boolean;
  query: string;
  folder: string;
  total: number;
  results: VaultV17SearchHit[];
}

export interface VaultV17Event {
  seq: number;
  type: string;
  itemId: string;
  itemName: string;
  folderPath: string;
  sourceDevice: string;
  createdAt: number;
  [key: string]: unknown;
}

export interface VaultV17EventsResponse {
  ok: boolean;
  cursor: number;
  events: VaultV17Event[];
}

export interface VaultV17UploadProgress {
  phase: 'hashing' | 'init' | 'instant_dedup' | 'uploading' | 'completing' | 'done';
  percent: number;
  uploadedBytes: number;
  totalBytes: number;
  chunkIndex: number;
  totalChunks: number;
  instantDedup?: boolean;
}

export interface VaultV17ChunkedUploadResult {
  instantDedup: boolean;
  resumed: boolean;
  item: VaultV17Item;
  quota: VaultV17Quota;
}

export interface VaultV17ClientConfig {
  accessToken: string;
  serverUrl?: string;
  fetchImpl?: typeof fetch;
}

export interface VaultV17ChunkedUploadParams {
  file: Blob | Uint8Array;
  fileName: string;
  folder?: string;
  mimeType?: string;
  ocrText?: string;
  tags?: string[];
  sourceDevice?: string;
  overwrite?: boolean;
  maxChunkRetries?: number;
  signal?: AbortSignal;
  onProgress?: (progress: VaultV17UploadProgress) => void;
}

export interface VaultV17ShareOptions {
  password?: string;
  expiresInHours?: number;
  maxViews?: number;
  title?: string;
  allowDownload?: boolean;
}

export interface HighlightSegment {
  text: string;
  highlighted: boolean;
}

function resolveBaseUrl(serverUrl?: string): string {
  const raw = String(serverUrl || DEFAULT_VAULT_SERVER_URL).trim();
  return raw.replace(/\/+$/, '');
}

function resolveFetch(fetchImpl?: typeof fetch): typeof fetch {
  if (fetchImpl) return fetchImpl;
  if (typeof globalThis.fetch === 'function') {
    return globalThis.fetch.bind(globalThis);
  }
  throw new Error('当前环境缺少网络请求能力');
}

function bytesToHex(bytes: Uint8Array): string {
  let hex = '';
  for (let i = 0; i < bytes.length; i++) {
    hex += bytes[i].toString(16).padStart(2, '0');
  }
  return hex;
}

async function readBlobOrBytes(input: Blob | Uint8Array): Promise<Uint8Array> {
  if (input instanceof Uint8Array) {
    return input;
  }
  const buf = await input.arrayBuffer();
  return new Uint8Array(buf);
}

async function sliceInputBytes(
  input: Blob | Uint8Array,
  start: number,
  end: number
): Promise<Uint8Array> {
  if (input instanceof Uint8Array) {
    return input.subarray(start, end);
  }
  const slice = input.slice(start, end);
  return new Uint8Array(await slice.arrayBuffer());
}

/**
 * Computes lowercase 64-character SHA-256 hex digest using standard subtle digest.
 */
export async function computeSha256Hex(data: Blob | Uint8Array): Promise<string> {
  const bytes = await readBlobOrBytes(data);
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const digest = await globalThis.crypto.subtle.digest('SHA-256', copy.buffer);
  return bytesToHex(new Uint8Array(digest));
}

async function parseResponseJson<T>(res: Response): Promise<T> {
  const txt = await res.text();
  let parsed: Record<string, unknown> = {};
  try {
    parsed = txt ? (JSON.parse(txt) as Record<string, unknown>) : {};
  } catch {
    parsed = {
      ok: false,
      error: `云空间服务暂时不可用（HTTP ${res.status}）`,
    };
  }
  if (!res.ok || parsed.ok === false) {
    const msg =
      typeof parsed.error === 'string' && parsed.error.trim()
        ? parsed.error
        : `请求失败（HTTP ${res.status}）`;
    const err = new Error(msg) as Error & { status?: number; errorCode?: string };
    err.status = res.status;
    if (typeof parsed.errorCode === 'string') {
      err.errorCode = parsed.errorCode;
    }
    throw err;
  }
  return parsed as T;
}

async function vaultJsonRequest<T>(
  cfg: VaultV17ClientConfig,
  path: string,
  options: {
    method?: string;
    body?: unknown;
    headers?: Record<string, string>;
    signal?: AbortSignal;
  } = {}
): Promise<T> {
  const token = String(cfg.accessToken || '').trim();
  if (!token) {
    throw new Error('请先登录官方账号后再访问个人云文档空间');
  }
  const f = resolveFetch(cfg.fetchImpl);
  const headers: Record<string, string> = {
    Accept: 'application/json',
    Authorization: `Bearer ${token}`,
    ...(options.headers || {}),
  };
  let bodyStr: string | undefined;
  if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    bodyStr = JSON.stringify(options.body);
  }
  const res = await f(`${resolveBaseUrl(cfg.serverUrl)}${path}`, {
    method: options.method || 'GET',
    headers,
    body: bodyStr,
    signal: options.signal,
    cache: 'no-store',
  });
  return parseResponseJson<T>(res);
}

export async function vaultV17GetQuota(cfg: VaultV17ClientConfig): Promise<VaultV17Quota> {
  return vaultJsonRequest<VaultV17Quota & { ok: boolean }>(cfg, '/api/v1/vault/quota');
}

export async function vaultV17List(
  cfg: VaultV17ClientConfig,
  opts: { folder?: string; includeTrash?: boolean; trashOnly?: boolean } = {}
): Promise<VaultV17ListResponse> {
  const qs = new URLSearchParams();
  qs.set('folder', opts.folder || '/');
  if (opts.includeTrash) qs.set('includeTrash', '1');
  if (opts.trashOnly) qs.set('trashOnly', '1');
  return vaultJsonRequest<VaultV17ListResponse>(cfg, `/api/v1/vault/list?${qs.toString()}`);
}

export async function vaultV17Mkdir(
  cfg: VaultV17ClientConfig,
  folderPath: string
): Promise<{ ok: boolean; folderPath: string; created: boolean; allFolders: string[] }> {
  return vaultJsonRequest(cfg, '/api/v1/vault/mkdir', {
    method: 'POST',
    body: { folderPath },
  });
}

/**
 * 4 MB chunked resumable upload (up to 500 MB) with SHA-256 instant deduplication (秒传)
 * and automatic checkpoint resume on retry.
 */
export async function vaultV17UploadChunked(
  cfg: VaultV17ClientConfig,
  params: VaultV17ChunkedUploadParams
): Promise<VaultV17ChunkedUploadResult> {
  const token = String(cfg.accessToken || '').trim();
  if (!token) {
    throw new Error('请先登录官方账号后再上传文档');
  }
  const totalBytes =
    params.file instanceof Uint8Array ? params.file.byteLength : params.file.size;
  if (totalBytes <= 0) {
    throw new Error('上传文档内容不能为空');
  }
  if (totalBytes > VAULT_V17_MAX_FILE_BYTES) {
    throw new Error('单个上传文档不能超过 500 MB');
  }

  params.onProgress?.({
    phase: 'hashing',
    percent: 2,
    uploadedBytes: 0,
    totalBytes,
    chunkIndex: 0,
    totalChunks: Math.max(1, Math.ceil(totalBytes / VAULT_V17_CHUNK_SIZE_BYTES)),
  });

  const sha256 = await computeSha256Hex(params.file);
  if (params.signal?.aborted) {
    throw new Error('已取消上传');
  }

  params.onProgress?.({
    phase: 'init',
    percent: 5,
    uploadedBytes: 0,
    totalBytes,
    chunkIndex: 0,
    totalChunks: Math.max(1, Math.ceil(totalBytes / VAULT_V17_CHUNK_SIZE_BYTES)),
  });

  const initResp = await vaultJsonRequest<{
    ok: boolean;
    instantDedup: boolean;
    resumed?: boolean;
    item?: VaultV17Item;
    quota?: VaultV17Quota;
    uploadId?: string;
    chunkSize?: number;
    totalChunks?: number;
    receivedChunks?: number[];
  }>(cfg, '/api/v1/vault/upload/init', {
    method: 'POST',
    signal: params.signal,
    body: {
      folder: params.folder || '/',
      fileName: params.fileName,
      mimeType: params.mimeType || undefined,
      totalBytes,
      sha256,
      ocrText: params.ocrText,
      tags: params.tags,
      sourceDevice: params.sourceDevice,
      overwrite: params.overwrite !== false,
    },
  });

  if (initResp.instantDedup && initResp.item && initResp.quota) {
    params.onProgress?.({
      phase: 'instant_dedup',
      percent: 100,
      uploadedBytes: totalBytes,
      totalBytes,
      chunkIndex: 1,
      totalChunks: 1,
      instantDedup: true,
    });
    return {
      instantDedup: true,
      resumed: false,
      item: initResp.item,
      quota: initResp.quota,
    };
  }

  const uploadId = String(initResp.uploadId || '');
  const chunkSize = Number(initResp.chunkSize || VAULT_V17_CHUNK_SIZE_BYTES);
  const totalChunks = Number(initResp.totalChunks || Math.ceil(totalBytes / chunkSize));
  const receivedSet = new Set<number>(initResp.receivedChunks || []);
  const maxRetries = Math.max(0, Math.min(4, Number(params.maxChunkRetries ?? 2)));
  const f = resolveFetch(cfg.fetchImpl);
  const baseUrl = resolveBaseUrl(cfg.serverUrl);

  let uploadedBytes = 0;
  for (const idx of receivedSet) {
    const start = idx * chunkSize;
    const end = Math.min(totalBytes, start + chunkSize);
    uploadedBytes += Math.max(0, end - start);
  }

  for (let idx = 0; idx < totalChunks; idx++) {
    if (params.signal?.aborted) {
      throw new Error('已取消上传');
    }
    if (receivedSet.has(idx)) {
      continue;
    }
    const start = idx * chunkSize;
    const end = Math.min(totalBytes, start + chunkSize);
    const chunkBytes = await sliceInputBytes(params.file, start, end);
    const chunkSha = await computeSha256Hex(chunkBytes);

    let lastErr: unknown = null;
    for (let attempt = 0; attempt <= maxRetries; attempt++) {
      if (params.signal?.aborted) {
        throw new Error('已取消上传');
      }
      try {
        const bodyCopy = new Uint8Array(chunkBytes.byteLength);
        bodyCopy.set(chunkBytes);
        const res = await f(
          `${baseUrl}/api/v1/vault/upload/chunk/${encodeURIComponent(uploadId)}/${idx}`,
          {
            method: 'PUT',
            headers: {
              Authorization: `Bearer ${token}`,
              'Content-Type': 'application/octet-stream',
              'X-Chunk-Sha256': chunkSha,
            },
            body: bodyCopy,
            signal: params.signal,
            cache: 'no-store',
          }
        );
        await parseResponseJson<{ ok: boolean; receivedChunks: number[]; totalChunks: number }>(res);
        lastErr = null;
        break;
      } catch (err) {
        lastErr = err;
        if (attempt >= maxRetries) {
          throw err;
        }
      }
    }
    if (lastErr) {
      throw lastErr;
    }

    uploadedBytes += chunkBytes.byteLength;
    const pct = Math.min(96, Math.max(6, Math.round((uploadedBytes / totalBytes) * 92) + 4));
    params.onProgress?.({
      phase: 'uploading',
      percent: pct,
      uploadedBytes,
      totalBytes,
      chunkIndex: idx + 1,
      totalChunks,
    });
  }

  params.onProgress?.({
    phase: 'completing',
    percent: 98,
    uploadedBytes: totalBytes,
    totalBytes,
    chunkIndex: totalChunks,
    totalChunks,
  });

  const completed = await vaultJsonRequest<{
    ok: boolean;
    item: VaultV17Item;
    quota: VaultV17Quota;
  }>(cfg, `/api/v1/vault/upload/complete/${encodeURIComponent(uploadId)}`, {
    method: 'POST',
    signal: params.signal,
    body: {},
  });

  params.onProgress?.({
    phase: 'done',
    percent: 100,
    uploadedBytes: totalBytes,
    totalBytes,
    chunkIndex: totalChunks,
    totalChunks,
  });

  return {
    instantDedup: false,
    resumed: Boolean(initResp.resumed),
    item: completed.item,
    quota: completed.quota,
  };
}

export async function vaultV17Rename(
  cfg: VaultV17ClientConfig,
  itemId: string,
  newName: string
): Promise<{ ok: boolean; item: VaultV17Item }> {
  return vaultJsonRequest(cfg, `/api/v1/vault/rename/${encodeURIComponent(itemId)}`, {
    method: 'POST',
    body: { newName },
  });
}

export async function vaultV17Move(
  cfg: VaultV17ClientConfig,
  itemIds: string[],
  targetFolder: string
): Promise<{
  ok: boolean;
  targetFolder: string;
  movedCount: number;
  items: VaultV17Item[];
  allFolders: string[];
}> {
  return vaultJsonRequest(cfg, '/api/v1/vault/move', {
    method: 'POST',
    body: { itemIds, targetFolder },
  });
}

export async function vaultV17BatchZip(
  cfg: VaultV17ClientConfig,
  itemIds: string[]
): Promise<Uint8Array> {
  const token = String(cfg.accessToken || '').trim();
  if (!token) {
    throw new Error('请先登录官方账号后再批量打包下载');
  }
  const f = resolveFetch(cfg.fetchImpl);
  const res = await f(`${resolveBaseUrl(cfg.serverUrl)}/api/v1/vault/batch-zip`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({ itemIds }),
    cache: 'no-store',
  });
  if (!res.ok) {
    await parseResponseJson(res);
  }
  return new Uint8Array(await res.arrayBuffer());
}

export async function vaultV17DownloadItem(
  cfg: VaultV17ClientConfig,
  itemId: string
): Promise<{ bytes: Uint8Array; mimeType: string; sha256: string }> {
  const token = String(cfg.accessToken || '').trim();
  if (!token) {
    throw new Error('请先登录官方账号后再下载文档');
  }
  const f = resolveFetch(cfg.fetchImpl);
  const res = await f(
    `${resolveBaseUrl(cfg.serverUrl)}/api/v1/vault/download/${encodeURIComponent(itemId)}`,
    {
      method: 'GET',
      headers: { Authorization: `Bearer ${token}` },
      cache: 'no-store',
    }
  );
  if (!res.ok) {
    await parseResponseJson(res);
  }
  return {
    bytes: new Uint8Array(await res.arrayBuffer()),
    mimeType: res.headers.get('content-type') || 'application/octet-stream',
    sha256: res.headers.get('x-vault-sha256') || '',
  };
}

export async function vaultV17GetVersions(
  cfg: VaultV17ClientConfig,
  itemId: string
): Promise<VaultV17VersionsResponse> {
  return vaultJsonRequest(cfg, `/api/v1/vault/versions/${encodeURIComponent(itemId)}`);
}

export async function vaultV17RestoreVersion(
  cfg: VaultV17ClientConfig,
  itemId: string,
  versionId: string
): Promise<{ ok: boolean; restoredVersionId: string; item: VaultV17Item; quota: VaultV17Quota }> {
  return vaultJsonRequest(
    cfg,
    `/api/v1/vault/versions/${encodeURIComponent(itemId)}/restore/${encodeURIComponent(versionId)}`,
    { method: 'POST', body: {} }
  );
}

export async function vaultV17CreateShare(
  cfg: VaultV17ClientConfig,
  itemId: string,
  options: VaultV17ShareOptions = {}
): Promise<VaultV17ShareResult> {
  return vaultJsonRequest(cfg, `/api/v1/vault/share/${encodeURIComponent(itemId)}`, {
    method: 'POST',
    body: {
      password: options.password || '',
      expiresInHours: options.expiresInHours ?? 168,
      maxViews: options.maxViews ?? 0,
      title: options.title || '',
      allowDownload: options.allowDownload !== false,
    },
  });
}

export async function vaultV17UpdateOcrIndex(
  cfg: VaultV17ClientConfig,
  itemId: string,
  payload: { ocrText?: string; tags?: string[]; sourceDevice?: string }
): Promise<{ ok: boolean; item: VaultV17Item }> {
  return vaultJsonRequest(cfg, `/api/v1/vault/ocr-index/${encodeURIComponent(itemId)}`, {
    method: 'POST',
    body: payload,
  });
}

export async function vaultV17Search(
  cfg: VaultV17ClientConfig,
  query: string,
  folder = '/',
  includeTrash = false
): Promise<VaultV17SearchResponse> {
  const qs = new URLSearchParams();
  qs.set('q', query);
  qs.set('folder', folder || '/');
  if (includeTrash) qs.set('includeTrash', '1');
  return vaultJsonRequest(cfg, `/api/v1/vault/search?${qs.toString()}`);
}

export async function vaultV17GetEvents(
  cfg: VaultV17ClientConfig,
  since = 0
): Promise<VaultV17EventsResponse> {
  const safeSince = Math.max(0, Math.trunc(Number(since || 0)));
  return vaultJsonRequest(cfg, `/api/v1/vault/events?since=${safeSince}`);
}

export async function vaultV17Trash(
  cfg: VaultV17ClientConfig,
  itemId: string
): Promise<{ ok: boolean; trashed: boolean; item: VaultV17Item } & VaultV17Quota> {
  return vaultJsonRequest(cfg, `/api/v1/vault/trash/${encodeURIComponent(itemId)}`, {
    method: 'POST',
    body: {},
  });
}

export async function vaultV17Restore(
  cfg: VaultV17ClientConfig,
  itemId: string
): Promise<{ ok: boolean; restored: boolean; item: VaultV17Item } & VaultV17Quota> {
  return vaultJsonRequest(cfg, `/api/v1/vault/restore/${encodeURIComponent(itemId)}`, {
    method: 'POST',
    body: {},
  });
}

export async function vaultV17Purge(
  cfg: VaultV17ClientConfig,
  itemId: string
): Promise<{ ok: boolean; purged: boolean; itemId: string } & VaultV17Quota> {
  return vaultJsonRequest(cfg, `/api/v1/vault/purge/${encodeURIComponent(itemId)}`, {
    method: 'DELETE',
  });
}

export interface VaultEventPollerOptions {
  initialCursor?: number;
  intervalMs?: number;
  onEvents: (events: VaultV17Event[], nextCursor: number) => void;
  onError?: (err: unknown) => void;
}

export interface VaultEventPoller {
  start: () => void;
  stop: () => void;
  pollOnce: () => Promise<VaultV17EventsResponse | null>;
  getCursor: () => number;
  setCursor: (cursor: number) => void;
}

/**
 * Lightweight incremental event cursor poller for cross-device new-scan notifications.
 */
export function createVaultEventPoller(
  cfg: VaultV17ClientConfig,
  options: VaultEventPollerOptions
): VaultEventPoller {
  let cursor = Math.max(0, Math.trunc(Number(options.initialCursor || 0)));
  let timer: ReturnType<typeof setInterval> | null = null;
  let inFlight = false;
  let seeded = options.initialCursor !== undefined;
  const intervalMs = Math.max(2000, Math.trunc(Number(options.intervalMs || 12000)));

  async function pollOnce(): Promise<VaultV17EventsResponse | null> {
    if (inFlight || !cfg.accessToken) return null;
    inFlight = true;
    try {
      const resp = await vaultV17GetEvents(cfg, cursor);
      const nextCursor = Math.max(cursor, Number(resp.cursor || 0));
      if (!seeded) {
        // First poll establishes cursor baseline without flooding historical toasts
        seeded = true;
        cursor = nextCursor;
        return resp;
      }
      cursor = nextCursor;
      if (resp.events.length > 0) {
        options.onEvents(resp.events, cursor);
      }
      return resp;
    } catch (err) {
      options.onError?.(err);
      return null;
    } finally {
      inFlight = false;
    }
  }

  function start(): void {
    if (timer !== null) return;
    void pollOnce();
    timer = setInterval(() => {
      void pollOnce();
    }, intervalMs);
  }

  function stop(): void {
    if (timer !== null) {
      clearInterval(timer);
      timer = null;
    }
  }

  return {
    start,
    stop,
    pollOnce,
    getCursor: () => cursor,
    setCursor: (next: number) => {
      cursor = Math.max(0, Math.trunc(Number(next || 0)));
      seeded = true;
    },
  };
}

export function formatVaultBytes(bytes: number): string {
  const n = Number(bytes || 0);
  if (!Number.isFinite(n) || n <= 0) return '0 B';
  if (n < 1024) return `${Math.round(n)} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

/**
 * Typed OneID Cloud Vault client session fetched in-memory from host secure storage.
 */
import { invoke } from '@tauri-apps/api/core';

export interface VaultV17ClientSession {
  loggedIn: boolean;
  serverUrl: string;
  accessToken: string;
  accountName: string;
  accountEmail: string;
  isPro: boolean;
}

export async function docVaultGetClientSession(): Promise<VaultV17ClientSession> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
    return {
      loggedIn: false,
      serverUrl: DEFAULT_VAULT_SERVER_URL,
      accessToken: '',
      accountName: '',
      accountEmail: '',
      isPro: false,
    };
  }
  return invoke<VaultV17ClientSession>('doc_vault_get_client_session');
}

/**
 * Safely splits text into highlight segments for XSS-free <mark> rendering.
 */
export function splitHighlightSegments(text: string, query: string): HighlightSegment[] {
  const raw = String(text || '');
  const terms = String(query || '')
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  if (!raw || terms.length === 0) {
    return raw ? [{ text: raw, highlighted: false }] : [];
  }
  const lower = raw.toLowerCase();
  const ranges: Array<[number, number]> = [];
  for (const term of terms) {
    let pos = 0;
    while (pos < lower.length) {
      const idx = lower.indexOf(term, pos);
      if (idx < 0) break;
      ranges.push([idx, idx + term.length]);
      pos = idx + term.length;
    }
  }
  if (ranges.length === 0) {
    return [{ text: raw, highlighted: false }];
  }
  ranges.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const merged: Array<[number, number]> = [];
  for (const r of ranges) {
    const prev = merged[merged.length - 1];
    if (!prev || r[0] > prev[1]) {
      merged.push([r[0], r[1]]);
    } else if (r[1] > prev[1]) {
      prev[1] = r[1];
    }
  }
  const out: HighlightSegment[] = [];
  let cursor = 0;
  for (const [start, end] of merged) {
    if (start > cursor) {
      out.push({ text: raw.slice(cursor, start), highlighted: false });
    }
    out.push({ text: raw.slice(start, end), highlighted: true });
    cursor = end;
  }
  if (cursor < raw.length) {
    out.push({ text: raw.slice(cursor), highlighted: false });
  }
  return out;
}
