// Pointer coordinates in this file use the 1920 by 1080 Gear canvas.
let blockDouble=0,edgeTimer=0,tabTimer=0,edgeCode='',tabCode=''
function bounds(el){
 const b=el.getBoundingClientRect(),s=game.getBoundingClientRect()
 return {x:(b.left-s.left)/scale,y:(b.top-s.top)/scale,w:b.width/scale,h:b.height/scale}
}
function hit(r,x,y){return x>=r.x&&x<r.x+r.w&&y>=r.y&&y<r.y+r.h}
function intersect(a,b){
 const x=Math.max(a.x,b.x),y=Math.max(a.y,b.y)
 const w=Math.min(a.x+a.w,b.x+b.w)-x,h=Math.min(a.y+a.h,b.y+b.h)-y
 return w>0&&h>0?{x,y,w,h}:null
}
function cutRect(a,b){
 const cut=intersect(a,b)
 if(!cut)return [a]
 return [
  {x:a.x,y:a.y,w:a.w,h:cut.y-a.y},
  {x:a.x,y:cut.y+cut.h,w:a.w,h:a.y+a.h-cut.y-cut.h},
  {x:a.x,y:cut.y,w:cut.x-a.x,h:cut.h},
  {x:cut.x+cut.w,y:cut.y,w:a.x+a.w-cut.x-cut.w,h:cut.h}
 ].filter(r=>r.w>0&&r.h>0)
}
function markSelection(){
 for(const el of game.querySelectorAll('.thing')){
  const id=el.dataset.item
  el.classList.toggle('chosen',selected.has(id)&&!el.classList.contains('quick'))
  el.classList.toggle('lifting',drag?.kind==='move'&&drag.group.parts.some(p=>p.id===id))
  el.setAttribute('aria-pressed',String(selected.has(id)))
 }
 counter.hidden=!selected.size||!state.open
 counter.innerHTML=selected.size?'<strong>'+selected.size+' SELECTED</strong><small>ESC / CLEAR</small>':''
}
function selectOnly(ids){
 const picks=new Set(ids)
 selected.clear()
 for(const id of picks){
  const item=byId(id)
  if(reach(item)&&!picks.has(parent(item)?.id))selected.add(id)
 }
 markSelection()
}
function pressItem(e,el){
 const id=el.dataset.item,i=byId(id)
 if(!reach(i))return
 const box=bounds(el),[x,y]=pointer
 const grabX=clamp(Math.floor((x-box.x)*i.size[0]/box.w),0,i.size[0]-1)
 const grabY=clamp(Math.floor((y-box.y)*i.size[1]/box.h),0,i.size[1]-1)
 const toggle=e.ctrlKey||e.metaKey,add=e.shiftKey
 drag={kind:'press',id,start:[x,y],pid:e.pointerId,grabX,grabY,toggle,add,before:[...selected]}
 if(toggle||add){
  const next=new Set(selected)
  if(toggle&&next.has(id))next.delete(id)
  else {next.delete(parent(i)?.id);next.add(id)}
  selectOnly(next)
 }else if(!selected.has(id))selectOnly([id])
 tip.hidden=notice.hidden=true
 // Capturing the original button keeps click and double-click recognition intact.
 el.setPointerCapture(e.pointerId)
}
function selectableBounds(scope){
 const wins=bags.map(b=>cases.querySelector('[data-bag="'+b.id+'"]'))
 const cover=wins.slice(wins.indexOf(scope)+1).map(bounds)
 const boxes=[]
 for(const el of (scope||items).querySelectorAll('.thing:not(.quick)')){
  let r=bounds(el)
  const region=el.closest('.region')
  if(region)r=intersect(r,bounds(region))
  if(!r)continue
  let regions=[r]
  for(const win of cover)regions=regions.flatMap(b=>cutRect(b,win))
  for(const rect of regions)boxes.push({id:el.dataset.item,rect})
 }
 return boxes
}
function pressEmpty(e,scope){
 const toggle=e.ctrlKey||e.metaKey,add=e.shiftKey
 const before=[...selected]
 begin(e,{kind:'box',scope,toggle,add,before,boxes:selectableBounds(scope)})
 notice.hidden=true
 if(!toggle&&!add)selectOnly([])
}
function drawBox(x,y){
 const [a,b]=drag.start
 if(!drag.live&&Math.hypot(x-a,y-b)<4)return
 drag.live=true
 let box={x:Math.min(a,x),y:Math.min(b,y),w:Math.abs(a-x),h:Math.abs(b-y)}
 if(drag.scope)box=intersect(box,bounds(drag.scope.querySelector('.case')))
 const layer=drag.scope?overlay:underlay
 layer.innerHTML=box?'<div class="marquee" style="'+pos(box.x,box.y,box.w,box.h)+'"></div>':''
 const next=new Set(drag.toggle||drag.add?drag.before:[])
 const inside=new Set()
 if(box)for(const {id,rect} of drag.boxes)if(intersect(rect,box))inside.add(id)
 for(const id of inside){
  if(drag.toggle&&next.has(id))next.delete(id)
  else next.add(id)
 }
 selectOnly(next)
 if(box&&selected.size){
  const cx=clamp(x>=a?x+14:x-119,5,1805),cy=clamp(y>=b?y+14:y-41,4,1045)
  layer.innerHTML+='<div class="drag-tag selecting" style="'+pos(cx,cy)+'">'+selected.size+' selected</div>'
 }
}
function dragPointer(x,y,force=false){
 if(drag.kind==='box')return drawBox(x,y)
 if(drag.kind==='press'){
  if(!force&&Math.hypot(x-drag.start[0],y-drag.start[1])<4)return
  if(!selected.has(drag.id))selectOnly([...selected,drag.id])
  drag.group=formation([...selected],drag.id,drag.grabX,drag.grabY)
  drag.kind='move'
  game.setPointerCapture(drag.pid)
  game.classList.add('moving')
  markSelection()
 }
 showMove(x,y)
}
function targetAt(x,y){
 const s=game.getBoundingClientRect()
 const el=document.elementFromPoint(s.left+x*scale,s.top+y*scale)
 const win=el?.closest('[data-bag]')
 if(win){
  const bay=el.closest('.bay')
  return bay?{...bounds(bay),loc:bay.dataset.loc,n:62,window:true}:null
 }
 const tab=Gear.pick(state,x,y)
 if(tab.startsWith('tab:'))return {tab:tab.slice(4)}
 const p=wearing()
 let j=0
 for(const c of state.compartments){
  const loc=c.k==='pack'?p.id+':'+j++:c.k
  const a=state.areas[c.k]
  if(!hit(c,x,y)||(a&&!hit(a,x,y)))continue
  if(loc==='pockets')return {x:597,y:815,w:208,h:52,n:52,loc}
  if(loc==='special')return {...c,loc:'reserved',one:true}
  return {...c,loc,clip:a,scroll:c.k}
 }
 const slot=state.squares.find(r=>hit(r,x,y)&&['pack_mount','rig_mount','belt_mount','quick',...Gear.order].includes(r.k))
 if(slot){
  const loc=slot.k==='quick'?'key:'+String((1+Math.round((slot.x-322)/71))%10):slot.k==='pack_mount'?'worn':'reserved'
  return {...slot,n:slot.w,loc,one:true}
 }
 return null
}
function changeTab(place){
 if(!inv.hideout||place===inv.place)return
 if(drag?.kind!=='move')selectOnly([])
 inv.place=place;paint();drawBags()
}
function edgeReset(){
 clearTimeout(edgeTimer);edgeCode=''
 clearTimeout(tabTimer);tabCode=''
}
function scrollDragging(dir){
 const t=targetAt(...pointer),a=t?.clip
 if(!a?.max)return false
 const off=state.scroll[t.scroll],to=clamp(off+dir*a.step,0,a.max)
 if(to===off)return false
 state.scroll[t.scroll]=to;paint();showMove(...pointer)
 return true
}
function hoverWhileDragging(t,y){
 const tab=t?.tab&&t.tab!==inv.place?t.tab:''
 if(tab!==tabCode){
  clearTimeout(tabTimer);tabCode=tab
  if(tab)tabTimer=setTimeout(()=>{
   if(drag?.kind==='move'&&targetAt(...pointer)?.tab===tab){changeTab(tab);showMove(...pointer)}
  },350)
 }
 const a=t?.clip
 const dir=a?.max?(y<a.y+25?-1:y>=a.y+a.h-25?1:0):0
 const code=dir?t.scroll+dir:''
 if(edgeCode===code)return
 clearTimeout(edgeTimer);edgeCode=code
 if(!dir)return
 function step(){
  if(drag?.kind==='move'&&code===edgeCode&&scrollDragging(dir))edgeTimer=setTimeout(step,160)
 }
 edgeTimer=setTimeout(step,375)
}
function ghost(p,x,y,w,h,cell,floating=false){
 const spin=p.angle%2
 const iw=(spin?h:w)*.85,ih=(spin?w:h)*.85
 let fill=''
 if(!floating){
  for(let yy=0;yy<h;yy+=cell)for(let xx=0;xx<w;xx+=cell)fill+='<i style="'+pos(xx+1,yy+1,cell-2,cell-2)+'"></i>'
 }
 return '<div class="ghost" style="'+pos(x,y,w,h)+'">'+fill+'<img alt="" draggable="false" src="'+itemArt(byId(p.id))+'" style="'+pos((w-iw)/2,(h-ih)/2,iw,ih)+'transform:rotate('+90*p.angle+'deg)"></div>'
}
function previewMove(x,y){
 const t=targetAt(x,y)
 const col=t?.n?Math.floor((x-t.x)/t.n):0,row=t?.n?Math.floor((y-t.y)/t.n):0
 const plan=planAt(drag.group,t?.loc||'',col,row)
 return {t,col,row,plan}
}
function showMove(x,y){
 const {t,col,row,plan}=previewMove(x,y)
 hoverWhileDragging(t,y)
 const layer=t?.loc&&!t.window?underlay:overlay
 ;(layer===overlay?underlay:overlay).innerHTML=''
 const parts=drag.group.parts,lead=parts[0]
 const key=[layer.id,t?.loc,t?.x,t?.y,col,row,plan.ok,drag.group.turn,t?.tab,inv.place].join('/')
 if(drag.last===key&&t?.loc)return
 drag.last=key
 const label=parts.length>1?parts.length+' items':lead.w+' × '+lead.h
 let html='',top=Infinity,left=Infinity,bottom=-Infinity
 let metric=plan.ok?'fits':'blocked'
 if(t?.loc){
  const clip=t.clip?intersect(t,t.clip):t
  const stamps=t.one?[{...lead,w:1,h:1,x:0,y:0}]:parts
  for(const p of stamps){
   const gx=t.x+(col+p.x)*t.n,gy=t.y+(row+p.y)*t.n,w=p.w*t.n,h=p.h*t.n
   left=Math.min(left,gx)
   top=Math.min(top,gy);bottom=Math.max(bottom,gy+h)
   html+=ghost(p,gx-clip.x,gy-clip.y,w,h,t.n)
  }
  html='<div class="ghost-clip" style="'+pos(clip.x,clip.y,clip.w,clip.h)+'">'+html+'</div>'
 }else{
  const n=40
  for(const p of parts)html+=ghost(p,x+(p.x-.5)*n,y+(p.y-.5)*n,p.w*n,p.h*n,n,true)
  left=x+18;bottom=y+19;top=y-22;metric='between'
 }
 const reason=t?.tab?(t.tab===inv.place?'Choose a cell':'Hold to switch'):t?.loc?(plan.label&&plan.ok?plan.label:plan.reason):'Choose a cell'
 const tx=clamp(Math.round(left),8,1695),ty=clamp(Math.round(bottom>920?top-37:bottom+8),8,1032)
 layer.innerHTML='<div class="'+metric+'">'+html+'<div class="drag-tag" style="'+pos(tx,ty)+'"><b>'+reason+'</b><span>'+label+'</span></div></div>'
}
function stopDrag(cancel=false){
 const old=drag;drag=null
 edgeReset()
 if(old?.pid&&game.hasPointerCapture(old.pid))game.releasePointerCapture(old.pid)
 if(cancel&&old?.before)selectOnly(old.before)
 overlay.innerHTML=underlay.innerHTML=''
 game.classList.remove('moving')
 game.style.cursor='default'
 markSelection()
}
function finishMove(plan){
 if(!applyPlan(plan))return tell('Placement changed')
 if(plan.moves.some(m=>m.loc==='worn'))state.scroll.pack=0
 if(plan.moves.length<=1||plan.moves.some(m=>m.loc==='worn'))selected.clear()
 paint();drawBags()
}
function releasePointer(e){
 const d=drag
 if(d.kind==='press'){
  if(!d.toggle&&!d.add)selectOnly([d.id])
  stopDrag();return
 }
 if(d.kind==='box'){
  drawBox(...point(e));stopDrag();return
 }
 if(d.kind!=='move'){stopDrag();return}
 blockDouble=performance.now()+220
 const {plan}=previewMove(...point(e))
 stopDrag(!plan.ok)
 if(!plan.ok)return
 const loaded=plan.moves.map(m=>[byId(m.id),m.loc]).find(([i,loc])=>loc==='ground'&&i.loc==='worn'&&pack(i)&&inside(i).length)
 if(loaded&&!plan.moves.some(m=>m.loc==='worn'))return confirmDrop(loaded[0],plan)
 finishMove(plan)
}
seedWeapons();paint()
