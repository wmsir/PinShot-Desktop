/**
 * PinShot Pro-Grade Media Player Settings, 10-Band Audio Equalizer,
 * Play Queue / Repeat / Shuffle Engine, Sleep Timer, and Customizable Keyboard Shortcuts
 * (inspired by PotPlayer, IINA, MPV, Foobar2000, Poweramp, and Apple Music).
 */

export type RepeatMode = 'off' | 'list' | 'one' | 'shuffle';

export type AspectMode = 'auto' | '16:9' | '4:3' | '21:9' | 'fill' | 'stretch';

export type MouseWheelAction = 'volume' | 'seek' | 'speed' | 'zoom';

export type MediaBgThemeId =
  | 'follow_app'
  | 'album_ambient'
  | 'studio_frost'
  | 'cinema_obsidian'
  | 'aurora_midnight'
  | 'vinyl_warm'
  | 'rose_velvet'
  | 'emerald_mist'
  | 'custom_image';

export interface MediaBgThemeDef {
  id: MediaBgThemeId;
  label: string;
  tagline: string;
  tone: 'auto' | 'light' | 'dark';
  swatch: string;
  accent: string;
}

export const MEDIA_BG_THEMES: readonly MediaBgThemeDef[] = [
  {
    id: 'follow_app',
    label: '随主界面',
    tagline: '与主窗口明暗一致',
    tone: 'auto',
    swatch: 'linear-gradient(135deg, #f8faff 0%, #dbeafe 48%, #1e293b 52%, #0f172a 100%)',
    accent: '#2563eb',
  },
  {
    id: 'album_ambient',
    label: '唱片流光',
    tagline: '封面动态氛围光晕',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #1e3a8a 0%, #6d28d9 52%, #db2777 100%)',
    accent: '#818cf8',
  },
  {
    id: 'studio_frost',
    label: '晨雾纯白',
    tagline: '日间清透磨砂白',
    tone: 'light',
    swatch: 'linear-gradient(135deg, #ffffff 0%, #eef2ff 55%, #dbeafe 100%)',
    accent: '#2563eb',
  },
  {
    id: 'cinema_obsidian',
    label: '影院暗夜',
    tagline: '纯粹观影黑曜幕布',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #18181b 0%, #09090b 65%, #020617 100%)',
    accent: '#60a5fa',
  },
  {
    id: 'aurora_midnight',
    label: '极光深海',
    tagline: '深蓝星云影院质感',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #0f172a 0%, #172554 50%, #0e7490 100%)',
    accent: '#38bdf8',
  },
  {
    id: 'vinyl_warm',
    label: '暖光黑胶',
    tagline: '琥珀唱片听音室',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #29180d 0%, #451a03 52%, #92400e 100%)',
    accent: '#f59e0b',
  },
  {
    id: 'rose_velvet',
    label: '暮光霞粉',
    tagline: '柔雾绛紫微光厅',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #271024 0%, #4c1d4b 54%, #9d174d 100%)',
    accent: '#f472b6',
  },
  {
    id: 'emerald_mist',
    label: '森林青岚',
    tagline: '沉静松雾护眼绿',
    tone: 'dark',
    swatch: 'linear-gradient(135deg, #06211a 0%, #064e3b 52%, #0f766e 100%)',
    accent: '#34d399',
  },
];

export const CUSTOM_IMAGE_BG_THEME: MediaBgThemeDef = {
  id: 'custom_image',
  label: '自定义图片',
  tagline: '本地个性壁纸',
  tone: 'dark',
  swatch: 'linear-gradient(135deg, #2563eb 0%, #7c3aed 52%, #ec4899 100%)',
  accent: '#60a5fa',
};

export interface CustomBgAtmospherePreset {
  id: 'crisp' | 'frosted' | 'cinema';
  label: string;
  blurPx: number;
  dimPct: number;
}

export const CUSTOM_BG_ATMOSPHERE_PRESETS: readonly CustomBgAtmospherePreset[] = [
  { id: 'crisp', label: '清透原图', blurPx: 0, dimPct: 28 },
  { id: 'frosted', label: '柔雾质感', blurPx: 8, dimPct: 48 },
  { id: 'cinema', label: '影院深邃', blurPx: 16, dimPct: 68 },
];

export type DroppedMediaKind = 'media' | 'subtitle' | 'image' | 'font' | 'unknown';

const DROPPED_MEDIA_EXTS = new Set([
  'mp4', 'm4v', 'mov', 'mkv', 'webm', 'avi', 'flv', 'ts', 'm2ts', 'mts', 'wmv', 'rmvb', 'rm',
  'mpg', 'mpeg', 'vob', 'ogv', '3gp', 'f4v', 'asf',
  'mp3', 'flac', 'wav', 'm4a', 'aac', 'ogg', 'opus', 'wma', 'ape', 'alac', 'aiff', 'aif', 'dsf', 'dff', 'wv',
]);
const DROPPED_SUBTITLE_EXTS = new Set(['srt', 'ass', 'ssa', 'vtt', 'lrc']);
const DROPPED_IMAGE_EXTS = new Set(['png', 'jpg', 'jpeg', 'jpe', 'jfif', 'webp', 'gif', 'bmp', 'avif']);
const DROPPED_FONT_EXTS = new Set(['ttf', 'otf', 'ttc', 'woff', 'woff2']);

export function classifyDroppedMediaPath(rawPath: string): DroppedMediaKind {
  const trimmed = rawPath.trim();
  const dotIdx = trimmed.lastIndexOf('.');
  if (dotIdx < 0 || dotIdx === trimmed.length - 1) return 'unknown';
  const ext = trimmed.slice(dotIdx + 1).toLowerCase();
  if (DROPPED_MEDIA_EXTS.has(ext)) return 'media';
  if (DROPPED_SUBTITLE_EXTS.has(ext)) return 'subtitle';
  if (DROPPED_IMAGE_EXTS.has(ext)) return 'image';
  if (DROPPED_FONT_EXTS.has(ext)) return 'font';
  return 'unknown';
}

export function isValidMediaBgTheme(raw: unknown): raw is MediaBgThemeId {
  return (
    raw === 'custom_image' ||
    (typeof raw === 'string' && MEDIA_BG_THEMES.some((t) => t.id === raw))
  );
}

export function getMediaBgThemeDef(id: MediaBgThemeId): MediaBgThemeDef {
  if (id === 'custom_image') return CUSTOM_IMAGE_BG_THEME;
  return MEDIA_BG_THEMES.find((t) => t.id === id) ?? MEDIA_BG_THEMES[0];
}

export type SubtitleTargetLang = 'zh-CN' | 'zh-TW' | 'en' | 'ja' | 'ko';
export type ChineseScriptMode = 'zh-CN' | 'zh-TW' | 'original';

export interface LanguageChoiceDef<T extends string> {
  id: T;
  label: string;
  shortLabel: string;
}

