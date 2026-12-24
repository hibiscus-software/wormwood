// Gear B. Local sample IDs distinguish inventory instances from game definitions.
// Numbers in this study are illustrative UI fixtures. Do not write them to game data.
const Parts={
 lower:['WPN_AR_BRN180','BRN-180',.45,2,1,0],
 upper:['MOD_UPPER_BRN180_GEN3','Gen 3 upper',.85,3,1,-2],
 barrel:['MOD_BARREL_BRN180_556_13P9IN','13.9 in barrel',.70,3,1,-4],
 longtube:['MOD_BARREL_BRN180_556_16IN','16 in barrel',.80,3,1,-6,'barrel'],
 guard:['MOD_HGUARD_BRN180_MED','Medium handguard',.26,2,1,2],
 longrail:['MOD_HGUARD_BRN180_LONG','Long handguard',.34,3,1,1,'guard'],
 muzzle:['MOD_MUZZLE_PWS_FRC_TRIAD','PWS FRC Triad',.06,1,1,-1],
 suppressor:['MOD_SUPP_OCL_POLONIUM','OCL Polonium',.36,2,1,-6],
 grip:['MOD_PGRIP_MAGPUL_MOE_BLK','MOE grip',.09,1,1,5],
 mag:['MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK','PMAG 30',.11,1,2,-2],
 fore:['MOD_FGRIP_BCM_MOD_3_MLOK_BLK','BCM Mod 3',.08,1,1,4],
 adapter:['MOD_STOCKADPT_SIG_1913_LPT','SIG 1913 adapter',.19,2,1,-1],
 stock:['MOD_STOCK_MAGPUL_CTR','Magpul CTR',.25,2,1,3],
 pad:['MOD_BUTTPAD_MAGPUL_CTR','CTR butt pad',.04,1,1,1],
 front:['MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT','MBUS Pro front',.04,1,1,-1],
 rear:['MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR','MBUS Pro LR rear',.05,1,1,-1]
}
const slotNames={upper:'Upper',grip:'Pistol grip',mag:'Magazine',adapter:'Adapter',barrel:'Barrel',guard:'Handguard',rear:'Rear sight',front:'Front sight',fore:'Foregrip',stock:'Stock',pad:'Butt pad',muzzle:'Muzzle',suppressor:'Suppressor'}
const childSlots={lower:['upper','grip','mag','adapter'],upper:['barrel','guard','rear'],barrel:['muzzle'],muzzle:['suppressor'],guard:['front','fore'],adapter:['stock'],stock:['pad']}
const required=['grip','upper','barrel','guard']
const bands=[['stock','adapter','rear','upper','guard','front','muzzle'],['pad','grip','mag','fore','barrel','suppressor']]
const interfaceFor=key=>Parts[key][6]||key
const part=(key,id=key)=>({key,id,children:{},pose:{}})
function treeNodes(root,depth=0,out=[]){
 out.push({node:root,depth})
 for(const k of childSlots[interfaceFor(root.key)]||[])if(root.children[k])treeNodes(root.children[k],depth+1,out)
 return out
}
function bySlot(root){
 const slots={}
 for(const {node} of treeNodes(root))for(const key of childSlots[interfaceFor(node.key)]||[])slots[key]={parent:node,item:node.children[key]}
 return slots
}
function missing(root){
 return Object.entries(bySlot(root)).filter(([key,v])=>required.includes(key)&&!v.item).map(([key])=>slotNames[key])
}
function stats(tree){
 const nodes=treeNodes(tree),s=bySlot(tree),has=k=>!!s[k]?.item,folded=s.adapter?.item?.pose.folded
 const total=n=>nodes.reduce((sum,{node})=>sum+Parts[node.key][n],0)
 const isLong=s.barrel?.item?.key==='longtube',barrel=has('barrel'),stock=has('stock')&&!folded
 const count=tree.key==='lower'?(2+Number(has('upper'))+Number(barrel)+Number(isLong)+Number(stock)):Math.max(...nodes.map(({node:n})=>Parts[n.key][3]),tree.key==='upper'&&barrel?(isLong?5:4):1)
 const tall=tree.key==='lower'?1+Number(has('grip')||has('mag')):Math.max(...nodes.map(({node:n})=>Parts[n.key][4]))
 return {weight:+total(2).toFixed(3),size:[count,tall],ergo:58+total(5)-(folded?5:0),
  recoil:barrel?94-Number(stock)*12-Number(has('muzzle'))*4-Number(has('fore'))*2-Number(has('pad')&&stock)*2:null,
  moa:barrel?(isLong?1.9:2.2):null,speed:barrel?(isLong?860:820):null}
}
function gearPart(tree,loc,x=0,y=0,angle=0){
 const [def,label]=Parts[tree.key],values=stats(tree),weapon=tree.key==='lower'
 return {key:tree.key,id:tree.id,tree,def,label,name:weapon?'Brownells BRN-180':label,
  mass:values.weight,size:angle%2?values.size.slice().reverse():values.size,loc,x,y,angle,wear:94,
  category:weapon?'Rifle':'Weapon part',type:weapon?'weapon':'part',
  detail:weapon?['Status',missing(tree).length?'Missing parts':'Complete']:['Slot',slotNames[interfaceFor(tree.key)]],
  desc:weapon?'A modular rifle with a Gen 3 upper. Open Modding to check fitted parts and compare alternatives.':
   label+' for the BRN-180. '+(Parts[tree.key][6]?'This alternative uses a lengthened preview mesh.':'Fitted accessories travel with this part.')}
}
function initialRifle(){
 const t=part('lower','rifle')
 function fill(node){
  for(const slot of childSlots[node.key]||[]){
   if(['fore','suppressor'].includes(slot))continue
   fill(node.children[slot]=part(slot))
  }
 }
 fill(t);return t
}
function seedWeapons(){
 for(const i of at('ground'))i.y+=4
 Object.assign(byId('wrench'),{loc:'ground',x:5,y:0})
 for(const [t,loc,x,y]of [[initialRifle(),'ground',0,0],[part('longtube'),'ground',0,2],[part('longrail'),'ground',3,2],
 [part('suppressor'),'ground',6,1],[part('fore'),'ground',6,2],[part('mag','spareMag'),'pine:0',5,0],
 [part('grip','spareGrip'),'pine:0',0,0],[part('muzzle','pocketTriad'),'pocket1',0,0]]){
   inv.db[t.id]=gearPart(t,loc,x,y)
 }
}
function sourceRank(i){
 if(carried(i))return 0
 if(parent(i))return bags.some(b=>b.id===parent(i).id)?1:9
 return i.loc==='ground'?2:3
}
function available(i){return !!i&&reach(i)&&sourceRank(i)<9}
function candidates(k){
 return list().filter(i=>i.tree&&interfaceFor(i.key)===k&&available(i)).sort((a,b)=>sourceRank(a)-sourceRank(b))
}
function destination(item,others,loc,x,y){
 const [w,h]=item.size,[a,b]=dims(loc)
 return x>=0&&y>=0&&x+w<=a&&y+h<=b&&!others.some(o=>o.loc===loc&&x<o.x+o.size[0]&&x+w>o.x&&y<o.y+o.size[1]&&y+h>o.y)
}
function park(item,others,old){
 const fits=(loc,x,y)=>destination(item,others,loc,x,y)
 if(old&&fits(old.loc,old.x,old.y))return {loc:old.loc,x:old.x,y:old.y}
 for(const loc of pockets.concat(zones(wearing()),['ground'])){
  const [w,h]=dims(loc)
  for(let y=0;y<h;y++)for(let x=0;x<w;x++)if(fits(loc,x,y))return {loc,x,y}
 }
 return null
}
// A proposal owns all mutations until both footprints and the whole tree validate.
function propose(id,slot,incoming='',pose=''){
 const live=byId(id),newItem=incoming?byId(incoming):null
 if(!live?.tree||!available(live)||(incoming&&!available(newItem)))return {reason:'Out of reach'}
 const tree=structuredClone(live.tree),entry=bySlot(tree)[slot]
 if(!entry||(incoming&&(!newItem.tree||interfaceFor(newItem.key)!==slot)))return {reason:'Wrong interface'}
 const old=entry.item
 if(!old&&!newItem)return {reason:'Empty slot'}
 if(pose){
  if(!old||!({adapter:['folded'],stock:['extended'],front:['raised'],rear:['raised']}[slot]||[]).includes(pose))return {reason:'Unavailable'}
  old.pose[pose]=!old.pose[pose]
 }else{
  if(slot==='barrel'&&!list().some(i=>i.key==='tools'&&carried(i)))return {reason:'Needs tool roll'}
  if(newItem)entry.parent.children[slot]=structuredClone(newItem.tree)
  else delete entry.parent.children[slot]
 }
 const items=bySlot(tree)
 if(items.guard?.item?.key==='longrail'&&items.barrel?.item?.key!=='longtube')return {reason:'Needs 16 in barrel'}
 let rifle=gearPart(tree,live.loc,live.x,live.y,live.angle||0)
 const others=list().filter(i=>i!==live&&i!==newItem)
 if(!destination(rifle,others,live.loc,live.x,live.y))return {reason:'No space'}
 let removed
 if(old&&!pose){
  removed=gearPart(old,'ground')
  const place=park(removed,others.concat(rifle),newItem)
  if(!place)return {reason:'No space'}
  Object.assign(removed,place)
 }
 return {rifle,removed,incoming,tree}
}
function applyChange(id,slot,incoming='',pose=''){
 const next=propose(id,slot,incoming,pose)
 if(next.reason)return next
 if(incoming)delete inv.db[incoming]
 inv.db[id]=next.rifle
 if(next.removed)inv.db[next.removed.id]=next.removed
 cleanKeys()
 return next
}
