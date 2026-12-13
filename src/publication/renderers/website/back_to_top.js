(() => {
  "use strict";
  // Shown once the reader has scrolled a screen down; it scrolls back to the
  // page top and moves focus to the main content. Reduced motion jumps.
  const button = document.querySelector('button.back-to-top');
  if (!button) return;
  const main = document.getElementById('main-content');
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const update = () => { button.hidden = scrollY < innerHeight; };
  addEventListener('scroll', update, { passive: true });
  addEventListener('resize', update);
  update();
  button.addEventListener('click', () => {
    scrollTo({ top: 0, behavior: reduced.matches ? 'auto' : 'smooth' });
    if (main) main.focus({ preventScroll: true });
  });
})();
