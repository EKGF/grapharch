(() => {
  let savedWidth;
  try {
    savedWidth = Number(localStorage.getItem('grapharch:sidebar-width'));
  } catch {
    return;
  }
  if (!(savedWidth >= 180 && savedWidth <= 560)) return;

  const maxWidth = Math.min(560, Math.max(180, Math.floor(innerWidth * 0.38)));
  const width = Math.min(savedWidth, maxWidth);
  document.documentElement.style.setProperty('--sidebar-width-preference', width + 'px');
})();