export const SUBTITLE_TARGET_LANG_OPTIONS: readonly LanguageChoiceDef<SubtitleTargetLang>[] = [
  { id: 'zh-CN', label: '简体中文（默认）', shortLabel: '译为简体中文' },
  { id: 'zh-TW', label: '繁體中文', shortLabel: '译为繁體中文' },
  { id: 'en', label: 'English（英语）', shortLabel: '译为 English' },
  { id: 'ja', label: '日本語（日语）', shortLabel: '译为日本語' },
  { id: 'ko', label: '한국어（韩语）', shortLabel: '译为한국어' },
];

export const CHINESE_SCRIPT_OPTIONS: readonly LanguageChoiceDef<ChineseScriptMode>[] = [
  { id: 'zh-CN', label: '统一简体中文（默认）', shortLabel: '简体中文' },
  { id: 'zh-TW', label: '统一繁體中文', shortLabel: '繁體中文' },
  { id: 'original', label: '保持原文不转换', shortLabel: '保持原文' },
];

export function isValidSubtitleTargetLang(raw: unknown): raw is SubtitleTargetLang {
  return typeof raw === 'string' && SUBTITLE_TARGET_LANG_OPTIONS.some((o) => o.id === raw);
}

export function isValidChineseScriptMode(raw: unknown): raw is ChineseScriptMode {
  return typeof raw === 'string' && CHINESE_SCRIPT_OPTIONS.some((o) => o.id === raw);
}

export interface ClampedPopoverPos {
  left: number;
  top: number;
  maxHeight: number;
}

/**
 * Computes viewport-safe fixed coordinates for a floating popover anchored to a trigger button.
 * Opens rightward when the trigger sits on the left half (e.g. wrapped header beside a sidebar)
 * and leftward when on the right half, always clamped strictly within viewport bounds.
 */
export function computeClampedPopoverPosition(
  triggerRect: { left: number; right: number; top: number; bottom: number },
  viewport: { width: number; height: number },
  popoverWidth = 344,
  preferredHeight = 420,
  margin = 12
): ClampedPopoverPos {
  const safeW = Math.min(popoverWidth, Math.max(220, viewport.width - margin * 2));
  const preferAlignRight =
    triggerRect.right > viewport.width * 0.5 && triggerRect.right - safeW >= margin;
  const rawLeft = preferAlignRight ? triggerRect.right - safeW : triggerRect.left;
  const left = Math.round(Math.max(margin, Math.min(rawLeft, viewport.width - safeW - margin)));

  const spaceBelow = viewport.height - triggerRect.bottom - 8 - margin;
  const spaceAbove = triggerRect.top - 8 - margin;
  if (spaceBelow >= Math.min(preferredHeight, 260) || spaceBelow >= spaceAbove) {
    const top = Math.round(Math.max(margin, triggerRect.bottom + 8));
    const maxHeight = Math.round(Math.max(180, viewport.height - top - margin));
    return { left, top, maxHeight };
  }
  const maxHeight = Math.round(Math.max(180, Math.min(preferredHeight, spaceAbove)));
  const top = Math.round(Math.max(margin, triggerRect.top - 8 - maxHeight));
  return { left, top, maxHeight };
}

export type AudioEqPresetId =
  | 'flat'
  | 'voice_study'
  | 'cinema_bass'
  | 'pop'
  | 'classical'
  | 'rock'
  | 'acoustic'
  | 'late_night'
  | 'custom';

export const EQ_BAND_FREQUENCIES_HZ: readonly number[] = [
  31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000,
];

export const EQ_BAND_LABELS: readonly string[] = [
  '31Hz', '62Hz', '125Hz', '250Hz', '500Hz', '1k', '2k', '4k', '8k', '16k',
];

export interface AudioEqPresetDef {
  id: Exclude<AudioEqPresetId, 'custom'>;
  label: string;
  desc: string;
  gainsDb: readonly number[]; // 10 bands (-12..+12 dB)
}

export const AUDIO_EQ_PRESETS: readonly AudioEqPresetDef[] = [
  {
    id: 'flat',
    label: '原声直出',
    desc: '零频段染色，还原无损母带曲线',
    gainsDb: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  },
  {
    id: 'voice_study',
    label: '人声精听 / 网课',
    desc: '削减低频嗡鸣，突出 1k–4kHz 英语口语齿音与辅音清晰度',
    gainsDb: [-4, -3, -1, 1, 3, 5, 6, 4, 2, 0],
  },
  {
    id: 'cinema_bass',
    label: '影院全景重低音',
    desc: '厚实低频下潜 + 通透高音场感，适合电影与大片',
    gainsDb: [6, 5, 3, 1, -1, 0, 1, 3, 4, 3],
  },
  {
    id: 'pop',
    label: '流行音乐',
    desc: '轻 V 型调音，鼓点扎实、人声靠前',
    gainsDb: [2, 3, 2, 0, -1, 1, 2, 3, 2, 1],
  },
  {
    id: 'classical',
    label: '古典交响',
    desc: '自然声场延展，弦乐细腻顺滑',
    gainsDb: [3, 2, 1, 0, 0, 0, 1, 2, 3, 4],
  },
  {
    id: 'rock',
    label: '摇滚现场',
    desc: '强化电吉他冲击力与鼓点瞬态',
    gainsDb: [5, 4, 2, 0, -2, -1, 2, 4, 5, 4],
  },
  {
    id: 'acoustic',
    label: '民谣原声',
    desc: '温暖中低频与清脆拨弦泛音',
    gainsDb: [2, 2, 3, 2, 1, 1, 2, 3, 2, 1],
  },
  {
    id: 'late_night',
    label: '深夜护耳降炸',
    desc: '收敛剧烈爆炸低频并轻提对白，深夜看剧不扰人',
    gainsDb: [-6, -4, -2, 1, 3, 4, 3, 1, -1, -2],
  },
];

export type PlayerShortcutAction =
  | 'play_pause'
  | 'seek_back_short'
  | 'seek_fwd_short'
  | 'seek_back_fine'
  | 'seek_fwd_fine'
  | 'seek_back_long'
  | 'seek_fwd_long'
  | 'seek_back_10'
  | 'seek_fwd_10'
  | 'frame_prev'
  | 'frame_next'
  | 'jump_timestamp'
  | 'speed_reset'
  | 'speed_down'
  | 'speed_up'
  | 'speed_down_big'
  | 'speed_up_big'
  | 'vol_up'
  | 'vol_down'
  | 'mute'
  | 'fullscreen'
  | 'pip'
  | 'always_on_top'
  | 'cycle_aspect'
  | 'rotate_90'
  | 'flip_h'
  | 'zoom_in'
  | 'zoom_out'
  | 'zoom_reset'
  | 'capture_frame'
  | 'toggle_subtitle'
  | 'cycle_sub_mode'
  | 'sub_delay_minus'
  | 'sub_delay_plus'
  | 'sub_size_up'
  | 'sub_size_down'
  | 'prev_cue'
  | 'next_cue'
  | 'ab_mark_a'
  | 'ab_mark_b'
  | 'ab_loop_cue'
  | 'ab_clear'
  | 'prev_track'
  | 'next_track'
  | 'cycle_repeat'
  | 'toggle_queue'
  | 'toggle_eq'
  | 'toggle_sleep_timer'
  | 'open_player_settings'
  | 'toggle_shortcuts_help';

