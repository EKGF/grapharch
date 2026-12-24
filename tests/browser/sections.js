// Open a section page of a use case first: its outcomes, personas, stories,
// dependencies or quality. A list with filters is also used by keyboard.
async (page) => {
  const url = page.url();
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  const tab = await page.context().newPage();
  const done = new Set();
  for (const width of [1920, 1440, 1000, 768, 390]) {
    for (const scheme of ['light', 'dark']) {
      const at = `${width}px/${scheme}`;
      await tab.emulateMedia({ colorScheme: scheme });
      await tab.setViewportSize({ width, height: 1000 });
      await tab.goto(url);
      const found = await tab.evaluate(() => {
        const box = (element) => element.getBoundingClientRect();
        const wide = (element) => element.scrollWidth - element.clientWidth;
        const visible = (element) => element.checkVisibility();
        const parse = (color) => {
          const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
          canvas.fillStyle = color;
          canvas.fillRect(0, 0, 1, 1);
          return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3);
        };
        const light = (color) => {
          const [r, g, b] = parse(color).map((c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const contrast = (a, b) => { const [x, y] = [light(a), light(b)]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
        /* The first ancestor with a background of its own is behind it. */
        const behind = (element) => {
          for (let at = element; at; at = at.parentElement) {
            const color = getComputedStyle(at).backgroundColor;
            if (!/, 0\)$|transparent/.test(color)) return color;
          }
          return 'white';
        };
        const measures = [...document.querySelectorAll('.ga-measure')].filter(visible);
        const diagram = document.querySelector('.ga-surroundings');
        const boxes = diagram && visible(diagram) ? [...diagram.querySelectorAll('li li > a, :scope > p')].map(box) : [];
        return {
          overflow: wide(document.documentElement),
          measures: measures.length,
          silent: measures.filter((measure) => !measure.querySelector('.ga-measure-text').textContent.trim()).length,
          heads: Math.min(21, ...[...document.querySelectorAll('main th')].map((head) => contrast(getComputedStyle(head).color, behind(head)))),
          pale: Math.min(...measures.map((measure) => contrast(getComputedStyle(measure.querySelector('.ga-measure-text')).color, behind(measure)))),
          loose: [...document.querySelectorAll('main table')].filter((table) => visible(table) && !table.closest('.table-scroll')).length,
          escaped: [...document.querySelectorAll('.ga-score > ul > li, .ga-filter, .ga-surroundings')].filter((element) => visible(element) && wide(element) > 1).length,
          diagram: Boolean(diagram),
          drawn: boxes.length > 0,
          middle: diagram && boxes.length ? contrast(getComputedStyle(diagram.querySelector(':scope > p > strong')).color, getComputedStyle(diagram.querySelector(':scope > p')).backgroundColor) : 21,
          overlap: boxes.some((a, i) => boxes.some((b, j) => i < j && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1)),
          filters: document.querySelectorAll('.ga-filter').length,
        };
      });
      check(found.overflow <= 0, `The page scrolls sideways by ${found.overflow}px at ${at}`);
      check(!found.silent, `${found.silent} bars have no text at ${at}`);
      check(found.heads >= 4.5, `The head of a table has contrast ${found.heads.toFixed(2)} at ${at}`);
      check(!found.measures || found.pale >= 4.5, `The text of a bar has contrast ${found.pale.toFixed(2)} at ${at}`);
      check(!found.loose, `A table does not scroll within itself at ${at}`);
      check(!found.escaped, `Something is cut at ${at}`);
      check(!found.overlap, `Boxes overlap at ${at}`);
      check(found.middle >= 4.5, `The middle has contrast ${found.middle.toFixed(2)} at ${at}`);
      if (found.diagram) {
        check(found.drawn || width <= 1000, `The diagram is not drawn at ${at}`);
        check(!found.drawn || width > 390, `The diagram is drawn at ${at}`);
        done.add('diagram');
      }
      if (found.measures) done.add('bars');
      if (!found.filters) continue;

      const state = () => tab.evaluate(() => {
        const rows = [...document.querySelectorAll('.ga-listing tbody tr')];
        return {
          rows: rows.length,
          shown: rows.flatMap((row, index) => row.checkVisibility() ? [index] : []),
          status: document.querySelector('.ga-filter [role=status]').textContent,
          ring: getComputedStyle(document.activeElement.closest('label') ?? document.activeElement).outlineStyle,
        };
      });
      const all = await state();
      check(all.shown.length === all.rows, `Rows are hidden at first at ${at}`);
      // What the page states about each row, whatever its cells show.
      const groups = await tab.evaluate(() => [...document.querySelectorAll('.ga-filter fieldset')].map((group) => {
        const name = group.querySelector('legend').textContent;
        const options = [...group.querySelectorAll('label')].map((label) => ({
          id: label.htmlFor,
          name: label.children[1].textContent,
          count: Number(label.querySelector('.ga-filter-count').textContent),
        }));
        const rows = [...document.querySelectorAll('.ga-listing tbody tr')].map((row) => {
          const heads = [...row.closest('table').querySelectorAll('thead th')].map((head) => head.textContent.trim());
          const stated = row.cells[heads.indexOf(name)].querySelector('[data-values]').dataset;
          return [...JSON.parse(stated.values), ...(stated.none ? [stated.none] : [])];
        });
        return { name, options, rows };
      }));
      const expect = async (chosen, what) => {
        const fits = (row) => chosen.every(([group, names]) => names.some((name) => group.rows[row].includes(name)));
        const wanted = [...Array(all.rows).keys()].filter(fits);
        const found = await state();
        check(`${found.shown}` === `${wanted}`, `${what} shows the rows ${found.shown}, not ${wanted}, at ${at}`);
        check(found.status === `${wanted.length} of ${all.rows} rows shown`, `The status is ${found.status} at ${at}`);
      };
      const press = async (option) => { await tab.locator(`[id="${option.id}"]`).focus(); await tab.keyboard.press('Space'); };

      // By keyboard only: every choice, two of one kind, and one of each kind.
      const [first] = groups;
      await tab.locator(`[id="${first.options[1].id}"]`).focus();
      await tab.keyboard.press('Shift+Tab');
      check((await state()).ring !== 'none', `A choice does not show its focus at ${at}`);
      for (const more of await tab.locator('.ga-filter-options > button').all()) await more.press('Enter');
      for (const group of groups) {
        for (const option of group.options) {
          await press(option);
          await expect([[group, [option.name]]], `${group.name}: ${option.name}`);
          check((await state()).shown.length === option.count, `${option.name} does not have ${option.count} rows at ${at}`);
          await press(option);
        }
        const [one, two] = group.options;
        await press(one);
        await press(two);
        await expect([[group, [one.name, two.name]]], `${one.name} or ${two.name}`);
        await press(one);
        await press(two);
      }
      for (const group of groups) await press(group.options[0]);
      const both = groups.map((group) => [group, [group.options[0].name]]);
      await expect(both, 'One of each kind');

      // A browser that goes back keeps the choice, and so must the rows.
      await tab.goto(new URL('../../', url).href);
      await tab.goBack({ waitUntil: 'load' });
      const kept = await tab.evaluate(() => [...document.querySelectorAll('.ga-filter :checked')].map((box) => box.id));
      await expect(groups.map((group) => [group, group.options.filter(({ id }) => kept.includes(id)).map(({ name }) => name)]).filter(([, names]) => names.length), 'After Back, what is ticked');
      if (kept.length) {
        done.add('choices after Back');
        await tab.getByRole('button', { name: 'Show all' }).press('Enter');
      }
      check((await state()).shown.length === all.rows, `Not all rows are back at ${at}`);
      done.add('filters');
    }
  }
  await tab.close();

  // Without a script there are no controls, and every row shows.
  const context = await page.context().browser().newContext({ javaScriptEnabled: false });
  const plain = await context.newPage();
  await plain.goto(url);
  check(await plain.locator('.ga-filter').count() === 0, 'Filters show without a script');
  const rows = plain.locator('main tbody tr');
  for (let row = 0; row < await rows.count(); row += 1) {
    check(await rows.nth(row).isVisible(), `Row ${row + 1} is hidden without a script`);
  }
  await context.close();
  return `${[...done].join(', ') || 'a page'} at all widths`;
}
