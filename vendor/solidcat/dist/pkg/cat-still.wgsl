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
fn place(i:u32)->ScSprite{
let x=free_spot(false);let s=cat_size();
return ScSprite(vec4<f32>(x-s.x*0.5,cat_y(),s),u32(x>=0.0),u32(x>=0.0));
}
fn overlay(px:ScSpritePixel)->vec4<f32>{
return sc_atlas_sample(cell(u32(NAP.x+2.0)),px.uv);
}