export interface ShortcutMeta {
  action: PlayerShortcutAction;
  category: 'playback' | 'speed_frame' | 'audio_video' | 'subtitle_study' | 'playlist_tools';
  label: string;
  defaultCombo: string;
  altCombo?: string;
}

export const PLAYER_SHORTCUT_CATALOG: readonly ShortcutMeta[] = [
  // Playback & Navigation
  { action: 'play_pause', category: 'playback', label: '播放 / 暂停', defaultCombo: 'Space', altCombo: 'K' },
  { action: 'seek_back_short', category: 'playback', label: '快退（常规步长）', defaultCombo: 'ArrowLeft' },
  { action: 'seek_fwd_short', category: 'playback', label: '快进（常规步长）', defaultCombo: 'ArrowRight' },
  { action: 'seek_back_fine', category: 'playback', label: '微调后退（1 秒）', defaultCombo: 'Shift+ArrowLeft' },
  { action: 'seek_fwd_fine', category: 'playback', label: '微调前进（1 秒）', defaultCombo: 'Shift+ArrowRight' },
  { action: 'seek_back_long', category: 'playback', label: '大幅快退（30 秒）', defaultCombo: 'Ctrl+ArrowLeft' },
  { action: 'seek_fwd_long', category: 'playback', label: '大幅快进（30 秒）', defaultCombo: 'Ctrl+ArrowRight' },
  { action: 'seek_back_10', category: 'playback', label: '快退 10 秒（影院模式）', defaultCombo: 'J' },
  { action: 'seek_fwd_10', category: 'playback', label: '快进 10 秒（影院模式）', defaultCombo: 'L' },
  { action: 'jump_timestamp', category: 'playback', label: '精准跳转时间戳', defaultCombo: 'G' },

  // Speed & Frame Stepping
  { action: 'frame_prev', category: 'speed_frame', label: '逐帧后退 (-1F)', defaultCombo: ',', altCombo: 'F' },
  { action: 'frame_next', category: 'speed_frame', label: '逐帧前进 (+1F)', defaultCombo: '.', altCombo: 'D' },
  { action: 'speed_reset', category: 'speed_frame', label: '恢复 1.00× 原速', defaultCombo: 'Z', altCombo: 'Backspace' },
  { action: 'speed_down', category: 'speed_frame', label: '精细减速 (-0.1×)', defaultCombo: 'X' },
  { action: 'speed_up', category: 'speed_frame', label: '精细加速 (+0.1×)', defaultCombo: 'C' },
  { action: 'speed_down_big', category: 'speed_frame', label: '档位减速 (-0.25×)', defaultCombo: '[' },
  { action: 'speed_up_big', category: 'speed_frame', label: '档位加速 (+0.25×)', defaultCombo: ']' },

  // Audio & Video Controls
  { action: 'vol_up', category: 'audio_video', label: '音量增大 (+5% 至 200%)', defaultCombo: 'ArrowUp' },
  { action: 'vol_down', category: 'audio_video', label: '音量减小 (-5%)', defaultCombo: 'ArrowDown' },
  { action: 'mute', category: 'audio_video', label: '静音切换', defaultCombo: 'M' },
  { action: 'fullscreen', category: 'audio_video', label: '全屏切换', defaultCombo: 'Enter', altCombo: 'Shift+F' },
  { action: 'pip', category: 'audio_video', label: '画中画（PiP）', defaultCombo: 'P' },
  { action: 'always_on_top', category: 'audio_video', label: '窗口置顶开关', defaultCombo: 'T' },
  { action: 'cycle_aspect', category: 'audio_video', label: '切换画面比例（自适应/16:9/4:3/21:9/填充）', defaultCombo: 'V' },
  { action: 'rotate_90', category: 'audio_video', label: '画面顺时针旋转 90°', defaultCombo: 'Ctrl+R' },
  { action: 'flip_h', category: 'audio_video', label: '画面水平镜像翻转', defaultCombo: 'Ctrl+H' },
  { action: 'zoom_in', category: 'audio_video', label: '画面放大 (+10%)', defaultCombo: 'Ctrl+=' },
  { action: 'zoom_out', category: 'audio_video', label: '画面缩小 (-10%)', defaultCombo: 'Ctrl+-' },
  { action: 'zoom_reset', category: 'audio_video', label: '重置缩放与画面变换', defaultCombo: 'Ctrl+0' },
  { action: 'capture_frame', category: 'audio_video', label: '截取当前视频高清帧', defaultCombo: 'Ctrl+E' },

  // Subtitles & Intensive Listening
  { action: 'toggle_subtitle', category: 'subtitle_study', label: '显示 / 隐藏字幕', defaultCombo: 'S' },
  { action: 'cycle_sub_mode', category: 'subtitle_study', label: '切换双语 / 原文 / 译文 / 盲听遮罩', defaultCombo: 'Shift+S' },
  { action: 'sub_delay_minus', category: 'subtitle_study', label: '字幕提前 100ms', defaultCombo: 'Alt+[' },
  { action: 'sub_delay_plus', category: 'subtitle_study', label: '字幕延后 100ms', defaultCombo: 'Alt+]' },
  { action: 'sub_size_up', category: 'subtitle_study', label: '字幕字号增大 (+2px)', defaultCombo: 'Alt+ArrowUp' },
  { action: 'sub_size_down', category: 'subtitle_study', label: '字幕字号减小 (-2px)', defaultCombo: 'Alt+ArrowDown' },
  { action: 'prev_cue', category: 'subtitle_study', label: '跳至上一句字幕（精听回听）', defaultCombo: 'Alt+ArrowLeft' },
  { action: 'next_cue', category: 'subtitle_study', label: '跳至下一句字幕', defaultCombo: 'Alt+ArrowRight' },
  { action: 'ab_mark_a', category: 'subtitle_study', label: '设定 A-B 复读起点 A', defaultCombo: 'A' },
  { action: 'ab_mark_b', category: 'subtitle_study', label: '设定 A-B 复读终点 B 并循环', defaultCombo: 'B' },
  { action: 'ab_loop_cue', category: 'subtitle_study', label: '单句精听循环开关', defaultCombo: 'Alt+L' },
  { action: 'ab_clear', category: 'subtitle_study', label: '清除 A-B 复读区间', defaultCombo: 'Alt+C' },

  // Playlist, Music Queue & Tools
  { action: 'prev_track', category: 'playlist_tools', label: '上一集 / 上一曲', defaultCombo: 'PageUp' },
  { action: 'next_track', category: 'playlist_tools', label: '下一集 / 下一曲', defaultCombo: 'PageDown' },
  { action: 'cycle_repeat', category: 'playlist_tools', label: '切换循环模式（列表/单曲/随机/顺序）', defaultCombo: 'R' },
  { action: 'toggle_queue', category: 'playlist_tools', label: '展开 / 收起播放队列', defaultCombo: 'Q' },
  { action: 'toggle_eq', category: 'playlist_tools', label: '打开 10 段均衡器与音效', defaultCombo: 'Shift+E' },
  { action: 'toggle_sleep_timer', category: 'playlist_tools', label: '切换睡眠定时关闭', defaultCombo: 'Ctrl+K' },
  { action: 'open_player_settings', category: 'playlist_tools', label: '打开播放与操控设置', defaultCombo: 'Ctrl+,' },
  { action: 'toggle_shortcuts_help', category: 'playlist_tools', label: '快捷键速查表', defaultCombo: 'Shift+?', altCombo: 'F1' },
];

