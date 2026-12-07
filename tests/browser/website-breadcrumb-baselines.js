async page => {
  // Run on a nested documentation page with an active tab and breadcrumbs.
  for (const width of [1025, 1440, 1728, 390]) {
    await page.setViewportSize({ width, height: 1000 });
    const alignment = await page.evaluate(async () => {
      await document.fonts.ready;
      const baseline = element => {
        const marker = document.createElement('span');
        marker.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
        element.prepend(marker);
        const y = marker.getBoundingClientRect().top;
        marker.remove();
        return y;
      };
      const crumb = document.querySelector('.breadcrumbs > :last-child');
      const heading = document.querySelector('.sidebar-section-title');
      const path = document.querySelector('.breadcrumb-home path');
      const stroke = Number(getComputedStyle(path).strokeWidth.replace('px', ''));
      return {
        breadcrumb: baseline(crumb),
        sidebar: baseline(heading.querySelector('a') ?? heading),
        // The stroke extends half its width beyond the path geometry.
        home: path.getBoundingClientRect().bottom + path.getScreenCTM().d * stroke / 2,
      };
    });
    for (const item of width < 1025 ? ['home'] : ['home', 'sidebar']) {
      if (Math.abs(alignment[item] - alignment.breadcrumb) > .25) {
        throw Error(`Misaligned ${item} at ${width}px: ${JSON.stringify(alignment)}`);
      }
    }
  }
}
