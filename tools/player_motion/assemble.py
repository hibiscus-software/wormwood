# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Unpack the R4 skin and the five reference packages into the pilot layout."""
from copy import deepcopy
import struct
import sys
from zipfile import ZipFile
from scipy.spatial import cKDTree
from motion import *

LOWER=['root_00','mag.release_010','hammer_03','bolt.release_013','trigger_02','selector_011']

def rifle(folder,s):
    # Work in assembly space. Round one's split meshes also carry the atlas UVs.
    parts={}
    origins={}
    for tag in ('Gen3','Lower','SIG','MBUS','PMAG'):
        with ZipFile(next(folder.glob('*_'+tag+'_*.zip'))) as z:
            for path in z.namelist():
                if not path.endswith('.gltf'):continue
                stem=Path(path).stem
                if tag=='Gen3' and (not stem.startswith('MOD_') or 'SUPP' in stem):continue
                if tag=='Lower' and not stem.endswith('_RIG'):continue
                if tag in ('SIG','MBUS') and not stem.startswith('SET_'):continue
                a=json.loads(z.read(path))
                buf=[z.read((Path(path).parent/b['uri']).as_posix()) for b in a['buffers']]
                w=fk(np.array([trs(n) for n in a['nodes']]),tree(a))
                for i,n in enumerate(a['nodes']):
                    origins[n['name']]=w[i]
                    if 'mesh' not in n:continue
                    prim=a['meshes'][n['mesh']]['primitives'][0]['attributes']
                    v=apply(w[i],unpack(a,buf,prim['POSITION']))
                    if tag=='Lower':
                        link=unpack(a,buf,prim['JOINTS_0'])[:,0]
                        for j,u in enumerate(a['skins'][0]['joints']):
                            parts[a['nodes'][u]['name']]=v[link==j]
                    else:parts[n['name']]=v
    # Align the carrier pivots even on fixed components.
    for i in (90,92,94,100):
        key=LOWER[0] if i==100 else s.nodes[i]['name']
        origin=xyz(origins[key])
        s.nodes[i]['translation']=origin.tolist()
        s.mesh(i)['POSITION'][:]-=origin
        s.w[i,:3,3]=origin
    # Boundary vertices of the hammer are shared with the frame.
    whole=np.vstack([parts[k] for k in LOWER])
    stats={}
    for i in range(79,106):
        if i==88:continue
        key=LOWER[i-100] if i>=100 else s.nodes[i]['name']
        v=parts[key]
        b=s.verts(s.w,i)
        delta=v.mean(0)-b.mean(0)
        d,idx=cKDTree(v).query(b+delta)
        pivot=xyz(origins[key])-xyz(s.w[i])
        stats[key]=[len(v),len(b),*np.round(delta*1000,4),round(d.max()*1000,4),*np.round(pivot*1000,4)]
        print(key,stats[key])
        if i in (100,102):
            v=whole
            delta=np.zeros(3)
            d,idx=cKDTree(v).query(b)
        assert d.max()<.00001, key
        # Retain the UV seams and vertex order of the split atlas.
        s.mesh(i)['POSITION'][:]=apply(inv(s.w[i]),v[idx]-delta)
    return stats

def pack(s,out,actor):
    with actor.open('rb') as f:
        f.seek(12)
        size,kind=struct.unpack('<II',f.read(8))
        g=json.loads(f.read(size))
        f.read(8)
        data=bytearray(f.read())
    g.pop('animations',None)
    g['buffers']=[dict(uri='actor.bin',byteLength=len(data))]
    g['asset']['generator']='Wormwood | 11d'
    g['nodes'][0]['name']='CHAR_MALE_01'
    g['nodes'][0]['children'] += [66,75]
    g['nodes']+=deepcopy(s.nodes[66:106])
    for i,j in ((5,78),(12,76),(31,77),(2,106)):
        g['nodes'][i].setdefault('children',[]).append(j)
    g['nodes'].append(deepcopy(s.nodes[110]))
    g['scenes'][0]['name']='World'
    lut={}
    def add(key,i):
        if (key,i) in lut:return lut[key,i]
        b=deepcopy(s.g[key][i])
        if key=='meshes':
            for pr in b['primitives']:
                for k,v in pr['attributes'].items():pr['attributes'][k]=add('accessors',v)
                pr['indices']=add('accessors',pr['indices'])
                pr['material']=add('materials',pr['material'])
        if key=='materials':
            for group in (b,b.get('pbrMetallicRoughness',{})):
                for k,v in group.items():
                    if k.endswith('Texture'):v['index']=add('textures',v['index'])
        if key=='textures':
            b['source']=add('images',b['source'])
            if 'sampler' in b:b['sampler']=add('samplers',b['sampler'])
        if key=='images':
            dest=out/b['uri']
            dest.parent.mkdir(exist_ok=True)
            dest.write_bytes((s.dir/b['uri']).read_bytes())
        if key=='accessors':
            b['bufferView']=add('bufferViews',b['bufferView'])
            if 'min' in b:
                x=s.get(i)
                b.update(min=x.min(0).tolist(),max=x.max(0).tolist())
        if key=='bufferViews':
            off=b.get('byteOffset',0)
            data.extend(bytes(-len(data)%4))
            raw=s.buf[b.get('buffer',0)][off:off+b['byteLength']]
            b.update(buffer=0,byteOffset=len(data))
            data.extend(raw)
        lut[key,i]=len(g[key])
        g[key].append(b)
        return lut[key,i]
    for i,n in enumerate(g['nodes'][66:],66):
        if 'mesh' in n:n['mesh']=add('meshes',n['mesh'])
        if 100<=i<=105:n['name']=LOWER[i-100]
    g['buffers'][0]['byteLength']=len(data)
    (out/'actor.bin').write_bytes(data)
    write(out/'base.gltf',g)

if __name__=='__main__':
    p,actor,folder,out=map(Path,sys.argv[1:])
    out.mkdir(exist_ok=True,parents=True)
    s=Scene(p/'WW_Pilot.gltf')
    s.buf=list(map(bytearray,s.buf))
    write(out/'assembly.json',rifle(folder,s))
    pack(s,out,actor)
    (out/'hand_poses.json').write_bytes((p/'hand_poses.json').read_bytes())
