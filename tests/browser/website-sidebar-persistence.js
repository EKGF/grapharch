async (page) => {
  // Run from a generated documentation homepage.
  const usage = new URL('usage/', page.url()).href;
  const context = await page.context().browser().newContext({ viewport: { width: 1440, height: 900 } });
  const branch = (tab, name) => tab.locator('.site-navigation nav details[data-id]').filter({
    has: tab.locator(':scope > summary > a').filter({ hasText: new RegExp(`^${name}$`) }),
  }).first();
  const isOpen = (tab, name) => branch(tab, name).evaluate(node => node.open);
  const toggle = async (tab, name, key = 'Space') => {
    const before = await isOpen(tab, name);
    const url = tab.url();
    await branch(tab, name).locator(':scope > summary').focus();
    await tab.keyboard.press(key);
    if (await isOpen(tab, name) === before || tab.url() !== url) {
      throw new Error(`Keyboard must toggle the ${name} branch without navigating`);
    }
  };
  const openUsage = async () => {
    const tab = await context.newPage();
    await tab.goto(usage);
    return tab;
  };

  try {
    const first = await openUsage();
    const stale = await openUsage();
    if (!await isOpen(first, 'Usage') || await isOpen(first, 'Other')) {
      throw new Error('Fresh pages should use the authored sidebar defaults');
    }

    await toggle(first, 'Usage');
    await first.close();
    const reopened = await openUsage();
    if (await isOpen(reopened, 'Usage')) {
      throw new Error('Reopening documentation after closing its tab must remember collapsed branches');
    }

    await toggle(stale, 'Other', 'Enter');
    await stale.close();
    await reopened.close();
    const latest = await openUsage();
    if (await isOpen(latest, 'Usage') || !await isOpen(latest, 'Other')) {
      throw new Error('Changing one branch in another tab must preserve other saved branches');
    }
  } finally {
    await context.close();
  }
}
