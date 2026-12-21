for (const box of document.querySelectorAll('.page-rail ul,.ga-tree')) {
  const current = box.querySelector('[aria-current]');
  if (!current || box.scrollWidth <= box.clientWidth) continue;
  const outer = box.getBoundingClientRect(), inner = current.getBoundingClientRect();
  box.scrollLeft += inner.left - outer.left - (outer.width - inner.width) / 2;
}
