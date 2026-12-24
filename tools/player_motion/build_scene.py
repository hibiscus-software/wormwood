# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Blender 4.4, background mode. Pass the pilot3 folder after --."""
import sys
import json
from math import radians, pi
from pathlib import Path
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector

sys.path.insert(0,str(Path(__file__).parent))
from limits import H3, PALM, digit

C=Matrix.Rotation(pi/2,4,'X')
I=Matrix.Identity(4)
def turn(axis,d):
    return Matrix.Rotation(radians(d),4,axis)
def seq(order,v):
    a=I.copy()
    for axis,d in zip(order,v):
        a=a@turn(axis,d)
    return a
M=seq('ZYX',PALM)
limbs=(10,29,47,51)
digits=(*range(13,28),*range(32,47))
def local(n):
    x,y,z,w=n.get('rotation',(0,0,0,1))
    return Matrix.Translation(n.get('translation',(0,0,0)))@Quaternion((w,x,y,z)).to_matrix().to_4x4()
def empty(name,parent=None,size=.045):
    ob=bpy.data.objects.new(name,None)
    bpy.context.collection.objects.link(ob)
    ob.parent=parent
    ob.empty_display_size=size
    ob.show_in_front=True
    ob.empty_display_type='CIRCLE'
    ob.rotation_mode='QUATERNION'
    return ob
def limit(pb,rig,helper,bounds,order):
    con=pb.constraints.new('LIMIT_ROTATION')
    con.name='H3 | anatomical range'
    con.owner_space='CUSTOM'
    con.space_object=rig
    con.space_subtarget=helper
    con.euler_order=order
    for axis,pair in zip('xyz',bounds):
        setattr(con,'use_limit_'+axis,True)
        for attr,v in zip(('min_','max_'),pair):
            setattr(con,attr+axis,radians(v))
    con.use_transform_limit=True
    return con

