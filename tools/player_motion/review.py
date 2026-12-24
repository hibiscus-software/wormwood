# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Offline review renderer for the exported skin and original material maps."""
import io
import math
import subprocess
import sys
import time
import imageio_ffmpeg
import moderngl as gl
from PIL import Image
from motion import *

VERT="""#version 430
uniform mat4 vp, model, light, skin[52];
uniform bool rig;
in vec3 pos,normal,vc;
in vec2 uv,region;
in vec4 joint,weight;
out vec3 p,n,color;
out vec2 st,mask;
out vec3 shadow;
void main(){
    mat4 m=model;
    if(rig) m=skin[int(joint.x)]*weight.x+skin[int(joint.y)]*weight.y+
              skin[int(joint.z)]*weight.z+skin[int(joint.w)]*weight.w;
    p=(m*vec4(pos,1)).xyz;
    n=mat3(m)*normal;
    mask=region;
    color=vc;
    st=uv;
    shadow=(light*vec4(p,1)).xyz*.5+.5;
    gl_Position=vp*vec4(p,1);
}
"""
FRAG="""#version 430
in vec3 p,n,color,shadow;
in vec2 st,mask;
uniform vec3 eye,tint;
uniform float cut,rough,metal;
uniform sampler2D tex0,tex1,tex2;
uniform sampler2DShadow depth;
uniform int mode;
uniform bool ground,mapped,orm,shadowpass;
out vec4 pixel;
float sat(float f){return clamp(f,0,1);}
void main(){
    if(mode==1 && mask.x+mask.y<.35) discard;
    if(mode==2 && mask.x<.35) discard;
    if(mode==3 && mask.y<.35) discard;
    vec4 al=cut>.35 ? textureLod(tex0,st,1.) : texture(tex0,st);
    if(al.a<cut)discard;
    if(shadowpass){pixel=vec4(1);return;}
    vec3 N=normalize(n), V=normalize(eye-p);
    if(dot(V,N)<0.) N=-N;
    vec3 L=normalize(vec3(-.48,.94,.72));
    vec3 c=pow(al.rgb,vec3(2.2))*color*tint;
    if(mapped){
        vec3 d1=dFdx(p),d2=dFdy(p);
        vec2 t1=dFdx(st),t2=dFdy(st);
        vec3 a=cross(d2,N),b=cross(N,d1);
        vec3 T=a*t1.x+b*t2.x, B=a*t1.y+b*t2.y;
        float f=inversesqrt(max(1e-16,max(dot(T,T),dot(B,B))));
        vec3 u=texture(tex1,st).xyz*2.-1.;
        N=normalize(N*max(.2,u.z)+(T*u.x+B*u.y)*f*.76);
    }
    vec3 mr=orm?texture(tex2,st).rgb:vec3(1);
    float r=clamp(rough*mr.g,.21,1.), m=metal*mr.b;
    float vis=0.;
    vec3 q=shadow;
    q.z-=.00046+.00052*(1.-sat(dot(N,L)));
    for(int x=-1;x<=1;x++)for(int y=-1;y<=1;y++)
        vis+=texture(depth,q+vec3(x,y,0)*.00049)/9.;
    if(any(greaterThan(abs(q.xy-.5),vec2(.5))))vis=1.;
    if(ground){
        vec2 k=abs(fract(p.xz-.5)-.5)/max(fwidth(p.xz),vec2(.0001));
        float grid=1.-smoothstep(.5,1.6,min(k.x,k.y));
        c=vec3(.137,.163,.198)+grid*.065;
        c*=.95-.28*exp(-dot(p.xz,p.xz)*1.9);
        c*=.53+.47*vis;
        c=mix(c,vec3(.052,.071,.098),smoothstep(1.8,7.,length(p.xz)));
    }else{
        float lam=sat(dot(N,L)),nv=sat(dot(N,V));
        vec3 H=normalize(V+L);
        float nh=sat(dot(N,H)),a=r*r;
        float D=a*a/(3.14159*pow(nh*nh*(a*a-1.)+1.,2.));
        vec3 F=mix(vec3(.035),c,m);
        vec3 ambient=mix(vec3(.35,.34,.34),vec3(.71,.79,.92),N.y*.5+.5);
        vec3 rim=vec3(.59,.76,1.)*sat(dot(N,normalize(vec3(.62,.44,-.85))));
        c=c*(1.-.29*m)*(ambient+vis*lam*vec3(1.46,1.34,1.17)+rim+.17*nv)
           +F*min(4.,D)*lam*vis*.86+rim*pow(1.-nv,3.)*.16+F*.17;
    }
    c=pow(c/(1.+.43*c),vec3(1./2.2));
    pixel=vec4(c,1);
}
"""
def view(pos,aim,up):
    back=unit(pos-aim)
    right=unit(np.cross(up,back))
    return inv(tr(pos,np.stack([right,np.cross(back,right),back],1)))
