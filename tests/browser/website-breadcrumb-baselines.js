async page => {
  const root = new URL('./', page.url()).href;
  const check = (condition, message) => { if (!condition) throw Error(message); };
  for (const width of [901, 1025, 1440, 1728, 390]) {
    await page.setViewportSize({ width, height: 1000 });
    let breadcrumbInset;
    const pages = [
      { route: 'usage/' },
      { route: 'overview/' },
      { route: 'code/' },
      { route: 'code/', heading: 'label' },
      { route: 'code/', heading: 'text' },
      { route: 'data/' },
      { route: 'repository/' },
      { route: 'showcases/' },
    ];
    for (const { route, heading } of pages) {
      if (heading && width < 901) continue;
      await page.goto(new URL(route, root).href);
      if (heading) {
        // Authored groups can show their first heading as a label or plain
        // text, while this generated Code group supplies a section link.
        await page.locator('.sidebar-heading > a').first().evaluate((link, kind) => {
          const text = link.textContent;
          const label = kind === 'text' ? document.createTextNode(text) : document.createElement('span');
          if (label.nodeType === Node.ELEMENT_NODE) {
            label.className = 'sidebar-label';
            label.textContent = text;
          }
          link.replaceWith(label);
        }, heading);
      }
      const fixture = heading ? `${route} (${heading} heading)` : route;
      const alignment = await page.evaluate(async () => {
        await document.fonts.ready;
        const baseline = element => {
          const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
          let text;
          while ((text = walker.nextNode()) && !text.textContent.trim()) {}
          if (!text) throw Error('Expected visible text for the baseline');
          const range = document.createRange();
          range.setStart(text, 0);
          range.collapse(true);
          const probe = document.createElement('span');
          probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
          range.insertNode(probe);
          const y = probe.getBoundingClientRect().top;
          probe.remove();
          return y;
        };
        const crumb = document.querySelector('.breadcrumbs > :last-child');
        const sidebar = [...document.querySelectorAll(
          '.site-navigation :is(.sidebar-link,.sidebar-label,.sidebar-heading:not(:has(.sidebar-link,.sidebar-label)))'
        )].find(element => element.getClientRects().length);
        const header = document.querySelector('.site-header');
        const path = document.querySelector('.breadcrumb-home path');
        const stroke = Number(getComputedStyle(path).strokeWidth.replace('px', ''));
        const breadcrumb = baseline(crumb);
        return {
          breadcrumb,
          inset: breadcrumb - header.getBoundingClientRect().bottom,
          sidebar: sidebar ? baseline(sidebar) : null,
          // The stroke extends half its width beyond the path geometry.
          home: path.getBoundingClientRect().bottom + path.getScreenCTM().d * stroke / 2,
        };
      });
      if (route === 'showcases/') check(alignment.sidebar === null, 'Gallery has a sidebar');
      if (width >= 901) {
        breadcrumbInset ??= alignment.inset;
        check(Math.abs(alignment.inset - breadcrumbInset) <= .25,
          `${fixture} at ${width}px: breadcrumb inset ${alignment.inset}, expected ${breadcrumbInset}`);
        if (route !== 'showcases/') {
          check(alignment.sidebar !== null &&
            Math.abs(alignment.sidebar - alignment.breadcrumb) <= .25,
            `${fixture} at ${width}px: sidebar and breadcrumb baselines differ (${JSON.stringify(alignment)})`);
        }
      }
      check(Math.abs(alignment.home - alignment.breadcrumb) <= .25,
        `${fixture} at ${width}px: home icon and text baselines differ (${JSON.stringify(alignment)})`);
    }
  }
  const home = page.getByRole('navigation', { name: 'Breadcrumb', exact: true })
    .getByRole('link', { name: 'Home', exact: true });
  await home.focus();
  await page.keyboard.press('Enter');
  await page.waitForURL(root);
}
