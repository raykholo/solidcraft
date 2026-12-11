// The cat tree (a SolidCraft 3000 extension: the host's view navigator shows a small cat tree and gives the
// cat eight values with `sc_value(i)`, view points, already projected with the navigator's camera):
//   0 perch.x, 1 perch.y (centre of the perch's top face), 2 door.x, 3 door.y (centre of the condo's doorway),
//   4 door_visible (1 when the doorway faces the viewer), 5 hook.x, 6 hook.y (the toy's hook),
//   7 zu: view points per model millimetre along the screen-vertical (the projection of world Z); 0 or less
//     means "not given": the cat then guesses it from the perch-to-door distance.
// Every slot is -1 while the tree is hidden or off screen; then the cat ignores the tree completely.
//
// The tree model (mm): base plate 50 x 50 x 3; sisal post, diameter 11, z 3 to 14; condo cube z 14 to 54 with
// a round doorway (r 7, centre z 28.9) on its front; perch disc, top at z 60; a hook nub under the perch rim.
//   Post foot: perch + (0, 57 zu) (the post is short: the climb is one scramble).  Turning the view turns about the vertical, so
//   the post, the perch, and the foot always share a screen x.
//
// Scale: on the tree the cat is drawn TREE_K * zu view points per cell point (about 0.37 at the 200 point
// navigator and 0.18 at the 100 point one, against 0.66 at the default size: 0.56 and 0.28 of it), so a napping
// cat (about 100 cell points long) is about a perch long.  The cat follows the anchors every frame.
//
// This replaces the gizmo visit when the anchors are present (same idle rule: five minutes, once per spell).
//   ph 0 walk to the foot, 1 climb the post, 2 leap to the doorway (only if it faces us), 3 curl up in the condo
//   (head and paws in the doorway circle), 4 leap to the perch, 5 nap, 6 step to the toy, 7 bat the toy (the only
//   time idle_turn() is 20), 8 hop down (any input, or 45 s of batting), 9 trot off.
// The toy (a string and a small mouse, its own sprite, never clickable) hangs from the hook whenever the tree is
// there, even with no cat: still, with a gentle sway; the cat's swat sets it swinging as a damped pendulum
// (the ride's gravity and damping).  State texel 11: toy angle, angular velocity.
const A_TREE = 5.0;
const TREE_K = 0.27;
const TREE_FOOT_MM = 57.0;      // perch top (z 60) down to the post's foot (z 3)
const DOOR_R_MM = 7.0;         // the doorway's radius
const TREE_BAT_MAX = 45.0;
const TREE_NAP = 8.0;
const TREE_NOOK = 9.0;
const TREE_CYC = 2.4;          // the bat cycle: ready, cock, swat, through, ready
const TREE_KICK = 1.2;         // the swat starts this far into the cycle
const TOY_LEN = 54.0;          // pendulum length in cell points
const TOY_KICK = 4.5;          // rad/s a swat gives the toy
const TOY_R = 84.0;            // the toy's box: half a side, cell points
const TREE_PAW = vec2<f32>(43.0,-5.0);   // the swatting paw tip from the cat's centre and ground line, cell points
const TOY_MOUSE = 56.0;        // hook to the mouse's centre, cell points

