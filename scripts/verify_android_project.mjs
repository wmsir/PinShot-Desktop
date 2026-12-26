#!/usr/bin/env node
/**
 * PinShot Android Mobile Static Verifier (zero-dependency, runs without local Gradle build cache).
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');
const ANDROID = path.join(ROOT, 'android');

const errors = [];
const assert = (cond, msg) => {
  if (!cond) errors.push(msg);
};

// 1. Required files
const required = [
  'settings.gradle.kts',
  'build.gradle.kts',
  'gradle.properties',
  'app/build.gradle.kts',
  'app/proguard-rules.pro',
  'app/src/main/AndroidManifest.xml',
  'app/src/main/res/xml/data_extraction_rules.xml',
  'app/src/main/res/xml/file_paths.xml',
  'app/src/play/res/xml/network_security_config.xml',
  'app/src/direct/res/xml/network_security_config.xml',
  'app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml',
  'app/src/main/res/mipmap-anydpi-v26/ic_launcher_round.xml',
  'app/src/main/res/layout/pinshot_player_view.xml',
  'app/src/main/res/values/strings.xml',
  'app/src/main/res/values/themes.xml',
  'app/src/main/res/xml/shortcuts.xml',
  'app/src/main/res/drawable/ic_pinshot_launcher.xml',
  'app/src/main/res/drawable/ic_quick_capture_tile.xml',
  'app/src/main/java/cn/fwpt/pinshot/mobile/MainActivity.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/billing/PlayBillingManager.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/MediaFormatCatalog.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/PlayerPreferencesStore.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/SecureSecretStore.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/SubtitleStudyEngine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/MediaSourceClient.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/WhisperAndEntitlementCore.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/StudioModels.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/PinShotCoreEngines.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/StudioBitmapEngine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/PhotoViewerCore.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/PhotoViewerUltimateEngine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/PhotoUltimateV17Engine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/AndroidPhotoViewerBridge.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/DocScannerAndConverterCore.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/DocScannerUltimateEngine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/DocUltimateV17Engine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/CloudVaultAndKaraokeV17Engine.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/AndroidDocHubBridge.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/CloudUploadAndTranslateClient.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/core/StudioRepository.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/capture/ScreenCaptureService.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/capture/FloatingPinOverlayService.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/capture/QuickCaptureTileService.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/player/PinShotMediaPlaybackService.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/player/UniversalPlayerController.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/StudioTheme.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/StudioWorkspaceScreens.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/PhotoViewerScreen.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/DocScannerHubScreen.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/PinsAndClipboardScreen.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/HistoryAndShelfScreen.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/StudioSettingsExtensions.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/UltimateV17Dialogs.kt',
  'app/src/main/java/cn/fwpt/pinshot/mobile/ui/PinShotMobileApp.kt',
  'app/src/test/java/cn/fwpt/pinshot/mobile/MediaSuiteUnitTest.kt',
  'app/src/test/java/cn/fwpt/pinshot/mobile/AndroidStudioCoreUnitTest.kt',
  'app/src/test/java/cn/fwpt/pinshot/mobile/PhotoViewerUnitTest.kt',
  'app/src/test/java/cn/fwpt/pinshot/mobile/DocScannerConverterUnitTest.kt',
  'app/src/test/java/cn/fwpt/pinshot/mobile/UltimateV17ParityUnitTest.kt',
];
for (const rel of required) {
  assert(fs.existsSync(path.join(ANDROID, rel)), `Missing required Android file: android/${rel}`);
}

// 2. Version parity with tauri.conf.json
const desktopVer = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8')).version;
const appGradle = fs.readFileSync(path.join(ANDROID, 'app/build.gradle.kts'), 'utf8');
const verMatch = appGradle.match(/versionName\s*=\s*"([^"]+)"/);
assert(verMatch && verMatch[1] === desktopVer, `Android versionName (${verMatch?.[1]}) != desktop version (${desktopVer})`);

// 3. Key multimedia & NAS dependencies
for (const dep of [
  'androidx.media3:media3-exoplayer:',
  'org.jellyfin.media3:media3-ffmpeg-decoder:',
  'com.android.billingclient:billing-ktx:',
  'eu.agno3.jcifs:jcifs-ng:',
  'com.squareup.okhttp3:okhttp:',
  'com.google.mlkit:text-recognition-chinese:',
  'com.google.zxing:core:',
]) {
  assert(appGradle.includes(dep), `Missing required Android dependency: ${dep}`);
}
assert(appGradle.includes('create("play")') && appGradle.includes('create("direct")'), 'Missing play/direct productFlavors');
assert(appGradle.includes('useLegacyPackaging = false'), 'Missing 16KB page-size jniLibs alignment');

const manifestXml = fs.readFileSync(path.join(ANDROID, 'app/src/main/AndroidManifest.xml'), 'utf8');
assert(manifestXml.includes('QuickCaptureTileService'), 'AndroidManifest must register QuickCaptureTileService');
assert(manifestXml.includes('BIND_QUICK_SETTINGS_TILE'), 'AndroidManifest must require BIND_QUICK_SETTINGS_TILE');
assert(manifestXml.includes('ACTION_SEND_MULTIPLE') || manifestXml.includes('android.intent.action.SEND_MULTIPLE'), 'AndroidManifest must declare SEND_MULTIPLE intent filter');

// 4. Compliance & no banned terms across Android Kotlin/XML
const banned = /\b(Snipaste|CleanShot|PixPin|FastStone|ShareX|Flameshot|PicPick|Shottr|Xnip|CamScanner)\b|2345看图王|扫描全能王|白描|夸克扫描王|AI\s*智能?脱敏/i;
function walk(dir) {
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      assert(!['build', '.gradle'].includes(ent.name), `Forbidden local Android build cache present: ${full}`);
      walk(full);
    } else if (/\.(kt|xml|kts)$/.test(ent.name)) {
      const content = fs.readFileSync(full, 'utf8');
      assert(!banned.test(content), `Banned term found in ${path.relative(ROOT, full)}`);
    }
  }
}
walk(ANDROID);

if (errors.length > 0) {
  console.error('PinShot Android Static Verifier FAILED:');
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}
console.log(`PinShot Android Static Verifier PASSED (version=${desktopVer}, ${required.length} files verified, 0 errors).`);
