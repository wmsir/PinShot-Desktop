import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  DEFAULT_LIFETIME_PRICE_LABEL,
  DEFAULT_YEARLY_PRICE_LABEL,
  DEVELOPER_LEGAL_ENTITY,
  FEATURE_TIER_MATRIX,
  SUPPORT_EMAIL,
  type ProFeatureKey,
} from '../types';

describe('FEATURE_TIER_MATRIX parity with pinshot-core types.rs', () => {
  it('keeps manual Mosaic and Blur permanently FREE and covers all 7 ProFeatureKey values', () => {
    const mosaic = FEATURE_TIER_MATRIX.find((item) => item.featureId === 'manual_mosaic_blur');
    expect(mosaic).toBeDefined();
    expect(mosaic?.isFree).toBe(true);
    expect(mosaic?.proFeatureKey).toBeUndefined();

    const requiredProKeys: ProFeatureKey[] = [
      'unlimited_pin',
      'long_screenshot',
      'advanced_annotation',
      'offline_ocr',
      'screen_record',
      'cloud_upload',
      'guide_export',
      'ai_subtitle_study',
      'media_poster_wall',
      'pro_video_enhance',
    ];
    for (const key of requiredProKeys) {
      expect(
        FEATURE_TIER_MATRIX.some((item) => !item.isFree && item.proFeatureKey === key)
      ).toBe(true);
    }
  });

  it('matches Rust canonical_feature_tier_matrix feature IDs 1:1', () => {
    const rustSrc = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-core/src/types.rs'),
      'utf8'
    );
    const rustIds = [...rustSrc.matchAll(/feature_id:\s*"([a-z0-9_]+)"/g)].map((m) => m[1]);
    const tsIds = FEATURE_TIER_MATRIX.map((item) => item.featureId);
    expect(tsIds).toEqual(rustIds);
  });

  it('maintains compliant brand entity, pricing defaults, and zero AI-redaction hype', () => {
    expect(DEVELOPER_LEGAL_ENTITY).toBe('fwpt.cn');
    expect(SUPPORT_EMAIL).toBe('admin@fwpt.cn');
    expect(DEFAULT_LIFETIME_PRICE_LABEL).toBe('¥30');
    expect(DEFAULT_YEARLY_PRICE_LABEL).toBe('¥11 / 年');
    for (const row of FEATURE_TIER_MATRIX) {
      expect(row.label).not.toMatch(/AI\s*脱敏|AI\s*智能脱敏/i);
    }
  });
});