def projection(ar,fov):
    f=1/math.tan(math.radians(fov/2))
    return np.array([[f/ar,0,0,0],[0,f,0,0],[0,0,-1.0004,-.012],[0,0,-1,0]])
def pack(m):return np.ascontiguousarray(m.swapaxes(-1,-2),'f').tobytes()

class Studio:
    def __init__(self,s):
        self.s=s
        c=self.c=gl.create_standalone_context(require=430)
        print(c.info['GL_RENDERER'],flush=True)
        c.enable(gl.DEPTH_TEST)
        self.p=p=c.program(vertex_shader=VERT,fragment_shader=FRAG)
        self.z=c.depth_texture((2048,2048))
        self.z.repeat_x=self.z.repeat_y=False
        self.shadow=c.framebuffer(depth_attachment=self.z)
        self.tex={-1:c.texture((1,1),4,b'\xff'*4)}
        self.surfaces={}
        self.items=[]
        for k,name in enumerate(['tex0','tex1','tex2','depth']):p[name]=k
        for i in [*range(79,106),55,56,57,60,63,64,65,8,58,59,61,62]:
            if i==88:continue
            for k,prim in enumerate(s.prim(i)):
                m=s.mesh(i,k)
                self.mesh(i,m,prim['material'])
        self.mesh(0,dict(POSITION=np.array([[-35,0,-35],[-35,0,35],[35,0,35],[35,0,-35]]),
                         NORMAL=np.array([[0,1,0]]*4),F=np.array([0,1,2,2,3,0])),-1)
        self.size(1920,1080)
    def size(self,x,y):
        if (x,y) not in self.surfaces:
            self.surfaces[x,y]=(self.c.simple_framebuffer((x,y),components=3,samples=4),
                                self.c.simple_framebuffer((x,y),components=3))
        self.fb,self.out=self.surfaces[x,y]
        self.width,self.height=x,y
    def texture(self,m,k):
        if k not in m:return self.tex[-1]
        s=self.s
        i=s.g['textures'][m[k]['index']]['source']
        if i not in self.tex:
            img=s.g['images'][i]
            if 'uri' in img:x=Image.open(s.dir/img['uri'])
            else:
                b=s.g['bufferViews'][img['bufferView']]
                u=b.get('byteOffset',0)
                x=Image.open(io.BytesIO(s.buf[0][u:u+b['byteLength']]))
            x.thumbnail((4096,4096))
            t=self.c.texture(x.size,4,x.convert('RGBA').tobytes())
            t.build_mipmaps()
            t.anisotropy=4
            self.tex[i]=t
        return self.tex[i]
    def mesh(self,i,m,material):
        n=len(m['POSITION'])
        mat=self.s.g['materials'][material] if i else {}
        p=mat.get('pbrMetallicRoughness',{})
        tex=[self.texture(a,b) for a,b in [(p,'baseColorTexture'),(mat,'normalTexture'),(p,'metallicRoughnessTexture')]]
        rig='JOINTS_0' in m
        region=np.ones((n,2))
        joints=m.get('JOINTS_0',np.zeros((n,4)))
        weights=m.get('WEIGHTS_0',np.zeros((n,4)))
        if rig:
            ids=self.s.joints[joints]
            for j,b in enumerate((10,29)):region[:,j]=(((ids>=b)&(ids<=b+17))*weights).sum(1)
        a=np.column_stack([m['POSITION'],m['NORMAL'],m.get('COLOR_0',np.ones((n,3)))[:,:3],m.get('TEXCOORD_0',np.zeros((n,2))),region,joints,weights]).astype('f')
        vao=self.c.vertex_array(self.p,[(self.c.buffer(a),'3f 3f 3f 2f 2f 4f 4f','pos','normal','vc','uv','region','joint','weight')],self.c.buffer(m['F'].astype('u4')))
        self.items.append((i,vao,tex,dict(ground=i==0,rig=rig,cut=mat.get('alphaCutoff',.38 if mat.get('alphaMode')=='BLEND' else 0),
           mapped='normalTexture' in mat,orm='metallicRoughnessTexture' in p,tint=tuple(p.get('baseColorFactor',[1]*4)[:3]),
           rough=p.get('roughnessFactor',1.),metal=p.get('metallicFactor',0.))))
    def draw(self,w,mode=0,shadow=False,gun=True):
        p=self.p
        p['shadowpass']=shadow
        p['mode']=mode
        for i,vao,tex,opts in self.items:
            if i==0 and (shadow or mode>1):continue
            if mode and i in [8,56,57,58,59,60,61,62,63,65]:continue
            if not gun and i>=79:continue
            if i==87 and norm(w[70,:3,0])<.01:continue
            if mode>1 and i==64:continue
            p['model'].write(pack(w[i]))
            for name,val in opts.items():p[name].value=val
            for k,b in enumerate(tex):b.use(k)
            vao.render()
    def prepare(self,w,mode=0,gun=True):
        p=self.p
        self.w=w
        self.gun=gun
        p['skin'].write(pack(w[self.s.joints]@self.s.ibm))
        ctr=xyz(w[2]) if mode<2 else xyz(w[12 if mode==2 else 31])
        light=np.diag([.61,.61,-.24,1.])@view(ctr+np.array([-.48,.94,.72])*2,ctr,[0,1,0])
        light[2,3]-=.48
        self.shadow.use()
        self.shadow.clear(depth=1)
        p['light'].write(pack(light))
        p['vp'].write(pack(light))
        self.draw(w,mode,True,gun)
        self.z.use(3)
        self.fb.use()
        self.fb.clear(.255,.30,.36,1)
    def camera(self,pos,aim,fov=32,up=(0,1,0),mode=0,rect=None):
        box=rect or (0,0,self.width,self.height)
        self.fb.viewport=box
        self.p['eye'].value=tuple(pos)
        self.p['vp'].write(pack(projection(box[2]/box[3],fov)@view(pos,aim,up)))
        self.draw(self.w,mode,False,self.gun)
    def read(self):
        self.c.copy_framebuffer(self.out,self.fb)
        return self.out.read(components=3,alignment=1)
    def still(self,path):
        Image.frombytes('RGB',(self.width,self.height),self.read()).transpose(Image.Transpose.FLIP_TOP_BOTTOM).save(path)

