async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  for (const scheme of ['light', 'dark']) {
  for (const width of [1440, 2000, 1200, 390]) {
    await page.setViewportSize({width, height: 1000});
    await page.goto(url);
    await page.evaluate(scheme => document.documentElement.setAttribute('data-color-scheme', scheme), scheme);
    await page.evaluate(() => document.fonts.ready);
    const layout = await page.evaluate(() => {
      const main = document.querySelector('.project-layout>main');
      const column = document.querySelector('.project-container').getBoundingClientRect();
      const home = main.querySelector(':scope > .breadcrumbs .breadcrumb-home');
      const rule = getComputedStyle(main, '::after');
      const mark = document.querySelector('.umbrella-marks .identity-mark[data-edge-anchored]');
      const image = mark?.querySelector('img')?.getBoundingClientRect();
      const anchor = mark && parseFloat(mark.style.getPropertyValue('--edge-anchor'));
      const footer = document.querySelector('.site-footer-grid > :first-child h2').getBoundingClientRect();
      return {
        homeLeft: home?.getBoundingClientRect().left,
        enabled: document.body.hasAttribute('data-content-edge-rule'),
        content: rule.content, border: rule.borderRightWidth,
        ruleX: main.getBoundingClientRect().right - parseFloat(rule.right),
        dividerX: image && image.left + image.width * anchor,
        right: column.right, left: column.left, footerLeft: footer.left,
        overflow: document.documentElement.scrollWidth > innerWidth,
      };
    });
    check(layout.enabled, 'The EKGF project theme must enable the content-edge rule');
    check(Math.abs(layout.footerLeft - layout.left) <= 1, 'The footer must share the content left edge');
    if (layout.homeLeft !== undefined) {
      check(Math.abs(layout.homeLeft - layout.left) <= 1, `Breadcrumb starts at ${layout.homeLeft}, content at ${layout.left} (${width}px)`);
    }
    if (width >= 1440) {
      check(layout.border === '1px' && layout.content === '""', 'The project rule must be visible');
      check(Math.abs(layout.ruleX - layout.right) <= 1, 'The rule must follow the shared content edge');
      check(Math.abs(layout.dividerX - layout.ruleX) <= 1, 'The OMG divider and content rule must align');
    } else {
      check(layout.content === 'none', 'Compact layouts must omit the decorative project rule');
    }
    check(!layout.overflow, `Overflow at ${width}px`);
  }
  }
  return 'EKGF project rule, logo divider, footer and mobile layout aligned';
}
