const game=document.getElementById('screen'),ui=document.getElementById('ui')
const state=Gear.fresh()
const pictures=Object.fromEntries(Object.entries(assets).map(([key,b64])=>[key,URL.createObjectURL(new Blob([Uint8Array.from(atob(b64),b=>b.charCodeAt(0))],{type:'image/png'}))]))
let drag=null
function paint(){
 game.classList.toggle('opened',state.open)
 let markup=state.open?Gear.draw(state):WWHUD.view({clock:'Always',compass:'Always',map:'Always',gun:'Off',scale:100,opacity:100,enabled:true},1,0,47)
 ui.innerHTML=markup.replace(/(?:xlink:)?href="((?:data)\/[^"]+)"/g,(_,src)=>'href="'+pictures[src]+'"')
}
function point(e){
 const b=game.getBoundingClientRect()
 return [(e.clientX-b.left)*1920/b.width,(e.clientY-b.top)*1080/b.height]
}
function activate(name){
 drag=null;game.style.cursor='default'
 Gear.act(state,name);paint()
}
let pointer=[]
function scroll(k,delta){
 if(!state.areas[k]?.max)return
 state.scroll[k]+=delta
 paint()
}
game.onpointerdown=e=>{
 if(!state.open||e.button!==0)return
 const [x,y]=pointer=point(e),target=Gear.pick(state,x,y)
 if(!target)return
 if(!target.startsWith('bar:')){activate(target);return}
 game.setPointerCapture?.(e.pointerId)
 const k=target.slice(4),a=state.areas[k]
 if(y<a.p||y>=a.p+a.len){state.scroll[k]=(y-a.y-a.len/2)*a.max/(a.h-a.len);paint()}
 drag={k,y,start:state.scroll[k]}
}
game.onpointermove=e=>{
 if(!state.open)return
 const [x,y]=pointer=point(e)
 if(drag){
  const a=state.areas[drag.k]
  state.scroll[drag.k]=drag.start+(y-drag.y)*a.max/(a.h-a.len)
  paint();return
 }
 const k=Gear.pick(state,x,y)
 if(k!==state.hover){
 state.hover=k;game.style.cursor=k.startsWith('bar:')?'ns-resize':k?'pointer':'default';paint()
 }
}
game.onpointerup=game.onpointercancel=window.onblur=()=>{drag=null}
game.onpointerleave=()=>{pointer=[];if(state.hover&&!drag){state.hover='';game.style.cursor='default';paint()}}
game.addEventListener('wheel',e=>{
 if(!state.open||drag||e.ctrlKey)return
 const k=Gear.areaAt(state,...point(e))
 if(!k||!state.areas[k].max)return
 e.preventDefault()
 let a=state.areas[k]
 scroll(k,Math.sign(e.deltaY)*a.step*Math.max(1,Math.round(Math.abs(e.deltaY)/100)))
},{passive:false})
window.onkeydown=e=>{
 if(e.ctrlKey||e.metaKey||e.altKey)return
 if(e.key==='Tab'){e.preventDefault();if(!e.repeat)activate('open');return}
 if(!state.open)return
 if(e.key==='PageDown'||e.key==='PageUp'){
  const k=Gear.areaAt(state,...pointer)||state.place
  e.preventDefault();scroll(k,(e.key==='PageDown'?1:-1)*state.areas[k].h);return
 }
 const k={Escape:'open',KeyH:'place',KeyX:'kit',KeyR:'clear'}[e.code]
 if(k&&!e.repeat){e.preventDefault();activate(k)}
}
paint()
