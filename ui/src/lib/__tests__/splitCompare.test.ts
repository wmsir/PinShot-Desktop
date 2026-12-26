import { describe, expect, it } from 'vitest';
import {
  clampCompareZoom,
  clampCurtainPercent,
  computeCompareFitScale,
  computeRgbaPixelDiff,
  createDefaultGifPlaybackState,
  isGifMediaPath,
  isVideoMediaPath,
  parseSplitCompareMediaSlot,
  parseSplitDockMediaMarker,
  replayGifPlaybackState,
  resolveGifDisplaySrc,
  syncCompareGifStates,
  toggleGifPlaybackState,
} from '../splitCompare';

describe('splitCompare utilities', () => {
  it('parses Split Dock and Split Compare animated .gif & video markers accurately', () => {
    expect(isGifMediaPath('C:\\Captures\\demo.GIF')).toBe(true);
    expect(isGifMediaPath('/tmp/anim.gif')).toBe(true);
    expect(isGifMediaPath('/tmp/clip.mp4')).toBe(false);
    expect(isVideoMediaPath('/tmp/clip.webm')).toBe(true);

    expect(
      parseSplitDockMediaMarker('image', 'pinshot-media::med_123::C:\\Captures\\loop.gif')
    ).toEqual({
      kind: 'gif',
      mediaId: 'med_123',
      filePath: 'C:\\Captures\\loop.gif',
    });
    expect(
      parseSplitDockMediaMarker('image', 'pinshot-media::med_456::/Users/me/rec.mp4')
    ).toEqual({
      kind: 'video',
      mediaId: 'med_456',
      filePath: '/Users/me/rec.mp4',
    });
    expect(parseSplitDockMediaMarker('text', 'pinshot-media::med_123::a.gif')).toBeNull();

    expect(
      parseSplitCompareMediaSlot({ sourceKind: 'gif:med_77:/tmp/a.gif', label: 'a.gif' })
    ).toEqual({
      kind: 'gif',
      mediaId: 'med_77',
      filePath: '/tmp/a.gif',
    });
    expect(
      parseSplitCompareMediaSlot({ sourceKind: 'video:med_88:/tmp/b.GIF', label: 'b.GIF' })
    ).toEqual({
      kind: 'gif',
      mediaId: 'med_88',
      filePath: '/tmp/b.GIF',
    });
    expect(
      parseSplitCompareMediaSlot({ sourceKind: 'video:med_99:/tmp/c.mov', label: 'c.mov' })
    ).toEqual({
      kind: 'video',
      mediaId: 'med_99',
      filePath: '/tmp/c.mov',
    });
  });

  it('manages Split Dock & Split Compare GIF play/pause freeze, replay nonce & dual-slot sync', () => {
    const animUrl = 'http://pinshot.localhost/media/med_123';
    const staticUrl = 'http://pinshot.localhost/frame/frm_cover_1';

    const init = createDefaultGifPlaybackState();
    expect(init).toEqual({ playing: true, replayNonce: 0 });
    expect(resolveGifDisplaySrc(animUrl, staticUrl, init)).toBe(animUrl);

    const paused = toggleGifPlaybackState(init);
    expect(paused.playing).toBe(false);
    expect(resolveGifDisplaySrc(animUrl, staticUrl, paused)).toBe(staticUrl);

    const resumed = toggleGifPlaybackState(paused);
    expect(resumed.playing).toBe(true);
    expect(resumed.replayNonce).toBe(1);
    expect(resolveGifDisplaySrc(animUrl, staticUrl, resumed)).toBe(`${animUrl}?replay=1`);

    const replayed = replayGifPlaybackState(resumed);
    expect(replayed).toEqual({ playing: true, replayNonce: 2 });
    expect(resolveGifDisplaySrc(`${animUrl}?token=abc`, staticUrl, replayed)).toBe(
      `${animUrl}?token=abc&replay=2`
    );

    // Dual-slot sync: when A is playing and B is paused, toggle brings both into synchronized play
    const syncedPlay = syncCompareGifStates(
      { playing: true, replayNonce: 1 },
      { playing: false, replayNonce: 0 },
      'toggle'
    );
    expect(syncedPlay.left.playing).toBe(true);
    expect(syncedPlay.right.playing).toBe(true);
    expect(syncedPlay.right.replayNonce).toBe(1);

    // Toggle again when both are playing pauses both simultaneously
    const syncedPause = syncCompareGifStates(syncedPlay.left, syncedPlay.right, 'toggle');
    expect(syncedPause.left.playing).toBe(false);
    expect(syncedPause.right.playing).toBe(false);

    // Replay restarts both slots together
    const syncedReplay = syncCompareGifStates(syncedPause.left, syncedPause.right, 'replay');
    expect(syncedReplay.left.playing).toBe(true);
    expect(syncedReplay.right.playing).toBe(true);
    expect(syncedReplay.left.replayNonce).toBeGreaterThan(syncedPause.left.replayNonce);
    expect(syncedReplay.right.replayNonce).toBeGreaterThan(syncedPause.right.replayNonce);
  });

  it('clamps curtain percentages and zoom safely', () => {
    expect(clampCurtainPercent(-12)).toBe(0);
    expect(clampCurtainPercent(145)).toBe(100);
    expect(clampCurtainPercent(37.456)).toBe(37.46);
    expect(clampCurtainPercent(Number.NaN)).toBe(50);

    expect(clampCompareZoom(0.01)).toBe(0.25);
    expect(clampCompareZoom(20)).toBe(8);
    expect(clampCompareZoom(1.5)).toBe(1.5);
  });

  it('computes fit scale without upscaling small screenshots above 100%', () => {
    expect(computeCompareFitScale(400, 300, 1200, 800)).toBe(1);
    expect(computeCompareFitScale(2000, 1000, 1032, 600, 32)).toBe(0.5);
  });

  it('highlights pixel mismatches while honoring anti-aliasing tolerance', () => {
    // 2x1 RGBA buffers: pixel 0 differs by 4 (within tol=12), pixel 1 differs by 180 (mismatch!)
    const a = new Uint8ClampedArray([
      100, 100, 100, 255,
      20, 20, 20, 255,
    ]);
    const b = new Uint8ClampedArray([
      104, 100, 98, 255,
      200, 20, 20, 255,
    ]);

    const res = computeRgbaPixelDiff(a, b, 2, 1, 12);
    expect(res.totalPixels).toBe(2);
    expect(res.diffPixels).toBe(1);
    expect(res.diffRatioPercent).toBe(50);
    // Pixel 0 dimmed grayscale (R === G === B)
    expect(res.output[0]).toBe(res.output[1]);
    expect(res.output[1]).toBe(res.output[2]);
    // Pixel 1 highlighted vivid crimson (R >> G)
    expect(res.output[4]).toBeGreaterThan(200);
    expect(res.output[5]).toBeLessThan(80);

    // Identical buffers produce 0% diff
    const zero = computeRgbaPixelDiff(a, a, 2, 1, 0);
    expect(zero.diffPixels).toBe(0);
    expect(zero.diffRatioPercent).toBe(0);
  });
});
