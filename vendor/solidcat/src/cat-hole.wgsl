// Hide in a hole.  The only thing the cat knows about the model is `sc_depth`: one 8-bit value per 4 by 4
// points of the view, 0 where there is no model, else 1 (nearest) to 255 (farthest) for this frame.  It has no
// scale, no colour and no meaning; the cat finds a hole in it and hides behind the model's own depth.
//
// Finding: rows 1 to 16 of the state grid are 16 x 16 scan units, each owning a tile of the picture.  Every
// frame a unit tests one shape (a half width and a half height, in depth texels) at a grid of centres in its
// tile and keeps the best hole it has seen, tested again against each new picture.  A hole is a pocket the
// top face does not cover: eight points on a ring of 1.35 times the half sizes lie on one plane (opposite
// pairs agree on the plane at the centre), and the centre and four points at 0.55 times the half sizes lie
// deeper than that plane, with a steep wall.  The visit then reads the pocket's rims from the picture.
// (Mirrored in tests/hole_mirror.py, which runs it on the study's depth picture.)
const HOLE_TOL_RING = 2.5;    // levels: how far the ring's pairs may disagree
const HOLE_DEEP = 4.0;        // levels deeper than the plane
const HOLE_MIN_W = 44.0;      // points: narrower is no hole for a cat
const HOLE_MIN_H = 20.0;
const HOLE_UNITS = 16;

