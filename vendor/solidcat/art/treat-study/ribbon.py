"""Ribbon mock-up: the app screenshot's top area with a new "Cat" group spliced in (title bar, tab row, and ribbon bands each shifted so nothing is cut)."""
import numpy as np, subprocess, os
REPO=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
HERE=os.environ.get("OUTDIR","/var/tmp/fleet/solidcraft-upstream/work/catart/v9-treat"); ICONS=REPO+"/src/icons"
CANVAS=os.environ.get("CANVAS","/var/tmp/fleet/solidcraft-upstream/work/catart/canvas-day.png")
FONT="/usr/share/fonts/open-sans/OpenSans-Regular.ttf"
def sh(*a): return subprocess.run(list(a),capture_output=True,check=True)
d=sh("magick",CANVAS,"-depth","8","rgb:-").stdout
a=np.frombuffer(d,np.uint8).reshape(800,1280,3).copy()
H=165
def tw(t,pt=12):
    return int(sh("magick","-background","none","-font",FONT,"-density","72","-pointsize",str(pt),f"label:{t}","-trim","-format","%w","info:").stdout)
items=[("treat","Give a treat"),("food-bowl","Fill the food bowl"),("shoo","Shoo"),("call","Call the cat"),("cat-settings","Cat settings")]
wid=[max(56,tw(t)+14) for _,t in items]
Wg=5+sum(wid)+3          # new group width incl. its right divider column
print("button widths",wid,"group",Wg)
out=np.zeros((H,1280+Wg,3),np.uint8)
def band(y0,y1,sp):
    out[y0:y1,:sp]=a[y0:y1,:sp]
    out[y0:y1,sp+Wg:]=a[y0:y1,sp:1280]
band(0,40,560); band(40,76,1105); band(76,H,1140)
tile=a[0:40,520:860]
out[0:40,560:560+Wg]=np.tile(tile,(1,(Wg//tile.shape[1])+2,1))[:,:Wg]
out[40:76,1105:1105+Wg]=a[40:76,1000:1001]
out[76:H,1140:1140+Wg]=a[76:H,1133:1134]
tile2=a[159:H,300:900]; out[159:H,1140:1140+Wg]=np.tile(tile2,(1,(Wg//tile2.shape[1])+2,1))[:,:Wg]
# dividers
div=(208,212,220)
out[78:151,1139+Wg]=div
# icons
x=1140+5; centers=[]
tmp=HERE+"/ic"
os.makedirs(tmp,exist_ok=True)
png=lambda n: f"{tmp}/{n}-30.png"
for (n,_),w in zip(items,wid):
    sh("magick","-background","none","-density","90",f"{ICONS}/{n}.svg","-resize","30x30",png(n))
    ic=np.frombuffer(sh("magick",png(n),"-depth","8","rgba:-").stdout,np.uint8).reshape(30,30,4).astype(float)
    cx=x+w//2; left=cx-15; top=76
    al=ic[...,3:4]/255.0
    reg=out[top:top+30,left:left+30].astype(float)
    out[top:top+30,left:left+30]=np.clip(ic[...,:3]*al+reg*(1-al)+.5,0,255).astype(np.uint8)
    centers.append(cx); x+=w
open(HERE+"/work/ribbon-base.raw","wb").write(out.tobytes())
sh("magick","-size",f"{out.shape[1]}x{H}","-depth","8","rgb:-",HERE+"/work/ribbon-base.png") if False else None
subprocess.run(["magick","-size",f"{out.shape[1]}x{H}","-depth","8","rgb:"+HERE+"/work/ribbon-base.raw",HERE+"/work/ribbon-base.png"],check=True)
args=["magick",HERE+"/work/ribbon-base.png","-font",FONT,"-density","72","-pointsize","12","-fill","#463a2e"]
for (n,t),cx in zip(items,centers):
    w=tw(t); args+=["-annotate",f"+{cx-w//2}+118",t]
# group label "Cat" with chevron, centred in the group like "Create"
gx0=1140; gx1=1139+Wg; gc=(gx0+gx1)//2
args+=["-fill","#717782","-pointsize","11","-annotate",f"+{gc-12}+149","Cat"]
cxv=gc+8
args+=["-fill","none","-stroke","#717782","-strokewidth","1","-draw",f"polyline {cxv},144 {cxv+2.5},146.5 {cxv+5},144"]
# mock-up label in the title bar filler
args+=["-stroke","none","-fill","#ffffff30","-draw",f"roundrectangle {560+Wg//2-30},9 {560+Wg//2+30},27 9,9","-fill","#e8eaee","-pointsize","11","-annotate",f"+{560+Wg//2-22}+22","mock-up"]
args.append(HERE+"/ribbon-mockup.png")
subprocess.run(args,check=True)
print(sh("magick","identify",HERE+"/ribbon-mockup.png").stdout.decode())
