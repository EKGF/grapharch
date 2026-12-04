async (page) => {
  // Acceptance for the site bar atop a specification edition published in a
  // website's Specs section (for example spec/main/ or one of its ontology
  // pages). The bar is one row on the content column's edges: brand and back
  // link on the left, the version switcher (when present) on the right.
  const check = (value, message) => { if (!value) throw new Error(message); };
  const measure = () => page.evaluate(() => {
    const box = element => element && element.getBoundingClientRect();
    const bar = document.querySelector('.site-bar');
    const main = document.querySelector('main');
    const lineCount = element => {
      // Lines of visible text: the distinct tops of every text fragment.
      const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
      const tops = new Set();
      for (let text = walker.nextNode(); text; text = walker.nextNode()) {
        if (!text.textContent.trim() || !text.parentElement.offsetParent) continue;
        const range = document.createRange();
        range.selectNodeContents(text);
        for (const rect of range.getClientRects()) tops.add(Math.round(rect.top));
      }
      return tops.size;
    };
    const items = [...bar.querySelectorAll('.site-bar-title, .site-bar-back, .site-bar-version')];
    const banner = box(document.querySelector('.authority-banner'));
    const title = bar.querySelector('.site-bar-title > span') || bar.querySelector('.site-bar-title');
    return {
      bar: box(bar).toJSON(),
      main: box(main).toJSON(),
      row: box(bar.querySelector('.site-bar-row') || bar).toJSON(),
      items: items.map(item => ({ name: item.className, lines: lineCount(item), box: box(item).toJSON() })),
      titleClipped: title.scrollWidth > title.clientWidth,
      banner: banner && banner.toJSON(),
      bannerFixed: banner && getComputedStyle(document.querySelector('.authority-banner')).position === 'fixed',
      overflow: document.documentElement.scrollWidth - innerWidth,
      font: getComputedStyle(bar).fontFamily,
    };
  });
  const results = {};
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 900 });
    const m = await measure();
    results[width] = m;
    check(m.overflow <= 0, `${width}: page overflows horizontally by ${m.overflow}px`);
    check(Math.abs(m.bar.left - m.main.left) < 1 && Math.abs(m.bar.right - m.main.right) < 1,
      `${width}: the bar must span the content column: ${JSON.stringify([m.bar, m.main])}`);
    check(m.row.height <= 56, `${width}: the bar must be one row: ${m.row.height}px`);
    for (const item of m.items) {
      check(item.lines <= 1 && item.box.height <= 40, `${width}: ${item.name} wraps onto ${item.lines} lines (${item.box.height}px)`);
      check(item.box.left >= m.bar.left - 0.5 && item.box.right <= m.bar.right + 0.5,
        `${width}: ${item.name} leaves the bar`);
      check(Math.abs((item.box.top + item.box.bottom) / 2 - (m.row.top + m.row.bottom) / 2) < 2,
        `${width}: ${item.name} is not vertically centred in the row`);
    }
    const [title, back, version] = m.items;
    check(Math.abs(title.box.left - m.main.left) < 1, `${width}: the brand must start on the content edge`);
    check(back.box.left > title.box.right, `${width}: the back link follows the brand`);
    if (version) {
      check(Math.abs(version.box.right - m.main.right) < 1, `${width}: the version switcher must end on the content edge`);
    }
    if (width === 1440) {
      check(!m.titleClipped, '1440: the site title must not be truncated');
      if (m.banner && m.bannerFixed) {
        check(m.banner.right <= m.bar.left, '1440: the bar overlaps the status band');
      }
    }
  }
  await page.emulateMedia({ media: 'print' });
  const printed = await page.evaluate(() => getComputedStyle(document.querySelector('.site-bar')).display);
  await page.emulateMedia({ media: 'screen' });
  check(printed === 'none', 'The bar must not print');
  return { passed: true, results };
}
