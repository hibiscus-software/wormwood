// Inventory geometry uses integral cells. A drag owns a provisional picture
// of item instances. Changes to the real inventory happen at commit only.
const isOutside=loc=>loc==='ground'||loc==='stash'
const canSee=loc=>isOutside(loc)?(loc===inv.place||inv.hideout):
  pockets.includes(loc)||loc==='worn'||(loc.includes(':')&&reach(byId(loc.split(':')[0]))&&zones(byId(loc.split(':')[0])).includes(loc))
const slotX=i=>i.x+(i.loc==='pocket1'?2:0)
const groupOf=i=>pockets.includes(i.loc)?'pockets':i.loc
const sizeOf=(i,turn)=>turn%2?[i.size[1],i.size[0]]:[...i.size]
function formation(ids,lead,grabX,grabY){
 const picked=[lead,...ids.filter(k=>k!==lead)].map(byId)
 const items=picked.filter(i=>!picked.includes(parent(i)))
 const anchor=items.includes(picked[0])?picked[0]:parent(picked[0])
 if(anchor!==picked[0]){grabX=0;grabY=0}
 const same=items.every(i=>groupOf(i)===groupOf(anchor))
 const parts=[]
 // Preserve the relative cell positions of a box selection. For selections from
 // different containers, lay out a compact group starting at the grabbed item.
 let x=0,y=0,height=0
 for(const i of [anchor,...items.filter(i=>i!==anchor)]){
  const [w,h]=i.size
  if(same){x=slotX(i)-slotX(anchor);y=i.y-anchor.y}
  else if(x&&x+w>4){x=0;y+=height;height=0}
  parts.push({id:i.id,x:x-grabX,y:y-grabY,w,h,angle:i.angle||0})
  if(!same){x+=w;height=Math.max(height,h)}
 }
 return {parts,turn:0}
}
function rotateGroup(g){
 for(const p of g.parts){
  // Rotate around the center of the cell that was actually grabbed.
  const {x,y,w,h}=p
  Object.assign(p,{x:1-y-h,y:x,w:h,h:w,angle:(p.angle+1)%4})
 }
 g.turn=(g.turn+1)%4
}
function overlap(a,b){
 return a.x<b.x+b.size[0]&&a.x+a.size[0]>b.x&&a.y<b.y+b.size[1]&&a.y+a.size[1]>b.y
}
function validateMoves(moves){
 if(!moves.length)return 'No items'
 const moving=new Set(moves.map(m=>m.id))
 if(moving.size!==moves.length)return 'Duplicate item'
 const occupied=list().filter(i=>!moving.has(i.id))
 for(const m of moves){
  const i=byId(m.id)
  if(!reach(i)||!canSee(m.loc))return 'Out of reach'
  if(!Number.isInteger(m.x)||!Number.isInteger(m.y)||!Number.isInteger(m.angle))return 'Invalid cell'
  const [w,h]=sizeOf(i,Math.abs(m.angle-(i.angle||0)))
  if(w!==m.size[0]||h!==m.size[1])return 'Size changed'
  if(m.loc==='worn'){
   if(!pack(i)||m.x||m.y)return 'Backpack only'
  }else{
   if(pack(i)&&!isOutside(m.loc))return 'Bag cannot go inside'
   if(m.loc.includes(':')&&moving.has(m.loc.split(':')[0]))return 'Moving container'
   const [cols,rows]=dims(m.loc)
   if(m.x<0||m.y<0||m.x+w>cols||m.y+h>rows)return 'Outside grid'
  }
  if(occupied.some(o=>o.loc===m.loc&&overlap(m,o)))return 'Occupied'
  occupied.push(m)
 }
 return ''
}
function planAt(group,loc,x,y){
 const parts=group.parts
 const single=parts.length===1&&byId(parts[0].id)
 const fail=reason=>({ok:false,reason,moves:[]})
 const finish=(moves,label)=>{
  const reason=validateMoves(moves)
  return {ok:!reason,reason,moves,label}
 }
 if(loc==='worn'){
  if(!pack(single))return fail('Backpack only')
  if(single.loc==='worn')return fail('Already equipped')
  const old=wearing()
  const moves=[{id:single.id,loc,x:0,y:0,size:[...single.size],angle:single.angle||0}]
  if(old){
   const to=room(old,[single.loc],single)
   if(!to)return fail('No room to swap')
   moves.push({id:old.id,...to,size:[...old.size],angle:old.angle||0})
  }
  return finish(moves,old?'Swap backpack':'Equip')
 }
 if(loc.startsWith('key:')){
  if(!single||single.type!=='med'||!carried(single))return fail('Carried medical item only')
  const slot=loc.slice(4)
  if(inv.quick[slot]&&inv.quick[slot]!==single.id)return fail('Shortcut occupied')
  return {ok:true,bind:slot,id:single.id,moves:[],label:'Assign shortcut'}
 }
 if(loc==='reserved')return fail('Wrong slot')
 if(!loc)return fail('Outside grid')
 const moves=[]
 for(const p of parts){
  let tx=x+p.x,ty=y+p.y,dest=loc
  if(loc==='pockets'){
   if(tx>=0&&tx<2&&tx+p.w>2)return fail('Pocket divider')
   dest=tx>=2?'pocket1':'pocket0'
   if(tx>=2)tx-=2
  }
  moves.push({id:p.id,loc:dest,x:tx,y:ty,size:[p.w,p.h],angle:p.angle})
 }
 return finish(moves,'Fits')
}
function applyPlan(plan){
 if(!plan.ok)return false
 if(plan.bind){
  const i=byId(plan.id)
  if(!i||!carried(i)||i.type!=='med'||(inv.quick[plan.bind]&&inv.quick[plan.bind]!==i.id))return false
  for(const [k,v] of Object.entries(inv.quick))if(v===i.id)delete inv.quick[k]
  inv.quick[plan.bind]=i.id
  return true
 }
 if(validateMoves(plan.moves))return false
 for(const m of plan.moves)Object.assign(byId(m.id),m,{size:[...m.size]})
 cleanKeys()
 return true
}
