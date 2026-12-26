import { describe, expect, it } from 'vitest';
import {
  AUDIO_EQ_PRESETS,
  CHINESE_SCRIPT_OPTIONS,
  CUSTOM_BG_ATMOSPHERE_PRESETS,
  MEDIA_BG_THEMES,
  PLAYER_SHORTCUT_CATALOG,
  SUBTITLE_TARGET_LANG_OPTIONS,
  buildDefaultKeybindings,
  buildShuffledQueueOrder,
  classifyDroppedMediaPath,
  computeClampedPopoverPosition,
  computeNextQueueIndex,
  createDefaultMediaPlayerPreferences,
  cycleAspectMode,
  cycleRepeatMode,
  filterMediaQueueItems,
  findAdjacentCueStartMs,
  formatRepeatModeLabel,
  getEqGainsForPreferences,
  getMediaBgThemeDef,
  isValidChineseScriptMode,
  isValidMediaBgTheme,
  isValidSubtitleTargetLang,
  localEntryToMediaQueueItem,
  mergeMediaQueueItems,
  normalizeKeyboardEventCombo,
  parseJumpTimestampToMs,
  resolveShortcutAction,
  sanitizeMediaPlayerPreferences,
  sortMediaQueueItemsNaturally,
  stepShuffleDeck,
} from '../mediaPlayerSettings';

