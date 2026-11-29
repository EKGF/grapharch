async page => {
  const check = (value,message) => { if(!value) throw new Error(message); };
  const results=[];
  for(const width of [2560,1920,1440,900,390]) {
    await page.setViewportSize({width,height:1000});
    const measured=await page.evaluate(()=>{
      const article=document.querySelector('.repository-content main article');
      const fixture=document.createElement('div');fixture.className='prose-width-fixture';
      const text='A long explanation with enough words to wrap consistently across a wide documentation page. '.repeat(12);
      for(const name of ['p','ul','ol','blockquote','dl','pre','table']) {
        const block=document.createElement(name);
        if(name==='ul'||name==='ol') {const item=document.createElement('li');item.textContent=text;block.append(item);}
        else if(name==='dl'){const term=document.createElement('dt'),definition=document.createElement('dd');term.textContent='Definition';definition.textContent=text;block.append(term,definition);}
        else if(name==='table'){const row=block.insertRow();row.insertCell().textContent='A table remains able to use the article width.';}
        else block.textContent=text;
        fixture.append(block);
      }
      article.append(fixture);
      const box=node=>{const r=node.getBoundingClientRect();return{left:r.left,right:r.right,width:r.width}};
      const blocks=Object.fromEntries([...fixture.children].map(node=>[node.tagName.toLowerCase(),box(node)]));
      const result={article:box(article),blocks,overflow:document.documentElement.scrollWidth>innerWidth};
      fixture.remove();return result;
    });
    for(const tag of ['ul','ol','blockquote','dl']) {
      check(Math.abs(measured.blocks[tag].right-measured.blocks.p.right)<2,`${tag} extends past prose at ${width}: ${measured.blocks[tag].right} vs ${measured.blocks.p.right}`);
    }
    for(const tag of ['pre','table']) check(measured.blocks[tag].width>=measured.article.width-2,`${tag} was narrowed to the prose width at ${width}`);
    check(!measured.overflow,`document overflow at ${width}`);
    results.push({width,...measured});
  }
  await page.setViewportSize({width:1440,height:1000});
  return results;
}