struct Tree {
    ok: bool,
    perch: vec2<f32>,
    door: vec2<f32>,
    dv: bool,
    hook: vec2<f32>,
    zu: f32,
}
fn tree_read() -> Tree {
    var t: Tree;
    t.perch = vec2<f32>(sc_value(0u),sc_value(1u));
    t.door = vec2<f32>(sc_value(2u),sc_value(3u));
    t.hook = vec2<f32>(sc_value(5u),sc_value(6u));
    t.dv = sc_value(4u) > 0.5;
    t.ok = min(min(t.perch.x,t.perch.y),min(min(t.hook.x,t.hook.y),min(t.door.x,t.door.y))) > 0.5;   // -1 hides; 0 is a host that sends nothing
    var zu = sc_value(7u);
    if (zu <= 0.01) { zu = length(t.door-t.perch)/44.0; }
    t.zu = clamp(zu,0.05,6.0);
    return t;
}
fn tree_k(t: Tree) -> f32 { return TREE_K*t.zu; }
fn tree_foot(t: Tree) -> vec2<f32> { return t.perch+vec2<f32>(0.0,TREE_FOOT_MM*t.zu); }
// The ground line of the plate in front of the post, of the nap on the perch, of the crouch beside the toy.
fn tree_plate_y(t: Tree) -> f32 { return tree_foot(t).y+3.0*t.zu; }
fn tree_nap_pt(t: Tree) -> vec2<f32> { return vec2<f32>(t.perch.x,t.perch.y+3.5*t.zu); }
fn tree_toy_side(t: Tree) -> f32 { return select(1.0,-1.0,t.hook.x < t.perch.x-1.0); }
fn tree_mouse(t: Tree) -> vec2<f32> { return t.hook+vec2<f32>(0.0,TOY_MOUSE*tree_k(t)); }
fn tree_bat_pt(t: Tree, face: f32) -> vec2<f32> {
    let k = tree_k(t); let m = tree_mouse(t);
    return vec2<f32>(m.x-face*TREE_PAW.x*k,m.y-TREE_PAW.y*k);
}
fn tree_post_r(t: Tree) -> f32 { return 6.7*t.zu; }
fn tree_wall_x(t: Tree, side: f32) -> f32 { return t.perch.x+side*tree_post_r(t)*0.5; }
// The doorway circle, view points.
fn tree_door_r(t: Tree) -> f32 { return DOOR_R_MM*t.zu; }

fn tree_gait(x: f32, face: f32, a: vec3<f32>, stride: f32, k: f32) -> f32 {
    let cycle = max(stride*k,0.5);
    let ph = fract(x*face/cycle);
    return a.x+(floor(ph*a.y+0.5)%a.y);
}
fn tree_snap(x: f32, face: f32, a: vec3<f32>, stride: f32, k: f32) -> f32 {
    let q = max(stride*k,0.5)/a.y;
    return floor(x*face/q+0.5)*q*face;
}
fn tree_stand(cell_: f32, x: f32, gy: f32, face: f32, k: f32) -> Draw { return draw_new(cell_,vec2<f32>(x,gy),vec2<f32>(85.0,GROUND),face,k); }
// A leap from body centre p0 to p1, `lift` points high (the climb's leap with the tree's scale).
fn tree_leap(t: f32, p0: vec2<f32>, p1: vec2<f32>, face: f32, lift: f32, k: f32) -> Draw {
    if (t < LEAP_AIR) {
        let u = t/LEAP_AIR;
        let c = mix(p0,p1,u)-vec2<f32>(0.0,lift*sin(PI*u));
        return draw_new(POUNCE.x+select(7.0,6.0,u < 0.45),c,vec2<f32>(85.0,55.0),face,k);
    }
    let tt = t-LEAP_AIR;
    var f = 8.0;
    if (tt >= 0.08) { f = 9.0; }
    if (tt >= 0.20) { f = 10.0; }
    if (tt >= 0.40) { f = 11.0; }
    return draw_new(POUNCE.x+f,vec2<f32>(p1.x+face*39.0*k,p1.y+49.0*k),vec2<f32>(124.0,GROUND),face,k);
}

fn tree_start(t: Tree, view: vec2<f32>) -> Act {
    var ac = act_zero();
    let foot = tree_foot(t);
    let from_right = foot.x > view.x*0.5;
    let side = select(-1.0,1.0,from_right);
    ac.a = vec4<f32>(A_TREE,0.0,0.0,-side);
    ac = act_at(ac,select(-40.0,view.x+40.0,from_right),tree_plate_y(t));
    ac.g = vec4<f32>(side,0.0,0.0,0.0);   // side of the post, climbed height, trot (1) or walk (0)
    return ac;
}
fn tree_h(ac: Act, x0: f32, y0: f32) -> Act { var o = ac; o.h = vec4<f32>(x0,y0,0.0,0.0); return o; }
// Where the cat's body centre is now (for a leap that starts from it).
fn tree_centre(ac: Act, t: Tree) -> vec2<f32> {
    let k = tree_k(t); let pos = act_pos(ac);
    let ph = ac.a.y;
    if (ph == 1.0 || ph == 3.0) { return pos; }
    return vec2<f32>(pos.x,pos.y-49.0*k);
}
// The impulse a swat gives the toy when the cycle crosses its kick moment between t0 and t1.
fn tree_kick(a0: f32, a1: f32, face: f32) -> f32 {
    let c0 = a0%TREE_CYC; let c1 = a1%TREE_CYC;
    let crossed = (a1 > a0) && c0 < TREE_KICK && c1 >= TREE_KICK;
    return select(0.0,-TOY_KICK*face,crossed);
}

