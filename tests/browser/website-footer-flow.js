async (page) => {
  const home = page.url();
  const footer = page.locator('body > .site-footer');
  const measure = () => footer.evaluate(node => ({
    top: node.getBoundingClientRect().top + scrollY,
    bottom: node.getBoundingClientRect().bottom + scrollY,
    documentHeight: document.documentElement.scrollHeight,
  }));

  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 2000 });
    await page.goto(home);
    await page.evaluate(() => document.fonts.ready);
    const short = await measure();
    if (Math.abs(short.bottom - 2000) > 1 || short.documentHeight > 2001) {
      throw new Error(`Short page footer should meet the viewport bottom at ${width}px: ${JSON.stringify(short)}`);
    }

    await page.setViewportSize({ width, height: 600 });
    await page.goto(new URL('usage/', home).href);
    await page.evaluate(() => document.fonts.ready);
    const long = await measure();
    const contentBottom = await page.locator('.site-layout').evaluate(node => node.getBoundingClientRect().bottom + scrollY);
    if (long.top < contentBottom - 1 || long.top <= 600 || Math.abs(long.bottom - long.documentHeight) > 1) {
      throw new Error(`Long page footer should follow the content at ${width}px: ${JSON.stringify(long)}`);
    }
  }
}
