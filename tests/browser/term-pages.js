// For the page of an RDF file whose terms follow on more pages, such as an
// ontology with 1,200 classes.
async (page) => {
  const assert = (condition, message) => { if (!condition) throw new Error(message); };
  const home = new URL('.', page.url()).href;
  const listed = await page.locator('main li:has([id^="term:"])').evaluateAll(items => items.map(item => ({
    anchor: item.querySelector('[id^="term:"]').id,
    href: item.querySelector('a[href]').href,
  })));
  const moved = listed.find(term => term.href.includes('/terms-2/'));
  assert(moved, 'no term is on a second page');
  const there = `${new URL('.', moved.href).href}#${moved.anchor}`;
  const heading = new URL(moved.href).hash;
  const arrives = async (address, expected, what) => {
    await page.goto('about:blank');
    await page.goto(address);
    await page.waitForURL(expected, {timeout: 10000})
      .catch(() => { throw new Error(`${what} leads to ${page.url()}, not to ${expected}`); });
    const anchor = decodeURIComponent(new URL(expected).hash.slice(1));
    assert(await page.locator(`[id="${anchor}"]`).count() === 1, `${what}: the term is not there`);
  };
  await arrives(`${home}#${moved.anchor}`, there, 'the address on the page of the file');
  // The addresses as they were when the term was still on the first page.
  await arrives(`${home}terms-1/#${moved.anchor}`, there, 'the address of a term that moved');
  await arrives(`${home}terms-1/index.html#${moved.anchor}`, there, 'the same address with its file name');
  await arrives(`${home}terms-1/${heading}`, moved.href, 'the address of its heading');
  await arrives(there, there, 'its own address');
  // A term that no page has stays at the list and does not go round.
  await page.goto('about:blank');
  await page.goto(`${home}terms-1/#term:no-such-term`);
  await page.waitForURL(`${home}#term:no-such-term`, {timeout: 10000});
  await page.waitForTimeout(300);
  assert(page.url() === `${home}#term:no-such-term`, 'an unknown term does not stay at the list');
  // Without scripts, the name in the list is an ordinary link to the term.
  const context = await page.context().browser().newContext({javaScriptEnabled: false});
  const plain = await context.newPage();
  await plain.goto(`${home}#${moved.anchor}`);
  await plain.locator(`main li:has([id="${moved.anchor}"]) a[href]`).first().click();
  await plain.waitForURL(moved.href, {timeout: 10000});
  await context.close();
  return {fromFile: true, moved: true, unknown: true, withoutScripts: true};
}
