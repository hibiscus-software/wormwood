# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""H3 degrees. Each pair is [minimum, maximum] measured about anatomical axes."""
H3 = {
    'knuckle': ((-20,90),(-20,20),(-5,5)),
    'outer knuckle': ((-20,90),(-25,25),(-5,5)),
    'middle': ((0,110),(-5,5),(-5,5)),
    'end': ((-5,80),(-5,5),(-5,5)),
    'thumb cone': ((0,50),(-20,20)),
    'thumb middle': ((-10,60),(-10,10),(-5,5)),
    'thumb end': ((-15,80),(-5,5),(-5,5)),
    'wrist': ((-70,75),(-35,20),(0,0)),
    'elbow': ((0,145),(0,0),(-85,85)),
    'arm': ((-50,180),(-90,90)),
    'clavicle': ((0,25),),
    'head': ((-60,50),(-40,40),(-75,75)),
    'spine': ((-25,60),(-30,30),(-40,40)),
    'hip': ((-20,120),(-25,45),(-40,40)),
    'knee': ((0,150),(0,0),(0,0)),
    'ankle': ((-20,50),(-20,20)),
    'distal fraction': ((.5,1),)
}
# MCP frame from the straight palm in round two, intrinsic ZYX.
PALM=(-2.2900,1.9030,-9.3040)
def digit(i):
    j=i-(13 if i<28 else 32)
    if j<3:return ('thumb cone','thumb middle','thumb end')[j]
    return ('outer knuckle' if j in (3,12) else 'knuckle','middle','end')[j%3]

