import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  FALLBACK_LOCALE,
  SUPPORTED_LOCALES,
  formatLocalizedBytes,
  formatLocalizedCurrency,
  formatLocalizedDate,
  formatLocalizedDateTime,
  formatLocalizedNumber,
  isRtlLocale,
  normalizeLocale,
  resolveLocale,
} from '../i18n';
import { compileLocaleDictionary, translateStringWithCompiled } from '../i18n/domBridge';
import { AUDIO_EQ_PRESETS } from '../mediaPlayerSettings';

describe('PinShot Desktop 16-language (17-locale) i18n & L10n', () => {
  it('declares all 17 canonical locales with native names and Arabic RTL flag', () => {
    const codes = SUPPORTED_LOCALES.map((item) => item.code);
    expect(codes).toEqual([
      'en',
      'zh-CN',
      'zh-TW',
      'de',
      'ja',
      'hi',
      'fr',
      'ru',
      'it',
      'pt',
      'ko',
      'es',
      'tr',
      'id',
      'nl',
      'ar',
      'vi',
    ]);

    const byCode = Object.fromEntries(SUPPORTED_LOCALES.map((item) => [item.code, item]));
    expect(byCode['en'].nativeName).toBe('English');
    expect(byCode['zh-CN'].nativeName).toBe('简体中文');
    expect(byCode['zh-TW'].nativeName).toBe('繁體中文');
    expect(byCode['ja'].nativeName).toBe('日本語');
    expect(byCode['ko'].nativeName).toBe('한국어');
    expect(byCode['ar'].nativeName).toBe('العربية');
    expect(byCode['vi'].nativeName).toBe('Tiếng Việt');
    expect(byCode['id'].nativeName).toBe('Bahasa Indonesia');

    expect(isRtlLocale('ar')).toBe(true);
    for (const loc of SUPPORTED_LOCALES) {
      if (loc.code !== 'ar') {
        expect(isRtlLocale(loc.code)).toBe(false);
      }
    }
  });

  it('normalizes OS/BCP-47 locales accurately and falls back to English for unsupported locales', () => {
    expect(FALLBACK_LOCALE).toBe('en');
    expect(normalizeLocale('zh')).toBe('zh-CN');
    expect(normalizeLocale('zh_Hans_CN')).toBe('zh-CN');
    expect(normalizeLocale('zh-SG')).toBe('zh-CN');
    expect(normalizeLocale('zh-TW')).toBe('zh-TW');
    expect(normalizeLocale('zh-HK')).toBe('zh-TW');
    expect(normalizeLocale('zh_Hant')).toBe('zh-TW');
    expect(normalizeLocale('pt_BR')).toBe('pt');
    expect(normalizeLocale('pt-PT')).toBe('pt');
    expect(normalizeLocale('in-ID')).toBe('id');
    expect(normalizeLocale('ar-SA')).toBe('ar');
    expect(normalizeLocale('vi-VN')).toBe('vi');
    expect(normalizeLocale('de-AT')).toBe('de');
    expect(normalizeLocale('sv-SE')).toBeNull();
    expect(resolveLocale('sv-SE')).toBe('en');
    expect(resolveLocale('th-TH')).toBe('en');
    expect(resolveLocale('')).toBe('en');
    expect(resolveLocale(null)).toBe('en');
  });

  it('compiles exact entries and {0}/{1} dynamic patterns with English fallback', () => {
    const deDict = compileLocaleDictionary({
      界面语言: 'Oberflächensprache',
      '{0} 天 {1} 小时': '{0} Tage {1} Std.',
    });
    const enDict = compileLocaleDictionary({
      界面语言: 'Interface Language',
      外观与系统集成: 'Appearance & System',
    });

    expect(translateStringWithCompiled('界面语言', deDict, enDict)).toBe('Oberflächensprache');
    expect(translateStringWithCompiled('  2 天 5 小时  ', deDict, enDict)).toBe('  2 Tage 5 Std.  ');
    expect(translateStringWithCompiled('外观与系统集成', deDict, enDict)).toBe('Appearance & System');
    expect(translateStringWithCompiled('PinShot 100%', deDict, enDict)).toBe('PinShot 100%');
  });

  it('formats dates, numbers, currency, and byte sizes using Intl per locale', () => {
    const sampleEpoch = Date.UTC(2026, 4, 15, 10, 30, 0);
    expect(formatLocalizedDate(0, 'en')).toBe('—');
    expect(formatLocalizedDate(sampleEpoch, 'en')).toMatch(/2026/);
    expect(formatLocalizedDate(sampleEpoch, 'ja')).toMatch(/2026/);
    expect(formatLocalizedDateTime(sampleEpoch, 'de')).toMatch(/2026/);

    expect(formatLocalizedNumber(1234567, 'en')).toBe('1,234,567');
    expect(formatLocalizedNumber(1234567, 'de')).toBe('1.234.567');
    expect(formatLocalizedCurrency(30, 'CNY', 'en')).toContain('30');
    expect(formatLocalizedBytes(0, 'en')).toBe('0 B');
    expect(formatLocalizedBytes(1536, 'en')).toContain('KB');
    expect(formatLocalizedBytes(2 * 1024 * 1024, 'de')).toContain('MB');
  });

  it('wires SettingsTab native-name language selector and App host/event sync', () => {
    const settingsSrc = readFileSync(
      resolve(__dirname, '../../components/SettingsTab.svelte'),
      'utf8'
    );
    const appSrc = readFileSync(resolve(__dirname, '../../App.svelte'), 'utf8');
    const tokensCss = readFileSync(resolve(__dirname, '../styles/tokens.css'), 'utf8');

    expect(settingsSrc).toContain('SUPPORTED_LOCALES');
    expect(settingsSrc).toContain('loc.nativeName');
    expect(settingsSrc).toContain('data-i18n-skip');
    expect(appSrc).toContain('initLocaleFromHost');
    expect(appSrc).toContain("'locale-changed'");
    expect(tokensCss).toContain("html[dir='rtl']");
  });

  it('localizes all AUDIO_EQ_PRESETS and PrivacyConsentModal / LegalDocModal aria-labels across all 17 locales', () => {
    const requiredKeys = [
      ...AUDIO_EQ_PRESETS.flatMap((p) => [p.label, p.desc]),
      '瞬贴 PinShot 隐私与使用协议确认',
      '在软件内查看完整隐私政策与双清单',
      '在软件内查看瞬贴 PinShot 用户服务协议',
      '暂不同意隐私政策并退出应用',
      '同意隐私政策并进入瞬贴 PinShot',
      '关闭内置法律条款阅读器',
      '切换隐私政策与用户服务协议',
      '查看瞬贴 PinShot 隐私政策与双清单',
      '查看瞬贴 PinShot 用户服务协议',
      '章节快速跳转',
      '复制官方客服与隐私保护邮箱',
      '完成阅读并关闭协议窗口',
    ];

    for (const loc of SUPPORTED_LOCALES) {
      const dict = JSON.parse(
        readFileSync(resolve(__dirname, `../i18n/locales/${loc.code}.json`), 'utf8')
      ) as Record<string, string>;
      for (const key of requiredKeys) {
        expect(dict[key], `[${loc.code}] missing translation for "${key}"`).toBeTruthy();
        if (loc.code !== 'zh-CN' && loc.code !== 'zh-TW' && loc.code !== 'ja') {
          expect(dict[key], `[${loc.code}] CJK leak in "${key}"`).not.toMatch(/[\u3400-\u9fff]/);
        }
      }
    }
  });
});
