/* Lets readers choose the rows of a list by the values of its columns. The
   controls are made here, so that without a script all rows simply show. */
(() => {
  if (window.grapharchListings) return;
  window.grapharchListings = true;
  const make = (name, props, ...children) => {
    const element = Object.assign(document.createElement(name), props);
    element.append(...children);
    return element;
  };
  const text = (element) => element.textContent.replace(/\s+/g, ' ').trim();
  /* What a cell says, which is more than it shows when it names only the
     first of its values. What says that there is no value is not one. */
  const values = (cell) => {
    const marked = cell?.querySelector('[data-values]')?.dataset ?? { values: '[]', none: 'Not stated' };
    const found = JSON.parse(marked.values).map((name) => ({ name, key: `+${name}` }));
    if (marked.none) found.push({ name: marked.none, key: `-${marked.none}`, none: true });
    return found;
  };

  function initialize(listing, index) {
    const tables = [...listing.querySelectorAll('table')].map((table) => ({
      box: table.closest('.table-scroll') || table,
      heads: [...table.querySelectorAll('thead th')].map(text),
      rows: [...table.querySelectorAll('tbody tr')],
    }));
    const rows = tables.flatMap(({ heads, rows }) => rows.map((row) => ({ row, heads })));
    const groups = JSON.parse(listing.dataset.filters).map((name) => {
      const options = new Map();
      for (const entry of rows) {
        const found = values(entry.row.cells[entry.heads.indexOf(name)]);
        entry[name] = new Set(found.map(({ key }) => key));
        for (const key of entry[name]) {
          if (!options.has(key)) options.set(key, { ...found.find((value) => value.key === key), count: 0 });
          options.get(key).count += 1;
        }
      }
      const ordered = [...options.values()].sort((a, b) => Boolean(a.none) - Boolean(b.none) || b.count - a.count || a.name.localeCompare(b.name));
      return { name, options: ordered, boxes: [] };
    }).filter(({ options }) => options.length > 1);
    if (!groups.length) return;

    const status = make('p', { className: 'ga-filter-status' });
    status.setAttribute('role', 'status');
    const clear = make('button', { type: 'button', textContent: 'Show all', hidden: true });
    const filter = make('div', { className: 'ga-filter' });
    filter.setAttribute('role', 'group');
    filter.setAttribute('aria-label', 'Choose rows');
    for (const group of groups) {
      const options = make('div', { className: 'ga-filter-options' });
      for (const { name, key, count } of group.options) {
        const box = make('input', { type: 'checkbox', value: key, id: `ga-filter-${index}-${groups.indexOf(group)}-${group.boxes.length}` });
        group.boxes.push(box);
        options.append(make('label', { htmlFor: box.id }, box, make('span', { textContent: name }), make('span', { className: 'ga-filter-count', textContent: count })));
      }
      /* Many values are behind a button, the first ones are not. */
      const more = [...options.children].slice(8);
      if (more.length > 2) {
        for (const option of more) option.hidden = true;
        const show = make('button', { type: 'button', textContent: `${more.length} more` });
        group.open = () => {
          for (const option of more) option.hidden = false;
          show.remove();
        };
        show.addEventListener('click', () => {
          group.open();
          more[0].querySelector('input').focus();
        });
        options.append(show);
      }
      filter.append(make('fieldset', {}, make('legend', { textContent: group.name }), options));
    }
    filter.append(make('div', { className: 'ga-filter-end' }, status, clear));

    const apply = () => {
      const chosen = groups.map(({ name, boxes }) => [name, new Set(boxes.filter((box) => box.checked).map((box) => box.value))]).filter(([, set]) => set.size);
      let shown = 0;
      for (const entry of rows) {
        const fits = chosen.every(([name, set]) => [...set].some((key) => entry[name].has(key)));
        entry.row.hidden = !fits;
        shown += fits;
      }
      for (const { box, rows } of tables) box.hidden = rows.length > 0 && rows.every((row) => row.hidden);
      status.textContent = `${shown} of ${rows.length} rows shown`;
      clear.hidden = !chosen.length;
    };
    filter.addEventListener('change', apply);
    clear.addEventListener('click', () => {
      for (const { boxes } of groups) for (const box of boxes) box.checked = false;
      apply();
      groups[0].boxes[0].focus();
    });
    listing.prepend(filter);
    apply();
    /* A browser that goes back ticks the boxes again, but after this. */
    window.addEventListener('pageshow', () => {
      for (const { boxes, open } of groups) if (open && boxes.some((box) => box.checked && box.parentElement.hidden)) open();
      apply();
    });
  }
  const start = () => document.querySelectorAll('.ga-listing[data-filters]').forEach(initialize);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start);
  else start();
})();
