# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Key FK seeds and IK controls, then read the Blender dependency graph."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).parent))
from build_scene import *

def drive(ctx,work,test=False):
    sc,rig,ids,pb,rest,basis,ob,targets,root,parent,delta=[ctx[k] for k in
        'sc rig ids pb rest basis ob targets root parent delta'.split()]
    seed=np.load(work/'seed.npy')
    clips=json.loads((work/'keys.json').read_bytes())
    baked=seed.copy()
    hide=[o for o in sc.objects if o.type=='MESH' and o not in ob.values()]
    for o in hide:o.hide_viewport=True
    prev={}
    def key(obj,m,frame,loc=False,scale=False):
        q=m.to_quaternion()
        if obj in prev:q.make_compatible(prev[obj])
        prev[obj]=q.copy()
        obj.rotation_mode='QUATERNION'
        obj.rotation_quaternion=q
        obj.keyframe_insert('rotation_quaternion',frame=frame)
        if loc:
            obj.location=m.translation
            obj.keyframe_insert('location',frame=frame)
        if scale:
            obj.scale=m.to_scale()
            obj.keyframe_insert('scale',frame=frame)
    for name,k in clips.items():sc.timeline_markers.new(name,frame=k['start'])
    sc.frame_start=1
    sc.frame_end=len(seed)
    indices=[clips[n]['start']-1 for n in ['Ready','Sight','CrouchSight','ProneSight']] if test else range(len(seed))
    for f in indices:
        a=list(map(Matrix,seed[f]))
        w=[m.copy() for m in a]
        for i,j in sorted(parent.items()):w[i]=w[j]@a[i]
        for i in ids:
            if i in ctx['chain']:
                axis=ctx['chain'][i]
                ctrl=rig.pose.bones[ctx['drivers'][i][0]]
                key(ctrl,axis.inverted()@rest[i].inverted()@a[i]@axis,f+1)
            else:key(pb[i],delta(i,a[i]),f+1,i==2)
        key(root,C@w[66]@C.inverted(),f+1,True)
        for i in (69,70,75,91,93,101,104,105):
            key(ob[i],C@a[i]@C.inverted(),f+1,True,i==70)
        for i,(target,pole) in targets.items():
            frame=C@w[i+2]@basis[i+2]
            if i<40:frame=(C@w[66]@C.inverted()).inverted()@frame
            key(target,frame,f+1,True)
            upper=C@w[i]@basis[i]
            pole.location=upper.translation+upper.col[0].xyz*.43
            pole.keyframe_insert('location',frame=f+1)
        if f%120==0:print('Keys',f,flush=True)
    for obj in [rig,root,*[x for pair in targets.values() for x in pair],*ob.values()]:
        if obj and obj.animation_data and obj.animation_data.action:
            for curve in obj.animation_data.action.fcurves:
                for k in curve.keyframe_points:k.interpolation='LINEAR'
                if curve.data_path=='scale':
                    for k in curve.keyframe_points:k.interpolation='CONSTANT'
    for f in indices:
        sc.frame_set(f+1)
        dg=bpy.context.evaluated_depsgraph_get()
        arm=rig.evaluated_get(dg)
        rw=C.inverted()@arm.matrix_world
        v={i:rw@arm.pose.bones[pb[i].name].matrix@basis[i].inverted() for i in ids}
        errors={}
        for i in ids:
            x=v[i] if i==2 else v[parent[i]].inverted()@v[i]
            errors[i]=round(x.to_quaternion().rotation_difference(Matrix(seed[f,i]).to_quaternion()).angle*180/pi,3)
            baked[f,i,:3,:3]=np.array(x.to_quaternion().to_matrix())
            if i==2:baked[f,i,:3,3]=x.translation
        if test or f%120==0:
            print('Deviation',f,{i:min(e,360-e) for i,e in errors.items() if .01<e<359.99},flush=True)
        for i in (66,69,70,75,91,93,101,104,105):
            obj=ob[i].evaluated_get(dg)
            m=obj.matrix_world if i in (66,75) else obj.matrix_local
            baked[f,i]=np.array(C.inverted()@m@C)
    np.save(work/'baked.npy',baked)
    for o in hide:o.hide_viewport=False
    for o in sc.objects:
        if o.type=='EMPTY' and o not in [root,ctx['floor'],*[t for pair in targets.values() for t in pair]]:
            o.empty_display_size=.009
    sc.frame_set(clips['Sight']['start'])
    bpy.ops.object.select_all(action='DESELECT')
    bpy.context.view_layer.objects.active=rig
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type=='VIEW_3D':
                sp=area.spaces.active
                sp.overlay.show_relationship_lines=False
                sp.overlay.show_extras=True
                sp.shading.color_type='TEXTURE'
                sp.region_3d.view_location=(0,-.18,1.06)
                sp.region_3d.view_distance=2.65
                sp.region_3d.view_rotation=seq('ZX',(-144,82)).to_quaternion()
    notes=bpy.data.texts.new('Start here')
    notes.write('WORMWOOD   /   Rifle pilot 03\\n\\n'.replace('\\n','\n'))
    notes.write('Timeline markers select the nine takes. Each range ends one frame before the next marker.\n')
    notes.write('Select Rifle | placement to move the gun. The hand targets follow it. Ankle targets are under Floor. Move the Pole circles to steer each joint.\n')
    notes.write('The Asset Browser under Current File holds ten finger actions. Pose mode applies a pose to the selected bones.\n\n')
    for name,k in clips.items():notes.write('%4d  %4d    %s\n' % (k['start'],k['start']+len(k['times'])-1,name))
    if not test:
        bpy.ops.wm.save_as_mainfile(filepath=str(ctx['path']/'WW_Pilot.blend'))

if __name__=='__main__':
    args=sys.argv[sys.argv.index('--')+1:]
    drive(build(Path(args[0])),Path(args[1]),'test' in args)
