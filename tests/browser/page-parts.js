async (page) => {
  // Run on a page with a large sidebar menu, served or opened from disk.
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  const url = page.url();
  const browser = page.context().browser();
  const menu = tab => tab.evaluate(() => ({
    short: document.querySelectorAll('.page-part').length,
    links: [...document.querySelectorAll('.site-navigation nav a')].map(link => link.href),
    unresolved: document.querySelectorAll('[href^="~/"]').length,
    current: [...document.querySelectorAll('.site-navigation a[aria-current=page]')].map(link => link.href),
    scripts: document.querySelectorAll('.site-navigation script').length,
  }));
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto(url);
  const whole = await menu(page);
  check(errors.length === 0, `The page has errors: ${errors}`);
  check(whole.short === 0 && whole.scripts === 0, 'The menu takes the place of its short form');
  check(whole.unresolved === 0, 'Every link of the menu has an address');
  check(whole.links.length > 40, 'The page needs a large menu');
  check(whole.current.length === 1, 'The menu shows the current page');

  const without = async (options, prepare) => {
    const context = await browser.newContext(options);
    try {
      const tab = await context.newPage();
      await prepare(tab);
      await tab.goto(url);
      // A page without JavaScript still answers the questions of a check.
      return {
        short: await tab.locator('.page-part').count(),
        visible: await tab.locator('.page-part a[aria-current=page]').isVisible(),
        links: await tab.locator('.site-navigation nav a').count(),
      };
    } finally {
      await context.close();
    }
  };
  const cases = {
    'without JavaScript': await without({ javaScriptEnabled: false }, async () => {}),
    'without the file': await without({}, tab => tab.route('**/grapharch-parts/*.js', route => route.abort())),
  };
  for (const [name, shown] of Object.entries(cases)) {
    check(shown.short === 1 && shown.visible, `A page ${name} shows the way to itself`);
    check(shown.links < whole.links.length, `A page ${name} has the short form`);
  }
  return { links: whole.links.length, ...cases };
}
