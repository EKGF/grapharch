(() => {
  // The root names the custom property its layout derives the rail from.
  const root = document.querySelector('[data-sidebar-width-property]');
  const handle = document.getElementById('sidebar-resize');
  if (!root || !handle) return;
  const property = root.dataset.sidebarWidthProperty;

  const key = 'grapharch:sidebar-width';
  const minimum = 180;
  const limit = 560;
  const maximum = () => Math.min(limit, Math.max(minimum, Math.floor(innerWidth * .38)));
  const read = name => {
    try {
      const value = localStorage.getItem(name);
      const width = Number(value);
      return value !== null && width >= minimum && width <= limit ? width : null;
    } catch {
      return null;
    }
  };
  const save = width => {
    try { localStorage.setItem(key, String(width)); }
    catch { /* Resizing still works when browser policy denies storage. */ }
  };

  const saved = read(key);
  const previous = saved === null && root.dataset.repositoryProject ? read(key + ':' + root.dataset.repositoryProject) : null;
  // Without a saved width the stylesheet's responsive default stays in force.
  let preferred = saved ?? previous;
  if (previous !== null) save(previous);

  function apply(value) {
    const width = Math.round(Math.min(maximum(), Math.max(minimum, value)));
    root.style.setProperty(property, width + 'px');
    handle.setAttribute('aria-valuenow', String(width));
    handle.setAttribute('aria-valuemax', String(maximum()));
    return width;
  }

  // Resetting returns the rail to the stylesheet's default width.
  function reset() {
    preferred = null;
    try { localStorage.removeItem(key); }
    catch { /* Nothing was saved when browser policy denies storage. */ }
    root.style.removeProperty(property);
    handle.setAttribute('aria-valuenow', String(Math.round(handle.parentElement.getBoundingClientRect().width)));
  }

  function resize(value) {
    preferred = apply(value);
    save(preferred);
  }

  if (preferred === null) {
    handle.setAttribute('aria-valuenow', String(Math.round(handle.parentElement.getBoundingClientRect().width)));
    handle.setAttribute('aria-valuemax', String(maximum()));
  } else {
    apply(preferred);
  }
  let drag = null;
  handle.addEventListener('pointerdown', event => {
    if (event.button !== 0) return;
    event.preventDefault();
    handle.focus();
    drag = {
      id: event.pointerId,
      x: event.clientX,
      width: handle.parentElement.getBoundingClientRect().width,
      moved: false,
    };
    handle.setPointerCapture(event.pointerId);
    root.dataset.sidebarResizing = 'true';
  });
  handle.addEventListener('pointermove', event => {
    if (!drag || event.pointerId !== drag.id) return;
    drag.moved ||= event.clientX !== drag.x;
    if (drag.moved) apply(drag.width + event.clientX - drag.x);
  });
  function finish(event) {
    if (!drag || event.pointerId !== drag.id) return;
    if (drag.moved) resize(Number(handle.getAttribute('aria-valuenow')));
    drag = null;
    delete root.dataset.sidebarResizing;
    if (handle.hasPointerCapture(event.pointerId)) handle.releasePointerCapture(event.pointerId);
  }
  handle.addEventListener('pointerup', finish);
  handle.addEventListener('pointercancel', finish);
  handle.addEventListener('lostpointercapture', finish);
  handle.addEventListener('dblclick', reset);
  handle.addEventListener('keydown', event => {
    const width = Number(handle.getAttribute('aria-valuenow'));
    const step = event.shiftKey ? 40 : 16;
    const widths = {
      ArrowLeft: width - step, ArrowRight: width + step,
      Home: minimum, End: maximum(),
    };
    if (event.key === 'Enter') { event.preventDefault(); reset(); return; }
    if (!Object.hasOwn(widths, event.key)) return;
    event.preventDefault();
    resize(widths[event.key]);
  });
  addEventListener('resize', () => { if (preferred !== null) apply(preferred); });
  function refreshPreference() {
    if (drag) return;
    preferred = read(key) ?? preferred;
    if (preferred !== null) apply(preferred);
  }
  addEventListener('pageshow', event => {
    if (event.persisted) refreshPreference();
  });
  addEventListener('storage', event => {
    if (event.key === key) refreshPreference();
  });
})();
