# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Full-rate garment intersection samples. Run from check.py or independently."""
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from surfaces import *

def sample(args):
    out,name=args
    s=Scene(out/'WW_Pilot.gltf')
    probe=Probe(s)
    times=s.get(s.clips[name]['samplers'][0]['input']).ravel()
    rows=[]
    for t in times:
        row=probe.cloth(fk(s.sample(name,float(t))))
        rows.append({'time':float(t),**row})
    print(name,{k:round(max(q[k] for q in rows),2) for k in rows[0]},flush=True)
    write(out/'qa'/('cloth_'+name+'.json'),rows)

def cloth(out,clips=NAMES):
    (out/'qa').mkdir(parents=True,exist_ok=True)
    with ProcessPoolExecutor(max_workers=5) as pool:
        list(pool.map(sample,[(out,n)for n in clips]))

if __name__=='__main__':
    clock=time.perf_counter()
    cloth(Path(sys.argv[1]),sys.argv[2:] or NAMES)
    print(time.perf_counter()-clock)

