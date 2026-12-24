# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Meter, +Y up, xyzw utilities for reading and auditing the external glTF."""
from pathlib import Path
import json
import numpy as np
from scipy.spatial.transform import Rotation as R

LIMBS = (10,29,47,51)
FINGERS = (*range(13,28), *range(32,47))
HANDS = (12,31)
NAMES = 'Ready Sight SightShot CrouchSight ProneSight MagOut MagIn Cycle SafeOff'.split()
PARENTS = {}
def rot(axis, angle):
    return R.from_euler(axis,angle,degrees=True).as_matrix()
def quat(a):
    return R.from_matrix(a[..., :3,:3]).as_quat()
def xyz(a):
    return a[..., :3,3]
def tr(p=(0,0,0),m=np.eye(3)):
    a=np.eye(4)
    a[:3,:3]=m
    a[:3,3]=p
    return a
def inv(a):
    return np.linalg.inv(a)
def unit(x):
    return x/np.linalg.norm(x,axis=-1,keepdims=True).clip(1e-12)
def apply(a,p):
    return np.asarray(p)@a[:3,:3].T+xyz(a)
def degrees(a,order='XYZ'):
    return R.from_matrix(a[..., :3,:3]).as_euler(order,degrees=True)
def norm(v):
    return np.linalg.norm(v,axis=-1)
def read(f):
    return json.loads(Path(f).read_bytes())
def write(f,d):
    Path(f).write_text(json.dumps(d,indent=1,allow_nan=False),encoding='utf8')
def trs(n):
    return tr(n.get('translation',[0]*3),R.from_quat(n.get('rotation',[0,0,0,1])).as_matrix()@np.diag(n.get('scale',[1]*3)))
def tree(g):
    return {i:j for j,n in enumerate(g['nodes']) for i in n.get('children',[])}
def fk(a,par=None):
    par=PARENTS if par is None else par
    w=a.copy()
    pending=set(par)
    while pending:
        for i in list(pending):
            j=par[i]
            if j not in pending:
                w[...,i,:,:]=w[...,j,:,:]@a[...,i,:,:]
                pending.remove(i)
    return w
def unpack(g,buf,i):
    a=g['accessors'][i]
    v=g['bufferViews'][a['bufferView']]
    dt=np.dtype({5120:'i1',5121:'u1',5122:'i2',5123:'u2',5125:'u4',5126:'f4'}[a['componentType']])
    k={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}[a['type']]
    x=np.ndarray((a['count'],k),dt,buf[v.get('buffer',0)],v.get('byteOffset',0)+a.get('byteOffset',0),(v.get('byteStride',k*dt.itemsize),dt.itemsize))
    return x.astype('f')/np.iinfo(dt).max if a.get('normalized') else x
class Scene:
    def __init__(self,f):
        self.dir=Path(f).parent
        self.g=read(f)
        self.nodes=self.g['nodes']
        self.par=tree(self.g)
        PARENTS.clear()
        PARENTS.update(self.par)
        self.a=np.array([trs(n) for n in self.nodes])
        self.w=fk(self.a,self.par)
        self.buf=[(self.dir/b['uri']).read_bytes() for b in self.g['buffers']]
        self.skin=self.g['skins'][0]
        self.joints=np.array(self.skin['joints'])
        self.ibm=self.get(self.skin['inverseBindMatrices']).reshape(-1,4,4).transpose(0,2,1)
        self.clips={a['name']:a for a in self.g.get('animations',[])}
    def get(self,i):
        return unpack(self.g,self.buf,i)
    def prim(self,i):
        return self.g['meshes'][self.nodes[i]['mesh']]['primitives']
    def mesh(self,i,k=0):
        p=self.prim(i)[k]
        return {**{n:self.get(b) for n,b in p['attributes'].items()},'F':self.get(p['indices']).reshape(-1,3)}
    def sample(self,name,t):
        a=self.a.copy()
        anim=self.clips[name]
        for ch in anim['channels']:
            i,typ=map(ch['target'].get,('node','path'))
            s=anim['samplers'][ch['sampler']]
            x=self.get(s['input']).ravel()
            y=self.get(s['output'])
            h=np.searchsorted(x,t).clip(0,len(x)-1)
            l=max(0,h-1)
            u=0 if h==l else min(1,(t-x[l])/(x[h]-x[l]))
            if s.get('interpolation')=='STEP' and u<1:u=0
            v=(1-u)*y[l]+u*y[h]*(-1 if typ=='rotation' and y[l]@y[h]<0 else 1)
            if typ=='translation': a[i,:3,3]=v
            if typ=='rotation': a[i,:3,:3]=R.from_quat(v).as_matrix()
            if typ=='scale': a[i,:3,:3]*=v
        return a
    def verts(self,w,i,k=0):
        m=self.mesh(i,k)
        if 'JOINTS_0' not in m:return apply(w[i],m['POSITION'])
        b=(w[self.joints]@self.ibm)[:,:3]
        return np.einsum('nji,ni->nj',np.einsum('nk,nkji->nji',m['WEIGHTS_0'],b[m['JOINTS_0']]),np.c_[m['POSITION'],np.ones(len(m['POSITION']))])
