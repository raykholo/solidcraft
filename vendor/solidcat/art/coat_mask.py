"""Second, unfiltered render of the same drawing calls; never rewrites the colour atlas."""
import functools, importlib.util, sys, subprocess, re
from pathlib import Path
import xml.etree.ElementTree as ET
spec=importlib.util.spec_from_file_location('coat_image',Path(__file__).resolve().parents[1]/'scripts/coat-image.py'); image=importlib.util.module_from_spec(spec); spec.loader.exec_module(image)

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
 colours={art.FUR_TOP:1,art.FUR_BOT:1,art.FUR_FAR:1,art.LEG_TOP:1,art.LEG_BOT:1,art.STRIPE:2,art.WHITE:3,art.WHITE_FAR:3,art.EYE:6,art.PINK:8}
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
     if not 1<=part<=8 or reg not in boxes: continue
     x0,y0,x1,y1=boxes[reg]; u=round((x1-x)/max(1,x1-x0)*255); v=round((y-y0)/max(1,y1-y0)*255)
     dest=(((n//art.LAYOUT['columns'])*ch+y)*w+(n%art.LAYOUT['columns'])*cw+x)*4
     light=sum(a*b for a,b in zip(neutral_raw[p:p+3],(.2126,.7152,.0722)))
     reference=249.0 if part in (3,4) else 172.3
     shade=round(min(1,light/reference)*63)
     atlas[dest:dest+4]=bytes([part,reg | (shade << 2),u,v])
   print('mask',n,name,flush=True)
  image.write(Path(out)/'cat-mask.png',w,h,atlas)
 finally:
  for name,fn in originals.items(): setattr(art,name,fn)
