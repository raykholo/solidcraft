"""Synthesize the host's depth texture for canvas-day.png (analytic; orthographic isometric-ish camera).
320x200 (1 texel = 4 px), 8 bit, 0 = no model, 1..255 = view distance normalised to the model's nearest..farthest."""
import subprocess, numpy as np, math, sys
CV="/var/tmp/fleet/solidcraft-upstream/work/catart/canvas-day.png"
raw=subprocess.run(["magick",CV,"-depth","8","rgb:-"],capture_output=True).stdout
img=np.frombuffer(raw,np.uint8).reshape(800,1280,3).astype(int)
r,g,b=img[...,0],img[...,1],img[...,2]
ys,xs=np.mgrid[0:800,0:1280]
box=(xs>430)&(xs<1110)&(ys>205)&(ys<700)
warm=((r-b)>=8)&(r>150)
raw0=(box&~warm)
open("m0.raw","wb").write((raw0*255).astype(np.uint8).tobytes())
subprocess.run(["magick","-size","1280x800","-depth","8","gray:m0.raw","-morphology","Open","Disk:3","-morphology","Close","Disk:3","-depth","8","gray:m1.raw"],check=True)
model=np.frombuffer(open("m1.raw","rb").read(),np.uint8).reshape(800,1280)>127
inh0=((xs-768.03)/78.42)**2+((ys-404.87)/45.32)**2<=1.0
model=model|inh0
top=model&(b-r>14)&(r>170)&(r<226)
# hole (measured from the screenshot's dark outline, see report): centre, semi-axes in px
CX,CY,A,B=768.03,404.87,78.42,45.32
cphi=B/A; sphi=math.sqrt(1-cphi**2); tphi=sphi/cphi
inh=((xs-CX)/A)**2+((ys-CY)/B)**2<=1.0
# front edge of the top face per column: two straight edges fitted to the lowest lavender pixel per column
tf=top&~inh
low=np.array([ (np.where(tf[:,x])[0].max() if tf[:,x].any() else -1) for x in range(1280)],float)
def fitline(x0,x1):
    xx=np.arange(x0,x1).astype(float); yy=low[x0:x1]; m=yy>0
    for _ in range(4):
        co=np.polyfit(xx[m],yy[m],1); m=(yy>0)&(np.abs(yy-np.polyval(co,xx))<5)
    return co
cl=fitline(490,800); cr=fitline(900,1050)
xi=np.arange(1280)
xb=(cl[1]-cr[1])/(cr[0]-cl[0])            # where the two edges meet (the near corner)
edge=np.where(xi<xb,np.polyval(cl,xi),np.polyval(cr,xi))
print("front edges",cl,cr,"corner x",xb)
D=np.zeros((800,1280))
Y0=500.0
plane=-(ys-Y0)*tphi
# top face + hole
Dn=plane.copy()
s=(ys-CY)/cphi+np.sqrt(np.maximum(A*A-(xs-CX)**2,0))
Dh=Dn+np.minimum(s/sphi, 129.0/cphi)      # through hole, 129 px of material
istop=model&(ys<=edge[xs]+1.5)
D=np.where(istop&inh,Dh,np.where(istop,Dn,0.0))
# side faces: below the front edge of the top face
side=model&~istop
dy=np.maximum(ys-edge[xs],0)
Ds=plane+dy*(tphi+1/tphi)
D=np.where(side,Ds,D)
valid=D!=0
# point-sample the texel centres
import os
TEX=int(os.environ.get('TEX','4')); BITS=int(os.environ.get('BITS','8')); OUT=os.environ.get('OUT','depth.png')
tx=np.arange(1280//TEX)*TEX+TEX//2; ty=np.arange(800//TEX)*TEX+TEX//2
Ds=D[np.ix_(ty,tx)]; Vs=valid[np.ix_(ty,tx)]
lo,hi=Ds[Vs].min(),Ds[Vs].max()
nl=2**BITS-1
q=1+np.round((nl-1)*(Ds-lo)/(hi-lo))
lv=np.where(Vs,np.round(q*255.0/nl) if BITS<8 else q,0).astype(np.uint8)
open("depth.raw","wb").write(lv.tobytes())
subprocess.run(["magick","-size",f"{1280//TEX}x{800//TEX}","-depth","8","gray:depth.raw",OUT],check=True)
print("range px",hi-lo,"px per level",(hi-lo)/254,"model texels",int(Vs.sum()))
