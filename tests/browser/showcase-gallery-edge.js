async page => {
  const url = page.url();
  // The gallery has no sidebar. A sidebar width saved on another page must
  // not leave an empty column beside it.
  await page.evaluate(() => localStorage.setItem('grapharch:sidebar-width', '353'));
  const results = [];
  for (const width of [1440, 1920, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto(url, { waitUntil: 'domcontentloaded' });
    const edges = await page.locator('.site-layout.gallery-home').evaluate(layout => {
      const main = layout.querySelector('main').getBoundingClientRect();
      const discovery = layout.querySelector('.showcase-discovery').getBoundingClientRect();
      const gallery = layout.querySelector('.showcase-gallery').getBoundingClientRect();
      const rule = getComputedStyle(layout, '::after');
      return {
        titleLeft: document.querySelector('.umbrella-header .site-title')?.getBoundingClientRect().left ?? null,
        mainLeft: main.left,
        mainRight: main.right,
        discoveryLeft: discovery.left,
        discoveryRight: discovery.right,
        galleryLeft: gallery.left,
        galleryRight: gallery.right,
        cardRight: Math.max(...Array.from(layout.querySelectorAll('.showcase-card'), card => card.getBoundingClientRect().right)),
        ruleRight: rule.content === 'none' ? null : layout.getBoundingClientRect().right - parseFloat(rule.right),
        overflow: document.documentElement.scrollWidth > innerWidth,
      };
    });
    const close = (a, b) => Math.abs(a - b) <= 1;
    if (edges.overflow || !close(edges.discoveryLeft, edges.mainLeft) || !close(edges.galleryLeft, edges.mainLeft)) throw new Error('Gallery overflowed or moved off the left alignment at ' + width);
    if (!close(edges.discoveryRight, edges.galleryRight) || !close(edges.cardRight, edges.galleryRight)) throw new Error('Filter and card right edges disagree at ' + width);
    if (width >= 1440 && edges.titleLeft !== null && !close(edges.mainLeft, edges.titleLeft)) throw new Error(`Gallery starts at ${edges.mainLeft}, the site title at ${edges.titleLeft}, at ${width}`);
    if (width >= 1440) {
      const gap = edges.ruleRight - edges.galleryRight;
      if (edges.ruleRight === null || !close(edges.mainRight, edges.ruleRight) || gap < 12 || gap > 17) throw new Error('Expected a narrow content inset at the right rule at ' + width + ', measured ' + gap);
    } else if (edges.ruleRight !== null || !close(edges.galleryRight, edges.mainRight)) {
      throw new Error('Gallery should use its full content width without the rule at ' + width);
    }
    results.push({ width, ...edges });
  }
  return results;
}
