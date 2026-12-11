// Acts: the behaviours that take the cat over for a while (climb an edge, ride the pointer, hide in a hole,
// the idle visit to the view gizmo).  While an act runs the plain visit machine in pointer-cat.wgsl is paused
// and its saved values are put back, so with no act the cat behaves exactly as it always did.
//
// State grid (16 x 17 RGBA16F texels).  Row 0 is the machine; rows 1 to 16 are the hole scan (cat-hole.wgsl).
//   texels 0-3   the visit (see pointer-cat.wgsl)
//   texel 4  a   act (0 none, 1 climb, 2 ride, 3 hole, 4 idle visit), phase, seconds in the phase, facing
//   texel 5  p   x high, y high, x low, y low (a half drops the low part of a position, so it is kept apart)
//   texel 6  e   climb: the edge's rect | hole: left, right, top, bottom rim in depth texels | idle: the gizmo's rect
//   texel 7  g   climb: side, distance | ride: vx, vy, angle, spin | hole: plane at the centre, d/dx, d/dy, wall rate
//   texel 8  h   climb: leap from (x, y) to (x, y) | ride: arm stretch and rate, pointer velocity |
//                hole: row y, walk start x, stop x
//   texel 9  q   ride: the pointer a frame ago, high and low parts
//   texel 10 m   idle whole seconds, idle fraction of a second, flags, end code
//   texel 11     the cat tree's toy: angle, angular velocity (cat-tree.wgsl)
//   (act 5 is the cat tree visit, cat-tree.wgsl: a, p, and g as the climb; h the leap's start)
const A_CLIMB = 1.0;
const A_RIDE = 2.0;
const A_HOLE = 3.0;
const A_IDLE = 4.0;
const CELL_PT = vec2<f32>(170.0, 110.0);
const PI = 3.14159265;
const GRID_W = 16u;
const FLAG_RIDE = 1.0;     // this visit already had its ride
const FLAG_IDLE = 2.0;     // this idle spell already had its gizmo visit
const IDLE_AFTER = 300.0;  // seconds of an unchanged pointer before the idle visit
const IDLE_SPIN = 20.0;    // degrees per second asked of the host while the cat watches

struct Act {
    a: vec4<f32>,
    p: vec4<f32>,
    e: vec4<f32>,
    g: vec4<f32>,
    h: vec4<f32>,
    q: vec4<f32>,
    m: vec4<f32>,
}

fn act_load(prev: bool) -> Act {
    var r: Act;
    if (prev) {
        r.a = textureLoad(sc_state_prev, vec2<i32>(4,0),0); r.p = textureLoad(sc_state_prev, vec2<i32>(5,0),0);
        r.e = textureLoad(sc_state_prev, vec2<i32>(6,0),0); r.g = textureLoad(sc_state_prev, vec2<i32>(7,0),0);
        r.h = textureLoad(sc_state_prev, vec2<i32>(8,0),0); r.q = textureLoad(sc_state_prev, vec2<i32>(9,0),0);
        r.m = textureLoad(sc_state_prev, vec2<i32>(10,0),0);
    } else {
        r.a = textureLoad(sc_state, vec2<i32>(4,0),0); r.p = textureLoad(sc_state, vec2<i32>(5,0),0);
        r.e = textureLoad(sc_state, vec2<i32>(6,0),0); r.g = textureLoad(sc_state, vec2<i32>(7,0),0);
        r.h = textureLoad(sc_state, vec2<i32>(8,0),0); r.q = textureLoad(sc_state, vec2<i32>(9,0),0);
        r.m = textureLoad(sc_state, vec2<i32>(10,0),0);
    }
    return r;
}
fn act_zero() -> Act {
    var r: Act;
    r.a = vec4<f32>(0.0); r.p = vec4<f32>(0.0); r.e = vec4<f32>(0.0); r.g = vec4<f32>(0.0);
    r.h = vec4<f32>(0.0); r.q = vec4<f32>(0.0); r.m = vec4<f32>(0.0);
    return r;
}
// A position split into the part a half keeps and the rest (times 64).  The kept part is an integer (an even one from
// 2048 up), which a half holds exactly: no f16 builtin, which the host's validator does not allow.
fn split(v: f32) -> vec2<f32> {
    let hi = select(floor(v),floor(v*0.5)*2.0,abs(v) >= 2048.0);
    return vec2<f32>(hi,(v-hi)*64.0);
}
fn act_pos(r: Act) -> vec2<f32> { return vec2<f32>(r.p.x+r.p.z/64.0, r.p.y+r.p.w/64.0); }
fn act_at(r: Act, x: f32, y: f32) -> Act {
    var o = r; let sx = split(x); let sy = split(y);
    o.p = vec4<f32>(sx.x,sy.x,sx.y,sy.y);
    return o;
}
fn act_ph(r: Act, ph: f32) -> Act { var o = r; o.a.y = ph; o.a.z = 0.0; return o; }
// An act is over: the visit goes on sitting where the cat is (code 1) or the cat is gone (code 2).
fn act_end(r: Act, code: f32) -> Act { var o = r; o.a = vec4<f32>(0.0,0.0,0.0,r.a.w); o.m.w = code; return o; }

