#!/usr/bin/env node
/**
 * PinShot iOS / iPadOS App Store Static Verifier (zero-dependency).
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');
const IOS = path.join(ROOT, 'ios');

const errors = [];
const assert = (cond, msg) => {
  if (!cond) errors.push(msg);
};

const required = [
  'project.yml',
  'Packages/PinShotCore/Package.swift',
  'Packages/PinShotCore/Sources/PinShotCore/MediaFormatCatalog.swift',
  'Packages/PinShotCore/Sources/PinShotCore/SubtitleStudyEngine.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PlayerPreferences.swift',
  'Packages/PinShotCore/Sources/PinShotCore/MediaSourceScraper.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PinShotStudioModels.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PinShotStudioEngines.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PhotoViewerCore.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PhotoViewerUltimateCore.swift',
  'Packages/PinShotCore/Sources/PinShotCore/PhotoUltimateV17Core.swift',
  'Packages/PinShotCore/Sources/PinShotCore/DocScannerAndConverterCore.swift',
  'Packages/PinShotCore/Sources/PinShotCore/DocScannerUltimateCore.swift',
  'Packages/PinShotCore/Sources/PinShotCore/DocUltimateV17Core.swift',
  'Packages/PinShotCore/Sources/PinShotCore/CloudVaultAndKaraokeV17Core.swift',
  'Packages/PinShotCore/Tests/PinShotCoreTests/PinShotCoreTests.swift',
  'Packages/PinShotCore/Tests/PinShotCoreTests/PinShotStudioCoreTests.swift',
  'Packages/PinShotCore/Tests/PinShotCoreTests/PhotoViewerCoreTests.swift',
  'Packages/PinShotCore/Tests/PinShotCoreTests/DocScannerConverterTests.swift',
  'Packages/PinShotCore/Tests/PinShotCoreTests/UltimateV17ParityTests.swift',
  'PinShotShareExtension/Info.plist',
  'PinShotShareExtension/ShareViewController.swift',
  'PinShotApp/Info.plist',
  'PinShotApp/PrivacyInfo.xcprivacy',
  'PinShotApp/PinShot.storekit',
  'PinShotApp/Sources/PinShotApp.swift',
  'PinShotApp/Sources/KeychainSecretStore.swift',
  'PinShotApp/Sources/StoreKitManager.swift',
  'PinShotApp/Sources/DualEnginePlayerController.swift',
  'PinShotApp/Sources/StudioImageEngine.swift',
  'PinShotApp/Sources/PhotoViewerNativeEngine.swift',
  'PinShotApp/Sources/DocScannerNativeEngine.swift',
  'PinShotApp/Sources/StudioStoreAndCloud.swift',
  'PinShotApp/Sources/StudioWorkspaceViews.swift',
  'PinShotApp/Sources/PhotoViewerViews.swift',
  'PinShotApp/Sources/DocScannerHubViews.swift',
  'PinShotApp/Sources/PinsClipboardHistoryViews.swift',
  'PinShotApp/Sources/UltimateV17Views.swift',
  'PinShotApp/Sources/PinShotRootView.swift',
];
for (const rel of required) {
  assert(fs.existsSync(path.join(IOS, rel)), `Missing required iOS file: ios/${rel}`);
}

const desktopVer = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8')).version;
const projectYml = fs.readFileSync(path.join(IOS, 'project.yml'), 'utf8');
assert(projectYml.includes(`MARKETING_VERSION: "${desktopVer}"`), `iOS MARKETING_VERSION != desktop version (${desktopVer})`);
assert(projectYml.includes('MobileVLCKit'), 'iOS project.yml must declare MobileVLCKit SPM dependency');
assert(projectYml.includes('PinShotShareExtension'), 'iOS project.yml must register PinShotShareExtension target');
assert(projectYml.includes('cn.fwpt.pinshot.ios.ShareExtension'), 'iOS project.yml missing ShareExtension bundle ID');

const shareExtPlist = fs.readFileSync(path.join(IOS, 'PinShotShareExtension/Info.plist'), 'utf8');
assert(shareExtPlist.includes('com.apple.share-services'), 'ShareExtension Info.plist must declare com.apple.share-services');

const infoPlist = fs.readFileSync(path.join(IOS, 'PinShotApp/Info.plist'), 'utf8');
assert(infoPlist.includes('public.zip-archive'), 'Info.plist must declare public.zip-archive document type');
assert(infoPlist.includes('ITSAppUsesNonExemptEncryption'), 'Info.plist must declare ITSAppUsesNonExemptEncryption');
assert(infoPlist.includes('NSLocalNetworkUsageDescription'), 'Info.plist must declare NSLocalNetworkUsageDescription');
assert(infoPlist.includes('NSPhotoLibraryUsageDescription'), 'Info.plist must declare NSPhotoLibraryUsageDescription');
assert(infoPlist.includes('NSPhotoLibraryAddUsageDescription'), 'Info.plist must declare NSPhotoLibraryAddUsageDescription');
assert(infoPlist.includes('NSMicrophoneUsageDescription'), 'Info.plist must declare NSMicrophoneUsageDescription');

const privacy = fs.readFileSync(path.join(IOS, 'PinShotApp/PrivacyInfo.xcprivacy'), 'utf8');
assert(privacy.includes('CA92.1'), 'PrivacyInfo.xcprivacy must declare UserDefaults reason CA92.1');
assert(privacy.includes('35F9.1'), 'PrivacyInfo.xcprivacy must declare SystemBootTime reason 35F9.1');
assert(privacy.includes('E174.1'), 'PrivacyInfo.xcprivacy must declare DiskSpace reason E174.1');

const storeKitSrc = fs.readFileSync(path.join(IOS, 'PinShotApp/Sources/StoreKitManager.swift'), 'utf8');
assert(storeKitSrc.includes('cn.fwpt.pinshot.pro.yearly') && storeKitSrc.includes('cn.fwpt.pinshot.pro.lifetime'), 'StoreKitManager missing unified product IDs');
assert(storeKitSrc.includes('AppStore.sync()'), 'StoreKitManager must implement Restore Purchases via AppStore.sync()');

const banned = /\b(Snipaste|CleanShot|PixPin|FastStone|ShareX|Flameshot|PicPick|Shottr|Xnip|CamScanner)\b|2345看图王|扫描全能王|白描|夸克扫描王|AI\s*智能?脱敏/i;
function walk(dir) {
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      assert(!['.build', 'DerivedData', 'build'].includes(ent.name), `Forbidden local iOS build cache: ${full}`);
      walk(full);
    } else if (/\.(swift|yml|plist|xcprivacy|storekit)$/.test(ent.name)) {
      const content = fs.readFileSync(full, 'utf8');
      assert(!banned.test(content), `Banned term found in ${path.relative(ROOT, full)}`);
    }
  }
}
walk(IOS);

if (errors.length > 0) {
  console.error('PinShot iOS Static Verifier FAILED:');
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}
console.log(`PinShot iOS Static Verifier PASSED (version=${desktopVer}, ${required.length} files verified, 0 errors).`);