export interface MediaPlayerPreferences {
  // Playback & Resume
  seekShortSec: number;
  seekLongSec: number;
  seekFineSec: number;
  holdBoostSpeed: number;
  speedStep: number;
  autoResume: boolean;
  autoPlayNext: boolean;
  skipIntroSec: number;
  skipOutroSec: number;
  repeatMode: RepeatMode;
  sleepTimerMinutes: number; // 0 = off, -1 = end of current track, >0 = minutes

  // Audio & Music
  volumeStep: number;
  maxVolumePercent: number;
  audioEqPreset: AudioEqPresetId;
  customEqBands: number[];
  preservePitch: boolean;
  showSyncedLyricsInAudio: boolean;

  // Video & Interaction
  defaultAspectMode: AspectMode;
  mouseWheelAction: MouseWheelAction;
  doubleClickAction: 'fullscreen' | 'play_pause';
  alwaysOnTop: boolean;
  uiBgTheme: MediaBgThemeId;
  customBgBlurPx: number;
  customBgDimPct: number;

  // Subtitle & Study
  translationTargetLang: SubtitleTargetLang;
  chineseScriptMode: ChineseScriptMode;
  subtitleFontSizePx: number;
  subtitleBottomMarginPx: number;
  subtitleBgOpacity: number;
  subtitlePrimaryColor: string;
  subtitleSecondaryColor: string;
  pauseOnWordLookup: boolean;
  autoSpeakOnWordLookup: boolean;

  // Custom keybindings overriding defaultCombo
  keybindings: Record<PlayerShortcutAction, string>;
}

const STORAGE_KEY = 'pinshot_media_player_prefs_v1';
const HUB_VIEW_STORAGE_KEY = 'pinshot_media_hub_active_view_v1';

export type MediaHubViewId = 'player' | 'posters' | 'sources' | 'engines';

export function saveActiveHubView(view: MediaHubViewId): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(HUB_VIEW_STORAGE_KEY, view);
  } catch {
    // Ignore storage quota errors
  }
}

export function loadActiveHubView(): MediaHubViewId {
  if (typeof window === 'undefined' || !window.localStorage) return 'player';
  try {
    const raw = window.localStorage.getItem(HUB_VIEW_STORAGE_KEY);
    if (raw === 'player' || raw === 'posters' || raw === 'sources' || raw === 'engines') {
      return raw;
    }
  } catch {
    // Ignore storage access errors
  }
  return 'player';
}

export function buildDefaultKeybindings(): Record<PlayerShortcutAction, string> {
  const out = {} as Record<PlayerShortcutAction, string>;
  for (const item of PLAYER_SHORTCUT_CATALOG) {
    out[item.action] = item.defaultCombo;
  }
  return out;
}

export function createDefaultMediaPlayerPreferences(): MediaPlayerPreferences {
  return {
    seekShortSec: 5,
    seekLongSec: 30,
    seekFineSec: 1,
    holdBoostSpeed: 2.0,
    speedStep: 0.1,
    autoResume: true,
    autoPlayNext: true,
    skipIntroSec: 0,
    skipOutroSec: 0,
    repeatMode: 'list',
    sleepTimerMinutes: 0,

    volumeStep: 5,
    maxVolumePercent: 200,
    audioEqPreset: 'flat',
    customEqBands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    preservePitch: true,
    showSyncedLyricsInAudio: true,

    defaultAspectMode: 'auto',
    mouseWheelAction: 'volume',
    doubleClickAction: 'fullscreen',
    alwaysOnTop: false,
    uiBgTheme: 'follow_app',
    customBgBlurPx: 8,
    customBgDimPct: 48,

    translationTargetLang: 'zh-CN',
    chineseScriptMode: 'zh-CN',
    subtitleFontSizePx: 22,
    subtitleBottomMarginPx: 24,
    subtitleBgOpacity: 0.72,
    subtitlePrimaryColor: '#ffffff',
    subtitleSecondaryColor: '#bae6fd',
    pauseOnWordLookup: true,
    autoSpeakOnWordLookup: false,

    keybindings: buildDefaultKeybindings(),
  };
}

function sanitizeHexColor(raw: unknown, fallback: string): string {
  if (typeof raw === 'string' && /^#[0-9a-fA-F]{6}$/.test(raw.trim())) {
    return raw.trim();
  }
  return fallback;
}

function clampFinite(raw: unknown, min: number, max: number, fallback: number): number {
  const n = Number(raw);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, n));
}

