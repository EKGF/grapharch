async (page) => {
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  const home = page.url();
  const expected = 'Generate a thorough documentation website and professional PDF for your git repo';
  for (const [width, viewport] of [[1440, 'wide'], [390, 'narrow']]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto(home);
    const hero = page.locator('.project-layout .project-hero-landing');
    check(await hero.count() === 1, 'The homepage uses the full-width landing hero');
    check(await hero.getByRole('heading', { level: 1, name: 'GraphArch' }).count() === 1, 'The project heading is inside the hero');
    const tagline = hero.getByText(expected, { exact: true });
    check(await tagline.count() === 1, 'The hero uses the exact GraphArch description');
    const box = await hero.boundingBox();
    const pageWidth = await page.evaluate(() => document.body.getBoundingClientRect().width);
    check(box.x === 0 && Math.abs(box.width - pageWidth) <= 1, 'The hero spans the document viewport');
    check(await hero.evaluate(node => getComputedStyle(node).textAlign) === 'center', 'Hero text is centered');
    for (const scheme of ['light', 'dark']) {
      await page.evaluate(scheme => { document.documentElement.dataset.colorScheme = scheme; }, scheme);
      const diagram = hero.locator('img[data-image-viewport]:visible');
      check(await diagram.count() === 1, 'Exactly one diagram alternative is visible');
      check(await diagram.getAttribute('data-image-viewport') === viewport, 'The diagram orientation follows the viewport');
      check(await diagram.getAttribute('data-image-scheme') === scheme, 'The diagram follows the color scheme');
      await diagram.evaluate(image => image.decode());
      const figure = await diagram.boundingBox();
      const description = await tagline.boundingBox();
      check(figure.y >= description.y + description.height, 'The diagram is below the tagline');
      check(figure.width <= Math.min(1024, pageWidth), 'The diagram stays within its reading width');
      check(viewport === 'wide' ? figure.width > figure.height : figure.height > figure.width, 'The diagram uses the expected orientation');
      check(!await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth), 'The homepage does not overflow horizontally');
    }
  }
}
