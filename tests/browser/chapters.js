async (page) => {
  const base = await page.locator(".brand").evaluate(node => node.href);
  const route = path => new URL(path.replace(/^\//, ""), base).href;
  const checks = [
    ['/', 'Overview'],
    ['/overview/', 'Overview'],
    ['/usage/', 'Documentation'],
    ['/features/owl-class-diagrams/', 'Documentation'],
    ['/design-goals/', 'Documentation'],
    ['/showcases/', 'Gallery'],
    ['/showcase-dprod.html', 'Gallery'],
  ];
  for (const [path, chapter] of checks) {
    await page.goto(route(path));
    const tabs = page.locator('.primary-navigation > ul > li > a');
    if ((await tabs.allTextContents()).join('|') !== 'Overview|Documentation|Gallery') throw new Error(`Wrong chapters on ${path}`);
    const current = page.locator('.primary-navigation .active-section');
    const expectedCurrent = ['/', '/usage/', '/showcases/'].includes(path) ? 'page' : 'location';
    if (await current.getAttribute('aria-current') !== expectedCurrent) throw new Error(`Incorrect accessible current chapter on ${path}`);
    if ((await current.textContent()) !== chapter) throw new Error(`Incorrect active chapter on ${path}`);
    if (chapter === 'Gallery' && await page.locator('.site-navigation').count()) throw new Error('Gallery inherits documentation rail');
    if (chapter === 'Documentation') {
      const sidebar = await page.locator('.site-navigation').textContent();
      if (!sidebar.includes('Collectors') || sidebar.includes('Showcase gallery')) throw new Error('Documentation sidebar crosses chapters');
    }
    if (!(await page.locator('.brand').isVisible())) throw new Error('Project brand disappeared');
  }
  await page.goto(route('/showcases/'));
  for (const width of [1440, 390]) {
    await page.setViewportSize({width,height:900});
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error('Chapter navigator overflows');
    const overview = page.locator('.primary-navigation a').first();
    await overview.focus();
    if (await overview.evaluate(n => getComputedStyle(n).outlineStyle === 'none')) throw new Error('Chapter keyboard focus invisible');
    await page.keyboard.press('Enter');
    await page.waitForURL(route('/'));
    await page.goto(route('/showcases/'));
  }
  return {chapters:3,deepLinks:checks.length,keyboard:true,responsive:true};
}
