// Searches two indexes of one website, that of the texts and that of the
// words, for the same words: node - <folder> <folder>. `loadSearchIndex` is
// before this text.
const { readFileSync } = require('node:fs');
const { pathToFileURL, fileURLToPath } = require('node:url');
const { deepStrictEqual } = require('node:assert');

const read = address => readFileSync(fileURLToPath(address), 'utf8');
globalThis.fetch = async address => ({ ok: true, json: async () => JSON.parse(read(address)) });

(async () => {
  const [texts, words] = process.argv.slice(2).map(folder => pathToFileURL(`${folder}/search-index.json`));
  const pages = JSON.parse(read(texts));
  if (!Array.isArray(pages) || Array.isArray(JSON.parse(read(words)))) throw new Error('The indexes need different forms');
  const lower = text => text.toLowerCase();
  // Every part of up to four characters of every word, and every word.
  const parts = new Set();
  for (const page of pages) {
    for (const word of lower(`${page.title} ${page.text}`).split(/\s+/).filter(Boolean)) {
      parts.add(word);
      for (let start = 0; start < word.length; start += 1)
        for (let size = 1; size <= 4; size += 1) parts.add(word.slice(start, start + size));
    }
  }
  const single = [...parts];
  const queries = [...single.map(part => [part]), ...single.map((part, at) => [part, single[(at * 7 + 3) % single.length]]), ['nowhere-at-all']];
  const both = [await loadSearchIndex(texts), await loadSearchIndex(words)];
  let found = 0;
  for (const terms of queries) {
    const [first, second] = await Promise.all(both.map(index => index.find(terms, pages.length)));
    deepStrictEqual(second, first, terms.join(' '));
    // What the search has always found: each term in the title or the text.
    const expected = pages.filter(page => terms.every(term => lower(page.title).includes(term) || lower(page.text).includes(term)));
    deepStrictEqual(first.pages.map(page => page.route).sort(), expected.map(page => page.route).sort(), terms.join(' '));
    found += first.count;
  }
  console.log(`${queries.length} searches, ${found} pages`);
})().catch(error => { console.error(error); process.exitCode = 1; });
