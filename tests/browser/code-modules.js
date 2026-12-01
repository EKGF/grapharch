// Run against the generated catalog fixture at http://127.0.0.1:8817/.
async (page) => {
  const base = 'http://127.0.0.1:8817/';
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width:1440,height:1000});
  await page.goto(base);
  await page.getByRole('link', {name:'Code',exact:true}).click();
  if (!page.url().endsWith('/code/')) throw new Error('Code does not open its landing page');
  await page.locator('main').getByRole('link',{name:'Modules',exact:true}).click();
  if (!page.url().endsWith('/code/modules/')) throw new Error('the Code landing page does not open Modules');
  const tree = page.locator('.repository-sidebar nav[data-section$="#CodeSection"] > ul > li > details > ul').first();
  if (!await tree.isVisible()) throw new Error('module sidebar missing');
  if(await tree.getByRole('link',{name:'Modules',exact:true}).count()) throw new Error('redundant Modules branch');
  const branch = tree.locator('details').filter({has:page.getByRole('link',{name:'catalog (library)',exact:true})}).last();
  const summary = branch.locator(':scope > summary');
  await summary.focus();
  const before = await branch.evaluate(el=>el.open);
  await page.keyboard.press('Space');
  if (before === await branch.evaluate(el=>el.open)) throw new Error('module branch does not toggle by keyboard');
  await page.goto(base+'code/rust/catalog/library/modules/catalog/parser/');
  await page.locator('main').getByRole('link',{name:'catalog::parser::Token',exact:true}).click();
  if (!page.url().endsWith('/code/rust/catalog/library/struct/catalog/parser/Token/')) throw new Error('unstable item URL');
  if (!await page.locator('h1').filter({hasText:'catalog::parser::Token'}).isVisible()) throw new Error('item title missing');
  if (!await page.locator('.code-breadcrumbs').isVisible()) throw new Error('module breadcrumbs missing');
  const widths=[];
  for (const width of [2560,1440,900,390]) {
    await page.setViewportSize({width,height:1000});
    const overflow=await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth+1);
    if(overflow)throw new Error('horizontal overflow at '+width);
    widths.push({width,overflow});
  }
  await page.setViewportSize({width:1440,height:1000});
  await page.goto(base+'code/modules/');
  await page.screenshot({path:'output/code-reference-review/modules-desktop.png'});
  if(errors.length)throw new Error(errors.join('\n'));
  return {widths,errors,keyboard:true,canonicalItem:true};
}