describe('mediaPlayerSettings (Pro Shortcuts, 10-Band EQ, Play Queue & Study Navigation)', () => {
  it('exposes complete PotPlayer/IINA/Foobar2000 shortcut catalog and resolves custom keybindings', () => {
    expect(PLAYER_SHORTCUT_CATALOG.length).toBeGreaterThanOrEqual(45);
    const bindings = buildDefaultKeybindings();

    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: ' ', code: 'Space' }), bindings)).toBe('play_pause');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'k' }), bindings)).toBe('play_pause');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'ArrowRight', ctrlKey: true }), bindings)).toBe('seek_fwd_long');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'ArrowLeft', shiftKey: true }), bindings)).toBe('seek_back_fine');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'r', ctrlKey: true }), bindings)).toBe('rotate_90');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'ArrowLeft', altKey: true }), bindings)).toBe('prev_cue');
    expect(resolveShortcutAction(normalizeKeyboardEventCombo({ key: 'F1' }), bindings)).toBe('toggle_shortcuts_help');

    // Custom rebind overrides default cleanly
    const custom = { ...bindings, play_pause: 'Ctrl+P' };
    expect(resolveShortcutAction('Ctrl+P', custom)).toBe('play_pause');
  });

  it('computes 10-band EQ curves accurately across presets and custom bands', () => {
    expect(AUDIO_EQ_PRESETS.length).toBe(8);
    const prefs = createDefaultMediaPlayerPreferences();
    prefs.audioEqPreset = 'voice_study';
    const voice = getEqGainsForPreferences(prefs);
    expect(voice.length).toBe(10);
    expect(voice[6]).toBeGreaterThan(0); // 2kHz clarity boost
    expect(voice[0]).toBeLessThan(0); // 31Hz rumble cut

    prefs.audioEqPreset = 'custom';
    prefs.customEqBands = [3, 2, 1, 0, 0, 0, 1, 2, 3, 4];
    expect(getEqGainsForPreferences(prefs)).toEqual([3, 2, 1, 0, 0, 0, 1, 2, 3, 4]);
  });

  it('handles play queue navigation across list/one/shuffle/off repeat modes', () => {
    expect(computeNextQueueIndex(2, 3, 'list', 1)).toBe(0);
    expect(computeNextQueueIndex(0, 3, 'list', -1)).toBe(2);
    expect(computeNextQueueIndex(1, 3, 'one', 1)).toBe(1);
    expect(computeNextQueueIndex(2, 3, 'off', 1)).toBeNull();
    expect(computeNextQueueIndex(0, 3, 'off', -1)).toBeNull();
    expect(computeNextQueueIndex(1, 4, 'shuffle', 1, 0.25)).toBe(2); // avoids same index
    expect(cycleRepeatMode('list')).toBe('one');
    expect(cycleRepeatMode('one')).toBe('shuffle');
    expect(cycleRepeatMode('shuffle')).toBe('off');
    expect(cycleRepeatMode('off')).toBe('list');
    expect(formatRepeatModeLabel('list')).toBe('列表循环');
    expect(formatRepeatModeLabel('one')).toBe('单曲循环');
    expect(formatRepeatModeLabel('shuffle')).toBe('随机播放');
    expect(formatRepeatModeLabel('off')).toBe('顺序播放');
    expect(cycleAspectMode('auto')).toBe('16:9');
  });

  it('sorts MediaQueueItem naturally, filters by audio/video/search, and steps Fisher-Yates shuffle deck with true history back-step', () => {
    const rawItems = [
      localEntryToMediaQueueItem({
        filePath: 'D:/Music/CD2/10_Bonus.mp4',
        title: '10_Bonus',
        folderName: 'CD2',
        extension: 'mp4',
        assetKind: 'video',
      }),
      localEntryToMediaQueueItem({
        filePath: 'D:/Music/CD1/10_Finale.flac',
        title: '10_Finale',
        folderName: 'CD1',
        extension: 'flac',
        assetKind: 'audio',
      }),
      localEntryToMediaQueueItem({
        filePath: 'D:/Music/CD1/2_Intro.flac',
        title: '2_Intro',
        folderName: 'CD1',
        extension: 'flac',
        assetKind: 'audio',
      }),
    ];
    const sorted = sortMediaQueueItemsNaturally(rawItems);
    expect(sorted.map((i) => i.title)).toEqual(['2_Intro', '10_Finale', '10_Bonus']);

    // Deduplication merge
    const merged = mergeMediaQueueItems(sorted, [sorted[0]]);
    expect(merged).toHaveLength(3);

    // Filter by all | audio | video + search query
    expect(filterMediaQueueItems(sorted, 'all')).toHaveLength(3);
    expect(filterMediaQueueItems(sorted, 'audio').map((i) => i.title)).toEqual([
      '2_Intro',
      '10_Finale',
    ]);
    expect(filterMediaQueueItems(sorted, 'video').map((i) => i.title)).toEqual(['10_Bonus']);
    expect(filterMediaQueueItems(sorted, 'all', 'finale')).toHaveLength(1);

    // Deterministic RNG for Fisher-Yates shuffle deck verification
    let seed = 42;
    const rng = () => {
      seed = (seed * 1664525 + 1013904223) >>> 0;
      return seed / 0x100000000;
    };

    const n = 5;
    const initialDeck = buildShuffledQueueOrder(n, 2, rng);
    expect(initialDeck[0]).toBe(2); // Anchored at currently playing index 2
    expect([...initialDeck].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4]);

    // Step forward through all remaining 4 tracks -> visits every track once before reshuffling!
    const visited = [initialDeck[0]];
    let deck = initialDeck;
    let cursor = 0;
    for (let step = 0; step < 4; step++) {
      const res = stepShuffleDeck(deck, cursor, 1, n, rng, visited[visited.length - 1]);
      expect(res.nextIndex).not.toBeNull();
      visited.push(res.nextIndex!);
      deck = res.deck;
      cursor = res.cursor;
    }
    expect([...visited].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4]);

    // Stepping backward (-1) returns to the exact previously played track in history!
    const back1 = stepShuffleDeck(deck, cursor, -1, n, rng);
    expect(back1.nextIndex).toBe(visited[3]);
    const back2 = stepShuffleDeck(back1.deck, back1.cursor, -1, n, rng);
    expect(back2.nextIndex).toBe(visited[2]);

    // Stepping forward past the end of the 5-track deck builds a fresh full permutation without repeating boundary track!
    const nextCycle = stepShuffleDeck(deck, 4, 1, n, rng);
    expect(nextCycle.cursor).toBe(0);
    expect(nextCycle.nextIndex).not.toBe(deck[4]);
    expect([...nextCycle.deck].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4]);
  });

  it('parses jump timestamps and navigates previous/next subtitle sentences', () => {
    expect(parseJumpTimestampToMs('1:02:03')).toBe(3723000);
    expect(parseJumpTimestampToMs('04:30')).toBe(270000);
    expect(parseJumpTimestampToMs('95')).toBe(95000);
    expect(parseJumpTimestampToMs('bad')).toBeNull();

    const cues = [
      { startMs: 1000, endMs: 4000 },
      { startMs: 5000, endMs: 9000 },
      { startMs: 11000, endMs: 15000 },
    ];
    expect(findAdjacentCueStartMs(cues, 2000, 1)).toBe(5000);
    expect(findAdjacentCueStartMs(cues, 7500, -1)).toBe(5000); // >1.2s inside cue -> restart cue
    expect(findAdjacentCueStartMs(cues, 5500, -1)).toBe(1000); // <1.2s inside cue -> previous cue
  });

  it('provides curated commercial AV background skins defaulting to follow_app', () => {
    const defaults = createDefaultMediaPlayerPreferences();
    expect(defaults.uiBgTheme).toBe('follow_app');
    expect(MEDIA_BG_THEMES.length).toBeGreaterThanOrEqual(8);
    expect(isValidMediaBgTheme('album_ambient')).toBe(true);
    expect(isValidMediaBgTheme('studio_frost')).toBe(true);
    expect(isValidMediaBgTheme('custom_image')).toBe(true);
    expect(isValidMediaBgTheme('unknown_skin')).toBe(false);
    expect(getMediaBgThemeDef('vinyl_warm').label).toBe('暖光黑胶');
    expect(getMediaBgThemeDef('custom_image').label).toBe('自定义图片');
    expect(defaults.customBgBlurPx).toBeGreaterThanOrEqual(0);
    expect(defaults.customBgDimPct).toBeGreaterThanOrEqual(10);
  });

  it('defaults subtitle translation & Chinese script to Simplified Chinese and clamps popover cleanly inside viewport', () => {
    const defaults = createDefaultMediaPlayerPreferences();
    expect(defaults.translationTargetLang).toBe('zh-CN');
    expect(defaults.chineseScriptMode).toBe('zh-CN');
    expect(SUBTITLE_TARGET_LANG_OPTIONS[0].id).toBe('zh-CN');
    expect(CHINESE_SCRIPT_OPTIONS[0].id).toBe('zh-CN');
    expect(isValidSubtitleTargetLang('zh-TW')).toBe(true);
    expect(isValidSubtitleTargetLang('invalid')).toBe(false);
    expect(isValidChineseScriptMode('original')).toBe(true);
    expect(isValidChineseScriptMode('invalid')).toBe(false);

    // Trigger wrapped onto left side beside sidebar (e.g. left=250, right=330 in 1100px window)
    // Must open rightward at left=250 so sidebar never clips it!
    const leftSidePos = computeClampedPopoverPosition(
      { left: 250, right: 330, top: 82, bottom: 112 },
      { width: 1100, height: 800 },
      344,
      430
    );
    expect(leftSidePos.left).toBe(250);
    expect(leftSidePos.top).toBe(120);

    // Trigger on right side of wide window aligns right edge without overflowing viewport
    const rightSidePos = computeClampedPopoverPosition(
      { left: 980, right: 1060, top: 20, bottom: 52 },
      { width: 1200, height: 800 },
      344,
      430
    );
    expect(rightSidePos.left).toBe(1060 - 344);
    expect(rightSidePos.left + 344).toBeLessThanOrEqual(1200 - 12);
  });

  it('sanitizes untrusted cross-window preference payloads before inline CSS style interpolation', () => {
    const base = createDefaultMediaPlayerPreferences();
    const sanitized = sanitizeMediaPlayerPreferences(
      {
        customBgBlurPx: 999,
        customBgDimPct: -20,
        subtitleFontSizePx: 200,
        subtitleBgOpacity: 5,
        subtitlePrimaryColor: 'red; background-image: url(evil)',
        subtitleSecondaryColor: '#22c55e',
        uiBgTheme: 'javascript:alert(1)' as never,
      },
      base,
      true
    );
    expect(sanitized.customBgBlurPx).toBe(28);
    expect(sanitized.customBgDimPct).toBe(10);
    expect(sanitized.subtitleFontSizePx).toBe(48);
    expect(sanitized.subtitleBgOpacity).toBe(1);
    expect(sanitized.subtitlePrimaryColor).toBe(base.subtitlePrimaryColor);
    expect(sanitized.subtitleSecondaryColor).toBe('#22c55e');
    expect(sanitized.uiBgTheme).toBe(base.uiBgTheme);
  });

  it('provides custom background atmosphere presets and classifies dropped media/subtitle/image/font paths accurately', () => {
    expect(CUSTOM_BG_ATMOSPHERE_PRESETS).toHaveLength(3);
    for (const preset of CUSTOM_BG_ATMOSPHERE_PRESETS) {
      expect(preset.blurPx).toBeGreaterThanOrEqual(0);
      expect(preset.blurPx).toBeLessThanOrEqual(28);
      expect(preset.dimPct).toBeGreaterThanOrEqual(10);
      expect(preset.dimPct).toBeLessThanOrEqual(85);
    }

    expect(classifyDroppedMediaPath('C:\\Music\\track.FLAC')).toBe('media');
    expect(classifyDroppedMediaPath('/Users/demo/movie.mkv')).toBe('media');
    expect(classifyDroppedMediaPath('/tmp/song.lrc')).toBe('subtitle');
    expect(classifyDroppedMediaPath('D:\\subs\\episode.ass')).toBe('subtitle');
    expect(classifyDroppedMediaPath('C:\\Wallpapers\\scene.webp')).toBe('image');
    expect(classifyDroppedMediaPath('C:\\Wallpapers\\poster.AVIF')).toBe('image');
    expect(classifyDroppedMediaPath('/Library/Fonts/NotoSans.woff2')).toBe('font');
    expect(classifyDroppedMediaPath('C:\\Downloads\\setup.exe')).toBe('unknown');
    expect(classifyDroppedMediaPath('   ')).toBe('unknown');
  });
});