export function sanitizeMediaPlayerPreferences(
  raw: Partial<MediaPlayerPreferences> | null | undefined,
  base: MediaPlayerPreferences = createDefaultMediaPlayerPreferences(),
  preserveSleepTimer = true
): MediaPlayerPreferences {
  const defaults = createDefaultMediaPlayerPreferences();
  if (!raw || typeof raw !== 'object') {
    return { ...base, sleepTimerMinutes: preserveSleepTimer ? base.sleepTimerMinutes : 0 };
  }
  const mergedKeybindings = {
    ...defaults.keybindings,
    ...base.keybindings,
  };
  if (raw.keybindings && typeof raw.keybindings === 'object') {
    for (const [k, v] of Object.entries(raw.keybindings)) {
      if (typeof v === 'string' && v.length <= 48 && Object.prototype.hasOwnProperty.call(defaults.keybindings, k)) {
        mergedKeybindings[k as PlayerShortcutAction] = v;
      }
    }
  }
  const validAspect = (val: unknown): val is AspectMode =>
    val === 'auto' || val === '16:9' || val === '4:3' || val === '21:9' || val === 'fill' || val === 'stretch';
  const validRepeat = (val: unknown): val is RepeatMode =>
    val === 'off' || val === 'list' || val === 'one' || val === 'shuffle';
  const validWheel = (val: unknown): val is MouseWheelAction =>
    val === 'volume' || val === 'seek' || val === 'speed' || val === 'zoom';
  const validEq = (val: unknown): val is AudioEqPresetId =>
    val === 'custom' || (typeof val === 'string' && AUDIO_EQ_PRESETS.some((p) => p.id === val));

  const sleepCandidate =
    raw.sleepTimerMinutes !== undefined ? raw.sleepTimerMinutes : base.sleepTimerMinutes;
  const safeSleep =
    !preserveSleepTimer
      ? 0
      : sleepCandidate === -1
        ? -1
        : clampFinite(sleepCandidate, 0, 180, base.sleepTimerMinutes);

  return {
    ...base,
    seekShortSec: clampFinite(raw.seekShortSec ?? base.seekShortSec, 1, 60, defaults.seekShortSec),
    seekLongSec: clampFinite(raw.seekLongSec ?? base.seekLongSec, 5, 300, defaults.seekLongSec),
    seekFineSec: clampFinite(raw.seekFineSec ?? base.seekFineSec, 0.25, 10, defaults.seekFineSec),
    holdBoostSpeed: clampFinite(raw.holdBoostSpeed ?? base.holdBoostSpeed, 1.25, 4.0, defaults.holdBoostSpeed),
    speedStep: clampFinite(raw.speedStep ?? base.speedStep, 0.05, 0.5, defaults.speedStep),
    autoResume: typeof raw.autoResume === 'boolean' ? raw.autoResume : base.autoResume,
    autoPlayNext: typeof raw.autoPlayNext === 'boolean' ? raw.autoPlayNext : base.autoPlayNext,
    skipIntroSec: clampFinite(raw.skipIntroSec ?? base.skipIntroSec, 0, 600, defaults.skipIntroSec),
    skipOutroSec: clampFinite(raw.skipOutroSec ?? base.skipOutroSec, 0, 600, defaults.skipOutroSec),
    repeatMode: validRepeat(raw.repeatMode) ? raw.repeatMode : base.repeatMode,
    sleepTimerMinutes: safeSleep,
    volumeStep: clampFinite(raw.volumeStep ?? base.volumeStep, 1, 25, defaults.volumeStep),
    maxVolumePercent: clampFinite(raw.maxVolumePercent ?? base.maxVolumePercent, 100, 200, defaults.maxVolumePercent),
    audioEqPreset: validEq(raw.audioEqPreset) ? raw.audioEqPreset : base.audioEqPreset,
    preservePitch: typeof raw.preservePitch === 'boolean' ? raw.preservePitch : base.preservePitch,
    showSyncedLyricsInAudio:
      typeof raw.showSyncedLyricsInAudio === 'boolean'
        ? raw.showSyncedLyricsInAudio
        : base.showSyncedLyricsInAudio,
    defaultAspectMode: validAspect(raw.defaultAspectMode) ? raw.defaultAspectMode : base.defaultAspectMode,
    mouseWheelAction: validWheel(raw.mouseWheelAction) ? raw.mouseWheelAction : base.mouseWheelAction,
    doubleClickAction:
      raw.doubleClickAction === 'fullscreen' || raw.doubleClickAction === 'play_pause'
        ? raw.doubleClickAction
        : base.doubleClickAction,
    alwaysOnTop: typeof raw.alwaysOnTop === 'boolean' ? raw.alwaysOnTop : base.alwaysOnTop,
    uiBgTheme: isValidMediaBgTheme(raw.uiBgTheme) ? raw.uiBgTheme : base.uiBgTheme,
    customBgBlurPx: clampFinite(raw.customBgBlurPx ?? base.customBgBlurPx, 0, 28, defaults.customBgBlurPx),
    customBgDimPct: clampFinite(raw.customBgDimPct ?? base.customBgDimPct, 10, 85, defaults.customBgDimPct),
    translationTargetLang: isValidSubtitleTargetLang(raw.translationTargetLang)
      ? raw.translationTargetLang
      : base.translationTargetLang,
    chineseScriptMode: isValidChineseScriptMode(raw.chineseScriptMode)
      ? raw.chineseScriptMode
      : base.chineseScriptMode,
    subtitleFontSizePx: clampFinite(
      raw.subtitleFontSizePx ?? base.subtitleFontSizePx,
      12,
      48,
      defaults.subtitleFontSizePx
    ),
    subtitleBgOpacity: clampFinite(
      raw.subtitleBgOpacity ?? base.subtitleBgOpacity,
      0,
      1,
      defaults.subtitleBgOpacity
    ),
    subtitleBottomMarginPx: clampFinite(
      raw.subtitleBottomMarginPx ?? base.subtitleBottomMarginPx,
      0,
      200,
      defaults.subtitleBottomMarginPx
    ),
    subtitlePrimaryColor: sanitizeHexColor(
      raw.subtitlePrimaryColor ?? base.subtitlePrimaryColor,
      defaults.subtitlePrimaryColor
    ),
    subtitleSecondaryColor: sanitizeHexColor(
      raw.subtitleSecondaryColor ?? base.subtitleSecondaryColor,
      defaults.subtitleSecondaryColor
    ),
    customEqBands:
      Array.isArray(raw.customEqBands) && raw.customEqBands.length === 10
        ? raw.customEqBands.map((n) => clampFinite(n, -12, 12, 0))
        : base.customEqBands,
    keybindings: mergedKeybindings,
  };
}

export function loadMediaPlayerPreferences(): MediaPlayerPreferences {
  const defaults = createDefaultMediaPlayerPreferences();
  if (typeof window === 'undefined' || !window.localStorage) return defaults;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<MediaPlayerPreferences>;
    // Sleep timer is transient per session; never resume a ghost countdown on app restart.
    return sanitizeMediaPlayerPreferences(parsed, defaults, false);
  } catch {
    return defaults;
  }
}

export function saveMediaPlayerPreferences(prefs: MediaPlayerPreferences): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota errors
  }
}

export function getEqGainsForPreferences(prefs: MediaPlayerPreferences): number[] {
  if (prefs.audioEqPreset === 'custom') {
    return prefs.customEqBands.length === 10
      ? [...prefs.customEqBands]
      : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  }
  const preset = AUDIO_EQ_PRESETS.find((p) => p.id === prefs.audioEqPreset);
  return preset ? [...preset.gainsDb] : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
}

const ALT_CODE_MAP: Record<string, string> = {
  BracketLeft: '[',
  BracketRight: ']',
  Comma: ',',
  Period: '.',
  Slash: '/',
  Equal: '=',
  Minus: '-',
  Backquote: '`',
  Semicolon: ';',
  Quote: "'",
  Backslash: '\\',
};

/**
 * Normalizes a DOM KeyboardEvent into a canonical shortcut combo string
 * such as `Space`, `Ctrl+ArrowRight`, `Shift+S`, `Alt+[`, `,`, `.`, `F1`.
 * Uses `e.code` when `e.altKey` is held so macOS Option dead-keys (`“`, `‘`, `¬`, `ç`) resolve reliably.
 */
