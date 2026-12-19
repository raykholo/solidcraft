// Pointer ride: the cat hops onto a resting pointer, hangs from it by its front paws and swings as the pointer
// moves; a hard jiggle tears it loose and it falls, turns upright in the air (the righting twist) and lands on
// its feet every time, then shakes itself off.  Needs only the pointer and the state grid.
//
// Everything here is computed in "ride units": view points divided by the size setting over .66, so the
// cat's gravity, swing, and reach scale with its size.  The physics are the study's (v8-ride/physics.py), and
// tests/test_ride.py runs its 200 random throws against a Python mirror of this code.
//   ph 1 notice, 2 hop, 3 dangle, 4 fall, 5 land, 6 shake.  Slots (15): ph, t, x, y, vx, vy, a, w, s, sv,
//   previous pointer x, y, filtered pointer velocity x, y, face.
const R_GRAV = 1300.;
const R_DAMP = .9;
const R_KSPRING = 700.;
const R_DSPRING = 13.;
const R_BODY_D = 23.826;      // grip to body centre when hanging
const R_BODY_DX = -1.65;
const R_COM_L = 26.826;       // pendulum length
const R_S_MIN = -5.3652;
const R_S_MAX = 13.413;
const R_THETA_MAX = 1.2;
const R_STRETCH_MAX = 1.2;
const R_A_BREAK = 9000.;     // filtered pointer acceleration (pt/s^2) that tears the cat loose
const R_V_TAU = .04;
const R_FEET_DY = 25.08;      // twist pivot to the soles at landing
const R_STAND_H = 17.49;
const R_HALF_W = 30.;
const R_TAU_REACT = .10;
const R_TAU_END = .42;       // the twist is done (angle exactly 0) from here on
const R_TAU_LAND = .46;      // earliest touch-down, so a short drop glides until the twist is finished
const R_TUMBLE = 1.5;
const R_T_NOTICE = .7;
const R_T_PUSH = .08;
const R_T_FLY = .38;
const R_T_CATCH = .18;
const R_T_LAND = .30;
const R_T_SHAKE = .90;
const R_REACH_X = 150.;
const R_REACH_UP = 125.;
const R_HOLD_MAX = 20.;      // seconds it hangs on before it lets go by itself
const R_H_SUB = .0083333;
const R_MAX_SUB = 12;

