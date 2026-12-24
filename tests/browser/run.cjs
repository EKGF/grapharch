// Runs one browser check on one or more pages:
//   node tests/browser/run.cjs <check.js> <url>...
// See docs/other/contribute/ai-agents.md for what it needs.
const { readFileSync } = require('node:fs');
const { chromium } = require('playwright-core');

(async () => {
  const [file, ...urls] = process.argv.slice(2);
  if (!file || !urls.length) {
    console.error('usage: node tests/browser/run.cjs <check.js> <url>...');
    process.exitCode = 2;
    return;
  }
  // Each check is one function of a Playwright page, after its comments.
  const source = readFileSync(file, 'utf8').replace(/^\/\/.*$/gm, '').trim().replace(/;$/, '');
  const check = eval(source);
  const browser = await chromium.launch({ channel: 'chrome' });
  for (const url of urls) {
    const context = await browser.newContext();
    try {
      const page = await context.newPage();
      await page.goto(url);
      const result = await check(page);
      console.log(`ok ${file} ${url}`, result ?? '');
    } catch (error) {
      console.error(`FAILED ${file} ${url}: ${error.message}`);
      process.exitCode = 1;
    } finally {
      await context.close();
    }
  }
  await browser.close();
})();
