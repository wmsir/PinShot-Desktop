import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  LEGAL_DOCS,
  PRIVACY_POLICY_DOC,
  PRIVACY_POLICY_DOC_EN,
  PRIVACY_POLICY_DOC_ZH_TW,
  TERMS_OF_SERVICE_DOC,
  TERMS_OF_SERVICE_DOC_EN,
  TERMS_OF_SERVICE_DOC_ZH_TW,
  getPinShotLegalDoc,
} from '../legalDocs';
import { PRIVACY_POLICY_VERSION } from '../types';

function serializeDoc(doc: typeof PRIVACY_POLICY_DOC): string {
  return JSON.stringify(doc);
}

describe('Built-in Offline Legal Docs Reader (v1.3.1)', () => {
  it('contains complete v2.2.0 Privacy Policy (with both Dual Disclosure Tables) and v1.3 Terms of Service', () => {
    expect(PRIVACY_POLICY_VERSION).toBe('2.2.0');
    expect(LEGAL_DOCS.privacy.version).toBe(`v${PRIVACY_POLICY_VERSION}`);
    expect(LEGAL_DOCS.privacy.version).toBe('v2.2.0');
    expect(LEGAL_DOCS.privacy.effectiveDate).toBe('2026年12月9日');
    expect(LEGAL_DOCS.terms.version).toBe('v1.4');
    expect(LEGAL_DOCS.terms.effectiveDate).toBe('2026年12月10日');

    const collectedSec = PRIVACY_POLICY_DOC.sections.find((s) => s.id === 'privacy-collected');
    expect(collectedSec?.table?.headers).toHaveLength(7);
    expect(collectedSec?.table?.rows.length).toBeGreaterThanOrEqual(8);

    const thirdPartySec = PRIVACY_POLICY_DOC.sections.find((s) => s.id === 'privacy-third-party');
    expect(thirdPartySec?.table?.headers).toHaveLength(6);
    expect(thirdPartySec?.table?.rows.length).toBeGreaterThanOrEqual(3);

    const plansSec = TERMS_OF_SERVICE_DOC.sections.find((s) => s.id === 'terms-plans');
    expect(plansSec?.table?.headers).toHaveLength(4);
    expect(plansSec?.table?.rows).toHaveLength(2);

    const privacyText = serializeDoc(PRIVACY_POLICY_DOC);
    expect(privacyText).toContain('1,000 条');
    expect(privacyText).toContain('自带云端图床自动上传');
    expect(privacyText).toContain('7 天全功能免费体验');
    expect(privacyText).toContain('admin@fwpt.cn');
    expect(privacyText).toContain('陕ICP备2026025219号-1');
    expect(privacyText).toContain('15 个工作日');

    const termsText = serializeDoc(TERMS_OF_SERVICE_DOC);
    expect(termsText).toContain('同时 5 张');
    expect(termsText).toContain('¥30');
    expect(termsText).toContain('¥11 / 年');
    expect(termsText).toContain('买满 3 年自动升级永久');
    expect(termsText).toContain('首次激活起算');
    expect(termsText).toContain('7 天无理由退款');
    expect(termsText).toContain('24 小时内');
    expect(termsText).toContain('5 折优惠升级');
    expect(termsText).toContain('自带云端图床自动上传');

    const crossRefSec = TERMS_OF_SERVICE_DOC.sections.find((s) => s.crossRef?.targetTab === 'privacy');
    expect(crossRefSec).toBeDefined();
  });

  it('contains zero banned legacy entity names and zero outdated 3-day trial wording', () => {
    const combined = `${serializeDoc(PRIVACY_POLICY_DOC)}\n${serializeDoc(TERMS_OF_SERVICE_DOC)}`;
    const bannedEntityRe = /包头市青山区精诚科创网络科技工作室|Baotou\s+Qingshan|92150204MA7N301753/i;
    expect(combined).not.toMatch(bannedEntityRe);
    expect(combined).not.toMatch(/3\s*天(?:免费)?试用/);
  });

  it('opens legal docs strictly inside LegalDocModal without launching external browser links', () => {
    const consentSrc = readFileSync(
      resolve(__dirname, '../../components/PrivacyConsentModal.svelte'),
      'utf8'
    );
    const settingsSrc = readFileSync(
      resolve(__dirname, '../../components/SettingsTab.svelte'),
      'utf8'
    );
    const proTabSrc = readFileSync(
      resolve(__dirname, '../../components/ProMembershipTab.svelte'),
      'utf8'
    );
    const legalModalSrc = readFileSync(
      resolve(__dirname, '../../components/LegalDocModal.svelte'),
      'utf8'
    );

    const externalLegalRe =
      /(?:onOpenUrl|openExternalUrl)\s*\([^)]*(?:PRIVACY_POLICY_URL|TERMS_OF_SERVICE_URL|PRIVACY_URL|TERMS_URL|pinshot-privacy\.html|pinshot-terms\.html)/i;
    expect(consentSrc).not.toMatch(externalLegalRe);
    expect(settingsSrc).not.toMatch(externalLegalRe);
    expect(proTabSrc).not.toMatch(externalLegalRe);

    expect(consentSrc).toContain("onOpenLegalDoc('privacy')");
    expect(consentSrc).toContain("onOpenLegalDoc('terms')");
    expect(settingsSrc).toContain("onOpenLegalDoc('privacy')");
    expect(settingsSrc).toContain("onOpenLegalDoc('terms')");
    expect(proTabSrc).toContain("onOpenLegalDoc('privacy')");
    expect(proTabSrc).toContain("onOpenLegalDoc('terms')");

    expect(legalModalSrc).not.toMatch(/<a\s+[^>]*href\s*=/i);
    expect(legalModalSrc).not.toContain('openExternalUrl');
    expect(legalModalSrc).not.toContain('target="_blank"');
    expect(legalModalSrc).toContain('z-index: 120');
    expect(legalModalSrc).toContain('getPinShotLegalDoc');
    expect(legalModalSrc).toContain('localeStore');
  });

  it('resolves localized legal docs cleanly for zh-CN, zh-TW, en, and non-Chinese fallback locales (ja/de)', () => {
    // Simplified Chinese
    expect(getPinShotLegalDoc('privacy', 'zh-CN')).toBe(PRIVACY_POLICY_DOC);
    expect(getPinShotLegalDoc('terms', 'zh-CN')).toBe(TERMS_OF_SERVICE_DOC);

    // Traditional Chinese (zh-TW / zh-HK)
    const privacyTw = getPinShotLegalDoc('privacy', 'zh-TW');
    const termsTw = getPinShotLegalDoc('terms', 'zh-TW');
    expect(privacyTw).toBe(PRIVACY_POLICY_DOC_ZH_TW);
    expect(termsTw).toBe(TERMS_OF_SERVICE_DOC_ZH_TW);
    expect(getPinShotLegalDoc('privacy', 'zh-HK')).toBe(PRIVACY_POLICY_DOC_ZH_TW);
    expect(privacyTw.version).toBe('v2.2.0');
    expect(privacyTw.effectiveDate).toBe('2026年12月9日');
    expect(privacyTw.sections).toHaveLength(PRIVACY_POLICY_DOC.sections.length);
    expect(privacyTw.sections.find((s) => s.id === 'privacy-collected')?.table?.headers).toHaveLength(7);
    expect(privacyTw.sections.find((s) => s.id === 'privacy-collected')?.table?.rows.length).toBeGreaterThanOrEqual(8);
    expect(privacyTw.sections.find((s) => s.id === 'privacy-third-party')?.table?.headers).toHaveLength(6);
    expect(privacyTw.sections.find((s) => s.id === 'privacy-third-party')?.table?.rows.length).toBeGreaterThanOrEqual(3);
    expect(termsTw.version).toBe('v1.4');
    expect(termsTw.effectiveDate).toBe('2026年12月10日');
    expect(termsTw.sections).toHaveLength(TERMS_OF_SERVICE_DOC.sections.length);
    expect(termsTw.sections.find((s) => s.id === 'terms-plans')?.table?.headers).toHaveLength(4);
    expect(termsTw.sections.find((s) => s.id === 'terms-plans')?.table?.rows).toHaveLength(2);
    expect(termsTw.sections.find((s) => s.crossRef?.targetTab === 'privacy')).toBeDefined();

    // English & non-Chinese fallback locales (ja, de, omitted)
    for (const loc of ['en', 'ja', 'de', undefined] as const) {
      expect(getPinShotLegalDoc('privacy', loc)).toBe(PRIVACY_POLICY_DOC_EN);
      expect(getPinShotLegalDoc('terms', loc)).toBe(TERMS_OF_SERVICE_DOC_EN);
    }

    const privacyEn = getPinShotLegalDoc('privacy', 'en');
    const termsEn = getPinShotLegalDoc('terms', 'en');
    expect(privacyEn.version).toBe('v2.2.0');
    expect(privacyEn.effectiveDate).toBe('December 9, 2026');
    expect(privacyEn.sections).toHaveLength(PRIVACY_POLICY_DOC.sections.length);
    expect(privacyEn.sections.find((s) => s.id === 'privacy-collected')?.table?.headers).toHaveLength(7);
    expect(privacyEn.sections.find((s) => s.id === 'privacy-collected')?.table?.rows.length).toBeGreaterThanOrEqual(8);
    expect(privacyEn.sections.find((s) => s.id === 'privacy-third-party')?.table?.headers).toHaveLength(6);
    expect(privacyEn.sections.find((s) => s.id === 'privacy-third-party')?.table?.rows.length).toBeGreaterThanOrEqual(3);

    expect(termsEn.version).toBe('v1.4');
    expect(termsEn.effectiveDate).toBe('December 10, 2026');
    expect(termsEn.sections).toHaveLength(TERMS_OF_SERVICE_DOC.sections.length);
    expect(termsEn.sections.find((s) => s.id === 'terms-plans')?.table?.headers).toHaveLength(4);
    expect(termsEn.sections.find((s) => s.id === 'terms-plans')?.table?.rows).toHaveLength(2);
    expect(termsEn.sections.find((s) => s.crossRef?.targetTab === 'privacy')).toBeDefined();

    // Zero CJK characters or fullwidth punctuation leaked in English docs
    const enCombined = `${serializeDoc(privacyEn)}\n${serializeDoc(termsEn)}`;
    expect(enCombined).not.toMatch(/[\u3000-\u303f\u3400-\u9fff\uff00-\uffef]/);
    expect(enCombined).toContain('fwpt.cn');
    expect(enCombined).toContain('admin@fwpt.cn');
    expect(enCombined).toContain('v2.2.0');
    expect(enCombined).toContain('v1.4');

    // Zero tech-stack, GitHub, or banned legacy entity leaks across all localized docs
    const allLocalized = `${serializeDoc(privacyTw)}\n${serializeDoc(termsTw)}\n${enCombined}`;
    expect(allLocalized).not.toMatch(/\b(Rust|Tauri|Svelte|WebView2|SwiftUI|Chromium|WebCrypto|GitHub)\b/i);
    expect(allLocalized).not.toMatch(/包头市青山区精诚科创网络科技工作室|Baotou\s+Qingshan|92150204MA7N301753/i);
  });
});
