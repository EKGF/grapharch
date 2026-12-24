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
  /* What a cell says: its marked values, else its links, else its text. */
  const values = (cell) => {
    if (!cell) return ['Not stated'];
    const marked = [...cell.querySelectorAll('[data-value]')].map((value) => value.dataset.value);
    const linked = marked.length ? marked : [...cell.querySelectorAll('a')].map(text);
    return [...new Set(linked.length ? linked : [text(cell)])];
  };
  /* A cell that names only the first of its values may have any other. */
  const cut = (cell) => cell && /and \d+ more$/.test(text(cell));

  function initialize(listing, index) {
    const tables = [...listing.querySelectorAll('table')].map((table) => ({
      box: table.closest('.table-scroll') || table,
      heads: [...table.querySelectorAll('thead th')].map(text),
      rows: [...table.querySelectorAll('tbody tr')],
    }));
    const rows = tables.flatMap(({ heads, rows }) => rows.map((row) => ({ row, heads })));
    const groups = JSON.parse(listing.dataset.filters).map((name) => {
      const counts = new Map();
      for (const entry of rows) {
        const cell = entry.row.cells[entry.heads.indexOf(name)];
        entry[name] = { values: values(cell), cut: cut(cell) };
        for (const value of entry[name].values) counts.set(value, (counts.get(value) || 0) + 1);
      }
      const last = (value) => /^No(t| )/.test(value);
      const options = [...counts].sort(([a, m], [b, n]) => last(a) - last(b) || n - m || a.localeCompare(b));
      return { name, options, boxes: [] };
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
      for (const [value, count] of group.options) {
        const box = make('input', { type: 'checkbox', value, id: `ga-filter-${index}-${groups.indexOf(group)}-${group.boxes.length}` });
        group.boxes.push(box);
        options.append(make('label', { htmlFor: box.id }, box, make('span', { textContent: value }), make('span', { className: 'ga-filter-count', textContent: count })));
      }
      /* Many values are behind a button, the first ones are not. */
      const more = [...options.children].slice(8);
      if (more.length > 2) {
        for (const option of more) option.hidden = true;
        const show = make('button', { type: 'button', textContent: `${more.length} more` });
        show.addEventListener('click', () => {
          for (const option of more) option.hidden = false;
          show.remove();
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
        const fits = chosen.every(([name, set]) => entry[name].cut || entry[name].values.some((value) => set.has(value)));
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
  }
  const start = () => document.querySelectorAll('.ga-listing[data-filters]').forEach(initialize);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start);
  else start();
})();
