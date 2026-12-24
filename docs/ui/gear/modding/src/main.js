const $=s=>document.querySelector(s)
const game=$('#screen'),scene=$('#scene'),ui=$('#ui'),items=$('#items'),veil=$('#veil'),popup=$('#popup'),floater=$('#floater'),tip=$('#tip'),notice=$('#notice'),dialog=$('#confirm')
const state=Gear.fresh(),stack=[],bags=[]
let pendingPlan=null
const layer=(id,before)=>{
 const n=document.createElement('div');n.id=id;game.insertBefore(n,before);return n
}
const cases=layer('cases',veil),underlay=layer('underlay',cases),overlay=layer('overlay',veil),counter=layer('counter',cases)
const selected=new Set()
let scale=1,menu=null,drag=null,pointer=[],viewer=null,dismissed=false,timer,confirming=null,serial=0
const topView=()=>stack.at(-1)
function resize(){scale=Math.min(innerWidth/1920,innerHeight/1080);game.style.transform='translate(-50%,-50%) scale('+scale+')'}
resize();window.addEventListener('resize',resize)
function point(e){const b=game.getBoundingClientRect();return [(e.clientX-b.left)/scale,(e.clientY-b.top)/scale]}
const pos=(x,y,w,h)=>'left:'+x+'px;top:'+y+'px;'+(w?'width:'+w+'px;':'')+(h?'height:'+h+'px;':'')
const clamp=(n,min,max)=>Math.min(max,Math.max(min,n))
const esc=t=>t.replaceAll('&','&amp;').replaceAll('"','&quot;').replaceAll('<','&lt;')
function tell(t){
 clearTimeout(timer);notice.textContent=t;notice.hidden=false;timer=setTimeout(()=>{notice.hidden=true},1900)
}
function thumb(i,x,y,w,h,kind=''){
 const named=w>82&&h>81&&kind!=='mount',bag=named&&pack(i)
 const spin=!['mount','quick'].includes(kind)?i.angle||0:0
 const artW=(w-4)*(kind==='quick' ? .74 : .88),artH=bag?h-44:named?h-28:(h-4)*(kind==='quick' ? .74 : .88)
 const artStyle='width:'+(spin%2?artH:artW)+'px;height:'+(spin%2?artW:artH)+'px;margin:'+(named&&!bag?4:kind==='quick'?3:0)+'px 0 0 '+(kind==='quick'?3:0)+'px;'
 const displayName=pack(i)?i.label+' / '+i.finish:i.label
 return '<button class="thing '+kind+(named?' named':'')+(bag?' backpack':'')+'" aria-label="'+esc(title(i))+'" data-item="'+i.id+'" style="'+pos(x+1,y+1,w-2,h-2)+'"><i class="art" style="'+artStyle+'transform:rotate('+(90*spin)+'deg)"><img alt="" draggable="false" src="'+itemArt(i)+'"></i>'+(named?'<span>'+displayName+'</span>':'')+(bag?'<small>'+used(inside(i))+' / '+capacity(i)+'</small>':'')+'</button>'
}
function cells(loc,n){return at(loc).map(i=>thumb(i,i.x*n,i.y*n,i.size[0]*n,i.size[1]*n)).join('')}
function paint(){
 syncReach()
 state.hover='';tip.hidden=true
 game.classList.toggle('opened',state.open)
 if(!state.open){
  items.innerHTML=''
  ui.innerHTML=WWHUD.view({clock:'Always',compass:'Always',map:'Always',gun:'Off',scale:100,opacity:100,enabled:true},1,0,47).replace(/href="data\/(.*?)"/g,(_,name)=>'href="'+assets.map[name]+'"')
  return
 }
 ui.innerHTML=Gear.draw(state)
 let out='',p=wearing(),j=0,q=0
 for(const c of state.compartments){
  let loc=c.k
  if(c.k==='pockets')loc='pocket'+q++
  else if(c.k==='pack')loc=p.id+':'+j++
  else if(c.k!==inv.place)continue
  let a=state.areas[c.k],y=a?Math.max(c.y,a.y):c.y,h=a?Math.min(c.y+c.h,a.y+a.h)-y:c.h
  if(h<=0)continue
  out+='<div class="region" style="'+pos(c.x,y,c.w,h)+'"><div style="position:absolute;'+pos(0,c.y-y,c.w,c.h)+'">'+cells(loc,c.n)+'</div></div>'
 }
 const mount=state.hits.find(a=>a.k==='pack')
 if(mount&&p)out+=thumb(p,mount.x,mount.y,mount.w,mount.h,'mount')
 for(let [key,id]of Object.entries(inv.quick))out+=thumb(byId(id),322+((+key+9)%10)*71,901,65,65,'quick')
 items.innerHTML=out
 markSelection()
}
function clickTarget(e){return e.target.closest('[data-item]')}
function closeMenu(){
 menu=null;floater.innerHTML='';document.querySelectorAll('.thing.active').forEach(el=>el.classList.remove('active'))
}
function openMenu(el,x,y){
 closeMenu();tip.hidden=true;notice.hidden=true
 const i=byId(el.dataset.item)
 if(!reach(i))return
 selectOnly([])
 el.classList.add('active')
 floater.innerHTML='<div class="menu" role="group" aria-label="'+esc(i.name)+'">'+buttons(i,true)+'</div>'
 const m=floater.firstChild
 const l=x+8+m.offsetWidth>1908?x-m.offsetWidth-8:x+8
 m.style.cssText=pos(clamp(l,12,1908-m.offsetWidth),clamp(y-7,12,1068-m.offsetHeight))
 menu={id:i.id,n:-1}
}
function moveMenu(dir){
 const list=[...floater.querySelectorAll('button:not(:disabled)')]
 if(!list.length)return
 menu.n=menu.n<0?(dir>0?0:list.length-1):(menu.n+dir+list.length)%list.length
 list.forEach((e,n)=>e.classList.toggle('hi',n===menu.n))
}
function display(id,mode){
 const i=byId(id)
 if(!reach(i))return
 closeMenu()
 selectOnly([])
 if(topView()?.id===id)stack.pop()
 if(mode==='open'){
  drawWindow()
  showBag(id)
  return
 }
 stack.push({id,mode})
 drawWindow()
}
function back(){closeMenu();stack.pop();drawWindow()}
function head(i,label){
 return '<div class="head"><h2>'+i.name+'</h2><span class="category">'+label+'</span><button aria-label="Close" class="close">'+icon('close')+'</button></div>'
}
function bagHTML(i){
 const n=62,bands=Storage.pack[i.storage||2].bands
 let index=0
 const rows=bands.map(row=>'<div class="rows">'+row.map(([cols,rows])=>{
  let body=''
  for(let x=1;x<cols;x++)body+='<i style="'+pos(x*n,2,1,rows*n-4)+'"></i>'
  for(let y=1;y<rows;y++)body+='<i style="'+pos(2,y*n,cols*n-4,1)+'"></i>'
  return '<div class="bay" data-loc="'+i.id+':'+index+'" style="width:'+cols*n+'px;height:'+rows*n+'px">'+body+cells(i.id+':'+index++,n)+'</div>'
 }).join('')+'</div>').join('')
 return head(i,'Contents')+'<div class="case"><div class="summary"><b>'+i.finish+' &nbsp; / &nbsp; '+locationOf(i)+'</b><span>'+used(inside(i))+' / '+capacity(i)+' cells &nbsp; · &nbsp; '+kg(mass(i))+'</span></div>'+rows+'</div><div class="actions">'+buttons(i,false,'open')+'</div>'
}
// Contents windows are modeless. Each bag has a single identity across all views.
function showBag(id){
 if(!pack(byId(id))||!reach(byId(id)))return
 const existing=bags.find(b=>b.id===id)
 if(existing){raiseBag(id);return}
 let left=137,top=160
 if(bags.length){
  if(bags.length===1&&!bags[0].moved)Object.assign(bags[0],{left:62,top:114})
  left=bags.some(b=>b.left>400)?62:492
  top=bags.length===1?114:220
 }
 bags.push({id,left,top})
 drawBags()
}
function drawBags(){
 for(let n=bags.length-1;n>=0;n--)if(!reach(byId(bags[n].id)))bags.splice(n,1)
 cases.innerHTML=bags.map(b=>'<div role="dialog" class="window pack-window" data-bag="'+b.id+'" aria-label="'+esc(title(byId(b.id)))+' contents" style="'+pos(b.left,b.top,418)+'">'+bagHTML(byId(b.id))+'</div>').join('')
 markSelection()
}
function raiseBag(id){
 const idx=bags.findIndex(b=>b.id===id)
 if(idx<0||idx===bags.length-1)return
 bags.push(...bags.splice(idx,1))
 for(const w of cases.children)w.style.zIndex=1+bags.findIndex(b=>b.id===w.dataset.bag)
}
function closeBag(id){
 const idx=bags.findIndex(b=>b.id===id)
 if(idx>=0)bags.splice(idx,1)
 selectOnly([]);drawBags();tip.hidden=true
}
function stat(k,v){return '<div><label>'+k+'</label><strong>'+v+'</strong></div>'}
function inspectHTML(i){
 const detail=pack(i)?['Storage',used(inside(i))+' <em>/ '+capacity(i)+' cells</em>']:i.detail
 const info=i.mounted?'Fitted / BRN-180':pack(i)?i.finish+' &nbsp; / &nbsp; '+kg(i.mass)+' empty':locationOf(i)
 return head(i,i.category)+'<div class="viewer" aria-label="Drag to rotate the model, scroll to zoom"><img alt="" src="'+(i.unrolled?assets.thumbs.tools2:itemArt(i))+'"><div class="help">'+icon('rotate')+'Drag to rotate<b></b>'+icon('zoom')+'Scroll to zoom</div><button class="reset">'+icon('reset')+'Reset view</button></div>'+
 '<div class="readouts">'+stat(pack(i)?'Loaded weight':'Weight',kg(mass(i)))+stat('Size',code(i))+stat(...detail)+stat('Condition',i.wear+'%<span class="condition"><i style="width:'+i.wear+'%"></i></span>')+'</div>'+
 '<div class="details"><h3>'+info+'</h3><p>'+i.desc+'</p></div><div class="actions">'+(i.mounted?'<button class="action close-mod">Back</button><button class="action warn" data-unfit>Remove</button>':buttons(i))+'</div>'
}
async function drawWindow(){
 tip.hidden=true;drag=null;game.style.cursor='default'
 const ticket=++serial
 popup.innerHTML='';veil.hidden=!stack.length
 if(!stack.length)return
 listBox=null
 const v=topView()
 let i=byId(v.id)
 if(v.mode==='mounted'&&i?.tree){
   const part=bySlot(i.tree)[v.slot]?.item
   if(!part){back();return}
   i={...gearPart(part,'mounted'),mounted:true}
 }
 if(!i||(!i.mounted&&!reach(i))){back();return}
 if(v.mode==='mod')return modWindow(i,v,ticket)
 popup.innerHTML='<div class="window" role="dialog" aria-label="'+esc(i.name)+'" style="width:656px">'+inspectHTML(i)+'</div>'
 const w=popup.firstChild
 w.style.left=(v.left??Math.round((1920-w.offsetWidth)/2))+'px'
 w.style.top=clamp(v.top??Math.round((1080-w.offsetHeight)/2),8,1072-w.offsetHeight)+'px'
 const box=w.querySelector('.viewer')
 try{
  if(!viewer)viewer=View3D.createViewer(assets)
  const loaded=i.tree?await viewer.assembled(gunData,modelEntries(i.tree),'inspect',null):await viewer.load(i.key,i.unrolled?1:0,1308,820)
  if(!loaded||ticket!==serial)return
  box.querySelector('img').remove()
  box.prepend(viewer.canvas)
  box.dataset.ready='yes'
 }catch(e){
  if(ticket!==serial)return
  box.querySelector('.help').textContent='Static preview  /  WebGL 2 unavailable'
  box.querySelector('.reset').hidden=true;box.style.cursor='default'
  console.warn('Could not open 3D preview',e)
 }
}
function confirmDrop(i,plan=null){
 pendingPlan=plan;confirming=i.id
 const n=inside(i).length,extra=(plan?.moves.length||1)-1
 const warning=extra?' You will also drop '+extra+' selected item'+(extra===1?'':'s')+'.':''
 dialog.hidden=false
 dialog.innerHTML='<div class="window" role="alertdialog" aria-label="Drop backpack"><div class="details"><h3>Drop '+i.label+' backpack?</h3><p>'+n+' item'+(n===1?'':'s')+' inside will stay in the backpack on the ground.'+warning+'</p></div><div class="actions"><button class="action cancel">Cancel</button><button class="action warn accept">'+icon('drop')+'Drop</button></div></div>'
 dialog.querySelector('.cancel').focus()
}
function cancelDrop(){pendingPlan=null;confirming=null;dialog.hidden=true;dialog.innerHTML=''}
function perform(id,action,accepted=false){
 const i=byId(id)
 closeMenu();tip.hidden=true
 if(!reach(i))return
 if(action==='mod')return display(id,'mod')
 if(action==='inspect'||action==='open')return display(id,action)
 if(action==='drop'&&pack(i)&&inside(i).length&&!accepted)return confirmDrop(i)
 selectOnly([])
 if(!commit(i,action))return tell('No free space')
 if(action==='equip')state.scroll.pack=0
 if(action==='drop'||action==='store'){
  const a=state.areas[inv.place],y=i.y*66
  if(y<state.scroll[inv.place]||y+i.size[1]*66>state.scroll[inv.place]+a.h)state.scroll[inv.place]=y
 }
 if(action==='pose')return display(i.id,'inspect')
 if(action!=='bind'&&topView()?.id===id)stack.pop()
 paint();drawBags();drawWindow()
 const msg={equip:'Equipped',drop:'Dropped',store:'Stored',take:'Taken',pack:'Moved to backpack',pocket:'Moved to pockets',bind:isBound(i)?'Assigned to '+Object.keys(inv.quick).find(n=>inv.quick[n]===id):'Shortcut removed'}
 tell(msg[action]+'   /   '+i.name)
}
function clear(){
 stopDrag(true);selectOnly([]);closeMenu();cancelDrop()
 stack.length=0;bags.length=0;drawBags();drawWindow();tip.hidden=notice.hidden=true
}
function activate(k){
 clear()
 if(k==='open')state.open=!state.open
 if(k==='place'){inv.hideout=!inv.hideout;inv.place=inv.hideout?'stash':'ground'}
 if(k==='reset'){
  Object.assign(inv,newSession());seedWeapons();Object.assign(state,Gear.fresh());tell('Example inventory restored')
 }
 paint()
}
function begin(e,d){
 tip.hidden=true;drag={...d,start:point(e),pid:e.pointerId};game.setPointerCapture(e.pointerId)
}
game.oncontextmenu=e=>{
 e.preventDefault()
 if(!state.open||confirming)return
 if(drag){stopDrag(true);return}
 if(editing()){
  const cell=e.target.closest('.part-slot')
  if(cell)partList(cell,true);else closeParts()
  return
 }
 const el=clickTarget(e)
 if(el?.closest('[data-bag]'))raiseBag(el.closest('[data-bag]').dataset.bag)
 if(el&&(!topView()||popup.contains(el)))openMenu(el,...point(e))
 else closeMenu()
}
game.onpointerdown=e=>{
 dismissed=false
 if(!state.open||e.button!==0||confirming)return
 const el=e.target
 if(editing()&&listBox&&!el.closest('.part-menu')){
  closeParts()
  if(!el.closest('.part-slot')){e.preventDefault();dismissed=true;return}
 }
 if(menu){
  if(!floater.contains(el)){e.preventDefault();dismissed=true;closeMenu()}
  return
 }
 const bagWindow=el.closest('[data-bag]')
 if(bagWindow)raiseBag(bagWindow.dataset.bag)
 const [x,y]=pointer=point(e),target=Gear.pick(state,x,y)
 if(!stack.length&&clickTarget(e))return pressItem(e,clickTarget(e))
 if(el.closest('button'))return
 if(el.closest('.head')){
  const w=el.closest('.window'),v=bagWindow?bags.find(b=>b.id===bagWindow.dataset.bag):topView()
  begin(e,{kind:'window',node:w,view:v,x:w.offsetLeft,y:w.offsetTop});return
 }
 if(stack.length){
  if(el===veil){back();return}
  if(el.closest('.viewer')?.dataset.ready==='yes')begin(e,{kind:'spin'})
  return
 }
 if(bagWindow||!target||Gear.mounts.includes(target)){
  if(bagWindow&&!el.closest('.case'))return
  return pressEmpty(e,bagWindow)
 }
 if(target.startsWith('tab:'))return changeTab(target.slice(4))
 if(!target.startsWith('bar:')){activate(target);return}
 const k=target.slice(4),a=state.areas[k]
 if(y<a.p||y>=a.p+a.len){state.scroll[k]=(y-a.y-a.len/2)*a.max/(a.h-a.len);paint()}
 begin(e,{kind:'bar',k,off:state.scroll[k]})
}
game.onclick=e=>{
 if(dismissed&&e.detail){dismissed=false;return}
 const el=e.target
 if(confirming){
  if(el.closest('.cancel'))cancelDrop()
  else if(el.closest('.accept')){const id=confirming,plan=pendingPlan;cancelDrop();if(plan)finishMove(plan);else perform(id,'drop',true)}
  return
 }
 const b=el.closest('button')
 if(!b)return
 if(b.matches('[data-unfit]')){
  const v=topView()
  const r=applyChange(v.id,v.slot)
  if(!r.reason){back();paint();drawBags()}else tell(r.reason)
  return
 }
 if((editing()||topView()?.mode==='mounted')&&modClick(b))return
 if(b.dataset.do)perform(b.dataset.for,b.dataset.do)
 else if(b.classList.contains('reset'))viewer?.reset()
 else if(b.classList.contains('close')){const panel=b.closest('[data-bag]');if(panel)closeBag(panel.dataset.bag);else back()}
}
game.ondblclick=e=>{
 if(!state.open||confirming||menu||e.shiftKey||e.ctrlKey||e.metaKey||performance.now()<blockDouble)return
 const el=clickTarget(e)
 if(el)display(el.dataset.item,'inspect')
 else if(e.target.closest('.viewer')&&!e.target.closest('button'))viewer?.reset()
}
game.onpointermove=e=>{
 if(!state.open||confirming)return
 const [x,y]=pointer=point(e)
 if(drag){
  const dx=x-drag.start[0],dy=y-drag.start[1]
  if(['press','move','box'].includes(drag.kind))return dragPointer(x,y)
  if(drag.kind==='spin'){
   viewer.rotate(dx,dy);drag.start=pointer
  }else if(drag.kind==='window'){
   const p=drag.node,v=drag.view;v.moved=true
   v.left=clamp(Math.round(drag.x+dx),6,1914-p.offsetWidth);v.top=clamp(Math.round(drag.y+dy),6,1074-p.offsetHeight)
   p.style.left=v.left+'px';p.style.top=v.top+'px'
  }else{
   const a=state.areas[drag.k]
   state.scroll[drag.k]=drag.off+dy*a.max/(a.h-a.len)
   paint()
  }
  return
 }
 if(menu){
  const b=e.target.closest('.menu button')
  if(b){menu.n=[...floater.querySelectorAll('button:not(:disabled)')].indexOf(b);floater.querySelector('.hi')?.classList.remove('hi')}
  return
 }
 const slot=clickTarget(e)
 tip.hidden=!slot
 if(slot){
  const i=byId(slot.dataset.item)
  tip.textContent=title(i)+'   ·   '+kg(mass(i))
  tip.style.cssText=pos(Math.min(x+18,1908-tip.offsetWidth),Math.min(y+17,1068-tip.offsetHeight))
 }
 const k=Gear.pick(state,x,y)
 game.style.cursor=stack.length?'default':k.startsWith('bar:')?'ns-resize':k?'pointer':'default'
}
game.onpointerup=e=>{if(e.button===0&&drag)releasePointer(e)}
game.onpointercancel=()=>stopDrag(true)
game.onlostpointercapture=e=>{if(drag&&drag.pid===e.pointerId&&!game.hasPointerCapture(e.pointerId))stopDrag(true)}
game.onpointerleave=()=>{tip.hidden=true}
window.onblur=()=>{closeParts();stopDrag(true);closeMenu();tip.hidden=true}
game.addEventListener('wheel',e=>{
 if(!state.open||e.ctrlKey||confirming)return
 e.preventDefault()
 if(listBox){
  const panel=e.target.closest('.part-menu')
  if(panel)panel.scrollTop+=Math.sign(e.deltaY)*46
  return
 }
 if(menu)return
 if(drag){if(drag.kind==='move')scrollDragging(Math.sign(e.deltaY));return}
 if(e.target.closest('[data-bag]'))return
 if(stack.length){
  if(e.target.closest('.viewer')?.dataset.ready==='yes')viewer.magnify(Math.exp(-Math.sign(e.deltaY)*.115))
  return
 }
 const k=Gear.areaAt(state,...point(e))
 if(k&&state.areas[k].max){state.scroll[k]+=Math.sign(e.deltaY)*state.areas[k].step;paint()}
},{passive:false})
window.onkeydown=e=>{
 if(drag){
  if(e.key==='Escape'||e.key==='Tab'){e.preventDefault();stopDrag(true);return}
  if(e.code==='KeyR'&&!e.altKey&&!e.ctrlKey&&!e.metaKey){
   e.preventDefault()
   if(!e.repeat&&drag.kind==='press')dragPointer(...pointer,true)
   if(!e.repeat&&drag.kind==='move'){rotateGroup(drag.group);showMove(...pointer)}
  }
  return
 }
 if(e.ctrlKey||e.altKey||e.metaKey)return
 if(e.key==='Tab'||e.key==='Escape')e.preventDefault()
 if(e.repeat&&['Tab','Escape'].includes(e.key))return
 if(confirming){if(e.key==='Escape')cancelDrop();return}
 if(modKeys(e))return
 if(e.key==='Tab')return activate('open')
 if(!state.open)return
 if(menu){
  if(e.key==='Escape')closeMenu()
  else if(['ArrowDown','ArrowUp'].includes(e.key)){e.preventDefault();moveMenu(e.key==='ArrowDown'?1:-1)}
  else if(e.key==='Enter'&&menu.n>=0){e.preventDefault();floater.querySelectorAll('button:not(:disabled)')[menu.n].click()}
  return
 }
 if(e.key==='Escape'){
  if(stack.length)return back()
  if(selected.size)return selectOnly([])
  if(bags.length)return closeBag(bags.at(-1).id)
  return activate('open')
 }
 if(stack.length){
  if(topView().mode==='inspect'&&viewer){
   if(e.key==='ArrowLeft')viewer.rotate(-10,0)
   if(e.key==='ArrowRight')viewer.rotate(10,0)
   if(e.key==='ArrowUp')viewer.rotate(0,-10)
   if(e.key==='ArrowDown')viewer.rotate(0,10)
   if(e.key==='0')viewer.reset()
  }
  return
 }
 if(e.repeat)return
 if(e.code==='KeyH')activate('place')
 if(e.key==='F8'){e.preventDefault();activate('reset')}
 if(inv.quick[e.key])display(inv.quick[e.key],'inspect')
 if(['PageUp','PageDown'].includes(e.key)){
  const k=Gear.areaAt(state,...pointer)||inv.place
  state.scroll[k]+=(e.key==='PageUp'?-1:1)*state.areas[k].h;paint()
 }
}
