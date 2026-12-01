// Run against the built code-and-data site-sections fixture at
// http://127.0.0.1:8834/ (grapharch build --offline --output OUT
// tests/fixtures/site-sections/code-and-data; serve OUT/site).
// Every section sidebar renders through the one shared sidebar tree: the
// heading, first-level item text edge, font size and current-page pill are
// identical in Documentation, Code and Data.
async (page) => {
  const base = 'http://127.0.0.1:8834/';
  await page.setViewportSize({width: 1440, height: 1000});
  const measure = async route => {
    await page.goto(base + route);
    return page.evaluate(() => {
      const sidebar = document.querySelector('.repository-sidebar');
      const textLeft = element => {
        const style = getComputedStyle(element);
        return Math.round(element.getBoundingClientRect().left + parseFloat(style.paddingLeft));
      };
      const heading = sidebar.querySelector('.repository-eyebrow');
      const first = [...sidebar.querySelectorAll('nav > ul > li > a, nav > ul > li > details > summary > a')];
      const current = sidebar.querySelector('nav a[aria-current="page"]');
      const style = element => getComputedStyle(element);
      return {
        // The heading's text, wherever its link or box starts.
        heading: (() => {
          const range = document.createRange();
          const text = document.createTreeWalker(heading, NodeFilter.SHOW_TEXT).nextNode();
          range.selectNodeContents(text);
          return {left: Math.round(range.getBoundingClientRect().left), size: style(heading).fontSize};
        })(),
        items: first.map(a => ({left: textLeft(a), size: style(a).fontSize})),
        current: current && {color: style(current).color, background: style(current).backgroundColor, weight: style(current).fontWeight},
      };
    });
  };
  const sections = {
    Documentation: await measure('docs/guide/'),
    Code: await measure('code/modules/'),
    Data: await measure('data/elements/'),
  };
  const reference = sections.Documentation;
  for (const [name, found] of Object.entries(sections)) {
    if (found.heading.left !== reference.heading.left || found.heading.size !== reference.heading.size)
      throw new Error(`${name} heading differs: ${JSON.stringify(found.heading)} vs ${JSON.stringify(reference.heading)}`);
    for (const item of found.items) {
      if (item.left !== reference.items[0].left || item.size !== reference.items[0].size)
        throw new Error(`${name} first-level item differs: ${JSON.stringify(item)} vs ${JSON.stringify(reference.items[0])}`);
    }
    if (JSON.stringify(found.current) !== JSON.stringify(reference.current))
      throw new Error(`${name} current-page pill differs: ${JSON.stringify(found.current)}`);
    if (found.heading.left !== reference.items[0].left)
      throw new Error(`${name} heading is not flush with its items`);
  }
  return sections;
}
