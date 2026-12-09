// Generated from art/atlas-layout.json by build.sh; do not edit.
const CELL = vec2<f32>(255.0, 165.0);
const COLS = 8u;
const WALK = vec3<f32>(0.0, 16.0, 32.0);
const WALK_SPEED = 63.636;
const WALK_STRIDE = 31.8180;
const RUN = vec3<f32>(16.0, 8.0, 42.0);
const RUN_SPEED = 227.273;
const RUN_STRIDE = 43.2901;
const STALK = vec3<f32>(24.0, 8.0, 21.0);
const STALK_SPEED = 36.364;
const STALK_STRIDE = 13.8530;
const POUNCE = vec3<f32>(32.0, 12.0, 10.0);
const SIT = vec3<f32>(44.0, 12.0, 4.0);
const LOAF = vec3<f32>(56.0, 11.0, 3.0);
const GROOM = vec3<f32>(67.0, 9.0, 5.0);
const STRETCH = vec3<f32>(76.0, 8.0, 5.0);
const NAP = vec3<f32>(84.0, 9.0, 4.0);
const POUNCE_PUSH = vec3<f32>(93.0, 1.0, 10.0);
const SIDE = vec3<f32>(94.0, 16.0, 32.0);
const SIDE_SPEED = 63.636;
const SIDE_STRIDE = 31.8180;
const CORNER = vec3<f32>(110.0, 4.0, 4.0);
const RIDE_NOTICE = vec3<f32>(114.0, 2.0, 4.0);
const RIDE_HOP = vec3<f32>(116.0, 4.0, 10.0);
const RIDE_DANGLE = vec3<f32>(120.0, 4.0, 6.0);
const RIDE_RELEASE = vec3<f32>(124.0, 1.0, 6.0);
const RIDE_TWIST = vec3<f32>(125.0, 6.0, 12.0);
const RIDE_LAND = vec3<f32>(131.0, 3.0, 8.0);
const RIDE_SHAKE = vec3<f32>(134.0, 6.0, 12.0);
const PEER = vec3<f32>(140.0, 3.0, 4.0);
const DUCK = vec3<f32>(143.0, 5.0, 10.0);
const TAIL_UP = vec3<f32>(148.0, 4.0, 6.0);
const PEEK = vec3<f32>(152.0, 5.0, 4.0);
const BAT = vec3<f32>(157.0, 4.0, 8.0);
const WATCH = vec3<f32>(161.0, 3.0, 3.0);
const FLICK = vec3<f32>(164.0, 3.0, 6.0);
// Shared by animated and still overlays. Occupied rects are xy/width/height, points.
fn view_pt() -> vec2<f32> { return max(sc.size / max(sc.scale, 0.01), vec2<f32>(1.0)); }
fn cat_size() -> vec2<f32> { return vec2<f32>(170.0, 110.0)*clamp(sc.settings.x, 0.25, 1.5); }
fn cat_y() -> f32 { return max(0.0, view_pt().y-cat_size().y-8.0); }
fn free_at(x: f32) -> bool {
    let s = cat_size(); let v = view_pt(); let y = cat_y();
    if (x-s.x*0.5 < 0.0 || x+s.x*0.5 > v.x || s.y+8.0 > v.y) { return false; }
    for (var j = 0u; j < min(sc.occupied_count, 8u); j++) {
        let r = sc.occupied[j];
        if (x+s.x*0.5 > r.x-8.0 && x-s.x*0.5 < r.x+r.z+8.0 && y+s.y > r.y-8.0 && y < r.y+r.w+8.0) { return false; }
    }
    return true;
}
// Every interval has a candidate at a view edge or an inflated rectangle edge.  With `beside` set, the spot
// next to a panel that reaches into the strip (a toolbar edge, say) comes first, when one is free.
fn free_spot(beside: bool) -> f32 {
    let half = cat_size().x*0.5;
    let y = cat_y(); let sy = cat_size().y;
    if (beside) {
        for (var j = 0u; j < min(sc.occupied_count, 8u); j++) {
            let r = sc.occupied[j];
            if (r.y < y+sy && r.y+r.w > y) {
                let left = r.x-8.0-half; let right = r.x+r.z+8.0+half;
                if (free_at(left)) { return left; }
                if (free_at(right)) { return right; }
            }
        }
    }
    if (free_at(view_pt().x*0.5)) { return view_pt().x*0.5; }
    if (free_at(half)) { return half; }
    if (free_at(view_pt().x-half)) { return view_pt().x-half; }
    for (var j = 0u; j < min(sc.occupied_count, 8u); j++) {
        let r = sc.occupied[j];
        let left = r.x-8.0-half; let right = r.x+r.z+8.0+half;
        if (free_at(left)) { return left; }
        if (free_at(right)) { return right; }
    }
    return -1.0;
}
fn cell(n: u32) -> vec4<f32> {
    return vec4<f32>(vec2<f32>(f32(n % COLS), f32(n / COLS))*CELL, CELL);
}
// RGBA16F state texels (half floats, so nothing is accumulated past what a half can hold):
//   0: x (high part, normalized), mode, age in the mode (s, capped at 15), facing
//   1: clock (s mod 8), clicks, visit stamp, wait stamp (a stamp is seconds mod 128, divided by 128)
//   2: normalized pointer, quiet time, x (low part: what the half dropped, times 1024)
//   3: pounce/approach start x (normalized), target x (normalized), visit seed, pointer reaction (0 pounce, 1 walk over)
// Modes: 0 hidden, 1 walk, 2 sit, 3 nap, 4 get up, 5 leave, 6 flee (trot), 7 walk over to the pointer,
//        8 watch the pointer, 9 pounce (notice, crouch, wiggle, launch, flight, landing, settle),
//        10 loaf, 11 groom, 12 stretch, 13 stalk (a rare hunt of nothing in particular).
// The pointer, resting low in an empty view: the cat sits and watches it (ears, tail), then either a
// short pounce or a plain walk over; once a visit.
// A visit: walk in (sometimes to a spot beside a panel edge) -> sit -> groom, loaf or stretch in turns ->
// nap after a long idle -> get up, stretch, walk out.  Ears turn toward a near pointer, the tail flicks and
// it gives an occasional slow blink while it sits or loafs; those are chosen when drawing.
// Walking, trotting and stalking pick the frame from the distance travelled, so a planted paw
// stays put on the ground at any speed, size or frame rate.
fn ring(stamp: f32) -> f32 { return (sc.time % 128.0 - stamp*128.0 + 128.0) % 128.0; }
fn stamp_ago(seconds: f32) -> f32 { return ((sc.time - seconds) % 128.0 + 128.0) % 128.0 / 128.0; }
fn rnd(salt: f32) -> f32 { return fract(sin((sc.time % 977.0)*12.9898 + salt*78.233)*43758.5453); }
fn groom_len() -> f32 { return 28.0/GROOM.z; }
fn stretch_len() -> f32 { return 15.0/STRETCH.z; }
const GETUP_LEN = 1.0;
// The pounce, phase by phase (art/make_cat.py POUNCE_TIMING): frame, seconds, how far along the leap
// the cat is at the end of it.  The anticipation is slow, the launch and flight fast, then it settles.
const POUNCE_LEN = 1.98;
fn pounce_at(age: f32) -> vec2<f32> {
    var f = array<f32,15>(0.0,1.0,2.0,3.0,4.0,3.0,4.0,12.0,5.0,6.0,7.0,8.0,9.0,10.0,11.0);
    var d = array<f32,15>(0.2,0.2,0.2,0.12,0.12,0.12,0.12,0.06,0.06,0.1,0.13,0.07,0.1,0.18,0.2);
    var p = array<f32,15>(0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.62,0.88,1.0,1.0,1.0,1.0);
    var t0 = 0.0; var p0 = 0.0;
    for (var i = 0u; i < 15u; i++) {
        if (age < t0+d[i]) { return vec2<f32>(f[i],mix(p0,p[i],(age-t0)/d[i])); }
        t0 += d[i]; p0 = p[i];
    }
    return vec2<f32>(11.0,1.0);
}
fn state(px: ScStatePixel) -> vec4<f32> {
    let v = view_pt(); let s = cat_size(); let k = s.x/170.0;
    let clock = sc.time % 8.0; let clicks = f32(sc.clicks % 1024u);
    var b = textureLoad(sc_state_prev, vec2<i32>(0,0),0);
    var t = textureLoad(sc_state_prev, vec2<i32>(1,0),0);
    var old = textureLoad(sc_state_prev, vec2<i32>(2,0),0);
    var jump = textureLoad(sc_state_prev, vec2<i32>(3,0),0);
    var dt = clamp((clock-t.x+8.0)%8.0,0.0,0.1);
    if (sc.frame < 0.5) {
        b = vec4<f32>(-s.x/v.x,1.0,0.0,1.0);
        t = vec4<f32>(clock,clicks,stamp_ago(0.0),stamp_ago(0.0)); dt = 0.0;
        old.w = 0.0;
        jump = vec4<f32>(0.0,0.0,rnd(1.0),0.0);
    }
    let pointer = sc.pointer/max(sc.scale,0.01);
    let inside = all(sc.pointer >= vec2<f32>(0.0)) && all(sc.pointer < sc.size);
    var empty = inside && sc.activity == 0u;
    for (var j = 0u; j < min(sc.occupied_count,8u); j++) {
        let r = sc.occupied[j];
        if (all(pointer >= r.xy) && all(pointer <= r.xy+r.zw)) { empty = false; }
    }
    var quiet = 0.0;
    if (empty && dt > 0.0 && length(pointer-old.xy*v) <= 18.0*dt+0.25) { quiet = min(old.z+dt,4.0); }
    var x = clamp((b.x+old.w/1024.0)*v.x,-s.x,v.x+s.x);
    var mode = b.y; var age = min(b.z+dt,15.0); var face = b.w;
    if (mode == 0.0 && ring(t.w) >= 80.0) {
        mode = 1.0; x = -s.x; face = 1.0; t.z = stamp_ago(0.0); jump.z = rnd(2.0);
    }
    let visit = ring(t.z);
    // Some visits end beside the edge of a panel instead of in the middle of the strip.
    let spot = free_spot(jump.z > 0.5);
    if (clicks != t.y && sc.frame > 0.5 && mode != 0.0) {
        mode = 6.0; face = select(-1.0,1.0,x > v.x*0.5);
    }
    // Invalid resting places wake immediately; no overlap is drawn during relocation.
    if (mode == 3.0 && !free_at(x)) { mode = 4.0; }
    if ((mode == 2.0 || mode >= 10.0) && !free_at(x)) { mode = 1.0; }
    if (mode >= 7.0 && mode <= 8.0 && (!empty || quiet < 0.5)) { mode = 1.0; }
    if (mode == 1.0) {
        if (spot < 0.0) { mode = 5.0; face = 1.0; }
        else {
            face = select(-1.0,1.0,spot >= x);
            x += clamp(spot-x,-WALK_SPEED*k*dt,WALK_SPEED*k*dt);
            if (abs(spot-x) < 1.0) { mode = 2.0; }
        }
    }
    // Resting: then move on to the next idle behaviour.
    // (A near pointer only turns the ears, see pose(); the cat turns round only for one farther off.)
    let afar = length(pointer-vec2<f32>(x,cat_y()+s.y*0.5)) >= 240.0;
    if ((mode == 2.0 || mode == 10.0) && inside && afar && abs(pointer.x-x) > s.x*0.35) { face = select(-1.0,1.0,pointer.x >= x); }
    let r = rnd(4.0);
    if (mode == 2.0 && b.y == mode && age > 6.0+4.0*jump.z) {
        let prey = x+face*s.x*1.5;
        if (visit > 30.0) { mode = 10.0; }
        else if (r < 0.1 && free_at(prey) && free_at(prey+face*s.x*0.6)) { mode = 13.0; jump.y = prey/v.x; }
        else if (r < 0.4) { mode = 11.0; }
        else if (r < 0.75) { mode = 10.0; }
        else { mode = 12.0; }
    }
    if (mode == 11.0 && b.y == mode && age >= groom_len()) { mode = select(2.0,10.0,r < 0.5); }
    if (mode == 10.0 && b.y == mode && age > 8.0+6.0*jump.z) {
        if (visit > 30.0) { mode = 3.0; } else { mode = select(2.0,11.0,r < 0.5); }
    }
    // One optional play per visit, early on, only within the bottom strip.
    if ((mode == 1.0 || mode == 2.0) && visit < 14.0 && quiet > 1.0 && abs(pointer.y-(cat_y()+s.y*0.5)) < s.y*0.5) {
        let aim = pointer.x-select(-1.0,1.0,pointer.x >= x)*(s.x*0.5+12.0);
        if (free_at(aim)) { mode = 8.0; jump.y = aim/v.x; jump.w = step(0.5,rnd(6.0)); face = select(-1.0,1.0,pointer.x >= x); }
    }
    // Watch for a moment, then pounce (a short one: never more than two body lengths) or walk over.
    if (mode == 8.0 && b.y == mode && age > 1.2) {
        if (jump.w < 0.5) {
            jump.x = x/v.x;
            let reach = s.x*0.5;   // about 1.5-2 body lengths
            let land = x+clamp(jump.y*v.x-x,-reach,reach);
            if (free_at(land)) { mode = 9.0; jump.y = land/v.x; } else { mode = 7.0; }
        } else { mode = 7.0; }
    }
    if (mode == 7.0) {
        face = select(-1.0,1.0,jump.y*v.x >= x);
        x += clamp(jump.y*v.x-x,-WALK_SPEED*k*dt,WALK_SPEED*k*dt);
        if (abs(jump.y*v.x-x) < 1.0) { mode = 2.0; t.z = stamp_ago(20.0); }
    }
    // The rare hunt: a slow stalk forward, a wiggle, a small pounce, then sit again.
    if (mode == 13.0) {
        x += clamp(jump.y*v.x-x,-STALK_SPEED*k*dt,STALK_SPEED*k*dt);
        if (abs(jump.y*v.x-x) < 1.0) { mode = 9.0; jump.x = x/v.x; jump.y = (x+face*s.x*0.4)/v.x; }
    }
    if (mode == 9.0) {
        let flight_age = select(0.0,age,b.y == mode);
        x = mix(jump.x*v.x,jump.y*v.x,pounce_at(flight_age).y);
        if (!free_at(x)) { mode = 1.0; }
        if (flight_age >= POUNCE_LEN) { mode = 2.0; t.z = stamp_ago(20.0); }
    }
    if (mode == 3.0 && visit > 58.0) { mode = 4.0; }
    if (mode == 4.0 && b.y == mode && age >= GETUP_LEN) {
        if (free_at(x) && spot >= 0.0) { mode = 12.0; }
        else { mode = select(1.0,5.0,visit > 55.0 || spot < 0.0); face = 1.0; }
    }
    if (mode == 12.0 && b.y == mode && age >= stretch_len()) {
        if (visit > 55.0 || spot < 0.0) { mode = 5.0; face = 1.0; } else { mode = 2.0; }
    }
    if (mode == 5.0 || mode == 6.0) {
        x += face*select(WALK_SPEED,RUN_SPEED,mode == 6.0)*k*dt;
        if (x < -s.x*0.5 || x > v.x+s.x*0.5) { mode = 0.0; t.w = stamp_ago(0.0); }
    }
    if (mode != b.y) { age = 0.0; }
    // x is stored as a half plus the remainder the half dropped, so a slow step is not rounded away.
    let xn = x/v.x;
    let hi = unpack2x16float(pack2x16float(vec2<f32>(xn,0.0))).x;
    if (px.texel.x == 0u) { return vec4<f32>(hi,mode,age,face); }
    if (px.texel.x == 1u) { return vec4<f32>(clock,clicks,t.z,t.w); }
    if (px.texel.x == 2u) { return vec4<f32>(pointer/v,quiet,(xn-hi)*1024.0); }
    return jump;
}
fn cat_x(b: vec4<f32>) -> f32 {
    let o = textureLoad(sc_state,vec2<i32>(2,0),0);
    return (b.x+o.w/1024.0)*view_pt().x;
}
// The sprite steps along in whole frames of the gait, so a planted paw is exactly still on the ground.
fn snap(x: f32, face: f32, a: vec3<f32>, stride: f32) -> f32 {
    let q = max(stride*cat_size().x/170.0,1.0)/a.y;
    return floor(x*face/q+0.5)*q*face;
}
fn place(i: u32) -> ScSprite {
    let b = textureLoad(sc_state,vec2<i32>(0,0),0); let s = cat_size();
    var x = cat_x(b); var show = b.y != 0.0;
    if (sc.reduced_motion > 0.5) { x = free_spot(false); show = x >= 0.0; }
    else {
        if (b.y == 1.0 || b.y == 5.0) { x = snap(x,b.w,WALK,WALK_STRIDE); }
        if (b.y == 6.0) { x = snap(x,b.w,RUN,RUN_STRIDE); }
        if (b.y == 7.0) { x = snap(x,b.w,WALK,WALK_STRIDE); }
        if (b.y == 13.0) { x = snap(x,b.w,STALK,STALK_STRIDE); }
        if (b.y == 2.0 || b.y == 3.0 || b.y == 4.0 || b.y == 8.0 || b.y >= 10.0) { show = show && free_at(x); }
    }
    return ScSprite(vec4<f32>(x-s.x*0.5,cat_y(),s),u32(show),u32(show));
}
// Frame of a gait cycle from the distance travelled in the facing direction.
fn gait(x: f32, face: f32, a: vec3<f32>, stride: f32) -> f32 {
    let cycle = max(stride*cat_size().x/170.0,1.0);
    let ph = fract(x*face/cycle);
    return a.x+(floor(ph*a.y+0.5)%a.y);
}
// Sit and loaf share the idle behaviours; only the cell offsets differ.  A near pointer turns the ears
// toward it (ear 1 front, 2 back) and now and then flicks the tail; otherwise the cat breathes and,
// once in a while, gives a slow blink.
fn rest(first: f32, loop_frame: f32, blink0: f32, ears0: f32, flick0: f32, ear: f32, near: bool, seed: f32) -> f32 {
    let t = sc.time;
    if (near) {
        let fl = fract(t/2.6+seed);
        if (fl < 0.36) { return first+flick0+min(floor(fl/0.12),2.0); }
        return first+ears0+ear-1.0;
    }
    let bp = fract(t/9.0+seed*0.37)*9.0;
    if (bp > 6.0 && bp < 7.2) {
        let q = min(floor((bp-6.0)/0.3),3.0);
        var bi = q;
        if (q == 2.0) { bi = 1.0; }
        if (q == 3.0) { bi = 2.0; }
        return first+blink0+bi;
    }
    return first+loop_frame;
}
fn pose(mode: f32, x: f32, age: f32, face: f32, seed: f32) -> f32 {
    let s = cat_size(); let t = sc.time;
    if (mode == 1.0 || mode == 5.0) { return gait(x,face,WALK,WALK_STRIDE); }
    if (mode == 6.0) { return gait(x,face,RUN,RUN_STRIDE); }
    if (mode == 7.0) { return gait(x,face,WALK,WALK_STRIDE); }
    if (mode == 13.0) { return gait(x,face,STALK,STALK_STRIDE); }
    if (mode == 9.0) {
        let pf = pounce_at(age).x;
        // pounce frame 12 (the early push) lives in the spare cell after nap
        return select(POUNCE.x+pf,POUNCE_PUSH.x,pf > 11.5);
    }
    if (mode == 4.0) { return NAP.x+2.0-min(floor(age*3.0),2.0); }
    if (mode == 3.0) {
        if (age < 1.5) { return NAP.x+min(floor(age*2.0),2.0); }
        let tp = fract(t/11.0+seed*0.5)*11.0;
        if (tp < 0.5) { return NAP.x+7.0+(floor(tp*4.0)%2.0); }
        return NAP.x+3.0+(floor(t*1.25)%4.0);
    }
    if (mode == 11.0) {
        var g = array<f32,28>(0.0,0.0,1.0,2.0,3.0,2.0,3.0,2.0,3.0,7.0,4.0,5.0,6.0,5.0,4.0,5.0,6.0,5.0,4.0,7.0,3.0,2.0,8.0,8.0,0.0,0.0,0.0,0.0);
        return GROOM.x+g[u32(min(floor(age*GROOM.z),27.0))];
    }
    if (mode == 12.0) {
        var g = array<f32,15>(0.0,1.0,2.0,3.0,3.0,3.0,3.0,4.0,5.0,6.0,6.0,6.0,5.0,7.0,7.0);
        return STRETCH.x+g[u32(min(floor(age*STRETCH.z),14.0))];
    }
    let pp = sc.pointer/max(sc.scale,0.01);
    let inside = all(sc.pointer >= vec2<f32>(0.0)) && all(sc.pointer < sc.size);
    let near = inside && length(pp-vec2<f32>(x,cat_y()+s.y*0.5)) < 240.0;
    let ear = select(2.0,1.0,(pp.x-x)*face >= 0.0);
    if (mode == 10.0) {
        let q = floor(t*LOAF.z)%4.0;
        return rest(LOAF.x,select(q,1.0,q == 3.0),3.0,6.0,8.0,ear,near,seed);
    }
    return rest(SIT.x,floor(t*SIT.z)%4.0,4.0,7.0,9.0,ear,near,seed);
}
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    let b = textureLoad(sc_state,vec2<i32>(0,0),0);
    let j = textureLoad(sc_state,vec2<i32>(3,0),0);
    var n = NAP.x+2.0;
    if (sc.reduced_motion < 0.5) { n = pose(b.y,cat_x(b),b.z,b.w,j.z); }
    var uv = px.uv; if (b.w < 0.0) { uv.x = 1.0-uv.x; }
    return sc_atlas_sample(cell(u32(n)),uv);
}
