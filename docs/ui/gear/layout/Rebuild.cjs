// Preserve the embedded scene, font files and map assets while refreshing the scripts.
const fs=require('node:fs')
const file='Wormwood_Gear_B.html'
const old=fs.readFileSync(file,'utf8')
const start=old.indexOf(';\n',old.indexOf('const assets='))+2
const end=old.indexOf('\n</script>',start)
if(start<2||end<start)throw Error('Unexpected preview format')
const js=['hud','storage','gear','control'].map(f=>fs.readFileSync('Source/'+f+'.js','utf8')).join(';\n')
const html=old.slice(0,start)+js+old.slice(end)
new Function(html.split('<script>')[1].split('</script>')[0])
fs.writeFileSync(file,html)
