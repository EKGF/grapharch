// The pages that have the words of a reader. `search-index.json` has the
// text of every page or, of a large website, every word with its pages. Both
// find the same pages: a word that is part of another one is found too.
const loadSearchIndex = async url => {
  const load = async address => {
    const response = await fetch(address);
    if (!response.ok) throw new Error('Search index could not be loaded.');
    return response.json();
  };
  const data = await load(url);
  const wrong = () => { throw new Error('Search index is invalid.'); };
  let pages, pagesWith, text;
  if (Array.isArray(data)) {
    if (data.length > 10000 || data.some(page => typeof page.title !== 'string' || typeof page.route !== 'string' || typeof page.text !== 'string')) wrong();
    pages = data;
    const lower = data.map(page => page.text.toLowerCase());
    pagesWith = term => lower.map(page => page.includes(term));
    text = async number => data[number].text;
  } else {
    if (!Array.isArray(data.pages) || !Array.isArray(data.texts) || typeof data.words !== 'string' || typeof data.found !== 'string') wrong();
    pages = data.pages.map(([title, route]) => ({ title, route }));
    const words = data.words.split('\n');
    const found = data.found.split('\n');
    pagesWith = term => {
      const marked = new Uint8Array(pages.length);
      words.forEach((word, line) => {
        if (!word.includes(term)) return;
        let page = 0;
        for (const gap of found[line].split(' ')) {
          page += parseInt(gap, 36);
          marked[page] = 1;
        }
      });
      return marked;
    };
    const files = new Map();
    text = async number => {
      const file = data.texts.findLastIndex(first => first <= number);
      if (!files.has(file)) files.set(file, load(new URL(`grapharch-parts/search-${file}.json`, url)));
      try {
        return (await files.get(file))[number - data.texts[file]];
      } catch {
        // The page is found; only its excerpt is missing.
        files.delete(file);
        return '';
      }
    };
  }
  return {
    // The number of pages that have every term, and the first of them.
    async find(terms, most) {
      const inText = terms.map(pagesWith);
      const matches = [];
      pages.forEach((page, number) => {
        const title = page.title.toLowerCase();
        let score = 0;
        for (const [index, term] of terms.entries()) {
          if (title.includes(term)) score += 10;
          else if (inText[index][number]) score += 1;
          else return;
        }
        matches.push({ page, number, score });
      });
      matches.sort((a, b) => b.score - a.score || a.page.title.localeCompare(b.page.title) || a.page.route.localeCompare(b.page.route));
      return {
        count: matches.length,
        pages: await Promise.all(matches.slice(0, most).map(async ({ page, number }) => ({ title: page.title, route: page.route, text: await text(number) }))),
      };
    },
  };
};
