/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */
const WWHUD=(()=>{
const white='#f3f1e7',bone='#dbdbd3',faint='#a5aba7',amber='#e0b860',red='#e4785b'
const g=(x,y,s,t='',o=1)=>'<g transform="translate('+x+' '+y+') '+t+'" opacity="'+o+'">'+s+'</g>'
const p=(d,c=white,b='none',w=1)=>'<path d="'+d+'" fill="'+c+'" stroke="'+b+'" stroke-width="'+w+'" stroke-linecap="round" stroke-linejoin="round"/>'
const line=(d,c=white,w=1)=>p(d,'none',c,w)
const r=(x,y,w,h,c=white,o=1)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" fill="'+c+'" opacity="'+o+'"/>'
const txt=(x,y,str,size=14,col=white,align='start',wt=600)=>'<text font-family="Roboto" x="'+x+'" y="'+y+'" font-size="'+size+'" font-weight="'+wt+'" text-anchor="'+align+'" fill="'+col+'">'+str+'</text>'
const end=(x,y,s,n=14,c=white)=>txt(x,y,s,n,c,'end')
const mid=(x,y,s,n=14,c=white)=>txt(x,y,s,n,c,'middle')
const shad=s=>g(1,1,s.replace(/#[a-fA-F0-9]{6}/g,'#080a0b'),'',.82)+s
function frame(w,h,a=.44){return r(0,0,w,h,'#0a0e0f',a)+g(0,0,line('M.5 .5H'+(w-.5)+'V'+(h-.5)+'H.5Z','#cbd1c8',1),'',.28)}
// Mirrors the Bevy dial in src/ui/hud/minimap.rs. The demo sheet is 1 px/m.
function mini(heading,range=150) {
 const R=88, turn=-heading, span=1024*R/range
 const hot='#F2F0E8', ink='#08090A', light='#D4D2C8'
 const decal=(file,x,y,size)=>'<image x="'+x+'" y="'+y+'" width="'+size+'" height="'+size+'" href="data/'+file+'.png"/>'
 const shadow=s=>g(1,1,s.replace(/#[a-fA-F0-9]{6}/g,ink),'',.75)+s
 const rot='rotate('+turn+')'
 let s=`<defs>
  <clipPath id="mapDisc"><circle r="88"/></clipPath>
  <radialGradient id="rimShade">
   <stop offset="72%" stop-color="#08090A" stop-opacity="0"/>
   <stop offset="79%" stop-color="#08090A" stop-opacity=".029"/>
   <stop offset="86%" stop-color="#08090A" stop-opacity=".118"/>
   <stop offset="93%" stop-color="#08090A" stop-opacity=".264"/>
   <stop offset="100%" stop-color="#08090A" stop-opacity=".47"/>
  </radialGradient>
  <mask id="pointerMask" maskUnits="userSpaceOnUse" x="-8" y="-8" width="16" height="16">${decal('player_arrow',-8,-8,16)}</mask>
 </defs>
 <circle cx="1" cy="1" r="87.5" stroke="#08090A" stroke-opacity=".6" fill="none"/>
 <g clip-path="url(#mapDisc)">
  <circle r="88" fill="#08090A" fill-opacity=".38"/>
  ${g(0,0,decal('example_map',-span/2,-span/2,span),rot,.86)}
  <circle r="88" fill="url(#rimShade)"/>
  ${g(0,0,decal('view_cone',-88,-88,176),'',.09)}
 </g>
 <circle r="43.5" stroke="#8E9699" stroke-opacity=".35" fill="none"/>
 <circle r="87.5" stroke="#D4D2C8" stroke-opacity=".75" fill="none"/>`
 const ticks=r(0,-87,1,3,hot)+r(80,0,7,1,hot)+r(0,80,1,7,hot)+r(-87,0,7,1,hot)
 s+=g(0,0,ticks+g(0,-77,shadow(mid(0,4,'N',12,'#C9A24A')),'rotate('+heading+')'),rot)
 s+=shadow('<rect x="-8" y="-8" width="16" height="16" mask="url(#pointerMask)" fill="'+hot+'"/>')
 s+=shadow(txt(86,85,Math.round(range)+' M',10,light,'end',400))
 s+=shadow(txt(-44,107,'X',10,light)+txt(-33,107,'1482',13,hot)+txt(8,107,'Y',10,light)+txt(19,107,'0937',13,hot))
 return g(R,R,s)
}
function clock(scene){
 let cloud=line('M5 15H16Q21 15 20 11Q20 8 17 8Q16 3 11 3Q7 3 6 8Q2 8 2 12Q2 15 5 15Z',white,1.65)
 if(scene===2)cloud+=line('M6 18l-1 2M11 18l-1 2M16 18l-1 2',white,1.5)
 return frame(203,69,.39)+r(0,37,203,1,bone,.23)+shad(txt(12,28,['09:12','10:48','13:00'][scene],25)+end(190,26,'15 OCT',14,bone)+g(11,42,cloud)+txt(41,59,scene===2?'RAIN':'OVERCAST',13)+end(190,59,'AUTUMN',13,bone))
}
function tape(h,exact){
 let b=''
 for(let n=Math.floor(h/5)*5-50;n<h+50;n+=5){
 const x=(n-h)*4,d=(n+360)%360,alpha=Math.max(0,Math.min(1,(190-Math.abs(x))/53)),card=d%90===0
 let t=d%45===0?['N','NE','E','SE','S','SW','W','NW'][d/45]:d%30===0?d:''
 b+=g(x,8,r(0,0,card?2:1,card?10:t?8:4,white,t?1:.85)+(t?mid(0,26,t,card?15:12):''),'',alpha)
 }
 return shad(b+p('M-5 0H5L0 6Z',amber)+(exact?mid(0,54,String(h).padStart(3,'0')+'°',15):''))
}
function grenade(frag){
 return frag?line('M-2 -4V-8H3L7 -5 8 -1M3 -7V-3',white,1.7)+'<circle cy="2" r="5.7" fill="none" stroke="'+white+'" stroke-width="2"/>':line('M-2 -5V-8H3L7 -5V2M-4 -4H4V8H-4ZM-3 0H3',white,1.8)
}
function weapon(k){
 let ammo=[24,6,0][k],col=[white,amber,red][k],modes=['SAFE','SEMI','AUTO']
 let s=frame(232,100,.43)+r(0,40,232,1,bone,.25)+r(0,70,232,1,bone,.25)
 let t=txt(12,27,'AK-74',17)+end(179,31,ammo,29,col)+end(220,30,'/ 30',16,bone)
 modes.forEach((name,i)=>t+=g(12+38*i,60,txt(0,0,name,13),'',i===2-k?1:.45))
 t+=end(194,60,'RESERVE',12,bone)+end(220,60,[90,30,0][k],15)
 ;[[2,1,0][k],[1,0,0][k]].forEach((n,i)=>t+=g(20+47*i,85,grenade(i===0)+txt(15,5,n,14),'',n?1:.45))
 return s+shad(t+end(220,90,'5.45×39',13,bone))
}
function view(v,scene,k,h,held=false,events={}){
 let s='',scale=v.scale/100
 if(!v.enabled)return ''
 function add(x,y,dx,dy,art){s+=g(x-dx*scale,y-dy*scale,art,'scale('+scale+')')}
 const show=key=>v[key]==='Always'||(v[key]==='Contextual'&&(held||events[key]))
 if(show('clock'))add(26,25,0,0,clock(scene))
 if(show('compass'))add(960,25,0,0,tape(h,held||v.bearing))
 if(show('map'))add(1904,16,176,0,mini(h,v.range))
 if(show('gun') || (v.gun==='Contextual' && k===2))add(1894,1055,232,100,weapon(k))
 if(v.crosshair)s+=r(959,539,3,3,white)
 return g(0,0,s,'',v.opacity/100)
}
return {g,r,p,txt,mid,weapon,view,mini,clock,shad}
})()
