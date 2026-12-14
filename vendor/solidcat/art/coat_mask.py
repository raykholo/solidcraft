"""Second, unfiltered render of the same drawing calls; never rewrites the colour atlas."""
import functools, importlib.util, math, sys, subprocess, re
from pathlib import Path
import xml.etree.ElementTree as ET
spec=importlib.util.spec_from_file_location('coat_image',Path(__file__).resolve().parents[1]/'scripts/coat-image.py'); image=importlib.util.module_from_spec(spec); spec.loader.exec_module(image)

# Persian fur stands off the body and the tail in rounded tufts: the least and the added reach in atlas
# pixels, and the tuft length along the edge.
BODY_FLUFF, TAIL_FLUFF = (4.0, 3.5, 13.0), (7.5, 4.5, 15.0)

def fluff(art,mask,w,out):
    """Blue byte of an untouched texel (R = 0): 0 is far from the Persian's fur; otherwise the signed
    distance beyond its fluffy edge is 3 - B/32 px.  Leg lines stay; body and tail fur form one continuous outline."""
    cw,ch=art.LAYOUT['cell_px']; cols=art.LAYOUT['columns']
    reach=int(sum(TAIL_FLUFF[:2]))+3
    ring=sorted((math.hypot(i,j),i,j) for i in range(-reach,reach+1) for j in range(-reach,reach+1) if i or j)
    for n,(name,_) in enumerate(art.frame_list()):
        if name=='persian_head': continue
        ox,oy=n%cols*cw,n//cols*ch
        def label(x,y):
            if not (0<=x<cw and 0<=y<ch): return None
            q=((oy+y)*w+ox+x)*4
            # The body goes on beneath the legs: grow the fur from its whole outline.
            if mask[q]>15 or (not mask[q] and mask[q+1]&128): return 1
            return mask[q+1]&3 if mask[q] else None
        # Tufts are measured from each part's own corner, so they travel with it between frames.
        corner={}
        for y in range(ch):
            for x in range(cw):
                r=label(x,y)
                if r in (1,3):
                    a,b=corner.get(r,(x,y)); corner[r]=(min(a,x),min(b,y))
        found={}
        body_fur=set()
        for y in range(ch):
            for x in range(cw):
                r=label(x,y)
                if r not in (1,3): continue
                base,add,length=TAIL_FLUFF if r==3 else BODY_FLUFF
                s=(x-corner[r][0])+.8*(y-corner[r][1])
                # Alternate long and short tufts.
                size=base+add*(1. if (s//length)%3 else .6)*math.sin(math.pi*(s%length)/length)**.5
                size=min(size,159.5-y)   # the fur rests on the ground line
                for d,i,j in ring:
                    if d>size+3: break
                    xx,yy=x+i,y+j
                    t=((oy+yy)*w+ox+xx)*4
                    if 1<=xx<cw-1 and 1<=yy<ch-1 and not mask[t]:
                        e=d-size
                        if r==1: body_fur.add((xx,yy))
                        if e<found.get((xx,yy),(3,0))[0]: found[xx,yy]=(e,r)
        for (x,y),(e,region) in found.items():
            # The overlap travels with the torso, avoiding a stationary tail fringe
            # cutting through the expanding back at maximum weight.
            if (x,y) in body_fur: region=1
            # Store the continuous silhouette even beside a leg. The compositor
            # draws this fur behind leg ink, preserving the approved leg outline.
            q=((oy+y)*w+ox+x)*4
            mask[q+1],mask[q+2]=mask[q+1]&128|region,max(0,min(255,round((3-e)*32)))

# Outline of the legs once the chonk warp moves the body, in atlas pixels: the body's own weight.
LEG_RING = 2.2

def ring(art,mask,w):
    """Alpha byte of an untouched texel (R = 0): coverage of the leg outline around the painted legs."""
    cw,ch=art.LAYOUT['cell_px']; cols=art.LAYOUT['columns']
    around=[(i,j,min(1,LEG_RING+.5-math.hypot(i,j))) for i in range(-3,4) for j in range(-3,4) if 0<math.hypot(i,j)<LEG_RING+.5]
    for n,(name,_) in enumerate(art.frame_list()):
        if name=='persian_head': continue
        ox,oy=n%cols*cw,n//cols*ch
        for y in range(ch):
            for x in range(cw):
                q=((oy+y)*w+ox+x)*4
                if not mask[q] or mask[q+1]&3!=2: continue
                for i,j,cover in around:
                    if 0<=x+i<cw and 0<=y+j<ch:
                        d=((oy+y+j)*w+ox+x+i)*4
                        if not mask[d]: mask[d+3]=max(mask[d+3],round(cover*255))

def silhouette(root,path,cw,ch):
    """Cell pixels the body covers, legs and everything else taken away."""
    tree=ET.fromstring(ET.tostring(root))
    def prune(el,region):
        region=el.get('data-region',region)
        for child in list(el):
            tag=child.tag.split('}')[-1]
            if tag in ('defs','clipPath'): continue
            prune(child,region)
            if tag!='g' and region!='1': el.remove(child)
    prune(tree,None)
    path.write_bytes(ET.tostring(tree))
    return subprocess.check_output(['magick','-background','none',str(path),'-alpha','extract','-depth','8','gray:-'])

def render(art,out):
 scratch=Path(out)/'mask-frames'; scratch.mkdir(parents=True,exist_ok=True)
 originals={}
 # Inner groups override outer ones, so paws within legs retain their own part.
 for name,region in [('body',1),('head',0),('paw',2),('leg',2),('leg_path',2),('leg_free',2),('tail',3),('tail_free',3)]:
  original=getattr(art,name); originals[name]=original
  def wrap(fn,reg):
   @functools.wraps(fn)
   def call(svg,*a,**kw):
    start=len(svg.body); result=fn(svg,*a,**kw)
    content=svg.body[start:]; del svg.body[start:]
    svg.body.extend([f'<g data-region="{reg}">'+''.join(content)+'</g>']); return result
   return call
  setattr(art,name,wrap(original,region))
 cw,ch=art.LAYOUT['cell_px']; w,h=art.LAYOUT['size_px']; atlas=bytearray(w*h*4)
 colours={art.FUR_TOP:1,art.FUR_BOT:1,art.FUR_FAR:1,art.LEG_TOP:1,art.LEG_BOT:1,art.STRIPE:2,art.WHITE:3,art.WHITE_FAR:3,art.EYE:6,art.PERSIAN_EYE:6,art.PERSIAN_LOCK:1,art.PINK:8}
 try:
  for n,(name,i) in enumerate(art.frame_list()):
   svg=art.Svg(); svg.coat_mask=True; art.DRAW[name](svg,i); scale,pivot=art.SIZE[name]; root=ET.fromstring(svg.text(scale,pivot))
   # Render the underlying form without stripe ink. This supplies identical
   # shading to stripe and fur texels even at antialiased stripe edges.
   neutral=ET.fromstring(ET.tostring(root))
   for el in neutral.iter():
    for key in ('fill','stroke'):
     if el.get(key)==art.STRIPE: el.set(key,'none')
    if el.get('fill')=='#050000': el.set('fill','none')
   body=silhouette(root,scratch/f'{n}-body.svg',cw,ch)
   np=scratch/f'{n}-neutral.svg'; np.write_bytes(ET.tostring(neutral))
   neutral_raw=subprocess.check_output(['magick','-background','black',str(np),'-depth','8','rgb:-'])
   gradients={}
   for el in root.iter():
    if el.tag.endswith('linearGradient'):
     gradients['url(#'+el.get('id')+')']=1
   def visit(el,region=1):
    region=int(el.get('data-region',region))
    for key in ('fill','stroke'):
     value=el.get(key)
     if value and value!='none':
      part=5 if value=="#050000" else colours.get(value,gradients.get(value,0))
      if part==3 and region==2: part=4
      el.set(key,f'#{part:02x}{region:02x}00')
    if 'opacity' in el.attrib: el.set('opacity','1')
    for child in el: visit(child,region)
   visit(root); root.set('shape-rendering','crispEdges')
   sp=scratch/f'{n}.svg'; sp.write_bytes(ET.tostring(root))
   raw=subprocess.check_output(['magick','-background','black','+antialias',str(sp),'-depth','8','rgb:-'])
   boxes={}
   for y in range(ch):
    for x in range(cw):
     p=(y*cw+x)*3; part,reg=raw[p:p+2]
     if part:
      b=boxes.setdefault(reg,[x,y,x,y]); b[0]=min(b[0],x); b[1]=min(b[1],y); b[2]=max(b[2],x); b[3]=max(b[3],y)
   for y in range(ch):
    for x in range(cw):
     p=(y*cw+x)*3; part,reg=raw[p:p+2]
     # Under a leg, note that the body goes on beneath: part + 16, or green bit 7 where unpainted.
     under=body[y*cw+x]>127
     dest=(((n//art.LAYOUT['columns'])*ch+y)*w+(n%art.LAYOUT['columns'])*cw+x)*4
     if not 1<=part<=8 or reg not in boxes:
      if under: atlas[dest+1]=128
      continue
     x0,y0,x1,y1=boxes[reg]; u=round((x1-x)/max(1,x1-x0)*255); v=round((y-y0)/max(1,y1-y0)*255)
     light=sum(a*b for a,b in zip(neutral_raw[p:p+3],(.2126,.7152,.0722)))
     reference=249.0 if part in (3,4) else 172.3
     shade=round(min(1,light/reference)*63)
     atlas[dest:dest+4]=bytes([part+16*(reg==2 and under),reg | (shade << 2),u,v])
   print('mask',n,name,flush=True)
  fluff(art,atlas,w,Path(out))
  ring(art,atlas,w)
  image.write(Path(out)/'cat-mask.png',w,h,atlas)
 finally:
  for name,fn in originals.items(): setattr(art,name,fn)
