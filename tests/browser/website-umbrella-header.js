async (page) => {
  // Acceptance for the two-level ga:Umbrella header on a documentation page
  // with a sidebar (for example usage/getting-started/ of the GraphArch site).
  // Two invisible lines run through header, page and footer at every desktop
  // width: line A where the rail's text starts, line B where content starts.
  const check = (value, message) => { if (!value) throw new Error(message); };
  const start = page.url();
  const home = new URL('../../', start).href;
  const textStart = selector => page.evaluate(selector => {
    const element = document.querySelector(selector);
    if (!element) return null;
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT, {
      acceptNode: node => node.textContent.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
    });
    const text = walker.nextNode();
    if (!text) return null;
    const range = document.createRange();
    const offset = text.textContent.search(/\S/);
    range.setStart(text, offset);
    range.setEnd(text, offset + 1);
    return Math.round(range.getBoundingClientRect().left * 10) / 10;
  }, selector);
  const lines = async () => ({
    a: {
      wordmark: await textStart('.umbrella-bar .brand-identity span'),
      title: await textStart('.site-bar .site-title'),
      sidebar: await textStart('.site-navigation nav a'),
      footer: await textStart('.site-footer-inner'),
    },
    b: {
      umbrellaLink: await textStart('.umbrella-links a'),
      tab: await textStart('.site-bar .primary-navigation a'),
      content: await textStart('main .breadcrumbs, main article h1'),
    },
  });
  const aligned = (group, label) => {
    const values = Object.entries(group).filter(([, value]) => value !== null);
    const first = values[0][1];
    for (const [name, value] of values) check(Math.abs(value - first) <= 1, `${label}: ${name} at ${value}, expected ${first}: ${JSON.stringify(group)}`);
  };
  const results = [];
  await page.evaluate(() => { document.documentElement.dataset.colorScheme = 'light'; });
  for (const width of [1100, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    for (const [kind, url] of [['sidebar', start], ['landing', home]]) {
      await page.goto(url);
      const measured = await lines();
      if (kind === 'sidebar') check(measured.a.sidebar !== null && measured.a.footer !== null, `Missing sidebar or footer text at ${width}`);
      aligned(measured.a, `line A, ${kind}, ${width}px`);
      aligned(measured.b, `line B, ${kind}, ${width}px`);
      check(!await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), `Page overflow at ${width}`);
      results.push({ width, kind, ...measured });
    }
  }
  // The project switcher marks the current project and closes on Escape.
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(start);
  const switcher = page.locator('.umbrella-projects');
  await switcher.locator('summary').click();
  check(await switcher.locator('a[aria-current]').count() === 1, 'Exactly one current project');
  await page.keyboard.press('Escape');
  check(!await switcher.evaluate(node => node.open), 'Escape closes the project switcher');
  // Narrow screens fold the sections and the strip into one drawer.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(start);
  const toggle = page.locator('.header-drawer-toggle');
  check(!await page.locator('.umbrella-bar').isVisible(), 'Strip starts folded on narrow screens');
  await toggle.focus();
  await page.keyboard.press('Enter');
  check(await toggle.getAttribute('aria-expanded') === 'true', 'Drawer toggle reports its state');
  check(await page.locator('.umbrella-projects li').first().isVisible(), 'Drawer lists the member projects');
  check(await page.locator('.site-bar .primary-navigation a').first().isVisible(), 'Drawer lists the sections');
  await page.keyboard.press('Escape');
  check(await toggle.getAttribute('aria-expanded') === 'false', 'Escape closes the drawer');
  check(await toggle.evaluate(node => node === document.activeElement), 'Escape restores focus to the toggle');
  return results;
}
