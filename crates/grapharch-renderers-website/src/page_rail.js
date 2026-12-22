{
const middle = (box) => box.top + box.height / 2;
/* States on `frame` on which sides `box` has more than it shows. */
const more = (frame, box) => {
  const rest = box.scrollWidth - box.clientWidth - box.scrollLeft;
  frame.dataset.more = [box.scrollLeft > 4 && 'before', rest > 4 && 'after'].filter(Boolean).join(' ');
};
/* Shows the current entry of a scrolling rail. */
for (const box of document.querySelectorAll('.page-rail ul')) {
  const frame = box.closest('.page-rail');
  const current = box.querySelector('[aria-current]');
  const show = () => {
    if (current && box.scrollWidth > box.clientWidth) {
      const outer = box.getBoundingClientRect(), inner = current.getBoundingClientRect();
      box.scrollLeft += inner.left - outer.left - (outer.width - inner.width) / 2;
    }
    more(frame, box);
  };
  box.addEventListener('scroll', () => more(frame, box), { passive: true });
  new ResizeObserver(show).observe(box);
}
for (const tree of document.querySelectorAll('.ga-tree')) {
  const list = tree.querySelector('ul');
  const current = tree.querySelector('[aria-current]');
  if (!list || !current) continue;
  /* Narrows each name that wraps to its longest line. */
  const narrow = () => {
    const items = [...list.querySelectorAll('a,strong')];
    for (const item of items) item.style.width = '';
    const widths = items.map((item) => {
      const text = document.createRange();
      text.selectNodeContents(item);
      const style = getComputedStyle(item);
      return Math.ceil(text.getBoundingClientRect().width + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight)) + 1;
    });
    items.forEach((item, index) => { item.style.width = `${widths[index]}px`; });
  };
  /* Bends each branch away from the level of its parent. */
  const bend = () => {
    for (const item of list.querySelectorAll('li li')) {
      const off = middle(item.getBoundingClientRect()) - middle(item.parentElement.getBoundingClientRect());
      item.dataset.bend = Math.abs(off) < 12 ? 'level' : off < 0 ? 'up' : 'down';
    }
  };
  /* Starts at the first column from which the current item and what is
     directly beneath it fit, so that no name is cut. */
  const place = () => {
    const beneath = current.parentElement.querySelectorAll(':scope>ul>li>a');
    const end = Math.max(...[current, ...beneath].map((item) => item.getBoundingClientRect().right));
    const above = [];
    for (let item = current.parentElement; item && item !== tree; item = item.parentElement)
      if (item.matches('li')) above.unshift(item.firstElementChild);
    const inset = 44;
    if (end - list.getBoundingClientRect().left + 16 <= tree.clientWidth) return;
    const first = above.slice(1).find((item) => end - item.getBoundingClientRect().left + 2 * inset <= tree.clientWidth) || current;
    tree.scrollLeft += first.getBoundingClientRect().left - tree.getBoundingClientRect().left - inset;
  };
  const draw = () => { narrow(); bend(); place(); more(tree, tree); };
  draw();
  document.fonts.ready.then(draw);
  tree.addEventListener('scroll', () => more(tree, tree), { passive: true });
  new ResizeObserver(() => { bend(); more(tree, tree); }).observe(list);
  new ResizeObserver(() => more(tree, tree)).observe(tree);
}
}
