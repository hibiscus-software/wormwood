# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Read-only QA of the baked glTF. Usage: check.py pilot2 pilot3 [--reuse]."""
import sys
from cloth_check import cloth
from surfaces import *
from holds import angle,rel
from limits import H3, PALM, digit

def measure(x,limits,t):
    x=np.asarray(x,dtype=float)
    lo,hi=limits
    err=np.maximum((lo if lo!=None else -1e20)-x,x-(hi if hi!=None else 1e20))
    j=err.argmax()
    return dict(min=float(x.min()),max=float(x.max()),limit=limits,worst_s=float(t[j]),
                status='fail' if err[j]>1e-4 else 'pass')

def anatomical(s,a,t,only=None):
    w=fk(a,s.par)
    tests={}
    def test(key,x,b):tests[key]=measure(x,b,t)
    def xyztest(i,q,b):
        for name,x,r in zip(('flex','side','twist'),q.T,b):
            test(s.nodes[i]['name'].split(':')[-1]+' '+name,x,r)
    for i in FINGERS:
        if only is not None and i not in only:continue
        kind=digit(i)
        m=a[:,i,:3,:3]
        if kind=='thumb cone':
            q=s.a[i,:3,:3].T@m
            xyztest(i,np.column_stack([np.degrees(np.arccos(q[:,0,0].clip(-1,1))),degrees(q,'ZYX')[:,2]]),H3[kind])
        elif 'knuckle' in kind:
            xyztest(i,degrees(rot('ZYX',PALM).T@m,'YZX')[:,[1,0,2]],H3[kind])
        else:
            q=degrees(m,'ZYX')
            xyztest(i,q,H3[kind])
            if kind=='end':
                middle=degrees(a[:,i-1],'ZYX')[:,0]
                test(str(i)+' end minus half middle',q[:,0]-middle*.5,(0,None))
                test(str(i)+' middle minus end',middle-q[:,0],(0,None))
    if only is not None:return tests
    D=lambda i:w[:,i,:3,:3]@s.w[i,:3,:3].T
    for i,kind in ((5,'spine'),(7,'head')):
        q=degrees(D(2 if i==5 else 5).transpose(0,2,1)@D(i),'YXZ')
        xyztest(i,q[:,[1,2,0]],H3[kind])
    for j,leg,side in [(10,51,1),(29,47,-1)]:
        clav=s.a[j-1,:3,:3].T@a[:,j-1,:3,:3]
        test(str(j-1)+' clavicle',norm(R.from_matrix(clav).as_rotvec(degrees=True)),H3['clavicle'][0])
        q=quat(s.a[j,:3,:3].T@a[:,j,:3,:3])
        twist=(np.degrees(2*np.arctan2(q[:,0],q[:,3]))+180)%360-180
        vec=unit(xyz(w[:,j+1])-xyz(w[:,j]))
        test(str(j)+' behind plane',np.degrees(np.arcsin((vec*D(5)[:,:,2]).sum(1).clip(-1,1))),H3['arm'][0])
        test(str(j)+' arm twist',twist,H3['arm'][1])
        xyztest(j+1,degrees(a[:,j+1],'ZYX')*[-1,1,1],H3['elbow'])
        xyztest(j+2,degrees(rot('x',90)@a[:,j+2,:3,:3]@rot('ZYX',PALM),'ZYX'),H3['wrist'])
        q=degrees(D(2).transpose(0,2,1)@D(leg),'XZY')
        xyztest(leg,q*[-1,side,1],H3['hip'])
        xyztest(leg+1,degrees(D(leg).transpose(0,2,1)@D(leg+1),'XYZ'),H3['knee'])
        xyztest(leg+2,degrees(D(leg+1).transpose(0,2,1)@D(leg+2),'YXZ')[:,1:],H3['ankle'])
    return tests

