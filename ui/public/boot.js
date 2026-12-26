/* Synchronous pre-paint boot initializer for PinShot Desktop (CSP script-src 'self' compliant). */
(function () {
  var view = 'main';
  try {
    view = new URLSearchParams(window.location.search).get('view') || 'main';
  } catch (_e) {
    view = 'main';
  }

  var root = document.documentElement;
  var savedTheme = 'system';
  try {
    var stored = localStorage.getItem('pinshot.theme.v1');
    if (stored === 'light' || stored === 'dark' || stored === 'system') {
      savedTheme = stored;
    }
  } catch (_e) {
    savedTheme = 'system';
  }

  var effectiveTheme = savedTheme;
  if (effectiveTheme === 'system') {
    var prefersDark =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-color-scheme: dark)').matches;
    effectiveTheme = prefersDark ? 'dark' : 'light';
  }

  if (view === 'overlay' || view === 'pin' || view === 'recording-border') {
    root.classList.add('ps-boot-transparent');
  } else if (
    view === 'recorder' ||
    view === 'gif' ||
    view === 'video' ||
    view === 'scroll' ||
    view === 'sop' ||
    view === 'teleprompter' ||
    view === 'camera-bubble' ||
    view === 'toast'
  ) {
    root.classList.add('ps-boot-dark');
    root.setAttribute('data-theme', 'dark');
  } else {
    root.classList.add('ps-boot-surface');
    if (view === 'main') {
      root.classList.add('ps-boot-main');
    }
    root.setAttribute('data-theme', effectiveTheme);
  }

  try {
    var savedLocale = localStorage.getItem('pinshot.locale.v1');
    if (savedLocale === 'ar') {
      root.dir = 'rtl';
    }
  } catch (_e) {
    // Ignore storage errors
  }
})();
