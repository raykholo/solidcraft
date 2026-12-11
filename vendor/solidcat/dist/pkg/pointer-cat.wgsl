const CELL=vec2<f32>(255.0,165.0);
const GROUND=104.0;
const COLS=8u;
const WALK=vec3<f32>(0.0,16.0,32.0);
const WALK_SPEED=63.636;
const WALK_STRIDE=31.8180;
const RUN=vec3<f32>(16.0,8.0,42.0);
const RUN_SPEED=227.273;
const RUN_STRIDE=43.2901;
const STALK=vec3<f32>(24.0,8.0,21.0);
const STALK_SPEED=36.364;
const STALK_STRIDE=13.8530;
const POUNCE=vec3<f32>(32.0,12.0,10.0);
const SIT=vec3<f32>(44.0,12.0,4.0);
const LOAF=vec3<f32>(56.0,11.0,3.0);
const GROOM=vec3<f32>(67.0,9.0,5.0);
const STRETCH=vec3<f32>(76.0,8.0,5.0);
const NAP=vec3<f32>(84.0,9.0,4.0);
const POUNCE_PUSH=vec3<f32>(93.0,1.0,10.0);
const SIDE=vec3<f32>(94.0,16.0,32.0);
const SIDE_SPEED=63.636;
const SIDE_STRIDE=31.8180;
const CORNER=vec3<f32>(110.0,4.0,4.0);
const RIDE_NOTICE=vec3<f32>(114.0,2.0,4.0);
const RIDE_HOP=vec3<f32>(116.0,4.0,10.0);
const RIDE_DANGLE=vec3<f32>(120.0,4.0,6.0);
const RIDE_RELEASE=vec3<f32>(124.0,1.0,6.0);
const RIDE_TWIST=vec3<f32>(125.0,6.0,12.0);
const RIDE_LAND=vec3<f32>(131.0,3.0,8.0);
const RIDE_SHAKE=vec3<f32>(134.0,6.0,12.0);
const PEER=vec3<f32>(140.0,3.0,4.0);
const DUCK=vec3<f32>(143.0,5.0,10.0);
const TAIL_UP=vec3<f32>(148.0,4.0,6.0);
const PEEK=vec3<f32>(152.0,5.0,4.0);
const BAT=vec3<f32>(157.0,4.0,8.0);
const WATCH=vec3<f32>(161.0,3.0,3.0);
const FLICK=vec3<f32>(164.0,3.0,6.0);
const EAT=vec3<f32>(167.0,3.0,4.0);
const HAPPY=vec3<f32>(170.0,2.0,2.0);
const LOOKUP=vec3<f32>(172.0,3.0,3.0);
const TREAT=vec3<f32>(175.0,3.0,4.0);
const BOWL=vec3<f32>(178.0,3.0,1.0);
const NOOK=vec3<f32>(181.0,3.0,3.0);
const TBAT=vec3<f32>(184.0,4.0,8.0);
const TOY=vec3<f32>(188.0,2.0,1.0);
const LOOK_UP=vec3<f32>(190.0,4.0,2.0);
fn cat_occupied_count()->u32{return min(sc.edge_count,16u);}
fn cat_occupied(j:u32)->vec4<f32>{return sc_edge(j).rect;}
fn floor_obstacle(x:f32,next:f32)->vec4<f32>{
let half=cat_size().x*0.5+8.0;
let paws=cat_y()+GROUND*clamp(sc.settings.x,0.25,1.5);
var hit=vec4<f32>(0.0);var near=1.0e9;
for(var j=0u;j<cat_occupied_count();j++){
let e=sc_edge(j);let r=cat_occupied(j);
if(e.kind>3u || r.z<=0.0 || r.w<=0.0 || paws<=r.y+1.0 || r.y+r.w<=cat_y()){continue;}
if(max(x,next)+half<=r.x || min(x,next)-half>=r.x+r.z){continue;}
let d=abs(x-clamp(x,r.x-half,r.x+r.z+half));
if(d<near){near=d;hit=r;}
}
return hit;
}
fn view_pt()->vec2<f32>{return max(sc.size / max(sc.scale,0.01),vec2<f32>(1.0));}
fn cat_size()->vec2<f32>{return vec2<f32>(170.0,110.0)*clamp(sc.settings.x,0.25,1.5);}
fn cat_y()->f32{var bottom=view_pt().y;
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
if(r.x+r.z>view_pt().x-cat_size().x-16.0 && r.y>view_pt().y*0.5){bottom=min(bottom,r.y);}
}
return max(0.0,bottom-GROUND*clamp(sc.settings.x,0.25,1.5));}
fn free_at(x:f32)->bool{
let s=cat_size();let v=view_pt();let y=cat_y();
if(x-s.x*0.5<0.0 || x+s.x*0.5>v.x || s.y+8.0>v.y){return false;}
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
let paws=y+GROUND*clamp(sc.settings.x,0.25,1.5);
if(x+s.x*0.5>r.x-8.0 && x-s.x*0.5<r.x+r.z+8.0 && paws>r.y+1.0 && y<r.y+r.w+8.0){return false;}
}
return true;
}
fn free_spot(beside:bool)->f32{
let half=cat_size().x*0.5;
let y=cat_y();let sy=GROUND*clamp(sc.settings.x,0.25,1.5);
if(free_at(view_pt().x-half-8.0)){return view_pt().x-half-8.0;}
if(beside){
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
if(r.y<y+sy && r.y+r.w>y){
let left=r.x-8.0-half;let right=r.x+r.z+8.0+half;
if(free_at(left)){return left;}
if(free_at(right)){return right;}
}
}
}
if(free_at(view_pt().x*0.5)){return view_pt().x*0.5;}
if(free_at(half)){return half;}
if(free_at(view_pt().x-half)){return view_pt().x-half;}
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
let left=r.x-8.0-half;let right=r.x+r.z+8.0+half;
if(free_at(left)){return left;}
if(free_at(right)){return right;}
}
return -1.0;
}
fn cell(n:u32)->vec4<f32>{
return vec4<f32>(vec2<f32>(f32(n % COLS),f32(n / COLS))*CELL,CELL);
}
fn behaviour(bit:u32)->bool{return(u32(clamp(sc_value(14u),0.0,63.0))& bit)!=0u;}
fn night_nap()->bool{return behaviour(16u)&&(sc_value(13u)>=22.0 || sc_value(13u)<6.0);}
const A_CLIMB=1.0;
const A_RIDE=2.0;
const A_HOLE=3.0;
const A_IDLE=4.0;
const CELL_PT=vec2<f32>(170.0,110.0);
const PI=3.14159265;
const GRID_W=16u;
const FLAG_RIDE=1.0;
const FLAG_IDLE=2.0;
const IDLE_AFTER=300.0;
const IDLE_SPIN=20.0;
struct Act{
a:vec4<f32>,
p:vec4<f32>,
e:vec4<f32>,
g:vec4<f32>,
h:vec4<f32>,
q:vec4<f32>,
m:vec4<f32>,
}
fn act_load(prev:bool)->Act{
var r:Act;
if(prev){
r.a=textureLoad(sc_state_prev,vec2<i32>(4,0),0);r.p=textureLoad(sc_state_prev,vec2<i32>(5,0),0);
r.e=textureLoad(sc_state_prev,vec2<i32>(6,0),0);r.g=textureLoad(sc_state_prev,vec2<i32>(7,0),0);
r.h=textureLoad(sc_state_prev,vec2<i32>(8,0),0);r.q=textureLoad(sc_state_prev,vec2<i32>(9,0),0);
r.m=textureLoad(sc_state_prev,vec2<i32>(10,0),0);
}else{
r.a=textureLoad(sc_state,vec2<i32>(4,0),0);r.p=textureLoad(sc_state,vec2<i32>(5,0),0);
r.e=textureLoad(sc_state,vec2<i32>(6,0),0);r.g=textureLoad(sc_state,vec2<i32>(7,0),0);
r.h=textureLoad(sc_state,vec2<i32>(8,0),0);r.q=textureLoad(sc_state,vec2<i32>(9,0),0);
r.m=textureLoad(sc_state,vec2<i32>(10,0),0);
}
return r;
}
fn act_zero()->Act{
var r:Act;
r.a=vec4<f32>(0.0);r.p=vec4<f32>(0.0);r.e=vec4<f32>(0.0);r.g=vec4<f32>(0.0);
r.h=vec4<f32>(0.0);r.q=vec4<f32>(0.0);r.m=vec4<f32>(0.0);
return r;
}
fn split(v:f32)->vec2<f32>{
let hi=select(floor(v),floor(v*0.5)*2.0,abs(v)>=2048.0);
return vec2<f32>(hi,(v-hi)*64.0);
}
fn act_pos(r:Act)->vec2<f32>{return vec2<f32>(r.p.x+r.p.z/64.0,r.p.y+r.p.w/64.0);}
fn act_at(r:Act,x:f32,y:f32)->Act{
var o=r;let sx=split(x);let sy=split(y);
o.p=vec4<f32>(sx.x,sy.x,sx.y,sy.y);
return o;
}
fn act_ph(r:Act,ph:f32)->Act{var o=r;o.a.y=ph;o.a.z=0.0;return o;}
fn act_end(r:Act,code:f32)->Act{var o=r;o.a=vec4<f32>(0.0,0.0,0.0,r.a.w);o.m.w=code;return o;}
fn cat_k()->f32{return cat_size().x/170.0;}
fn floor_y()->f32{return cat_y()+GROUND*cat_k();}
fn depth_ok()->bool{let d=textureDimensions(sc_depth);return d.x>1u && d.y>1u;}
struct Draw{
cell:f32,
aw:vec2<f32>,
ac:vec2<f32>,
rot:f32,
stretch:f32,
fx:f32,
fy:f32,
kk:f32,
show:bool,
occl:bool,
pp:vec2<f32>,
fade:f32,
}
fn draw_new(cell:f32,aw:vec2<f32>,ac:vec2<f32>,fx:f32,kk:f32)->Draw{
return Draw(cell,aw,ac,0.0,1.0,fx,1.0,kk,true,false,vec2<f32>(0.0),1.0);
}
fn draw_stand(cell:f32,x:f32,gy:f32,face:f32)->Draw{
return draw_new(cell,vec2<f32>(x,gy),vec2<f32>(85.0,GROUND),face,cat_k());
}
fn draw_hidden()->Draw{
var d=draw_new(0.0,vec2<f32>(0.0),vec2<f32>(85.0,GROUND),1.0,cat_k());d.show=false;return d;
}
fn draw_box(d:Draw)->vec4<f32>{
let k=d.kk;
if(d.rot==0.0 && d.stretch==1.0){
let left=d.aw.x-select(CELL_PT.x-d.ac.x,d.ac.x,d.fx>0.0)*k;
let top=d.aw.y-select(CELL_PT.y-d.ac.y,d.ac.y,d.fy>0.0)*k;
return vec4<f32>(left,top,CELL_PT.x*k,CELL_PT.y*k);
}
let r=length(vec2<f32>(max(d.ac.x,CELL_PT.x-d.ac.x),max(d.ac.y,CELL_PT.y-d.ac.y)))*k*1.2;
let side=min(2.0*r,256.0);
return vec4<f32>(d.aw.x-side*0.5,d.aw.y-side*0.5,side,side);
}
fn draw_sample(d:Draw,uv:vec2<f32>)->vec4<f32>{
let box=draw_box(d);
let l=(box.xy+uv*box.zw-d.aw)/d.kk;
let c=cos(d.rot);let s=sin(d.rot);
let r=vec2<f32>(c*l.x+s*l.y,-s*l.x+c*l.y);
let q=(d.ac+vec2<f32>(d.fx*r.x,d.fy*r.y/d.stretch))/CELL_PT;
if(q.x<0.0 || q.y<0.0 || q.x>1.0 || q.y>1.0){return vec4<f32>(0.0);}
return sc_atlas_sample(cell(u32(d.cell)),q);
}
const EDGE_NONE=vec4<f32>(0.0);
fn edge_find(r:vec4<f32>)->vec4<f32>{
var best=EDGE_NONE;var bd=16.0;
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);
let d=dot(abs(e.rect-r),vec4<f32>(1.0));
if(e.kind<=2u && d<bd){bd=d;best=e.rect;}
}
return best;
}
fn edge_gizmo()->vec4<f32>{
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);
if(e.kind==3u && e.rect.z>8.0 && e.rect.w>8.0){return e.rect;}
}
return EDGE_NONE;
}
const R_GRAV=1300.0;
const R_DAMP=0.9;
const R_KSPRING=700.0;
const R_DSPRING=13.0;
const R_BODY_D=23.826;
const R_BODY_DX=-1.65;
const R_COM_L=26.826;
const R_S_MIN=-5.3652;
const R_S_MAX=13.413;
const R_THETA_MAX=1.2;
const R_STRETCH_MAX=1.2;
const R_A_BREAK=9000.0;
const R_V_TAU=0.04;
const R_FEET_DY=25.08;
const R_STAND_H=17.49;
const R_HALF_W=30.0;
const R_TAU_REACT=0.10;
const R_TAU_END=0.42;
const R_TAU_LAND=0.46;
const R_TUMBLE=1.5;
const R_T_NOTICE=0.7;
const R_T_PUSH=0.08;
const R_T_FLY=0.38;
const R_T_CATCH=0.18;
const R_T_LAND=0.30;
const R_T_SHAKE=0.90;
const R_REACH_X=150.0;
const R_REACH_UP=125.0;
const R_HOLD_MAX=20.0;
const R_H_SUB=0.0083333;
const R_MAX_SUB=12;
struct RideS{
ph:f32,t:f32,x:f32,y:f32,vx:f32,vy:f32,a:f32,w:f32,s:f32,sv:f32,
ppx:f32,ppy:f32,pvx:f32,pvy:f32,face:f32,
}
fn ride_scale()->f32{return cat_k()/0.66;}
fn wrap_pi(a:f32)->f32{return a-2.0*PI*floor((a+PI)/(2.0*PI));}
fn ride_unpack(ac:Act)->RideS{
let p=act_pos(ac);let pp=vec2<f32>(ac.q.x+ac.q.z/64.0,ac.q.y+ac.q.w/64.0);
return RideS(ac.a.y,ac.a.z,p.x,p.y,ac.g.x,ac.g.y,ac.g.z,ac.g.w,ac.h.x,ac.h.y,pp.x,pp.y,ac.h.z,ac.h.w,ac.a.w);
}
fn ride_pack(ac:Act,r:RideS)->Act{
var o=act_at(ac,r.x,r.y);
let sp=split(r.ppx);let sq=split(r.ppy);
o.a=vec4<f32>(A_RIDE,r.ph,r.t,r.face);
o.g=vec4<f32>(r.vx,r.vy,r.a,r.w);
o.h=vec4<f32>(r.s,r.sv,r.pvx,r.pvy);
o.q=vec4<f32>(sp.x,sq.x,sp.y,sq.y);
return o;
}
fn ride_start(ac:Act,x:f32,pt:vec2<f32>,face:f32)->Act{
let rs=ride_scale();
return ride_pack(ac,RideS(1.0,0.0,x/rs,floor_y()/rs,0.0,0.0,0.0,0.0,0.0,0.0,pt.x,pt.y,0.0,0.0,face));
}
fn body_centre(ph:f32,x:f32,y:f32,th:f32,s:f32)->vec2<f32>{
if(ph==3.0){
let d=R_BODY_D+s;
return vec2<f32>(x+R_BODY_DX*cos(th)+d*sin(th),y-R_BODY_DX*sin(th)+d*cos(th));
}
return vec2<f32>(x,y);
}
fn twist_frame(t:f32)->f32{
let p=clamp((t-R_TAU_REACT)/(R_TAU_END-R_TAU_REACT),0.0,1.0);
if(p>=1.0){return 5.0;}
return floor(p*5.0);
}
fn ride_step(r0:RideS,pt:vec2<f32>,dt:f32,vw:vec4<f32>,busy:bool)->RideS{
var r=r0;
if(dt<0.0005){return r;}
let k=1.0-exp(-dt/R_V_TAU);
let nvx=r.pvx+((pt.x-r.ppx)/dt-r.pvx)*k;let nvy=r.pvy+((pt.y-r.ppy)/dt-r.pvy)*k;
let ax=(nvx-r.pvx)/dt;let ay=(nvy-r.pvy)/dt;
r.pvx=nvx;r.pvy=nvy;r.ppx=pt.x;r.ppy=pt.y;
let n=clamp(i32(ceil(dt/R_H_SUB)),1,R_MAX_SUB);
let h=dt/f32(n);
let xmin=vw.x;let xmax=vw.y;let floor_u=vw.z;let top=vw.w;
for(var i=0;i<n;i++){
if(r.ph==1.0){
r.t+=h;
if(busy || abs(pt.x-r.x)>R_REACH_X || pt.y<floor_u-R_REACH_UP){r.ph=0.0;r.t=0.0;}
else if(r.t>=R_T_NOTICE){r.ph=2.0;r.t=0.0;r.y=floor_u-(GROUND-65.01);}
}else if(r.ph==2.0){
r.t+=h;
if(r.t>=R_T_PUSH){
let rem=R_T_PUSH+R_T_FLY-r.t;
let tx=pt.x+R_BODY_DX;let ty=pt.y+5.0+R_BODY_D;
if(rem<=h){r.x=tx;r.y=ty;}
else{
r.vx=(tx-r.x)/rem;
r.vy=(ty-r.y-0.5*R_GRAV*rem*rem)/rem;
r.x+=r.vx*h;r.y+=r.vy*h+0.5*R_GRAV*h*h;r.vy+=R_GRAV*h;
}
}
if(r.t>=R_T_PUSH+R_T_FLY){
r.ph=3.0;r.t=0.0;r.x=pt.x;r.y=pt.y+5.0;
r.a=0.0;r.w=0.0;r.s=0.0;r.sv=0.35*r.vy;r.vx=0.0;r.vy=0.0;
}
}else if(r.ph==3.0){
r.t+=h;
r.x=pt.x;r.y=pt.y+5.0;
let len=R_COM_L+r.s;
let thdd=(-ax*cos(r.a)-(R_GRAV-ay)*sin(r.a)-2.0*r.sv*r.w)/len-R_DAMP*r.w;
let sdd=len*r.w*r.w-ax*sin(r.a)+(R_GRAV-ay)*cos(r.a)-R_KSPRING*r.s-R_DSPRING*r.sv;
r.w+=thdd*h;r.a+=r.w*h;r.sv+=sdd*h;r.s+=r.sv*h;
if(abs(r.a)>R_THETA_MAX){r.a=sign(r.a)*R_THETA_MAX;r.w=0.0;}
if(r.s>R_S_MAX){r.s=R_S_MAX;r.sv=min(r.sv,0.0);}
if(r.s<R_S_MIN){r.s=R_S_MIN;r.sv=max(r.sv,0.0);}
let c=body_centre(3.0,r.x,r.y,r.a,r.s);
if(length(vec2<f32>(ax,ay))>R_A_BREAK || busy || r.t>R_HOLD_MAX || c.y+R_FEET_DY>=floor_u){
let l2=R_COM_L+r.s;
r.vx=r.pvx+l2*r.w*cos(r.a)+r.sv*sin(r.a);
r.vy=r.pvy-l2*r.w*sin(r.a)+r.sv*cos(r.a);
r.x=c.x;r.y=c.y;
r.a=wrap_pi(r.face*(-0.5*PI)-r.a);
r.w=-R_TUMBLE*r.w;
r.s=0.0;r.sv=0.0;r.ph=4.0;r.t=0.0;
}
}else if(r.ph==4.0){
let t0=r.t;
r.t+=h;
let hgt=floor_u-R_FEET_DY-r.y;
let need=R_TAU_LAND-t0;
var soft=false;
if(need>0.0){
let eta=(-r.vy+sqrt(r.vy*r.vy+2.0*R_GRAV*max(hgt,0.0)))/R_GRAV;
if(eta<need || hgt<=0.0){
soft=true;
r.vy+=(max(hgt,0.0)/need-r.vy)*min(1.0,h/0.04);
}
}
if(!soft){r.vy+=R_GRAV*h;}
r.x+=r.vx*h;r.y+=r.vy*h;
if(r.x<xmin+R_HALF_W){r.x=xmin+R_HALF_W;r.vx=0.0;}
if(r.x>xmax-R_HALF_W){r.x=xmax-R_HALF_W;r.vx=0.0;}
if(r.y<top){r.y=top;r.vy=max(r.vy,0.0);}
if(r.t<R_TAU_LAND){r.y=min(r.y,floor_u-R_FEET_DY-0.01);}
if(r.t<=R_TAU_REACT){r.a=wrap_pi(r.a+r.w*h);}
else{
let rem=R_TAU_END-t0;
if(rem<=h){r.a=0.0;}else{let f=(rem-h)/rem;r.a=r.a*f*f;}
r.w=0.0;
}
if(r.t>=R_TAU_LAND && r.y+R_FEET_DY>=floor_u){
r.ph=5.0;r.t=0.0;r.y=floor_u-R_STAND_H;r.vx=0.0;r.vy=0.0;
}
}else if(r.ph==5.0){
r.t+=h;
if(r.t>=R_T_LAND){r.ph=6.0;r.t=0.0;}
}else if(r.ph==6.0){
r.t+=h;
if(r.t>=R_T_SHAKE){r.ph=0.0;r.t=0.0;}
}
}
return r;
}
fn ride_update(ac:Act,ptw:vec2<f32>,dt:f32,view:vec2<f32>,busy:bool)->Act{
let rs=ride_scale();
var r=ride_unpack(ac);
let vw=vec4<f32>(0.0,view.x/rs,floor_y()/rs,0.0);
r=ride_step(r,ptw/rs,dt,vw,busy);
if(r.ph==0.0){return act_end(act_at(ac,r.x*rs,floor_y()),1.0);}
return ride_pack(ac,r);
}
fn ride_draw(ac:Act)->Draw{
var hop_org=array<vec2<f32>,4>(vec2<f32>(85.31,65.01),vec2<f32>(84.0,58.0),vec2<f32>(78.5,52.71),vec2<f32>(83.08,47.03));
let rs=ride_scale();let r=ride_unpack(ac);let k=cat_k();
let gy=floor_y();let w=vec2<f32>(r.x,r.y)*rs;
let face=r.face;
var d=draw_stand(RIDE_NOTICE.x,w.x,gy,face);
if(r.ph==1.0){d.cell=RIDE_NOTICE.x+select(0.0,1.0,r.t>=0.4);}
else if(r.ph==2.0){
var i=3u;
if(r.t<R_T_PUSH){i=0u;}else if(r.t<R_T_PUSH+0.14){i=1u;}else if(r.t<R_T_PUSH+R_T_FLY-0.04){i=2u;}
d=draw_new(RIDE_HOP.x+f32(i),w,hop_org[i],face,k);
}else if(r.ph==3.0){
let wf=r.w*face;
var c=RIDE_DANGLE.x;
if(r.t<R_T_CATCH){c=RIDE_HOP.x+3.0;}
else if(r.s>5.0){c=RIDE_DANGLE.x+3.0;}
else if(wf>0.6){c=RIDE_DANGLE.x+2.0;}
else if(wf<-0.6){c=RIDE_DANGLE.x+1.0;}
d=draw_new(c,w,vec2<f32>(85.0,16.0),face,k);
d.rot=-r.a;d.stretch=min(1.0+0.5*r.s/R_BODY_D,R_STRETCH_MAX);
}else if(r.ph==4.0){
if(r.t<R_TAU_REACT){
d=draw_new(RIDE_RELEASE.x,w,vec2<f32>(86.68,54.12),face,k);
d.rot=r.a+face*0.5*PI;
}else{
d=draw_new(RIDE_TWIST.x+twist_frame(r.t),w,vec2<f32>(85.0,66.0),face,k);
d.rot=r.a;
}
}else if(r.ph==5.0){d.cell=RIDE_LAND.x+select(select(2.0,1.0,r.t<0.18),0.0,r.t<0.08);}
else if(r.ph==6.0){
var seq=array<f32,7>(0.0,1.0,2.0,3.0,4.0,4.0,5.0);
d.cell=RIDE_SHAKE.x+seq[u32(min(floor(r.t/0.13),6.0))];
}
return d;
}
const HOLE_TOL_RING=2.5;
const HOLE_DEEP=4.0;
const HOLE_MIN_W=44.0;
const HOLE_MIN_H=20.0;
const HOLE_UNITS=16;
fn hole_shape(id:u32)->vec2<f32>{
var hx=array<f32,4>(6.0,9.0,13.0,19.0);
var rt=array<f32,3>(0.5,0.7,1.0);
let w=hx[id/3u];
return vec2<f32>(w,w*rt[id%3u]);
}
fn dep(i:i32,j:i32)->f32{
let d=vec2<i32>(textureDimensions(sc_depth));
if(i<0 || j<0 || i>=d.x || j>=d.y){return 0.0;}
return floor(textureLoad(sc_depth,vec2<i32>(i,j),0).r*255.0+0.5);
}
fn hole_test(cx:i32,cy:i32,hx:f32,hy:f32)->f32{
let dm=vec2<i32>(textureDimensions(sc_depth));
let ix=i32(round(1.35*hx));let iy=i32(round(1.35*hy));
let ex=i32(round(0.9546*hx));let ey=i32(round(0.9546*hy));
if(cx-ix<0 || cy-iy<0 || cx+ix>=dm.x || cy+iy>=dm.y){return 0.0;}
let e=floor(textureLoad(sc_depth,vec2<i32>(cx+ix,cy),0).r*255.0+0.5);
let w=floor(textureLoad(sc_depth,vec2<i32>(cx-ix,cy),0).r*255.0+0.5);
let n=floor(textureLoad(sc_depth,vec2<i32>(cx,cy-iy),0).r*255.0+0.5);
let s=floor(textureLoad(sc_depth,vec2<i32>(cx,cy+iy),0).r*255.0+0.5);
let ne=floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy-ey),0).r*255.0+0.5);
let sw=floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy+ey),0).r*255.0+0.5);
let nw=floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy-ey),0).r*255.0+0.5);
let se=floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy+ey),0).r*255.0+0.5);
if(min(min(min(e,w),min(n,s)),min(min(ne,sw),min(nw,se)))<1.0){return 0.0;}
let p0=(e+w)*0.5;let p1=(n+s)*0.5;let p2=(ne+sw)*0.5;let p3=(nw+se)*0.5;
let pm=(p0+p1+p2+p3)*0.25;
if(max(max(abs(p0-pm),abs(p1-pm)),max(abs(p2-pm),abs(p3-pm)))>HOLE_TOL_RING){return 0.0;}
let gx=(e-w)/(2.0*f32(ix));let gy=(s-n)/(2.0*f32(iy));
let jx=i32(round(0.55*hx));let jy=i32(round(0.55*hy));
let c=floor(textureLoad(sc_depth,vec2<i32>(cx,cy),0).r*255.0+0.5);
let ie=floor(textureLoad(sc_depth,vec2<i32>(cx+jx,cy),0).r*255.0+0.5);
let iw=floor(textureLoad(sc_depth,vec2<i32>(cx-jx,cy),0).r*255.0+0.5);
let in_=floor(textureLoad(sc_depth,vec2<i32>(cx,cy-jy),0).r*255.0+0.5);
let is_=floor(textureLoad(sc_depth,vec2<i32>(cx,cy+jy),0).r*255.0+0.5);
let fjx=f32(jx);let fjy=f32(jy);
if(c<pm+HOLE_DEEP || ie<pm+gx*fjx+HOLE_DEEP || iw<pm-gx*fjx+HOLE_DEEP
|| in_<pm-gy*fjy+HOLE_DEEP || is_<pm+gy*fjy+HOLE_DEEP){return 0.0;}
let cv=(is_-in_)/(2.0*fjy);
if((cv-gy)*0.25<0.2){return 0.0;}
return hx*hy;
}
fn hole_scan(t:vec2<u32>)->vec4<f32>{
if(!depth_ok()){return vec4<f32>(0.0);}
let prev=textureLoad(sc_state_prev,vec2<i32>(t),0);
var best=vec4<f32>(0.0);
let dm=vec2<i32>(textureDimensions(sc_depth));
let tw=(dm.x+15)/16;let th=(dm.y+15)/16;
let ox=i32(t.x)*tw;let oy=(i32(t.y)-1)*th;
if(prev.z>0.5 && sc.frame>0.5){
let sh=hole_shape(u32(prev.z)-1u);
let again=hole_test(i32(prev.x),i32(prev.y),sh.x,sh.y);
if(again>0.0){best=vec4<f32>(prev.xy,prev.z,again);}
}
let shape=u32(sc.frame)%12u;
let sh=hole_shape(shape);
let stx=max(i32(sh.x*0.5),(tw+13)/14);let sty=max(i32(sh.y*0.5),(th+13)/14);
let nx=(tw+stx-1)/stx;let ny=(th+sty-1)/sty;
for(var n=0;n<196;n++){
if(n>=nx*ny){break;}
let cx=ox+(n%nx)*stx;let cy=oy+(n/nx)*sty;
let cand_score=hole_test(cx,cy,sh.x,sh.y);
if(cand_score>best.w){best=vec4<f32>(f32(cx),f32(cy),f32(shape+1u),cand_score);}
}
return best;
}
fn hole_best()->vec4<f32>{
var best=vec4<f32>(0.0);
for(var n=0;n<HOLE_UNITS*HOLE_UNITS;n++){
let q=textureLoad(sc_state_prev,vec2<i32>(n%HOLE_UNITS,1+n/HOLE_UNITS),0);
if(q.w>best.w){best=q;}
}
return best;
}
fn hole_plane(cx:i32,cy:i32,hx:f32,hy:f32)->vec4<f32>{
let ix=i32(round(1.35*hx));let iy=i32(round(1.35*hy));
let ex=i32(round(0.9546*hx));let ey=i32(round(0.9546*hy));
let pm=(dep(cx+ix,cy)+dep(cx-ix,cy)+dep(cx,cy-iy)+dep(cx,cy+iy)+dep(cx+ex,cy-ey)+dep(cx-ex,cy+ey)+dep(cx-ex,cy-ey)+dep(cx+ex,cy+ey))*0.125;
let gx=(dep(cx+ix,cy)-dep(cx-ix,cy))/(2.0*f32(ix));
let gy=(dep(cx,cy+iy)-dep(cx,cy-iy))/(2.0*f32(iy));
let jy=i32(round(0.55*hy));
let cv=(dep(cx,cy+jy)-dep(cx,cy-jy))/(2.0*f32(jy));
return vec4<f32>(pm,gx,gy,cv*0.25);
}
fn hole_measure(cx:i32,cy:i32,pl:vec4<f32>)->vec4<f32>{
var xl=cx;var xr=cx;var yt=cy;var yb=cy;
for(var i=1;i<32;i++){
if(dep(cx-i,cy)-(pl.x-pl.y*f32(i))>HOLE_DEEP){xl=cx-i;}else{break;}
}
for(var i=1;i<32;i++){
if(dep(cx+i,cy)-(pl.x+pl.y*f32(i))>HOLE_DEEP){xr=cx+i;}else{break;}
}
for(var j=1;j<24;j++){
if(dep(cx,cy-j)-(pl.x-pl.z*f32(j))>HOLE_DEEP){yt=cy-j;}else{break;}
}
for(var j=1;j<24;j++){
if(dep(cx,cy+j)-(pl.x+pl.z*f32(j))>HOLE_DEEP){yb=cy+j;}else{break;}
}
return vec4<f32>(f32(xl),f32(xr+1),f32(yt),f32(yb+1));
}
const HOLE_FPS=15.0;
const HOLE_LEN_PEER=16.0/15.0;
const HOLE_LEN_CROUCH=8.0/15.0;
const HOLE_LEN_DIVE=18.0/15.0;
const HOLE_LEN_HIDE0=5.0/15.0;
const HOLE_LEN_TAIL=38.0/15.0;
const HOLE_LEN_HIDE1=4.0/15.0;
const HOLE_LEN_PEEK=47.0/15.0;
const HOLE_LEN_HIDE2=6.0;
fn hole_phase_len(ph:f32)->f32{
var l=array<f32,9>(0.0,HOLE_LEN_PEER,HOLE_LEN_CROUCH,HOLE_LEN_DIVE,HOLE_LEN_HIDE0,HOLE_LEN_TAIL,HOLE_LEN_HIDE1,HOLE_LEN_PEEK,HOLE_LEN_HIDE2);
return l[u32(clamp(ph,0.0,8.0))];
}
fn hole_centre_pt(ac:Act)->vec2<f32>{return vec2<f32>(ac.e.x+ac.e.y,ac.e.z+ac.e.w)*2.0;}
fn hole_centre_ok(ac:Act)->bool{
let c=hole_centre_pt(ac)*0.25;
return dep(i32(c.x),i32(c.y))>ac.g.x+HOLE_DEEP*0.5;
}
fn hole_row_clear(j:i32,a:f32,b:f32,pl:vec4<f32>,cx:f32,cy:f32)->bool{
let i0=i32(floor(min(a,b)*0.25));let i1=i32(floor(max(a,b)*0.25));
for(var i=i0;i<=i1;i+=2){
let d=dep(i,j);
let p=pl.x+pl.y*(f32(i)-cx)+pl.z*(f32(j)-cy);
if(d>0.5 && abs(d-p)>3.0){return false;}
}
return true;
}
fn hole_start(cand:vec4<f32>,view:vec2<f32>,from_left:bool)->Act{
var ac=act_zero();
if(cand.w<=0.0 || !depth_ok()){return ac;}
let sh=hole_shape(u32(cand.z)-1u);
let cx=i32(cand.x);let cy=i32(cand.y);
let pl=hole_plane(cx,cy,sh.x,sh.y);
let rims=hole_measure(cx,cy,vec4<f32>(pl.x,pl.y,pl.z,0.0));
let w=(rims.y-rims.x)*4.0;let h=(rims.w-rims.z)*4.0;
if(w<HOLE_MIN_W || h<HOLE_MIN_H || w>200.0 || h>120.0){return ac;}
let rs=ride_scale();
let ctr=vec2<f32>(rims.x+rims.y,rims.z+rims.w)*2.0;
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
if(ctr.x+w*0.5>r.x-8.0 && ctr.x-w*0.5<r.x+r.z+8.0 && ctr.y+h*0.5>r.y-8.0 && ctr.y-h*0.5<r.y+r.w+8.0){return ac;}
}
let yw=rims.z*4.0+0.30*h;
let a=w*0.5;
let rim_l=ctr.x-0.9165*a;let rim_r=ctr.x+0.9165*a;
let row=i32(yw*0.25);
let ccx=f32(cx);let ccy=f32(cy);
var side=select(-1.0,1.0,from_left);
var stop=select(rim_r+46.0*rs,rim_l-46.0*rs,side>0.0);
var ok=hole_row_clear(row,stop-side*(160.0+56.0)*rs,select(rim_r,rim_l,side>0.0)-side*4.0,pl,ccx,ccy);
if(!ok){
side=-side;
stop=select(rim_r+46.0*rs,rim_l-46.0*rs,side>0.0);
ok=hole_row_clear(row,stop-side*(160.0+56.0)*rs,select(rim_r,rim_l,side>0.0)-side*4.0,pl,ccx,ccy);
}
if(!ok){return ac;}
let start=stop-side*160.0*rs;
let mid=vec2<f32>(ctr.x*0.25-0.5,ctr.y*0.25-0.5);
let p0=pl.x+pl.y*(mid.x-ccx)+pl.z*(mid.y-ccy);
ac.a=vec4<f32>(A_HOLE,0.0,0.0,side);
ac=act_at(ac,start,yw);
ac.e=rims;
ac.g=vec4<f32>(p0,pl.y,pl.z,pl.w);
ac.h=vec4<f32>(yw,start,stop,side);
return ac;
}
fn hole_update(ac0:Act,dt:f32)->Act{
var ac=ac0;
if(!depth_ok()|| sc.reduced_motion>0.5 || !hole_centre_ok(ac)){return act_end(ac,2.0);}
let k=cat_k();let side=ac.h.w;
ac.a.z+=dt;
if(ac.a.y==0.0){
var p=act_pos(ac);
p.x+=side*WALK_SPEED*k*dt;
ac=act_at(ac,p.x,ac.h.x);
ac.a.w=side;
if((p.x-ac.h.z)*side>=0.0){ac=act_at(ac,ac.h.z,ac.h.x);ac=act_ph(ac,1.0);}
return ac;
}
if(ac.a.z>=hole_phase_len(ac.a.y)){
if(ac.a.y>=8.0){return act_end(ac,2.0);}
ac=act_ph(ac,ac.a.y+1.0);
}
return ac;
}
fn hole_draw(ac:Act)->Draw{
let rs=ride_scale();let k=cat_k();let t=ac.a.z;let ph=ac.a.y;let side=ac.h.w;
let c=hole_centre_pt(ac);
let yw=ac.h.x;let xs=ac.h.z;
let fr=floor(t*HOLE_FPS);
var d=draw_hidden();
if(ph==0.0){
let x=act_pos(ac).x;
d=draw_stand(gait(x,side,WALK,WALK_STRIDE),snap(x,side,WALK,WALK_STRIDE),yw,side);
d.pp=vec2<f32>(x,yw);d.fade=clamp(t/0.6,0.0,1.0);
}else if(ph==1.0){
var sq=array<f32,16>(0.0,0.0,1.0,1.0,1.0,2.0,2.0,2.0,1.0,1.0,2.0,2.0,2.0,1.0,1.0,1.0);
d=draw_stand(PEER.x+sq[u32(min(fr,15.0))],xs,yw,side);
d.pp=vec2<f32>(xs,yw);
}else if(ph==2.0){
var sq=array<f32,8>(1.0,2.0,2.0,2.0,3.0,4.0,3.0,12.0);
let c0=sq[u32(min(fr,7.0))];
d=draw_stand(select(POUNCE.x+c0,POUNCE_PUSH.x,c0>11.5),xs,yw,side);
d.pp=vec2<f32>(xs,yw);
}else if(ph==3.0){
var cl=array<f32,18>(5.0,6.0,6.0,7.0,7.0,0.0,1.0,1.0,2.0,2.0,3.0,3.0,4.0,4.0,4.0,4.0,4.0,4.0);
let n=u32(min(fr,17.0));
let xin=c.x-4.0*rs;let yin=c.y+4.0*rs;
let s=min(1.0,(fr+1.0)/8.0);let s2=s*s*(3.0-2.0*s);
let px=xs+(xin-xs)*s2;let py=yw+(yin-yw)*s2;
let kk=max(0.0,fr+1.0-8.0);
let yoff=(-26.0*4.0*s*(1.0-s)+1.4*kk*kk)*rs;
let duck=n>=5u;
let cell_=select(POUNCE.x+cl[n],DUCK.x+cl[n],duck);
d=draw_stand(cell_,px,py+yoff,side);
d.kk=k*select(1.0,1.366,duck);
d.pp=vec2<f32>(px,py);
}else if(ph==5.0){
let tx=c.x+8.0*rs;let ty=c.y+8.0*rs;
var yoff=26.0*rs;var cell_=TAIL_UP.x+1.0;
if(fr<5.0){yoff=(26.0+(4.0-fr)*9.0)*rs;}
else if(fr<33.0){cell_=TAIL_UP.x+floor(((fr-5.0)/2.0)%4.0);}
else{yoff=(26.0+(fr-32.0)*11.0)*rs;}
d=draw_stand(cell_,tx,ty+yoff,side);
d.kk=k*1.3;d.pp=vec2<f32>(tx,ty);
}else if(ph==7.0){
let ky=c.y+12.0*rs;let base=ac.e.w*4.0-3.0*rs-ky;
var hold=array<f32,35>(1.0,1.0,1.0,1.0,1.0,1.0,2.0,3.0,3.0,2.0,4.0,4.0,4.0,4.0,1.0,1.0,1.0,1.0,1.0,2.0,3.0,3.0,2.0,1.0,1.0,1.0,1.0,1.0,1.0,4.0,4.0,4.0,1.0,1.0,1.0);
var rise=array<f32,6>(64.0,54.0,44.0,34.0,28.0,24.0);
var yoff=base;var cell_=PEEK.x+1.0;
if(fr<6.0){let i=u32(fr);cell_=PEEK.x+select(0.0,1.0,i>=3u);yoff=base+(rise[i]-24.0)*rs;}
else if(fr<41.0){cell_=PEEK.x+hold[u32(fr-6.0)];}
else{let i=fr-41.0;cell_=PEEK.x+select(0.0,1.0,i<2.0);yoff=base+(i+1.0)*9.0*rs;}
d=draw_stand(cell_,c.x,ky+yoff,side);
d.kk=k*1.4;d.pp=vec2<f32>(c.x,ky);
}
d.occl=d.show;
return d;
}
fn dep_f(i:i32,j:i32,f:vec2<f32>)->vec2<f32>{
let v=dep(i,j);
return vec2<f32>(v*(f.x*f.y),select(0.0,f.x*f.y,v>0.5));
}
fn hole_visible(ac:Act,d:Draw,X:vec2<f32>)->vec2<f32>{
let rs=ride_scale();
let pl=vec4<f32>(ac.g.x,ac.g.y,ac.g.z,ac.g.w);
let mid=vec2<f32>((ac.e.x+ac.e.y)*0.5,(ac.e.z+ac.e.w)*0.5);
let cxi=floor(mid.x);let cyi=floor(mid.y);
let tx=X.x*0.25-0.5;let ty=X.y*0.25-0.5;
let i0=i32(floor(tx));let j0=i32(floor(ty));let fx=tx-f32(i0);let fy=ty-f32(j0);
let a=dep_f(i0,j0,vec2<f32>(1.0-fx,1.0-fy));let b=dep_f(i0+1,j0,vec2<f32>(fx,1.0-fy));
let c=dep_f(i0,j0+1,vec2<f32>(1.0-fx,fy));let e=dep_f(i0+1,j0+1,vec2<f32>(fx,fy));
let vw=a.y+b.y+c.y+e.y;
var shade=1.0-0.5*clamp((X.y-d.pp.y)/(55.0*rs),0.0,1.0);
if(vw<0.5){return vec2<f32>(1.0,shade);}
let raw=(a.x+b.x+c.x+e.x)/max(vw,0.0001);
let plane_x=pl.x+pl.y*(tx-(mid.x-0.5))+pl.z*(ty-(mid.y-0.5));
let model_d=select(raw,plane_x,abs(raw-plane_x)<=2.0);
let px=d.pp.x*0.25-0.5;let py=d.pp.y*0.25-0.5;
let plane_p=pl.x+pl.y*(px-(mid.x-0.5))+pl.z*(py-(mid.y-0.5));
let dcat=plane_p+pl.w*(X.y-d.pp.y);
let rate=pl.w-pl.z*0.25;
if(rate<0.05){return vec2<f32>(1.0,shade);}
let diff=(model_d-dcat)/rate+4.0*rs;
return vec2<f32>(clamp(diff+0.5,0.0,1.0),shade);
}
const CLIMB_MAX=300.0;
const CLIMB_LOW=100.0;
const LEAP_AIR=0.5;
const LEAP_LEN=1.14;
const CLIMB_BAND=2.0;
fn leap_draw(t:f32,p0:vec2<f32>,p1:vec2<f32>,face:f32,lift:f32)->Draw{
let k=cat_k();
if(t<LEAP_AIR){
let u=t/LEAP_AIR;
let c=mix(p0,p1,u)-vec2<f32>(0.0,lift*sin(PI*u));
return draw_new(POUNCE.x+select(7.0,6.0,u<0.45),c,vec2<f32>(85.0,55.0),face,k);
}
let tt=t-LEAP_AIR;
var f=8.0;
if(tt>=0.08){f=9.0;}
if(tt>=0.20){f=10.0;}
if(tt>=0.40){f=11.0;}
return draw_new(POUNCE.x+f,vec2<f32>(p1.x+face*39.0*k,p1.y+49.0*k),vec2<f32>(124.0,GROUND),face,k);
}
fn climb_start(x:f32)->Act{
var ac=act_zero();
let k=cat_k();let rs=ride_scale();let gy=floor_y();let half=cat_size().x*0.5;
var best=-1.0e9;var br=vec4<f32>(0.0);var bs=0.0;var bf=0.0;
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);let r=e.rect;
if(e.kind>3u || r.z<100.0*k || r.y>gy-40.0*k || r.y+r.w<cat_y()){continue;}
let h0=gy-r.y;
if(h0>CLIMB_MAX*rs){continue;}
let w=select(select(1.0,2.5,e.kind==1u),3.0,e.kind==2u);
for(var s=0;s<2;s++){
let side=select(-1.0,1.0,s==0);
let wall=select(r.x,r.x+r.z,side>0.0);
if(!free_at(wall+side*(8.0+half))){continue;}
let foot=wall-side*CLIMB_BAND+side*(55.0*k+4.0);
let rank=w*1000.0-h0-0.2*abs(x-foot);
if(rank>best){best=rank;br=r;bs=side;bf=foot;}
}
}
if(best<-1.0e8){return ac;}
if(gy-br.y<CLIMB_LOW*k){return floor_cross(x,select(br.x-half-8.0,br.x+br.z+half+8.0,bs<0.0));}
ac.a=vec4<f32>(A_CLIMB,0.0,0.0,select(-1.0,1.0,bf>=x));
ac=act_at(ac,x,gy);
ac.e=br;
ac.g=vec4<f32>(bs,0.0,0.0,0.0);
return ac;
}
fn floor_cross(x:f32,next:f32)->Act{
var ac=act_zero();let r=floor_obstacle(x,next);
if(r.z==0.0){return ac;}
let face=select(-1.0,1.0,next>=x);
let half=max(cat_size().x*0.5,101.0*cat_k())+8.0;
let start=select(r.x+r.z+half,r.x-half,face>0.0);
let end=select(r.x-half,r.x+r.z+half,face>0.0);
if(!free_at(start)|| !free_at(end)){return ac;}
ac.a=vec4<f32>(A_CLIMB,14.0,0.0,face);
ac.e=r;ac.g=vec4<f32>(0.0,0.0,1.0,0.0);
ac=act_at(ac,x,floor_y());
return climb_h(ac,start,floor_y()-49.0*cat_k(),start,r.y-49.0*cat_k());
}
fn roam_start(x:f32,aim:vec2<f32>)->Act{
let crossing=floor_cross(x,aim.x);
if(crossing.a.x !=0.0){return crossing;}
let v=view_pt();let k=cat_k();let gy=floor_y();
var roof=GROUND*k+8.0;
var best=distance(vec2<f32>(aim.x,gy),aim);
var r=EDGE_NONE;
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);let b=e.rect;
if(e.kind==1u && b.y<v.y*0.25){roof=max(roof,b.y+b.w);}
if(e.kind>3u || b.z<cat_size().x || b.y<GROUND*k || b.y>=gy || b.y+b.w<cat_y()){continue;}
let goal_x=vec2<f32>(clamp(aim.x,b.x+cat_size().x*0.5,b.x+b.z-cat_size().x*0.5),b.y);
let d=distance(goal_x,aim);
if(d<best){best=d;r=b;}
}
var view_wall=0.0;
if(abs(aim.y-roof)<best){r=vec4<f32>(0.0,roof,v.x,gy-roof);view_wall=1.0;}
var ac=act_zero();
if(r.z==0.0){return ac;}
let side=select(-1.0,1.0,abs(x-r.x)>abs(x-r.x-r.z));
ac.a=vec4<f32>(A_CLIMB,10.0,0.0,side);
ac.e=r;ac.g=vec4<f32>(side,0.0,1.0,view_wall);
return act_at(ac,x,gy);
}
fn save_rect()->vec4<f32>{
if(!behaviour(32u)){return EDGE_NONE;}
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);
if(e.kind==4u && e.rect.z>0.0 && e.rect.w>0.0){return e.rect;}
}
return EDGE_NONE;
}
fn nudge_start(x:f32,button:vec4<f32>)->Act{
let v=view_pt();let gy=floor_y();let half=cat_size().x*0.5;
let cx=clamp(button.x+button.z*0.5,half,v.x-half);
let bottom=button.y+button.w;
var ledge=vec4<f32>(0.0,gy,v.x,CLIMB_BAND);
var virtual_wall=2.0;
var roof=GROUND*cat_k()+8.0;
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);
if(e.kind==1u && e.rect.y<v.y*0.25){roof=max(roof,e.rect.y+e.rect.w);}
}
if(roof>=bottom && roof<ledge.y){
ledge=vec4<f32>(0.0,roof,v.x,gy-roof);virtual_wall=1.0;
}
for(var i=0u;i<min(sc.edge_count,16u);i++){
let e=sc_edge(i);let r=e.rect;
if(e.kind>3u || r.z<cat_size().x || cx<r.x+half || cx>r.x+r.z-half){continue;}
if(r.y<bottom || r.y>=ledge.y || r.y<GROUND*cat_k()|| r.y+r.w<cat_y()){continue;}
ledge=r;virtual_wall=0.0;
}
var ac=act_zero();
let side=select(-1.0,1.0,abs(x-ledge.x)>abs(x-ledge.x-ledge.z));
ac.a=vec4<f32>(A_CLIMB,select(0.0,3.0,virtual_wall>0.5),0.0,side);
ac.e=ledge;ac.g=vec4<f32>(side,0.0,1.0,virtual_wall);
ac.q=vec4<f32>(cx,0.0,1.0,0.0);
return act_at(ac,x,gy);
}
fn climb_h(ac:Act,x0:f32,y0:f32,x1:f32,y1:f32)->Act{var o=ac;o.h=vec4<f32>(x0,y0,x1,y1);return o;}
fn climb_face(ac:Act,f:f32)->Act{var o=ac;o.a.w=f;return o;}
fn climb_update(ac0:Act,dt:f32,view:vec2<f32>)->Act{
var ac=ac0;
let k=cat_k();let rs=ride_scale();let gy=floor_y();let half=cat_size().x*0.5;
if(sc.reduced_motion>0.5 && ac.q.z<0.5){return act_end(ac,2.0);}
var found=edge_find(ac.e);
let roaming=ac.g.z>0.5;
if(roaming && ac.g.w>0.5){found=vec4<f32>(0.0,ac.e.y,view.x,gy-ac.e.y);}
var ph=ac.a.y;let side=ac.g.x;
var pos=act_pos(ac);
if(found.z>0.0){ac.e=found;}
let r=ac.e;
let wallx=select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side>0.0);
let topy=r.y;
let low=gy-topy<CLIMB_LOW*k;
if(found.z<=0.0 &&(ph<8.0 || ph==10.0)){
if(ph==0.0 || ph==10.0){return act_end(ac,1.0);}
let c0=select(vec2<f32>(pos.x,pos.y-49.0*k),vec2<f32>(pos.x+side*50.0*k,pos.y+select(26.0*k,-26.0*k,ph==1.0)),ph==1.0 || ph==7.0);
let x1=clamp(c0.x,half,view.x-half);
ac=act_ph(ac,9.0);
return climb_h(climb_face(ac,select(-1.0,1.0,x1>=c0.x)),c0.x,c0.y,x1,gy-49.0*k);
}
ac.a.z+=dt;
let t=ac.a.z;let face=ac.a.w;
let energy=clamp(sc.settings.y,0.0,3.0);
let nudging=ac.q.z>0.5;
let stp=select(WALK_SPEED,RUN_SPEED*(0.5+energy*0.25),roaming && !nudging)*k*dt;
if(ph==14.0){
pos.x+=clamp(ac.h.x-pos.x,-stp,stp);
ac=act_at(ac,pos.x,gy);
if(abs(ac.h.x-pos.x)<1.0){ac=act_ph(ac,11.0);}
}else if(ph==11.0 && t>=LEAP_LEN){
ac=act_at(act_ph(ac,12.0),ac.h.z,topy);
}else if(ph==12.0){
let clearance=max(half,101.0*k)+8.0;
let end=select(r.x-clearance,r.x+r.z+clearance,face>0.0);
pos.x+=clamp(end-pos.x,-stp,stp);
ac=act_at(ac,pos.x,topy);
if(abs(end-pos.x)<1.0){
ac=act_ph(ac,13.0);
ac=climb_h(ac,end,topy-49.0*k,end,gy-49.0*k);
}
}else if(ph==13.0 && t>=LEAP_LEN){
return act_end(act_at(ac,ac.h.z,gy),1.0);
}else if(ph==10.0){
let aim=clamp(select(sc.pointer.x/max(sc.scale,0.01),ac.q.x,nudging),half,view.x-half);
let f=select(-1.0,1.0,aim>=pos.x);
let next=pos.x+clamp(aim-pos.x,-stp,stp);
if(floor_obstacle(pos.x,next).z>0.0){
let crossing=floor_cross(pos.x,aim);
if(crossing.a.x !=0.0){return crossing;}
return act_end(ac,1.0);
}
pos.x=next;
ac=climb_face(act_at(ac,pos.x,gy),f);
if(abs(aim-pos.x)<1.0){ac=act_ph(ac,0.0);}
}else if(ph==0.0){
let foot=clamp(wallx+side*(55.0*k+4.0),cat_size().x*0.5,view.x-cat_size().x*0.5);
let f=select(-1.0,1.0,foot>=pos.x);
pos.x+=clamp(foot-pos.x,-stp,stp);
ac=climb_face(act_at(ac,pos.x,gy),f);
if(abs(foot-pos.x)<1.0){
ac=climb_face(act_at(ac,foot,gy),-side);
if(low){
ac=act_ph(ac,2.0);
ac=climb_h(ac,foot,gy-49.0*k,wallx-side*30.0*k,topy-49.0*k);
}else{ac=act_ph(ac,1.0);ac.g.y=0.0;ac=act_at(ac,wallx,gy-25.0*k);}
}
}else if(ph==1.0){
ac.g.y+=stp;
pos=vec2<f32>(wallx,gy-25.0*k-ac.g.y);
ac=act_at(ac,pos.x,pos.y);
if(pos.y<=topy+66.0*k){
ac=act_ph(ac,2.0);
ac=climb_h(ac,wallx+side*50.0*k,pos.y-26.0*k,wallx-side*30.0*k,topy-49.0*k);
ac=climb_face(ac,-side);
}
}else if(ph==2.0 && t>=LEAP_LEN){
ac=act_at(act_ph(ac,3.0),ac.h.z,topy);
}else if(ph==3.0){
var mid=r.x+r.z*0.5;
if(roaming){mid=clamp(sc.pointer.x/max(sc.scale,0.01),r.x+half,r.x+r.z-half);}
if(nudging){mid=ac.q.x;}
if(roaming && !nudging && ac.q.y>0.5){
mid=ac.q.x;
let old=textureLoad(sc_state_prev,vec2<i32>(2,0),0);
if(length(sc.pointer/max(sc.scale,0.01)-old.xy*view)>0.25){ac.q.y=0.0;}
}
let f=select(-1.0,1.0,mid>=pos.x);
pos.x+=clamp(mid-pos.x,-stp,stp);
ac=climb_face(act_at(ac,pos.x,topy),f);
if(abs(mid-pos.x)<1.0){ac=act_ph(ac,4.0);}
}else if(ph==4.0){
ac=act_at(ac,pos.x,topy);
if(nudging){
if(abs(ac.q.x-pos.x)>1.0){ac=act_ph(ac,3.0);}
}else if(roaming){
let pointer=sc.pointer/max(sc.scale,0.01);
let old=textureLoad(sc_state_prev,vec2<i32>(2,0),0);
let moving=length(pointer-old.xy*view)>0.25;
let goal_x=clamp(pointer.x,r.x+half,r.x+r.z-half);
if(moving && abs(goal_x-pos.x)>2.0){ac=act_ph(ac,3.0);}
else if(energy==0.0 ||(moving &&(pointer.y>topy+cat_size().y || pointer.x<r.x || pointer.x>r.x+r.z))){ac=act_ph(ac,5.0);}
else if(t>18.0/max(energy,0.25)){
ac=act_ph(ac,3.0);
ac.q.x=select(r.x+half,r.x+r.z-half,pos.x<r.x+r.z*0.5);
ac.q.y=1.0;
}
}else if(t>=climb_rest_len()){ac=act_ph(ac,5.0);}
}else if(ph==5.0){
let xe=wallx-side*select(21.0*k,10.0*k,low);
pos.x+=clamp(xe-pos.x,-stp,stp);
ac=climb_face(act_at(ac,pos.x,topy),side);
if(abs(xe-pos.x)<1.0){
if(low){
ac=act_ph(ac,8.0);
ac=climb_h(ac,xe,topy-49.0*k,wallx+side*(60.0*k),gy-49.0*k);
}else{ac=act_ph(ac,6.0);ac=act_at(ac,wallx,topy);}
}
}else if(ph==6.0 && t>=1.16){
ac=act_at(act_ph(ac,7.0),wallx,topy+1.0);ac.g.y=0.0;
}else if(ph==7.0){
ac.g.y+=stp;
pos=vec2<f32>(wallx,topy+1.0+ac.g.y);
ac=act_at(ac,pos.x,pos.y);
if(pos.y>=gy-70.0*k){
ac=act_ph(ac,8.0);
ac=climb_h(ac,wallx+side*42.0*rs,pos.y+22.0*rs,wallx+side*88.0*rs-side*39.0*k,gy-49.0*k);
ac=climb_face(ac,side);
}
}else if((ph==8.0 || ph==9.0)&& t>=LEAP_LEN){
return act_end(act_at(ac,ac.h.z,gy),1.0);
}
return ac;
}
fn climb_rest_len()->f32{return 16.0+groom_len()+stretch_len()+2.0;}
fn climb_rest_mode(t:f32)->vec2<f32>{
let g=groom_len();let a=5.0+g;let b=a+3.0;let c=b+8.0;let d=c+stretch_len();
if(t<5.0){return vec2<f32>(2.0,t);}
if(t<a){return vec2<f32>(11.0,t-5.0);}
if(t<b){return vec2<f32>(2.0,t-a);}
if(t<c){return vec2<f32>(10.0,t-b);}
if(t<d){return vec2<f32>(12.0,t-c);}
return vec2<f32>(2.0,t-d);
}
fn climb_draw(ac:Act,seed:f32)->Draw{
var corner_ac=array<vec2<f32>,4>(vec2<f32>(106.0,74.0),vec2<f32>(106.0,74.0),vec2<f32>(106.0,52.0),vec2<f32>(106.0,26.0));
let k=cat_k();let rs=ride_scale();let gy=floor_y();
let ph=ac.a.y;let t=ac.a.z;let face=ac.a.w;let side=ac.g.x;
let r=ac.e;let pos=act_pos(ac);
var walk=WALK;var stride=WALK_STRIDE;
if(ac.g.z>0.5 && ac.q.z<0.5){walk=RUN;stride=RUN_STRIDE;}
let wallx=select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side>0.0);
let topy=r.y;
if(ph==11.0 || ph==13.0){return leap_draw(t,ac.h.xy,ac.h.zw,face,0.0);}
if(ph==12.0){return draw_stand(gait(pos.x,face,walk,stride),pos.x,topy,face);}
if(ph==0.0 || ph==10.0 || ph==14.0){return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),gy,face);}
if(ph==3.0 || ph==5.0){return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),topy,face);}
if(ph==4.0){
if(ac.q.z>0.5){return draw_stand(LOOK_UP.x+floor(t*LOOK_UP.z)%LOOK_UP.y,pos.x,topy,face);}
var m=climb_rest_mode(t);
if(ac.g.z>0.5){
let b=textureLoad(sc_state,vec2<i32>(0,0),0);
let quiet=textureLoad(sc_state,vec2<i32>(2,0),0).z;
m=vec2<f32>(select(2.0,3.0,quiet>=4.0 && t>24.0),t);
if(b.y==16.0 || b.y==17.0){m=b.yz;}
}
let cell_=pose_at(m.x,pos.x,topy-GROUND*k+55.0*k,m.y,face,seed);
return draw_stand(cell_,pos.x,topy,face);
}
if(ph==1.0 || ph==7.0){
let cyc=max(SIDE_STRIDE*k,1.0);
let off=select(2.0/16.0,0.0,ph==1.0);
let f=SIDE.x+(floor(fract(ac.g.y/cyc+off)*SIDE.y+0.5)%SIDE.y);
var d=draw_new(f,vec2<f32>(wallx,pos.y),vec2<f32>(50.0,29.0),side,k);
d.fy=select(1.0,-1.0,ph==1.0);
return d;
}
if(ph==6.0){
let i=select(select(select(3u,2u,t<0.96),1u,t<0.68),0u,t<0.28);
return draw_new(CORNER.x+f32(i),vec2<f32>(wallx,topy),corner_ac[i],side,k);
}
let lift=select(38.0*rs,min(38.0*rs+0.35*abs(ac.h.y-ac.h.w),120.0*rs),ph==2.0);
return leap_draw(t,ac.h.xy,ac.h.zw,face,lift);
}
const IDLE_WATCH_MAX=40.0;
fn idle_start(g:vec4<f32>,view:vec2<f32>)->Act{
var ac=act_zero();
let s=cat_size();let rs=ride_scale();
let from_left=g.x+g.z*0.5>view.x*0.5;
let face=select(-1.0,1.0,from_left);
ac.a=vec4<f32>(A_IDLE,0.0,0.0,face);
ac=act_at(ac,select(view.x+s.x,-s.x,from_left),g.y+g.w+16.0*rs);
ac.e=g;
return ac;
}
fn idle_stop_x(ac:Act)->f32{return ac.e.x+ac.e.z*0.5-ac.a.w*52.0*ride_scale();}
fn idle_update(ac0:Act,dt:f32,view:vec2<f32>,moved:bool)->Act{
var ac=ac0;let k=cat_k();let s=cat_size();
if(sc.reduced_motion>0.5){return act_end(ac,2.0);}
var ph=ac.a.y;var pos=act_pos(ac);
let g=edge_gizmo();
if(g.z>0.0){ac.e=g;}
if(ph<7.0 &&(moved || g.z<=0.0)){
if(ph==0.0){return act_end(ac,2.0);}
ac=act_ph(ac,7.0);ph=7.0;
}
ac.a.z+=dt;
let t=ac.a.z;
let face=ac.a.w;
if(ph==0.0){
let xs=idle_stop_x(ac);
pos.x+=face*WALK_SPEED*k*dt;
if((pos.x-xs)*face>=0.0){pos.x=xs;ac=act_ph(ac,1.0);}
ac=act_at(ac,pos.x,g.y+g.w+16.0*ride_scale());
}else if(ph==1.0 && t>=0.5){ac=act_ph(ac,2.0);}
else if(ph==2.0 && t>=0.4){ac=act_ph(ac,3.0);}
else if(ph==3.0 && t>=0.5625){ac=act_ph(ac,4.0);}
else if(ph==4.0 && t>=0.375){ac=act_ph(ac,5.0);}
else if(ph==5.0 && t>=IDLE_WATCH_MAX){ac=act_ph(ac,6.0);}
else if(ph==6.0 && t>=2.5){ac=act_ph(ac,7.0);}
else if(ph==7.0){
pos.x -=face*RUN_SPEED*k*dt;
ac=act_at(ac,pos.x,pos.y);
if(pos.x<-s.x || pos.x>view.x+s.x){return act_end(ac,2.0);}
}
return ac;
}
fn idle_turn()->f32{
let a=textureLoad(sc_state,vec2<i32>(4,0),0);
if(sc.reduced_motion>0.5 || a.x !=A_IDLE || a.y !=5.0){return tree_turn();}
return IDLE_SPIN;
}
fn idle_draw(ac:Act)->Draw{
let t=ac.a.z;let ph=ac.a.y;let face=ac.a.w;let pos=act_pos(ac);
let gy=pos.y;
if(ph==0.0){return draw_stand(gait(pos.x,face,WALK,WALK_STRIDE),snap(pos.x,face,WALK,WALK_STRIDE),gy,face);}
if(ph==7.0){
let out=-face;
return draw_stand(gait(pos.x,out,RUN,RUN_STRIDE),snap(pos.x,out,RUN,RUN_STRIDE),gy,out);
}
var c=SIT.x+floor(t*SIT.z)%4.0;
if(ph==2.0){c=WATCH.x+1.0;}
else if(ph==3.0){c=BAT.x+select(0.0,1.0,t>=0.25 && t<0.4375);}
else if(ph==4.0){c=BAT.x+select(3.0,2.0,t<0.25);}
else if(ph==5.0){
var look=array<f32,4>(0.0,1.0,2.0,1.0);
c=WATCH.x+look[u32(floor(t/1.2))%4u];
}else if(ph==6.0){
var fl=array<f32,4>(0.0,1.0,2.0,1.0);
c=FLICK.x+fl[u32(floor(t*FLICK.z))%4u];
}
return draw_stand(c,pos.x,gy,face);
}
const A_TREE=5.0;
const TREE_K=0.27;
const TREE_FOOT_MM=57.0;
const DOOR_R_MM=7.0;
const TREE_BAT_MAX=45.0;
const TREE_NAP=8.0;
const TREE_NOOK=9.0;
const TREE_CYC=2.4;
const TREE_KICK=1.2;
const TOY_LEN=54.0;
const TOY_KICK=4.5;
const TOY_R=84.0;
const TREE_PAW=vec2<f32>(43.0,-5.0);
const TOY_MOUSE=56.0;
struct Tree{
ok:bool,
perch:vec2<f32>,
door:vec2<f32>,
dv:bool,
hook:vec2<f32>,
zu:f32,
}
fn tree_read()->Tree{
var t:Tree;
t.perch=vec2<f32>(sc_value(0u),sc_value(1u));
t.door=vec2<f32>(sc_value(2u),sc_value(3u));
t.hook=vec2<f32>(sc_value(5u),sc_value(6u));
t.dv=sc_value(4u)>0.5;
t.ok=min(min(t.perch.x,t.perch.y),min(min(t.hook.x,t.hook.y),min(t.door.x,t.door.y)))>0.5;
var zu=sc_value(7u);
if(zu<=0.01){zu=length(t.door-t.perch)/44.0;}
t.zu=clamp(zu,0.05,6.0);
return t;
}
fn tree_k(t:Tree)->f32{return TREE_K*t.zu;}
fn tree_foot(t:Tree)->vec2<f32>{return t.perch+vec2<f32>(0.0,TREE_FOOT_MM*t.zu);}
fn tree_plate_y(t:Tree)->f32{return tree_foot(t).y+3.0*t.zu;}
fn tree_nap_pt(t:Tree)->vec2<f32>{return vec2<f32>(t.perch.x,t.perch.y+3.5*t.zu);}
fn tree_toy_side(t:Tree)->f32{return select(1.0,-1.0,t.hook.x<t.perch.x-1.0);}
fn tree_mouse(t:Tree)->vec2<f32>{return t.hook+vec2<f32>(0.0,TOY_MOUSE*tree_k(t));}
fn tree_bat_pt(t:Tree,face:f32)->vec2<f32>{
let k=tree_k(t);let m=tree_mouse(t);
return vec2<f32>(m.x-face*TREE_PAW.x*k,m.y-TREE_PAW.y*k);
}
fn tree_post_r(t:Tree)->f32{return 6.7*t.zu;}
fn tree_wall_x(t:Tree,side:f32)->f32{return t.perch.x+side*tree_post_r(t)*0.5;}
fn tree_door_r(t:Tree)->f32{return DOOR_R_MM*t.zu;}
fn tree_gait(x:f32,face:f32,a:vec3<f32>,stride:f32,k:f32)->f32{
let cycle=max(stride*k,0.5);
let ph=fract(x*face/cycle);
return a.x+(floor(ph*a.y+0.5)%a.y);
}
fn tree_snap(x:f32,face:f32,a:vec3<f32>,stride:f32,k:f32)->f32{
let q=max(stride*k,0.5)/a.y;
return floor(x*face/q+0.5)*q*face;
}
fn tree_stand(cell_:f32,x:f32,gy:f32,face:f32,k:f32)->Draw{return draw_new(cell_,vec2<f32>(x,gy),vec2<f32>(85.0,GROUND),face,k);}
fn tree_leap(t:f32,p0:vec2<f32>,p1:vec2<f32>,face:f32,lift:f32,k:f32)->Draw{
if(t<LEAP_AIR){
let u=t/LEAP_AIR;
let c=mix(p0,p1,u)-vec2<f32>(0.0,lift*sin(PI*u));
return draw_new(POUNCE.x+select(7.0,6.0,u<0.45),c,vec2<f32>(85.0,55.0),face,k);
}
let tt=t-LEAP_AIR;
var f=8.0;
if(tt>=0.08){f=9.0;}
if(tt>=0.20){f=10.0;}
if(tt>=0.40){f=11.0;}
return draw_new(POUNCE.x+f,vec2<f32>(p1.x+face*39.0*k,p1.y+49.0*k),vec2<f32>(124.0,GROUND),face,k);
}
fn tree_start(t:Tree,view:vec2<f32>)->Act{
var ac=act_zero();
let foot=tree_foot(t);
let from_right=foot.x>view.x*0.5;
let side=select(-1.0,1.0,from_right);
ac.a=vec4<f32>(A_TREE,0.0,0.0,-side);
ac=act_at(ac,select(-40.0,view.x+40.0,from_right),tree_plate_y(t));
ac.g=vec4<f32>(side,0.0,0.0,0.0);
return ac;
}
fn tree_h(ac:Act,x0:f32,y0:f32)->Act{var o=ac;o.h=vec4<f32>(x0,y0,0.0,0.0);return o;}
fn tree_centre(ac:Act,t:Tree)->vec2<f32>{
let k=tree_k(t);let pos=act_pos(ac);
let ph=ac.a.y;
if(ph==1.0 || ph==3.0){return pos;}
return vec2<f32>(pos.x,pos.y-49.0*k);
}
fn tree_kick(a0:f32,a1:f32,face:f32)->f32{
let c0=a0%TREE_CYC;let c1=a1%TREE_CYC;
let crossed=(a1>a0)&& c0<TREE_KICK && c1>=TREE_KICK;
return select(0.0,-TOY_KICK*face,crossed);
}
fn tree_update(ac0:Act,dt:f32,view:vec2<f32>,moved:bool,t:Tree)->Act{
var ac=ac0;let k=tree_k(t);
if(sc.reduced_motion>0.5 || !t.ok){return act_end(ac,2.0);}
var ph=ac.a.y;var pos=act_pos(ac);
let side=ac.g.x;
if(ph<8.0 && moved){
if(ph==0.0){return act_end(ac,2.0);}
let c=tree_centre(ac,t);
let foot=tree_foot(t);
let to=vec2<f32>(foot.x+side*(tree_post_r(t)+26.0*k),tree_plate_y(t)-49.0*k);
ac=act_ph(ac,8.0);
ac=tree_h(ac,c.x,c.y);
ac.a.w=select(-1.0,1.0,to.x>=c.x);
return ac;
}
ac.a.z+=dt;
let tm=ac.a.z;let face=ac.a.w;
let stp=WALK_SPEED*k*dt;
let gy=tree_plate_y(t);
let wallx=tree_wall_x(t,side);
if(ph==0.0){
let foot=wallx+side*(55.0*k+4.0);
if(ac.g.z==0.0 && abs(foot-pos.x)>160.0){ac.g.z=1.0;}
let sp=select(WALK_SPEED,RUN_SPEED,ac.g.z>0.5)*k*dt;
pos.x+=clamp(foot-pos.x,-sp,sp);
ac=act_at(ac,pos.x,gy);
ac.a.w=select(-1.0,1.0,foot>=pos.x);
if(abs(foot-pos.x)<1.0){
ac=act_ph(ac,1.0);ac.g.y=0.0;ac.a.w=-side;
ac=act_at(ac,wallx,gy-25.0*k);
}
}else if(ph==1.0){
ac.g.y+=stp;
let top_a=t.door.y+25.0*k;
let y=gy-25.0*k-ac.g.y;
ac=act_at(ac,wallx,y);
if(y<=top_a || gy-25.0*k<top_a){
ac=act_at(ac,wallx,top_a);
ac=tree_h(ac,wallx+side*50.0*k,top_a-26.0*k);
if(t.dv){ac=act_ph(ac,2.0);}else{ac=act_ph(ac,4.0);}
ac.a.w=select(-1.0,1.0,select(t.perch.x,t.door.x,t.dv)>=wallx);
}
}else if(ph==2.0){
pos=t.door;
ac=act_at(ac,pos.x,pos.y);
if(tm>=LEAP_AIR){ac=act_ph(ac,3.0);ac=act_at(ac,t.door.x,t.door.y);}
}else if(ph==3.0){
ac=act_at(ac,t.door.x,t.door.y);
if(tm>=TREE_NOOK){
ac=tree_h(ac,t.door.x,t.door.y);
ac=act_ph(ac,4.0);
ac.a.w=select(-1.0,1.0,t.perch.x>=t.door.x);
}
}else if(ph==4.0){
let n=tree_nap_pt(t);
ac=act_at(ac,n.x,n.y);
if(tm>=LEAP_LEN){ac=act_ph(ac,5.0);ac.a.w=tree_toy_side(t);}
}else if(ph==5.0){
let n=tree_nap_pt(t);
ac=act_at(ac,n.x,n.y);
if(tm>=TREE_NAP+1.0 && !night_nap()){ac=act_ph(ac,6.0);}
}else if(ph==6.0){
let f=tree_toy_side(t);
let b=tree_bat_pt(t,f);
let d=b-pos;
let l=length(d);
pos+=select(d,d/l*min(stp,l),l>0.0001);
ac=act_at(ac,pos.x,pos.y);
ac.a.w=select(-1.0,1.0,d.x>=0.0);
if(l<0.6){ac=act_ph(ac,7.0);ac.a.w=f;ac=act_at(ac,b.x,b.y);}
}else if(ph==7.0){
let b=tree_bat_pt(t,face);
ac=act_at(ac,b.x,b.y);
if(tm>=TREE_BAT_MAX){
let c=tree_centre(ac,t);let foot=tree_foot(t);
ac=tree_h(act_ph(ac,8.0),c.x,c.y);
ac.a.w=select(-1.0,1.0,foot.x+side*(tree_post_r(t)+26.0*k)>=c.x);
}
}else if(ph==8.0){
if(tm>=LEAP_LEN){
let foot=tree_foot(t);
ac=act_at(act_ph(ac,9.0),foot.x+side*(tree_post_r(t)+26.0*k),gy);
ac.a.w=side;
}
}else if(ph==9.0){
pos.x+=side*RUN_SPEED*k*dt;
ac=act_at(ac,pos.x,gy);
if(pos.x<-40.0 || pos.x>view.x+40.0){return act_end(ac,2.0);}
}
return ac;
}
fn tree_turn()->f32{
let a=textureLoad(sc_state,vec2<i32>(4,0),0);
if(sc.reduced_motion>0.5 || a.x !=A_TREE || a.y !=7.0){return 0.0;}
return IDLE_SPIN;
}
fn tree_draw(ac:Act,seed:f32)->Draw{
let t=tree_read();
if(!t.ok){return draw_hidden();}
let k=tree_k(t);
let ph=ac.a.y;let tm=ac.a.z;let face=ac.a.w;let pos=act_pos(ac);let side=ac.g.x;
if(ph==0.0){
let g=select(WALK,RUN,ac.g.z>0.5);let st=select(WALK_STRIDE,RUN_STRIDE,ac.g.z>0.5);
return tree_stand(tree_gait(pos.x,face,g,st,k),tree_snap(pos.x,face,g,st,k),pos.y,face,k);
}
if(ph==9.0){
return tree_stand(tree_gait(pos.x,side,RUN,RUN_STRIDE,k),tree_snap(pos.x,side,RUN,RUN_STRIDE,k),pos.y,side,k);
}
if(ph==1.0){
let cyc=max(SIDE_STRIDE*k,0.5);
let f=SIDE.x+(floor(fract(ac.g.y/cyc)*SIDE.y+0.5)%SIDE.y);
var d=draw_new(f,vec2<f32>(pos.x,pos.y),vec2<f32>(50.0,29.0),side,k);
d.fy=-1.0;
return d;
}
if(ph==2.0 || ph==4.0 || ph==8.0){
let p0=ac.h.xy;
var p1=t.door;
if(ph==4.0){p1=tree_nap_pt(t)-vec2<f32>(0.0,49.0*k);}
if(ph==8.0){
let foot=tree_foot(t);
p1=vec2<f32>(foot.x+side*(tree_post_r(t)+26.0*k),tree_plate_y(t)-49.0*k);
}
let lift=min(10.0*k+0.35*abs(p0.y-p1.y)+0.15*abs(p0.x-p1.x),120.0*k);
return tree_leap(tm,p0,p1,face,lift,k);
}
if(ph==3.0){
var c=NOOK.x;
let bp=tm%5.0;
if(bp>3.9 && bp<4.9){c=NOOK.x+select(1.0,2.0,bp>4.15 && bp<4.45);}
var d=draw_new(c,t.door,vec2<f32>(85.0,70.0),face,k*1.3);
d.show=t.dv;
return d;
}
if(ph==5.0){
var cl=pose_at(3.0,pos.x,pos.y-30.0*k,tm,face,seed);
if(tm>=TREE_NAP){cl=pose_at(4.0,pos.x,pos.y-30.0*k,tm-TREE_NAP,face,seed);}
return tree_stand(cl,pos.x,pos.y,face,k);
}
if(ph==6.0){
return tree_stand(tree_gait(pos.x,face,WALK,WALK_STRIDE,k),pos.x,pos.y,face,k);
}
let c=tm%TREE_CYC;
var f=3.0;
if(c>=0.9 && c<TREE_KICK){f=0.0;}
else if(c>=TREE_KICK && c<TREE_KICK+0.125){f=1.0;}
else if(c>=TREE_KICK+0.125 && c<TREE_KICK+0.3){f=2.0;}
return tree_stand(TBAT.x+f,pos.x,pos.y,face,k);
}
fn tree_clip(ac:Act,p:vec2<f32>)->f32{
if(ac.a.y !=3.0){return 1.0;}
let t=tree_read();
let r=tree_door_r(t);
return 1.0-smoothstep(r-0.8,r+0.4,length(p-t.door));
}
fn toy_state(prev:vec4<f32>,kick:f32,dt:f32,on:bool)->vec4<f32>{
if(!on){return vec4<f32>(0.0);}
var a=prev.x;var w=prev.y+kick;
let n=clamp(i32(ceil(dt/R_H_SUB)),1,R_MAX_SUB);
let h=dt/f32(n);
for(var i=0;i<n;i++){
let thdd=-(R_GRAV/TOY_LEN)*sin(a)-R_DAMP*w;
w+=thdd*h;a+=w*h;
}
return vec4<f32>(clamp(a,-1.4,1.4),w,0.0,0.0);
}
fn toy_angle()->f32{
if(sc.reduced_motion>0.5){return 0.0;}
return textureLoad(sc_state,vec2<i32>(11,0),0).x+0.05*sin(sc.time*1.3);
}
fn toy_place()->ScSprite{
let t=tree_read();
let r=TOY_R*tree_k(t);
return ScSprite(vec4<f32>(t.hook.x-r,t.hook.y-r,2.0*r,2.0*r),u32(t.ok),0u);
}
fn toy_overlay(px:ScSpritePixel)->vec4<f32>{
let t=tree_read();
if(!t.ok){return vec4<f32>(0.0);}
let k=tree_k(t);
let box=toy_place().rect;
let th=toy_angle();
let l=(box.xy+px.uv*box.zw-t.hook)/k;
let c=cos(th);let s=sin(th);
let q=(vec2<f32>(85.0,8.0)+vec2<f32>(c*l.x+s*l.y,-s*l.x+c*l.y))/CELL_PT;
if(q.x<0.0 || q.y<0.0 || q.x>1.0 || q.y>1.0){return vec4<f32>(0.0);}
let swung=abs(textureLoad(sc_state,vec2<i32>(11,0),0).y)>1.5;
return sc_atlas_sample(cell(u32(TOY.x+select(0.0,1.0,swung))),q);
}
fn ring(stamp:f32)->f32{return(sc.time % 128.0 - stamp*128.0+128.0)% 128.0;}
fn stamp_ago(seconds:f32)->f32{return((sc.time - seconds)% 128.0+128.0)% 128.0 / 128.0;}
fn rnd(salt:f32)->f32{return fract(sin((sc.time % 977.0)*12.9898+salt*78.233)*43758.5453);}
fn groom_len()->f32{return 28.0/GROOM.z;}
fn stretch_len()->f32{return 15.0/STRETCH.z;}
const GETUP_LEN=1.0;
const POUNCE_LEN=1.98;
fn pounce_at(age:f32)->vec2<f32>{
var f=array<f32,15>(0.0,1.0,2.0,3.0,4.0,3.0,4.0,12.0,5.0,6.0,7.0,8.0,9.0,10.0,11.0);
var d=array<f32,15>(0.2,0.2,0.2,0.12,0.12,0.12,0.12,0.06,0.06,0.1,0.13,0.07,0.1,0.18,0.2);
var p=array<f32,15>(0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.62,0.88,1.0,1.0,1.0,1.0);
var t0=0.0;var p0=0.0;
for(var i=0u;i<15u;i++){
if(age<t0+d[i]){return vec2<f32>(f[i],mix(p0,p[i],(age-t0)/d[i]));}
t0+=d[i];p0=p[i];
}
return vec2<f32>(11.0,1.0);
}
fn state(px:ScStatePixel)->vec4<f32>{
if(px.texel.y>=1u){return hole_scan(px.texel);}
let v=view_pt();let s=cat_size();let k=s.x/170.0;
let clock=sc.time % 8.0;let clicks=f32(sc.clicks % 1024u);
var b=textureLoad(sc_state_prev,vec2<i32>(0,0),0);
var t=textureLoad(sc_state_prev,vec2<i32>(1,0),0);
var old=textureLoad(sc_state_prev,vec2<i32>(2,0),0);
var jump=textureLoad(sc_state_prev,vec2<i32>(3,0),0);
var dt=clamp((clock-t.x+8.0)%8.0,0.0,0.1);
if(sc.frame<0.5){
b=vec4<f32>((v.x-s.x*0.5-8.0)/v.x,2.0,0.0,-1.0);
t=vec4<f32>(clock,clicks,stamp_ago(0.0),stamp_ago(0.0));dt=0.0;
old.w=0.0;
jump=vec4<f32>(0.0,0.0,rnd(1.0),0.0);
}
var ac=act_load(true);
if(sc.frame<0.5){ac=act_zero();}
let tr=tree_read();
let ac_t0=ac.a.z;let ac_ph0=ac.a.y;let ac_a0=ac.a.x;
var toy=textureLoad(sc_state_prev,vec2<i32>(11,0),0);
if(sc.frame<0.5){toy=vec4<f32>(0.0);}
let pointer=sc.pointer/max(sc.scale,0.01);
let inside=all(sc.pointer>=vec2<f32>(0.0))&& all(sc.pointer<sc.size);
var empty=inside && sc.activity==0u;
for(var j=0u;j<cat_occupied_count();j++){
let r=cat_occupied(j);
if(all(pointer>=r.xy)&& all(pointer<=r.xy+r.zw)){empty=false;}
}
var quiet=0.0;
if((empty ||(inside && sc.settings.y>0.0))&& dt>0.0 && length(pointer-old.xy*v)<=18.0*dt+0.25){quiet=min(old.z+dt,4.0);}
var x=clamp((b.x+old.w/1024.0)*v.x,-s.x,v.x+s.x);
var mode=b.y;var age=min(b.z+dt,15.0);var face=b.w;
let moved=sc.frame<0.5 || length(pointer-old.xy*v)>3.0 || sc.activity !=0u || clicks !=t.y;
var idle_s=ac.m.x;var idle_f=ac.m.y;var flags=u32(ac.m.z);
if(moved){idle_s=0.0;idle_f=0.0;flags=flags & ~2u;}
else{
idle_f+=dt;
if(idle_f>=1.0){idle_f -=1.0;idle_s=min(idle_s+1.0,2000.0);}
}
var events=textureLoad(sc_state_prev,vec2<i32>(12,0),0);
let saved=sc_value(8u);let refused=sc_value(9u);
if(sc.frame<0.5){events=vec4<f32>(-1.0,-1.0,0.0,0.0);}
if(saved<0.0 || saved<events.x-0.02){events.z=0.0;}
if(refused<0.0 || refused<events.y-0.02){events.w=0.0;}
events.x=saved;events.y=refused;
let signal=sc_value(15u);
let previous_signal=textureLoad(sc_state_prev,vec2<i32>(15,0),0).x;
if(signal !=previous_signal && signal !=0.0){
if(ac.a.x !=A_CLIMB || ac.g.z<0.5){ac=act_zero();}mode=select(17.0,16.0,signal>0.0);age=0.0;
}
if((mode==16.0 || mode==17.0)&& age>3.0){mode=2.0;}
let energy=clamp(sc.settings.y,0.0,3.0);
let s_mode=mode;let s_age=age;let s_face=face;let s_x=x;let s_t=t;let s_jump=jump;
if(mode==0.0 && ring(t.w)>=80.0){
mode=1.0;x=-s.x;face=1.0;t.z=stamp_ago(0.0);jump.z=rnd(2.0);
}
let visit=ring(t.z);
let spot=free_spot(jump.z>0.5);
if(clicks !=t.y && sc.frame>0.5 && mode !=0.0){
mode=6.0;face=select(-1.0,1.0,x>v.x*0.5);
}
if(mode==3.0 && !free_at(x)){mode=4.0;}
if((mode==2.0 ||(mode>=10.0 && mode<=14.0))&& !free_at(x)){mode=1.0;}
if(mode>=7.0 && mode<=8.0 &&(!empty || quiet<0.5)){mode=1.0;}
if(mode==1.0){
if(spot<0.0){mode=5.0;face=1.0;}
else{
face=select(-1.0,1.0,spot>=x);
x+=clamp(spot-x,-WALK_SPEED*k*dt,WALK_SPEED*k*dt);
if(abs(spot-x)<1.0){mode=2.0;}
}
}
let afar=length(pointer-vec2<f32>(x,cat_y()+s.y*0.5))>=240.0;
if((mode==2.0 || mode==10.0)&& inside && afar && abs(pointer.x-x)>s.x*0.35){face=select(-1.0,1.0,pointer.x>=x);}
let r=rnd(4.0);
if(mode==2.0 && b.y==mode && age>(6.0+4.0*jump.z)/max(energy,0.25)){
let prey=x+face*s.x*1.5;
if(visit>30.0){mode=10.0;}
else if(r<0.1 && free_at(prey)&& free_at(prey+face*s.x*0.6)){mode=13.0;jump.y=prey/v.x;}
else if(r<0.4){mode=11.0;}
else if(r<0.75){mode=10.0;}
else{mode=12.0;}
}
if(mode==11.0 && b.y==mode && age>=groom_len()){mode=select(2.0,10.0,r<0.5);}
if(mode==10.0 && b.y==mode && age>8.0+6.0*jump.z){
if(visit>30.0 &&(energy==0.0 || quiet>=4.0)){mode=3.0;}else{mode=select(2.0,11.0,r<0.5);}
}
if(night_nap()&&(mode==2.0 || mode==10.0)&& visit>10.0 && quiet>=4.0){mode=3.0;}
if(energy>0.0 &&(mode==1.0 || mode==2.0)&& visit<14.0 && quiet>1.0 && abs(pointer.y-(cat_y()+s.y*0.5))<s.y*0.5){
let aim=pointer.x-select(-1.0,1.0,pointer.x>=x)*(s.x*0.5+12.0);
if(free_at(aim)){mode=8.0;jump.y=aim/v.x;jump.w=step(0.5,rnd(6.0));face=select(-1.0,1.0,pointer.x>=x);}
}
if(mode==8.0 && b.y==mode && age>1.2){
if(jump.w<0.5){
jump.x=x/v.x;
let reach=s.x*0.5;
let land=x+clamp(jump.y*v.x-x,-reach,reach);
if(free_at(land)){mode=9.0;jump.y=land/v.x;}else{mode=7.0;}
}else{mode=7.0;}
}
if(mode==7.0){
face=select(-1.0,1.0,jump.y*v.x>=x);
x+=clamp(jump.y*v.x-x,-WALK_SPEED*k*dt,WALK_SPEED*k*dt);
if(abs(jump.y*v.x-x)<1.0){mode=2.0;t.z=stamp_ago(20.0);}
}
if(mode==13.0){
x+=clamp(jump.y*v.x-x,-STALK_SPEED*k*dt,STALK_SPEED*k*dt);
if(abs(jump.y*v.x-x)<1.0){mode=9.0;jump.x=x/v.x;jump.y=(x+face*s.x*0.4)/v.x;}
}
if(mode==9.0){
let flight_age=select(0.0,age,b.y==mode);
x=mix(jump.x*v.x,jump.y*v.x,pounce_at(flight_age).y);
if(!free_at(x)){mode=1.0;}
if(flight_age>=POUNCE_LEN){mode=2.0;t.z=stamp_ago(20.0);}
}
if(mode==3.0 && energy>0.0 && visit>58.0){mode=4.0;}
if(mode==4.0 && b.y==mode && age>=GETUP_LEN){
if(free_at(x)&& spot>=0.0){mode=12.0;}
else{mode=select(1.0,5.0,visit>55.0 || spot<0.0);face=1.0;}
}
if(mode==12.0 && b.y==mode && age>=stretch_len()){
if(visit>55.0 || spot<0.0){mode=5.0;face=1.0;}else{mode=2.0;}
}
if(mode==5.0 || mode==6.0){
x+=face*select(WALK_SPEED,RUN_SPEED,mode==6.0)*k*dt;
if(x<-s.x*0.5 || x>v.x+s.x*0.5){mode=0.0;t.w=stamp_ago(0.0);}
}
let reacting=sc.reduced_motion<0.5 && ac.a.x==0.0 && sc.activity==0u && clicks==t.y && free_at(x);
if(reacting &&(mode==2.0 || mode==10.0)){
if(behaviour(2u)&& refused>=0.0 && refused<4.0 && events.w<0.5 && sc_value(10u)>=0.0 && sc_value(11u)>=0.0){
events.w=1.0;mode=14.0;
}else if(behaviour(1u)&& saved>=0.0 && saved<3.0 && events.z<0.5){
events.z=1.0;mode=12.0;
}else if(behaviour(4u)&& abs(sc_value(12u))>0.15){face=select(-1.0,1.0,sc_value(12u)>0.0);}
}
if(mode==14.0){
let point=vec2<f32>(sc_value(10u),sc_value(11u));
face=select(-1.0,1.0,point.x>=x);
if(!behaviour(2u)|| refused<0.0 || refused>=4.0 || !reacting){mode=2.0;}
else if(age<0.65 && length(point-vec2<f32>(x,floor_y()))<s.x*2.0){
let away=x-face*RUN_SPEED*k*dt;
if(free_at(away)){x=away;}
}
}
if(energy==0.0 && mode==2.0 && age>4.0){mode=3.0;}
if(mode==0.0 || mode==5.0 || mode==6.0){mode=1.0;}
let started_visit=b.y==0.0 && mode==1.0;
let button=save_rect();
if(button.z>0.0){
if(ac.a.x !=A_CLIMB || ac.q.z<0.5){ac=nudge_start(s_x,button);}
ac.q.x=clamp(button.x+button.z*0.5,s.x*0.5,v.x-s.x*0.5);
}else if(ac.a.x==A_CLIMB && ac.q.z>0.5){
ac.q.z=0.0;ac.q.y=0.0;
if(ac.g.w>1.5){ac=act_end(ac,1.0);}
}
if(ac.a.x !=0.0){mode=s_mode;age=s_age;face=s_face;x=s_x;t=s_t;jump=s_jump;}
let reduced=sc.reduced_motion>0.5;
if(reduced && ac.a.x !=0.0 && !(ac.a.x==A_CLIMB && ac.q.z>0.5)){ac=act_end(ac,2.0);}
else if(ac.a.x==A_CLIMB){
if(ac.q.z>0.5 ||(s_mode !=16.0 && s_mode !=17.0)){ac=climb_update(ac,dt,v);}
}
else if(ac.a.x==A_RIDE){
ac=ride_update(ac,pointer,dt,v,sc.activity !=0u || !inside);
}
else if(ac.a.x==A_HOLE){ac=hole_update(ac,dt);}
else if(ac.a.x==A_IDLE){ac=idle_update(ac,dt,v,moved);}
else if(ac.a.x==A_TREE){ac=tree_update(ac,dt,v,moved,tr);}
else if(!reduced){
let rs=ride_scale();let gy=floor_y();
if(started_visit){flags=flags & ~1u;}
let due=b.y==0.0 && idle_s>=IDLE_AFTER &&(flags & 2u)==0u;
let g=select(EDGE_NONE,edge_gizmo(),due && !tr.ok);
let roam=energy>0.0 && inside && mode !=16.0 && mode !=17.0 &&
(idle_s<1.0 || age>18.0/max(energy,0.25));
if(roam){
x=s_x;
ac=roam_start(x,pointer);
}else if(due && tr.ok){
ac=tree_start(tr,v);flags=flags | 2u;
}else if(g.z>0.0){
ac=idle_start(g,v);flags=flags | 2u;
}else if(started_visit){
let r7=rnd(7.0);
if(r7<0.2 && depth_ok()){ac=hole_start(hole_best(),v,rnd(8.0)<0.5);}
else if(r7<0.55 && sc.edge_count>0u){ac=climb_start(-s.x);}
}else if((mode==2.0 || mode==10.0)&& b.y==mode && quiet>0.5 &&(flags & 1u)==0u && visit<50.0
&& abs(pointer.x-x)<R_REACH_X*rs && pointer.y>gy-R_REACH_UP*rs && pointer.y<gy-62.0*rs){
ac=ride_start(act_zero(),x,pointer/rs,select(-1.0,1.0,pointer.x>=x));
flags=flags | 1u;
}
if(energy>0.0 && inside && ac.a.x==0.0 && mode !=16.0 && mode !=17.0 &&(idle_s<4.0 || idle_s>18.0/energy)){
var aim=clamp(pointer.x,s.x*0.5,v.x-s.x*0.5);
if(idle_s>18.0/energy){
aim=mix(s.x*0.5,v.x-s.x*0.5,step(0.5,fract(sc.time*energy/36.0)));
}
x=s_x;
if(free_at(aim)){
face=select(-1.0,1.0,aim>=x);
let speed=RUN_SPEED*k*(0.5+energy*0.25)*dt;
x+=clamp(aim-x,-speed,speed);
mode=select(6.0,2.0,abs(aim-x)<1.0);
}else{mode=2.0;}
}
if(ac.a.x !=0.0){mode=15.0;}
}
if(ac.a.x==0.0 && floor_obstacle(s_x,x).z>0.0){
let next=x;x=s_x;face=-face;mode=2.0;
if(!reduced && energy>0.0){ac=floor_cross(s_x,next);}
if(ac.a.x !=0.0){mode=15.0;}
}
if(ac.a.x==0.0 && ac.m.w !=0.0){
if(ac.m.w==1.0){mode=2.0;x=act_pos(ac).x;face=select(-1.0,1.0,ac.a.w>=0.0);}
else{mode=0.0;t.w=stamp_ago(0.0);}
age=0.0;b.y=mode;
}
if(energy==0.0 && ac.a.x==0.0 && idle_s>10.0 &&(mode==2.0 || mode==3.0 || mode==10.0)){
x=select(x,spot,spot>=0.0);
}
ac.m=vec4<f32>(idle_s,idle_f,f32(flags),0.0);
if(mode !=b.y){age=0.0;}
let xn=x/v.x;
let hi=floor(xn*1024.0)/1024.0;
if(px.texel.x==15u){return vec4<f32>(signal,0.0,0.0,0.0);}
if(px.texel.x==0u){return vec4<f32>(hi,mode,age,face);}
if(px.texel.x==1u){return vec4<f32>(clock,clicks,t.z,t.w);}
if(px.texel.x==2u){return vec4<f32>(pointer/v,quiet,(xn-hi)*1024.0);}
if(px.texel.x==3u){return jump;}
if(px.texel.x==4u){return ac.a;}
if(px.texel.x==5u){return ac.p;}
if(px.texel.x==6u){return ac.e;}
if(px.texel.x==7u){return ac.g;}
if(px.texel.x==8u){return ac.h;}
if(px.texel.x==9u){return ac.q;}
if(px.texel.x==10u){return ac.m;}
if(px.texel.x==11u){
var kick=0.0;
if(ac_a0==A_TREE && ac.a.x==A_TREE && ac_ph0==7.0 && ac.a.y==7.0){kick=tree_kick(ac_t0,ac.a.z,ac.a.w);}
return toy_state(toy,kick,dt,tr.ok && sc.reduced_motion<0.5);
}
if(px.texel.x==12u){return events;}
if(px.texel.x==13u || px.texel.x==14u){
var p=textureLoad(sc_state_prev,vec2<i32>(px.texel),0);
if(sc.frame<0.5 || !behaviour(8u)|| reduced){return vec4<f32>(0.0);}
if(p.z>0.5 && ring(p.y)>=4.0){p.z=0.0;}
let slot=13u+u32(floor((sc.time % 128.0)*2.0)% 2.0);
let walking=mode==1.0 || mode==5.0 || mode==6.0 || mode==7.0 || mode==13.0;
if(px.texel.x==slot && walking && ac.a.x==0.0 && free_at(x)&& abs(x-s_x)>0.001 &&(p.z<0.5 || ring(p.y)>=0.9)){
p=vec4<f32>(x/v.x,stamp_ago(0.0),1.0,0.0);
}
return p;
}
return vec4<f32>(0.0);
}
fn cat_x(b:vec4<f32>)->f32{
let o=textureLoad(sc_state,vec2<i32>(2,0),0);
return(b.x+o.w/1024.0)*view_pt().x;
}
fn snap(x:f32,face:f32,a:vec3<f32>,stride:f32)->f32{
let q=max(stride*cat_size().x/170.0,1.0)/a.y;
return floor(x*face/q+0.5)*q*face;
}
fn act_draw(ac:Act)->Draw{
let seed=textureLoad(sc_state,vec2<i32>(3,0),0).z;
if(ac.a.x==A_CLIMB){return climb_draw(ac,seed);}
if(ac.a.x==A_RIDE){return ride_draw(ac);}
if(ac.a.x==A_HOLE){return hole_draw(ac);}
if(ac.a.x==A_TREE){return tree_draw(ac,seed);}
return idle_draw(ac);
}
fn print_place(i:u32)->ScSprite{
let p=textureLoad(sc_state,vec2<i32>(i32(i)+11,0),0);
let k=cat_k();let x=p.x*view_pt().x;
let show=behaviour(8u)&& sc.reduced_motion<0.5 && p.z>0.5 && ring(p.y)<4.0 && free_at(x);
return ScSprite(vec4<f32>(x-12.0*k,floor_y()-5.0*k,24.0*k,10.0*k),u32(show),0u);
}
fn print_overlay(px:ScSpritePixel)->vec4<f32>{
let p=textureLoad(sc_state,vec2<i32>(i32(px.index)+11,0),0);
let a=(px.uv-vec2<f32>(0.25,0.3))/vec2<f32>(0.16,0.25);
let b=(px.uv-vec2<f32>(0.75,0.7))/vec2<f32>(0.16,0.25);
let oval=1.0-smoothstep(0.5,1.0,min(dot(a,a),dot(b,b)));
return vec4<f32>(mix(sc.bottom.rgb,sc.text.rgb,0.5),oval*0.16*max(0.0,1.0-ring(p.y)/4.0));
}
fn place(i:u32)->ScSprite{
if(i==1u){return toy_place();}
if(i==2u || i==3u){return print_place(i);}
if(i>3u){return ScSprite(vec4<f32>(0.0),0u,0u);}
let ac=act_load(false);
if(ac.a.x !=0.0 &&(sc.reduced_motion<0.5 ||(ac.a.x==A_CLIMB && ac.q.z>0.5))){
let d=act_draw(ac);
return ScSprite(draw_box(d),u32(d.show),u32(d.show && ac.a.x==A_CLIMB && ac.g.z>0.5));
}
let b=textureLoad(sc_state,vec2<i32>(0,0),0);let s=cat_size();
var x=cat_x(b);var show=b.y !=0.0;
if(sc.reduced_motion>0.5){x=free_spot(false);show=x>=0.0;}
else{
if(b.y==1.0 || b.y==5.0){x=snap(x,b.w,WALK,WALK_STRIDE);}
if(b.y==6.0){x=snap(x,b.w,RUN,RUN_STRIDE);}
if(b.y==7.0){x=snap(x,b.w,WALK,WALK_STRIDE);}
if(b.y==13.0){x=snap(x,b.w,STALK,STALK_STRIDE);}
if(b.y==2.0 || b.y==3.0 || b.y==4.0 || b.y==8.0 || b.y>=10.0){show=show && free_at(x);}
}
return ScSprite(vec4<f32>(x-s.x*0.5,cat_y(),s),u32(show),u32(show));
}
fn gait(x:f32,face:f32,a:vec3<f32>,stride:f32)->f32{
let cycle=max(stride*cat_size().x/170.0,1.0);
let ph=fract(x*face/cycle);
return a.x+(floor(ph*a.y+0.5)%a.y);
}
fn rest(first:f32,loop_frame:f32,blink0:f32,ears0:f32,flick0:f32,ear:f32,near:bool,seed:f32)->f32{
let t=sc.time;
if(near){
let fl=fract(t/2.6+seed);
if(fl<0.36){return first+flick0+min(floor(fl/0.12),2.0);}
return first+ears0+ear-1.0;
}
let bp=fract(t/9.0+seed*0.37)*9.0;
if(bp>6.0 && bp<7.2){
let q=min(floor((bp-6.0)/0.3),3.0);
var bi=q;
if(q==2.0){bi=1.0;}
if(q==3.0){bi=2.0;}
return first+blink0+bi;
}
return first+loop_frame;
}
fn pose(mode:f32,x:f32,age:f32,face:f32,seed:f32)->f32{
return pose_at(mode,x,cat_y()+cat_size().y*0.5,age,face,seed);
}
fn pose_at(mode:f32,x:f32,yc:f32,age:f32,face:f32,seed:f32)->f32{
let s=cat_size();let t=sc.time;
if(mode==16.0){return SIT.x+4.0;}
if(mode==17.0){return EAT.x+floor(age*EAT.z)%EAT.y;}
if(mode==14.0){
if(age<0.65 && length(vec2<f32>(sc_value(10u),sc_value(11u))-vec2<f32>(x,floor_y()))<s.x*2.0){return gait(x,-face,RUN,RUN_STRIDE);}
return rest(SIT.x,0.0,4.0,7.0,9.0,1.0,true,seed);
}
if((mode==2.0 || mode==10.0)&& behaviour(4u)&& abs(sc_value(12u))>0.15){return 161.0+floor(sc.time*3.0)%3.0;}
if(mode==1.0 || mode==5.0){return gait(x,face,WALK,WALK_STRIDE);}
if(mode==6.0){return gait(x,face,RUN,RUN_STRIDE);}
if(mode==7.0){return gait(x,face,WALK,WALK_STRIDE);}
if(mode==13.0){return gait(x,face,STALK,STALK_STRIDE);}
if(mode==9.0){
let pf=pounce_at(age).x;
return select(POUNCE.x+pf,POUNCE_PUSH.x,pf>11.5);
}
if(mode==4.0){return NAP.x+2.0-min(floor(age*3.0),2.0);}
if(mode==3.0){
if(age<1.5){return NAP.x+min(floor(age*2.0),2.0);}
let tp=fract(t/11.0+seed*0.5)*11.0;
if(tp<0.5){return NAP.x+7.0+(floor(tp*4.0)%2.0);}
return NAP.x+3.0+(floor(t*1.25)%4.0);
}
if(mode==11.0){
var g=array<f32,28>(0.0,0.0,1.0,2.0,3.0,2.0,3.0,2.0,3.0,7.0,4.0,5.0,6.0,5.0,4.0,5.0,6.0,5.0,4.0,7.0,3.0,2.0,8.0,8.0,0.0,0.0,0.0,0.0);
return GROOM.x+g[u32(min(floor(age*GROOM.z),27.0))];
}
if(mode==12.0){
var g=array<f32,15>(0.0,1.0,2.0,3.0,3.0,3.0,3.0,4.0,5.0,6.0,6.0,6.0,5.0,7.0,7.0);
return STRETCH.x+g[u32(min(floor(age*STRETCH.z),14.0))];
}
let pp=sc.pointer/max(sc.scale,0.01);
let inside=all(sc.pointer>=vec2<f32>(0.0))&& all(sc.pointer<sc.size);
let near=inside && length(pp-vec2<f32>(x,yc))<240.0;
let ear=select(2.0,1.0,(pp.x-x)*face>=0.0);
if(mode==10.0){
let q=floor(t*LOAF.z)%4.0;
return rest(LOAF.x,select(q,1.0,q==3.0),3.0,6.0,8.0,ear,near,seed);
}
return rest(SIT.x,floor(t*SIT.z)%4.0,4.0,7.0,9.0,ear,near,seed);
}
fn overlay(px:ScSpritePixel)->vec4<f32>{
if(px.index==2u || px.index==3u){return print_overlay(px);}
if(px.index==1u){return toy_overlay(px);}
let ac=act_load(false);
if(ac.a.x !=0.0 &&(sc.reduced_motion<0.5 ||(ac.a.x==A_CLIMB && ac.q.z>0.5))){
let d=act_draw(ac);
var c=draw_sample(d,px.uv);
if(d.occl && c.a>0.0 && depth_ok()){
let box=draw_box(d);
let vs=hole_visible(ac,d,box.xy+px.uv*box.zw);
c=vec4<f32>(c.rgb*vs.y,c.a)*vs.x;
}
if(ac.a.x==A_TREE){c=c*tree_clip(ac,draw_box(d).xy+px.uv*draw_box(d).zw);}
return c*d.fade;
}
let b=textureLoad(sc_state,vec2<i32>(0,0),0);
let j=textureLoad(sc_state,vec2<i32>(3,0),0);
var n=NAP.x+2.0;
if(sc.reduced_motion<0.5){n=pose(b.y,cat_x(b),b.z,b.w,j.z);}
var draw_face=b.w;
if(b.y==14.0 && b.z<0.65 && length(vec2<f32>(sc_value(10u),sc_value(11u))-vec2<f32>(cat_x(b),floor_y()))<cat_size().x*2.0){draw_face=-draw_face;}
var uv=px.uv;if(draw_face<0.0){uv.x=1.0-uv.x;}
return sc_atlas_sample(cell(u32(n)),uv);
}
