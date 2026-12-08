async (page) => {
  const home = new URL('./', page.url()).href;
  const enabled = [
    'usage/',
    'overview/',
    'collectors/',
    'renderers/',
    'showcases/',
    'data/',
    'code/',
    'repository/',
    'provenance.html',
  ];
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto(home);
    const trail = page.getByRole('navigation', { name: 'Breadcrumb', exact: true });
    if (await trail.count()) throw new Error('The home page has a breadcrumb');
    for (const route of enabled) {
      await page.goto(new URL(route, home).href);
      if (!await trail.isVisible()) throw new Error(`${route}: missing visible breadcrumb at ${width}px`);
      const link = trail.getByRole('link', { name: 'Home', exact: true });
      if (await link.evaluate(node => node.href) !== home) {
        throw new Error(`${route}: home breadcrumb links to a different URL`);
      }
    }
    await trail.getByRole('link', { name: 'Home', exact: true }).focus();
    await page.keyboard.press('Enter');
    await page.waitForURL(home);
  }
  return { home, checked: enabled };
}
