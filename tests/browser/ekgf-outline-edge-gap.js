// Open a reading page with an "On this page" outline in either EKGF theme.
async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  for (const width of [1440, 1600, 2000, 2560, 1280]) {
    await page.setViewportSize({ width, height: 1000 });
    await page.goto(url);
    const measured = await page.evaluate(() => {
      const layout = document.querySelector('body[data-content-edge-rule] > .site-layout');
      const outline = layout.querySelector(':scope > .page-outline');
      const box = outline.getBoundingClientRect();
      const rule = getComputedStyle(layout, '::after');
      return {
        ruleVisible: rule.content !== 'none' && rule.borderRightWidth === '1px',
        ruleX: layout.getBoundingClientRect().right - parseFloat(rule.right),
        // The widest a heading can be, not only the ones on this page.
        textRight: box.right - parseFloat(getComputedStyle(outline).paddingRight),
        overflow: outline.scrollWidth > outline.clientWidth,
      };
    });
    if (width >= 1440) {
      check(measured.ruleVisible, `Expected the edge rule at ${width}px`);
      const gap = measured.ruleX - measured.textRight;
      check(gap >= 12, `The outline is ${gap}px from the edge rule at ${width}px`);
    } else {
      check(!measured.ruleVisible, `Compact layouts must omit the edge rule at ${width}px`);
    }
    check(!measured.overflow, `The outline overflows its column at ${width}px`);
  }
  return 'The page outline keeps clear of the edge rule';
}
