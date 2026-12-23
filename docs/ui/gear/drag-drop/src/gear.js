const Gear=(()=>{
const order=['earpiece','headwear','face_cover','armband','dogtag','body_armor','eyewear','on_sling','holster','on_back','sheath']
const mounts=['rig','belt','pack']
const names={earpiece:'Headset',headwear:'Headwear',face_cover:'Face cover',armband:'Armband',dogtag:'Dogtag',body_armor:'Body armor',eyewear:'Eyewear',on_sling:'On sling',holster:'Holster',on_back:'On back',sheath:'Sheath',rig:'Tactical rig',belt:'Belt',pack:'Backpack',pockets:'Pockets',special:'Special slots'}
const white='#ecebe2',bone='#d6d6cc',grey='#a3aaa9',steel='#818b8b',line='#424847',gold='#cfab5c',dark='#101314'
const rect=(x,y,w,h,c,o=1)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" fill="'+c+'" opacity="'+o+'"/>'
const box=(x,y,w,h,c,o=1)=>'<rect x="'+(x+.5)+'" y="'+(y+.5)+'" width="'+(w-1)+'" height="'+(h-1)+'" fill="none" stroke="'+c+'" opacity="'+o+'"/>'
const text=(x,y,t,z=14,c=bone,align='start',wt=600)=>'<text x="'+x+'" y="'+y+'" fill="'+c+'" text-anchor="'+align+'" font-weight="'+wt+'" font-size="'+z+'">'+t+'</text>'
const mid=(x,y,t,z,c,wt)=>text(x,y,t,z,c,'middle',wt)
const end=(x,y,t,z,c,wt)=>text(x,y,t,z,c,'end',wt)
const fresh=()=>({open:true,place:'ground',index:{rig:0,belt:0,pack:2},scroll:{ground:0,stash:0,rig:0,belt:0,pack:0},hover:'',hits:[],squares:[],areas:{}})
function measure(item){
 if(!item)return {item:null,capacity:0,height:0,bands:[],cell:46}
 const gap=8
 const bands=item.bands
 let cell=46
 for(const row of bands){
  const cols=row.reduce((v,[w])=>v+w,0)
  cell=Math.min(cell,Math.floor((292-gap*(row.length-1))/cols))
 }
 const capacity=bands.flat().reduce((v,[w,h])=>v+w*h,0)
 const height=bands.reduce((v,row)=>v+Math.max(...row.map(p=>p[1]))*cell+gap,-gap)
 return {item,capacity,height,bands,cell}
}
function draw(s){
 const X=114,Y=62,W=1692,H=956,A=578,B=1234,T=104,U=145,F=976,D=891,R=X+W
 s.place=inv.place
 const active=wearing()
 s.index.pack=active?active.storage||2:0
 const field=s.place==='ground'
 const items=Object.fromEntries(mounts.map(k=>[k,measure(Storage[k][s.index[k]])]))
 const count=7+mounts.reduce((v,k)=>v+items[k].capacity,0)
 s.areas={};s.compartments=[]
 let out=''
 const ink=t=>out+=t
 s.hits=[];s.squares=[]
 const hit=(k,x,y,w,h)=>s.hits.push({k,x,y,w,h})
 const square=(k,x,y,w,h)=>{s.squares.push({k,x,y,w,h});if(w!==h)throw Error(k)}
 ink('<defs><pattern id="hatch" width="9" height="9" patternUnits="userSpaceOnUse"><path d="M-2 7L2 11M0 0L9 9M7 -2L11 2" stroke="#363b3a" stroke-width="2" opacity=".52"/></pattern></defs>')
 ink(rect(0,0,1920,1080,'#070a0b',.43)+rect(X,Y,W,H,'#101314',.93)+box(X,Y,W,H,'#515655')+rect(X+1,Y+1,W-2,40,'#191d1e')+rect(X,T-1,W,1,line))
 ;['CHARACTER','GEAR','HEALTH','SKILLS','QUESTS','MAP'].forEach((t,i)=>{
 let x=X+i*124
 if(i===1)ink(rect(x,Y+1,124,40,'#292e2f')+rect(x,T-3,124,2,gold))
 ink(mid(x+62,Y+26,t,14,i===1?white:grey))})
 ink(end(R-94,Y+26,weight().toFixed(1)+' / 40.0 KG',14,grey)+end(R-22,Y+26,inv.hideout?'18:30':'10:48',15,white))
 ink(rect(A,T,1,D-T,line)+rect(B,T,1,F-T,line)+rect(X,T,W,40,'#1c2021',.8)+rect(X,U-1,W,1,line))
 for(let [left,right,title,sub] of [[X,A,'EQUIPMENT','0 / 11'],[A,B,'CARRIED',used(list().filter(i=>carried(i)&&!pack(i)))+' / '+count+' CELLS'],[B,R,inv.hideout?'':field?'GROUND':'STASH',field?at('ground').length+' NEARBY':used(at('stash'))+' / 288 CELLS']])
 ink(text(left+19,T+26,title,15,white)+end(right-19,T+26,sub,13,grey))
 if(inv.hideout){
  for(const [k,x] of [['stash',B+1],['ground',B+119]]){
   if(k===inv.place)ink(rect(x,T,118,39,'#292e2f')+rect(x,T+37,118,2,gold))
   ink(mid(x+59,T+26,k.toUpperCase(),15,k===inv.place?white:grey))
   hit('tab:'+k,x,T,118,39)
  }
 }
 function empty(x,y,w,h){
 ink(rect(x,y,w,h,'#0e1112',.73)+rect(x,y,w,h,'url(#hatch)',.29)+box(x,y,w,h,'#454a49',.91))
 }
 function slot(k,i,j,w=132,h=132,off=0){
 const x=133+i*146,y=160+j*164+off
 const key=({on_sling:'2',on_back:'3',holster:'1',sheath:'V'})[k]
 ink(rect(x,y,w,20,'#303536',.9)+text(x+6,y+15,names[k].toUpperCase(),13,white))
 if(key)ink(end(x+w-7,y+15,key,12,grey))
 if(w===132&&h===132)square(k,x,y+20,w,h)
 empty(x,y+20,w,h)
 }
 ;['earpiece','headwear','face_cover'].forEach((k,i)=>slot(k,i,0))
 slot('armband',0,1,132,51);slot('dogtag',0,1,132,51,81)
 slot('body_armor',1,1);slot('eyewear',2,1)
 slot('on_sling',0,2,278);slot('holster',2,2);slot('on_back',0,3,278);slot('sheath',2,3)
 const sx=133,vy=855
 ink(rect(sx,823,426,1,line))
 const vit=['M-3 -8H3V-3H8V3H3V8H-3V3H-8V-3H-3Z','M0 -10Q-7 0 -7 3A7 7 0 0 0 7 3Q7 0 0 -10Z','M2 -10L-7 2H-1L-3 10L7 -3H1Z']
 ;['440','82','91'].forEach((v,i)=>{let cx=sx+14+i*147,c=['#b5cf7a','#86c0de','#e5cf79'][i];ink('<path d="'+vit[i]+'" fill="'+c+'" transform="translate('+cx+' '+vy+')"/>'+text(cx+17,vy+7,v,21,c)+text(cx+(i?42:52),vy+6,i?'/ 100':'/ 440',13,grey,'start',400))})
 // A fixed, two-pixel frame covers all four scrolling viewport edges.
 const seam='#363e3d'
 const frame=(x,y,w,h)=>box(x,y,w,h,seam)+box(x+1,y+1,w-2,h-2,seam)
 // One outline per compartment. Shared edges are single, light strokes.
 function compartment(k,x,y,cols,rows,n){
  const w=cols*n,h=rows*n
  s.compartments.push({k,x,y,w,h,cols,rows,n})
  ink(rect(x,y,w,h,'#171c1d',.86)+box(x,y,w,h,'#515957'))
  for(let i=1;i<cols;i++)ink(rect(x+i*n,y+1,1,h-2,'#707976',.9))
  for(let j=1;j<rows;j++)ink(rect(x+1,y+j*n,w-2,1,'#707976',.9))
  for(let j=0;j<rows;j++)for(let i=0;i<cols;i++)square(k,x+i*n,y+j*n,n,n)
 }
 function viewport(k,x,y,w,h,total,barX,step,render){
   if(!total||!h){s.scroll[k]=0;return}
   const max=Math.max(0,total-h),off=s.scroll[k]=Math.max(0,Math.min(max,Math.round(s.scroll[k])))
   const len=Math.max(28,Math.round(h*h/Math.max(h,total))),p=y+(max?Math.round((h-len)*off/max):0)
   s.areas[k]={x,y,w,h,max,len,p,step,barX}
   ink('<clipPath id="storage-'+k+'"><rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'"/></clipPath><g clip-path="url(#storage-'+k+')">')
   render(y-off)
   ink('</g>')
   if(k===s.place)ink(frame(x,y,w,h))
   if(!max)return
   ink(rect(barX,y,4,h,'#070a0b')+rect(barX,p,4,len,s.hover==='bar:'+k?white:'#89908d'))
   hit('bar:'+k,barX-5,y,14,h)
 }
 function section(k,x,y,room){
  const m=items[k],n=96,b=y+26,over=s.hover===k
  ink(rect(x,y,292,20,over?'#363c3c':'#2b3030')+text(x+7,y+15,names[k].toUpperCase(),13,white))
  if(m.item)ink(end(x+285,y+15,(k==='pack'?used(inside(active)):0)+' / '+m.capacity,13,grey))
  square(k+'_mount',x,b,n,n)
  empty(x,b,n,n)
  if(over)ink(box(x,b,n,n,'#929a97'))
  const label=m.item?(k==='pack'?active.label:m.item.name):'Not equipped'
  ink(text(x+110,b+(m.item?43:53),label,15,m.item?white:grey,'start',m.item?600:400))
  if(m.item&&k==='pack')ink(text(x+110,b+64,active.finish,14,grey,'start',400))
  if(k==='pack')hit(k,x,b,n,n)
  if(!m.item){s.scroll[k]=0;return}
  // Snap the top viewport to a cell boundary, counting the gaps between bands.
  let height=0
  for(const row of m.bands){
   const from=height+(height?8:0),rows=Math.max(...row.map(p=>p[1]))
   const fit=Math.min(rows,Math.floor((room-from)/m.cell))
   if(fit>0)height=from+fit*m.cell
   if(fit<rows)break
  }
  viewport(k,x,y+132,292,height,m.height,x+299,m.cell,top=>{
    for(const row of m.bands){
     let left=x
     for(const [cw,rh] of row){
       compartment(k,left,top,cw,rh,m.cell)
       left+=cw*m.cell+8
     }
     top+=Math.max(...row.map(p=>p[1]))*m.cell+8
    }
  })
 }
 // Fixed mount headers. Short grids fit their contents. Long grids scroll
 // separately so both mounts and the pocket row remain available.
 ink(rect(906,160,1,600,'#353a39'))
 const available=600-2*132-24
 const rigH=Math.min(items.rig.height,available-Math.min(items.belt.height,available/2))
 const beltH=Math.min(items.belt.height,available-rigH)
 section('rig',597,160,rigH)
 section('belt',597,160+132+rigH+24,beltH)
 section('pack',924,160,468)
 ink(rect(597,776,619,1,line))
 // Rows are painted continuously. Compartment records define legal item spans.
 function fixedRow(k,x,groups,span){
  const n=52,y=815,w=n*groups*span,hatched=k==='special'
  ink(rect(x,y-20,w,20,'#303536',.9)+text(x+6,y-5,names[k].toUpperCase(),13,white))
  ink(rect(x,y,w,n,hatched?'#0e1112':'#171c1d',hatched ? .73 : .86))
  if(hatched)ink(rect(x,y,w,n,'url(#hatch)',.29))
  ink(frame(x,y,w,n))
  for(let group=0;group<groups;group++){
   const left=x+group*span*n
   if(group)ink(rect(left-1,y,2,n,seam))
   s.compartments.push({k,x:left,y,w:span*n,h:n,cols:span,rows:1,n})
   for(let i=0;i<span;i++){
    if(i)ink(rect(left+i*n,y+2,1,n-4,'#5c6563'))
    square(k,left+i*n,y,n,n)
   }
  }
 }
 fixedRow('pockets',597,2,2)
 fixedRow('special',924,3,1)
 const rows=field?18:36
 viewport(s.place,1254,160,528,792,rows*66,1794,66,top=>compartment(s.place,1254,top,8,rows,66))
 ink(rect(X,D,B-X,1,line)+rect(X+1,D+1,B-X-1,F-D-1,'#141819',.7)+text(133,D+47,'QUICK USE',13,grey))
 for(let i=0;i<10;i++){
 let x=322+i*71,y=D+10
 square('quick',x,y,65,65)
 ink(rect(x,y,65,65,'#101314')+box(x,y,65,65,'#404645')+rect(x+1,y+1,17,17,'#323735')+mid(x+9.5,y+13,String((i+1)%10),11,bone))
 }
 // All keycaps share a 34 x 22 box, centreline, baseline and fixed column pitch.
 ink(rect(X,F,W,1,line)+rect(X+1,F+1,W-2,40,'#191d1d'))
 const base=F+26
 function key(i,k,label,a){
 const x=X+19+i*164,hover=s.hover===a
 ink(rect(x,F+10,34,22,hover?'#363d3c':'#101415')+box(x,F+10,34,22,hover?'#a7afaa':'#626968'))
 ink(mid(x+17,base,k,13,white)+text(x+44,base,label,13,hover?white:grey))
 hit(a,x-4,F+3,156,36)
 }
 key(0,'TAB','CLOSE','open')
 key(1,'H',inv.hideout?'FIELD':'HIDEOUT','place')
 key(2,'F8','RESET','reset')
 ink(rect(X+503,F+11,1,20,line))
 ink(text(X+524,base,'DRAG EMPTY SPACE / SELECT',13,grey))
 ink(text(X+742,base,'CTRL + CLICK / TOGGLE',13,grey))
 ink(text(X+938,base,'R / ROTATE',13,grey))
 ink(end(R-190,base,'RIGHT-CLICK / ACTIONS',13,grey)+rect(R-174,F+14,1,14,line)+end(R-19,base,'DOUBLE-CLICK / INSPECT',13,grey))
 return out
}
function areaAt(s,x,y){
 return Object.keys(s.areas).find(k=>{
  const a=s.areas[k]
  return x>=a.x-6&&x<a.barX+9&&y>=a.y&&y<a.y+a.h
 })
}
function pick(s,x,y){return s.hits.find(a=>x>=a.x&&x<a.x+a.w&&y>=a.y&&y<a.y+a.h)?.k||''}
return {fresh,draw,pick,mounts,order,names,measure,areaAt}
})()
