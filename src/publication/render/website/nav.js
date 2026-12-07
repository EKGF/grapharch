(() => {
  "use strict";
  const sidebar = document.querySelector('.site-navigation');
  // Project landing pages intentionally have no documentation rail.
  if (!sidebar) return;
  const navigation = sidebar.querySelector('nav');
  // A chapter landing page can have a rail without a navigation tree.
  if (!navigation) return;
  const browse = sidebar.querySelector(':scope > details');
  const branches = [...navigation.querySelectorAll('details[data-id]')];
  const key = 'grapharch:navigation:v1:' + JSON.stringify([sidebar.dataset.project, sidebar.dataset.target]);
  const breakpoint = matchMedia('(max-width:760px)');
  const mobile = () => breakpoint.matches;
  let mobileOpen = !sidebar.closest('.gallery-layout');
  const restore = () => {
    const saved = JSON.parse(sessionStorage.getItem(key));
    if (saved === null) return;
    mobileOpen = saved.mobileOpen;
    for (const branch of branches) {
      if (Object.hasOwn(saved.branches, branch.dataset.id)) branch.open = saved.branches[branch.dataset.id];
    }
    if (browse) browse.open = !mobile() || mobileOpen;
    sidebar.scrollTop = saved.desktopScroll;
    navigation.scrollTop = saved.mobileScroll;
  };
  restore();
  if (browse) browse.open = !mobile() || mobileOpen;
  const save = () => {
    if (browse && mobile()) mobileOpen = browse.open;
    sessionStorage.setItem(key, JSON.stringify({
      branches: Object.fromEntries(branches.map(branch => [branch.dataset.id, branch.open])),
      mobileOpen,
      desktopScroll: sidebar.scrollTop,
      mobileScroll: navigation.scrollTop,
    }));
  };
  // Snapshot every branch, including closed ones, before the next page replaces
  // this document. Identity follows the graph subject, not a label or route.
  for (const branch of branches) branch.addEventListener('toggle', save);
  browse?.addEventListener('toggle', save);
  breakpoint.addEventListener('change', () => { if (browse) browse.open = !mobile() || mobileOpen; });
  sidebar.addEventListener('scroll', save, { passive: true });
  navigation.addEventListener('scroll', save, { passive: true });
  navigation.addEventListener('click', event => {
    if (event.target.closest('a')) save();
  });
  addEventListener('pagehide', save);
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
  // A ga:Umbrella header: one drawer on narrow screens, and a project switcher
  // that closes on Escape or a click elsewhere.
  const header = document.querySelector('.umbrella-header');
  if (!header) return;
  const toggle = header.querySelector('.header-drawer-toggle');
  const projects = header.querySelector('.umbrella-projects');
  const narrow = matchMedia('(max-width:1024px)');
  const setDrawer = open => {
    if (open) header.dataset.drawer = 'open';
    else delete header.dataset.drawer;
    toggle.setAttribute('aria-expanded', String(open));
    toggle.setAttribute('aria-label', open ? 'Close navigation' : 'Open navigation');
    if (open && projects) projects.open = false;
  };
  toggle.addEventListener('click', () => setDrawer(header.dataset.drawer !== 'open'));
  projects?.querySelector('summary')?.addEventListener('click', () => {
    if (header.dataset.drawer === 'open') setDrawer(false);
  });
  narrow.addEventListener('change', () => { if (!narrow.matches) setDrawer(false); });
  addEventListener('keydown', event => {
    if (event.key !== 'Escape') return;
    if (projects?.open) { projects.open = false; projects.querySelector('summary').focus(); }
    else if (header.dataset.drawer === 'open') { setDrawer(false); toggle.focus(); }
  });
  addEventListener('click', event => {
    if (projects?.open && !projects.contains(event.target)) projects.open = false;
  });
})();
