# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Transfer the supplied holds. Fit the weapon from body landmarks before IK."""
from scipy.optimize import least_squares
from motion import *
from limits import PALM

def angle(v):
    return np.degrees(np.arctan2(v[...,2],v[...,1]))

def smooth(t,a,b):
    x=np.clip((t-a)/(b-a),0,1)
    return x*x*(3-2*x)

def mix(a,b,t):
    x=tr(xyz(a)*(1-t)+xyz(b)*t)
    q,p=quat(a),quat(b)
    x[:3,:3]=R.from_quat((1-t)*q+t*p*(-1 if q@p<0 else 1)).as_matrix()
    return x

def rel(s,w,i):
    return w[i,:3,:3]@s.w[i,:3,:3].T

def set_world(a,v,i,m):
    a[i,:3,:3]=v[PARENTS[i],:3,:3].T@m[:3,:3]

def crouch(s,a):
    # Fit two stationary boot soles, including the toe pivot of the rear boot.
    boots=s.mesh(65)['POSITION']
    v=fk(a)
    for j,foot_z,pitch,yaw,spread in [(47,.074,43,-11,-.193),(51,.365,0,12,.184)]:
        side=1 if j==51 else -1
        sole=boots[(boots[:,0]*side>0)&(boots[:,1]<.014)][::6]-xyz(s.w[j+2])
        target=rot('YX',[yaw,pitch])
        def residual(y):
            u,k,l,flex,dorsi,roll=y
            thigh=rot('YXZ',[u,k,l])
            shin=thigh@rot('x',flex)
            foot=shin@rot('XZ',[dorsi,roll])
            knee=xyz(v[j])+thigh@(xyz(s.w[j+1])-xyz(s.w[j]))
            ankle=knee+shin@(xyz(s.w[j+2])-xyz(s.w[j+1]))
            low=(sole@foot[1]).min()+ankle[1]
            for i,m in enumerate((thigh,shin,foot),j):
                set_world(a,v,i,m@s.w[i,:3,:3])
                v[i]=v[PARENTS[i]]@a[i]
            return np.r_[low*1800,(ankle[0]-spread)*45,(ankle[2]-foot_z)*68,
                         (foot-target).ravel()*30,(knee[0]-spread)*12,(flex-102)*.025]
        x=least_squares(residual,[yaw,-55,side*6,116 if side<0 else 102,-11,-side*6],
                        bounds=([-42,-102,-36,70,-19.85,-19.8],[40,-15,36,143,49,19.8]))
        residual(x.x)
        print('Boot',j,x.x.round(2),'knee',xyz(v[j+1]),'ankle',xyz(v[j+2]),flush=True)
    return a[47:55].copy()

def arm(a,v,j,hand,near,contact=False):
    # A swivel seed for Blender IK. The forearm owns pronation, never the wrist.
    sign=1 if j==10 else -1
    root=xyz(v[j])
    line=xyz(hand)-root
    d=norm(line)
    axis=unit(line)
    upper=xyz(a[j+1])*sign
    fore=xyz(a[j+2])*sign
    ln,lf=norm(upper),norm(fore)
    alpha=np.arctan2(upper[1],upper[0])
    c=np.clip((d*d-ln*ln-lf*lf)/(2*lf*np.hypot(upper[0],upper[1])),-1,1)
    bend=np.clip(np.degrees(np.arccos(c)-alpha),1,144.97)
    hinge=rot('z',-bend)
    total=upper+hinge@fore
    src=unit(total)*sign
    side=unit(upper*sign-src*(src@(upper*sign)))
    origin=np.stack([src,side,np.cross(src,side)])
    elbow=near-root
    pole=unit(elbow-axis*(axis@elbow))
    # Search only the free swivel, holding the two contact frames fixed.
    phi=np.radians(np.linspace(-125,125,501))
    poles=pole*np.cos(phi[:,None])+np.cross(axis,pole)*np.sin(phi[:,None])
    upper_R=np.stack([np.broadcast_to(axis,poles.shape),poles,np.cross(axis,poles)],axis=2)@origin
    goal=hand[:3,:3]@rot('ZYX',PALM)
    m=(upper_R@hinge).transpose(0,2,1)@goal
    twist=(np.degrees(np.arctan2(m[:,2,1],m[:,1,1]))+270)%360-180
    local=rot('x',(90-twist)[:,None])@m
    flex=np.degrees(np.arctan2(local[:,1,0],local[:,0,0]))
    radial=np.degrees(np.arcsin(np.clip(-local[:,2,0],-1,1)))
    def excess(u,lo,hi):return (u-np.clip(u,lo,hi))**2
    error=excess(twist,-84.85,84.85)+excess(flex,-69.8,74.8)+excess(radial,-34.85,19.85)
    index=(error*(.025 if j==10 and not contact else 150)+phi**2+.000001*(radial**2+twist**2)).argmin()
    twist=np.clip(twist[index],-84.95,84.95)
    set_world(a,v,j,upper_R[index])
    a[j+1,:3,:3]=hinge@rot('x',twist)
    a[j+2,:3,:3]=rot('x',-90)@rot('ZY',[np.clip(flex[index],-69.9,74.9),np.clip(radial[index],-34.95,19.95)])@rot('ZYX',PALM).T
    return max(d-ln-lf,0),np.sqrt(error[index])