fn tree_update(ac0: Act, dt: f32, view: vec2<f32>, moved: bool, t: Tree) -> Act {
    var ac = ac0; let k = tree_k(t);
    if (sc.reduced_motion > 0.5 || !t.ok) { return act_end(ac,2.0); }
    var ph = ac.a.y; var pos = act_pos(ac);
    let side = ac.g.x;
    if (ph < 8.0 && moved) {
        // any input: hop down from where the cat is (a cat still walking in just goes away)
        if (ph == 0.0) { return act_end(ac,2.0); }
        let c = tree_centre(ac,t);
        let foot = tree_foot(t);
        let to = vec2<f32>(foot.x+side*(tree_post_r(t)+26.0*k),tree_plate_y(t)-49.0*k);
        ac = act_ph(ac,8.0);
        ac = tree_h(ac,c.x,c.y);
        ac.a.w = select(-1.0,1.0,to.x >= c.x);
        return ac;
    }
    ac.a.z += dt;
    let tm = ac.a.z; let face = ac.a.w;
    let stp = WALK_SPEED*k*dt;
    let gy = tree_plate_y(t);
    let wallx = tree_wall_x(t,side);
    if (ph == 0.0) {
        let foot = wallx+side*(55.0*k+4.0);
        if (ac.g.z == 0.0 && abs(foot-pos.x) > 160.0) { ac.g.z = 1.0; }
        let sp = select(WALK_SPEED,RUN_SPEED,ac.g.z > 0.5)*k*dt;
        pos.x += clamp(foot-pos.x,-sp,sp);
        ac = act_at(ac,pos.x,gy);
        ac.a.w = select(-1.0,1.0,foot >= pos.x);
        if (abs(foot-pos.x) < 1.0) {
            ac = act_ph(ac,1.0); ac.g.y = 0.0; ac.a.w = -side;
            ac = act_at(ac,wallx,gy-25.0*k);
        }
    } else if (ph == 1.0) {
        ac.g.y += stp;
        let top_a = t.door.y+25.0*k;   // one short scramble: up the (11 mm) post to the condo's front edge
        let y = gy-25.0*k-ac.g.y;
        ac = act_at(ac,wallx,y);
        if (y <= top_a || gy-25.0*k < top_a) {
            ac = act_at(ac,wallx,top_a);
            ac = tree_h(ac,wallx+side*50.0*k,top_a-26.0*k);
            if (t.dv) { ac = act_ph(ac,2.0); } else { ac = act_ph(ac,4.0); }
            ac.a.w = select(-1.0,1.0,select(t.perch.x,t.door.x,t.dv) >= wallx);
        }
    } else if (ph == 2.0) {
        pos = t.door;
        ac = act_at(ac,pos.x,pos.y);
        if (tm >= LEAP_AIR) { ac = act_ph(ac,3.0); ac = act_at(ac,t.door.x,t.door.y); }
    } else if (ph == 3.0) {
        ac = act_at(ac,t.door.x,t.door.y);
        if (tm >= TREE_NOOK) {
            ac = tree_h(ac,t.door.x,t.door.y);
            ac = act_ph(ac,4.0);
            ac.a.w = select(-1.0,1.0,t.perch.x >= t.door.x);
        }
    } else if (ph == 4.0) {
        let n = tree_nap_pt(t);
        ac = act_at(ac,n.x,n.y);
        if (tm >= LEAP_LEN) { ac = act_ph(ac,5.0); ac.a.w = tree_toy_side(t); }
    } else if (ph == 5.0) {
        let n = tree_nap_pt(t);
        ac = act_at(ac,n.x,n.y);
        if (tm >= TREE_NAP+1.0 && !night_nap()) { ac = act_ph(ac,6.0); }
    } else if (ph == 6.0) {
        let f = tree_toy_side(t);
        let b = tree_bat_pt(t,f);
        let d = b-pos;
        let l = length(d);
        pos += select(d,d/l*min(stp,l),l > 0.0001);
        ac = act_at(ac,pos.x,pos.y);
        ac.a.w = select(-1.0,1.0,d.x >= 0.0);
        if (l < 0.6) { ac = act_ph(ac,7.0); ac.a.w = f; ac = act_at(ac,b.x,b.y); }
    } else if (ph == 7.0) {
        let b = tree_bat_pt(t,face);
        ac = act_at(ac,b.x,b.y);
        if (tm >= TREE_BAT_MAX) {
            let c = tree_centre(ac,t); let foot = tree_foot(t);
            ac = tree_h(act_ph(ac,8.0),c.x,c.y);
            ac.a.w = select(-1.0,1.0,foot.x+side*(tree_post_r(t)+26.0*k) >= c.x);
        }
    } else if (ph == 8.0) {
        if (tm >= LEAP_LEN) {
            let foot = tree_foot(t);
            ac = act_at(act_ph(ac,9.0),foot.x+side*(tree_post_r(t)+26.0*k),gy);
            ac.a.w = side;
        }
    } else if (ph == 9.0) {
        pos.x += side*RUN_SPEED*k*dt;
        ac = act_at(ac,pos.x,gy);
        if (pos.x < -40.0 || pos.x > view.x+40.0) { return act_end(ac,2.0); }
    }
    return ac;
}
// idle_turn(): the view turns only while the cat bats the toy.
fn tree_turn() -> f32 {
    let a = textureLoad(sc_state,vec2<i32>(4,0),0);
    if (sc.reduced_motion > 0.5 || a.x != A_TREE || a.y != 7.0) { return 0.0; }
    return IDLE_SPIN;
}
fn tree_draw(ac: Act, seed: f32) -> Draw {
    let t = tree_read();
    if (!t.ok) { return draw_hidden(); }
    let k = tree_k(t);
    let ph = ac.a.y; let tm = ac.a.z; let face = ac.a.w; let pos = act_pos(ac); let side = ac.g.x;
    if (ph == 0.0) {
        let g = select(WALK,RUN,ac.g.z > 0.5); let st = select(WALK_STRIDE,RUN_STRIDE,ac.g.z > 0.5);
        return tree_stand(tree_gait(pos.x,face,g,st,k),tree_snap(pos.x,face,g,st,k),pos.y,face,k);
    }
    if (ph == 9.0) {
        return tree_stand(tree_gait(pos.x,side,RUN,RUN_STRIDE,k),tree_snap(pos.x,side,RUN,RUN_STRIDE,k),pos.y,side,k);
    }
    if (ph == 1.0) {
        let cyc = max(SIDE_STRIDE*k,0.5);
        let f = SIDE.x+(floor(fract(ac.g.y/cyc)*SIDE.y+0.5)%SIDE.y);
        var d = draw_new(f,vec2<f32>(pos.x,pos.y),vec2<f32>(50.0,29.0),side,k);
        d.fy = -1.0;
        return d;
    }
    if (ph == 2.0 || ph == 4.0 || ph == 8.0) {
        let p0 = ac.h.xy;
        var p1 = t.door;
        if (ph == 4.0) { p1 = tree_nap_pt(t)-vec2<f32>(0.0,49.0*k); }
        if (ph == 8.0) {
            let foot = tree_foot(t);
            p1 = vec2<f32>(foot.x+side*(tree_post_r(t)+26.0*k),tree_plate_y(t)-49.0*k);
        }
        let lift = min(10.0*k+0.35*abs(p0.y-p1.y)+0.15*abs(p0.x-p1.x),120.0*k);
        return tree_leap(tm,p0,p1,face,lift,k);
    }
    if (ph == 3.0) {
        // the cat in the doorway: the cell's point (85,70) on the doorway centre, drawn larger so the head fills the circle
        var c = NOOK.x;
        let bp = tm%5.0;
        if (bp > 3.9 && bp < 4.9) { c = NOOK.x+select(1.0,2.0,bp > 4.15 && bp < 4.45); }
        var d = draw_new(c,t.door,vec2<f32>(85.0,70.0),face,k*1.3);
        d.show = t.dv;
        return d;
    }
    if (ph == 5.0) {
        var cl = pose_at(3.0,pos.x,pos.y-30.0*k,tm,face,seed);
        if (tm >= TREE_NAP) { cl = pose_at(4.0,pos.x,pos.y-30.0*k,tm-TREE_NAP,face,seed); }
        return tree_stand(cl,pos.x,pos.y,face,k);
    }
    if (ph == 6.0) {
        return tree_stand(tree_gait(pos.x,face,WALK,WALK_STRIDE,k),pos.x,pos.y,face,k);
    }
    // 7: bat the toy
    let c = tm%TREE_CYC;
    var f = 3.0;
    if (c >= 0.9 && c < TREE_KICK) { f = 0.0; }
    else if (c >= TREE_KICK && c < TREE_KICK+0.125) { f = 1.0; }
    else if (c >= TREE_KICK+0.125 && c < TREE_KICK+0.3) { f = 2.0; }
    return tree_stand(TBAT.x+f,pos.x,pos.y,face,k);
}
// The doorway clip of the curled-up cat: 1 inside the circle, 0 outside (a soft edge a point wide).
fn tree_clip(ac: Act, p: vec2<f32>) -> f32 {
    if (ac.a.y != 3.0) { return 1.0; }
    let t = tree_read();
    let r = tree_door_r(t);
    return 1.0-smoothstep(r-0.8,r+0.4,length(p-t.door));
}