fn cat_k() -> f32 { return cat_size().x/170.0; }
// The ground line of the bottom strip, in view points.
fn floor_y() -> f32 { return cat_y()+GROUND*cat_k(); }
fn depth_ok() -> bool { let d = textureDimensions(sc_depth); return d.x > 1u && d.y > 1u; }

// What to draw this frame.  The sprite is drawn from the cell point `ac` placed at the world point `aw`,
// turned `rot` clockwise on screen about it, stretched `stretch` along the body, mirrored by fx and fy
// (+1 or -1), `kk` points to the cell point.  `occl` hides the parts behind the model (cat-hole.wgsl).
struct Draw {
    cell: f32,
    aw: vec2<f32>,
    ac: vec2<f32>,
    rot: f32,
    stretch: f32,
    fx: f32,
    fy: f32,
    kk: f32,
    show: bool,
    occl: bool,
    pp: vec2<f32>,
    fade: f32,
}
fn draw_new(cell: f32, aw: vec2<f32>, ac: vec2<f32>, fx: f32, kk: f32) -> Draw {
    return Draw(cell,aw,ac,0.0,1.0,fx,1.0,kk,true,false,vec2<f32>(0.0),1.0);
}
// A standing cell: the ground line on `gy`, the cat's centre at x.
fn draw_stand(cell: f32, x: f32, gy: f32, face: f32) -> Draw {
    return draw_new(cell,vec2<f32>(x,gy),vec2<f32>(85.0,GROUND),face,cat_k());
}
fn draw_hidden() -> Draw {
    var d = draw_new(0.0,vec2<f32>(0.0),vec2<f32>(85.0,GROUND),1.0,cat_k()); d.show = false; return d;
}
fn draw_box(d: Draw) -> vec4<f32> {
    let k = d.kk;
    if (d.rot == 0.0 && d.stretch == 1.0) {
        let left = d.aw.x-select(CELL_PT.x-d.ac.x,d.ac.x,d.fx > 0.0)*k;
        let top = d.aw.y-select(CELL_PT.y-d.ac.y,d.ac.y,d.fy > 0.0)*k;
        return vec4<f32>(left,top,CELL_PT.x*k,CELL_PT.y*k);
    }
    // turned or stretched: a square about the anchor that holds the farthest corner of the cell, stretched by
    // the most a cell is stretched (1.2).  Its size must not follow this frame's stretch: the host draws the box
    // it checked a frame ago, and the sprite is mapped from its size alone.
    let r = length(vec2<f32>(max(d.ac.x,CELL_PT.x-d.ac.x),max(d.ac.y,CELL_PT.y-d.ac.y)))*k*1.2;
    let side = min(2.0*r,256.0);
    return vec4<f32>(d.aw.x-side*0.5,d.aw.y-side*0.5,side,side);
}
// The colour of the sprite at a point of its box (uv 0..1), before any hiding.
fn draw_sample(d: Draw, uv: vec2<f32>) -> vec4<f32> {
    let box = draw_box(d);
    let l = (box.xy+uv*box.zw-d.aw)/d.kk;
    let c = cos(d.rot); let s = sin(d.rot);
    let r = vec2<f32>(c*l.x+s*l.y,-s*l.x+c*l.y);
    let q = (d.ac+vec2<f32>(d.fx*r.x,d.fy*r.y/d.stretch))/CELL_PT;
    if (q.x < 0.0 || q.y < 0.0 || q.x > 1.0 || q.y > 1.0) { return vec4<f32>(0.0); }
    return coat_sample(cell(u32(d.cell)),q);
}

// ---- the edges (RFC 0015 amendment 5): a stored rect is found again among this frame's edges ----
const EDGE_NONE = vec4<f32>(0.0);
// The edge whose outline is nearest to `r` (within 16 points all told), or a zero rect.
fn edge_find(r: vec4<f32>) -> vec4<f32> {
    var best = EDGE_NONE; var bd = 16.0;
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i);
        let d = dot(abs(e.rect-r),vec4<f32>(1.0));
        if (e.kind <= 2u && d < bd) { bd = d; best = e.rect; }
    }
    return best;
}
fn edge_gizmo() -> vec4<f32> {
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i);
        if (e.kind == 3u && e.rect.z > 8.0 && e.rect.w > 8.0) { return e.rect; }
    }
    return EDGE_NONE;
}

// Agent poses reuse the atlas's reach, tap, flight, and still sit cells.
const A_AGENT = 6.0;
const A_HAND_BACK = 7.0;
fn agent_draw(ac: Act) -> Draw {
    return draw_new(ac.e.x,act_pos(ac),ac.e.yz,ac.a.w,cat_k());
}
