// Run with Playwright and Chromium from this folder. --capture refreshes the changed references.
const assert=require('node:assert/strict'),path=require('node:path'),{pathToFileURL}=require('node:url')
const {chromium}=require('playwright')
;(async()=>{
 const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||undefined})
 const failures=[]
 try{
 for(const [width,height]of [[1920,1080],[1280,720],[2560,1080]]){
  const p=await b.newPage({viewport:{width,height},offline:true})
  p.setDefaultTimeout(4500)
  p.on('pageerror',e=>{console.error(e);failures.push(e.message)})
  p.on('request',e=>{if(/^https?:/.test(e.url()))failures.push(e.url())})
  const load=async f=>{await p.goto(pathToFileURL(path.resolve(__dirname,f)).href);await p.evaluate(()=>document.fonts.ready)}
  const press=s=>p.keyboard.press(s),sel=s=>p.locator(s).first(),key=async s=>sel(s).click()
  const count=async(s,n)=>assert.equal(await p.locator(s).count(),n,s)
  const see=async(s,t)=>assert((await sel(s).innerText()).includes(t),s)
  const capture=async (name,scene=false)=>{
   if(!process.argv.includes('--capture'))return
   await p.evaluate(()=>Promise.all([...document.images].map(i=>i.decode())))
   await (scene?p.locator('#frame'):p).screenshot({path:path.resolve(__dirname,'img',name+'.png')})
  }
  const near=(v,t)=>assert(Math.abs(v-t)<1.05,v+' vs '+t)
  const check=async(where='below')=>{
   const q=await sel('.focus').boundingBox(),s=Math.min(width/1920,height/1080)
   if(where==='offset'){near(q.x,width/2+s*17);near(q.y,height/2+s*14);return}
   near(q.x+q.width/2,width/2)
   if(where==='below')near(q.y,height/2+s*24)
   else near(q.y+q.height,height/2-s*24)
  }
  const settings=async()=>{await press('Escape');await key('.pause button:nth-of-type(2)')}
  const apply=async()=>{await key('footer .primary');await press('Escape');await press('Escape')}
  const next=id=>key('#r_'+id+' button:last-child')
  await load('preview/index.html')
  await count('.dot',0)
  await press('3');await check();await count('.dot',1)
  if(width===1920)await capture('interaction')
  await settings()
  await see('#r_placement','Below');await see('#r_crosshair','Dot')
  if(width===1920){await p.mouse.move(10,10);await capture('interface')}
  await next('placement');await apply();await check('above')
  await settings();await next('placement');await apply();await check('offset')
  await settings();await next('placement');await apply();await check()
  await press('4');await count('.part',8);await check()
  await p.keyboard.down('F1');await count('.part',11);await p.waitForTimeout(335);await p.keyboard.up('F1');await count('.part',8)
  await press('F1');await count('.part',11)
  await press('5');await check();await p.mouse.wheel(0,80);await p.waitForFunction('choice===1');await see('.choice.active','Get in')
  await press('F');await count('.strip',1)
  await press('6');await check();await count('.dot',0);await count('.work svg rect',24)
  await press('8');await count('.strip',0);await see('.keys strong','3')
  await press('9');await see('.keys strong','N');await see('.request','REQ 3')
  await settings();await next('condition');await next('condition');await key('#r_prompts input');await apply()
  await press('4');await press('F1');await count('.part',0);await count('.focus',0);await count('.dot',1)
  await settings();await key('#r_enabled input');await apply();await press('8');await count('.shift',0)
  await settings();await key('#r_showGate input');await apply();await count('.shift',1);await press('Escape');await count('.shift',0)
  if(width===1280){
   await p.setViewportSize({width:1280,height:848})
   await load('interaction/Wormwood_HUD_Review.html')
   const button=name=>p.getByRole('button',{name,exact:true}).click()
   for(const [scene,name] of [['Hood','vehicle-condition'],['Door','door-actions'],['Item use','item-use'],['Driving','drive'],['Shift','shift'],['Refusal','shift-refused']]){
    await button(scene)
    if(!['Driving','Shift','Refusal'].includes(scene)){
     await button('Below')
     const frame=await sel('#frame').boundingBox(),focus=await sel('.focus').boundingBox()
     near(focus.x+focus.width/2,frame.x+640);near(focus.y,frame.y+384)
     await button('Above')
     const above=await sel('.focus').boundingBox()
     near(above.x+above.width/2,frame.x+640);near(above.y+above.height,frame.y+336)
     await button('Offset');await button('Below')
    }
    if(scene==='Hood'){await button('Full check');await count('.part',11);await button('Compact check')}
    await capture(name,true)
   }
  }
  await p.close()
  console.log('HUD controls and placement passed',width,height)
 }
 assert.deepEqual(failures,[])
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