def camera(st,n,viewname,t=0):
    w=st.w
    crouch=n=='CrouchSight'
    prone=n=='ProneSight'
    if viewname=='fp':
        a=w[75]
        pos=xyz(a)
        st.camera(pos,pos-a[:3,2],65,a[:3,1],mode=1)
    elif viewname=='closeup':
        for j,i in enumerate([31,12]):
            direction=np.array([(-1 if not j else 1),.16,.38])
            if n=='SafeOff' and not j:direction=np.array([.85,.44,-.25])
            if n=='Cycle' and j:direction=np.array([1.,.63,.18])
            target=apply(w[i],[(-.085 if not j else .085),0,0])
            st.camera(target+unit(direction)*.55,target,29,mode=1,rect=(960*j,0,960,1080))
    else:
        theta={'front':0,'right':-90,'front_left':44,'orbit':t*45}[viewname]
        ctr=np.array([-.04,.95,.21])
        d=3.99
        if crouch:ctr[1]=.7;d=3.16
        if prone:ctr=np.array([-.05,.185,.11]);d=3.06
        direction=rot('y',theta)@np.array([0,.105 if not prone else .32,1])
        st.camera(ctr+unit(direction)*d,ctr,33)
def encode(file):
    return subprocess.Popen([imageio_ffmpeg.get_ffmpeg_exe(),'-hide_banner','-loglevel','error','-xerror','-y','-f','rawvideo',
        '-pix_fmt','rgb24','-s','1920x1080','-r','30','-i','-','-an','-vf','vflip','-c:v','h264_nvenc',
        '-preset','p4','-rc','vbr','-cq','17','-b:v','0','-pix_fmt','yuv420p','-movflags','+faststart',str(file)],stdin=subprocess.PIPE)
