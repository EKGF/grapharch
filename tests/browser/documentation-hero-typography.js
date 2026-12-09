async (page) => {
  await page.locator('.site-layout article .project-hero h1').waitFor();
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 900 });
    const typography = await page.locator('.site-layout article').evaluate(article => {
      const heading = article.querySelector('.project-hero h1');
      const proseHeading = document.createElement('h1');
      article.prepend(proseHeading);
      const read = element => {
        const { fontSize, fontWeight } = getComputedStyle(element);
        return [parseFloat(fontSize) / parseFloat(getComputedStyle(document.documentElement).fontSize), fontWeight];
      };
      const result = { hero: read(heading), prose: read(proseHeading) };
      proseHeading.remove();
      return result;
    });
    const expectedSize = width === 1440 ? 4.5 : 3;
    if (typography.hero[0] !== expectedSize || typography.hero[1] !== '900') {
      throw new Error(`Unexpected hero typography at ${width}px: ${typography.hero}`);
    }
    if (Math.abs(typography.prose[0] - 2.2) > 0.01 || typography.prose[1] !== '400') {
      throw new Error(`Unexpected prose typography at ${width}px: ${typography.prose}`);
    }
  }
}