class Holds:
    def __init__(self,pilot,out):
        self.o=Scene(pilot/'WW_Pilot.gltf')
        self.s=Scene(out/'base.gltf')
        self.grips=read(pilot/'grips.json')
        self.eye=apply(inv(self.s.w[7]),self.s.verts(self.s.w,56).mean(0))
        self.legs=None
        self.ready=self.o.sample('Ready',0)
        self.start=fk(self.ready,self.o.par)
    def base(self,name,t):
        o,s=self.o,self.s
        clip=name if name in ('Sight','CrouchSight','ProneSight','Ready','SightShot') else 'Ready'
        x=o.sample(clip,t) if clip!='Ready' or name=='Ready' else self.ready
        y=fk(x,o.par)
        a=s.a.copy()
        a[s.joints,:3,:3]=x[s.joints,:3,:3]
        a[2]=x[2]
        for i in [66,69,70,75,91,93,101,104,105]:a[i]=x[i]
        if clip in ('Sight','SightShot'):
            # Pitch the lower trunk to shift the upper body over the forefoot.
            a[3,:3,:3]=rot('z',7.7)@a[3,:3,:3]
            a[4,:3,:3]=rot('z',1.8)@a[4,:3,:3]
            if clip=='Sight':
                # Increase ribcage lift on the inhale, without changing foot height.
                breath=2.20*(1-np.cos(np.pi*t/2))
                a[3,:3,:3]=a[3,:3,:3]@rot('z',breath)
                a[4,:3,:3]=rot('z',-breath)@a[4,:3,:3]
            a[5,:3,:3]=rot('z',-5.8)@a[5,:3,:3]
            for i in (47,51):
                a[i,:3,:3]=s.w[2,:3,:3].T@rot('x',3)@s.w[2,:3,:3]@a[i,:3,:3]
                a[i+2,:3,:3]=s.w[i+1,:3,:3].T@rot('x',-3)@s.w[i+1,:3,:3]@a[i+2,:3,:3]
            w=fk(a)
            a[2,1,3]+=np.mean(xyz(y[[49,53]])-xyz(w[[49,53]]),0)[1]
        if clip=='CrouchSight':
            if self.legs is None:self.legs=crouch(s,a.copy())
            a[47:55]=self.legs
        if clip in ('Sight','SightShot','CrouchSight'):
            # Settle the head laterally and draw back the firing shoulder.
            a[6,:3,:3]=a[6,:3,:3]@rot('y',-10)
            a[7,:3,:3]=rot('y',10)@a[7,:3,:3]
            w=fk(a)
            d=xyz(w[29])-xyz(w[28])
            axis=np.cross(unit(d),unit(d+y[66,:3,2]*.046))
            set_world(a,w,28,R.from_rotvec(axis).as_matrix()@w[28,:3,:3])
        w=fk(a)
        eye=apply(w[7],self.eye)
        Q=w[5,:3,:3]@y[5,:3,:3].T
        # The optical line and pocket move as a single frame with the chest.
        gun=a[66]
        if clip=='Ready':
            gun[:3,3]+=xyz(w[29])-xyz(y[29])-gun[:3,2]*.012
            a[75,:3,3]=eye
        else:
            gun[:3,:3]=Q@y[66,:3,:3]
            gun[:3,3]=eye-gun[:3,:3]@np.array([.00107,.159,.1156 if clip=='ProneSight' else .1145])
            a[75]=tr(eye,gun[:3,:3])
        goals=[inv(y[66])@y[k] for k in HANDS]
        near=[xyz(w[k-1])+Q@(xyz(y[k])-xyz(y[k-1])) for k in (11,30)]
        return a,goals,near
    def fit(self,a,goals,near,contact=False):
        w=fk(a)
        return [arm(a,w,j,a[66]@g,n,contact) for j,g,n in zip((10,29),goals,near)]
