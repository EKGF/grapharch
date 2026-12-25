// Open the overview of a use case, story, outcome, persona or data element
// first, in a website of any theme.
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
      const measured = await tab.evaluate(() => {
        const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
        const over = (colors) => {
          canvas.clearRect(0, 0, 1, 1);
          for (const color of colors) { canvas.fillStyle = color; canvas.fillRect(0, 0, 1, 1); }
          return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3);
        };
        const backgrounds = (element) => {
          const colors = [];
          for (let at = element; at; at = at.parentElement) colors.unshift(getComputedStyle(at).backgroundColor);
          return ['#fff', ...colors];
        };
        const light = (color) => {
          const [r, g, b] = color.map((c) => (c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const contrast = (element) => {
          const behind = backgrounds(element);
          const [a, b] = [light(over(behind)), light(over([...behind, getComputedStyle(element).color]))].sort((x, y) => y - x);
          return (a + 0.05) / (b + 0.05);
        };
        const rows = [...document.querySelectorAll('.ga-relations > ul > li')].map((row) => {
          const [name, means, things] = [row.querySelector('strong'), row.querySelector('em'), row.querySelector('ul')];
          const [n, m, t] = [name, means, things].map((element) => element.getBoundingClientRect());
          return { named: name.textContent, beside: n.right <= t.left && Math.abs(n.top - t.top) < 12, above: m.bottom <= t.top + 1 && n.bottom <= m.top + 4, inside: t.right <= innerWidth };
        });
        const told = document.querySelector('.ga-sentence');
        const paragraph = told?.querySelector('p');
        const style = told && getComputedStyle(paragraph);
        const row = document.querySelector('.ga-relations > ul > li > ul > li');
        const sentence = told && {
          larger: parseFloat(style.fontSize) / parseFloat(getComputedStyle(row).fontSize),
          italic: style.fontStyle === 'italic',
          full: style.color === getComputedStyle(document.querySelector('.ga-relations strong')).color && contrast(paragraph) >= 7,
          bar: parseFloat(getComputedStyle(told).borderLeftWidth) >= 3,
          fill: getComputedStyle(told).backgroundColor,
          marks: ['::before', '::after'].map((mark) => getComputedStyle(paragraph, mark).content).join(' '),
          written: /^\s*\u201c|\u201d\s*$/.test(told.textContent),
          first: told.getBoundingClientRect().bottom <= document.querySelector('.ga-relations').getBoundingClientRect().top,
        };
        const read = [...document.querySelectorAll('.title-badge, .ga-relations em, .ga-relations a, .ga-sentence a')].map((element) => [element.textContent.trim(), contrast(element)]);
        return {
          rows,
          sentence,
          faint: read.filter(([, ratio]) => ratio < 4.5),
          phases: [...document.querySelectorAll('[class*=title-phase-]')].every((badge) => badge.querySelector('.title-phase')?.textContent.trim()),
          overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
        };
      });
      check(!measured.overflow, `Horizontal overflow at ${viewport}`);
      check(measured.rows.length > 0, `The overview has no rows at ${viewport}`);
      check(!measured.faint.length, `Hard to read at ${viewport}: ${JSON.stringify(measured.faint)}`);
      check(measured.phases, `A phase is a colour only at ${viewport}`);
      if (measured.sentence) {
        const { larger, italic, full, bar, fill, marks, written, first } = measured.sentence;
        const said = `the sentence of the story at ${viewport}: ${JSON.stringify(measured.sentence)}`;
        check(larger >= 1.15 && italic && full && bar && first, `Not the first thing to see, ${said}`);
        check(fill === 'rgba(0, 0, 0, 0)', `A fill behind ${said}`);
        check(marks === '"\u201c" / "" "\u201d" / ""' && !written, `Quotation marks that are read aloud in ${said}`);
      }
      for (const row of measured.rows) {
        check(row.inside, `${row.named} is wider than the window at ${viewport}`);
        check(width < 500 ? row.above : row.beside, `${row.named} is laid out wrong at ${viewport}`);
      }
    }
  }
  await tab.close();
  return 'The rows have two columns on wide pages and are stacked on phones, and a sentence stands out';
}
