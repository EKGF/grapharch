async page => {
  // Start on a nested documentation page in an Umbrella chapter.
  const nested = page.url();
  const selector = '.tab-sidebar .sidebar-section-title';
  const landing = await page.locator(selector + ' > a').evaluate(link => link.href);
  for (const width of [1025, 1440, 1728]) {
    await page.setViewportSize({ width, height: 1000 });
    const measurements = [];
    for (const url of [nested, landing]) {
      await page.goto(url);
      measurements.push(await page.locator(selector).evaluate(async heading => {
        await document.fonts.ready;
        const text = heading.querySelector('a') ?? heading;
        const probe = document.createElement('span');
        probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
        text.prepend(probe);
        const baseline = probe.getBoundingClientRect().top;
        probe.remove();
        const style = getComputedStyle(text);
        return {
          baseline,
          font: style.font,
          spacing: style.letterSpacing,
          breadcrumbs: !!document.querySelector('main > .breadcrumbs'),
        };
      }));
    }
    const [child, chapter] = measurements;
    if (!child.breadcrumbs || chapter.breadcrumbs ||
        child.font !== chapter.font || child.spacing !== chapter.spacing ||
        Math.abs(child.baseline - chapter.baseline) > .25) {
      throw Error(`Inconsistent chapter heading at ${width}px: ${JSON.stringify(measurements)}`);
    }
  }
}
