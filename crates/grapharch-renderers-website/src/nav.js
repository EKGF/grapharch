(() => {
  "use strict";
  const sidebar = document.querySelector('.site-navigation');
  // Project landing pages intentionally have no documentation rail.
  if (!sidebar) return;
  const navigation = sidebar.querySelector('nav');
  // A chapter landing page can have a rail without a navigation tree.
  if (!navigation) return;
  const browse = sidebar.querySelector(':scope > details');
  const scope = [sidebar.dataset.project, sidebar.dataset.target];
  const key = 'grapharch:navigation:v1:' + JSON.stringify(scope);
  // Titled groups are branches too, each with a tree of its own.
  const branches = [...sidebar.querySelectorAll('details[data-id]')].map(branch => ({
    branch,
    key: 'grapharch:navigation-branch:v1:' + JSON.stringify([...scope, branch.dataset.id]),
    observedOpen: branch.open,
  }));
  let printing = false;
  const saveBranch = state => {
    if (printing) return;
    if (state.branch.open === state.observedOpen) return;
    localStorage.setItem(state.key, String(state.branch.open));
    state.observedOpen = state.branch.open;
  };
  const breakpoint = matchMedia('(max-width:760px)');
  const mobile = () => breakpoint.matches;
  let mobileOpen = !sidebar.closest('.gallery-layout');
  const restore = () => {
    for (const state of branches) {
      const saved = localStorage.getItem(state.key);
      // The group of the current page always shows it, and so does a group
      // whose heading the layout hides.
      const containsCurrent = state.branch.classList.contains('sidebar-group') &&
        state.branch.querySelector('[aria-current]') !== null;
      const headingHidden = state.branch.classList.contains('sidebar-group') &&
        state.branch.querySelector(':scope > summary').getClientRects().length === 0;
      if (saved !== null && !containsCurrent && !headingHidden) state.branch.open = saved === 'true';
      state.observedOpen = state.branch.open;
    }
    const saved = JSON.parse(sessionStorage.getItem(key));
    if (saved === null) return;
    mobileOpen = saved.mobileOpen;
    if (browse) browse.open = !mobile() || mobileOpen;
    navigation.scrollTop = saved.mobileScroll;
  };
  restore();
  if (browse) browse.open = !mobile() || mobileOpen;
  const save = () => {
    if (browse && mobile()) mobileOpen = browse.open;
    sessionStorage.setItem(key, JSON.stringify({
      mobileOpen,
      mobileScroll: navigation.scrollTop,
    }));
  };
  // Each tab writes only the branches changed in that tab.
  for (const state of branches) state.branch.addEventListener('toggle', () => saveBranch(state));
  browse?.addEventListener('toggle', save);
  breakpoint.addEventListener('change', () => { if (browse) browse.open = !mobile() || mobileOpen; });
  navigation.addEventListener('scroll', save, { passive: true });
  navigation.addEventListener('click', event => {
    if (event.target.closest('a')) save();
  });
  addEventListener('pagehide', () => {
    // A pending native toggle event may not run before the document is hidden.
    branches.forEach(saveBranch);
    save();
  });
  // Print shows every group expanded, without changing the reader's choice.
  addEventListener('beforeprint', () => {
    printing = true;
    for (const state of branches) {
      state.printOpen = state.branch.open;
      state.branch.open = true;
    }
  });
  addEventListener('afterprint', () => {
    for (const state of branches) state.branch.open = state.printOpen;
    setTimeout(() => { printing = false; });
  });
  addEventListener('pageshow', event => { if (event.persisted) restore(); });
  save();
})();

(() => {
  const menu = document.querySelector('.community-menu');
  if (!menu) return;
  const compact = matchMedia('(max-width:1150px)');
  const resize = () => { menu.open = !compact.matches; };
  resize();
  compact.addEventListener('change', resize);
  menu.addEventListener('keydown', event => {
    if (event.key === 'Escape' && compact.matches) {
      menu.open = false;
      menu.querySelector('summary').focus();
    }
  });
})();