def rate(a,t):
    delta=a[1:,:,:3,:3]@a[:-1,:,:3,:3].transpose(0,1,3,2)
    return norm(R.from_matrix(delta.reshape(-1,3,3)).as_rotvec(degrees=True)).reshape(delta.shape[:2])/np.diff(t)[:,None]

def pads(probe,name,w,t):
    ask=[]
    if name=='SightShot':ask=[(46,104,[0,0,-1])]
    if name=='Cycle' and .315<=t<=.69:ask=[(i,81,[0,0,1]) for i in [27,24]]
    if name=='SafeOff' and .141<=t<=.275:ask=[(34,105,[-1,0,0])]
    if name=='MagOut' and .40033<=t<=.47215:ask+=[(46,101,[1,0,0])]
    if (name=='MagIn' and .2055<=t<=.814) or (name=='MagOut' and .39<=t<=1.0773):
        sign=w[66,:3,:3].T@unit(w[87,:3,0])
        ask+=[(i,87,sign*(-1 if i==15 else 1)) for i in [15,27,24,21,18]]
    return {probe.s.nodes[i]['name'].split(':')[-1]+' / '+probe.s.nodes[k]['name']:probe.contact(w,i,k,d)
            for i,k,d in ask}

def baseline(s,name):
    w=fk(s.sample(name,0),s.par)
    eye=apply(inv(w[66]),s.verts(w,56).mean(0))
    boots=s.verts(w,65)
    rear=boots[boots[:,0]<0]
    heel=rear[rear[:,2]<rear[:,2].min()+.045]
    return dict(lean_deg=angle(xyz(w[5])-xyz(w[2])),eye_y=xyz(w[75])[1],
                relief_mm=1000*(eye[2]-.0158),elbow_deg=-degrees(inv(w[29])@w[30],'ZYX')[0],
                hips_minus_rear_heel_mm=1000*(w[2,2,3]-heel[:,2].mean()),
                rear_heel_height_mm=1000*heel[:,1].min(),forward_knee_minus_ankle_mm=1000*(w[52,2,3]-w[53,2,3]),
                right_knee_deg=degrees(rel(s,w,47).T@rel(s,w,48))[0],
                left_knee_deg=degrees(rel(s,w,51).T@rel(s,w,52))[0])