struct RideS {
    ph: f32, t: f32, x: f32, y: f32, vx: f32, vy: f32, a: f32, w: f32, s: f32, sv: f32,
    ppx: f32, ppy: f32, pvx: f32, pvy: f32, face: f32,
}
fn ride_scale() -> f32 { return cat_k()/.66; }
fn wrap_pi(a: f32) -> f32 { return a-2.*PI*floor((a+PI)/(2.*PI)); }
fn ride_unpack(ac: Act) -> RideS {
    let p = act_pos(ac); let pp = vec2f(ac.q.x+ac.q.z/64.,ac.q.y+ac.q.w/64.);
    return RideS(ac.a.y,ac.a.z,p.x,p.y,ac.g.x,ac.g.y,ac.g.z,ac.g.w,ac.h.x,ac.h.y,pp.x,pp.y,ac.h.z,ac.h.w,ac.a.w);
}
fn ride_pack(ac: Act, r: RideS) -> Act {
    var o = act_at(ac,r.x,r.y);
    let sp = split(r.ppx); let sq = split(r.ppy);
    o.a = vec4f(A_RIDE,r.ph,r.t,r.face);
    o.g = vec4f(r.vx,r.vy,r.a,r.w);
    o.h = vec4f(r.s,r.sv,r.pvx,r.pvy);
    o.q = vec4f(sp.x,sq.x,sp.y,sq.y);
    return o;
}
// A cat that has just noticed a pointer: standing on the floor at x (world points), the pointer at `pt`.
fn ride_start(ac: Act, x: f32, pt: vec2f, face: f32) -> Act {
    let rs = ride_scale();
    var o = ac; let span = floor_span(x); o.e = vec4f(span,0.,0.);
    return ride_pack(o,RideS(1.,0.,x/rs,floor_y()/rs,0.,0.,0.,0.,0.,0.,pt.x,pt.y,0.,0.,face));
}
fn body_centre(ph: f32, x: f32, y: f32, th: f32, s: f32) -> vec2f {
    if (ph == 3.) {
        let d = R_BODY_D+s;
        return vec2f(x+R_BODY_DX*cos(th)+d*sin(th),y-R_BODY_DX*sin(th)+d*cos(th));
    }
    return vec2f(x,y);
}
fn twist_frame(t: f32) -> f32 {
    let p = clamp((t-R_TAU_REACT)/(R_TAU_END-R_TAU_REACT),0.,1.);
    if (p >= 1.) { return 5.; }
    return floor(p*5.);
}
// One frame.  pt: the pointer in ride units.  vw: xmin, xmax, floor, top in ride units.  busy: something else
// wants the pointer (a button, a tool, UI, or the model under it, it left the view): the cat lets go.
fn ride_step(r0: RideS, pt: vec2f, dt: f32, vw: vec4f, busy: bool) -> RideS {
    var r = r0;
    if (dt < .0005) { return r; }
    // the pointer: low-passed velocity and its acceleration, once a frame
    let k = 1.-exp(-dt/R_V_TAU);
    let nvx = r.pvx+((pt.x-r.ppx)/dt-r.pvx)*k; let nvy = r.pvy+((pt.y-r.ppy)/dt-r.pvy)*k;
    let ax = (nvx-r.pvx)/dt; let ay = (nvy-r.pvy)/dt;
    r.pvx = nvx; r.pvy = nvy; r.ppx = pt.x; r.ppy = pt.y;
    let n = clamp(i32(ceil(dt/R_H_SUB)),1,R_MAX_SUB);
    let h = dt/f32(n);
    let xmin = vw.x; let xmax = vw.y; let floor_u = vw.z; let top = vw.w;
    for (var i = 0; i < n; i++) {
        if (r.ph == 1.) {                                  // notice: the pointer must stay in reach
            r.t += h;
            if (busy || abs(pt.x-r.x) > R_REACH_X || pt.y < floor_u-R_REACH_UP) { r.ph = 0.; r.t = 0.; }
            else if (r.t >= R_T_NOTICE) { r.ph = 2.; r.t = 0.; r.y = floor_u-(GROUND-65.01); }
        } else if (r.ph == 2.) {                           // hop: a guided arc onto the pointer
            r.t += h;
            if (r.t >= R_T_PUSH) {
                let rem = R_T_PUSH+R_T_FLY-r.t;
                let tx = pt.x+R_BODY_DX; let ty = pt.y+5.+R_BODY_D;
                if (rem <= h) { r.x = tx; r.y = ty; }
                else {
                    r.vx = (tx-r.x)/rem;
                    r.vy = (ty-r.y-.5*R_GRAV*rem*rem)/rem;
                    r.x += r.vx*h; r.y += r.vy*h+.5*R_GRAV*h*h; r.vy += R_GRAV*h;
                }
            }
            if (r.t >= R_T_PUSH+R_T_FLY) {
                r.ph = 3.; r.t = 0.; r.x = pt.x; r.y = pt.y+5.;
                r.a = 0.; r.w = 0.; r.s = 0.; r.sv = .35*r.vy; r.vx = 0.; r.vy = 0.;
            }
        } else if (r.ph == 3.) {                           // dangle: an elastic pendulum hung from the pointer
            r.t += h;
            r.x = pt.x; r.y = pt.y+5.;
            let len = R_COM_L+r.s;
            let thdd = (-ax*cos(r.a)-(R_GRAV-ay)*sin(r.a)-2.*r.sv*r.w)/len-R_DAMP*r.w;
            let sdd = len*r.w*r.w-ax*sin(r.a)+(R_GRAV-ay)*cos(r.a)-R_KSPRING*r.s-R_DSPRING*r.sv;
            r.w += thdd*h; r.a += r.w*h; r.sv += sdd*h; r.s += r.sv*h;
            if (abs(r.a) > R_THETA_MAX) { r.a = sign(r.a)*R_THETA_MAX; r.w = 0.; }
            if (r.s > R_S_MAX) { r.s = R_S_MAX; r.sv = min(r.sv,0.); }
            if (r.s < R_S_MIN) { r.s = R_S_MIN; r.sv = max(r.sv,0.); }
            let c = body_centre(3.,r.x,r.y,r.a,r.s);
            if (length(vec2f(ax,ay)) > R_A_BREAK || busy || r.t > R_HOLD_MAX || c.y+R_FEET_DY >= floor_u) {
                // the grip breaks: the body keeps its place and speed, the swing's spin goes to the fall
                let l2 = R_COM_L+r.s;
                r.vx = r.pvx+l2*r.w*cos(r.a)+r.sv*sin(r.a);
                r.vy = r.pvy-l2*r.w*sin(r.a)+r.sv*cos(r.a);
                r.x = c.x; r.y = c.y;
                r.a = wrap_pi(r.face*(-.5*PI)-r.a);
                r.w = -R_TUMBLE*r.w;
                r.s = 0.; r.sv = 0.; r.ph = 4.; r.t = 0.;
            }
        } else if (r.ph == 4.) {                           // fall: the righting controller; never lands before TAU_LAND
            let t0 = r.t;
            r.t += h;
            let hgt = floor_u-R_FEET_DY-r.y;
            let need = R_TAU_LAND-t0;
            var soft = false;
            if (need > 0.) {
                let eta = (-r.vy+sqrt(r.vy*r.vy+2.*R_GRAV*max(hgt,0.)))/R_GRAV;
                if (eta < need || hgt <= 0.) {
                    soft = true;
                    r.vy += (max(hgt,0.)/need-r.vy)*min(1.,h/.04);
                }
            }
            if (!soft) { r.vy += R_GRAV*h; }
            r.x += r.vx*h; r.y += r.vy*h;
            if (r.x < xmin+R_HALF_W) { r.x = xmin+R_HALF_W; r.vx = 0.; }
            if (r.x > xmax-R_HALF_W) { r.x = xmax-R_HALF_W; r.vx = 0.; }
            if (r.y < top) { r.y = top; r.vy = max(r.vy,0.); }
            if (r.t < R_TAU_LAND) { r.y = min(r.y,floor_u-R_FEET_DY-.01); }
            if (r.t <= R_TAU_REACT) { r.a = wrap_pi(r.a+r.w*h); }
            else {
                // the angle shrinks as the square of the time left and is exactly 0 at TAU_END
                let rem = R_TAU_END-t0;
                if (rem <= h) { r.a = 0.; } else { let f = (rem-h)/rem; r.a = r.a*f*f; }
                r.w = 0.;
            }
            if (r.t >= R_TAU_LAND && r.y+R_FEET_DY >= floor_u) {
                r.ph = 5.; r.t = 0.; r.y = floor_u-R_STAND_H; r.vx = 0.; r.vy = 0.;
            }
        } else if (r.ph == 5.) {                           // land, then shake it off
            r.t += h;
            if (r.t >= R_T_LAND) { r.ph = 6.; r.t = 0.; }
        } else if (r.ph == 6.) {
            r.t += h;
            if (r.t >= R_T_SHAKE) { r.ph = 0.; r.t = 0.; }
        }
    }
    return r;
}
// The stretch of floor around x between panels: left and right ends.
fn floor_span(x: f32) -> vec2f {
    var s = vec2f(0.,view_pt().x); let y = cat_y();
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        if (floor_y() <= r.y+1. || y >= r.y+r.w+8.) { continue; }
        if (r.x+r.z*.5 < x) { s.x = max(s.x,r.x+r.z); } else { s.y = min(s.y,r.x); }
    }
    return s;
}
// Room for the cat to hang from the pointer and to drop from there.
fn ride_room(p: vec2f) -> bool {
    let k = cat_k();
    return box_clear(vec4f(p.x-80.*k,p.y-20.*k,p.x+80.*k,max(p.y,floor_y()-1.)),EDGE_NONE);
}
// The whole ride for this frame.  ptw: the pointer in world points.  Returns the act (ended when the ride is).
fn ride_update(ac: Act, ptw: vec2f, dt: f32, view: vec2f, busy: bool) -> Act {
    let rs = ride_scale();
    var r = ride_unpack(ac);
    // Let go before the cat would hang over a panel or leave the view.
    let half = cat_size().x*.5;
    let out = ptw.x < ac.e.x+half || ptw.x > ac.e.y-half || !ride_room(ptw);
    let vw = vec4f(ac.e.x/rs,ac.e.y/rs,floor_y()/rs,0.);
    r = ride_step(r,ptw/rs,dt,vw,busy || out);
    if (r.ph == 0.) { return act_end(act_at(ac,r.x*rs,floor_y()),1.); }
    return ride_pack(ac,r);
}

