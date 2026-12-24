// Refresh the editable code. Keep the original HTML for its embedded meshes,
// texture maps, thumbnails, backdrop, typefaces, HUD maps and licence notices.
const fs=require('node:fs'),path=require('node:path')
const read=f=>fs.readFileSync(path.join(__dirname,f),'utf8')
const dest='Wormwood_Gear_Modding.html'
let text=read(dest)
function replace(tag,id,value){
 const marker='<'+tag+' id="'+id+'">',end='</'+tag+'>'
 const first=text.indexOf(marker),from=first+marker.length,to=text.indexOf(end,from)
 if(first<0||to<from||value.toLowerCase().includes(end))throw Error('Unexpected block '+id)
 text=text.slice(0,from)+value+text.slice(to)
}
replace('style','theme',read('src/theme.css'))
const src=['storage','hud','gear','inventory','actions','placement','weapons','main','floating','modding','drag'].map(f=>read('src/'+f+'.js')).join(';\n')
new Function(src)
replace('script','runtime',src)
if(process.argv.includes('--viewer')){
 const output=require('esbuild').buildSync({absWorkingDir:__dirname,entryPoints:['src/viewer.js'],bundle:true,format:'iife',globalName:'View3D',minify:true,write:false})
 replace('script','engine',output.outputFiles[0].text)
}
if(text!==read(dest))fs.writeFileSync(path.join(__dirname,dest),text)
console.log('Preview is up to date.')
