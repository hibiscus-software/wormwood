# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Build the nine-take review folder with Python 3.12 and Blender 4.4.3.

Install numpy, scipy, libigl, Pillow, moderngl, glcontext and imageio-ffmpeg.
Use an NVIDIA GPU with OpenGL 4.3 and h264_nvenc for the review pass.
Run with --help for inputs. Keep hand-edited copies outside the build folder.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for label,description in (
        ('pilot','Extracted round two pilot2 directory'),
        ('actor','R4 EarFit GLB'),
        ('rifle','Folder with all five BRN archives'),
        ('out','New pilot3 directory for the build'),
        ('blender','Path to Blender 4.4.3')):
        parser.add_argument(label,type=Path,help=description)
    args=parser.parse_args()
    tools=Path(__file__).resolve().parent
    out=args.out.resolve()
    out.mkdir(parents=True,exist_ok=True)
    times={}
    def launch(script,*params):
        start=time.perf_counter()
        path=tools/(script+'.py')
        command=[sys.executable,path]
        if script=='bake':
            command=[args.blender,'-b','--factory-startup','-t','6','--python-exit-code','1','-P',path,'--']
        subprocess.run(command+list(params),check=True)
        times[script]=round(time.perf_counter()-start,2)
    with tempfile.TemporaryDirectory() as work:
        launch('assemble',args.pilot,args.actor,args.rifle,out)
        launch('handling',args.pilot,out,work)
        launch('bake',out,work)
        launch('export',args.pilot,out,work)
        launch('check',args.pilot,out)
        launch('review',out)
        launch('review_page',out)
    print(json.dumps(times,indent=2))

if __name__=='__main__':
    main()
