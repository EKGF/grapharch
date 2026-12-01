// Run against a built zero-configuration site served at BASE, for example the
// code-and-data site-sections fixture (grapharch build --offline --output OUT
// .; serve OUT/site) or a dotenvage or DPROD build. Pass the routes of one
// Documentation, Code and Data page that exist in the site.
//
// Every section sidebar renders through the one shared sidebar tree:
// - heading and first-level item text align with the header logo text and
//   the footer title, within 0.5px, at desktop width; at phone width the
//   sideways-scrolling list starts on that line;
// - the current-page pill extends left of the text;
// - section sidebars have no heading repeating the section name; their
//   subsections are the headings.
async (page) => {
  const base = 'http://127.0.0.1:8834/';
  const routes = {Documentation: 'docs/guide/', Code: 'code/rust/harbour/library/modules/harbour/', Data: 'data/datasets/data/elements.ttl/'};
  const sections = {};
  for (const width of [1440, 390]) {
    await page.setViewportSize({width, height: 1000});
    for (const [name, route] of Object.entries(routes)) {
      await page.goto(base + route);
      const found = await page.evaluate(() => {
        const textLeft = element => {
          const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
          let text = walker.nextNode();
          while (text && !text.textContent.trim()) text = walker.nextNode();
          const range = document.createRange();
          range.selectNodeContents(text);
          return range.getBoundingClientRect().left;
        };
        const visible = element => element && element.getClientRects().length > 0 &&
          getComputedStyle(element).display !== 'none' && getComputedStyle(element).visibility !== 'hidden';
        const sidebar = document.querySelector('.repository-sidebar');
        const logo = document.querySelector('.repository-topbar .repository-wordmark');
        const footer = document.querySelector('.repository-footer .repository-wordmark');
        const headings = [...sidebar.querySelectorAll('.repository-eyebrow')].filter(visible);
        const items = [...sidebar.querySelectorAll('nav > ul > li > a, nav > ul > li > details > summary > a')].filter(visible);
        const current = sidebar.querySelector('nav a[aria-current="page"]');
        const tab = document.querySelector('.repository-tabs a[aria-current]');
        return {
          logo: textLeft(logo),
          footer: visible(footer) ? textLeft(footer) : null,
          headings: headings.map(h => ({text: h.textContent.trim(), left: textLeft(h)})),
          items: items.slice(0, 4).map(a => ({text: a.textContent.trim(), left: textLeft(a), size: getComputedStyle(a).fontSize})),
          pill: current && visible(current) ? {box: current.getBoundingClientRect().left, text: textLeft(current), background: getComputedStyle(current).backgroundColor} : null,
          tab: tab && tab.textContent.trim(),
        };
      });
      sections[`${name}@${width}`] = found;
      const near = (a, b) => Math.abs(a - b) <= 0.5;
      for (const heading of found.headings) {
        if (!near(heading.left, found.logo)) throw new Error(`${name}@${width}: heading ${heading.text} at ${heading.left}, logo at ${found.logo}`);
        if (name !== 'Documentation' && heading.text.toLowerCase() === found.tab.toLowerCase())
          throw new Error(`${name}@${width}: sidebar heading repeats the section name ${heading.text}`);
      }
      // At phone width the list scrolls sideways, so only its first item
      // starts at the grid line.
      for (const item of width === 1440 ? found.items : found.items.slice(0, 1))
        if (!near(item.left, found.logo)) throw new Error(`${name}@${width}: item ${item.text} at ${item.left}, logo at ${found.logo}`);
      if (found.footer !== null && !near(found.footer, found.logo))
        throw new Error(`${name}@${width}: footer title at ${found.footer}, logo at ${found.logo}`);
      if (width === 1440) {
        if (!found.pill) throw new Error(`${name}: no current-page pill`);
        if (!(found.pill.box < found.pill.text - 4)) throw new Error(`${name}: pill does not extend left of its text`);
      }
    }
  }
  const sizes = new Set(Object.entries(sections).filter(([k]) => k.endsWith('@1440')).flatMap(([, s]) => s.items.map(i => i.size)));
  if (sizes.size !== 1) throw new Error(`item font sizes differ: ${[...sizes]}`);
  return sections;
}
