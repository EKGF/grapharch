// Start on the Method site's homepage with its EKGF umbrella configured.
async (page) => {
  const home = page.url();
  const sections = [
    ['objective/', 'Objectives'],
    ['concept/use-case-tree/', 'Concepts'],
    ['article/', 'Articles'],
  ];
  const failures = [];
  for (const width of [1440, 1080]) {
    await page.setViewportSize({ width, height: 900 });
    for (const [route, chapter] of sections) {
      await page.goto(new URL(route, home).href);
      const sidebar = page.locator(`.tab-sidebar[aria-label="${chapter}"]`);
      const positions = await sidebar.evaluate(nav => {
        const textStart = element => {
          const range = document.createRange();
          range.selectNodeContents(element);
          return range.getClientRects()[0].left;
        };
        return {
          heading: textStart(nav.querySelector('.sidebar-section-title')),
          link: textStart(nav.querySelector(':scope > ul > li a')),
        };
      });
      if (Math.abs(positions.heading - positions.link) >= 1) {
        failures.push(`${chapter} at ${width}px: ${JSON.stringify(positions)}`);
      }
    }
  }
  if (failures.length) throw new Error(failures.join('\n'));
  return 'Sidebar headings and chapter links share the same text start';
}