export function normalizeKeyboardEventCombo(e: {
  key: string;
  code?: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
}): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');

  let key = e.key;
  if (e.code === 'Space' || key === ' ') {
    key = 'Space';
  } else if (e.altKey && e.code) {
    if (e.code.startsWith('Key') && e.code.length === 4) {
      key = e.code.slice(3).toUpperCase();
    } else if (e.code.startsWith('Digit') && e.code.length === 6) {
      key = e.code.slice(5);
    } else if (ALT_CODE_MAP[e.code]) {
      key = ALT_CODE_MAP[e.code];
    } else if (key.length === 1) {
      key = key.toUpperCase();
    }
  } else if (key.length === 1) {
    if (key === '?' || key === '+' || key === '_' || key === '<' || key === '>') {
      if (key === '?') {
        if (e.shiftKey) parts.push('Shift');
        parts.push('?');
        return parts.join('+');
      }
      if (key === '+') key = '=';
      if (key === '_') key = '-';
    } else {
      key = key.toUpperCase();
    }
  }

  // Keep Shift when paired with named keys, letters, or `?`
  if (e.shiftKey && !['Shift', '?', '+', '_'].includes(key)) {
    const isSymbolModifiedByShift = !/^[A-Z0-9]$/.test(key) && key.length === 1;
    if (!isSymbolModifiedByShift) {
      parts.push('Shift');
    }
  }

  parts.push(key);
  return parts.join('+');
}

/** Resolves a normalized combo string to a player shortcut action (checking custom keybindings + alt combos). */
export function resolveShortcutAction(
  combo: string,
  keybindings: Record<PlayerShortcutAction, string>
): PlayerShortcutAction | null {
  const target = combo.trim().toLowerCase();
  if (!target) return null;

  for (const meta of PLAYER_SHORTCUT_CATALOG) {
    const bound = (keybindings[meta.action] ?? meta.defaultCombo).trim().toLowerCase();
    if (bound === target) return meta.action;
  }
  for (const meta of PLAYER_SHORTCUT_CATALOG) {
    if (meta.altCombo && meta.altCombo.toLowerCase() === target) {
      return meta.action;
    }
  }
  return null;
}

/** Parses human timestamp input like `1:23:45`, `12:34`, or `95` (seconds) into milliseconds. */
export function parseJumpTimestampToMs(raw: string): number | null {
  const cleaned = raw.trim();
  if (!cleaned) return null;
  if (/^\d+(?:\.\d+)?$/.test(cleaned)) {
    return Math.round(parseFloat(cleaned) * 1000);
  }
  const parts = cleaned.split(':').map((p) => p.trim());
  if (parts.length < 2 || parts.length > 3) return null;
  const nums = parts.map((p) => Number(p));
  if (nums.some((n) => !Number.isFinite(n) || n < 0)) return null;
  if (nums.length === 2) {
    return Math.round((nums[0] * 60 + nums[1]) * 1000);
  }
  return Math.round((nums[0] * 3600 + nums[1] * 60 + nums[2]) * 1000);
}

/** Picks the next queue index given current index, queue length, repeat mode, and direction (+1/-1). */
export function computeNextQueueIndex(
  currentIndex: number,
  queueLength: number,
  repeatMode: RepeatMode,
  direction: 1 | -1,
  randomValue = Math.random()
): number | null {
  if (queueLength <= 0) return null;
  if (repeatMode === 'one' && direction === 1) {
    return Math.max(0, Math.min(queueLength - 1, currentIndex));
  }
  if (repeatMode === 'shuffle') {
    if (queueLength === 1) return 0;
    let pick = Math.floor(Math.max(0, Math.min(0.999999, randomValue)) * queueLength);
    if (pick === currentIndex) pick = (pick + 1) % queueLength;
    return pick;
  }
  const next = currentIndex + direction;
  if (next >= 0 && next < queueLength) return next;
  if (repeatMode === 'list') {
    return ((next % queueLength) + queueLength) % queueLength;
  }
  return null;
}

/** Finds previous or next subtitle cue start timestamp for intensive listening sentence navigation. */
export function findAdjacentCueStartMs(
  cues: readonly { startMs: number; endMs: number }[],
  positionMs: number,
  direction: -1 | 1,
  offsetMs = 0
): number | null {
  if (cues.length === 0) return null;
  const target = positionMs - offsetMs;
  if (direction === 1) {
    const next = cues.find((c) => c.startMs > target + 180);
    return next ? Math.max(0, next.startMs + offsetMs) : null;
  }
  // Going backwards: if >1.2s inside current cue, restart current cue; else jump to previous cue
  for (let i = cues.length - 1; i >= 0; i--) {
    const c = cues[i];
    if (target >= c.startMs && target <= c.endMs) {
      if (target - c.startMs > 1200) {
        return Math.max(0, c.startMs + offsetMs);
      }
      return i > 0 ? Math.max(0, cues[i - 1].startMs + offsetMs) : Math.max(0, c.startMs + offsetMs);
    }
    if (c.startMs < target - 180) {
      return Math.max(0, c.startMs + offsetMs);
    }
  }
  return Math.max(0, cues[0].startMs + offsetMs);
}

export function cycleAspectMode(current: AspectMode): AspectMode {
  const order: AspectMode[] = ['auto', '16:9', '4:3', '21:9', 'fill', 'stretch'];
  const idx = order.indexOf(current);
  return order[(idx + 1) % order.length];
}

export function cycleRepeatMode(current: RepeatMode): RepeatMode {
  const order: RepeatMode[] = ['list', 'one', 'shuffle', 'off'];
  const idx = order.indexOf(current);
  return order[(idx + 1) % order.length];
}

export function formatRepeatModeLabel(mode: RepeatMode): string {
  switch (mode) {
    case 'list':
      return '列表循环';
    case 'one':
      return '单曲循环';
    case 'shuffle':
      return '随机播放';
    case 'off':
      return '顺序播放';
  }
}

// ============================================================================
// Unified Folder & Poster Playback Queue + True Fisher-Yates Shuffle Deck
// ============================================================================

export type MediaQueueFilterKind = 'all' | 'audio' | 'video';

export interface MediaQueueItem {
  id: string;
  source: 'local' | 'poster';
  title: string;
  filePath: string;
  posterId: string;
  extension: string;
  assetKind: 'audio' | 'video';
  folderName: string;
  sizeBytes: number;
}

export interface SavedMediaQueueState {
  items: MediaQueueItem[];
  rootFolderPath: string;
  includeSubfolders: boolean;
  filterKind: MediaQueueFilterKind;
  updatedAt: number;
}

export const MEDIA_PLAY_QUEUE_STORAGE_KEY = 'pinshot_media_play_queue_v1';
const MAX_SAVED_MEDIA_QUEUE_ITEMS = 5000;

const AUDIO_EXT_SET = new Set([
  'mp3', 'flac', 'wav', 'm4a', 'aac', 'ogg', 'opus', 'wma', 'ape', 'alac', 'aiff', 'aif', 'dsf', 'dff', 'wv',
]);

const queueNaturalCollator =
  typeof Intl !== 'undefined'
    ? new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })
    : null;

