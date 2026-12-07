async page => {
  // Start on an umbrella documentation page whose frontmatter hides its
  // navigation, for example Process in the Use Case Tree Method.
  const article = page.locator('.site-layout > main');
  if (await page.locator('.site-layout > .site-navigation').count()) {
    throw new Error('Fixture must hide the navigation rail');
  }

  for (const width of [1025, 1151, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    const measured = await article.evaluate(main => {
      const grid = main.parentElement;
      const style = getComputedStyle(grid);
      const content = grid.getBoundingClientRect().left +
        parseFloat(style.paddingLeft) +
        parseFloat(style.gridTemplateColumns) +
        parseFloat(style.columnGap);
      const box = main.getBoundingClientRect();
      const heading = main.querySelector('h1, .breadcrumbs');
      return {
        main: box.left,
        heading: heading.getBoundingClientRect().left,
        width: box.width,
        content,
      };
    });
    if (
      Math.abs(measured.main - measured.content) > 1 ||
      Math.abs(measured.heading - measured.content) > 1 ||
      measured.width < 400
    ) {
      throw new Error(`At ${width}px the reading column does not start in its grid track: ${JSON.stringify(measured)}`);
    }
  }
}
