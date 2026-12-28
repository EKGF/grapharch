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
      groupHeading: await textStart('.site-navigation .sidebar-heading'),
      footer: await textStart('.site-footer-inner'),
    },
    b: {
      umbrellaLink: await textStart('.umbrella-links a'),
      tab: await textStart('.site-bar .primary-navigation a'),
      // A landing page with a hero has no reading column. The breadcrumbs
      // start with an icon, so the heading marks the line.
      content: await textStart('.site-layout main article h1'),
      footerSecond: await textStart('.site-footer-grid > :nth-child(2)'),
    },
  });
  const aligned = (group, label) => {
    const values = Object.entries(group).filter(([, value]) => value !== null);
    const first = values[0][1];
    for (const [name, value] of values) check(Math.abs(value - first) <= 1, `${label}: ${name} at ${value}, expected ${first}: ${JSON.stringify(group)}`);
  };
  const results = [];
  await page.evaluate(() => { localStorage.removeItem('grapharch:sidebar-width'); document.documentElement.dataset.colorScheme = 'light'; });
  for (const width of [1100, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    for (const [kind, url] of [['sidebar', start], ['landing', home]]) {
      await page.goto(url);
      const measured = await lines();
      if (kind === 'sidebar') check(measured.a.sidebar !== null && measured.a.footer !== null, `Missing sidebar or footer text at ${width}`);
      // The footer's rule runs from line A to the grid's right content edge.
      const rule = await page.evaluate(() => {
        const notes = document.querySelector('.site-footer-notes').getBoundingClientRect();
        const layout = document.querySelector('.site-layout, .site-bar .header-grid');
        const box = layout.getBoundingClientRect();
        const right = box.right - parseFloat(getComputedStyle(layout).paddingRight);
        return { left: Math.round(notes.left * 10) / 10, right: Math.round(notes.right * 10) / 10, edge: Math.round(right * 10) / 10 };
      });
      check(Math.abs(rule.left - measured.a.title) <= 1 && Math.abs(rule.right - rule.edge) <= 1, `Footer rule ${JSON.stringify(rule)} must span line A (${measured.a.title}) to the right content edge at ${width}`);
      measured.rule = rule;
      aligned(measured.a, `line A, ${kind}, ${width}px`);
      // Each later group heading keeps clear space above it.
      const crowded = await page.evaluate(() => [...document.querySelectorAll('.site-navigation .sidebar-heading')]
        .filter(heading => heading.previousElementSibling)
        .map(heading => heading.getBoundingClientRect().top - heading.previousElementSibling.getBoundingClientRect().bottom)
        .filter(gap => gap < 24));
      check(crowded.length === 0, `Sidebar group headings crowd the group above: ${crowded}`);
      // Content starts one documentation gap below the header on every site.
      if (kind === 'sidebar') {
        const gap = await page.evaluate(() => Math.round(document.querySelector('main .breadcrumbs, main article h1').getBoundingClientRect().top - document.querySelector('.site-header, header').getBoundingClientRect().bottom));
        check(gap >= 32, `Content sits ${gap}px under the header at ${width}`);
      }
      aligned(measured.b, `line B, ${kind}, ${width}px`);
      check(!await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), `Page overflow at ${width}`);
      results.push({ width, kind, ...measured });
    }
  }
  // Resizing the rail moves the content and the footer together. Line A and the
  // header stay put, on this page and on every page that reads the saved width.
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(start);
  const before = await lines();
  const handle = page.locator('.site-navigation > #sidebar-resize');
  await handle.focus();
  for (let step = 0; step < 4; step += 1) await page.keyboard.press('ArrowRight');
  const resized = await lines();
  aligned(resized.a, 'line A after resize');
  const header = ({ b }) => ({ umbrellaLink: b.umbrellaLink, tab: b.tab });
  const reading = ({ b }) => ({ content: b.content, footerSecond: b.footerSecond });
  aligned(header(resized), 'header after resize');
  aligned(reading(resized), 'line B after resize');
  check(Math.abs(resized.a.title - before.a.title) <= 1, `Line A moved on resize: ${before.a.title} to ${resized.a.title}`);
  check(Math.abs(resized.b.content - before.b.content - 64) <= 1, `Content did not follow the rail: ${before.b.content} to ${resized.b.content}`);
  check(Math.abs(resized.b.tab - before.b.tab) <= 1, `The header followed the rail: ${before.b.tab} to ${resized.b.tab}`);
  for (const url of [home, start]) {
    await page.goto(url, { waitUntil: 'commit' });
    await page.waitForSelector('.site-bar .primary-navigation a');
    const early = await page.evaluate(() => document.documentElement.style.getPropertyValue('--sidebar-width-preference'));
    check(early === '304px', `Saved rail width must apply before first paint, found ${early}`);
    const persisted = await lines();
    aligned(header(persisted), `header after reload of ${url}`);
    aligned(reading(persisted), `line B after reload of ${url}`);
    // Only a page with a sidebar uses the saved width.
    const expected = url === start ? resized : before;
    check(Math.abs(persisted.b.footerSecond - expected.b.footerSecond) <= 1, `Wrong rail width on ${url}: ${persisted.b.footerSecond}`);
    check(Math.abs(persisted.b.tab - before.b.tab) <= 1, `The saved rail width moved the header of ${url}`);
    results.push({ width: 1440, kind: 'resized', url, ...persisted });
  }
  await handle.focus();
  await page.keyboard.press('Enter');
  check(Math.abs((await lines()).b.content - before.b.content) <= 1, 'Enter restores the default rail');
  // The home link replaces the redundant Overview tab.
  await page.goto(start);
  const wordmark = page.locator('.site-bar a.site-title');
  check(await wordmark.isVisible(), 'The wordmark is a direct home link');
  check(await page.locator('.primary-navigation').getByRole('link', { name: 'Overview', exact: true }).count() === 0, 'The homepage does not have a duplicate Overview tab');
  await wordmark.focus();
  await page.keyboard.press('Enter');
  await page.waitForURL(home);
  check(await page.locator('.primary-navigation [aria-current]').count() === 0, 'The homepage has no active chapter');
  await page.goto(new URL('overview/', home).href);
  check(await page.locator('.site-navigation').getByRole('link', { name: 'Overview', exact: true }).getAttribute('aria-current') === 'page', 'The documentation Overview remains in the sidebar');
  // The project switcher marks the current project and closes on Escape.
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(start);
  const switcher = page.locator('.site-bar .umbrella-projects');
  const disclosure = switcher.locator('summary[aria-label="Switch project"]');
  check(await disclosure.isVisible(), 'The chevron is a separate project switcher');
  check(await page.locator('.umbrella-bar .umbrella-projects').count() === 0, 'The parent strip has no duplicate switcher');
  await disclosure.focus();
  await page.keyboard.press('Enter');
  check(await switcher.locator('a[aria-current]').count() === 1, 'Exactly one current project');
  await page.keyboard.press('Escape');
  check(!await switcher.evaluate(node => node.open), 'Escape closes the project switcher');
  check(await disclosure.evaluate(node => node === document.activeElement), 'Escape returns focus to the chevron');
  // Narrow screens fold the sections and the strip into one drawer.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(start);
  const toggle = page.locator('.header-drawer-toggle');
  check(!await page.locator('.umbrella-bar').isVisible(), 'Strip starts folded on narrow screens');
  await toggle.focus();
  await page.keyboard.press('Enter');
  check(await toggle.getAttribute('aria-expanded') === 'true', 'Drawer toggle reports its state');
  check(!await switcher.locator('li').first().isVisible(), 'The project list stays separate from site navigation');
  check(await page.locator('.site-bar .primary-navigation a').first().isVisible(), 'Drawer lists the sections');
  await page.keyboard.press('Escape');
  check(await toggle.getAttribute('aria-expanded') === 'false', 'Escape closes the drawer');
  check(await toggle.evaluate(node => node === document.activeElement), 'Escape restores focus to the toggle');
  await disclosure.click();
  check(await switcher.locator('li').first().isVisible(), 'Mobile chevron opens the project list');
  const menu = await switcher.locator('ul').boundingBox();
  check(menu.x >= 0 && menu.x + menu.width <= 390, 'Project list fits on the mobile screen');
  await page.keyboard.press('Escape');
  check(await disclosure.evaluate(node => node === document.activeElement), 'Mobile Escape restores focus to the chevron');
  return results;
}
