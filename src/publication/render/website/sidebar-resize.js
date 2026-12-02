(() => {
  const root = document.querySelector('[data-repository-project]');
  const handle = document.getElementById('sidebar-resize');
  if (!root || !handle) return;

  const key = 'grapharch:sidebar-width';
  const defaultWidth = 240;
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
  const previous = saved === null ? read(key + ':' + root.dataset.repositoryProject) : null;
  let preferred = saved ?? previous ?? defaultWidth;
  if (previous !== null) save(previous);

  function apply(value) {
    const width = Math.round(Math.min(maximum(), Math.max(minimum, value)));
    root.style.setProperty('--sidebar-width', width + 'px');
    handle.setAttribute('aria-valuenow', String(width));
    handle.setAttribute('aria-valuemax', String(maximum()));
    return width;
  }

  function resize(value) {
    preferred = apply(value);
    save(preferred);
  }

  apply(preferred);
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
  handle.addEventListener('dblclick', () => resize(defaultWidth));
  handle.addEventListener('keydown', event => {
    const width = Number(handle.getAttribute('aria-valuenow'));
    const step = event.shiftKey ? 40 : 16;
    const widths = {
      ArrowLeft: width - step, ArrowRight: width + step,
      Home: minimum, End: maximum(), Enter: defaultWidth,
    };
    if (!Object.hasOwn(widths, event.key)) return;
    event.preventDefault();
    resize(widths[event.key]);
  });
  addEventListener('resize', () => apply(preferred));
  function refreshPreference() {
    if (drag) return;
    preferred = read(key) ?? preferred;
    apply(preferred);
  }
  addEventListener('pageshow', event => {
    if (event.persisted) refreshPreference();
  });
  addEventListener('storage', event => {
    if (event.key === key) refreshPreference();
  });
})();
