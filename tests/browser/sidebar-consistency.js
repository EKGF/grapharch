// Run on a Code page with a grouped left sidebar and visible breadcrumbs.
// Exercise the same component in each configured theme, without DOM patches.
async page => {
  await page.setViewportSize({width: 1440, height: 1000});
  await page.evaluate(() => document.fonts.ready);
  const alignment = await page.evaluate(() => {
    const heading = document.querySelector('.site-navigation .sidebar-heading');
    const breadcrumb = document.querySelector('.breadcrumbs');
    return {
      heading: heading.getBoundingClientRect().top,
      breadcrumb: breadcrumb.getBoundingClientRect().top,
      headingLine: getComputedStyle(heading).lineHeight,
      breadcrumbLine: getComputedStyle(breadcrumb).lineHeight,
    };
  });
  if (Math.abs(alignment.heading - alignment.breadcrumb) > .5 ||
      alignment.headingLine !== alignment.breadcrumbLine)
    throw Error(`Sidebar/breadcrumb row mismatch: ${JSON.stringify(alignment)}`);
  await page.setViewportSize({width: 390, height: 844});
  const summary = page.locator('.site-navigation > details > summary');
  if (!await summary.isVisible()) return alignment; // Repository uses a horizontal rail.
  await summary.evaluate(element => element.parentElement.open = true);
  const gap = await page.evaluate(() => {
    const summary = document.querySelector('.site-navigation > details > summary');
    const heading = document.querySelector('.site-navigation .sidebar-heading');
    return heading.getBoundingClientRect().top - summary.getBoundingClientRect().bottom;
  });
  if (gap < 8) throw Error(`Mobile disclosure touches its first heading: ${gap}px`);
  await summary.focus();
  await page.keyboard.press('Space');
  if (await summary.evaluate(element => element.parentElement.open))
    throw Error('Space did not close the sidebar');
  if (await page.locator('.site-navigation .sidebar-heading').first().isVisible())
    throw Error('Closed sidebar still displays its heading');
  await page.keyboard.press('Space');
  if (!await summary.evaluate(element => element.parentElement.open))
    throw Error('Space did not reopen the sidebar');
  return {alignment, gap};
}
