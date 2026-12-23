// Session data for the Gear B interaction study. Dimensions are in inventory cells.
const Catalog={
 olive:{name:'BB-102 backpack',label:'BB-102',category:'Backpack',finish:'Olive drab',type:'pack',size:[3,4],mass:1.65,wear:86,
 desc:'An olive drab field pack with a deep main compartment and two smaller front pockets. Side straps cinch the load tight. Anything left inside travels with the pack.'},
 tan:{name:'BB-102 backpack',label:'BB-102',category:'Backpack',finish:'Coyote brown',type:'pack',size:[3,4],mass:1.65,wear:73,
 desc:'A coyote brown BB-102 with a reinforced base and two front pockets. The webbing is faded along the shoulders, but the compression straps still hold.'},
 gauze:{name:'Sterile gauze roll',label:'Gauze',category:'Medical',type:'med',size:[1,1],mass:.05,wear:100,detail:['Length','5 m'],
 desc:'A tightly wound roll of gauze in a paper wrapper. Small enough for a pocket or a quick-use slot.'},
 ipp:{name:'IPP-1 field dressing',label:'IPP-1',category:'Medical',type:'med',size:[1,1],mass:.12,wear:94,detail:['Type','Sealed'],
 desc:'An individual field dressing sealed in a green wrapper. The printed instructions are worn along the folds.'},
 can:{name:'Steel jerrycan',label:'Jerrycan',category:'Fuel container',size:[3,4],mass:4.2,wear:67,detail:['Fuel','0 / 20 L'],
 desc:'An empty, pressed-steel fuel can with a locking cap and a three-bar handle. The paint has worn through along the raised seams.'},
 oil:{name:'M-8V motor oil',label:'M-8V',category:'Vehicle supplies',size:[2,2],mass:3.85,wear:82,detail:['Oil','4 / 4 L'],
 desc:'A rectangular tin of engine oil with a folding wire handle. The red screw cap is still sealed.'},
 tools:{name:'Canvas tool roll',label:'Tool roll',category:'Tools',size:[3,1],mass:1.46,wear:78,detail:['Tools','8 pcs'],
 desc:'A set of spanners, pliers and a screwdriver tucked into stitched canvas sleeves. The canvas ties keep the tools together in transit.'},
 plugs:{name:'Spark plug set',label:'Plugs',category:'Vehicle parts',size:[2,1],mass:.24,wear:92,detail:['Quantity','4 pcs'],
 desc:'Four ceramic spark plugs in a divided box. A paper insert keeps the threads and electrodes apart.'}
}
const entries={
 pine:['olive','worn'],sand:['tan','ground',0,0],spare:['olive','stash',0,0],
 pocket1:['gauze','pocket0',0,0],pocket2:['ipp','pocket0',1,0],
 wrench:['tools','pine:0',0,0],motor:['oil','pine:0',0,1],kit:['plugs','pine:0',3,0],
 med1:['ipp','pine:1',0,0],med2:['gauze','pine:1',1,0],
 bonus:['tools','sand:0',0,0],roll:['gauze','sand:1',0,0],packet:['ipp','sand:1',1,0],
 fuel:['can','ground',3,0],part:['plugs','ground',6,0],bandage:['gauze','ground',6,1],tin:['oil','ground',6,2],aid:['ipp','ground',7,1],
 spare1:['tools','stash',3,0],spare2:['oil','stash',3,1],spare3:['can','stash',5,1],spare4:['ipp','stash',3,3],spare5:['gauze','stash',4,3],
 spare6:['plugs','spare:0',0,0]
}
function newSession(){
 const db={}
 for(const [id,[key,loc,x=0,y=0]] of Object.entries(entries))db[id]={...Catalog[key],id,key,loc,x,y}
 return {db,quick:{},place:'ground',hideout:false}
}
const inv=newSession()
const list=()=>Object.values(inv.db)
const byId=id=>inv.db[id]
const at=loc=>list().filter(i=>i.loc===loc)
const wearing=()=>at('worn')[0]
const pack=i=>i?.type==='pack'
const parent=i=>i.loc.includes(':')?byId(i.loc.split(':')[0]):null
const inside=p=>list().filter(i=>parent(i)===p)
const root=i=>parent(i)||i
const carried=i=>['pocket0','pocket1','worn'].includes(root(i).loc)
const reach=i=>!!i&&(carried(i)||root(i).loc===inv.place||(inv.hideout&&['ground','stash'].includes(root(i).loc)))
const mass=i=>i.mass+inside(i).reduce((n,j)=>n+j.mass,0)
const weight=()=>list().reduce((n,i)=>n+(carried(i)?i.mass:0),0)
const used=items=>items.reduce((n,i)=>n+i.size[0]*i.size[1],0)
const slots=p=>Storage.pack[p.storage||2].bands.flat()
const capacity=p=>slots(p).reduce((n,[w,h])=>n+w*h,0)
const dims=loc=>({ground:[8,18],stash:[8,36],pocket0:[2,1],pocket1:[2,1]})[loc]||slots(byId(loc.split(':')[0]))[Number(loc.split(':')[1])]
const zones=p=>p?slots(p).map((_,n)=>p.id+':'+n):[]
const pockets=['pocket0','pocket1']
function room(i,places,ignore){
 const [w,h]=i.size
 for(const loc of places){
  if(pack(i)&&loc!=='ground'&&loc!=='stash')continue
  const [cols,rows]=dims(loc),others=at(loc).filter(o=>o!==i&&o!==ignore)
  for(let y=0;y<=rows-h;y++)for(let x=0;x<=cols-w;x++){
   if(!others.some(o=>x<o.x+o.size[0]&&x+w>o.x&&y<o.y+o.size[1]&&y+h>o.y))return {loc,x,y}
  }
 }
 return null
}
const kg=n=>n.toFixed(2)+' kg'
const code=i=>i.size.join(' × ')
const isBound=i=>Object.values(inv.quick).includes(i.id)
const firstKey=()=>['4','5','6','7','8','9','0','1','2','3'].find(n=>!inv.quick[n])
function cleanKeys(){for(const [n,id] of Object.entries(inv.quick))if(!carried(byId(id)))delete inv.quick[n]}
function title(i){return i.finish?i.name+' / '+i.finish:i.name}
function locationOf(i){
 if(parent(i))return parent(i).label+' / '+parent(i).finish
 return ({worn:'Equipped',ground:'Ground',stash:'Stash',pocket0:'Pockets',pocket1:'Pockets'})[i.loc]
}
// Both the context menu and item windows consume this list. Destinations are
// recomputed on commit to avoid stale slot positions after changing a pack.
function actions(i){
 if(!reach(i))return []
 const a=[]
 const add=(id,label,icon,extra={})=>a.push({id,label,icon,...extra})
 const move=(id,label,icon,places)=>{
  const to=room(i,places)
  add(id,label,icon,{to,blocked:to?'':'No space'})
 }
 add('inspect','Inspect','inspect')
 if(pack(i)){
  add('open','Open','open')
  if(!carried(i)){
   const old=wearing()
   add('equip',old?'Swap backpack':'Equip','equip',{replace:old})
  }
 }
 if(i.key==='tools')add('pose',i.unrolled?'Roll up':'Unroll','tools')
 if(!pack(i)){
  if(!carried(i))move('take','Take','take',[...pockets,...zones(wearing())])
  if(parent(i)!==wearing()&&wearing()&&carried(i))move('pack','Move to backpack','pack',zones(wearing()))
  if(!pockets.includes(i.loc)&&i.size[1]===1&&i.size[0]<=2&&carried(i))move('pocket','Move to pockets','pocket',pockets)
  if(carried(i)&&i.type==='med'){
   const bound=isBound(i)
   add('bind',bound?'Remove shortcut':'Assign shortcut','bind',{blocked:!bound&&!firstKey()?'No slot':''})
  }
 }
 if(carried(i)){
  if(inv.place==='ground')move('drop','Drop','drop',['ground'])
  else move('store','Store','store',['stash'])
 }
 return a
}
function commit(i,id){
 const a=actions(i).find(a=>a.id===id)
 if(!a||a.blocked)return false
 if(a.to)Object.assign(i,a.to)
 else if(id==='equip'){
  // Both BB-102 variants use the same footprint. Check before switching.
  if(a.replace){
   const to=room(a.replace,[i.loc],i)
   if(!to)return false
   Object.assign(a.replace,to)
  }
  Object.assign(i,{loc:'worn',x:0,y:0})
 }else if(id==='bind'){
  if(!isBound(i))inv.quick[firstKey()]=i.id
  else for(const [n,v]of Object.entries(inv.quick))if(v===i.id)delete inv.quick[n]
 }else if(id==='pose')i.unrolled=!i.unrolled
 else return false
 cleanKeys()
 return true
}
