// Start on an EKGF documentation page with an expanded chapter sidebar,
// such as Catalog's Opportunity Management article.
async (page) => {
  await page.setViewportSize({ width: 1600, height: 640 });
  await page.reload();
  const handle = page.locator('.site-navigation > #sidebar-resize');
  const rail = page.locator('.site-navigation > details');
  const openBranch = rail.locator('.tab-sidebar details[open] > summary').first();
  await openBranch.waitFor();
  const widths = [];
  for (const key of ['Home', 'ArrowRight', 'End']) {
    await handle.press(key);
    const dimensions = await rail.evaluate(node => ({
      client: node.clientWidth,
      content: node.scrollWidth,
    }));
    if (dimensions.content > dimensions.client) {
      throw new Error(`Sidebar overflows horizontally after ${key}: ${JSON.stringify(dimensions)}`);
    }
    widths.push(dimensions.client);
  }
  if (!(widths[0] < widths[1] && widths[1] < widths[2])) {
    throw new Error(`Sidebar resize did not change width: ${widths}`);
  }
  await handle.press('Home');
  const scrolled = await rail.evaluate(node => {
    node.scrollTop = 80;
    return node.scrollTop;
  });
  if (scrolled <= 0) throw new Error('Sidebar cannot scroll vertically');
  return widths;
}
