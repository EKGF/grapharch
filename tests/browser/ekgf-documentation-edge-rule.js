async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  for (const width of [1440, 1500, 1599, 1600, 2000, 2560, 1280, 960, 390]) {
    for (const scheme of ['light', 'dark']) {
      await page.setViewportSize({ width, height: 1000 });
      await page.goto(url);
      await page.evaluate(scheme => document.documentElement.dataset.colorScheme = scheme, scheme);
      const measured = await page.evaluate(async () => {
        const mark = document.querySelector('.documentation-identity-row .identity-mark[data-edge-anchored]');
        const image = mark.querySelector('img');
        await image.decode();
        const imageBox = image.getBoundingClientRect();
        const anchor = parseFloat(getComputedStyle(mark).getPropertyValue('--edge-anchor'));
        const layout = document.querySelector('body > :is(.site-layout,.project-layout)');
        const box = layout.getBoundingClientRect();
        const style = getComputedStyle(layout);
        const rule = getComputedStyle(layout, '::after');
        return {
          enabled: document.body.hasAttribute('data-content-edge-rule'),
          markRight: imageBox.right,
          dividerX: imageBox.left + imageBox.width * anchor,
          columnRight: box.right - parseFloat(style.paddingRight),
          layoutBorder: style.borderRightWidth,
          ruleVisible: rule.content !== 'none' && rule.borderRightWidth === '1px',
          ruleX: box.right - parseFloat(rule.right),
          overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
        };
      });
      const viewport = `${width}px/${scheme}`;
      check(measured.enabled, 'The EKGF documentation theme must enable the rule');
      if (width >= 1440) {
        check(measured.ruleVisible && measured.layoutBorder === '0px', `Expected one inset rule at ${viewport}`);
        check(Math.abs(measured.ruleX - measured.columnRight) < 1, `The rule misses the reading grid at ${viewport}`);
        // The overhang needs more room than the gutter; until then the mark ends on the rule.
        const [aligned, part] = width >= 1600 ? [measured.dividerX, 'divider'] : [measured.markRight, 'mark'];
        check(Math.abs(measured.ruleX - aligned) < 1, `The rule misses the OMG ${part} at ${viewport}`);
      } else {
        check(!measured.ruleVisible && measured.layoutBorder === '0px', `Compact layouts must omit the edge rule at ${viewport}`);
      }
      check(!measured.overflow, `Horizontal overflow at ${viewport}`);
    }
  }
  return 'Documentation edge rule and logo divider aligned';
}
