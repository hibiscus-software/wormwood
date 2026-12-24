// Additional V3 field examples. These are presentation fixtures, independent of simulation.
let example=0,choice=0,doorOpen=false,workStep=15,workClock=0
function sampleScene(n){
 clearInterval(workClock)
 example=n;choice=0;doorOpen=false;workStep=15;scene=0;profile=0
 until={};mapHeld=false;navKey=false;held=false;revealUntil=0;hud()
}
function workStart(){
 clearInterval(workClock);workStep=0;hud()
 workClock=setInterval(()=>{
   if(mode!=='hud'||example!==6){clearInterval(workClock);return}
   ++workStep
   if(workStep>43){workStep=-1;clearInterval(workClock)}
   hud()
 },100)
}
function fieldHUD(v,check){
 const gate=example===8||example===9
 if(!v.enabled&&!(gate&&v.showGate))return ''
 const mark=['Off','Dot','Cross','Dot and cross'].indexOf(v.crosshair)
 const full=v.condition==='Full'||check,screen=example-4
 const progress=workStep,sel=choice
 const k=v.scale/100
 const root=(origin,contents)=>'<div class="sample '+origin+'" style="--sf:'+k+';opacity:'+v.opacity/100+'">'+contents+'</div>'
 const focus=content=>root('anchor '+v.placement.toLowerCase(),content)
function group(label,rows){return '<div class="group">'+label+'</div>'+rows.map(([n,t])=>'<div class="part"><span>'+n+'</span>'+(t==='Missing'?'<i>Missing</i>':'<b>'+t+'</b>')+'</div>').join('')}
function service(){
 let wheels=[['Front left','Missing'],['Front right','Fitted'],['Rear left','Fitted'],['Rear right','Missing'],['Spare','Fitted']]
 return '<section class="panel checklist">'+group('ENGINE',[['Battery','Missing'],['Radiator','Missing'],['Spark plugs','Missing']])+group('FLUIDS',[['Oil','0.0 / 5.8 L'],['Left tank','0.0 / 39 L'],['Right tank','0.0 / 39 L']])+group('WHEELS',full?wheels:wheels.filter(a=>a[1]==='Missing'))+'</section>'
}
const marker=()=>((mark&1)?'<i class="dot"></i>':'')+((mark&2)?'<svg class="cross" viewBox="0 0 20 20"><path stroke="#f2f0e8" d="M0 10h6m8 0h6M10 0v6m0 8v6"/></svg>':'')
function working(){
 let ring=''
 for(let i=0;i<24;i++)ring+='<rect x="11" y="0" width="2" height="2" transform="rotate('+i*15+' 12 12)" fill="'+(i<progress?'#f2f0e8':'#8e96998a')+'"/>'
 return '<div class="focus work">'+(progress<24?'<svg width="24" height="24" style="filter:drop-shadow(0 1px 1px black)">'+ring+'</svg><div>Applying gauze</div>':'<div>Gauze applied</div>')+'</div>'
}
function drive(){
 if(screen===3)return '<div class="panel strip"><b>48</b><small>KM/H</small><em>3</em><i class="on">LIGHTS</i><i>HANDBRAKE</i><i class="on">4WD</i><i>LOW</i></div>'
 let bad=screen===5
 return (bad?'<div class="refusal">Gear not engaged</div>':'')+'<div class="panel shift"><svg width="160" height="136" viewBox="0 0 160 136"><path d="M20 20V68H140M80 20V116M140 20V116" stroke="#a1a9a7" fill="none"/><g text-anchor="middle" font-size="14" fill="#d4d2c8"><text x="20" y="13">R</text><text x="80" y="13">1</text><text x="140" y="13">3</text><text x="80" y="133">2</text><text x="140" y="133">4</text></g><rect x="135.5" y="15.5" width="9" height="9" fill="'+(bad?'#e0b860':'#f2f0e8')+'"/></svg><div class="rpm"><i></i></div><div class="keys"><div><strong>'+(bad?'N':'3')+'</strong>'+(bad?'<span class="request">REQ 3</span>':'')+'</div><span><kbd>G</kbd>4WD</span><span><kbd>T</kbd>HIGH</span></div></div>'
}

 let out=''
 if(!example&&scene!==2)return ''
 if(screen<=1){
  if(mark>0)out+=root('anchor',marker())
  if(v.prompts){
   if(screen===1)out+=focus('<div class="focus panel choices">'+[doorOpen?'Close':'Open','Get in'].map((s,i)=>'<div class="choice '+(i===sel?'active':'')+'"><kbd>F</kbd>'+s+'</div>').join('')+'</div>')
   else out+=focus('<div class="focus single"><kbd>F</kbd>'+(screen===0?'Close hood':'Inspect tree')+'</div>')
  }
  if(screen===0&&v.condition!=='Off')out+=root('service',service())
 }else if(screen===2){
  if(progress>=0)out+=focus(working())
 }else if(gate||v.driving){
  out+=root(gate?'transmission':'dash',drive())
 }
 return out
}

