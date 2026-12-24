// The modding surface lives on Gear's existing inspector stack.
gunData.names=Object.fromEntries(Object.entries(Parts).map(([k,p])=>[k,p[0]]))
const modelEntries=t=>treeNodes(t).map(({node:n})=>({kind:interfaceFor(n.key),key:n.key,pose:n.pose}))
const artCache=new Map()
function itemArt(item){
 if(!item.tree)return assets.thumbs[item.key]
 // Orthographic component passes from the same viewer also serve as the no-WebGL fallback.
 const tree=item.tree,cacheKey=JSON.stringify(tree)
 if(artCache.has(cacheKey))return artCache.get(cacheKey)
 const nodes=Object.fromEntries(modelEntries(tree).map(n=>[n.kind,n]))
 const fold=nodes.adapter?.pose.folded,ext=nodes.stock?.pose.extended
 const order=['barrel','adapter','stock','pad','grip','mag','lower','upper','guard','fore','muzzle','suppressor','front','rear']
 const layers=order.filter(k=>nodes[k]).map(k=>{
  const o=nodes[k]
  let suffix=o.pose.raised?'Up':o.key!==k?'Long':''
  if(['adapter','stock','pad'].includes(k))suffix=(fold?'Fold':'')+(ext&&k!=='adapter'?'Ext':'')
  const s=sprites[k+suffix]
  const extra=([ 'muzzle','suppressor' ].includes(k)&&nodes.barrel?.key==='longtube'||k==='front'&&nodes.guard?.key==='longrail')?63:0
  return {...s,x:s.x+extra}
 })
 const l=Math.min(...layers.map(d=>d.x)),t=Math.min(...layers.map(d=>d.y)),w=Math.max(...layers.map(d=>d.x+d.w))-l,h=Math.max(...layers.map(d=>d.y+d.h))-t
 const svg=`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="${l} ${t} ${w} ${h}">${layers.map(d=>`<image href="${d.src}" x="${d.x}" y="${d.y}" width="${d.w}" height="${d.h}"/>`).join('')}</svg>`
 const src='data:image/svg+xml;base64,'+btoa(svg)
 if(artCache.size>100)artCache.clear()
 artCache.set(cacheKey,src)
 return src
}
const slotXPos={stock:140,adapter:264,rear:362,upper:463,guard:592,front:731,muzzle:853,pad:78,grip:312,mag:451,fore:616,barrel:794,suppressor:907}
let listBox=null
const editing=()=>topView()?.mode==='mod'
const gun=()=>byId(topView()?.id)
const stateChanges=[
 ['adapter','folded','Fold stock','Unfold stock'],['stock','extended','Extend stock','Retract stock'],
 ['rear','raised','Raise rear sight','Fold rear sight'],['front','raised','Raise front sight','Fold front sight']
]
function slotStrip(t,n){
 const slots=bySlot(t)
 return bands[n].filter(k=>slots[k]).map(k=>{
  const i=slots[k].item,need=!i&&required.includes(k)
  return `<button data-slot="${k}" class="part-slot ${!i?'free':''} ${need?'need':''}" aria-label="${slotNames[k]} · ${i?Parts[i.key][1]:need?'Required':'Empty'}">
  <span>${i?`<img alt="" draggable="false" src="${itemArt(gearPart({...i,children:{}},'mounted'))}">`:''}</span><b>${slotNames[k]}${need?'<small>Required</small>':''}</b></button>`
 }).join('')
}
function statsMarkup(real,preview){
 const now=stats(real),tree=preview||real,after=stats(tree),slots=bySlot(real),absent=missing(tree)
 const data=[['weight','Weight','kg',-1],['size','Size','cells',-1],['ergo','Ergonomics','',1],['recoil','Recoil','',-1],['moa','Accuracy','MOA',-1],['speed','Muzzle velocity','m/s',1]]
 const lines=data.map(([k,name,unit,better])=>{
  const fmt=v=>v==null?'—':k==='size'?v.join(' × '):k==='weight'?v.toFixed(2):String(v)
  const n=now[k],a=after[k],diff=fmt(n)!==fmt(a)
  const val=v=>Array.isArray(v)?v[0]*v[1]:v
  const good=a!=null&&(n==null||(val(a)-val(n))*better>0)
  return `<div><span>${name}</span><b>${diff?`<em>${fmt(n)} &gt; </em>`:''}<strong class="${diff?good?'better':'worse':''}">${fmt(a)}</strong>${a!=null&&unit?' '+unit:''}</b></div>`
 }).join('')
 const nodes=treeNodes(tree).map(({node,depth})=>`<li style="padding-left:${depth*13}px" class="${node.id==='rifle'?'base':''}">${depth?'<i></i>':''}${Parts[node.key][1]}</li>`).join('')
 const controls=stateChanges.map(([k,field,name,reverse])=>{
  const t=slots[k]?.item
  return `<button data-change="${k}" data-field="${field}" ${t?'':'disabled'}>${t?.pose[field]?reverse:name}</button>`
 }).join('')
 return `<h3>Brownells BRN-180</h3><small>RIFLE &nbsp; / &nbsp; 5.56 × 45</small>
 <div class="complete ${absent.length?'missing':''}">${absent.length?'Missing '+absent.join(', '):'Complete'}</div>
 <div class="mod-values">${lines}</div><h4>Fitted parts</h4><ul>${nodes}</ul><div class="poses">${controls}</div>`
}
function focusWire(){
 const picked=popup.querySelector('.selected-slot')||popup.querySelector('.part-slot:hover')||popup.querySelector('.part-slot:focus-visible')
 for(const g of popup.querySelectorAll('[data-wire]'))g.classList.toggle('tracked',g.dataset.wire===picked?.dataset.slot)
}
function renderLines(project,camera,obstacles){
 const layer=$('.leaders')
 if(!layer||!editing())return
 const targets=Array.from(popup.querySelectorAll('.part-slot'))
 const data=targets.map(b=>({k:b.dataset.slot,point:project(b.dataset.slot)}))
 const view=topView()
 // Keep the open list and its cell still while hovering replacement parts.
 if(!listBox||!view.layout){
  const home=camera.yaw===0&&camera.pitch===0&&camera.zoom===1
  view.layout=FloatSlots.place(data,camera,obstacles,home?null:view.layout)
 }
 layer.innerHTML=data.map(({k,point},i)=>{
  const p=view.layout[k],b=targets[i]
  if(!p)return ''
  b.style.transform=`translate(${p.x-46}px,${p.y-31}px)`
  b.classList.toggle('clipped',point.x<0||point.y<0||point.x>978||point.y>652)
  b.classList.toggle('label-up',p.y<point.y)
  const l=FloatSlots.leader(p,point)
  return `<g data-wire="${k}" class="${point.away?'away':''} ${l.inside?'':'edge'}"><path d="${l.d}" fill="none"/>${l.inside?`<rect x="${l.x-2.5}" y="${l.y-2.5}" width="5" height="5"/>`:''}</g>`
 }).join('')
 focusWire()
}
function restSlots(){
 for(const b of popup.querySelectorAll('.part-slot')){
  const k=b.dataset.slot,upper=bands[0].includes(k)
  b.style.transform=`translate(${slotXPos[k]-46}px,${upper?52:538}px)`
  b.classList.toggle('label-up',upper)
  b.onpointerenter=b.onpointerleave=b.onfocus=b.onblur=()=>requestAnimationFrame(focusWire)
 }
}

