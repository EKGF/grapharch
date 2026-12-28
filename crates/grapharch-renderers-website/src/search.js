(()=>{'use strict';
const dialog=document.querySelector('.site-search');if(!dialog)return;
const input=dialog.querySelector('input'),status=dialog.querySelector('.site-search-status'),results=dialog.querySelector('.site-search-results');
const highlight = dialog.hasAttribute('data-search-highlight');
const indexUrl = new URL(dialog.dataset.searchIndex, location.href);
const shown = 20;
let index, opener, serial = 0;
const excerpt = (text, terms) => {
  const lower = text.toLowerCase();
  const positions = terms.map(term => lower.indexOf(term)).filter(position => position >= 0);
  const start = Math.max(0, (positions.length ? Math.min(...positions) : 0) - 60);
  return (start ? '…' : '') + text.slice(start, start + 220) + (text.length > start + 220 ? '…' : '');
};
async function search() {
  const request = ++serial;
  const query = input.value.trim().toLowerCase();
  results.replaceChildren();
  if (!query) {
    status.textContent = 'Enter words to search this site.';
    return;
  }
  const terms = query.split(/\s+/).slice(0, 8);
  status.textContent = 'Searching…';
  try {
    index ??= loadSearchIndex(indexUrl);
    const { count, pages } = await (await index).find(terms, shown);
    if (request !== serial) return;
    status.textContent = count
      ? `${count} matching ${count === 1 ? 'page' : 'pages'}${count > shown ? `; showing the first ${shown}` : ''}.`
      : 'No matching pages.';
    for (const page of pages) {
      const item = document.createElement('li'), link = document.createElement('a'), snippet = document.createElement('p');
      const target = new URL(page.route || './', indexUrl);
      if (highlight) target.searchParams.set('highlight', query);
      link.href = target.href;
      link.textContent = page.title;
      snippet.textContent = excerpt(page.text, terms);
      item.append(link, snippet);
      results.append(item);
    }
  } catch (error) {
    if (request === serial) status.textContent = error.message;
  }
}
function highlightPage() {
  const query = new URLSearchParams(location.search).get('highlight');
  const article = document.querySelector('main article');
  if (!highlight || !article || !query?.trim() || query.length > input.maxLength) return;
  const terms = query.trim().split(/\s+/).slice(0, 8)
    .sort((a, b) => b.length - a.length)
    .map(term => term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  const pattern = new RegExp(terms.join('|'), 'giu');
  const walker = document.createTreeWalker(article, NodeFilter.SHOW_TEXT, {
    acceptNode: node => node.parentElement.closest('script, style, textarea, svg, .heading-permalink')
      ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  for (let node = walker.nextNode(); node;) {
    const current = node;
    node = walker.nextNode();
    const text = current.data;
    const matches = text.matchAll(pattern);
    let match = matches.next();
    if (match.done) continue;
    const replacement = document.createDocumentFragment();
    let cursor = 0;
    while (!match.done) {
      const {index, 0: word} = match.value;
      replacement.append(text.slice(cursor, index));
      const mark = document.createElement('mark');
      mark.className = 'site-search-match';
      mark.textContent = word;
      replacement.append(mark);
      cursor = index + word.length;
      match = matches.next();
    }
    replacement.append(text.slice(cursor));
    current.replaceWith(replacement);
  }
}
highlightPage();
function open(button){opener=button||document.activeElement;if(!dialog.open)dialog.showModal();input.focus();search();}
document.querySelectorAll('.site-search-open').forEach(button=>button.addEventListener('click',()=>open(button)));
dialog.querySelector('.site-search-close').addEventListener('click',()=>dialog.close());dialog.addEventListener('keydown',event=>{if(event.key==='Escape'){event.preventDefault();dialog.close();}});dialog.addEventListener('close',()=>opener?.focus());input.addEventListener('input',search);
document.addEventListener('keydown',event=>{if((event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='k'){event.preventDefault();open();}});
})();
