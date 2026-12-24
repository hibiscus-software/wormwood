import * as T from 'three'
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js'

// One parsed glTF per delivered component, hosted entirely in memory.
export function partsStudio(data) {
 const loader=new GLTFLoader(),urls=new Map(),parts={},roots={},clips={}
 const vector=p=>new T.Vector3(...p)
 function url(name,base64,mime){
  if(!urls.has(name)){
   const b=Uint8Array.from(atob(base64),x=>x.charCodeAt(0))
   urls.set(name,URL.createObjectURL(new Blob([b],{type:mime})))
  }
  return urls.get(name)
 }
 async function init(){
  for(const [key,id]of Object.entries(data.names)){
   if(!data.g[id])continue
   const g=structuredClone(data.g[id])
   for(const b of g.buffers)b.uri=url(b.uri,data.bin[b.uri],'application/octet-stream')
   for(const im of g.images){im.uri=url(im.uri,data.tex[im.uri],'image/webp');im.mimeType='image/webp'}
   const obj=await loader.parseAsync(JSON.stringify(g),'')
   const group=new T.Group()
   group.add(obj.scene);group.name='asset_'+key
   roots[key]=obj.scene;parts[key]=group
   const mats=new Set()
   group.traverse(m=>{if(m.isMesh){m.frustumCulled=false;mats.add(m.material)}})
   for(const mat of mats){mat.envMapIntensity=1.35;mat.color.multiplyScalar(1.65)}
   for(const clip of obj.animations)clips[clip.name]={clip,root:obj.scene}
  }
  for(const u of urls.values())URL.revokeObjectURL(u)
 }
 let ready
 const loose=new T.Group(),byKey={},ends={}
 function endpoint(key,clipName,on){
  const {clip,root}=clips[clipName]
  for(const track of clip.tracks){
   const [name,path]=track.name.split('.')
   const target=root.getObjectByName(name)
   if(!target)continue
   const p=target[path]
   const k=key+track.name
   if(!ends[k])ends[k]=p.clone()
   if(on)p.fromArray(track.values,track.values.length-track.getValueSize())
   else p.copy(ends[k])
  }
 }
 function build(entries,all=false){
  loose.removeFromParent();loose.clear()
  for(let item of Object.values(parts))item.removeFromParent()
  Object.keys(byKey).forEach(k=>delete byKey[k])
  for(let {kind,key,pose}of entries)byKey[kind]={key,pose}
  const long=byKey.barrel?.key==='longtube',lg=byKey.guard?.key==='longrail'
  endpoint('front','Front_FlipUp',byKey.front?.pose.raised)
  endpoint('rear','Rear_FlipUp',byKey.rear?.pose.raised)
  endpoint('adapter','SIG_Fold',byKey.adapter?.pose.folded)
  endpoint('stock','CTR_Extend',byKey.stock?.pose.extended)
  for(const [kind,desc]of Object.entries(byKey)){
   const group=parts[kind]
   const position=vector(data.at[data.names[kind]])
   group.position.copy(position);group.scale.setScalar(1);group.visible=true
   if(kind==='stock'&&byKey.adapter){
    roots.adapter.getObjectByName('socket_stock').add(group);group.position.setScalar(0)
   }else if(kind==='pad'&&byKey.stock){
    roots.stock.getObjectByName('socket_buttpad').add(group);group.position.setScalar(0)
   }else loose.add(group)
   if(kind==='barrel'&&long){group.scale.z=1+.05334/.352;group.position.z-=.02667}
   if(kind==='guard'&&lg){group.scale.z=1+.05334/.322;group.position.z-=.02667}
   if((['muzzle','suppressor'].includes(kind)&&long)||(kind==='front'&&lg))group.position.z-=.05334
   if(kind==='lower')group.scale.setScalar(1)
  }
  loose.rotation.set(0,-Math.PI/2,0)
  loose.position.set(0,0,0)
  loose.updateMatrixWorld(true)
  const bounds=new T.Box3().setFromObject(loose,true)
  const center=bounds.getCenter(new T.Vector3())
  // Hold the receiver steady during comparisons. A separate fit is used for loose items.
  const anchor=(all||byKey.lower)?new T.Vector3(.104,.022,0):center
  loose.position.copy(anchor).negate()
  loose.updateMatrixWorld(true)
  return {object:loose,bounds,anchor}
 }
 function locate(k){
  const obj=parts[k]
  const local={upper:[-.014,.043,.01],barrel:[-.011,.010,-.134],guard:[-.018,.035,.049],muzzle:[-.011,.01,-.008],mag:[-.013,.061,0],grip:[-.014,.061,0],front:[-.013,.008,0],rear:[-.014,.01,0],fore:[-.014,.025,0],adapter:[-.016,.022,-.091],stock:[-.02,.108,.02],pad:[-.018,.061,.004],suppressor:[-.02,.02,-.02]}
  let a=vector(local[k]||[0,0,0]),o=obj
  if(k==='stock'&&byKey.stock){
   const pad=roots.stock.getObjectByName('socket_buttpad')
   if(pad){o=pad;a.set(-.016,.085,-.049)}
  }
  if(!byKey[k]){
   if(k==='stock'&&byKey.adapter){o=roots.adapter.getObjectByName('socket_stock')}
   else if(k==='pad'&&byKey.stock){o=roots.stock.getObjectByName('socket_buttpad')}
   else{
    o=loose
    a.copy(vector(data.at[data.names[k]]))
    a.x-=.018
    a.y+=.014
    if(k==='mag')a.y=.031
    if(k==='grip')a.y=.018
    if(k==='upper')a.y=.065
    if(k==='fore')a.y=.066
    if(k==='barrel')a.z=-.11
    if(k==='guard')a.z=-.175
    if(k==='suppressor')a.z=-.500
    if(['suppressor','muzzle'].includes(k)&&byKey.barrel?.key==='longtube')a.z-=.05334
    if(k==='front'&&byKey.guard?.key==='longrail')a.z-=.05334
   }
  }
  a.x=Math.abs(a.x)
  const n=vector([1,0,0]).transformDirection(o.matrixWorld)
  return {world:o.localToWorld(a),away:n.z<0}
 }
 return {init:()=>ready??(ready=init()),build,locate,parts,roots}
}