// ---- the toy ----
fn toy_state(prev: vec4<f32>, kick: f32, dt: f32, on: bool) -> vec4<f32> {
    if (!on) { return vec4<f32>(0.0); }
    var a = prev.x; var w = prev.y+kick;
    let n = clamp(i32(ceil(dt/R_H_SUB)),1,R_MAX_SUB);
    let h = dt/f32(n);
    for (var i = 0; i < n; i++) {
        let thdd = -(R_GRAV/TOY_LEN)*sin(a)-R_DAMP*w;
        w += thdd*h; a += w*h;
    }
    return vec4<f32>(clamp(a,-1.4,1.4),w,0.0,0.0);
}
fn toy_angle() -> f32 {
    if (sc.reduced_motion > 0.5) { return 0.0; }
    return textureLoad(sc_state,vec2<i32>(11,0),0).x+0.05*sin(sc.time*1.3);
}
fn toy_place() -> ScSprite {
    let t = tree_read();
    let r = TOY_R*tree_k(t);
    return ScSprite(vec4<f32>(t.hook.x-r,t.hook.y-r,2.0*r,2.0*r),u32(t.ok),0u);
}
fn toy_overlay(px: ScSpritePixel) -> vec4<f32> {
    let t = tree_read();
    if (!t.ok) { return vec4<f32>(0.0); }
    let k = tree_k(t);
    let box = toy_place().rect;
    let th = toy_angle();
    let l = (box.xy+px.uv*box.zw-t.hook)/k;
    let c = cos(th); let s = sin(th);
    let q = (vec2<f32>(85.0,8.0)+vec2<f32>(c*l.x+s*l.y,-s*l.x+c*l.y))/CELL_PT;
    if (q.x < 0.0 || q.y < 0.0 || q.x > 1.0 || q.y > 1.0) { return vec4<f32>(0.0); }
    let swung = abs(textureLoad(sc_state,vec2<i32>(11,0),0).y) > 1.5;
    return sc_atlas_sample(cell(u32(TOY.x+select(0.0,1.0,swung))),q);
}
