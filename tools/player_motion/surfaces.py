# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Compare skin and equipment to the deformed garment surfaces in metres."""
import igl
from scipy.spatial import cKDTree
from motion import *

def geometry(s,i,k=0):
    m=s.mesh(i,k)
    p=m['POSITION'].astype(float)
    link=m['JOINTS_0']
    weight=m['WEIGHTS_0']
    def skin(w,indices=slice(None)):
        palette=(w[s.joints]@s.ibm)[:,:3]
        transforms=np.einsum('nk,nkji->nji',weight[indices],palette[link[indices]])
        return np.einsum('nji,ni->nj',transforms,np.c_[p[indices],np.ones(len(p[indices]))])
    return m,skin

def signed(x,v,f):
    # Use locally oriented closest triangles. Collar, hem and cuff are open.
    # Cull distant pairs and use interpolated normals around hard UV seams.
    lo=x.min(0)-.047
    hi=x.max(0)+.047
    ix=((v>=lo)&(v<=hi)).all(1)
    faces=f[ix[f].any(1)]
    d=np.full(len(x),np.inf)
    if not len(faces):return d
    b=v[ix]
    test=((x>b.min(0)-.043)&(x<b.max(0)+.043)).all(1)
    if not test.any():return d
    distances,ids,pts=igl.point_mesh_squared_distance(x[test],v,faces.astype('i'))
    tri=v[faces[ids]]
    normals=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
    depth=np.sqrt(distances)
    inside=((x[test]-pts)*normals).sum(1)<0
    # A flipped closest normal across a boundary is not evidence of containment.
    suspect=inside&(depth>.002)
    if suspect.any():
        wn=igl.fast_winding_number(v,f.astype('i'),x[test][suspect].copy())
        inside[suspect]=np.abs(wn)>.5
    d[test]=np.where(inside,-depth,depth)
    return d

class Probe:
    def __init__(self,s):
        self.s=s
        m,self.skin=geometry(s,55)
        self.garments=[geometry(s,64,k) for k in (0,1,2,3)]+[geometry(s,63)]
        self.pads={}
        self.hands=[]
        ids=s.joints[m['JOINTS_0']]
        for i in (15,18,21,24,27,34,46,43,40,37):
            local=apply(inv(s.w[i]),m['POSITION'])*(1 if i<30 else -1)
            self.pads[i]=np.where((((ids==i)*m['WEIGHTS_0']).sum(1)>.42)&
                (local[:,0]>.010)&(local[:,1]>.0005))[0]
        for i in HANDS:
            local=apply(inv(s.w[i]),m['POSITION'])*(1 if i==12 else -1)
            self.hands.extend(np.where(((((ids>=i)&(ids<=i+15))*m['WEIGHTS_0']).sum(1)>.5)&(local[:,0]>.021))[0])
        self.parts={i:s.mesh(i) for i in range(79,106) if i!=88}
        self.pad=apply(inv(s.w[66]),s.verts(s.w,99))
        self.center=np.array([.001,.037,.348])
        self.face=np.where(self.pad[:,2]>.343)[0]
        self.facepoints=np.where((m['POSITION'][:,1]>1.55)&(m['POSITION'][:,0]<-.023))[0]
        self.eye=apply(inv(s.w[7]),s.verts(s.w,56).mean(0))

    def cloth(self,w):
        meshes=[(skin(w),m['F']) for m,skin in self.garments]
        # Broad phase prunes only vertices outside every garment's bounds.
        groups={'butt':[],'stock':[],'receiver and attachments':[],'hands':[]}
        for i,m in self.parts.items():
            if i==87 and norm(w[70,:3,0])<.05:continue
            key='butt' if i==99 else ('stock' if 94<=i<=98 else 'receiver and attachments')
            groups[key].append(apply(w[i],m['POSITION']))
        groups['hands'].append(self.skin(w,self.hands))
        points=[np.vstack(x) for x in groups.values()]
        points.append(apply(w[66],self.center[None]))
        x=np.vstack(points)
        min_d=np.full(len(x),np.inf)
        zones={}
        for (verts,faces),label in zip(meshes,['wool','rib','collar','canvas','trousers']):
            good=((x>verts.min(0)-.035)&(x<verts.max(0)+.035)).all(1)
            if not good.any():continue
            # The nearest vertex pass also guards against open-surface signs.
            idx=np.where(good)[0]
            dist=cKDTree(verts).query(x[idx],distance_upper_bound=.055)[0]
            idx=idx[np.isfinite(dist)]
            if not len(idx):continue
            d=signed(x[idx],verts,faces)
            if label=='wool':
                region=np.where(d<0)[0]
                if len(region):
                    closest=cKDTree(verts).query(x[idx[region]])[1]
                    m=self.garments[0][0]
                    bone=self.s.joints[m['JOINTS_0'][closest][np.arange(len(closest)),m['WEIGHTS_0'][closest].argmax(1)]]
                    zones['sleeve']=max(0.,(-d[region[np.isin(bone,[10,11,12,29,30,31])]]).max(initial=0))*1000
            if label=='rib':zones['sleeve']=max(zones.get('sleeve',0.),-d.min()*1000)
            if label=='collar':zones['collar']=max(0.,-d.min())*1000
            min_d[idx]=np.minimum(min_d[idx],d)
        splits=np.split(min_d,np.cumsum(list(map(len,points)))[:-1])
        result={k:1000*max(0.,-row.min()) for k,row in zip(groups,splits)}
        result.update({k:zones.get(k,0.) for k in ('sleeve','collar')})
        v,f=meshes[0]
        gap=igl.point_mesh_squared_distance(np.vstack([x[-1],points[0][self.face]]),v,f.astype('i'))[0]
        result['pocket surface']=1000*np.sqrt(gap[0])
        result['pad face median']=1000*np.median(np.sqrt(gap[1:]))
        stock=np.vstack(points[:2])
        result['cheek gap']=1000*cKDTree(self.skin(w,self.facepoints)).query(stock)[0].min()
        return result

    def contact(self,w,finger,part,direction):
        m=self.parts[part]
        pad=self.skin(w,self.pads[finger])
        p=apply(inv(w[66]),pad)
        v=apply(inv(w[66])@w[part],m['POSITION'])
        tri=v[m['F']]
        normal=unit(np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0]))
        take=normal@direction>.23
        if part==104:take&=tri.mean(1)[:,1]<.031
        if part==81:take&=tri.mean(1)[:,0]<-.016
        if part==101:take&=tri.mean(1)[:,0]>.008
        if part==105:take&=tri.mean(1)[:,0]<-.008
        faces=m['F'][take].astype('i')
        d,idx,pts=igl.point_mesh_squared_distance(p,v,faces)
        k=d.argmin()
        return float(np.sqrt(d[k])*1000)
