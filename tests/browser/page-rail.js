// Open the overview of a use case in a website of either theme first. The
// theme decides the width of the page; the rail follows from that width.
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
      await tab.waitForFunction(() => document.querySelector('.page-rail')?.dataset.more !== undefined);
      const measured = await tab.evaluate(() => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        const layout = document.querySelector('.site-layout,.repository-frame');
        const list = document.querySelector('.page-rail ul');
        const [rail, content, main, current] = ['.page-rail', '.railed-content', 'main', '.page-rail [aria-current]'].map(box);
        return {
          beside: rail.right <= content.left,
          content: content.width,
          unused: layout.getBoundingClientRect().right - parseFloat(getComputedStyle(layout).paddingRight) - main.right,
          clear: !document.body.hasAttribute('data-content-edge-rule') || innerWidth < 1440 || main.right - content.right >= 16,
          visible: current.left >= rail.left - 1 && current.right <= rail.right + 1,
          scrolls: list.scrollWidth > list.clientWidth,
          more: document.querySelector('.page-rail').dataset.more,
          scrollbar: getComputedStyle(list).scrollbarWidth,
          overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
          notes: [...document.querySelectorAll('.sidebar-note')].every((note) => getComputedStyle(note).display === 'block'),
        };
      });
      check(!measured.overflow, `Horizontal overflow at ${viewport}`);
      check(measured.visible, `The current part is out of view at ${viewport}`);
      check(measured.notes, `Sidebar notes share a line with names at ${viewport}`);
      check(measured.unused < 2, `A page without an outline leaves ${measured.unused}px unused at ${viewport}`);
      check(measured.clear, `The content touches the edge rule at ${viewport}`);
      if (width >= 1280) {
        check(measured.beside && measured.content > 600, `The rail is not beside the content at ${viewport}`);
      } else {
        check(!measured.beside, `The rail leaves too little room at ${viewport}`);
        check(measured.scrolls === (measured.more !== ''), `Hidden parts are not announced at ${viewport}`);
        check(measured.scrollbar === 'none', `The strip has a scrollbar at ${viewport}`);
      }
    }
  }
  await tab.close();
  return 'The rail is beside the content on desktops and a strip elsewhere';
}
