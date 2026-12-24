# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Write constraint-free glTF animations and corresponding rifle-space grip keys."""
from copy import deepcopy
import sys
from motion import *
from limits import PALM

def export(g,out,stem,clips):
    data=bytearray()
    g=deepcopy(g)
    def accessor(values,kind):
        x=np.ascontiguousarray(values,dtype='<f4')
        i=len(g['accessors'])
        a=dict(bufferView=len(g['bufferViews']),componentType=5126,count=len(x),type=kind)
        if kind=='SCALAR':a.update(min=[float(x.min())],max=[float(x.max())])
        g['accessors'].append(a)
        g['bufferViews'].append(dict(buffer=1,byteOffset=len(data),byteLength=x.nbytes))
        data.extend(x.tobytes())
        return i
    g['animations']=[]
    for name,t,tracks,extras in clips:
        time=accessor(t,'SCALAR')
        anim=dict(name=name,channels=[],samplers=[],extras=extras)
        for i,path,x in tracks:
            anim['channels'].append(dict(sampler=len(anim['samplers']),target=dict(node=int(i),path=path)))
            interp='STEP' if path=='scale' else 'LINEAR'
            if path=='rotation':
                for j in range(1,len(x)):
                    if x[j]@x[j-1]<0:x[j]*=-1
            anim['samplers'].append(dict(input=time,output=accessor(x,'VEC'+str(x.shape[1])),interpolation=interp))
        g['animations'].append(anim)
    g['buffers'].append(dict(uri=stem+'.bin',byteLength=len(data)))
    (out/(stem+'.bin')).write_bytes(data)
    write(out/(stem+'.gltf'),g)

def main(pilot,out,work):
    meta=read(work/'keys.json')
    values=np.load(work/'baked.npy')
    # Float32 decomposition in Blender can add a fraction of a millidegree
    # on locked axes. Project exactly onto the same hinge and wrist frames.
    for i in (11,30):
        e=degrees(values[:,i],'ZYX')
        e[:,1]=0
        values[:,i,:3,:3]=rot('ZYX',e)
        palm=rot('ZYX',PALM)
        e=degrees(rot('x',90)@values[:,i+1,:3,:3]@palm,'ZYX')
        e[:,2]=0
        values[:,i+1,:3,:3]=rot('x',-90)@rot('ZYX',e)@palm.T
    grips=read(pilot/'grips.json')
    library=Scene(pilot/'hand_poses.gltf')
    s=Scene(out/'base.gltf')
    clips=[]
    for name,k in meta.items():
        n=k['start']-1
        t=k['times']
        a=values[n:n+len(t)]
        if name in NAMES[5:]:
            for j in (0,-1):
                a[j,s.joints]=values[0,s.joints]
                a[j,66]=values[0,66]
                a[j,75]=values[0,75]
        w=fk(a,s.par)
        tracks=[]
        for i in [*s.joints,66,70,75,91,93,104,105]:
            tracks.append((i,'rotation',quat(a[:,i])))
        for i in (2,66,69,70,75,101):
            tracks.append((i,'translation',xyz(a[:,i])))
        tracks.append((70,'scale',norm(a[:,70,:3,:3].transpose(0,2,1))))
        info=grips['clips'][name]
        info['keys']=[]
        for j,time in enumerate(t):
            key=dict(t=time)
            for hand,idx,weight in zip(('left','right'),HANDS,k['weights'][j]):
                m=inv(w[j,66])@w[j,idx]
                key[hand]=dict(position=xyz(m).tolist(),rotation=quat(m).tolist(),
                    pose_weights=weight,finger_local_xyzw={s.nodes[i]['name']:quat(a[j,i]).tolist() for i in range(idx+1,idx+16)})
            info['keys'].append(key)
        extras={k:info[k] for k in ('loop','events','contacts')}
        if name in ('MagIn','MagOut'):
            for c in info['contacts']['left_hand']:
                if c['target']=='PMAG':c['socket']='Socket_MagPouch'
        clips.append((name,t,tracks,extras))
    write(out/'grips.json',grips)
    export(s.g,out,'WW_Pilot',clips)
    poses=[]
    for name,anim in library.clips.items():
        a=library.sample(name,0)
        names={s.nodes[i]['name']:i for i in FINGERS}
        tracks=[(names[library.nodes[i]['name']],'rotation',quat(a[i:i+1]))
                for i in (ch['target']['node'] for ch in anim['channels']) if library.nodes[i]['name'] in names]
        poses.append((name,[0],tracks,anim.get('extras',{})))
    export(s.g,out,'hand_poses',poses)

if __name__=='__main__':
    main(*map(Path,sys.argv[1:]))