(() => {
  // Chapters scroll sideways when they do not fit; keep the current
  // section in view and fade the trailing edge while more sections follow.
  const tabs = document.querySelector('.documentation-product-row .primary-navigation');
  if (!tabs) return;
  const update = () => {
    const more = tabs.scrollWidth - tabs.clientWidth - tabs.scrollLeft > 1;
    if (more) tabs.dataset.overflow = 'more';
    else delete tabs.dataset.overflow;
  };
  const active = tabs.querySelector('.active-section');
  if (active && tabs.scrollWidth > tabs.clientWidth) {
    const left = active.offsetLeft - tabs.offsetLeft;
    const right = left + active.offsetWidth;
    if (left < tabs.scrollLeft || right > tabs.scrollLeft + tabs.clientWidth) {
      tabs.scrollLeft = Math.max(0, right - tabs.clientWidth + 16);
    }
  }
  update();
  tabs.addEventListener('scroll', update, { passive: true });
  addEventListener('resize', update, { passive: true });
})();
(()=>{const units=[["year",31536e6],["month",2592e6],["week",6048e5],["day",864e5],["hour",36e5],["minute",6e4]];let format;try{format=new Intl.RelativeTimeFormat(document.documentElement.lang||"en",{numeric:"auto"})}catch{return}for(const time of document.querySelectorAll("time[data-relative-time]")){const at=Date.parse(time.dateTime);if(Number.isNaN(at))continue;const elapsed=at-Date.now();const [unit,size]=units.find(([,size])=>Math.abs(elapsed)>=size)||units[units.length-1];time.textContent=format.format(Math.trunc(elapsed/size),unit)}})();
(()=>{if(!document.body.classList.contains("ekgf-documentation")||!matchMedia("(max-width:959px)").matches)return;for(const details of document.querySelectorAll(".site-navigation>details"))details.open=false})();
(() => {
  // A ga:Umbrella header: one drawer on narrow screens.
  const header = document.querySelector('.umbrella-header');
  if (!header) return;
  const toggle = header.querySelector('.header-drawer-toggle');
  const families = header.querySelector('.family-menu');
  // The menu in the strip is part of the drawer; one beside the title is not.
  const inStrip = Boolean(families?.closest('.umbrella-bar'));
  const narrow = matchMedia('(max-width:1024px)');
  const setDrawer = open => {
    if (open) header.dataset.drawer = 'open';
    else delete header.dataset.drawer;
    toggle.setAttribute('aria-expanded', String(open));
    toggle.setAttribute('aria-label', open ? 'Close navigation' : 'Open navigation');
    if (open || inStrip) families?.removeAttribute('open');
  };
  toggle.addEventListener('click', () => setDrawer(header.dataset.drawer !== 'open'));
  families?.addEventListener('toggle', () => {
    if (families.open && !inStrip) setDrawer(false);
  });
  narrow.addEventListener('change', () => { if (!narrow.matches) setDrawer(false); });
  addEventListener('keydown', event => {
    // The first Escape closes the menu of families in the drawer.
    if (event.key === 'Escape' && header.dataset.drawer === 'open' && !families?.open) { setDrawer(false); toggle.focus(); }
  });
})();
(() => {
  // The menu of repository families opens without a script; Escape, a click
  // elsewhere or leaving it with the keyboard closes it.
  const menu = document.querySelector('.family-menu');
  if (!menu) return;
  const summary = menu.querySelector(':scope > summary');
  addEventListener('keydown', event => {
    if (event.key !== 'Escape' || !menu.open) return;
    menu.open = false;
    summary.focus();
  });
  addEventListener('click', event => {
    // A family in the row of the organization shows its part of the menu.
    const link = event.target.closest?.('.umbrella-links a[href^="#repository-family-"]');
    const family = link && document.getElementById(link.hash.slice(1));
    if (family) {
      event.preventDefault();
      families.forEach(other => { other.open = other === family; });
      menu.open = true;
      family.querySelector('summary').focus({ preventScroll: true });
      return;
    }
    if (menu.open && !menu.contains(event.target)) menu.open = false;
  });
  menu.addEventListener('focusout', event => {
    if (event.relatedTarget && !menu.contains(event.relatedTarget)) menu.open = false;
  });
  // On a narrow screen the repositories are beneath their family, so the menu
  // starts with the list of families, all closed. A wide one shows a family.
  // In the two-level header the menu is in the drawer, which starts at a
  // greater width.
  const stacked = matchMedia(menu.closest('.umbrella-header .umbrella-bar') ? '(max-width:1024px)' : '(max-width:760px)');
  const families = [...menu.querySelectorAll('li > details')];
  const start = () => {
    if (stacked.matches) families.forEach(family => { family.open = false; });
    else if (!families.some(family => family.open)) {
      const own = families.find(family => family.querySelector('a[aria-current]'));
      (own ?? families[0]).open = true;
    }
  };
  // Before it opens, so that nothing moves in sight.
  summary.addEventListener('click', () => { if (!menu.open) start(); });
  stacked.addEventListener('change', start);
  menu.addEventListener('toggle', event => {
    if (event.target !== menu || !menu.open) return;
    if (stacked.matches) menu.querySelector('.family-menu-panel').scrollTop = 0;
    else menu.querySelector('details[open] a[aria-current]')?.scrollIntoView({ block: 'nearest' });
  });
})();
(() => {
  // The terms of a large file are on pages beneath the page of the file, which
  // lists them with their anchors. An address on the file's page leads on to
  // the term; one on a page that no longer has the term leads back to the list.
  const beneath = /terms-\d+\/(index\.html)?$/;
  const follow = () => {
    let anchor;
    try { anchor = decodeURIComponent(location.hash.slice(1)); } catch { return; }
    if (!anchor) return;
    const place = document.getElementById(anchor);
    if (beneath.test(location.pathname)) {
      if (!place) location.replace(`${location.pathname.replace(beneath, '')}${location.hash}`);
      return;
    }
    const target = link => {
      const url = new URL(link.href);
      return url.origin === location.origin && beneath.test(url.pathname) ? url : null;
    };
    if (place) {
      const link = place.closest('li')?.querySelector('a[href]');
      const url = link && target(link);
      if (!url) return;
      url.hash = location.hash;
      location.replace(url);
    } else {
      // The address of the term's heading, which links use.
      const url = [...document.querySelectorAll('main li a[href*="terms-"]')].map(target)
        .find(url => url && decodeURIComponent(url.hash.slice(1)) === anchor);
      if (url) location.replace(url);
    }
  };
  follow();
  addEventListener('hashchange', follow);
})();