export function compareNaturalQueueNames(a: string, b: string): number {
  if (queueNaturalCollator) return queueNaturalCollator.compare(a, b);
  return a.toLowerCase().localeCompare(b.toLowerCase());
}

export function inferQueueAssetKind(
  extension: string,
  rawKind?: string | null
): 'audio' | 'video' {
  if (rawKind === 'audio') return 'audio';
  if (rawKind === 'video') return 'video';
  return AUDIO_EXT_SET.has(extension.trim().replace(/^\./, '').toLowerCase()) ? 'audio' : 'video';
}

export function normalizeMediaQueuePathKey(rawPath: string): string {
  const trimmed = rawPath.trim().replace(/\\/g, '/');
  return /^[a-zA-Z]:\//.test(trimmed) ? trimmed.toLowerCase() : trimmed;
}

export function extractParentFolderPath(filePath: string): string {
  const trimmed = filePath.trim();
  const slash = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  if (slash <= 0) return '';
  if (slash === 2 && /^[a-zA-Z]:[\\/]/.test(trimmed)) {
    return trimmed.slice(0, 3);
  }
  return trimmed.slice(0, slash);
}

export function extractFolderBaseName(folderPath: string): string {
  const cleaned = folderPath.trim().replace(/[\\/]+$/, '');
  if (!cleaned) return '';
  const slash = Math.max(cleaned.lastIndexOf('/'), cleaned.lastIndexOf('\\'));
  return slash >= 0 ? cleaned.slice(slash + 1) || cleaned : cleaned;
}

export function singlePathToMediaQueueItem(
  filePath: string,
  titleOverride?: string,
  rawAssetKind?: string | null,
  sizeBytes = 0
): MediaQueueItem {
  const trimmed = filePath.trim();
  const slash = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  const fileName = slash >= 0 ? trimmed.slice(slash + 1) : trimmed;
  const parentPath = slash > 0 ? trimmed.slice(0, slash) : '';
  const folderName = extractFolderBaseName(parentPath);
  const dot = fileName.lastIndexOf('.');
  const extension = dot > 0 && dot < fileName.length - 1 ? fileName.slice(dot + 1).toLowerCase() : '';
  const stem = dot > 0 ? fileName.slice(0, dot) : fileName;
  const title = (titleOverride ?? '').trim() || stem || fileName || '本地媒体';
  return {
    id: `local_${normalizeMediaQueuePathKey(trimmed)}`,
    source: 'local',
    title,
    filePath: trimmed,
    posterId: '',
    extension,
    assetKind: inferQueueAssetKind(extension, rawAssetKind),
    folderName,
    sizeBytes: Number.isFinite(sizeBytes) && sizeBytes > 0 ? Math.round(sizeBytes) : 0,
  };
}

export function localEntryToMediaQueueItem(entry: {
  id?: string;
  filePath: string;
  fileName?: string;
  title?: string;
  folderName?: string;
  extension?: string;
  assetKind?: string;
  sizeBytes?: number;
}): MediaQueueItem {
  const base = singlePathToMediaQueueItem(
    entry.filePath,
    entry.title || entry.fileName,
    entry.assetKind,
    entry.sizeBytes ?? 0
  );
  return {
    ...base,
    id: entry.id && entry.id.trim() ? entry.id.trim() : base.id,
    extension: (entry.extension ?? '').trim().toLowerCase() || base.extension,
    folderName: (entry.folderName ?? '').trim() || base.folderName,
  };
}

export function posterToMediaQueueItem(poster: {
  id: string;
  title: string;
  filePathOrUri: string;
  extension: string;
  assetKind?: string;
  sizeBytes?: number;
}): MediaQueueItem {
  return {
    id: `poster_${poster.id}`,
    source: 'poster',
    title: poster.title || '海报墙媒体',
    filePath: poster.filePathOrUri || '',
    posterId: poster.id,
    extension: (poster.extension || '').toLowerCase(),
    assetKind: inferQueueAssetKind(poster.extension || '', poster.assetKind),
    folderName: extractFolderBaseName(extractParentFolderPath(poster.filePathOrUri || '')),
    sizeBytes: Number.isFinite(poster.sizeBytes) && (poster.sizeBytes ?? 0) > 0 ? Math.round(poster.sizeBytes!) : 0,
  };
}

export function sortMediaQueueItemsNaturally(items: readonly MediaQueueItem[]): MediaQueueItem[] {
  return [...items].sort((a, b) => {
    const folderCmp = compareNaturalQueueNames(a.folderName || '', b.folderName || '');
    if (folderCmp !== 0) return folderCmp;
    const nameCmp = compareNaturalQueueNames(a.title || a.filePath, b.title || b.filePath);
    if (nameCmp !== 0) return nameCmp;
    return compareNaturalQueueNames(a.filePath, b.filePath);
  });
}

export function mergeMediaQueueItems(
  existing: readonly MediaQueueItem[],
  incoming: readonly MediaQueueItem[]
): MediaQueueItem[] {
  const seen = new Set<string>();
  const out: MediaQueueItem[] = [];
  for (const item of [...existing, ...incoming]) {
    const key =
      item.source === 'poster' && item.posterId
        ? `poster:${item.posterId}`
        : `local:${normalizeMediaQueuePathKey(item.filePath)}`;
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(item);
    if (out.length >= MAX_SAVED_MEDIA_QUEUE_ITEMS) break;
  }
  return out;
}

export function filterMediaQueueItems(
  items: readonly MediaQueueItem[],
  filterKind: MediaQueueFilterKind = 'all',
  searchQuery = ''
): MediaQueueItem[] {
  const q = searchQuery.trim().toLowerCase();
  return items.filter((it) => {
    if (filterKind === 'audio' && it.assetKind !== 'audio') return false;
    if (filterKind === 'video' && it.assetKind !== 'video') return false;
    if (!q) return true;
    return (
      it.title.toLowerCase().includes(q) ||
      it.folderName.toLowerCase().includes(q) ||
      it.extension.toLowerCase().includes(q) ||
      it.filePath.toLowerCase().includes(q)
    );
  });
}

export function createDefaultSavedMediaQueueState(): SavedMediaQueueState {
  return {
    items: [],
    rootFolderPath: '',
    includeSubfolders: true,
    filterKind: 'all',
    updatedAt: 0,
  };
}

function sanitizeMediaQueueItem(raw: unknown): MediaQueueItem | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Partial<MediaQueueItem>;
  const source = r.source === 'poster' ? 'poster' : 'local';
  const filePath = typeof r.filePath === 'string' ? r.filePath.trim() : '';
  const posterId = typeof r.posterId === 'string' ? r.posterId.trim() : '';
  if (source === 'local' && !filePath) return null;
  if (source === 'poster' && !posterId) return null;
  const extension = typeof r.extension === 'string' ? r.extension.trim().toLowerCase() : '';
  const title =
    typeof r.title === 'string' && r.title.trim()
      ? r.title.trim().slice(0, 260)
      : extractFolderBaseName(filePath) || '媒体曲目';
  const folderName =
    typeof r.folderName === 'string' ? r.folderName.trim().slice(0, 180) : '';
  const id =
    typeof r.id === 'string' && r.id.trim()
      ? r.id.trim().slice(0, 300)
      : source === 'poster'
        ? `poster_${posterId}`
        : `local_${normalizeMediaQueuePathKey(filePath)}`;
  return {
    id,
    source,
    title,
    filePath,
    posterId,
    extension,
    assetKind: inferQueueAssetKind(extension, r.assetKind),
    folderName,
    sizeBytes:
      typeof r.sizeBytes === 'number' && Number.isFinite(r.sizeBytes) && r.sizeBytes > 0
        ? Math.round(r.sizeBytes)
        : 0,
  };
}

