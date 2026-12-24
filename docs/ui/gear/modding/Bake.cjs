const {chromium}=require('playwright'),fs=require('fs'),path=require('node:path')
;(async()=>{
 const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||undefined,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--enable-webgl']})
 try{
 const p=await b.newPage({viewport:{width:1920,height:1080}})
 p.on('console',m=>console.log(m.text().slice(0,140)));p.on('pageerror',m=>console.error(m.message))
 const f=path.join(__dirname,'Wormwood_Gear_Modding.html')
 await p.goto(require('node:url').pathToFileURL(f).href)
 const result=await p.evaluate(async()=>{
  const r=View3D.createViewer(assets),imgs={}
  const base=Object.keys(Parts).filter(k=>!Parts[k][6]).map(key=>({key,kind:key,pose:{}}))
  const set=async(keys,variant='',transform=()=>{})=>{
   let t=structuredClone(base);transform(Object.fromEntries(t.map(p=>[p.key,p])))
   await r.assembled(gunData,t,'bake')
   for(const key of keys){let im=r.bakeLayer(key);imgs[key+variant]=im;console.log(key+variant,im.x,im.y,im.w,im.h)}
  }
  await set(base.map(p=>p.key))
  await set(['front','rear'],'Up',d=>{d.front.pose.raised=d.rear.pose.raised=true})
  await set(['adapter','stock','pad'],'Fold',d=>{d.adapter.pose.folded=true})
  await set(['stock','pad'],'Ext',d=>{d.stock.pose.extended=true})
  await set(['stock','pad'],'FoldExt',d=>{d.adapter.pose.folded=true;d.stock.pose.extended=true})
  await set(['barrel','guard'],'Long',d=>{d.barrel.key='longtube';d.guard.key='longrail'})
  return imgs
 })
 if(Object.keys(result).length!==25)throw Error('Unexpected number of layers')
 const src=fs.readFileSync(f,'utf8')
 if(!src.includes('const sprites={'))throw Error('Missing thumbnail block')
 fs.writeFileSync(f,src.replace(/const sprites=\{.*?\};<\/script>/,'const sprites='+JSON.stringify(result)+';</script>'))
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
