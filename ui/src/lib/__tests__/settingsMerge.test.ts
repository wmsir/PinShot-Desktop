import { describe, expect, it } from 'vitest';
import { mergeSettingsPreservingRefs } from '../settingsMerge';

describe('mergeSettingsPreservingRefs', () => {
  it('keeps unchanged nested objects so local drafts are not reset', () => {
    const prev = { count: 1, upload: { url: 'https://a' }, storage: { dir: '/x' } };
    const next = { count: 2, upload: { url: 'https://a' }, storage: { dir: '/x' } };
    const merged = mergeSettingsPreservingRefs(prev, next);
    expect(merged).not.toBe(prev);
    expect(merged.count).toBe(2);
    expect(merged.upload).toBe(prev.upload);
    expect(merged.storage).toBe(prev.storage);
  });

  it('takes the new object when a nested field really changed', () => {
    const prev = { upload: { url: 'https://a' } };
    const next = { upload: { url: 'https://b' } };
    expect(mergeSettingsPreservingRefs(prev, next).upload).toBe(next.upload);
  });

  it('returns the previous object when nothing changed', () => {
    const prev = { count: 1, upload: { url: 'https://a' } };
    const next = { count: 1, upload: { url: 'https://a' } };
    expect(mergeSettingsPreservingRefs(prev, next)).toBe(prev);
  });
});
