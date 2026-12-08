(() => {
  if (window.grapharchContentBlocks) return;
  window.grapharchContentBlocks = true;
  function initialize() {
    const group = document.querySelector('.ga-tabs');
    if (!group) return;
    const panels = Array.from(group.children).filter(panel => panel.classList.contains('ga-tab'));
    const root = document.querySelector('meta[name="grapharch-tab-base"]');
    const base = root && new URL(root.content, location.href);
    const linked = document.body.hasAttribute('data-link-content-tabs');
    const target = document.querySelector('meta[name="grapharch-target"]')?.content;
    const key = 'grapharch:content-tabs:' + target;
    const slugs = panels.map(panel => panel.dataset.slug);

    function remembered() {
      if (!linked) return -1;
      try {
        const label = localStorage.getItem(key + ':label');
        return panels.findIndex(panel => panel.dataset.title === label);
      } catch { return -1; }
    }

    function hashName() {
      try { return decodeURIComponent(location.hash.slice(1)); } catch { return ''; }
    }

    function hashPanel() {
      const fragment = hashName();
      if (!fragment) return -1;
      const heading = document.getElementById(fragment);
      const match = panels.findIndex(panel => panel.contains(heading));
      return match === -1 ? panels.findIndex(panel => panel.dataset.slug === fragment || panel.dataset.tabAnchor === fragment) : match;
    }

    function tabURL(index) {
      const url = new URL(slugs[index] + '/', base);
      url.search = location.search;
      return url;
    }

    const routeIndex = base && root.content === '../'
      ? slugs.indexOf(location.pathname.replace(/\/(?:index\.html)?$/, '').split('/').pop())
      : -1;
    const fromHash = hashPanel();
    const saved = remembered();
    const selected = fromHash >= 0 ? fromHash : routeIndex >= 0 ? routeIndex : Math.max(0, saved);
    const tabHash = index => {
      const hash = hashName();
      return hash && (hash === slugs[index] || hash === panels[index].dataset.tabAnchor);
    };
    if (base && selected !== routeIndex) {
      const url = tabURL(selected);
      if (!tabHash(selected)) url.hash = location.hash;
      location.replace(url);
      return;
    }
    if (base && tabHash(selected)) history.replaceState(history.state, '', tabURL(selected));

    const list = document.createElement('div');
    list.className = 'ga-tab-list';
    list.setAttribute('role', 'tablist');
    list.setAttribute('aria-label', 'Content views');
    const tabs = panels.map((panel, index) => {
      const tab = document.createElement(base ? 'a' : 'button');
      if (base) tab.href = tabURL(index);
      else tab.type = 'button';
      tab.id = `ga-content-${index}-tab`;
      tab.textContent = panel.dataset.title;
      tab.setAttribute('role', 'tab');
      tab.setAttribute('aria-controls', `ga-content-${index}-panel`);
      panel.id = `ga-content-${index}-panel`;
      panel.setAttribute('role', 'tabpanel');
      panel.setAttribute('aria-labelledby', tab.id);
      panel.tabIndex = 0;
      panel.querySelector(':scope > .ga-tab-title').hidden = true;
      tab.addEventListener('click', () => {
        if (linked) {
          try { localStorage.setItem(key + ':label', panel.dataset.title); } catch {}
        }
        if (!base) select(index);
      });
      tab.addEventListener('keydown', event => {
        if (event.key === ' ' && base) {
          event.preventDefault();
          tab.click();
          return;
        }
        const next = event.key === 'ArrowRight' ? (index + 1) % tabs.length
          : event.key === 'ArrowLeft' ? (index + tabs.length - 1) % tabs.length
          : event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : null;
        if (next !== null) { event.preventDefault(); tabs[next].focus(); }
      });
      list.append(tab);
      return tab;
    });

    function select(index) {
      panels.forEach((panel, i) => {
        panel.hidden = i !== index;
        tabs[i].setAttribute('aria-selected', String(i === index));
        tabs[i].tabIndex = i === index ? 0 : -1;
      });
    }

    group.prepend(list);
    select(selected);
    window.addEventListener('hashchange', () => {
      const index = hashPanel();
      if (index < 0 || (index === selected && !tabHash(index))) return;
      if (!base) { select(index); return; }
      if (index === selected) { history.replaceState(history.state, '', tabURL(index)); return; }
      const url = tabURL(index);
      if (!tabHash(index)) url.hash = location.hash;
      location.replace(url);
    });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initialize);
  else initialize();
})();
