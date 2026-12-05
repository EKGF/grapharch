async (page) => {
  await page.evaluate(() => localStorage.setItem('grapharch:color-scheme', 'light'));
  await page.reload();
  const code = page.locator('pre code').first();
  const source = await code.innerText();
  const read = () => code.evaluate(element => {
    const rgb = value => value.match(/[\d.]+/g).slice(0, 3).map(Number);
    const luminance = color => color.map(value => {
      value /= 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    }).reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index], 0);
    const panel = rgb(getComputedStyle(element.closest('pre')).backgroundColor);
    const tokens = [...element.querySelectorAll('span')].map(span => rgb(getComputedStyle(span).color));
    const contrasts = tokens.map(color => (Math.max(luminance(color), luminance(panel)) + 0.05) / (Math.min(luminance(color), luminance(panel)) + 0.05));
    return { panel, tokens, contrasts };
  });
  const light = await read();
  await page.locator('button.color-scheme-toggle').click();
  const dark = await read();
  if (dark.panel.some(channel => channel > 60)) throw new Error('dark code panel is still light');
  if (!dark.tokens.length || dark.contrasts.some(value => value < 4.5)) throw new Error('dark tokens have insufficient contrast');
  if (JSON.stringify(light.tokens) === JSON.stringify(dark.tokens)) throw new Error('syntax colours did not change');
  if (await code.innerText() !== source) throw new Error('theme switching changed code text');
  await page.reload();
  if (JSON.stringify((await read()).panel) !== JSON.stringify(dark.panel)) throw new Error('dark code scheme was not retained');
  await page.emulateMedia({media: 'print'});
  const printed = await read();
  if (JSON.stringify(printed.tokens) !== JSON.stringify(light.tokens)) throw new Error('print did not retain light syntax colours');
  await page.emulateMedia({media: 'screen'});
  await page.setViewportSize({width: 1440, height: 1000});
  await code.scrollIntoViewIfNeeded();
  await page.screenshot({path: 'output/playwright/dark-code-blocks.png', fullPage: true});
  await page.locator('button.color-scheme-toggle').click();
  if (JSON.stringify((await read()).tokens) !== JSON.stringify(light.tokens)) throw new Error('light palette did not round-trip');
  return {pass: true, light: light.panel, dark: dark.panel, minimumDarkContrast: Math.min(...dark.contrasts)};
}
