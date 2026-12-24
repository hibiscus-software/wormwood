// All math in the preview's 978 × 652 local plane. A cell and its label
// stay upright. The model owns every attachment point, including empty ones.
const FloatSlots=(()=>{
 const W=978,H=652,dx=94,dy=104
 // Preferred offsets at the side view. Attachments on the ends splay outward.
 const hints={
  stock:[-25,-142],adapter:[-41,-169],rear:[-37,-139],upper:[26,-163],
  guard:[-26,-148],front:[7,-130],muzzle:[55,-111],
  pad:[-16,153],grip:[-55,150],mag:[-8,166],fore:[31,190],barrel:[-17,201],suppressor:[18,112]
 }
 const bounds=(v,lo,hi)=>Math.min(hi,Math.max(lo,v))
 const clampPoint=p=>{p.x=bounds(p.x,54,W-54);p.y=bounds(p.y,63,H-68)}
 const norm=(a,b)=>Math.hypot(a,b)||1
 // Keep cells clear of the local projected silhouette, even in a steep view.
 function place(input,pose,obstacles,previous){
  const {yaw,pitch,zoom}=pose
  const cos=Math.cos(yaw),sin=Math.sin(yaw),tilt=Math.sin(pitch)*sin
  const turn=Math.cos(pitch)
  const a=input.map(({k,point},i)=>{
   const [ox,oy]=hints[k]
   const order={stock:-3,adapter:-2,rear:-1,upper:0,guard:1,front:2,muzzle:3,pad:-3,grip:-1.5,mag:-.5,fore:.5,barrel:1.5,suppressor:3}
   const end=Math.abs(sin),q=order[k]*.32
   const side=oy<0?-1:1
   // A small fan based on depth separates coincident projections when end-on.
   const spread=end*Math.max(0,1-1.7*Math.abs(tilt))
   const ux=cos*ox+tilt*oy*.90+spread*(q*238*Math.tanh(cos*6+.20*sin)+side*18)
   const uy=-tilt*ox+oy*turn+side*45*Math.abs(Math.sin(pitch))*(1-end)
   const len=norm(ux,uy),factor=Math.max(.82,Math.min(1,Math.sqrt(zoom)))
   const aim={x:point.x+ux*factor,y:point.y+uy*factor}
   if(len<105){aim.x=point.x+ux*104/len;aim.y=point.y+uy*104/len}
   clampPoint(aim)
   const last=previous?.[k]
   const keep=last&&Math.abs(last.ax-point.x)+Math.abs(last.ay-point.y)<135?.58:0
   return {k,ax:point.x,ay:point.y,x:aim.x*(1-keep)+(last?.x||0)*keep,
    y:aim.y*(1-keep)+(last?.y||0)*keep,aim,side}
  })
  function repel(p,r){
   const left=p.x-r.x0+42,right=r.x1-p.x+42,up=p.y-r.y0+53,down=r.y1-p.y+53
   if(Math.min(left,right,up,down)<=0)return
   const smallest=Math.min(p.x-left>53?left:Infinity,p.x+right<W-53?right:Infinity,
    p.y-up>62?up:Infinity,p.y+down<H-67?down:Infinity)
   if(smallest===left)p.x-=left
   else if(smallest===right)p.x+=right
   else if(smallest===up)p.y-=up
   else if(smallest===down)p.y+=down
  }
  // Symmetric position constraints. Only the callouts move, never the anchors.
  for(let n=0;n<24;n++){
   for(const p of a){
    if(n<9){p.x+=(p.aim.x-p.x)*.18;p.y+=(p.aim.y-p.y)*.18}
    if(n<15)for(const r of obstacles)repel(p,r)
    clampPoint(p)
   }
   for(let i=0;i<a.length;i++)for(let j=i+1;j<a.length;j++){
    const p=a[i],q=a[j],x=q.x-p.x,y=q.y-p.y
    let u=dx-Math.abs(x),v=dy-Math.abs(y)
    if(u<=0||v<=0)continue
    if((u<v*1.24&&p.side===q.side)||u<v*.72){
     const d=(Math.sign(x)||1)*(u*.5+.15);p.x-=d;q.x+=d
    }else{
     const d=(Math.sign(y)||1)*(v*.5+.15);p.y-=d;q.y+=d
    }
    clampPoint(p);clampPoint(q)
   }
  }
  // Guarantee non-intersecting full hit boxes even at 3× with a clipped gun.
  const settled=[]
  const conflict=(x,y)=>settled.some(p=>Math.abs(p.x-x)<92&&Math.abs(p.y-y)<101)
  for(const p of a){
   p.x=Math.round(p.x);p.y=Math.round(p.y)
   if(conflict(p.x,p.y)){
    let best=Infinity,bx=0,by=0
    for(let x=54;x<=924;x+=10)for(let y=63;y<=584;y+=10){
     let cost=(x-p.x)**2+(y-p.y)**2
     if(cost>=best||conflict(x,y))continue
     if(obstacles.some(r=>x>r.x0-40&&x<r.x1+40&&y>r.y0-51&&y<r.y1+51))cost+=30000
     if(cost<best){bx=x;by=y;best=cost}
    }
    p.x=bx;p.y=by
   }
   settled.push(p)
  }
  return Object.fromEntries(a.map(p=>[p.k,p]))
 }
 // Clip the line, rather than clamping a falsely positioned socket to the edge.
 function leader(p,point){
  const x=point.x-p.x,y=point.y-p.y
  const t=Math.min(1,x>0?(W-2-p.x)/x:x<0?(2-p.x)/x:1,y>0?(H-2-p.y)/y:y<0?(2-p.y)/y:1)
  const endX=p.x+x*t,endY=p.y+y*t
  const start=Math.min(t,31/Math.max(.001,Math.abs(x),Math.abs(y)))
  const startX=p.x+x*start,startY=p.y+y*start
  return {d:'M'+startX.toFixed(1)+' '+startY.toFixed(1)+'L'+endX.toFixed(1)+' '+endY.toFixed(1),
   x:endX,y:endY,inside:t===1}
 }
 return {place,leader}
})()