fn hole_shape(id: u32) -> vec2<f32> {
    var hx = array<f32,4>(6.0,9.0,13.0,19.0);
    var rt = array<f32,3>(0.5,0.7,1.0);
    let w = hx[id/3u];
    return vec2<f32>(w,w*rt[id%3u]);
}
fn dep(i: i32, j: i32) -> f32 {
    let d = vec2<i32>(textureDimensions(sc_depth));
    if (i < 0 || j < 0 || i >= d.x || j >= d.y) { return 0.0; }
    return floor(textureLoad(sc_depth,vec2<i32>(i,j),0).r*255.0+0.5);
}
// Score of a hole of half sizes (hx, hy) texels centred on texel (cx, cy), or 0.  Inlined loads: this runs
// hundreds of times per unit and every call of a function of our own spends the host's budget.
fn hole_test(cx: i32, cy: i32, hx: f32, hy: f32) -> f32 {
    let dm = vec2<i32>(textureDimensions(sc_depth));
    let ix = i32(round(1.35*hx)); let iy = i32(round(1.35*hy));
    let ex = i32(round(0.9546*hx)); let ey = i32(round(0.9546*hy));   // 1.35 * 0.7071
    if (cx-ix < 0 || cy-iy < 0 || cx+ix >= dm.x || cy+iy >= dm.y) { return 0.0; }
    let e = floor(textureLoad(sc_depth,vec2<i32>(cx+ix,cy),0).r*255.0+0.5);
    let w = floor(textureLoad(sc_depth,vec2<i32>(cx-ix,cy),0).r*255.0+0.5);
    let n = floor(textureLoad(sc_depth,vec2<i32>(cx,cy-iy),0).r*255.0+0.5);
    let s = floor(textureLoad(sc_depth,vec2<i32>(cx,cy+iy),0).r*255.0+0.5);
    let ne = floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy-ey),0).r*255.0+0.5);
    let sw = floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy+ey),0).r*255.0+0.5);
    let nw = floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy-ey),0).r*255.0+0.5);
    let se = floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy+ey),0).r*255.0+0.5);
    if (min(min(min(e,w),min(n,s)),min(min(ne,sw),min(nw,se))) < 1.0) { return 0.0; }
    let p0 = (e+w)*0.5; let p1 = (n+s)*0.5; let p2 = (ne+sw)*0.5; let p3 = (nw+se)*0.5;
    let pm = (p0+p1+p2+p3)*0.25;
    if (max(max(abs(p0-pm),abs(p1-pm)),max(abs(p2-pm),abs(p3-pm))) > HOLE_TOL_RING) { return 0.0; }
    let gx = (e-w)/(2.0*f32(ix)); let gy = (s-n)/(2.0*f32(iy));
    let jx = i32(round(0.55*hx)); let jy = i32(round(0.55*hy));
    let c = floor(textureLoad(sc_depth,vec2<i32>(cx,cy),0).r*255.0+0.5);
    let ie = floor(textureLoad(sc_depth,vec2<i32>(cx+jx,cy),0).r*255.0+0.5);
    let iw = floor(textureLoad(sc_depth,vec2<i32>(cx-jx,cy),0).r*255.0+0.5);
    let in_ = floor(textureLoad(sc_depth,vec2<i32>(cx,cy-jy),0).r*255.0+0.5);
    let is_ = floor(textureLoad(sc_depth,vec2<i32>(cx,cy+jy),0).r*255.0+0.5);
    let fjx = f32(jx); let fjy = f32(jy);
    if (c < pm+HOLE_DEEP || ie < pm+gx*fjx+HOLE_DEEP || iw < pm-gx*fjx+HOLE_DEEP
        || in_ < pm-gy*fjy+HOLE_DEEP || is_ < pm+gy*fjy+HOLE_DEEP) { return 0.0; }
    // the wall: depth grows down the screen faster than the plane does, or this is a dent in a flat bottom
    let cv = (is_-in_)/(2.0*fjy);
    if ((cv-gy)*0.25 < 0.2) { return 0.0; }
    return hx*hy;
}
// A scan unit: (centre x, centre y, shape + 1, score) of the best hole in its tile, 0 for none.
fn hole_scan(t: vec2<u32>) -> vec4<f32> {
    if (!depth_ok()) { return vec4<f32>(0.0); }
    let prev = textureLoad(sc_state_prev,vec2<i32>(t),0);
    var best = vec4<f32>(0.0);
    let dm = vec2<i32>(textureDimensions(sc_depth));
    let tw = (dm.x+15)/16; let th = (dm.y+15)/16;
    let ox = i32(t.x)*tw; let oy = (i32(t.y)-1)*th;
    if (prev.z > 0.5 && sc.frame > 0.5) {
        let sh = hole_shape(u32(prev.z)-1u);
        let again = hole_test(i32(prev.x),i32(prev.y),sh.x,sh.y);
        if (again > 0.0) { best = vec4<f32>(prev.xy,prev.z,again); }
    }
    let shape = u32(sc.frame)%12u;
    let sh = hole_shape(shape);
    let stx = max(i32(sh.x*0.5),(tw+13)/14); let sty = max(i32(sh.y*0.5),(th+13)/14);
    let nx = (tw+stx-1)/stx; let ny = (th+sty-1)/sty;
    for (var n = 0; n < 196; n++) {
        if (n >= nx*ny) { break; }
        let cx = ox+(n%nx)*stx; let cy = oy+(n/nx)*sty;
        let cand_score = hole_test(cx,cy,sh.x,sh.y);
        if (cand_score > best.w) { best = vec4<f32>(f32(cx),f32(cy),f32(shape+1u),cand_score); }
    }
    return best;
}
// The best hole any unit holds.
fn hole_best() -> vec4<f32> {
    var best = vec4<f32>(0.0);
    for (var n = 0; n < HOLE_UNITS*HOLE_UNITS; n++) {
        let q = textureLoad(sc_state_prev,vec2<i32>(n%HOLE_UNITS,1+n/HOLE_UNITS),0);
        if (q.w > best.w) { best = q; }
    }
    return best;
}
// Plane at the candidate's centre (levels), its slopes per texel in x and y, and the wall's slope per point.
fn hole_plane(cx: i32, cy: i32, hx: f32, hy: f32) -> vec4<f32> {
    let ix = i32(round(1.35*hx)); let iy = i32(round(1.35*hy));
    let ex = i32(round(0.9546*hx)); let ey = i32(round(0.9546*hy));
    let pm = (dep(cx+ix,cy)+dep(cx-ix,cy)+dep(cx,cy-iy)+dep(cx,cy+iy)+dep(cx+ex,cy-ey)+dep(cx-ex,cy+ey)+dep(cx-ex,cy-ey)+dep(cx+ex,cy+ey))*0.125;
    let gx = (dep(cx+ix,cy)-dep(cx-ix,cy))/(2.0*f32(ix));
    let gy = (dep(cx,cy+iy)-dep(cx,cy-iy))/(2.0*f32(iy));
    let jy = i32(round(0.55*hy));
    let cv = (dep(cx,cy+jy)-dep(cx,cy-jy))/(2.0*f32(jy));
    return vec4<f32>(pm,gx,gy,cv*0.25);
}
// The hole's rims from its centre outward, in depth texels: left, right (one past), top, bottom (one past).
fn hole_measure(cx: i32, cy: i32, pl: vec4<f32>) -> vec4<f32> {
    var xl = cx; var xr = cx; var yt = cy; var yb = cy;
    for (var i = 1; i < 32; i++) {
        if (dep(cx-i,cy)-(pl.x-pl.y*f32(i)) > HOLE_DEEP) { xl = cx-i; } else { break; }
    }
    for (var i = 1; i < 32; i++) {
        if (dep(cx+i,cy)-(pl.x+pl.y*f32(i)) > HOLE_DEEP) { xr = cx+i; } else { break; }
    }
    for (var j = 1; j < 24; j++) {
        if (dep(cx,cy-j)-(pl.x-pl.z*f32(j)) > HOLE_DEEP) { yt = cy-j; } else { break; }
    }
    for (var j = 1; j < 24; j++) {
        if (dep(cx,cy+j)-(pl.x+pl.z*f32(j)) > HOLE_DEEP) { yb = cy+j; } else { break; }
    }
    return vec4<f32>(f32(xl),f32(xr+1),f32(yt),f32(yb+1));
}

