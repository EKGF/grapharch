// Start on an umbrella site with an authored landing hero and Documentation tab.
async (page) => {
  const home = page.url();
  const positions = () => page.evaluate(() => [
    document.querySelector('.umbrella-links a').getBoundingClientRect().left,
    document.querySelector('.primary-navigation a').getBoundingClientRect().left,
  ]);
  for (const width of [1728, 1440, 1100]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto(home);
    await page.locator('.project-hero').waitFor();
    const landing = await positions();
    if (width >= 1440 && await page.locator('body[data-content-edge-rule]').count()) {
      const edge = await page.evaluate(() => {
        const main = document.querySelector('.project-layout>main');
        const logo = document.querySelector('.umbrella-marks .identity-mark[data-edge-anchored]');
        const box = logo.getBoundingClientRect();
        return {
          rule: main.getBoundingClientRect().right - parseFloat(getComputedStyle(main, '::after').right),
          divider: box.left + box.width * parseFloat(getComputedStyle(logo).getPropertyValue('--edge-anchor')),
        };
      });
      if (Math.abs(edge.rule - edge.divider) > .5) {
        throw Error(`Landing edge rule misses the partner mark at ${width}px: ${JSON.stringify(edge)}`);
      }
    }
    const docs = page.locator('.primary-navigation').getByRole('link', {
      name: 'Documentation', exact: true,
    });
    const href = await docs.getAttribute('href');
    await Promise.all([page.waitForURL(new URL(href, home).href), docs.click()]);
    const reading = await positions();
    if (landing.some((x, index) => Math.abs(x - reading[index]) > .5)) {
      throw Error(`Umbrella header moved at ${width}px: ${landing} → ${reading}`);
    }
  }
  // Every site on the origin shares the saved sidebar width. A width saved on
  // one page must not push the header's links and tabs away from the brand.
  await page.setViewportSize({ width: 1728, height: 900 });
  await page.evaluate(() => localStorage.removeItem('grapharch:sidebar-width'));
  await page.goto(home);
  const unsaved = await positions();
  await page.evaluate(() => localStorage.setItem('grapharch:sidebar-width', '353'));
  await page.goto(home);
  const saved = await positions();
  await page.evaluate(() => localStorage.removeItem('grapharch:sidebar-width'));
  if (saved.some((x, index) => Math.abs(x - unsaved[index]) > .5)) {
    throw Error(`The saved sidebar width moved the header: ${unsaved} → ${saved}`);
  }
  return 'Umbrella header stays aligned between landing and documentation pages';
}
