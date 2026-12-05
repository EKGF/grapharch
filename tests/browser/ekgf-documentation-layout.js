async (page) => {
  const home = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  for (const width of [1440, 2000, 2560, 390]) {
    for (const scheme of ['light', 'dark']) {
      await page.setViewportSize({ width, height: 1000 });
      await page.goto(home);
      await page.evaluate(scheme => document.documentElement.dataset.colorScheme = scheme, scheme);
      const layout = await page.evaluate(() => {
        const content = element => {
          const box = element.getBoundingClientRect();
          const style = getComputedStyle(element);
          return { left: box.left + parseFloat(style.paddingLeft), right: box.right - parseFloat(style.paddingRight) };
        };
        return {
          header: content(document.querySelector('.documentation-tabs-row')),
          footer: content(document.querySelector('.site-footer-inner')),
          sections: [...document.querySelectorAll('.project-section>.project-container')].map(content),
          heroHeight: document.querySelector('.project-hero').getBoundingClientRect().height,
          rule: (() => {
            const layout = document.querySelector('.project-layout');
            const style = getComputedStyle(layout, '::after');
            const mark = document.querySelector('.identity-mark[data-edge-anchored]');
            const box = mark.getBoundingClientRect();
            return { visible: style.content !== 'none', x: layout.getBoundingClientRect().right - parseFloat(style.right), anchor: box.left + box.width * parseFloat(getComputedStyle(mark).getPropertyValue('--edge-anchor')) };
          })(),
          footerSurface: getComputedStyle(document.querySelector('.site-footer')).backgroundColor,
          paper: getComputedStyle(document.body).backgroundColor,
          overflow: document.documentElement.scrollWidth > innerWidth,
        };
      });
      for (const box of [...layout.sections, layout.footer]) {
        check(Math.abs(box.left - layout.header.left) < 2 && Math.abs(box.right - layout.header.right) < 2,
          `Content ${JSON.stringify(box)} escapes header ${JSON.stringify(layout.header)} at ${width}/${scheme}`);
      }
      check(layout.heroHeight < 480, `Documentation hero is ${layout.heroHeight}px tall at ${width}/${scheme}`);
      if (width >= 960) check(layout.rule.visible && Math.abs(layout.rule.x - layout.rule.anchor) < 2,
        `Right rule misses the logo divider at ${width}/${scheme}`);
      check(layout.footerSurface !== layout.paper, `Footer has no distinct surface at ${width}/${scheme}`);
      check(!layout.overflow, `Horizontal overflow at ${width}/${scheme}`);
    }
  }
  return 'ok';
}
