# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Round two contact tracks with Ready entry and exit for all four actions."""
import sys
from holds import *

def clock(duration):
    return np.r_[np.arange(0,duration-1e-6,1/30),duration]

class Stage(Holds):
    def __init__(self,pilot,out):
        super().__init__(pilot,out)
        self.transfer={}
        for clip,t in [('MagIn',.2055),('MagOut',1.0773)]:
            v=fk(self.o.sample(clip,t),self.o.par)
            self.transfer[clip]=tr(m=R.from_quat(quat(v[70])).as_matrix())
        v=fk(self.o.sample('MagOut',.45),self.o.par)
        self.grab=inv(v[70])@v[12]
        self.references={k:inv(self.start[66])@self.start[k] for k in HANDS}

    def pose(self,name,t):
        a,g,near=self.base(name,t)
        duration=self.grips['clips'][name]['duration_s']
        frames=self.grips['clips'][name]['keys']
        key=min(frames,key=lambda x:abs(x['t']-t))
        weights=[key[k]['pose_weights'] for k in ('left','right')]
        if name in NAMES[5:]:
            x=self.o.sample(name,t)
            y=fk(x,self.o.par)
            for i in [69,91,93,101,104,105]:a[i]=x[i]
            fade=smooth(t,0,.123)*smooth(t,duration,duration-.16)
            for side,i in enumerate(HANDS):
                g[side]=mix(g[side],inv(y[66])@y[i],fade)
                for j in range(i+1,i+16):a[j]=mix(a[j],x[j],fade)
                base='HP_GripIndexed' if side else 'HP_Handguard'
                weights[side]={k:v*fade for k,v in weights[side].items()}
                weights[side][base]=weights[side].get(base,0)+1-fade
            if name!='SafeOff':
                p=smooth(t,0,.23)*smooth(t,duration,duration-.26)
                near[0]=near[0]*(1-p)+np.array([.312,1.12,.18])*p
            if name.startswith('Mag'):
                self.mag(name,t,a,g,near,weights)
                watch=smooth(t,0,.23)*smooth(t,duration,duration-.27)
                hip=smooth(t,.52,1.04) if name=='MagOut' else 1-smooth(t,.23,.78)
                a[75]=mix(a[75],tr(xyz(a[75]),rot('YX',[8*hip,44+22*hip])@rot('y',180)),watch)
            if name=='Cycle':
                self.tip(a,smooth(t,0,.28)*smooth(t,1.15,.79),9,0)
            if name=='SafeOff':
                self.tip(a,smooth(t,0,.13)*smooth(t,.46,.30),29,0)
        err=self.fit(a,g,near,name=='Cycle' and .285<t<.731)
        return a,g,err,weights

    def tip(self,a,weight,down,cant):
        gun=a[66]
        pad=np.array([.001,.039,.348])
        pocket=apply(gun,pad)
        target=rot('YXZ',[9,down,-cant])@rot('y',180)
        a[66]=mix(gun,tr(pocket-target@pad,target),weight)

    def mag(self,name,t,a,g,near,weights):
        incoming=name=='MagIn'
        start=.2055 if incoming else 1.0773
        seated=.7672 if incoming else .5187
        end=self.grips['clips'][name]['duration_s']
        # Rotate around the stock. Negative world roll presents the well
        # toward the support side when looking along +Z from behind.
        weight=smooth(t,0,.22)*smooth(t,end,end-.29)
        self.tip(a,weight,25,-14)
        w=fk(a)
        socket=xyz(w[106])
        hold=self.transfer[name].copy()
        hold[:3,3]=socket
        gun=a[66]
        u=np.clip((t-seated)/(start-seated),0,1)
        mag=mix(gun,hold,smooth(u,.06,.98))
        mag[:3,3]+=gun[:3,:3]@np.array([0,-.11,.011])*smooth(u,0,.27)*(1-smooth(u,.28,.9))
        mag[0,3]+=.046*np.sin(np.pi*u)**2
        # Keep the same five contact surfaces locked through the switch.
        a[70]=inv(gun)@mag
        # The fully closed transition frame must cover the original cue.
        if (incoming and t<.20-1e-6) or (not incoming and t>=1.10-1e-6):
            a[70][:3,:3]*=1e-5
        if (incoming and t<=seated) or (not incoming and t>=seated):
            t0=0 if incoming else end
            grip=smooth(t,t0,start+(.024 if not incoming else -.012))
            g[0]=mix(self.references[12],inv(gun)@mag@self.grab,grip)
            g[0][0,3]-=.045*np.sin(np.pi*grip)
            m=self.o.sample(name,seated)
            for i in range(13,28):a[i]=mix(self.ready[i],m[i],grip)
            weights[0]={'HP_Handguard':1-grip,'HP_MagGrip':grip}
        close=smooth(t,0,start-.02)*smooth(t,seated+.13,start) if incoming else smooth(t,seated-.1,start)*smooth(t,end,start+.03)
        near[0]=near[0]*(1-close)+np.array([.331,1.18,.052])*close

def plan(pilot,out,work):
    h=Stage(pilot,out)
    samples=[]
    markers={}
    stats={}
    for name in NAMES:
        times=clock(h.grips['clips'][name]['duration_s'])
        first=len(samples)
        frames=[]
        errors=[]
        for t in times:
            a,g,e,weights=h.pose(name,t)
            samples.append(a)
            errors.append(e)
            frames.append(weights)
        if name=='Cycle':
            # Ease the free elbow into the hook without touching the pull.
            for l,r in [(3,9),(21,29)]:
                for frame in range(l+1,r):
                    u=smooth(frame,l,r)
                    src,dst=samples[first+l],samples[first+r]
                    v=samples[first+frame]
                    v[10]=mix(src[10],dst[10],u)
                    v[10,:3,:3]=rot('z',-9*np.sin(np.pi*u))@v[10,:3,:3]
                    for j in (11,12):
                        if j==11:
                            q0,q1=[degrees(x[j],'ZYX') for x in (src,dst)]
                            v[j,:3,:3]=rot('ZYX',q0*(1-u)+q1*u)
                        else:
                            q0,q1=[degrees(rot('x',90)@x[j,:3,:3]@rot('ZYX',PALM),'ZYX') for x in (src,dst)]
                            v[j,:3,:3]=rot('x',-90)@rot('ZYX',q0*(1-u)+q1*u)@rot('ZYX',PALM).T
        if name in ('MagIn','MagOut'):
            from scipy.ndimage import gaussian_filter1d
            lo,hi=(0,6) if name=='MagIn' else (33,len(times)-1)
            segment=samples[first+lo:first+hi+1]
            rv=R.from_matrix(np.array([x[10,:3,:3] for x in segment])@segment[0][10,:3,:3].T).as_rotvec()
            new=gaussian_filter1d(rv,.92,axis=0,mode='nearest')
            for q in range(1,len(segment)-1):
                segment[q][10,:3,:3]=R.from_rotvec(new[q]).as_matrix()@segment[0][10,:3,:3]
        markers[name]=dict(start=first+1,times=times.tolist(),weights=frames)
        stats[name]=np.max(errors,axis=0).tolist()
        print(name,'peak reach m, wrist angle',stats[name],flush=True)
    write(work/'keys.json',markers)
    np.save(work/'seed.npy',samples)
    write(work/'fit.json',stats)

if __name__=='__main__':
    plan(*map(Path,sys.argv[1:]))
