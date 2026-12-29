async (page) => {
  // Acceptance for the menu of repository families, on any page that has it.
  const check = (value, message) => { if (!value) throw new Error(message); };
  const menu = page.locator('.family-menu');
  const opener = menu.locator(':scope > summary');
  const panel = menu.locator('.family-menu-panel');
  const families = menu.locator('li > details');
  const isOpen = locator => locator.evaluate(node => node.open);
  const focused = locator => locator.evaluate(node => node === document.activeElement);
  check(await menu.count() === 1, 'The page has one menu');
  // The two-level header has the row with the menu in a drawer on narrow screens.
  const umbrella = await page.locator('.umbrella-header .umbrella-bar .family-menu').count() === 1;
  const drawer = page.locator('.header-drawer-toggle');
  const results = [];
  for (const [width, height] of [[1920, 1000], [1280, 800], [800, 900], [390, 844], [375, 812], [320, 640]]) {
    for (const scheme of ['light', 'dark']) {
      const at = `${width}px, ${scheme}`;
      await page.setViewportSize({ width, height });
      await page.reload();
      await page.evaluate(scheme => { document.documentElement.dataset.colorScheme = scheme; }, scheme);
      const header = await page.locator('header').first().boundingBox();
      const folded = umbrella && width <= 1024;
      if (folded) {
        check(!await opener.isVisible(), `The menu is in the closed drawer at ${at}`);
        await drawer.click();
      }
      check(await opener.isVisible(), `The menu can be opened at ${at}`);
      const pageWidth = () => page.evaluate(() => document.documentElement.scrollWidth);
      const closed = await pageWidth();
      await opener.focus();
      await page.keyboard.press('Enter');
      check(await isOpen(menu), `Enter opens the menu at ${at}`);
      const box = await panel.boundingBox();
      // The drawer scrolls, so there the menu can be higher than the screen.
      check(box.x >= 0 && box.x + box.width <= width && (folded || box.y + box.height <= height), `The menu fits at ${at}: ${JSON.stringify(box)}`);
      check(box.y >= header.y, `The menu is below its title at ${at}`);
      check(await pageWidth() <= closed, `The menu makes the page wider at ${at}`);
      // The edge that resizes the sidebar runs behind the menu.
      check(await page.evaluate(() => {
        const edge = document.querySelector('.sidebar-resize')?.getBoundingClientRect();
        const panel = document.querySelector('.family-menu-panel');
        const { left, right, top, bottom } = panel.getBoundingClientRect();
        const x = edge ? edge.left + edge.width / 2 : 0;
        if (!edge?.width || x <= left || x >= right) return true;
        for (let y = Math.max(top, edge.top) + 4; y < Math.min(bottom, edge.bottom, innerHeight) - 4; y += 8) {
          if (!panel.contains(document.elementFromPoint(x, y))) return false;
        }
        return true;
      }), `The edge of the sidebar shows through the menu at ${at}`);
      // Beside each other, one family shows its repositories. Beneath each
      // other, the families are closed, so that all can be seen.
      const stacked = folded || width <= 760;
      check(await menu.locator('li > details[open]').count() === (stacked ? 0 : 1), `The families start right at ${at}`);
      if (stacked) {
        check(await panel.evaluate(node => node.scrollTop) === 0, `The menu starts at its top at ${at}`);
        const own = families.filter({ has: page.locator('a[aria-current]') });
        for (const family of await own.all()) {
          const heading = family.locator(':scope > summary');
          check(await heading.getAttribute('aria-current') === 'true', `The own family is marked at ${at}`);
          check(await heading.evaluate(node => getComputedStyle(node).boxShadow !== 'none'), `The mark is visible at ${at}`);
        }
        if (height >= 800 && !folded) {
          const end = await families.last().locator(':scope > summary').boundingBox();
          check(end.y + end.height <= box.y + box.height, `All families are in sight at ${at}`);
        }
      }
      const last = families.last();
      await last.locator(':scope > summary').focus();
      if (!await isOpen(last)) await page.keyboard.press('Enter');
      check(await isOpen(last), `Enter opens a family at ${at}`);
      check(await menu.locator('li > details[open]').count() === 1, `The other families close at ${at}`);
      const link = last.locator('a').first();
      check(await link.isVisible(), `The repositories of the family are visible at ${at}`);
      await page.keyboard.press('Tab');
      check(await focused(link), `Tab goes to the first repository at ${at}`);
      // The links are what a pointer meets, not something behind them.
      // Opening the menu scrolls it to the website's own repository.
      await page.waitForFunction(node => {
        const box = node.getBoundingClientRect();
        return node.contains(document.elementFromPoint(box.left + 12, box.top + 12));
      }, await link.elementHandle(), { timeout: 2000 }).catch(() => check(false, `Something covers the repositories at ${at}`));
      await page.keyboard.press('Escape');
      check(!await isOpen(menu) && await focused(opener), `Escape closes the menu and returns to its button at ${at}`);
      await opener.click();
      if (folded) {
        const header = page.locator('.umbrella-header');
        check(await header.getAttribute('data-drawer') === 'open', `The drawer stays open with the menu at ${at}`);
        await drawer.click();
        check(!await isOpen(menu) && !await opener.isVisible(), `The drawer closes with its menu at ${at}`);
      } else {
        await page.mouse.click(width - 3, height - 3);
        check(!await isOpen(menu), `A click elsewhere closes the menu at ${at}`);
      }
      results.push({ width, scheme, box });
    }
  }
  // A menu that was opened on a narrow screen has a family on a wide one.
  await page.setViewportSize({ width: 375, height: 812 });
  await page.reload();
  if (umbrella) await drawer.click();
  await opener.click();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.waitForFunction(() => document.querySelectorAll('.family-menu li > details[open]').length === 1, null, { timeout: 2000 });
  // Each family in the row of an organization opens the menu at that family.
  const named = page.locator('.umbrella-links a[href^="#repository-family-"]');
  await page.keyboard.press('Escape');
  for (const link of await named.all()) {
    await link.click();
    const open = menu.locator('li > details[open]');
    check(await isOpen(menu) && await open.count() === 1, 'A family in the row opens the menu');
    check(`#${await open.getAttribute('id')}` === await link.getAttribute('href'), 'The row opens the menu at its family');
    await page.keyboard.press('Escape');
  }
  // The menu needs no JavaScript.
  const plain = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const still = await plain.newPage();
    await still.goto(page.url());
    await still.locator('.family-menu > summary').click();
    const last = still.locator('.family-menu li > details').last();
    if (await last.getAttribute('open') === null) await last.locator(':scope > summary').click();
    check(await last.locator('a').first().isVisible(), 'The menu opens without JavaScript');
  } finally {
    await plain.close();
  }
  return results;
}
