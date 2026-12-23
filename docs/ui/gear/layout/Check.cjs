const fs=require('fs'),vm=require('vm'),assert=require('assert')
const html=fs.readFileSync('Wormwood_Gear_B.html','utf8')
const code=html.split('<script>')[1].split('</script>')[0]
let wheel
const ui={},game={classList:{toggle(){}},style:{},addEventListener:(n,f)=>{if(n==='wheel')wheel=f},getBoundingClientRect:()=>({left:0,top:0,width:1920,height:1080})}
const b={window:{},document:{getElementById:id=>id==='screen'?game:ui},Blob,URL,Uint8Array,atob}
vm.runInNewContext(code+';globalThis.G=Gear;globalThis.S=state;globalThis.Storage=Storage',b)
const {G,S}=b
let runs=0
for(let i=0;i<4;i++)for(let j=0;j<4;j++)for(let k=0;k<4;k++)for(let place of ['ground','stash']){
 const s=G.fresh()
 s.place=place;s.index={rig:i,belt:j,pack:k}
 const cap=7+[0,8,18,28][i]+[0,4,6,18][j]+[0,20,48,144][k]
 for(let end of [false,true]){
 if(end)for(const m of [place,...G.mounts])s.scroll[m]=1e5
 const out=G.draw(s)
 assert(out.includes('0 / '+cap+' CELLS'),out.slice(0,40))
 assert(!/pouch|undefined|NaN|<image|ghost|SPEC<|HIDE OUTLINES/i.test(out))
 const kit=s.squares.filter(i=>G.order.includes(i.k))
 assert(kit.length===7&&kit.every(i=>i.w===132&&i.h===132))
 assert(s.squares.every(i=>i.w===i.h&&i.w>0))
 assert.equal(s.squares.filter(i=>i.k==='quick').length,10)
 assert.equal(s.squares.filter(i=>i.k===place&&i.y>=160&&i.y+i.h<=952).length,96)
 const groups=k=>s.compartments.filter(a=>a.k===k)
 assert.equal(groups(place).length,1)
 assert.equal(groups(place)[0].rows,place==='ground'?18:36)
 assert.equal(groups(place)[0].cols,8)
 assert.equal(groups('special').length,3)
 assert.equal(groups('pockets').length,2)
 assert(groups('pockets').every((c,j)=>c.cols===2&&c.rows===1&&c.x===597+j*116&&c.y===815))
 for(let m of G.mounts){
 const a=s.areas[m];if(!s.index[m]){assert(!a);assert.equal(groups(m).length,0);continue}
 assert(a&&a.y+a.h<=760&&a.h>0)
 assert.equal(s.scroll[m],end?a.max:0)
 assert(groups(m).every(c=>c.x>=a.x&&c.x+c.w<=a.x+a.w))
 if(end)assert.equal(Math.max(...groups(m).map(c=>c.y+c.h)),a.y+a.h)
 else assert.equal(groups(m)[0].y,a.y)
 }
 if(s.areas.rig&&s.areas.belt)assert(s.areas.rig.y+s.areas.rig.h<=s.areas.belt.y-132)
 assert(out.includes('MOUSE WHEEL')&&out.includes('y="1002"'))
 runs++
 }
}
const key=(code,key=code)=>b.window.onkeydown({code,key,preventDefault(){}})
const click=(x,y)=>game.onpointerdown({button:0,clientX:x,clientY:y})
const turn=(x,y)=>wheel({clientX:x,clientY:y,deltaY:100,preventDefault(){}})
key('KeyX');assert(S.index.pack===3&&S.index.belt===3&&S.index.rig===3)
turn(950,363);assert(S.scroll.pack>0&&S.scroll.rig===0&&S.scroll.ground===0)
turn(645,345);assert(S.scroll.rig>0)
turn(1660,588);assert.equal(S.scroll.ground,66)
const before=S.scroll.rig
click(1045,248);assert(S.scroll.pack===0&&S.index.pack===2&&S.scroll.rig===before)
click(1090,243);assert.equal(S.index.pack,2)
click(1198,248);assert.equal(S.index.pack,3)
let a=S.areas.pack
click(a.barX,a.p+10);game.onpointermove({clientX:a.barX,clientY:970});game.onpointerup()
assert.equal(S.scroll.pack,a.max)
key('KeyH');assert.equal(S.scroll.stash,0);turn(1400,249);assert.equal(S.scroll.stash,66)
key('Tab');assert(!S.open&&ui.innerHTML.includes('mapDisc')&&!ui.innerHTML.includes('undefined'))
key('Tab');assert(S.open&&ui.innerHTML.includes('STASH')&&S.scroll.pack===a.max)
key('KeyR');assert(ui.innerHTML.includes('0 / 7 CELLS'))
// Exercise taller-than-standard belt definitions without changing the layout code.
b.Storage.belt.push({name:'Test',bands:[[[6,12]]]})
S.index.belt=4;G.draw(S);assert(S.areas.belt.max>0)
turn(611,S.areas.belt.y+12);assert(S.scroll.belt>0)
console.log(runs+' views passed. Slot dimensions, separate pocket pairs, shared grids, scroll bounds, model changes, clicks, wheel, drag, context and Tab checked.')