def render(st,name,path,preview=False):
    s=st.s
    anim=s.clips[name]
    duration=s.get(anim['samplers'][0]['input'])[-1,0]
    frames=round(float(duration)*30)
    poses=[fk(s.sample(name,t/30),s.par) for t in range(frames)]
    views=['front','right','front_left','fp','orbit']
    if name in NAMES[5:] or name=='SightShot':views+=['closeup']
    start=time.perf_counter()
    st.size(960,540) if preview else st.size(1920,1080)
    for v in views:
        folder=path/('hands' if v=='closeup' else 'video')
        folder.mkdir(exist_ok=True,parents=True)
        if preview:
            if v=='closeup':st.size(1920,1080)
            st.prepare(poses[frames//2],1 if v in ('fp','closeup') else 0)
            camera(st,name,v,1)
            st.still(Path(name+'_'+v+'.png'))
            st.size(960,540)
            continue
        mov=encode(folder/(name+'_'+v+'.mp4'))
        for k in range(240 if v=='orbit' else frames):
            w=poses[k%frames]
            st.prepare(w,1 if v in ('fp','closeup') else 0)
            camera(st,name,v,k/30)
            mov.stdin.write(st.read())
        mov.stdin.close()
        if mov.wait():raise RuntimeError(name+v)
        print(name,v,round(time.perf_counter()-start,2),flush=True)
def poses(st,out):
    s=st.s
    h=Scene(out/'hand_poses.gltf')
    g=read(out/'grips.json')['pose_fit_frames']
    folder=out/'qa'/'hands'
    folder.mkdir(exist_ok=True,parents=True)
    st.size(2048,2048)
    for name in h.clips:
        glove=h.sample(name,0)
        f=g.get(name)
        hand=12 if f and 'Left' in f['hand'] else 31
        a=s.sample('Sight',0)
        if f and f.get('trigger_fraction'):a=s.sample('SightShot',.05)
        if name=='HP_ThumbSafety':a=s.sample('SafeOff',.141)
        a[list(FINGERS)]=glove[list(FINGERS)]
        w=fk(a,s.par)
        cam=tr(m=rot('y',180))
        if f:
            grip=tr(f['position'],R.from_quat(f['rotation']).as_matrix())
            move=cam@grip@inv(w[hand])
            w[hand-1:hand+16]=move@w[hand-1:hand+16]
            w[66:106]=cam@inv(w[66])@w[66:106]
            target=apply(w[hand],[.084 if hand==12 else -.084,0,0])
        else:
            move=tr(m=rot('y',90))@inv(w[hand])
            w[hand-1:hand+16]=move@w[hand-1:hand+16]
            target=apply(w[hand],[-.081,0,0])
        mode=2 if hand==12 else 3
        st.prepare(w,mode,bool(f))
        for side,delta in zip(('outer','inner','above','below'),([1,.2,.25],[-1,.15,.12],[.27,1,.31],[-.21,-1,.32])):
            if name=='HP_ChargingHandle' and side=='inner':delta=[.25,.71,-1.]
            if hand==31 and f:delta[0]*=-1
            if hand==31 and f and side=='above':delta=[-.86,1.,-.22]
            st.fb.clear(.255,.30,.36,1)
            st.camera(target+unit(delta)*.56,target,29,mode=mode)
            st.still(folder/(name+'_'+side+'.png'))
        print(name,flush=True)
if __name__=='__main__':
    root=Path(sys.argv[1])
    studio=Studio(Scene(root/'WW_Pilot.gltf'))
    for n in sys.argv[2:] or [*NAMES,'poses']:
        if n=='poses':poses(studio,root)
        else:render(studio,n.strip('+'),root/'qa',n.startswith('+'))