def run(pilot,out):
    old=Scene(pilot/'WW_Pilot.gltf')
    library=Scene(out/'hand_poses.gltf')
    s=Scene(out/'WW_Pilot.gltf')
    probe=Probe(s)
    results={'units':'metres and degrees unless marked mm, speed per second',
             'H3':H3,'poses':{},'clips':{},'violations':[]}
    for n,anim in library.clips.items():
        joints=[ch['target']['node'] for ch in anim['channels']]
        results['poses'][n]=anatomical(library,library.sample(n,0)[None],[0],joints)
    ready=s.sample('Ready',0)
    for n in NAMES:
        anim=s.clips[n]
        t=s.get(anim['samplers'][0]['input']).ravel().astype(float)
        a=np.array([s.sample(n,i)for i in t])
        w=fk(a,s.par)
        tests=anatomical(s,a,t)
        def metric(k,x,limits,times=t):tests[k]=measure(x,limits,times)
        metric('joint offset mm',1000*norm(xyz(a[:,s.joints[1:]])-xyz(s.a[s.joints[1:]])).max(1),(0,.5))
        for ch in anim['channels']:
            i=ch['target']['node']
            if i in s.joints and ch['target']['path']!='rotation':assert i==2 and ch['target']['path']=='translation'
        for label,bones,limit in [('finger',FINGERS,1500),('body',[i for i in s.joints if i not in FINGERS],900)]:
            metric(label+' speed',rate(a[:,bones],t).max(1),(0,limit),t[1:])
        for label,bones,limit in [('hand',HANDS,6),('foot',[49,53],8)]:
            metric(label+' m/s',norm(np.diff(xyz(w[:,bones]),axis=0)).max(1)/np.diff(t),(0,limit),t[1:])
        eye=xyz(inv(w[:,66])@w[:,7]@tr(probe.eye))
        if n in NAMES[1:5]:
            metric('eye relief mm',(eye[:,2]-.0158)*1000,(60,100))
            metric('optical axis miss mm',1000*norm(eye[:,:2]-[.00107,.159]),(0,3))
        if n=='CrouchSight':
            metric('eye height',w[:,75,1,3],(1.05,1.2))
            metric('chest lean',angle(xyz(w[:,5])-xyz(w[:,2])),(0,30))
        if n in ('Sight','SightShot'):metric('chest lean',angle(xyz(w[:,5])-xyz(w[:,2])),(5,15))
        if n=='SightShot':
            metric('recoil mm',norm(xyz(a[:,66])-xyz(a[0,66]))*1000,(0,0))
            metric('recoil deg',norm(R.from_matrix(a[:,66,:3,:3]@a[0,66,:3,:3].T).as_rotvec(degrees=True)),(0,0))
        if n in NAMES[5:]:
            for key,i in [('start',0),('end',-1)]:
                metric(key+' versus Ready deg',rate(np.stack([ready[s.joints],a[i,s.joints]]),[0,1]).max(1),(0,0),[t[i]])
                metric(key+' rifle mm',[1000*norm(xyz(a[i,66])-xyz(ready[66]))],(0,0),[t[i]])
        if n.startswith('Mag'):
            span=(t>=.39)&(t<=1.0773) if n=='MagOut' else (t>=.2055)&(t<=.814)
            metric('muzzle down',np.degrees(np.arcsin(w[span,66,1,2])),(20,30),t[span])
            metric('magwell roll',degrees(w[span,66,:3,:3]@rot('y',180),'YXZ')[:,2],(0,None),t[span])
        clothrows=read(out/'qa'/('cloth_'+n+'.json'))
        for key in clothrows[0]:
            if key=='time':continue
            limit={'butt':25,'sleeve':5,'collar':5,'pad face median':None,'pocket surface':None,'cheek gap':None}.get(key,5)
            metric(key+' mm',[r[key] for r in clothrows],(0,limit))
        events=[]
        for e in anim['extras']['events']:
            u=e['time']
            v=fk(s.sample(n,u),s.par)
            item={**e,'pad_to_face_mm':pads(probe,n,v,u)}
            if e['name']=='grip':
                item['pad_to_face_mm']={s.nodes[d]['name'].split(':')[-1]+' / handguard':probe.contact(v,d,84,[-1 if d==15 else 1,0,0]) for d in [15,18,21,24,27]}
            if e['name'] in ('retain','receive'):
                item.update(socket_mm=1000*norm(xyz(v[70])-xyz(v[106])))
            events.append(item)
        contacts={}
        for ti,v in zip(t,w):
            for key,val in pads(probe,n,v,ti).items():contacts.setdefault(key,[]).append([ti,val])
        for e in events:
            for key,val in e['pad_to_face_mm'].items():
                if e['name']!='grip':contacts.setdefault(key,[]).append([e['time'],val])
        for k,points in contacts.items():
            points.sort()
            u,d=np.array(points).T
            metric(k+' mm',d,(0,3 if 'PMAG' in k else 0),u)
        results['clips'][n]=dict(before=baseline(old,n),after=baseline(s,n),events=events,
            breathing_mm=1000*np.ptp(w[:,5,1,3]),frames=len(t),checks=tests,contact_samples=contacts)
        for k,v in tests.items():
            if v['status']=='fail':results['violations'].append([n,k,v])
    for n,row in results['poses'].items():
        for k,v in row.items():
            if v['status']=='fail':results['violations'].append([n,k,v])
    write(out/'qa'/'checks.json',results)
    for n,k,v in results['violations']:print(n,k,round(v['min'],4),round(v['max'],4))

if __name__=='__main__':
    out=Path(sys.argv[2])
    if '--reuse' not in sys.argv:cloth(out)
    run(Path(sys.argv[1]),out)
