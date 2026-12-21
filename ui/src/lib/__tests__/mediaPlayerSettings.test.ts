import { describe, expect, it } from 'vitest';
import {
  AUDIO_EQ_PRESETS,
  MEDIA_BG_THEMES,
  PLAYER_SHORTCUT_CATALOG,
  buildDefaultKeybindings,
  computeNextQueueIndex,
  createDefaultMediaPlayerPreferences,
  cycleAspectMode,
  cycleRepeatMode,
  findAdjacentCueStartMs,
  getEqGainsForPreferences,
  getMediaBgThemeDef,
  isValidMediaBgTheme,
  normalizeKeyboardEventCombo,
  parseJumpTimestampToMs,
  resolveShortcutAction,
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
    expect(computeNextQueueIndex(1, 4, 'shuffle', 1, 0.25)).toBe(2); // avoids same index
    expect(cycleRepeatMode('list')).toBe('one');
    expect(cycleAspectMode('auto')).toBe('16:9');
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
    expect(isValidMediaBgTheme('unknown_skin')).toBe(false);
    expect(getMediaBgThemeDef('vinyl_warm').label).toBe('暖光黑胶');
  });
});