function footnote(text,warn=false){
 const help=$('.mod-help')
 if(!help)return
 help.textContent=text||(popup.querySelector('.armview')?.dataset.ready==='no'?'Static view  /  WebGL 2 unavailable':'Select a slot to change parts. Drag to rotate. Scroll to zoom.')
 help.classList.toggle('warn',warn)
}
async function showAssembly(tree,keep=true){
 const view=topView(),box=$('.armview')
 if(!box||!editing())return
 const version=view.revision=(view.revision||0)+1
 const img=box.querySelector('img')
 img.src=itemArt(gearPart(tree,'mounted'))
 try{
  if(!viewer)viewer=View3D.createViewer(assets)
  const ok=await viewer.assembled(gunData,modelEntries(tree),'mod',renderLines,keep)
  if(!ok||topView()!==view||version!==view.revision)return
  if(!box.contains(viewer.canvas))box.prepend(viewer.canvas)
  img.hidden=true;box.dataset.ready='yes'
 }catch(e){
  if(topView()!==view||version!==view.revision)return
  img.hidden=false;box.dataset.ready='no';footnote()
  box.querySelector('canvas')?.remove()
  box.querySelector('svg').innerHTML='';restSlots()
  console.warn('Static assembly preview',e)
 }
}
function modWindow(i,v){
 listBox=null
 popup.innerHTML=`<section class="window modding" role="dialog" aria-label="Modding BRN-180" style="${pos(v.left??320,v.top??160)}">
  <div class="head"><h2>Modding</h2><span class="category">BRN-180</span><button aria-label="Close" class="close">${icon('close')}</button></div>
  <div class="mod-body"><div class="mod-stats"></div><div class="mod-model">
    <div class="viewer armview"><img alt="Assembled BRN-180" draggable="false"><svg class="leaders" viewBox="0 0 978 652" aria-hidden="true"></svg><div class="floating"></div></div>
  </div></div>
  <div class="actions"><span class="mod-help"></span><button class="action reset">Reset view</button><button class="action" data-do="inspect" data-for="${i.id}">Inspect</button><button class="action close-mod">Close</button></div>
 </section>`
 refreshAssembly(false)
}
function refreshAssembly(keep=true){
 const tree=gun().tree
 $('.mod-stats').innerHTML=statsMarkup(tree)
 $('.floating').innerHTML=slotStrip(tree,0)+slotStrip(tree,1)
 restSlots()
 footnote()
 showAssembly(tree,keep)
}
function closeParts(reset=true,focus=false){
 const box=listBox
 if(!box)return
 listBox=null
 popup.querySelector('.part-menu')?.remove()
 popup.querySelector('.selected-slot')?.classList.remove('selected-slot');focusWire()
 if(!editing()||!gun())return
 if(reset&&box.preview){
  $('.mod-stats').innerHTML=statsMarkup(gun().tree)
  showAssembly(gun().tree)
 }
 if(focus)popup.querySelector('[data-slot="'+box.key+'"]')?.focus({preventScroll:true})
 footnote()
}
function showRow(index){
 const box=listBox
 if(!box||box.index===index)return
 box.index=index
 popup.querySelectorAll('.part-option').forEach((el,n)=>el.classList.toggle('hi',n===index))
 const proposal=box.rows[index]?.plan
 const next=proposal?.tree||null
 if(next||box.preview){
  $('.mod-stats').innerHTML=statsMarkup(gun().tree,next)
  showAssembly(next||gun().tree)
 }
 box.preview=!!next
 footnote(proposal?.reason|| (next?'Preview only. Select to apply or press Esc to cancel.':''),!!proposal?.reason)
 const el=popup.querySelector('.part-option.hi')
 if(el)el.scrollIntoView({block:'nearest'})
}
function chooseRow(n){
 if(!listBox)return
 const {key,rows}=listBox,opt=rows[n]
 if(!opt)return
 if(opt.inspect){
  closeParts()
  stack.push({mode:'mounted',id:gun().id,slot:key});drawWindow()
  return
 }
 changePart(key,opt.incoming)
}
function changePart(key,incoming='',pose=''){
 const live=gun()
 if(!available(live)){closeParts(false);back();return}
 const change=applyChange(live.id,key,incoming,pose)
 if(change.reason){footnote(change.reason,true);return}
 closeParts(false)
 paint();drawBags();refreshAssembly()
 const label=pose?'Position updated':incoming?Parts[bySlot(change.tree)[key].item.key][1]+' fitted':Parts[change.removed.key][1]+' removed'
 footnote(label+(change.removed?'   /   '+locationOf(change.removed):''))
}
function partList(cell,context=false){
 closeParts()
 const k=cell.dataset.slot,live=gun(),cur=bySlot(live.tree)[k].item
 if(context&&!cur)return
 const rows=[]
 if(context)rows.push({inspect:true,label:'Inspect',item:cur})
 if(cur)rows.push({incoming:'',item:cur,label:'Remove '+Parts[cur.key][1],remove:true,plan:propose(live.id,k)})
 if(!context)for(const i of candidates(k))rows.push({item:i.tree,label:i.label,incoming:i.id,from:pockets.includes(i.loc)?'Pockets · '+(i.loc==='pocket0'?'Left':'Right')+' '+(i.x+1):locationOf(i),plan:propose(live.id,k,i.id)})
 const root=$('.modding'),menuNode=document.createElement('div')
 menuNode.className='part-menu';menuNode.role='menu'
 menuNode.setAttribute('aria-label',slotNames[k])
 const before=stats(live.tree)
 menuNode.innerHTML=`<div class="slot-title">${slotNames[k]}</div>`+rows.map((r,n)=>{
  let delta='',reason=r.plan?.reason
  if(reason)delta=`<span class="reason">${reason}</span>`
  else if(r.plan&&!r.remove){
   const after=stats(r.plan.tree)
   const difference=(k,unit,dec,sign)=>{
    const value=+(after[k]-before[k]).toFixed(dec)
    return `<i class="${value===0?'':value*sign>0?'better':'worse'}">${value>0?'+':''}${value.toFixed(dec)} ${unit}</i>`
   }
   delta=`<span class="delta">${difference('weight','kg',2,-1)}${difference('ergo','ergo',0,1)}</span>`
  }
  return `<button role="menuitem" tabindex="-1" data-choice="${n}" class="part-option ${r.remove?'remove':''} ${reason?'denied':''}" aria-disabled="${!!reason}">
   <img alt="" draggable="false" src="${itemArt(gearPart(r.item,'mounted'))}"><span class="name">${r.label}${r.from?`<small>${r.from}</small>`:''}</span>${delta}</button>`
 }).join('')+(rows.length?'':'<div class="no-items">No parts for this slot within reach.</div>')
 root.append(menuNode)
 const b=cell.querySelector('span').getBoundingClientRect(),win=root.getBoundingClientRect()
 const x=(b.x-win.x+b.width*.5)/scale-1, y=(b.y-win.y+b.height*.5)/scale-1
 menuNode.style.cssText=pos(Math.round(x+362>1270?x-360:x+40),Math.round(clamp(y-31,50,694-menuNode.offsetHeight)))
 cell.classList.add('selected-slot');focusWire()
 listBox={key:k,rows,index:-1,preview:false}
 menuNode.onpointermove=e=>{const row=e.target.closest('[data-choice]');showRow(row?+row.dataset.choice:-1)}
 menuNode.onpointerleave=()=>showRow(-1)
}
function modKeys(e){
 if(!editing()||drag||e.ctrlKey||e.metaKey||e.altKey)return false
 if(e.key==='Escape'){if(!listBox)return false;closeParts(true,true)}
 else if(e.key==='Tab'){
  closeParts()
  const cells=[...popup.querySelectorAll('.part-slot')],idx=cells.indexOf(document.activeElement)
  cells[(idx<0?(e.shiftKey?cells.length-1:0):(idx+(e.shiftKey?-1:1)+cells.length)%cells.length)].focus({preventScroll:true})
 }else if(e.key==='0'){closeParts();viewer?.reset()}
 else if(listBox&&['ArrowDown','ArrowUp','Enter',' '].includes(e.key)){
  const n=listBox.rows.length,j=listBox.index,dir=e.key==='ArrowDown'?1:-1
  if(n){
   if(['Enter',' '].includes(e.key)){if(j>=0&&!e.repeat)chooseRow(j)}
   else showRow(j<0?(dir>0?0:n-1):(j+dir+n)%n)
  }
 }else if(e.key==='Enter'&&document.activeElement?.matches('.part-slot')){
  if(!e.repeat)partList(document.activeElement)
 }else return false
 e.preventDefault();return true
}
function modClick(b){
 if(b.matches('[data-slot]'))partList(b)
 else if(b.matches('[data-choice]'))chooseRow(+b.dataset.choice)
 else if(b.matches('[data-change]'))changePart(b.dataset.change,'',b.dataset.field)
 else if(b.matches('.close-mod'))back()
 else return false
 return true
}
function syncReach(){
 if(!editing())return
 if(!gun()||!available(gun())){listBox=null;back()}
}

