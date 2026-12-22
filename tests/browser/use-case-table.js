// Open the page of all use cases in a website of either theme first.
async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  const tab = await page.context().newPage();
  for (const width of [1920, 1440, 1280, 1000, 390]) {
    for (const scheme of ['light', 'dark']) {
      const viewport = `${width}px/${scheme}`;
      await tab.emulateMedia({ colorScheme: scheme });
      await tab.setViewportSize({ width, height: 1000 });
      await tab.goto(url);
      const measured = await tab.evaluate(() => {
        const layout = document.querySelector('.site-layout,.repository-frame');
        const main = document.querySelector('main').getBoundingClientRect();
        const outline = document.querySelector('.ga-outline');
        const scroll = outline.querySelector('.table-scroll');
        const lines = (cell) => cell.getBoundingClientRect().height / parseFloat(getComputedStyle(cell).lineHeight);
        const most = (column) => Math.max(...[...outline.querySelectorAll(`tbody td:nth-child(${column}) .ga-cell`)].map(lines));
        const edge = document.body.hasAttribute('data-content-edge-rule') && innerWidth >= 1440;
        return {
          unused: layout.getBoundingClientRect().right - parseFloat(getComputedStyle(layout).paddingRight) - main.right,
          clear: !edge || main.right - outline.getBoundingClientRect().right >= 16,
          stereotype: Math.round(most(2)),
          description: Math.round(most(3)),
          overflow: scroll.scrollWidth > scroll.clientWidth || document.documentElement.scrollWidth > document.documentElement.clientWidth,
        };
      });
      check(!measured.overflow, `Horizontal overflow at ${viewport}`);
      check(measured.unused < 2, `The page leaves ${measured.unused}px unused at ${viewport}`);
      check(measured.clear, `The table touches the edge rule at ${viewport}`);
      check(measured.description <= 2, `A description takes ${measured.description} lines at ${viewport}`);
      if (width >= 1280) check(measured.stereotype === 1, `A stereotype wraps at ${viewport}`);
    }
  }
  await tab.close();
  return 'The table uses the width of the page';
}
