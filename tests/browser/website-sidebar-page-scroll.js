async (page) => {
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  // Run on a documentation page with a long navigation tree.
  await page.setViewportSize({ width: 1600, height: 600 });
  await page.locator('.site-navigation nav').locator('details').evaluateAll(nodes => nodes.forEach(node => { node.open = true; }));
  const sidebarGeometry = () => page.locator('.site-navigation').evaluate(sidebar => {
    const lastLink = [...sidebar.querySelectorAll('nav a')].at(-1);
    const documentScroller = document.scrollingElement;
    const bounds = element => element.getBoundingClientRect();
    return {
      overflow: getComputedStyle(sidebar).overflowY,
      lastLinkBottom: bounds(lastLink).bottom,
      footerTop: bounds(document.querySelector('.site-footer')).top,
      footerBottom: bounds(document.querySelector('.site-footer')).bottom,
      documentHeight: documentScroller.scrollHeight,
      documentScroll: documentScroller.scrollTop,
    };
  });
  const top = await sidebarGeometry();
  check(top.overflow === 'visible', 'Desktop sidebar must flow with the document');
  check(top.lastLinkBottom > 600, 'Fixture must extend beyond the viewport');
  check(top.footerTop >= top.lastLinkBottom, 'Footer must follow the full sidebar');
  check(Math.abs(top.footerBottom - top.documentHeight) < 2, 'Footer must finish the document');
  await page.locator('.site-navigation nav a').last().focus();
  const scrolled = await sidebarGeometry();
  check(scrolled.documentScroll > 0 && scrolled.lastLinkBottom <= 600, 'Keyboard focus must scroll the page to the last link');

  return { top, scrolled };
}
