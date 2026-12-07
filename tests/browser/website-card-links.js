async page => {
  // Run on a card landing where each visible card has a primary destination.
  const url = page.url();
  const cards = page.locator('.ga-card-group > ul > li:visible');
  const count = await cards.count();
  if (!count) throw Error('No visible cards');
  let first;
  for (const card of await cards.all()) {
    await card.scrollIntoViewIfNeeded();
    const hit = await card.evaluate(element => {
      const primary = Array.from(element.querySelectorAll('a.ga-card-primary'));
      const box = element.getBoundingClientRect();
      const point = { x: box.left + 4, y: box.top + box.height / 2 };
      const target = document.elementFromPoint(point.x, point.y);
      return {
        title: primary[0]?.textContent.trim(),
        destination: primary[0]?.href,
        count: primary.length,
        offTextTarget: target?.closest('a')?.href,
        hasLearnMore: Array.from(element.querySelectorAll('a'))
          .some(link => link.textContent.trim() === 'Learn more'),
        point,
      };
    });
    if (hit.count !== 1 || !hit.title || hit.offTextTarget !== hit.destination ||
        hit.hasLearnMore) throw Error(JSON.stringify(hit));
    first ??= { card, destination: hit.destination };
  }
  await first.card.scrollIntoViewIfNeeded();
  const rectangle = await first.card.boundingBox();
  await page.mouse.click(rectangle.x + 4, rectangle.y + rectangle.height / 2);
  await page.waitForURL(first.destination);
  await page.goto(url);
  const firstPrimary = cards.first().locator('a.ga-card-primary');
  await firstPrimary.focus();
  if (!await firstPrimary.evaluate(anchor => anchor.matches(':focus'))) {
    throw Error('The primary anchor must receive focus');
  }
  await page.keyboard.press('Enter');
  await page.waitForURL(first.destination);
  return { cards: count, destination: first.destination };
}
