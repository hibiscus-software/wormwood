# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
from pathlib import Path
import json,sys
out=Path(sys.argv[1])
data={k:v['events'] for k,v in json.loads((out/'grips.json').read_bytes())['clips'].items()}
poses=list(json.loads((out/'hand_poses.json').read_bytes())['poses'])
page="""<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Wormwood · Rifle pilot 03</title>
<style>
*{box-sizing:border-box}body{margin:auto;padding:3vh 4vw;background:#141916;color:#f4f4ec;font:16px/1.45 system-ui;max-width:1550px}
header,nav,footer{display:flex;align-items:center;gap:.6rem;flex-wrap:wrap;margin-bottom:1.1rem}
header{justify-content:space-between;border-bottom:1px solid #495144;padding-bottom:1.1rem}
b{font-size:14px;letter-spacing:.2em;color:#c5d795}h1{font-size:clamp(1.65em,3vw,2.5em);line-height:1.15;margin:.3em 0 .1em}
a{color:#ccdf9d}select,button{font:inherit;cursor:pointer;padding:.47em .86em;border:1px solid #4e5a50;border-radius:.35em;background:#222923;color:#e2e9dc}
button[aria-pressed=true],button:hover,button:focus{background:#c8db99;color:#121914}main{background:#1c231e;border-radius:6px;overflow:hidden}video{display:block;width:100%;max-height:65vh}
#stills{display:grid;grid-template-columns:repeat(4,1fr);gap:3px}figure{margin:0}img{width:100%;display:block}figcaption{padding:8px 15px;text-transform:capitalize}
footer{margin-top:1em;color:#b4c2b0}#events{margin-right:auto;display:flex;gap:.4em;flex-wrap:wrap}
[hidden]{display:none!important}small{font-size:14px;color:#b6c4b4}#note{margin:.8em 0 0;color:#dee6d7}
@media(max-width:850px){#stills{grid-template-columns:repeat(2,1fr)}body{font-size:14px}}
</style>
<header><div><b>WORMWOOD &nbsp; / &nbsp; PILOT 03</b><h1>Rifle holds and handling</h1></div>
<div><a href="REPORT.md">Review notes</a> &nbsp; <a href="qa/checks.json">Measurements</a></div></header>
<nav><select id="pick" aria-label="Clip or hand pose"></select><span id="views" style="display:contents"></span></nav>
<main><video id="movie" controls muted loop playsinline></video><div id="stills"></div></main>
<p id="note"></p><footer><div id="events"></div><span id="speed">Playback &nbsp; <select aria-label="Playback speed" id="rate"><option value="1">1×</option><option value=".5">½×</option><option value=".25">¼×</option></select></span></footer>
<small>R4 EarFit &nbsp; · &nbsp; 30 fps &nbsp; · &nbsp; 1 m floor grid &nbsp; · &nbsp; BRN-180 Gen 3</small>
<script>
const events=EVENTDATA, poses=POSEDATA, $=s=>document.getElementById(s)
const film=$('movie'),pick=$('pick'),rate=$('rate')
function add(label,names){
 const g=document.createElement('optgroup');g.label=label
 for(const n of names)g.append(new Option(n.replace('HP_',''),n))
 pick.append(g)
}
add('Nine takes',Object.keys(events));add('Hand poses',poses)
function button(parent,label,f,active=false){
 const b=document.createElement('button');b.textContent=label;b.onclick=f;b.setAttribute('aria-pressed',active);$(parent).append(b)
}
let angle='right'
function show(keep=false){
 const n=pick.value,pose=n.startsWith('HP_'),handling=!pose&&events[n].length
 for(const key of ['views','events','stills'])$(key).replaceChildren()
 film.pause();film.hidden=pose;$('speed').hidden=pose;$('stills').hidden=!pose
 if(pose){
  for(const side of ['outer','inner','above','below']){
   const file='qa/hands/'+n+'_'+side+'.png'
   const box=document.createElement('figure')
   box.innerHTML='<a href="'+file+'"><img src="'+file+'" alt="'+n+' '+side+'"></a><figcaption>'+side+'</figcaption>'
   $('stills').append(box)
  }
  $('note').textContent='Select a view for the full 2048 px image.'
  return
 }
 if(!handling&&angle==='closeup')angle='right'
 const views={front:'Front',right:'Right',front_left:'Front left',fp:'First person',orbit:'Orbit'}
 if(handling)views.closeup='Hands'
 for(const [k,v] of Object.entries(views))button('views',v,()=>{angle=k;show(true)},angle===k)
 const time=keep?film.currentTime:0
 film.onloadedmetadata=()=>{film.playbackRate=+rate.value;film.currentTime=time%film.duration;film.play().catch(()=>{})}
 film.src='qa/'+(angle==='closeup'?'hands/':'video/')+n+'_'+angle+'.mp4'
 for(const e of events[n])button('events',e.name+'  '+e.time+' s',()=>{film.pause();film.currentTime=e.time})
 $('note').textContent=angle==='closeup'?'Right hand on the left panel. Support hand on the right.':angle==='orbit'?'Eight-second orbit. Short actions repeat as the camera moves.':handling?'Select an event to pause on its cue.':'Four-second breathing loop.'
}
rate.onchange=()=>film.playbackRate=+rate.value;pick.onchange=()=>show();pick.value='CrouchSight';show()
</script></html>"""
(out/'Review.html').write_text(page.replace('EVENTDATA',json.dumps(data)).replace('POSEDATA',json.dumps(poses)),encoding='utf8')
