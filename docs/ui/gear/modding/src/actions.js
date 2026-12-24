// Shared outline symbols for item actions and viewport controls.
const strokes={
 inspect:'<circle cx="10" cy="10" r="6.6"/><path d="m15 15 6 6"/>',
 open:'<path d="M3 10V5h7l2 3h9v3M3 19l-1-8h20l-4 8Z"/>',
 equip:'<path d="m4 7 4-3 3 2h2l3-2 4 3-2 5-2-1v9H8v-9l-2 1Z"/>',
 tools:'<path d="M3 9v9h16V9M6 9V3m-2 3h4M12 9V3m-2 0h4M18 9V4m-3 0h6M7 12v4m4-4v4m4-4v4"/>',
 take:'<path d="M3 13v7h18v-7M12 3v12m-5-5 5 5 5-5"/>',
 pack:'<path d="M9 5V3h6v2M5 19V9a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2ZM8 21v-8h8v8M8 9h8"/>',
 pocket:'<path d="M4 5h16v12l-8 4-8-4ZM4 9h16"/>',
 store:'<path d="M3 4h18v5H3zM5 9v11h14V9m-9 4h4"/>',
 drop:'<path d="M12 3v13m-6-6 6 6 6-6M4 21h16"/>',
 bind:'<path d="M3 5h18v14H3zM7 9h1m3 0h1m3 0h1m-9 6h10"/>',
 close:'<path d="m5 5 14 14m0-14L5 19"/>',
 reset:'<path d="M4 4v6h6M4 10a8 8 0 1 1 1 7"/>',
 rotate:'<rect x="5" y="2" width="14" height="20" rx="7"/><path d="M5 10h14M12 2v8M9 5v2" stroke-width="3"/>',
 zoom:'<rect x="5" y="2" width="14" height="20" rx="7"/><path d="M12 6v5" stroke-width="3"/>'
}
const icon=k=>'<svg class="glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">'+strokes[k]+'</svg>'
function buttons(i,context=false,except='inspect'){
 return actions(i).filter(a=>context||a.id!==except).map(a=>{
 const variant=a.id==='drop'?' warn':a.id==='store'?' last':''
 return '<button class="'+(context?'option':'action')+variant+'" data-do="'+a.id+'" data-for="'+i.id+'" '+(a.blocked?'disabled title="'+a.blocked+'"':'')+'>'+icon(a.icon)+a.label+(context&&a.blocked?'<small>'+a.blocked+'</small>':'')+'</button>'
 }).join('')
}

function actions(i){
 if(!reach(i))return []
 const a=[]
 const add=(id,label,icon,extra={})=>a.push({id,label,icon,...extra})
 const move=(id,label,icon,places)=>{
  const to=room(i,places)
  add(id,label,icon,{to,blocked:to?'':'No space'})
 }
 add('inspect','Inspect','inspect')
 if(i.type==='weapon')add('mod','Modding','tools')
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
