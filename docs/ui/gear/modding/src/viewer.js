import * as T from 'three'
import {partsStudio} from './assembly.js'
import {RoomEnvironment} from 'three/addons/environments/RoomEnvironment.js'

// Only handles the static, identity-transform glTF primitives shipped in this study.
export function createViewer(assets) {
 const renderer=new T.WebGLRenderer({antialias:true,alpha:true,preserveDrawingBuffer:true})
 renderer.setPixelRatio(1)
 const canvas=renderer.domElement,scene=new T.Scene(),camera=new T.OrthographicCamera(-1,1,1,-1,.01,30)
 camera.position.set(0,0,5)
 const pm=new T.PMREMGenerator(renderer),room=new RoomEnvironment()
 const lighting=pm.fromScene(room,.025)
 scene.environment=lighting.texture
 scene.environmentIntensity=.56
 room.dispose();pm.dispose()
 const light=(color,power,x,y,z)=>{const d=new T.DirectionalLight(color,power);d.position.set(x,y,z);scene.add(d)}
 light(0xfff4de,2.25,-3.5,5,3.5)
 light(0xe3edff,.85,4,1,3)
 light(0xfff7dc,2.6,2,3,-4)
 scene.add(new T.HemisphereLight(0xf2f5ff,0x999692,.40))
 const pivot=new T.Group()
 scene.add(pivot)
 let mesh=null,ratio=1,yaw=0,pitch=0,zoom=1,home,request=0
 const catalog=new Map(),tex=new Map()
 async function texture(name,color){
  if(!tex.has(name)){
   const p=new T.TextureLoader().loadAsync('data:image/webp;base64,'+assets.files[name]).then(t=>{
    if(color)t.colorSpace=T.SRGBColorSpace
    t.flipY=false;t.anisotropy=4
    return t
   })
   tex.set(name,p)
  }
  return tex.get(name)
 }
 async function decode(key,pose){
  const g=assets.models[key]
  const data=Uint8Array.from(atob(assets.files[g.buffers[0].uri]),c=>c.charCodeAt(0))
  const attr=i=>{
   const a=g.accessors[i],v=g.bufferViews[a.bufferView],n={SCALAR:1,VEC2:2,VEC3:3,VEC4:4}[a.type]
   const Type={5126:Float32Array,5123:Uint16Array,5125:Uint32Array,5121:Uint8Array}[a.componentType]
   const start=(v.byteOffset||0)+(a.byteOffset||0)
   if(v.byteStride&&v.byteStride!==n*Type.BYTES_PER_ELEMENT)throw Error('Unsupported interleaving')
   return new T.BufferAttribute(new Type(data.buffer,start,a.count*n),n)
  }
  const group=new T.Group()
  for(const node of g.scenes[pose].nodes){
   for(const pr of g.meshes[g.nodes[node].mesh].primitives){
    const geo=new T.BufferGeometry()
    for(const [k,v] of Object.entries({POSITION:'position',NORMAL:'normal',TANGENT:'tangent',TEXCOORD_0:'uv'})){
     if(pr.attributes[k]!=null)geo.setAttribute(v,attr(pr.attributes[k]))
    }
    geo.setIndex(attr(pr.indices))
    const mat=g.materials[pr.material],p=mat.pbrMetallicRoughness
    const file=t=>g.images[g.textures[t.index].source].uri
    const [map,normalMap,orm]=await Promise.all([texture(file(p.baseColorTexture),true),texture(file(mat.normalTexture)),texture(file(p.metallicRoughnessTexture))])
    const material=new T.MeshStandardMaterial({map,normalMap,roughnessMap:orm,metalnessMap:orm,aoMap:orm,metalness:p.metallicFactor??1,roughness:p.roughnessFactor??1,side:mat.doubleSided?T.DoubleSide:T.FrontSide})
    group.add(new T.Mesh(geo,material))
   }
  }
  const box=new T.Box3().setFromObject(group)
  const scale=1/Math.max(...box.getSize(new T.Vector3()).toArray())
  group.scale.setScalar(scale)
  group.position.copy(box.getCenter(new T.Vector3())).multiplyScalar(-scale)
  return group
 }
 let studio,updateLines=null
 // Cache small boxes along the assembled mesh in pivot space. Long objects
 // are split so their screen clearance follows a tilted rifle closely.
 let boxes=[]
 function cacheBounds(root){
  const slices=new Map(),v=new T.Vector3()
  root.updateMatrixWorld(true)
  root.traverse(m=>{
   if(!m.isMesh)return
   const attr=m.geometry.getAttribute('position')
   for(let n=0;n<attr.count;n++){
    v.fromBufferAttribute(attr,n).applyMatrix4(m.matrixWorld)
    const key=Math.floor(v.x*20)+','+Math.floor(v.y*12)
    if(!slices.has(key))slices.set(key,new T.Box3())
    slices.get(key).expandByPoint(v)
   }
  })
  boxes=[...slices.values()]
 }
 function silhouette(){
  const matrix=new T.Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse).multiply(pivot.matrixWorld)
  return boxes.map(b=>{
   const s=b.clone().applyMatrix4(matrix)
   return {x0:489*(1+s.min.x),x1:489*(1+s.max.x),y0:326*(1-s.max.y),y1:326*(1-s.min.y)}
  })
 }

 function render(){
  if(!mesh)return
  pivot.rotation.set(pitch,yaw,0,'XYZ')
  // Fit steep views at 1×. Deliberate zoom may still clip the object.
  let distance=home.distance
  if(updateLines){
   pivot.updateMatrix()
   for(const box of boxes){
    const world=box.clone().applyMatrix4(pivot.matrix)
    distance=Math.max(distance,Math.max(-world.min.y,world.max.y)*1.12)
   }
  }
  const r=distance/zoom
  camera.left=-r*ratio;camera.right=r*ratio;camera.bottom=-r;camera.top=r
  camera.updateProjectionMatrix()
  renderer.render(scene,camera)
  if(updateLines)updateLines(k=>{const v=studio.locate(k);const pt=v.world.project(camera);return {x:(pt.x+1)*489,y:(1-pt.y)*326,away:v.away}},{yaw,pitch,zoom},silhouette())
 }
 function reset(){
  if(!mesh)return
  yaw=home.yaw;pitch=home.pitch;zoom=1;render()
 }
 async function load(key,pose=0,w=1160,h=780,angles){
  updateLines=null;const id=++request
  const name=key+pose
  if(!catalog.has(name))catalog.set(name,decode(key,pose))
  const object=await catalog.get(name)
  if(id!==request)return false
  renderer.setSize(w,h,false);ratio=w/h
  pivot.clear();pivot.add(object);mesh=object
  const [a,b]=angles||({olive:[-.50,.22],tan:[.56,.18],can:[-.50,.24],oil:[-.45,.22],tools:pose?[.12,1.12]:[-.32,.62],ipp:[-.28,1.07],gauze:[-.33,.32],plugs:[.12,1.17]}[key])
  pivot.rotation.set(b,a,0,'XYZ')
  const box=new T.Box3().setFromObject(pivot,true)
  const ext=Math.max(Math.abs(box.min.x)/ratio,Math.abs(box.max.x)/ratio,Math.abs(box.min.y),Math.abs(box.max.y))
  home={yaw:a,pitch:b,distance:Math.max(.485,ext*1.13)}
  if(w===h)home.distance=ext*1.07
  reset();return true
 }
 function rotate(dx,dy){yaw+=dx*.011;pitch+=dy*.011;render()}
 function magnify(f){zoom=Math.max(.5,Math.min(3,zoom*f));render()}
 async function assembled(data,entries,format,lines,keep=false) {
  studio??=partsStudio(data)
  const id=++request
  await studio.init()
  if(id!==request)return false
  const edit=format==='mod',bake=format==='bake'
  const {object,bounds,anchor}=studio.build(entries,bake)
  const w=bake?1600:edit?1260:1308,h=bake?620:edit?840:820
  if(canvas.width!==w||canvas.height!==h)renderer.setSize(w,h,false)
  ratio=w/h
  if(edit)cacheBounds(object)
  pivot.clear();pivot.add(object);mesh=object
  const ext=Math.max(Math.abs(bounds.min.x-anchor.x)/ratio,Math.abs(bounds.max.x-anchor.x)/ratio,
          Math.abs(bounds.min.y-anchor.y),Math.abs(bounds.max.y-anchor.y))
  home={yaw:0,pitch:0,distance:bake?.262:Math.max(.035,ext*1.12,entries[0].kind==='lower'?(edit?.344:.31):0)}
  updateLines=lines
  if(!keep)reset();else render()
  return true
 }
 function bakeLayer(key){
  for(const [n,s] of Object.entries(studio.roots)){
   s.traverse(m=>{
    if(m.isMesh){
      let p=m
      while(p&&!p.name.startsWith('asset_'))p=p.parent
      m.visible=p?.name==='asset_'+key
    }
   })
  }
  render()
  const c=document.createElement('canvas')
  c.width=canvas.width;c.height=canvas.height
  const ctx=c.getContext('2d');ctx.drawImage(canvas,0,0)
  const data=ctx.getImageData(0,0,c.width,c.height).data
  let l=c.width,t=c.height,r=0,b=0
  for(let n=3;n<data.length;n+=4)if(data[n]>6){
   const i=(n-3)/4,x=i%c.width,y=Math.floor(i/c.width)
   l=Math.min(x,l);t=Math.min(y,t);r=Math.max(x,r);b=Math.max(y,b)
  }
  if(r<=l)throw Error('Missing layer '+key)
  const img=document.createElement('canvas')
  img.width=r-l+1;img.height=b-t+1
  img.getContext('2d').drawImage(c,-l,-t)
  return {x:l,y:t,w:img.width,h:img.height,src:img.toDataURL('image/webp',.94)}
 }
 return {canvas,load,rotate,magnify,reset,assembled,bakeLayer,pose:()=>({yaw,pitch,zoom})}
}
