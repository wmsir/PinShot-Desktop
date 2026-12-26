#!/usr/bin/env node
/**
 * 瞬贴 PinShot Desktop (Windows / macOS / Linux) — Fast Zero-Dependency Static Verifier (<1s)
 *
 * Validates:
 *   (a) Cargo workspace structure, member manifests, release size profile & zero local `target/` cache
 *   (b) tauri.conf.json, capabilities/default.json, version parity & real binary icon headers (PNG/ICO/ICNS)
 *   (c) 1:1 parity between frontend `invoke('...')` calls and Rust `#[tauri::command]` + `tauri::generate_handler![...]`
 *   (d) Brand, privacy, commercial tier & anti-hype compliance (zero competitor marks, zero "AI 脱敏", Mosaic/Blur FREE, no plaintext secret logging)
 *   (e) Accessibility (`aria-label`) coverage across Svelte 5 UI components & views
 *   (f) Strict isolation from sibling HarmonyOS `pinshot/` repository
 *
 * Usage:
 *   node scripts/verify_desktop_project.mjs [--allow-build-dir]
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, '..');
const ALLOW_BUILD_DIR = process.argv.includes('--allow-build-dir');

const startTime = Date.now();
const errors = [];
const warnings = [];
const sectionResults = [];

function rel(absPath) {
  return path.relative(ROOT, absPath).replace(/\\/g, '/');
}

function addError(file, line, rule, message) {
  errors.push({ file: rel(file), line, rule, message });
}

function addWarning(file, line, rule, message) {
  warnings.push({ file: rel(file), line, rule, message });
}

function runSection(id, title, fn) {
  const beforeErr = errors.length;
  const beforeWarn = warnings.length;
  fn();
  const errCount = errors.length - beforeErr;
  const warnCount = warnings.length - beforeWarn;
  sectionResults.push({ id, title, errCount, warnCount });
}

function walkFiles(dir, predicate, out = []) {
  if (!fs.existsSync(dir)) return out;
  const skip = new Set(['node_modules', '.git', 'target', 'dist', '.svelte-kit']);
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (skip.has(entry.name)) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(full, predicate, out);
    } else if (entry.isFile() && predicate(full, entry.name)) {
      out.push(full);
    }
  }
  return out;
}

function lineNumberAt(text, index) {
  let line = 1;
  for (let i = 0; i < index && i < text.length; i++) {
    if (text[i] === '\n') line++;
  }
  return line;
}

function readUtf8(absPath) {
  return fs.readFileSync(absPath, 'utf8').replace(/^\ufeff/, '');
}

function stripRustComments(src) {
  let out = '';
  let i = 0;
  const n = src.length;
  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];
    if (ch === '/' && next === '/') {
      out += '  ';
      i += 2;
      while (i < n && src[i] !== '\n') {
        out += src[i] === '\r' ? '\r' : ' ';
        i++;
      }
      continue;
    }
    if (ch === '/' && next === '*') {
      out += '  ';
      i += 2;
      let depth = 1;
      while (i < n && depth > 0) {
        if (src[i] === '/' && src[i + 1] === '*') {
          depth++;
          out += '  ';
          i += 2;
        } else if (src[i] === '*' && src[i + 1] === '/') {
          depth--;
          out += '  ';
          i += 2;
        } else {
          out += src[i] === '\n' ? '\n' : ' ';
          i++;
        }
      }
      continue;
    }
    out += ch;
    i++;
  }
  return out;
}

function parseTomlStringValue(tomlText, key) {
  const re = new RegExp(`^\\s*${key}\\s*=\\s*"([^"]*)"`, 'm');
  const m = tomlText.match(re);
  return m ? m[1] : null;
}

function parseWorkspaceSection(tomlText, sectionHeader) {
  const escaped = sectionHeader.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const re = new RegExp(`^\\s*\\[${escaped}\\]\\s*$`, 'm');
  const m = re.exec(tomlText);
  if (!m) return '';
  const rest = tomlText.slice(m.index + m[0].length);
  const nextSec = rest.search(/^\s*\[/m);
  return nextSec === -1 ? rest : rest.slice(0, nextSec);
}

function validateBinaryImageHeader(absPath) {
  if (!fs.existsSync(absPath)) {
    return 'file does not exist';
  }
  const buf = fs.readFileSync(absPath);
  const ext = path.extname(absPath).toLowerCase();
  if (ext === '.png') {
    if (buf.length < 24) return `PNG too small (${buf.length} bytes)`;
    const pngSig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    for (let i = 0; i < 8; i++) {
      if (buf[i] !== pngSig[i]) return 'invalid PNG magic header';
    }
    const width = buf.readUInt32BE(16);
    const height = buf.readUInt32BE(20);
    if (width <= 0 || height <= 0) return `invalid PNG dimensions ${width}x${height}`;
    return null;
  }
  if (ext === '.ico') {
    if (buf.length < 22) return `ICO too small (${buf.length} bytes)`;
    if (buf[0] !== 0x00 || buf[1] !== 0x00 || buf[2] !== 0x01 || buf[3] !== 0x00) {
      return 'invalid ICO magic header (expected 00 00 01 00)';
    }
    const count = buf.readUInt16LE(4);
    if (count < 1) return `ICO image count must be >= 1 (got ${count})`;
    return null;
  }
  if (ext === '.icns') {
    if (buf.length < 16) return `ICNS too small (${buf.length} bytes)`;
    if (buf.subarray(0, 4).toString('ascii') !== 'icns') {
      return 'invalid ICNS magic header (expected "icns")';
    }
    return null;
  }
  return null;
}

const rustFiles = walkFiles(ROOT, (_full, name) => name.endsWith('.rs'));
const uiFiles = walkFiles(path.join(ROOT, 'ui/src'), (_full, name) => name.endsWith('.ts') || name.endsWith('.svelte'));
const docFiles = walkFiles(path.join(ROOT, 'docs'), (_full, name) => name.endsWith('.md'));
const serverFiles = walkFiles(path.join(ROOT, 'server'), (_full, name) => name.endsWith('.mjs') || name.endsWith('.md'));

let workspaceVersion = null;
let tauriConfig = null;
let uiPkg = null;

// ============================================================================
// (a) Cargo Workspace, Crate Manifests & Zero Local Build Caches
// ============================================================================
runSection('a', 'Cargo workspace manifests, release profile & clean local build state', () => {
  const rootCargoPath = path.join(ROOT, 'Cargo.toml');
  if (!fs.existsSync(rootCargoPath)) {
    addError(rootCargoPath, 1, 'cargo-root-missing', 'Root Cargo.toml is missing');
    return;
  }

  const rootCargo = readUtf8(rootCargoPath);
  const wsSection = parseWorkspaceSection(rootCargo, 'workspace');
  if (!wsSection) {
    addError(rootCargoPath, 1, 'cargo-workspace-missing', 'Root Cargo.toml must define [workspace]');
  }

  const wsPkgSection = parseWorkspaceSection(rootCargo, 'workspace.package');
  workspaceVersion = parseTomlStringValue(wsPkgSection || rootCargo, 'version');

  const expectedMembers = [
    'crates/pinshot-core',
    'crates/pinshot-platform',
    'crates/pinshot-media',
    'src-tauri',
  ];

  for (const member of expectedMembers) {
    if (!wsSection.includes(`"${member}"`) && !wsSection.includes(`'${member}'`)) {
      addError(rootCargoPath, 1, 'workspace-member-missing', `Root Cargo.toml [workspace].members must include "${member}"`);
    }
    const memberCargo = path.join(ROOT, member, 'Cargo.toml');
    if (!fs.existsSync(memberCargo)) {
      addError(memberCargo, 1, 'crate-cargo-missing', `Workspace member manifest missing: ${member}/Cargo.toml`);
      continue;
    }
    const mRaw = readUtf8(memberCargo);
    if (!/^\s*\[package\]/m.test(mRaw)) {
      addError(memberCargo, 1, 'crate-package-missing', `${member}/Cargo.toml missing [package] table`);
    }
    if (!parseTomlStringValue(mRaw, 'name')) {
      addError(memberCargo, 1, 'crate-name-missing', `${member}/Cargo.toml missing package name`);
    }
    if (/\.\.\/pinshot(?![a-zA-Z0-9_-])/.test(mRaw)) {
      addError(memberCargo, 1, 'isolation-violation', `${member}/Cargo.toml must NOT reference sibling HarmonyOS pinshot/ repo`);
    }
  }

  const releaseProfile = parseWorkspaceSection(rootCargo, 'profile.release');
  if (!releaseProfile || !/\blto\s*=/.test(releaseProfile) || !/\bstrip\s*=/.test(releaseProfile)) {
    addError(
      rootCargoPath,
      1,
      'release-profile-incomplete',
      'Root Cargo.toml [profile.release] must configure lto and strip for compact desktop binaries'
    );
  }

  if (!ALLOW_BUILD_DIR) {
    for (const forbiddenDir of ['target', 'src-tauri/target']) {
      const abs = path.join(ROOT, forbiddenDir);
      if (fs.existsSync(abs)) {
        addError(
          abs,
          1,
          'local-build-cache-forbidden',
          `Forbidden local Rust build cache detected (${forbiddenDir}/); per AGENTS.md, never run local cargo builds`
        );
      }
    }
  }
});

// ============================================================================
// (b) Tauri v2 Config, Capabilities, Version Parity & Icon Binary Headers
// ============================================================================
runSection('b', 'tauri.conf.json, capabilities/default.json, version parity & icons', () => {
  const tauriConfPath = path.join(ROOT, 'src-tauri/tauri.conf.json');
  if (!fs.existsSync(tauriConfPath)) {
    addError(tauriConfPath, 1, 'tauri-conf-missing', 'src-tauri/tauri.conf.json is missing');
  } else {
    try {
      tauriConfig = JSON.parse(readUtf8(tauriConfPath));
    } catch (e) {
      addError(tauriConfPath, 1, 'tauri-conf-json', `Invalid JSON in tauri.conf.json: ${e.message}`);
    }
  }

  const uiPkgPath = path.join(ROOT, 'ui/package.json');
  if (!fs.existsSync(uiPkgPath)) {
    addError(uiPkgPath, 1, 'ui-pkg-missing', 'ui/package.json is missing');
  } else {
    try {
      uiPkg = JSON.parse(readUtf8(uiPkgPath));
    } catch (e) {
      addError(uiPkgPath, 1, 'ui-pkg-json', `Invalid JSON in ui/package.json: ${e.message}`);
    }
  }

  if (tauriConfig) {
    if (tauriConfig.identifier !== 'cn.fwpt.pinshot.desktop') {
      addError(
        tauriConfPath,
        1,
        'tauri-identifier',
        `tauri.conf.json identifier must be "cn.fwpt.pinshot.desktop" (got "${tauriConfig.identifier}")`
      );
    }
    const prodName = String(tauriConfig.productName || '');
    if (!prodName.includes('PinShot')) {
      addError(tauriConfPath, 1, 'tauri-product-name', `tauri.conf.json productName should contain "PinShot" (got "${prodName}")`);
    }

    // Version parity across Cargo.toml, tauri.conf.json, ui/package.json
    const tauriVer = String(tauriConfig.version || '');
    if (!tauriVer) {
      addError(tauriConfPath, 1, 'tauri-version-missing', 'tauri.conf.json missing version');
    }
    if (workspaceVersion && tauriVer && workspaceVersion !== tauriVer) {
      addError(
        tauriConfPath,
        1,
        'version-mismatch',
        `Version mismatch: Cargo workspace=${workspaceVersion} vs tauri.conf.json=${tauriVer}`
      );
    }
    if (uiPkg && uiPkg.version && tauriVer && uiPkg.version !== tauriVer) {
      addError(
        uiPkgPath,
        1,
        'version-mismatch',
        `Version mismatch: ui/package.json=${uiPkg.version} vs tauri.conf.json=${tauriVer}`
      );
    }

    // Validate all icons referenced in bundle.icon
    const bundleIcons = Array.isArray(tauriConfig.bundle?.icon) ? tauriConfig.bundle.icon : [];
    if (bundleIcons.length === 0) {
      addError(tauriConfPath, 1, 'tauri-icons-empty', 'tauri.conf.json bundle.icon must list desktop app icons');
    }
    for (const relIcon of bundleIcons) {
      const absIcon = path.join(ROOT, 'src-tauri', relIcon);
      const err = validateBinaryImageHeader(absIcon);
      if (err) {
        addError(absIcon, 1, 'invalid-icon-asset', `Bundle icon '${relIcon}' invalid: ${err}`);
      }
    }
  }

  // Required baseline icon set
  const requiredIcons = [
    'src-tauri/icons/icon.png',
    'src-tauri/icons/32x32.png',
    'src-tauri/icons/128x128.png',
    'src-tauri/icons/128x128@2x.png',
    'src-tauri/icons/icon.ico',
    'src-tauri/icons/tray_icon.png',
    'src-tauri/icons/tray_icon_template.png',
  ];
  for (const ic of requiredIcons) {
    const absIc = path.join(ROOT, ic);
    const err = validateBinaryImageHeader(absIc);
    if (err) {
      addError(absIc, 1, 'required-icon-invalid', `Required icon '${ic}' failed validation: ${err}`);
    }
  }

  // Capabilities JSON validation
  const capPath = path.join(ROOT, 'src-tauri/capabilities/default.json');
  if (!fs.existsSync(capPath)) {
    addError(capPath, 1, 'capabilities-missing', 'src-tauri/capabilities/default.json is missing');
  } else {
    try {
      const cap = JSON.parse(readUtf8(capPath));
      const wins = Array.isArray(cap.windows) ? cap.windows : [];
      const requiredWinLabels = [
        'main',
        'overlay',
        'pin-*',
        'recorder-bar',
        'recording-border',
        'gif-bar',
        'scroll-hud',
        'video-preview',
        'ocr-result',
        'paywall',
        'toast',
        'clipboard-popup',
        'teleprompter',
        'sop-bar',
        'split-dock',
        'split-compare',
      ];
      for (const lbl of requiredWinLabels) {
        if (!wins.includes(lbl) && !wins.includes('*')) {
          addError(capPath, 1, 'capability-window-missing', `capabilities/default.json windows must include "${lbl}"`);
        }
      }
      if (!Array.isArray(cap.permissions) || cap.permissions.length === 0) {
        addError(capPath, 1, 'capability-permissions-empty', 'capabilities/default.json must declare non-empty permissions');
      }
    } catch (e) {
      addError(capPath, 1, 'capabilities-json', `Invalid JSON in capabilities/default.json: ${e.message}`);
    }
  }

  // Verify StagingShelfItem DTO parity between Rust (pinshot-core) and TypeScript (ui/src/lib/types.ts)
  const rustTypesPath = path.join(ROOT, 'crates/pinshot-core/src/types.rs');
  const tsTypesPath = path.join(ROOT, 'ui/src/lib/types.ts');
  if (fs.existsSync(rustTypesPath) && fs.existsSync(tsTypesPath)) {
    const rustSrc = readUtf8(rustTypesPath);
    const tsSrc = readUtf8(tsTypesPath);
    const rustBlock = rustSrc.match(/pub struct StagingShelfItem\s*\{([\s\S]*?)\}/)?.[1] ?? '';
    const tsBlock = tsSrc.match(/export interface StagingShelfItem\s*\{([\s\S]*?)\}/)?.[1] ?? '';
    for (const [rustField, tsField] of [
      ['preview_text', 'previewText'],
      ['history_id', 'historyId'],
      ['clipboard_id', 'clipboardId'],
      ['frame_id', 'frameId'],
      ['file_path', 'filePath'],
      ['text_content', 'textContent'],
    ]) {
      if (!rustBlock.includes(`pub ${rustField}:`)) {
        addError(rustTypesPath, 1, 'staging-shelf-dto-rust', `Rust StagingShelfItem missing field "${rustField}"`);
      }
      if (!tsBlock.includes(`${tsField}`)) {
        addError(tsTypesPath, 1, 'staging-shelf-dto-ts', `TS StagingShelfItem missing field "${tsField}"`);
      }
    }
  }
});

// ============================================================================
// (c) 1:1 Frontend `invoke('...')` <-> Rust `#[tauri::command]` + `generate_handler![]`
// ============================================================================
runSection('c', '1:1 frontend invoke() <-> Rust #[tauri::command] & generate_handler![] parity', () => {
  const tauriSrcDir = path.join(ROOT, 'src-tauri/src');
  const tauriRustFiles = walkFiles(tauriSrcDir, (_full, name) => name.endsWith('.rs'));
  if (tauriRustFiles.length === 0) {
    addError(tauriSrcDir, 1, 'tauri-src-missing', 'No Rust source files found under src-tauri/src/');
    return;
  }

  const declaredCommands = new Map(); // cmdName -> { file, line }
  const registeredCommands = new Map(); // cmdName -> { file, line }

  for (const rsFile of tauriRustFiles) {
    const raw = readUtf8(rsFile);
    const cleaned = stripRustComments(raw);

    // Match #[tauri::command] or #[tauri::command(...)] followed by optional attributes and fn definition
    const cmdRe = /#\[\s*tauri::command(?:\([^)]*\))?\s*\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>]*>)?\s*\(/g;
    let m;
    while ((m = cmdRe.exec(cleaned)) !== null) {
      const name = m[1];
      const line = lineNumberAt(cleaned, m.index);
      if (declaredCommands.has(name)) {
        addError(rsFile, line, 'duplicate-tauri-command', `Duplicate #[tauri::command] name '${name}'`);
      } else {
        declaredCommands.set(name, { file: rsFile, line });
      }
    }

    // Parse tauri::generate_handler![ ... ]
    const ghRe = /\b(?:tauri::)?generate_handler!\s*\[([\s\S]*?)\]/g;
    let gm;
    while ((gm = ghRe.exec(cleaned)) !== null) {
      const body = gm[1];
      const baseOffset = gm.index;
      const itemRe = /([A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)/g;
      let im;
      while ((im = itemRe.exec(body)) !== null) {
        const fullPath = im[1];
        const shortName = fullPath.split('::').pop();
        const line = lineNumberAt(cleaned, baseOffset + im.index);
        if (registeredCommands.has(shortName)) {
          addError(rsFile, line, 'duplicate-handler-registration', `Command '${shortName}' registered twice in generate_handler![]`);
        } else {
          registeredCommands.set(shortName, { file: rsFile, line });
        }
      }
    }
  }

  if (declaredCommands.size === 0) {
    addError(tauriSrcDir, 1, 'no-tauri-commands', 'No #[tauri::command] functions found in src-tauri/src/');
  }
  if (registeredCommands.size === 0) {
    addError(tauriSrcDir, 1, 'no-generate-handler', 'No tauri::generate_handler![...] block found in src-tauri/src/');
  }

  for (const [cmd, loc] of registeredCommands.entries()) {
    if (!declaredCommands.has(cmd)) {
      addError(
        loc.file,
        loc.line,
        'handler-command-undeclared',
        `Command '${cmd}' in generate_handler![] has no matching #[tauri::command] fn`
      );
    }
  }

  for (const [cmd, loc] of declaredCommands.entries()) {
    if (!registeredCommands.has(cmd)) {
      addWarning(
        loc.file,
        loc.line,
        'command-unregistered',
        `#[tauri::command] fn '${cmd}' is not registered in tauri::generate_handler![]`
      );
    }
  }

  // Scan ALL ui/src files for invoke('cmd') / invoke<T>('cmd') / invokeCmd('cmd')
  const apiPath = path.join(ROOT, 'ui/src/lib/api.ts');
  if (!fs.existsSync(apiPath)) {
    addError(apiPath, 1, 'ui-api-missing', 'ui/src/lib/api.ts is missing');
  }

  let totalInvokes = 0;
  for (const uf of uiFiles) {
    if (uf.includes('__tests__') || uf.endsWith('.test.ts') || uf.endsWith('.spec.ts')) continue;
    const raw = readUtf8(uf);
    const invRe = /\binvoke(?:<[\s\S]{0,160}?>)?\s*\(\s*(['"])([A-Za-z_][A-Za-z0-9_]*)\1/g;
    let im;
    while ((im = invRe.exec(raw)) !== null) {
      totalInvokes++;
      const cmd = im[2];
      const line = lineNumberAt(raw, im.index);
      if (!declaredCommands.has(cmd)) {
        addError(uf, line, 'invoke-command-missing', `Frontend invoke('${cmd}') has no matching #[tauri::command] in src-tauri/src/`);
      } else if (!registeredCommands.has(cmd)) {
        addError(uf, line, 'invoke-command-unregistered', `Frontend invoke('${cmd}') is declared but NOT registered in tauri::generate_handler![]`);
      }
    }
  }

  if (totalInvokes === 0) {
    addError(apiPath, 1, 'no-frontend-invokes', 'No Tauri invoke(...) calls found under ui/src/');
  }
});

// ============================================================================
// (d) Brand, Privacy, Tier Matrix & Anti-Hype Compliance
// ============================================================================
runSection('d', 'Brand identity, privacy URLs, FREE mosaic/blur, anti-hype & secret log hygiene', () => {
  const scanFiles = [...rustFiles, ...uiFiles, ...docFiles, ...serverFiles];
  for (const extraRel of ['README.md', 'Cargo.toml', 'src-tauri/tauri.conf.json', '.github/workflows/release.yml']) {
    const absExtra = path.join(ROOT, extraRel);
    if (fs.existsSync(absExtra)) scanFiles.push(absExtra);
  }

  const competitorRe = /\b(Snipaste|CleanShot|PixPin|FastStone|ShareX|Flameshot|PicPick|Shottr|Xnip)\b/gi;
  const aiHypeRe = /AI\s*(?:智能)?脱敏/g;
  const removedEntityTerms = [
    '包头市青山区' + '精诚科创网络科技工作室',
    'Baotou ' + 'Qingshan',
    '92150204' + 'MA7N301753',
  ];
  const secretLogRustRe = /\b(?:println!|eprintln!|tracing::(?:info|debug|warn|error)!|log::(?:info|debug|warn|error)!)\s*\([^;\n]*(?:license_key|purchase_token|wifi_password|private_key)/g;
  const secretLogJsRe = /\bconsole\.(?:log|info|debug|warn|error)\s*\([^;\n]*(?:licenseKey|purchaseToken|wifiPassword|privateKey)/g;

  let foundEntity = false;
  let foundEmail = false;
  let foundPrivacyUrl = false;
  let foundLandingUrl = false;

  for (const f of scanFiles) {
    const raw = readUtf8(f);
    if (raw.includes('fwpt.cn')) foundEntity = true;
    if (raw.includes('admin@fwpt.cn')) foundEmail = true;
    if (raw.includes('https://fwpt.cn/pinshot-privacy.html')) foundPrivacyUrl = true;
    if (raw.includes('https://fwpt.cn/pinshot.html')) foundLandingUrl = true;

    const isTestFile = f.includes('__tests__') || f.endsWith('.test.ts') || f.endsWith('.spec.ts') || f.endsWith('.test.mjs');
    if (!isTestFile) {
      const lowerRaw = raw.toLowerCase();
      for (const term of removedEntityTerms) {
        const idx = lowerRaw.indexOf(term.toLowerCase());
        if (idx !== -1) {
          addError(f, lineNumberAt(raw, idx), 'removed-entity-found', 'Removed studio entity / credit code must not appear in pinshot-desktop');
        }
      }
    }

    let m;
    competitorRe.lastIndex = 0;
    while ((m = competitorRe.exec(raw)) !== null) {
      addError(f, lineNumberAt(raw, m.index), 'competitor-trademark', `Forbidden third-party trademark '${m[0]}' found`);
    }

    aiHypeRe.lastIndex = 0;
    while ((m = aiHypeRe.exec(raw)) !== null) {
      addError(f, lineNumberAt(raw, m.index), 'ai-hype-copy', `Forbidden marketing hype '${m[0]}' found (use '智能脱敏' or '离线智能脱敏')`);
    }

    if (f.endsWith('.rs')) {
      const cleaned = stripRustComments(raw);
      secretLogRustRe.lastIndex = 0;
      while ((m = secretLogRustRe.exec(cleaned)) !== null) {
        if (!cleaned.slice(m.index, m.index + 240).includes('mask_sensitive_id')) {
          addError(f, lineNumberAt(cleaned, m.index), 'unmasked-secret-log', 'Potential unmasked license/token/password logging in Rust');
        }
      }
    } else if (f.endsWith('.ts') || f.endsWith('.svelte') || (f.endsWith('.mjs') && !f.endsWith('.test.mjs'))) {
      secretLogJsRe.lastIndex = 0;
      while ((m = secretLogJsRe.exec(raw)) !== null) {
        addError(f, lineNumberAt(raw, m.index), 'unmasked-secret-log', 'Potential unmasked license/token/password logging in frontend/server');
      }
    }
  }

  if (!foundEntity) {
    addError(ROOT, 1, 'entity-missing', 'Brand publisher "fwpt.cn" not found in project sources/docs');
  }
  if (!foundEmail) {
    addError(ROOT, 1, 'support-email-missing', 'Support email "admin@fwpt.cn" not found in project sources/docs');
  }
  if (!foundPrivacyUrl) {
    addError(ROOT, 1, 'privacy-url-missing', 'Privacy policy URL "https://fwpt.cn/pinshot-privacy.html" not found');
  }
  if (!foundLandingUrl) {
    addError(ROOT, 1, 'landing-url-missing', 'Landing page URL "https://fwpt.cn/pinshot.html" not found');
  }

  // Verify manual Mosaic & Blur is FREE and v1.2.0 tier defaults (5 pins, 7d trial) in pinshot-core
  const coreTypesPath = path.join(ROOT, 'crates/pinshot-core/src/types.rs');
  if (!fs.existsSync(coreTypesPath)) {
    addError(coreTypesPath, 1, 'core-types-missing', 'crates/pinshot-core/src/types.rs is missing');
  } else {
    const coreTypes = readUtf8(coreTypesPath);
    if (!coreTypes.includes('canonical_feature_tier_matrix')) {
      addError(coreTypesPath, 1, 'tier-matrix-missing', 'crates/pinshot-core/src/types.rs must export canonical_feature_tier_matrix()');
    } else if (!/manual_mosaic_blur[\s\S]{0,260}is_free\s*:\s*true/.test(coreTypes)) {
      addError(coreTypesPath, 1, 'mosaic-blur-must-be-free', 'canonical_feature_tier_matrix() must mark manual_mosaic_blur as is_free: true');
    }
    if (!/pub\s+const\s+DEFAULT_FREE_PIN_LIMIT\s*:\s*u32\s*=\s*5\s*;/.test(coreTypes)) {
      addError(coreTypesPath, 1, 'free-pin-limit-mismatch', 'crates/pinshot-core/src/types.rs must set DEFAULT_FREE_PIN_LIMIT = 5');
    }
    if (!/pub\s+const\s+TRIAL_DURATION_DAYS\s*:\s*u32\s*=\s*7\s*;/.test(coreTypes)) {
      addError(coreTypesPath, 1, 'trial-duration-mismatch', 'crates/pinshot-core/src/types.rs must set TRIAL_DURATION_DAYS = 7');
    }
  }
});

// ============================================================================
// (e) Accessibility (`aria-label`) Coverage Across Desktop Svelte UI
// ============================================================================
runSection('e', 'Accessibility (aria-label) coverage across Svelte 5 views & components', () => {
  const svelteFiles = uiFiles.filter((f) => f.endsWith('.svelte'));
  if (svelteFiles.length === 0) {
    addError(path.join(ROOT, 'ui/src'), 1, 'no-svelte-files', 'No .svelte files found under ui/src/');
    return;
  }

  let filesWithAria = 0;
  let totalAriaCount = 0;
  for (const sf of svelteFiles) {
    const raw = readUtf8(sf);
    const matches = raw.match(/\baria-label\s*=/g);
    if (matches && matches.length > 0) {
      filesWithAria++;
      totalAriaCount += matches.length;
    }
  }

  if (filesWithAria < 8 || totalAriaCount < 25) {
    addError(
      path.join(ROOT, 'ui/src'),
      1,
      'aria-label-coverage',
      `Insufficient aria-label coverage across Svelte UI (${filesWithAria} files, ${totalAriaCount} attrs; require >= 8 files and >= 25 attrs)`
    );
  }

  const requiredAriaFiles = [
    'ui/src/components/FloatingToolbar.svelte',
    'ui/src/views/DashboardView.svelte',
    'ui/src/views/CaptureOverlayView.svelte',
    'ui/src/views/PinWindowView.svelte',
    'ui/src/components/SettingsTab.svelte',
  ];
  for (const rf of requiredAriaFiles) {
    const abs = path.join(ROOT, rf);
    if (!fs.existsSync(abs)) {
      addError(abs, 1, 'required-ui-file-missing', `Required UI file missing: ${rf}`);
      continue;
    }
    if (!/\baria-label\s*=/.test(readUtf8(abs))) {
      addError(abs, 1, 'missing-aria-label', `${rf} must declare aria-label attributes for interactive controls`);
    }
  }
});

// ============================================================================
// (f) Strict Isolation from Sibling HarmonyOS Repo (`pinshot/`)
// ============================================================================
runSection('f', 'Strict isolation from sibling HarmonyOS pinshot/ repo', () => {
  const uiPkgPath = path.join(ROOT, 'ui/package.json');
  if (fs.existsSync(uiPkgPath)) {
    const raw = readUtf8(uiPkgPath);
    if (/file:\.\.\/(?:\.\.\/)?pinshot\b/.test(raw)) {
      addError(uiPkgPath, 1, 'isolation-violation', 'ui/package.json must NOT depend on sibling HarmonyOS pinshot/ repo');
    }
  }
  const gitignorePath = path.join(ROOT, '.gitignore');
  if (!fs.existsSync(gitignorePath)) {
    addError(gitignorePath, 1, 'gitignore-missing', 'Root .gitignore is missing');
  } else {
    const gi = readUtf8(gitignorePath);
    for (const pat of ['target/', 'node_modules/', '.secrets/']) {
      if (!gi.includes(pat.replace(/\/$/, ''))) {
        addWarning(gitignorePath, 1, 'gitignore-entry', `.gitignore should ignore '${pat}'`);
      }
    }
  }
});

// ============================================================================
// (g) Real-Runtime Regression Guards (v1.0.3+: Version, Studio Assets, Capabilities, CORS/URI, WKWebView, HUD Drag)
// ============================================================================
runSection('g', 'Real-runtime regression guards (version parity, v1.0.3 PDF/server, capabilities, CORS/URI, WKWebView)', () => {
  // 0. v1.0.3 Commercial Studio required backend & pure-Rust PDF exporter presence
  const pdfExportPath = path.join(ROOT, 'crates/pinshot-core/src/pdf_export.rs');
  if (!fs.existsSync(pdfExportPath)) {
    addError(pdfExportPath, 1, 'pdf-export-missing', 'crates/pinshot-core/src/pdf_export.rs is missing');
  } else if (!readUtf8(pdfExportPath).includes('pub fn build_pdf_from_jpegs')) {
    addError(pdfExportPath, 1, 'pdf-export-fn-missing', 'crates/pinshot-core/src/pdf_export.rs must export pub fn build_pdf_from_jpegs');
  }

  const licenseServerPath = path.join(ROOT, 'server/license_server.mjs');
  if (!fs.existsSync(licenseServerPath)) {
    addError(licenseServerPath, 1, 'license-server-missing', 'server/license_server.mjs is missing');
  } else {
    const srvRaw = readUtf8(licenseServerPath);
    for (const sym of [
      'createLicenseServer',
      'signLicenseToken',
      'verifyLicenseToken',
      'COMMERCIAL_PLANS',
      'OneIdJwtVerifier',
      'evaluateUnbindQuota',
    ]) {
      if (!srvRaw.includes(sym)) {
        addError(licenseServerPath, 1, 'license-server-export-missing', `server/license_server.mjs must export ${sym}`);
      }
    }
    const verMatch = srvRaw.match(/\bexport\s+const\s+SERVER_VERSION\s*=\s*['"]([^'"]+)['"]/);
    if (!verMatch) {
      addError(
        licenseServerPath,
        1,
        'server-version-missing',
        'server/license_server.mjs must export SERVER_VERSION'
      );
    } else if (workspaceVersion) {
      const srvMajorMinor = verMatch[1].split('.').slice(0, 2).join('.');
      const wsMajorMinor = workspaceVersion.split('.').slice(0, 2).join('.');
      if (srvMajorMinor !== wsMajorMinor) {
        addError(
          licenseServerPath,
          lineNumberAt(srvRaw, verMatch.index),
          'server-version-mismatch',
          `server/license_server.mjs SERVER_VERSION='${verMatch[1]}' major.minor does not match Cargo workspace '${workspaceVersion}'`
        );
      }
    }
  }

  const serverDockerfilePath = path.join(ROOT, 'server/Dockerfile');
  if (!fs.existsSync(serverDockerfilePath)) {
    addError(serverDockerfilePath, 1, 'server-dockerfile-missing', 'server/Dockerfile is missing');
  }

  // v1.1.0 Production Ed25519 verifying key guard (never placeholder 7d4d0e7f) & version >= 1.1.0
  const coreLicensePath = path.join(ROOT, 'crates/pinshot-core/src/license.rs');
  if (!fs.existsSync(coreLicensePath)) {
    addError(coreLicensePath, 1, 'core-license-missing', 'crates/pinshot-core/src/license.rs is missing');
  } else {
    const licRaw = readUtf8(coreLicensePath);
    if (licRaw.includes('0x7d, 0x4d, 0x0e, 0x7f')) {
      addError(
        coreLicensePath,
        1,
        'placeholder-license-pubkey-banned',
        'crates/pinshot-core/src/license.rs must NOT ship placeholder Ed25519 key 7d4d0e7f...'
      );
    }
    if (!licRaw.includes('0x59, 0xf3, 0x74, 0xe3, 0x3c, 0xc7, 0xf5, 0x0c')) {
      addError(
        coreLicensePath,
        1,
        'production-license-pubkey-mismatch',
        'crates/pinshot-core/src/license.rs DEFAULT_LICENSE_PUBLIC_KEY must match production Ed25519 verifying key 59f374e3...'
      );
    }
  }

  if (workspaceVersion) {
    const semParts = workspaceVersion.split('.').map((n) => Number.parseInt(n, 10));
    const isAtLeast130 =
      semParts.length >= 2 &&
      Number.isFinite(semParts[0]) &&
      Number.isFinite(semParts[1]) &&
      (semParts[0] > 1 || (semParts[0] === 1 && semParts[1] >= 3));
    if (!isAtLeast130) {
      addError(
        path.join(ROOT, 'Cargo.toml'),
        1,
        'workspace-version-outdated',
        `Cargo.toml workspace version must be >= 1.3.0 (got '${workspaceVersion}')`
      );
    }
  }

  // v1.3.0 Phase 2 flagship engines presence (OCR history search, BYO cloud upload, operation guide builder)
  for (const modRel of [
    'crates/pinshot-core/src/history_search.rs',
    'crates/pinshot-core/src/upload.rs',
    'crates/pinshot-core/src/guide_export.rs',
    'src-tauri/src/commands/upload.rs',
  ]) {
    const absMod = path.join(ROOT, modRel);
    if (!fs.existsSync(absMod)) {
      addError(absMod, 1, 'v130-module-missing', `Required v1.3.0 module missing: ${modRel}`);
    }
  }

  // v1.2.0 Real Tauri Minisign auto-updater guard
  if (tauriConfig) {
    const tauriConfPath = path.join(ROOT, 'src-tauri/tauri.conf.json');
    if (tauriConfig.bundle?.createUpdaterArtifacts !== true) {
      addError(
        tauriConfPath,
        1,
        'updater-artifacts-disabled',
        'tauri.conf.json bundle.createUpdaterArtifacts must be true for v1.2.0+ signed auto-updates'
      );
    }
    const updaterPubkeyB64 = String(tauriConfig.plugins?.updater?.pubkey || '').trim();
    let decodedPubkey = '';
    try {
      decodedPubkey = Buffer.from(updaterPubkeyB64, 'base64').toString('utf8');
    } catch {
      decodedPubkey = '';
    }
    if (!decodedPubkey.includes('629CC0F0254C48E0')) {
      addError(
        tauriConfPath,
        1,
        'updater-pubkey-mismatch',
        'tauri.conf.json plugins.updater.pubkey must contain production Minisign public key 629CC0F0254C48E0'
      );
    }
  }

  const licenseServerTestPath = path.join(ROOT, 'server/license_server.test.mjs');
  if (!fs.existsSync(licenseServerTestPath)) {
    addError(licenseServerTestPath, 1, 'license-server-test-missing', 'server/license_server.test.mjs is missing');
  }

  // 1. APP_VERSION parity across ui/src/lib/types.ts & crates/pinshot-core/src/types.rs
  const uiTypesPath = path.join(ROOT, 'ui/src/lib/types.ts');
  if (fs.existsSync(uiTypesPath) && workspaceVersion) {
    const uiTypesRaw = readUtf8(uiTypesPath);
    const m = uiTypesRaw.match(/\bAPP_VERSION(?:\s*:\s*string)?\s*=\s*['"]([^'"]+)['"]/);
    if (!m) {
      addError(uiTypesPath, 1, 'ui-app-version-missing', 'ui/src/lib/types.ts must export APP_VERSION');
    } else if (m[1] !== workspaceVersion) {
      addError(
        uiTypesPath,
        lineNumberAt(uiTypesRaw, m.index),
        'app-version-mismatch',
        `ui/src/lib/types.ts APP_VERSION='${m[1]}' does not match Cargo workspace version '${workspaceVersion}'`
      );
    }
  }

  const coreTypesPath = path.join(ROOT, 'crates/pinshot-core/src/types.rs');
  if (fs.existsSync(coreTypesPath) && workspaceVersion) {
    const coreTypesRaw = readUtf8(coreTypesPath);
    const usesCargoEnv = /pub\s+const\s+APP_VERSION\s*:\s*&str\s*=\s*env!\s*\(\s*"CARGO_PKG_VERSION"\s*\)/.test(coreTypesRaw);
    if (!usesCargoEnv) {
      const m = coreTypesRaw.match(/pub\s+const\s+APP_VERSION\s*:\s*&str\s*=\s*"([^"]+)"/);
      if (!m) {
        addError(coreTypesPath, 1, 'core-app-version-missing', 'crates/pinshot-core/src/types.rs must define APP_VERSION');
      } else if (m[1] !== workspaceVersion) {
        addError(
          coreTypesPath,
          lineNumberAt(coreTypesRaw, m.index),
          'app-version-mismatch',
          `crates/pinshot-core/src/types.rs APP_VERSION="${m[1]}" does not match Cargo workspace version "${workspaceVersion}"`
        );
      }
    }
  }

  // 2. capabilities/*.json covering "main" must grant core:webview:default and opener:default
  //    (supports least-privilege capability splits such as workspace-windows.json).
  const capDir = path.join(ROOT, 'src-tauri/capabilities');
  const capPath = path.join(capDir, 'default.json');
  if (fs.existsSync(capDir)) {
    const mainPerms = new Set();
    for (const entry of fs.readdirSync(capDir)) {
      if (!entry.endsWith('.json')) continue;
      const fullPath = path.join(capDir, entry);
      try {
        const cap = JSON.parse(readUtf8(fullPath));
        const wins = Array.isArray(cap.windows) ? cap.windows : [];
        if (wins.includes('main') || wins.includes('*')) {
          for (const p of Array.isArray(cap.permissions) ? cap.permissions : []) {
            const id = typeof p === 'string' ? p : p && typeof p.identifier === 'string' ? p.identifier : null;
            if (id) mainPerms.add(id);
          }
        }
      } catch {
        // JSON syntax error already reported in section (b)
      }
    }
    for (const reqPerm of ['core:webview:default', 'opener:default']) {
      if (!mainPerms.has(reqPerm)) {
        addError(
          capPath,
          1,
          'capability-permission-missing',
          `capabilities/*.json permissions covering "main" must include "${reqPerm}"`
        );
      }
    }
  }

  // 3. Canonical custom URI host (frame + HTTP 206 media streaming) + Rust CORS / 206 Range + CSP media-src
  if (tauriConfig) {
    const csp = String(tauriConfig.app?.security?.csp || '');
    const mediaDirective = csp
      .split(';')
      .map((s) => s.trim())
      .find((s) => s.toLowerCase().startsWith('media-src '));
    const tauriConfPath = path.join(ROOT, 'src-tauri/tauri.conf.json');
    if (!mediaDirective) {
      addError(tauriConfPath, 1, 'csp-media-src-missing', 'tauri.conf.json security.csp must declare a media-src directive');
    } else {
      for (const reqOrigin of ['pinshot:', 'http://pinshot.localhost', 'https://pinshot.localhost']) {
        if (!mediaDirective.includes(reqOrigin)) {
          addError(
            tauriConfPath,
            1,
            'csp-media-src-pinshot',
            `tauri.conf.json security.csp media-src must permit "${reqOrigin}" for HTML5 <video> HTTP 206 playback`
          );
        }
      }
    }
  }

  const apiPath = path.join(ROOT, 'ui/src/lib/api.ts');
  if (fs.existsSync(apiPath)) {
    const apiRaw = readUtf8(apiPath);
    if (!apiRaw.includes('pinshot://localhost/frame/')) {
      addError(
        apiPath,
        1,
        'custom-uri-macos-host',
        'ui/src/lib/api.ts frameUrl() must use canonical "pinshot://localhost/frame/" for macOS/Linux WKWebView'
      );
    }
    if (!apiRaw.includes('http://pinshot.localhost/frame/')) {
      addError(
        apiPath,
        1,
        'custom-uri-windows-host',
        'ui/src/lib/api.ts frameUrl() must use "http://pinshot.localhost/frame/" for Windows WebView2'
      );
    }
    if (!/\bexport\s+function\s+mediaUrl\b/.test(apiRaw)) {
      addError(apiPath, 1, 'media-url-export-missing', 'ui/src/lib/api.ts must export mediaUrl() for video playback');
    }
    if (!apiRaw.includes('pinshot://localhost/media/')) {
      addError(
        apiPath,
        1,
        'media-uri-macos-host',
        'ui/src/lib/api.ts mediaUrl() must use "pinshot://localhost/media/" for macOS/Linux WKWebView'
      );
    }
    if (!apiRaw.includes('http://pinshot.localhost/media/')) {
      addError(
        apiPath,
        1,
        'media-uri-windows-host',
        'ui/src/lib/api.ts mediaUrl() must use "http://pinshot.localhost/media/" for Windows WebView2'
      );
    }
    const apiNoComments = stripRustComments(apiRaw);
    const arrayFromMatch = /\bArray\.from\s*\(/.exec(apiNoComments);
    if (arrayFromMatch) {
      addError(
        apiPath,
        lineNumberAt(apiRaw, arrayFromMatch.index),
        'ipc-json-array-from-banned',
        'ui/src/lib/api.ts must NEVER call Array.from(...) for binary image IPC; use packBinaryCommandPayload() + raw Uint8Array'
      );
    }
  }

  const tauriLibPath = path.join(ROOT, 'src-tauri/src/lib.rs');
  if (fs.existsSync(tauriLibPath)) {
    const libRaw = readUtf8(tauriLibPath);
    if (!/Access-Control-Allow-Origin/i.test(libRaw)) {
      addError(
        tauriLibPath,
        1,
        'custom-uri-cors-missing',
        'src-tauri/src/lib.rs pinshot URI scheme handler must return Access-Control-Allow-Origin header to prevent tainted Canvas2D'
      );
    }
    if (!libRaw.includes('register_asynchronous_uri_scheme_protocol')) {
      addError(
        tauriLibPath,
        1,
        'async-uri-protocol-missing',
        'src-tauri/src/lib.rs must use register_asynchronous_uri_scheme_protocol("pinshot", ...) so frame/media I/O never blocks the UI thread'
      );
    }
    if (!libRaw.includes('/media/')) {
      addError(
        tauriLibPath,
        1,
        'media-protocol-route-missing',
        'src-tauri/src/lib.rs pinshot URI scheme handler must serve /media/<id> for recorded MP4 playback'
      );
    }
    if (!(/206|PARTIAL_CONTENT/.test(libRaw) && /Content-Range/i.test(libRaw))) {
      addError(
        tauriLibPath,
        1,
        'media-protocol-range-206-missing',
        'src-tauri/src/lib.rs /media/ handler must support HTTP 206 Partial Content with Content-Range header'
      );
    }
  }

  // 6. v1.0.4 async command guarantees (prevent Windows WebView2 sync-command deadlocks & UI pump stalls)
  const requiredAsyncCommands = [
    { file: 'src-tauri/src/commands/capture.rs', fn: 'start_capture' },
    { file: 'src-tauri/src/commands/capture.rs', fn: 'switch_capture_display' },
    { file: 'src-tauri/src/commands/capture.rs', fn: 'complete_capture_region_action' },
    { file: 'src-tauri/src/commands/capture.rs', fn: 'complete_capture_action_binary' },
    { file: 'src-tauri/src/commands/pin.rs', fn: 'pin_from_clipboard' },
    { file: 'src-tauri/src/commands/pin.rs', fn: 'copy_pin_image' },
    { file: 'src-tauri/src/commands/tools.rs', fn: 'copy_history_item' },
  ];
  for (const item of requiredAsyncCommands) {
    const absCmdFile = path.join(ROOT, item.file);
    if (!fs.existsSync(absCmdFile)) {
      addError(absCmdFile, 1, 'async-command-file-missing', `Missing command file ${item.file}`);
      continue;
    }
    const cmdSrc = stripRustComments(readUtf8(absCmdFile));
    const asyncRe = new RegExp(`\\bpub\\s+async\\s+fn\\s+${item.fn}\\b`);
    if (!asyncRe.test(cmdSrc)) {
      addError(
        absCmdFile,
        1,
        'command-must-be-async',
        `${item.file} must declare \`pub async fn ${item.fn}\` to prevent Windows UI thread stalls / WebView2 deadlocks`
      );
    }
  }

  // 7. v1.0.4 CaptureOverlayView GPU acceleration, Ctrl+C copy, right-click exit & multi-monitor switcher guards
  const overlayPath = path.join(ROOT, 'ui/src/views/CaptureOverlayView.svelte');
  if (fs.existsSync(overlayPath)) {
    const overlayRaw = readUtf8(overlayPath);
    if (!overlayRaw.includes('oncontextmenu')) {
      addError(overlayPath, 1, 'overlay-contextmenu-missing', 'CaptureOverlayView.svelte must bind oncontextmenu for right-click exit / context suppression');
    }
    if (!overlayRaw.includes('switchCaptureDisplay')) {
      addError(overlayPath, 1, 'overlay-multimonitor-switch-missing', 'CaptureOverlayView.svelte must wire switchCaptureDisplay for live multi-monitor switching');
    }
    if (!(/ctrlKey/.test(overlayRaw) && /['"]c['"]/.test(overlayRaw))) {
      addError(overlayPath, 1, 'overlay-ctrl-c-missing', 'CaptureOverlayView.svelte must bind Ctrl+C / Cmd+C instant copy');
    }
    if (/overlayCanvas\s*\.\s*getContext\s*\(\s*['"]2d['"]\s*,\s*\{[^}]*willReadFrequently\s*:\s*true/.test(overlayRaw)) {
      addError(
        overlayPath,
        1,
        'overlay-canvas-gpu-disabled',
        'CaptureOverlayView.svelte must NOT pass { willReadFrequently: true } to overlayCanvas.getContext("2d") (disables GPU on 4K displays)'
      );
    }
  }

  // 8. v1.0.4 Windows native clipboard (CF_DIB + OpenClipboard retry) & multi-monitor GetCursorPos guards
  const winPlatformPath = path.join(ROOT, 'crates/pinshot-platform/src/windows.rs');
  if (fs.existsSync(winPlatformPath)) {
    const winRaw = readUtf8(winPlatformPath);
    if (!winRaw.includes('CF_DIB') || !winRaw.includes('OpenClipboard') || !winRaw.includes('GetCursorPos')) {
      addError(
        winPlatformPath,
        1,
        'win32-clipboard-or-cursor-missing',
        'crates/pinshot-platform/src/windows.rs must implement native CF_DIB clipboard with OpenClipboard retry and GetCursorPos multi-monitor detection'
      );
    }
  }

  // 9. v1.3.1 Built-in offline Legal Docs reader guards (zero external browser launch for Privacy Policy / Terms)
  const legalDocsPath = path.join(ROOT, 'ui/src/lib/legalDocs.ts');
  if (!fs.existsSync(legalDocsPath)) {
    addError(legalDocsPath, 1, 'legal-docs-missing', 'ui/src/lib/legalDocs.ts is required for built-in offline legal documents');
  }

  const legalModalPath = path.join(ROOT, 'ui/src/components/LegalDocModal.svelte');
  if (!fs.existsSync(legalModalPath)) {
    addError(legalModalPath, 1, 'legal-modal-missing', 'ui/src/components/LegalDocModal.svelte is required for built-in offline legal reader');
  } else {
    const modalRaw = readUtf8(legalModalPath);
    const extAnchorRe = /<a\b[^>]*\bhref\s*=\s*['"`]?\s*https?:/gi;
    let am;
    while ((am = extAnchorRe.exec(modalRaw)) !== null) {
      addError(
        legalModalPath,
        lineNumberAt(modalRaw, am.index),
        'legal-modal-external-anchor',
        'LegalDocModal.svelte must NOT contain external <a href="http..."> links; keep legal reading 100% offline in-app'
      );
    }
    const extOpenRe = /\bopenExternalUrl\b/g;
    let om;
    while ((om = extOpenRe.exec(modalRaw)) !== null) {
      addError(
        legalModalPath,
        lineNumberAt(modalRaw, om.index),
        'legal-modal-open-external-banned',
        'LegalDocModal.svelte must NOT invoke openExternalUrl; cross-references must switch modal tabs in-app'
      );
    }
    const blankTargetRe = /\btarget\s*=\s*['"]_blank['"]/gi;
    let bm;
    while ((bm = blankTargetRe.exec(modalRaw)) !== null) {
      addError(
        legalModalPath,
        lineNumberAt(modalRaw, bm.index),
        'legal-modal-target-blank-banned',
        'LegalDocModal.svelte must NOT use target="_blank" external navigation'
      );
    }
  }

  const legalEntryComponents = [
    'ui/src/components/PrivacyConsentModal.svelte',
    'ui/src/components/SettingsTab.svelte',
    'ui/src/components/ProMembershipTab.svelte',
  ];
  const externalLegalLinkCallRe =
    /\b(?:onOpenUrl|openExternalUrl)\s*\([^)]*(?:PRIVACY_POLICY_URL|TERMS_OF_SERVICE_URL|PRIVACY_URL|TERMS_URL|pinshot-privacy\.html|pinshot-terms\.html)/g;
  for (const relComp of legalEntryComponents) {
    const absComp = path.join(ROOT, relComp);
    if (!fs.existsSync(absComp)) {
      addError(absComp, 1, 'legal-entry-component-missing', `Required legal entry component missing: ${relComp}`);
      continue;
    }
    const compRaw = readUtf8(absComp);
    externalLegalLinkCallRe.lastIndex = 0;
    let lm;
    while ((lm = externalLegalLinkCallRe.exec(compRaw)) !== null) {
      addError(
        absComp,
        lineNumberAt(compRaw, lm.index),
        'legal-external-browser-launch-banned',
        `${relComp} must open Privacy Policy / Terms via onOpenLegalDoc(...) in-app instead of onOpenUrl/openExternalUrl`
      );
    }
  }

  // 10. v1.3.4 Windows DWM alpha-black-screen regression guard
  // Never call Win32 SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) on .transparent(true) WebView2 windows.
  const tauriWindowsPath = path.join(ROOT, 'src-tauri/src/windows.rs');
  if (!fs.existsSync(tauriWindowsPath)) {
    addError(tauriWindowsPath, 1, 'tauri-windows-missing', 'src-tauri/src/windows.rs is missing');
  } else {
    const winRsRaw = stripRustComments(readUtf8(tauriWindowsPath));
    if (!/\bpub\s+fn\s+is_transparent_webview_window\b/.test(winRsRaw)) {
      addError(
        tauriWindowsPath,
        1,
        'transparent-webview-classifier-missing',
        'src-tauri/src/windows.rs must define pub fn is_transparent_webview_window(...) to protect Windows DWM alpha composition'
      );
    }
    const exclusionFnMatch =
      /\bpub\s+fn\s+apply_window_capture_exclusion\b[\s\S]{0,600}set_window_excluded_from_capture/.exec(
        winRsRaw
      );
    if (!exclusionFnMatch || !exclusionFnMatch[0].includes('is_transparent_webview_window')) {
      addError(
        tauriWindowsPath,
        1,
        'windows-transparent-wda-unguarded',
        'apply_window_capture_exclusion() must guard set_window_excluded_from_capture with is_transparent_webview_window(...) on Windows'
      );
    }

    // 11. v1.12.6 Windows close-button / DWMWA_CLOAK visibility desync regression guard
    const showMainMatch = /\bfn\s+show_main_window_impl\b[\s\S]{0,1800}/.exec(winRsRaw);
    if (!showMainMatch || /if\s*!\s*was_cloaked[\s\S]{0,80}win\.show\(\)/.test(showMainMatch[0]) || !showMainMatch[0].includes('win.show()')) {
      addError(
        tauriWindowsPath,
        1,
        'windows-cloak-show-sync-missing',
        'show_main_window_impl() must unconditionally call win.show() before uncloaking so Tao WindowFlags::VISIBLE stays true and CloseRequested hide() never becomes a no-op'
      );
    }
    if (!/\bpub\s+fn\s+hide_window_reliably\b/.test(winRsRaw)) {
      addError(
        tauriWindowsPath,
        1,
        'hide-window-reliably-missing',
        'src-tauri/src/windows.rs must define pub fn hide_window_reliably(...) with Win32 IsWindowVisible + ShowWindow(SW_HIDE) fallback'
      );
    }
  }
  const closeLibPath = path.join(ROOT, 'src-tauri/src/lib.rs');
  if (fs.existsSync(closeLibPath)) {
    const libRsRaw = stripRustComments(readUtf8(closeLibPath));
    const closeBlock = /WindowEvent::CloseRequested[\s\S]{0,2600}/.exec(libRsRaw);
    if (!closeBlock || !closeBlock[0].includes('hide_main_window') || !closeBlock[0].includes('request_graceful_app_exit')) {
      addError(
        closeLibPath,
        1,
        'main-close-lifecycle-unguarded',
        'WindowEvent::CloseRequested for main window must route hide through windows::hide_main_window(app) and exit through request_graceful_app_exit(app)'
      );
    }
  }

  // 4. Ban <a ... download> / .download = blob download anti-pattern (broken in macOS WKWebView)
  // 5. Ban unfiltered onmousedown={() => startWindowDragging()} swallowing interactive child <button> clicks
  const blobDownloadRe = /<a\b[^>]*\bdownload\b|\b\.download\s*=|setAttribute\s*\(\s*['"]download['"]/g;
  const unfilteredDragRe = /onmousedown\s*=\s*\{\s*\(\s*\)\s*=>\s*(?:void\s+)?startWindowDragging\s*\(\s*\)\s*\}/g;

  for (const uf of uiFiles) {
    if (uf.includes('__tests__') || uf.endsWith('.test.ts') || uf.endsWith('.spec.ts')) continue;
    const raw = readUtf8(uf);

    blobDownloadRe.lastIndex = 0;
    let dm;
    while ((dm = blobDownloadRe.exec(raw)) !== null) {
      addError(
        uf,
        lineNumberAt(raw, dm.index),
        'wkwebview-blob-download-banned',
        'Do not use <a download> / .download = for file export (silently fails on macOS WKWebView); use native saveTextFile() / Tauri file commands'
      );
    }

    if (uf.endsWith('.svelte')) {
      unfilteredDragRe.lastIndex = 0;
      let gm;
      while ((gm = unfilteredDragRe.exec(raw)) !== null) {
        addError(
          uf,
          lineNumberAt(raw, gm.index),
          'unfiltered-window-drag-handler',
          'Unfiltered onmousedown={() => startWindowDragging()} swallows child button/input clicks; pass MouseEvent and ignore target.closest("button, input, select, textarea, a")'
        );
      }
    }
  }
});

// ============================================================================
// (h) Sidebar, Window Lifecycle & Capture Overlay Button Responsiveness Guards
// ============================================================================
runSection('h', 'Sidebar buttons, async window lifecycle, exit watchdog & instant capture toolbar guards', () => {
  // 1. Zero synchronous #[tauri::command] pub fn performing window open/close/hide/show or app exit
  const cmdDir = path.join(ROOT, 'src-tauri/src/commands');
  for (const rsFile of walkFiles(cmdDir, (_f, name) => name.endsWith('.rs'))) {
    const raw = readUtf8(rsFile);
    const cleaned = stripRustComments(raw);
    const syncCmdRe = /#\[\s*tauri::command(?:\([^)]*\))?\s*\](?:\s*#\[[^\]]*\])*\s*pub\s+fn\s+([A-Za-z0-9_]+)\s*\(/g;
    let sm;
    while ((sm = syncCmdRe.exec(cleaned)) !== null) {
      const fnName = sm[1];
      const nextCmd = cleaned.indexOf('#[tauri::command', sm.index + sm[0].length);
      const nextTest = cleaned.indexOf('#[cfg(test)]', sm.index + sm[0].length);
      const cutCandidates = [nextCmd, nextTest].filter((x) => x !== -1);
      const sliceEnd = cutCandidates.length > 0 ? Math.min(...cutCandidates) : cleaned.length;
      const fnSlice = cleaned.slice(sm.index + sm[0].length, Math.min(sliceEnd, sm.index + sm[0].length + 4000));
      const openIdx = fnSlice.indexOf('{');
      if (openIdx === -1) continue;
      let depth = 0;
      let fnBody = fnSlice.slice(openIdx);
      for (let i = 0; i < fnBody.length; i++) {
        if (fnBody[i] === '{') depth++;
        else if (fnBody[i] === '}') {
          depth--;
          if (depth === 0) {
            fnBody = fnBody.slice(0, i + 1);
            break;
          }
        }
      }
      const winOp = /\b(?:WebviewWindowBuilder::new|windows::open_[a-z0-9_]+|windows::close_[a-z0-9_]+|windows::hide_[a-z0-9_]+|windows::show_main_window|windows::show_corner_toast|windows::maybe_show_tray_toast|request_graceful_app_exit)\s*\(/.exec(fnBody);
      if (winOp) {
        addError(
          rsFile,
          lineNumberAt(cleaned, sm.index),
          'sync-window-command-banned',
          `Synchronous #[tauri::command] pub fn ${fnName} calls ${winOp[0].replace(/\($/, '')} (Windows WebView2 IPC deadlock risk); must be pub async fn`
        );
      }
    }
  }

  // 2. request_graceful_app_exit must arm hard std::process::exit(0) watchdog BEFORE prepare_for_process_exit
  const settingsRsPath = path.join(ROOT, 'src-tauri/src/commands/settings.rs');
  if (fs.existsSync(settingsRsPath)) {
    const settingsSrc = stripRustComments(readUtf8(settingsRsPath));
    const exitFnStart = settingsSrc.indexOf('fn request_graceful_app_exit(');
    if (exitFnStart !== -1) {
      const exitSnippet = settingsSrc.slice(exitFnStart, exitFnStart + 1200);
      const hardExitPos = exitSnippet.indexOf('std::process::exit(0)');
      const prepPos = exitSnippet.indexOf('prepare_for_process_exit');
      if (hardExitPos === -1 || prepPos === -1 || hardExitPos > prepPos) {
        addError(
          settingsRsPath,
          lineNumberAt(settingsSrc, exitFnStart),
          'exit-watchdog-must-precede-cleanup',
          'request_graceful_app_exit must arm its std::process::exit(0) watchdog BEFORE prepare_for_process_exit'
        );
      }
    }
  }

  // 3. DashboardView core modals must be statically imported & sidebar buttons guarded
  const dashPath = path.join(ROOT, 'ui/src/views/DashboardView.svelte');
  if (fs.existsSync(dashPath)) {
    const dashSrc = readUtf8(dashPath);
    for (const modal of ['FeedbackModal', 'ShortcutSheetModal', 'AccountLoginModal']) {
      if (!new RegExp(`import\\s+${modal}\\s+from\\s+['"]\\.\\.\\/components\\/${modal}\\.svelte['"]`).test(dashSrc)) {
        addError(
          dashPath,
          1,
          'core-modal-must-be-static-import',
          `DashboardView.svelte must statically import ${modal}.svelte so sidebar clicks open in 0ms without lazy-chunk failure`
        );
      }
    }
    if (dashSrc.includes('onclick={() => void openPhotoViewerEmpty()}')) {
      addError(
        dashPath,
        1,
        'sidebar-photo-viewer-unguarded',
        'Sidebar 极速看图 button must bind handleOpenPhotoViewerWindow (with error feedback & busy guard) instead of bare void openPhotoViewerEmpty()'
      );
    }
  }

  // 4. CaptureOverlayView must NEVER call full-4K getImageData(0, 0, naturalWidth/baseCanvas.width)
  const overlayPath = path.join(ROOT, 'ui/src/views/CaptureOverlayView.svelte');
  if (fs.existsSync(overlayPath)) {
    const overlaySrc = readUtf8(overlayPath);
    if (/getImageData\s*\(\s*0\s*,\s*0\s*,\s*(?:img\.naturalWidth|baseCanvas\.width)/.test(overlaySrc)) {
      addError(
        overlayPath,
        1,
        'overlay-fullframe-getimagedata-banned',
        'CaptureOverlayView.svelte must NOT call full-frame 4K getImageData(0, 0, W, H) on the UI thread; use a 1x1 pixel sampler'
      );
    }
    if (!overlaySrc.includes('actionBusyWatchdog') || !overlaySrc.includes('handleInstantCancelCapture')) {
      addError(
        overlayPath,
        1,
        'overlay-busy-watchdog-missing',
        'CaptureOverlayView.svelte must implement actionBusyWatchdog and unconditional handleInstantCancelCapture'
      );
    }
  }

  // 5. execute_capture_action must dismiss overlay BEFORE slow beautify/shadow/clipboard/OCR steps
  const capRsPath = path.join(ROOT, 'src-tauri/src/commands/capture.rs');
  if (fs.existsSync(capRsPath)) {
    const capSrc = stripRustComments(readUtf8(capRsPath));
    const fnStart = capSrc.indexOf('async fn execute_capture_action(');
    const fnEnd = capSrc.indexOf('pub async fn complete_capture_region_action(', fnStart);
    if (fnStart !== -1 && fnEnd !== -1) {
      const body = capSrc.slice(fnStart, fnEnd);
      const hidePos = body.indexOf('windows::hide_overlay_window(&app)');
      const clipPos = body.indexOf('copy_rgba_to_clipboard');
      const ocrPos = body.indexOf('recognize_frame_ocr');
      if (hidePos === -1 || (clipPos !== -1 && hidePos > clipPos) || (ocrPos !== -1 && hidePos > ocrPos)) {
        addError(
          capRsPath,
          lineNumberAt(capSrc, fnStart),
          'capture-overlay-must-hide-early',
          'execute_capture_action must call windows::hide_overlay_window(&app) BEFORE slow clipboard/save/pin/OCR execution'
        );
      }
    }
  }

  // 6. FloatingToolbar buttons must guard onmousedown
  const ftPath = path.join(ROOT, 'ui/src/components/FloatingToolbar.svelte');
  if (fs.existsSync(ftPath)) {
    const ftSrc = readUtf8(ftPath);
    const guards = ftSrc.match(/onmousedown=\{guardBtnMouseDown\}/g) ?? [];
    if (guards.length < 15) {
      addError(
        ftPath,
        1,
        'floating-toolbar-mousedown-guard-missing',
        `FloatingToolbar.svelte must guard tool & action buttons with onmousedown={guardBtnMouseDown} (found ${guards.length}, expected >= 15)`
      );
    }
  }

  // 7. Secondary windows dialog & opener capabilities coverage
  const wsCapPath = path.join(ROOT, 'src-tauri/capabilities/workspace-windows.json');
  const opCapPath = path.join(ROOT, 'src-tauri/capabilities/external-opener.json');
  for (const [capFile, requiredWins] of [
    [wsCapPath, ['main', 'overlay', 'photo-editor', 'media-player', 'quick-access', 'annotator']],
    [opCapPath, ['main', 'overlay', 'photo-editor', 'quick-access', 'annotator']],
  ]) {
    if (fs.existsSync(capFile)) {
      const cap = JSON.parse(readUtf8(capFile));
      const wins = Array.isArray(cap.windows) ? cap.windows : [];
      for (const reqW of requiredWins) {
        if (!wins.includes(reqW) && !wins.includes('*')) {
          addError(capFile, 1, 'secondary-window-cap-missing', `${path.basename(capFile)} must include window "${reqW}"`);
        }
      }
    }
  }
});

// ============================================================================
// Report Summary
// ============================================================================
const elapsedMs = Date.now() - startTime;
console.log(`PinShot Desktop Static Verifier — root: ${ROOT}`);
console.log(`Scanned ${rustFiles.length} Rust files, ${uiFiles.length} UI files, ${serverFiles.length} server files, ${docFiles.length} docs in ${elapsedMs}ms\n`);

for (const s of sectionResults) {
  const status = s.errCount === 0 ? '[PASS]' : '[FAIL]';
  const suffix =
    s.errCount > 0
      ? ` (${s.errCount} error${s.errCount > 1 ? 's' : ''})`
      : s.warnCount > 0
        ? ` (${s.warnCount} warning${s.warnCount > 1 ? 's' : ''})`
        : '';
  console.log(`${status} (${s.id}) ${s.title}${suffix}`);
}

if (warnings.length > 0) {
  console.log('\nWarnings:');
  for (const w of warnings) {
    console.log(`  WARN  ${w.file}:${w.line} [${w.rule}] ${w.message}`);
  }
}

if (errors.length > 0) {
  console.log('\nErrors:');
  for (const e of errors) {
    console.log(`  ERROR ${e.file}:${e.line} [${e.rule}] ${e.message}`);
  }
  console.log(`\nVerification FAILED with ${errors.length} error(s) and ${warnings.length} warning(s).`);
  process.exit(1);
}

console.log(`\nVerification PASSED with 0 errors and ${warnings.length} warning(s).`);
