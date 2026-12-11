import sys, subprocess; sys.path.insert(0,".")
import hole
D=hole.load("depth.png"); h=hole.find_hole(D,4.0)
S=3.0/4.0
args=["magick","depth.png","-auto-level","-scale","300%","-colorspace","sRGB","-fill","none"]
args+=["-stroke","#ff2d2d","-strokewidth","1.5"]
for x0,y0,x1,y1 in h["segs"]:
    args+=["-draw",f"line {x0*S:.1f},{y0*S:.1f} {x1*S:.1f},{y1*S:.1f}"]
cx,cy,a,b,ang=h["ellipse"]
args+=["-stroke","#ffe030","-strokewidth","1","-draw",f"ellipse {cx*S:.1f},{cy*S:.1f} {a*S:.1f},{b*S:.1f} 0,360"]
args+=["-stroke","none","-fill","#ffe030","-pointsize","16","-annotate","+10+22","depth.png 320x200, 8 bit: red = found hole region, yellow = fitted ellipse",
       "-annotate","+10+44",f"centre ({cx:.1f},{cy:.1f}) axes {a:.1f} x {b:.1f} pt  texels {h['texels']}  plane tol {h['tol']:.1f} lvl  cv {h['cv']:.3f} lvl/pt","depth-found.png"]
subprocess.run(args,check=True)