// ---- the visit ----
const HOLE_FPS = 15.0;
const HOLE_LEN_PEER = 16.0/15.0;
const HOLE_LEN_CROUCH = 8.0/15.0;
const HOLE_LEN_DIVE = 18.0/15.0;
const HOLE_LEN_HIDE0 = 5.0/15.0;
const HOLE_LEN_TAIL = 38.0/15.0;
const HOLE_LEN_HIDE1 = 4.0/15.0;
const HOLE_LEN_PEEK = 47.0/15.0;
const HOLE_LEN_HIDE2 = 6.0;
// ph: 0 walk to the rim, 1 peer, 2 crouch and push, 3 leap and dive, 4 gone, 5 the tail swishes, 6 gone,
// 7 the head peeks and blinks, 8 gone for a while.
fn hole_phase_len(ph: f32) -> f32 {
    var l = array<f32,9>(0.0,HOLE_LEN_PEER,HOLE_LEN_CROUCH,HOLE_LEN_DIVE,HOLE_LEN_HIDE0,HOLE_LEN_TAIL,HOLE_LEN_HIDE1,HOLE_LEN_PEEK,HOLE_LEN_HIDE2);
    return l[u32(clamp(ph,0.0,8.0))];
}
fn hole_centre_pt(ac: Act) -> vec2<f32> { return vec2<f32>(ac.e.x+ac.e.y,ac.e.z+ac.e.w)*2.0; }
// Is the cat's hole still in the picture?  The centre must still lie deeper than the plane there.
fn hole_centre_ok(ac: Act) -> bool {
    let c = hole_centre_pt(ac)*0.25;
    return dep(i32(c.x),i32(c.y)) > ac.g.x+HOLE_DEEP*0.5;
}
// Is the row of the top face from `a` to `b` (points) at depth-texel row j on the plane?
fn hole_row_clear(j: i32, a: f32, b: f32, pl: vec4<f32>, cx: f32, cy: f32) -> bool {
    let i0 = i32(floor(min(a,b)*0.25)); let i1 = i32(floor(max(a,b)*0.25));
    for (var i = i0; i <= i1; i += 2) {
        let d = dep(i,j);
        let p = pl.x+pl.y*(f32(i)-cx)+pl.z*(f32(j)-cy);
        if (d > 0.5 && abs(d-p) > 3.0) { return false; }
    }
    return true;
}
// Lock a hole for a visit: returns an act (a.x = 0 when it is no good).  `cand` is a scan unit's result,
// `view` the view's size in points, `from_left` the side the cat comes from by default.
fn hole_start(cand: vec4<f32>, view: vec2<f32>, from_left: bool) -> Act {
    var ac = act_zero();
    if (cand.w <= 0.0 || !depth_ok()) { return ac; }
    let sh = hole_shape(u32(cand.z)-1u);
    let cx = i32(cand.x); let cy = i32(cand.y);
    let pl = hole_plane(cx,cy,sh.x,sh.y);
    let rims = hole_measure(cx,cy,vec4<f32>(pl.x,pl.y,pl.z,0.0));
    let w = (rims.y-rims.x)*4.0; let h = (rims.w-rims.z)*4.0;
    if (w < HOLE_MIN_W || h < HOLE_MIN_H || w > 200.0 || h > 120.0) { return ac; }
    let rs = ride_scale();
    let ctr = vec2<f32>(rims.x+rims.y,rims.z+rims.w)*2.0;
    // the hole must be in the open: not under a panel or bar
    for (var j = 0u; j < min(sc.occupied_count,8u); j++) {
        let r = sc.occupied[j];
        if (ctr.x+w*0.5 > r.x-8.0 && ctr.x-w*0.5 < r.x+r.z+8.0 && ctr.y+h*0.5 > r.y-8.0 && ctr.y-h*0.5 < r.y+r.w+8.0) { return ac; }
    }
    let yw = rims.z*4.0+0.30*h;
    let a = w*0.5;
    let rim_l = ctr.x-0.9165*a; let rim_r = ctr.x+0.9165*a;
    let row = i32(yw*0.25);
    let ccx = f32(cx); let ccy = f32(cy);
    var side = select(-1.0,1.0,from_left);
    var stop = select(rim_r+46.0*rs,rim_l-46.0*rs,side > 0.0);
    var ok = hole_row_clear(row,stop-side*(160.0+56.0)*rs,select(rim_r,rim_l,side > 0.0)-side*4.0,pl,ccx,ccy);
    if (!ok) {
        side = -side;
        stop = select(rim_r+46.0*rs,rim_l-46.0*rs,side > 0.0);
        ok = hole_row_clear(row,stop-side*(160.0+56.0)*rs,select(rim_r,rim_l,side > 0.0)-side*4.0,pl,ccx,ccy);
    }
    if (!ok) { return ac; }
    let start = stop-side*160.0*rs;
    // the plane at the middle of the rims
    let mid = vec2<f32>(ctr.x*0.25-0.5,ctr.y*0.25-0.5);
    let p0 = pl.x+pl.y*(mid.x-ccx)+pl.z*(mid.y-ccy);
    ac.a = vec4<f32>(A_HOLE,0.0,0.0,side);
    ac = act_at(ac,start,yw);
    ac.e = rims;
    ac.g = vec4<f32>(p0,pl.y,pl.z,pl.w);
    ac.h = vec4<f32>(yw,start,stop,side);
    return ac;
}
fn hole_update(ac0: Act, dt: f32) -> Act {
    var ac = ac0;
    if (!depth_ok() || sc.reduced_motion > 0.5 || !hole_centre_ok(ac)) { return act_end(ac,2.0); }
    let k = cat_k(); let side = ac.h.w;
    ac.a.z += dt;
    if (ac.a.y == 0.0) {
        var p = act_pos(ac);
        p.x += side*WALK_SPEED*k*dt;
        ac = act_at(ac,p.x,ac.h.x);
        ac.a.w = side;
        if ((p.x-ac.h.z)*side >= 0.0) { ac = act_at(ac,ac.h.z,ac.h.x); ac = act_ph(ac,1.0); }
        return ac;
    }
    if (ac.a.z >= hole_phase_len(ac.a.y)) {
        if (ac.a.y >= 8.0) { return act_end(ac,2.0); }
        ac = act_ph(ac,ac.a.y+1.0);
    }
    return ac;
}
// What the hole visit draws: also the plane point the cat stands on or falls through, for hiding.
fn hole_draw(ac: Act) -> Draw {
    let rs = ride_scale(); let k = cat_k(); let t = ac.a.z; let ph = ac.a.y; let side = ac.h.w;
    let c = hole_centre_pt(ac);
    let yw = ac.h.x; let xs = ac.h.z;
    let fr = floor(t*HOLE_FPS);
    var d = draw_hidden();
    if (ph == 0.0) {
        let x = act_pos(ac).x;
        d = draw_stand(gait(x,side,WALK,WALK_STRIDE),snap(x,side,WALK,WALK_STRIDE),yw,side);
        d.pp = vec2<f32>(x,yw); d.fade = clamp(t/0.6,0.0,1.0);
    } else if (ph == 1.0) {
        var sq = array<f32,16>(0.0,0.0,1.0,1.0,1.0,2.0,2.0,2.0,1.0,1.0,2.0,2.0,2.0,1.0,1.0,1.0);
        d = draw_stand(PEER.x+sq[u32(min(fr,15.0))],xs,yw,side);
        d.pp = vec2<f32>(xs,yw);
    } else if (ph == 2.0) {
        var sq = array<f32,8>(1.0,2.0,2.0,2.0,3.0,4.0,3.0,12.0);
        let c0 = sq[u32(min(fr,7.0))];
        d = draw_stand(select(POUNCE.x+c0,POUNCE_PUSH.x,c0 > 11.5),xs,yw,side);
        d.pp = vec2<f32>(xs,yw);
    } else if (ph == 3.0) {
        var cl = array<f32,18>(5.0,6.0,6.0,7.0,7.0,0.0,1.0,1.0,2.0,2.0,3.0,3.0,4.0,4.0,4.0,4.0,4.0,4.0);
        let n = u32(min(fr,17.0));
        let xin = c.x-4.0*rs; let yin = c.y+4.0*rs;
        let s = min(1.0,(fr+1.0)/8.0); let s2 = s*s*(3.0-2.0*s);
        let px = xs+(xin-xs)*s2; let py = yw+(yin-yw)*s2;
        let kk = max(0.0,fr+1.0-8.0);
        let yoff = (-26.0*4.0*s*(1.0-s)+1.4*kk*kk)*rs;
        let duck = n >= 5u;
        let cell_ = select(POUNCE.x+cl[n],DUCK.x+cl[n],duck);
        d = draw_stand(cell_,px,py+yoff,side);
        d.kk = k*select(1.0,1.366,duck);
        d.pp = vec2<f32>(px,py);
    } else if (ph == 5.0) {
        let tx = c.x+8.0*rs; let ty = c.y+8.0*rs;
        var yoff = 26.0*rs; var cell_ = TAIL_UP.x+1.0;
        if (fr < 5.0) { yoff = (26.0+(4.0-fr)*9.0)*rs; }
        else if (fr < 33.0) { cell_ = TAIL_UP.x+floor(((fr-5.0)/2.0)%4.0); }
        else { yoff = (26.0+(fr-32.0)*11.0)*rs; }
        d = draw_stand(cell_,tx,ty+yoff,side);
        d.kk = k*1.3; d.pp = vec2<f32>(tx,ty);
    } else if (ph == 7.0) {
        let ky = c.y+12.0*rs; let base = ac.e.w*4.0-3.0*rs-ky;
        var hold = array<f32,35>(1.0,1.0,1.0,1.0,1.0,1.0,2.0,3.0,3.0,2.0,4.0,4.0,4.0,4.0,1.0,1.0,1.0,1.0,1.0,2.0,3.0,3.0,2.0,1.0,1.0,1.0,1.0,1.0,1.0,4.0,4.0,4.0,1.0,1.0,1.0);
        var rise = array<f32,6>(64.0,54.0,44.0,34.0,28.0,24.0);
        var yoff = base; var cell_ = PEEK.x+1.0;
        if (fr < 6.0) { let i = u32(fr); cell_ = PEEK.x+select(0.0,1.0,i >= 3u); yoff = base+(rise[i]-24.0)*rs; }
        else if (fr < 41.0) { cell_ = PEEK.x+hold[u32(fr-6.0)]; }
        else { let i = fr-41.0; cell_ = PEEK.x+select(0.0,1.0,i < 2.0); yoff = base+(i+1.0)*9.0*rs; }
        d = draw_stand(cell_,c.x,ky+yoff,side);
        d.kk = k*1.4; d.pp = vec2<f32>(c.x,ky);
    }
    d.occl = d.show;
    return d;
}
fn dep_f(i: i32, j: i32, f: vec2<f32>) -> vec2<f32> {
    let v = dep(i,j);
    return vec2<f32>(v*(f.x*f.y),select(0.0,f.x*f.y,v > 0.5));
}
// How much of the cat shows at the view point X: 1 in the open, 0 where the model is nearer than the cat.
// The cat is a vertical billboard: its depth is the plane's at its standing point plus the wall's rate per
// point of screen height; the picture's depth at X is compared with it (see hole.py in the study).
fn hole_visible(ac: Act, d: Draw, X: vec2<f32>) -> vec2<f32> {
    let rs = ride_scale();
    let pl = vec4<f32>(ac.g.x,ac.g.y,ac.g.z,ac.g.w);
    let mid = vec2<f32>((ac.e.x+ac.e.y)*0.5,(ac.e.z+ac.e.w)*0.5);
    let cxi = floor(mid.x); let cyi = floor(mid.y);   // the texel the plane was measured about (its centre)
    let tx = X.x*0.25-0.5; let ty = X.y*0.25-0.5;
    let i0 = i32(floor(tx)); let j0 = i32(floor(ty)); let fx = tx-f32(i0); let fy = ty-f32(j0);
    let a = dep_f(i0,j0,vec2<f32>(1.0-fx,1.0-fy)); let b = dep_f(i0+1,j0,vec2<f32>(fx,1.0-fy));
    let c = dep_f(i0,j0+1,vec2<f32>(1.0-fx,fy)); let e = dep_f(i0+1,j0+1,vec2<f32>(fx,fy));
    let vw = a.y+b.y+c.y+e.y;
    var shade = 1.0-0.5*clamp((X.y-d.pp.y)/(55.0*rs),0.0,1.0);
    if (vw < 0.5) { return vec2<f32>(1.0,shade); }
    let raw = (a.x+b.x+c.x+e.x)/max(vw,0.0001);
    let plane_x = pl.x+pl.y*(tx-(mid.x-0.5))+pl.z*(ty-(mid.y-0.5));
    let model_d = select(raw,plane_x,abs(raw-plane_x) <= 2.0);
    let px = d.pp.x*0.25-0.5; let py = d.pp.y*0.25-0.5;
    let plane_p = pl.x+pl.y*(px-(mid.x-0.5))+pl.z*(py-(mid.y-0.5));
    let dcat = plane_p+pl.w*(X.y-d.pp.y);
    let rate = pl.w-pl.z*0.25;
    if (rate < 0.05) { return vec2<f32>(1.0,shade); }
    let diff = (model_d-dcat)/rate+4.0*rs;
    return vec2<f32>(clamp(diff+0.5,0.0,1.0),shade);
}
