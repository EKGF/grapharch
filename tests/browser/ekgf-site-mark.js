async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  for (const width of [1440, 1480, 1520, 1599, 1600, 2000, 2560, 1280, 1050, 390]) {
    for (const scheme of ['light', 'dark']) {
      await page.setViewportSize({ width, height: 1000 });
      await page.goto(url);
      await page.evaluate(scheme => document.documentElement.dataset.colorScheme = scheme, scheme);
      const measured = await page.evaluate(async () => {
        const mark = document.querySelector('.repository-controls .identity-mark[data-edge-anchored]');
        const image = mark.querySelector('img');
        await image.decode();
        const box = image.getBoundingClientRect();
        const row = document.querySelector('.repository-topbar');
        const edge = row.getBoundingClientRect().right - parseFloat(getComputedStyle(row).paddingRight);
        const anchor = parseFloat(getComputedStyle(mark).getPropertyValue('--edge-anchor'));
        const root = document.documentElement;
        return {
          themed: document.body.classList.contains('ekgf-site'),
          visible: box.width > 0,
          edge,
          right: box.right,
          divider: box.left + box.width * anchor,
          overflow: root.scrollWidth > root.clientWidth,
        };
      });
      const viewport = `${width}px/${scheme}`;
      check(measured.themed, 'Expected the EKGF site theme');
      check(!measured.overflow, `Horizontal overflow at ${viewport}`);
      check(measured.visible === width >= 1050, `Wrong mark visibility at ${viewport}`);
      if (!measured.visible) continue;
      // The overhang needs more room than the gutter; until then the mark ends on the edge.
      const [aligned, part] = width >= 1600 ? [measured.divider, 'divider'] : [measured.right, 'end'];
      check(Math.abs(measured.edge - aligned) < 1, `The mark's ${part} misses the header edge at ${viewport}`);
    }
  }
  return 'EKGF site mark stays inside the page';
}
