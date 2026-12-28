// What the pages of the website have in common. A page calls it where it is
// needed, so that everything runs at the moment it would run on the page.
const graphArch = (() => {
  'use strict';
  const parts = new Map();
  return {
    // Hands over the HTML of a part; the file of the part calls it.
    part(name, html) { parts.set(name, html); },
    // Replaces the short form of a part, which is before the calling script.
    // `prefix` is the path to the website root; `state` has what only this
    // page has: its current links and open branches, by position.
    fill(name, prefix, state) {
      const script = document.currentScript;
      const short = script.previousElementSibling;
      if (!parts.has(name)) return;
      const template = document.createElement('template');
      template.innerHTML = parts.get(name);
      const whole = template.content;
      for (const link of whole.querySelectorAll('[href^="~/"]')) {
        link.setAttribute('href', prefix + link.getAttribute('href').slice(2) || './');
      }
      const links = whole.querySelectorAll('a');
      for (const [index, value] of Object.entries(state.current ?? {})) {
        links[index].setAttribute('aria-current', value);
      }
      const branches = whole.querySelectorAll('details');
      for (const index of state.open ?? []) branches[index].open = true;
      // The outline of the page stays beneath the link to the page.
      const outline = short.querySelector('.integrated-outline');
      if (outline) {
        const current = whole.querySelector('a[aria-current="page"]');
        if (current) current.after(outline);
        else whole.append(outline);
      }
      short.replaceWith(whole);
      script.remove();
    },
  };
})();