fn ride_draw(ac: Act) -> Draw {
    var hop_org = array<vec2f,4>(vec2f(85.31,65.01),vec2f(84.,58.),vec2f(78.5,52.71),vec2f(83.08,47.03));
    let rs = ride_scale(); let r = ride_unpack(ac); let k = cat_k();
    let gy = floor_y(); let w = vec2f(r.x,r.y)*rs;
    let face = r.face;
    var d = draw_stand(RIDE_NOTICE.x,w.x,gy,face);
    if (r.ph == 1.) { d.cell = RIDE_NOTICE.x+select(0.,1.,r.t >= .4); }
    else if (r.ph == 2.) {
        var i = 3u;
        if (r.t < R_T_PUSH) { i = 0u; } else if (r.t < R_T_PUSH+.14) { i = 1u; } else if (r.t < R_T_PUSH+R_T_FLY-.04) { i = 2u; }
        d = draw_new(RIDE_HOP.x+f32(i),w,hop_org[i],face,k);
    } else if (r.ph == 3.) {
        let wf = r.w*face;
        var c = RIDE_DANGLE.x;
        if (r.t < R_T_CATCH) { c = RIDE_HOP.x+3.; }
        else if (r.s > 5.) { c = RIDE_DANGLE.x+3.; }
        else if (wf > .6) { c = RIDE_DANGLE.x+2.; }
        else if (wf < -.6) { c = RIDE_DANGLE.x+1.; }
        d = draw_new(c,w,vec2f(85.,16.),face,k);
        d.rot = -r.a; d.stretch = min(1.+.5*r.s/R_BODY_D,R_STRETCH_MAX);
    } else if (r.ph == 4.) {
        if (r.t < R_TAU_REACT) {
            d = draw_new(RIDE_RELEASE.x,w,vec2f(86.68,54.12),face,k);
            d.rot = r.a+face*.5*PI;
        } else {
            d = draw_new(RIDE_TWIST.x+twist_frame(r.t),w,vec2f(85.,66.),face,k);
            d.rot = r.a;
        }
    } else if (r.ph == 5.) { d.cell = RIDE_LAND.x+select(select(2.,1.,r.t < .18),0.,r.t < .08); }
    else if (r.ph == 6.) {
        var seq = array<f32,7>(0.,1.,2.,3.,4.,4.,5.);
        d.cell = RIDE_SHAKE.x+seq[u32(min(floor(r.t/.13),6.))];
    }
    return d;
}
