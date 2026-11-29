(()=>{
 const root=document.querySelector('[data-repository-project]'),handle=document.getElementById('sidebar-resize');
 if(!handle)return;
 const key='grapharch:sidebar-width:'+root.dataset.repositoryProject;
 const saved=localStorage.getItem(key);
 let preferred=saved===null?240:Number(saved);
 if(!Number.isFinite(preferred)||preferred<180||preferred>560)throw new Error('Invalid saved sidebar width');
 const maximum=()=>Math.min(560,Math.max(180,Math.floor(innerWidth*.38)));
 function apply(value,persist=false){
  const width=Math.round(Math.min(maximum(),Math.max(180,value)));
  root.style.setProperty('--sidebar-width',width+'px');
  handle.setAttribute('aria-valuenow',String(width));handle.setAttribute('aria-valuemax',String(maximum()));
  if(persist){preferred=width;localStorage.setItem(key,String(width));}
  return width;
 }
 apply(preferred);
 let drag=null;
 handle.addEventListener('pointerdown',e=>{
  if(e.button!==0)return;e.preventDefault();handle.focus();
  drag={id:e.pointerId,x:e.clientX,width:handle.parentElement.getBoundingClientRect().width};
  handle.setPointerCapture(e.pointerId);root.dataset.sidebarResizing='true';
 });
 handle.addEventListener('pointermove',e=>{if(drag&&e.pointerId===drag.id)apply(drag.width+e.clientX-drag.x);});
 function finish(e){if(!drag||e.pointerId!==drag.id)return;apply(parseFloat(root.style.getPropertyValue('--sidebar-width')),true);drag=null;delete root.dataset.sidebarResizing;if(handle.hasPointerCapture(e.pointerId))handle.releasePointerCapture(e.pointerId);}
 handle.addEventListener('pointerup',finish);handle.addEventListener('pointercancel',finish);
 handle.addEventListener('dblclick',()=>apply(240,true));
 handle.addEventListener('keydown',e=>{
  const width=Number(handle.getAttribute('aria-valuenow')),step=e.shiftKey?40:16;
  const next={ArrowLeft:width-step,ArrowRight:width+step,Home:180,End:maximum(),Enter:240}[e.key];
  if(next!==undefined){e.preventDefault();apply(next,true);}
 });
 addEventListener('resize',()=>apply(preferred));
})();
