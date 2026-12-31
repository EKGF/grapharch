async page => {
  // Run on a project page with a card group: cards in one row start level.
  const measured = [];
  for (const width of [1440, 1000, 390]) {
    await page.setViewportSize({ width, height: 1000 });
    const groups = await page.locator('.project-section .ga-card-group > ul:visible')
      .evaluateAll(lists => lists.map(list => {
        const top = list.getBoundingClientRect().top;
        return [...list.children].map(card => ({
          row: card.offsetTop,
          margin: parseFloat(getComputedStyle(card).marginTop),
          offset: card.getBoundingClientRect().top - top,
        }));
      }));
    if (!groups.length) throw Error('The page needs a card group in a project section');
    for (const cards of groups) {
      if (cards.some(card => card.margin !== 0)) {
        throw Error(`${width}: cards do not start level: ${JSON.stringify(cards)}`);
      }
    }
    measured.push({ width, groups: groups.map(cards => cards.length) });
  }
  return measured;
}