def build(path):
    sc=bpy.context.scene
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc=bpy.context.scene
    sc.render.fps=30
    gltf=path/'base.gltf'
    g=json.loads(gltf.read_bytes())
    nodes=g['nodes']
    bpy.ops.import_scene.gltf(filepath=str(gltf),import_pack_images=True)
    rig=next(o for o in sc.objects if o.type=='ARMATURE')
    print('Armature',rig.name,rig.matrix_world,len(rig.data.bones),flush=True)
    rig.show_in_front=False
    rig.data.display_type='STICK'
    names=[n['name'] for n in nodes]
    ids=g['skins'][0]['joints']
    parent={k:j for j,n in enumerate(nodes) for k in n.get('children',[])}
    rest=list(map(local,nodes))
    world=[m.copy() for m in rest]
    for i,j in sorted(parent.items()):world[i]=world[j]@rest[i]
    ob={i:sc.objects.get(names[i]) for i in range(66,len(nodes))}
    root=empty('Rifle | placement',size=.08)
    ob[66].parent=root
    floor=empty('Floor | planted feet',size=.12)
    for o in (root,floor):o.empty_display_type='PLAIN_AXES'
    hair=sc.objects.get(names[8])
    basis={i:I.copy() for i in ids}
    for j in limbs:
        for i in (j,j+1):
            t=rest[i+1].translation
            basis[i]=Vector((0,1,0)).rotation_difference(t.normalized()).to_matrix().to_4x4()
    # The IK tails point to physical endpoints. Deform bones have anatomical
    # axes so the range stops can be exact even on the splayed tibiae.
    chain={j+1:basis[j+1] for j in limbs}
    for i in chain:
        basis[i]=I if i<40 else world[i].to_quaternion().inverted().to_matrix().to_4x4()
    for i in (12,31):basis[i]=M
    # Position rest frames explicitly. Blender's automatic tail heuristics vary
    # on mirrored chains. The inverse binds remain exactly the original rest.
    bpy.ops.object.select_all(action='DESELECT')
    bpy.context.view_layer.objects.active=rig
    rig.select_set(True)
    bpy.ops.object.mode_set(mode='EDIT')
    bones=rig.data.edit_bones
    for bone in bones:bone.use_connect=False
    helpers={}
    drivers={}
    for i in sorted(ids):
        bone=bones[names[i]]
        bone.parent=bones[names[parent[i]]] if parent[i] in ids else None
        bone.matrix=rig.matrix_world.inverted()@C@world[i]@basis[i]
        bone.length=rest[i+1].translation.length if i in (10,11,29,30,47,48,51,52) else (.019 if i in digits else .064)
        if i in chain:
            solver=bones.new('IK.'+names[i].split(':')[-1])
            solver.use_deform=False
            solver.parent=bone.parent
            solver.tail=(0,.02,0)
            solver.matrix=rig.matrix_world.inverted()@C@world[i]@chain[i]
            solver.length=rest[i+1].translation.length
            offset=bones.new('Result.'+names[i].split(':')[-1])
            offset.use_deform=False
            offset.parent=solver
            offset.tail=(0,.02,0)
            offset.matrix=bone.matrix
            offset.length=.03
            bone.length=.05
            drivers[i]=(solver.name,offset.name)
        if i in digits or i in (12,31,11,30,48,52,3,4,5,6,7):
            neutral=rest[i].copy()
            if i in digits:
                k=digit(i)
                if k!='thumb cone':neutral=M.copy() if 'knuckle' in k else I.copy()
            if i in (11,30):neutral=I.copy()
            if i in (48,52):neutral=rest[i]@basis[i]
            if i in (12,31):neutral=turn('X',-90)
            ref=bones.new('H3.'+names[i].split(':')[-1])
            ref.use_deform=False
            ref.parent=bone.parent
            ref.head=(0,0,0)
            ref.tail=(0,.02,0)
            ref.matrix=rig.matrix_world.inverted()@C@world[parent[i]]@neutral
            ref.tail+=bone.head-ref.head
            ref.head=bone.head
            ref.length=.02
            helpers[i]=ref.name
    bpy.ops.object.mode_set(mode='POSE')
    pb={i:rig.pose.bones[names[i]] for i in ids}
    for i,b in pb.items():
        b.matrix_basis=I
        b.rotation_mode='QUATERNION'
        b.ik_stretch=0
    for i,(solver,result) in drivers.items():
        rig.data.bones[result].hide=True
        src=rig.pose.bones[solver]
        src.ik_stretch=0
        follow=pb[i].constraints.new('COPY_ROTATION')
        follow.target=rig
        follow.subtarget=result
    for i,ref in helpers.items():
        rig.data.bones[ref].hide=True
        order='XYZ'
        if i in digits:
            k=digit(i)
            if k=='thumb cone':bounds=((-20,20),(-50,50),(-50,50))
            else:
                f,s,t=H3[k]
                bounds=(t,s,f)
                if 'knuckle' in k:order='XZY'
        elif i in (12,31):
            f,s,t=H3['wrist']
            bounds=(t,s,f)
        elif i in (11,30,48,52):
            f,s,t=H3['elbow' if i in (11,30) else 'knee']
            bounds=(t,s,(-f[1],0)) if i<40 else (f,s,t)
            order='XYZ'
        else:
            f,s,t=H3['spine' if i<=5 else 'head']
            bounds=(t,s,(-f[1],-f[0]))
        limit(pb[i],rig,ref,bounds,order)
    targets={}
    for j,tag in zip(limbs,('Wrist.L','Wrist.R','Ankle.R','Ankle.L')):
        target=empty(tag,ob[66] if j<40 else floor)
        target.empty_display_type='CUBE'
        target.empty_display_size=.028
        pole=empty('Pole.'+tag)
        targets[j]=(target,pole)
        ik=rig.pose.bones[drivers[j+1][0]].constraints.new('IK')
        ik.name='Two bone | '+tag
        ik.target=target
        ik.pole_target=pole
        ik.chain_count=2
        ik.use_stretch=False
        ik.iterations=120
        look=pb[j+2].constraints.new('COPY_ROTATION')
        look.target=target
        pb[j+2].constraints.move(len(pb[j+2].constraints)-1,0)
    bpy.ops.object.mode_set(mode='OBJECT')
    bpy.context.view_layer.update()
    for i,x in [(8,hair),(76,ob[76]),(77,ob[77]),(78,ob[78]),(106,ob[106])]:
        if x is None:continue
        x.parent=rig
        x.parent_type='BONE'
        x.parent_bone=names[parent[i]]
        x.matrix_parent_inverse=I
        x.matrix_world=C@world[i]@C.inverted()
    bpy.context.view_layer.update()
    def delta(i,m):
        return basis[i].inverted()@rest[i].inverted()@m@basis[i]
    library=json.loads((path/'hand_poses.json').read_bytes())
    rig.animation_data_create()
    for name,angles in library['poses'].items():
        act=bpy.data.actions.new(name)
        rig.animation_data.action=act
        for key,(flex,side,twist) in angles.items():
            i=names.index(key)
            kind=digit(i)
            if kind=='thumb cone':m=rest[i]@seq('ZYX',(flex,side,twist if i==13 else -twist))
            elif 'knuckle' in kind:m=M@seq('YZX',(side,flex,twist))
            else:m=seq('ZYX',(flex,side,twist))
            pb[i].rotation_quaternion=delta(i,m).to_quaternion()
            pb[i].keyframe_insert('rotation_quaternion',frame=1)
        act.use_fake_user=True
        act.asset_mark()
        rig.animation_data.action=None
    for b in pb.values():b.matrix_basis=I
    sc.tool_settings.use_keyframe_insert_auto=False
    bpy.context.preferences.filepaths.save_version=0
    return locals()

if __name__=='__main__':
    path=Path(sys.argv[-1]).resolve()
    context=build(path)
    bpy.ops.wm.save_as_mainfile(filepath=str(path/'WW_Pilot.blend'))