export function loadSavedMediaQueue(): SavedMediaQueueState {
  const defaults = createDefaultSavedMediaQueueState();
  if (typeof window === 'undefined' || !window.localStorage) return defaults;
  try {
    const raw = window.localStorage.getItem(MEDIA_PLAY_QUEUE_STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<SavedMediaQueueState>;
    if (!parsed || typeof parsed !== 'object') return defaults;
    const items: MediaQueueItem[] = [];
    if (Array.isArray(parsed.items)) {
      for (const entry of parsed.items) {
        const clean = sanitizeMediaQueueItem(entry);
        if (clean) {
          items.push(clean);
          if (items.length >= MAX_SAVED_MEDIA_QUEUE_ITEMS) break;
        }
      }
    }
    const filterKind: MediaQueueFilterKind =
      parsed.filterKind === 'audio' || parsed.filterKind === 'video' ? parsed.filterKind : 'all';
    return {
      items,
      rootFolderPath:
        typeof parsed.rootFolderPath === 'string' ? parsed.rootFolderPath.trim() : '',
      includeSubfolders:
        typeof parsed.includeSubfolders === 'boolean' ? parsed.includeSubfolders : true,
      filterKind,
      updatedAt:
        typeof parsed.updatedAt === 'number' && Number.isFinite(parsed.updatedAt)
          ? parsed.updatedAt
          : 0,
    };
  } catch {
    return defaults;
  }
}

export function saveMediaQueue(state: SavedMediaQueueState): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    const payload: SavedMediaQueueState = {
      ...state,
      items: state.items.slice(0, MAX_SAVED_MEDIA_QUEUE_ITEMS),
    };
    window.localStorage.setItem(MEDIA_PLAY_QUEUE_STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // Ignore storage quota errors
  }
}

/**
 * Builds a complete Fisher-Yates shuffled index permutation of `0..length-1`.
 * When `anchorIndex` is valid (`0 <= anchorIndex < length`), `anchorIndex` is placed first (`order[0]`)
 * and all remaining tracks are uniformly shuffled so every track in the folder plays once before reshuffling.
 */
export function buildShuffledQueueOrder(
  length: number,
  anchorIndex = -1,
  rng: () => number = Math.random
): number[] {
  const n = Math.max(0, Math.floor(length));
  if (n === 0) return [];
  if (n === 1) return [0];
  const order = Array.from({ length: n }, (_, i) => i);
  const validAnchor = anchorIndex >= 0 && anchorIndex < n;
  if (validAnchor && anchorIndex !== 0) {
    const tmp = order[0];
    order[0] = order[anchorIndex];
    order[anchorIndex] = tmp;
  }
  const startIdx = validAnchor ? 1 : 0;
  for (let i = n - 1; i > startIdx; i--) {
    const r = Math.max(0, Math.min(0.999999999, rng()));
    const j = startIdx + Math.floor(r * (i - startIdx + 1));
    const tmp = order[i];
    order[i] = order[j];
    order[j] = tmp;
  }
  return order;
}

function isValidShufflePermutation(deck: readonly number[], length: number): boolean {
  if (deck.length !== length || length <= 0) return false;
  const seen = new Uint8Array(length);
  for (let i = 0; i < length; i++) {
    const v = deck[i];
    if (!Number.isInteger(v) || v < 0 || v >= length || seen[v] === 1) {
      return false;
    }
    seen[v] = 1;
  }
  return true;
}

export interface ShuffleDeckStepResult {
  nextIndex: number | null;
  deck: number[];
  cursor: number;
}

/**
 * Steps forward (`direction = 1`) or backward (`direction = -1`) along a Fisher-Yates shuffle deck:
 * - Plays every file in the queue once before generating a fresh reshuffled cycle;
 * - Stepping backward (`-1`) returns to the real previously played track in the deck!
 */
export function stepShuffleDeck(
  deck: readonly number[],
  cursor: number,
  direction: 1 | -1,
  length: number,
  rng: () => number = Math.random,
  currentIndex = -1
): ShuffleDeckStepResult {
  const n = Math.max(0, Math.floor(length));
  if (n === 0) return { nextIndex: null, deck: [], cursor: -1 };
  if (n === 1) return { nextIndex: 0, deck: [0], cursor: 0 };

  let activeDeck: number[];
  let activeCursor: number;

  if (isValidShufflePermutation(deck, n)) {
    activeDeck = [...deck];
    if (cursor >= 0 && cursor < n && (currentIndex < 0 || activeDeck[cursor] === currentIndex)) {
      activeCursor = cursor;
    } else if (currentIndex >= 0 && currentIndex < n) {
      activeCursor = activeDeck.indexOf(currentIndex);
    } else {
      activeCursor = Math.max(0, Math.min(n - 1, cursor));
    }
  } else {
    const anchor = currentIndex >= 0 && currentIndex < n ? currentIndex : 0;
    activeDeck = buildShuffledQueueOrder(n, anchor, rng);
    activeCursor = 0;
  }

  if (direction === -1) {
    if (activeCursor > 0) {
      const prevCursor = activeCursor - 1;
      return {
        nextIndex: activeDeck[prevCursor],
        deck: activeDeck,
        cursor: prevCursor,
      };
    }
    const wrapCursor = n - 1;
    return {
      nextIndex: activeDeck[wrapCursor],
      deck: activeDeck,
      cursor: wrapCursor,
    };
  }

  if (activeCursor + 1 < n) {
    const nextCursor = activeCursor + 1;
    return {
      nextIndex: activeDeck[nextCursor],
      deck: activeDeck,
      cursor: nextCursor,
    };
  }

  // Completed full pass through all `n` tracks -> build a fresh reshuffled deck avoiding boundary repeat
  const lastPlayed = activeDeck[n - 1];
  const freshDeck = buildShuffledQueueOrder(n, -1, rng);
  if (n > 1 && freshDeck[0] === lastPlayed) {
    const swapWith = 1 + Math.floor(Math.max(0, Math.min(0.999999999, rng())) * (n - 1));
    const tmp = freshDeck[0];
    freshDeck[0] = freshDeck[swapWith];
    freshDeck[swapWith] = tmp;
  }
  return {
    nextIndex: freshDeck[0],
    deck: freshDeck,
    cursor: 0,
  };
}
