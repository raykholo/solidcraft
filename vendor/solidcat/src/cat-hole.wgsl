// Hide in a hole.  The only thing the cat knows about the model is `sc_depth`: one 8-bit value per 4 by 4
// points of the view, 0 where there is no model, else 1 (nearest) to 255 (farthest) for this frame.  It has no
// scale, no colour and no meaning; the cat finds a hole in it and hides behind the model's own depth.
//
// Finding: rows 1 to 16 of the state grid are 16 x 16 scan units, each owning a tile of the picture.  Every
// frame a unit tests one shape (a half width and a half height, in depth texels) at a grid of centres in its
// tile and keeps the best hole it has seen, tested again against each new picture.  A hole is a pocket the
// top face does not cover: eight points on a ring of 1.35 times the half sizes lie on one plane (opposite
// pairs agree on the plane at the centre), and the centre and four points at .55 times the half sizes lie
// deeper than that plane, with a steep wall.  The visit then reads the pocket's rims from the picture.
// (Mirrored in tests/hole_mirror.py, which runs it on the study's depth picture.)
const HOLE_TOL_RING = 2.5;    // levels: how far the ring's pairs may disagree
const HOLE_DEEP = 4.;        // levels deeper than the plane
const HOLE_MIN_W = 44.;      // points: narrower is no hole for a cat
const HOLE_MIN_H = 20.;
const HOLE_UNITS = 16;

fn hole_shape(id: u32) -> vec2<f32> {
    var hx = array<f32,4>(6.,9.,13.,19.);
    var rt = array<f32,3>(.5,.7,1.);
    let w = hx[id/3u];
    return vec2<f32>(w,w*rt[id%3u]);
}
fn dep(i: i32, j: i32) -> f32 {
    let d = vec2<i32>(textureDimensions(sc_depth));
    if (i < 0 || j < 0 || i >= d.x || j >= d.y) { return 0.; }
    return floor(textureLoad(sc_depth,vec2<i32>(i,j),0).r*255.+.5);
}
// Score of a hole of half sizes (hx, hy) texels centred on texel (cx, cy), or 0.  Inlined loads: this runs
// hundreds of times per unit and every call of a function of our own spends the host's budget.
fn hole_test(cx: i32, cy: i32, hx: f32, hy: f32) -> f32 {
    let dm = vec2<i32>(textureDimensions(sc_depth));
    let ix = i32(round(1.35*hx)); let iy = i32(round(1.35*hy));
    let ex = i32(round(.9546*hx)); let ey = i32(round(.9546*hy));   // 1.35 * .7071
    if (cx-ix < 0 || cy-iy < 0 || cx+ix >= dm.x || cy+iy >= dm.y) { return 0.; }
    let e = floor(textureLoad(sc_depth,vec2<i32>(cx+ix,cy),0).r*255.+.5);
    let w = floor(textureLoad(sc_depth,vec2<i32>(cx-ix,cy),0).r*255.+.5);
    let n = floor(textureLoad(sc_depth,vec2<i32>(cx,cy-iy),0).r*255.+.5);
    let s = floor(textureLoad(sc_depth,vec2<i32>(cx,cy+iy),0).r*255.+.5);
    let ne = floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy-ey),0).r*255.+.5);
    let sw = floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy+ey),0).r*255.+.5);
    let nw = floor(textureLoad(sc_depth,vec2<i32>(cx-ex,cy-ey),0).r*255.+.5);
    let se = floor(textureLoad(sc_depth,vec2<i32>(cx+ex,cy+ey),0).r*255.+.5);
    if (min(min(min(e,w),min(n,s)),min(min(ne,sw),min(nw,se))) < 1.) { return 0.; }
    let p0 = (e+w)*.5; let p1 = (n+s)*.5; let p2 = (ne+sw)*.5; let p3 = (nw+se)*.5;
    let pm = (p0+p1+p2+p3)*.25;
    if (max(max(abs(p0-pm),abs(p1-pm)),max(abs(p2-pm),abs(p3-pm))) > HOLE_TOL_RING) { return 0.; }
    let gx = (e-w)/(2.*f32(ix)); let gy = (s-n)/(2.*f32(iy));
    let jx = i32(round(.55*hx)); let jy = i32(round(.55*hy));
    let c = floor(textureLoad(sc_depth,vec2<i32>(cx,cy),0).r*255.+.5);
    let ie = floor(textureLoad(sc_depth,vec2<i32>(cx+jx,cy),0).r*255.+.5);
    let iw = floor(textureLoad(sc_depth,vec2<i32>(cx-jx,cy),0).r*255.+.5);
    let in_ = floor(textureLoad(sc_depth,vec2<i32>(cx,cy-jy),0).r*255.+.5);
    let is_ = floor(textureLoad(sc_depth,vec2<i32>(cx,cy+jy),0).r*255.+.5);
    let fjx = f32(jx); let fjy = f32(jy);
    if (c < pm+HOLE_DEEP || ie < pm+gx*fjx+HOLE_DEEP || iw < pm-gx*fjx+HOLE_DEEP
        || in_ < pm-gy*fjy+HOLE_DEEP || is_ < pm+gy*fjy+HOLE_DEEP) { return 0.; }
    // the wall: depth grows down the screen faster than the plane does, or this is a dent in a flat bottom
    let cv = (is_-in_)/(2.*fjy);
    if ((cv-gy)*.25 < .2) { return 0.; }
    return hx*hy;
}
// A scan unit: (centre x, centre y, shape + 1, score) of the best hole in its tile, 0 for none.
fn hole_scan(t: vec2<u32>) -> vec4<f32> {
    if (!depth_ok()) { return vec4<f32>(0.); }
    let prev = textureLoad(sc_state_prev,vec2<i32>(t),0);
    var best = vec4<f32>(0.);
    let dm = vec2<i32>(textureDimensions(sc_depth));
    let tw = (dm.x+15)/16; let th = (dm.y+15)/16;
    let ox = i32(t.x)*tw; let oy = (i32(t.y)-1)*th;
    if (prev.z > .5 && sc.frame > .5) {
        let sh = hole_shape(u32(prev.z)-1u);
        let again = hole_test(i32(prev.x),i32(prev.y),sh.x,sh.y);
        if (again > 0.) { best = vec4<f32>(prev.xy,prev.z,again); }
    }
    let shape = u32(sc.frame)%12u;
    let sh = hole_shape(shape);
    let stx = max(i32(sh.x*.5),(tw+13)/14); let sty = max(i32(sh.y*.5),(th+13)/14);
    let nx = (tw+stx-1)/stx; let ny = (th+sty-1)/sty;
    for (var n = 0; n < 196; n++) {
        if (n >= nx*ny) { break; }
        let cx = ox+(n%nx)*stx; let cy = oy+(n/nx)*sty;
        let cand_score = hole_test(cx,cy,sh.x,sh.y);
        if (cand_score > best.w) { best = vec4<f32>(f32(cx),f32(cy),f32(shape+1u),cand_score); }
    }
    return best;
}
// One of the holes the units hold, a different one each time (`pick`, 0 to 1): the largest may have no room beside
// it.  Units whose holes lie close together hold the same hole: among those the best score counts.
fn hole_pick(pick: f32) -> vec4<f32> {
    var best = vec4<f32>(0.); var most = 0.;
    for (var n = 0; n < HOLE_UNITS*HOLE_UNITS; n++) {
        let p = textureLoad(sc_state_prev,vec2<i32>(n%HOLE_UNITS,1+n/HOLE_UNITS),0);
        let luck = floor(fract(sin(dot(floor(p.xy/24.),vec2<f32>(7.31,3.17))+pick*91.7)*4375.85)*32.)+1.+p.w*.001;
        if (p.w > 0. && luck > most) { most = luck; best = p; }
    }
    return best;
}
// Plane at the candidate's centre (levels), its slopes per texel in x and y, and the wall's slope per point.
fn hole_plane(cx: i32, cy: i32, hx: f32, hy: f32) -> vec4<f32> {
    let ix = i32(round(1.35*hx)); let iy = i32(round(1.35*hy));
    let ex = i32(round(.9546*hx)); let ey = i32(round(.9546*hy));
    let pm = (dep(cx+ix,cy)+dep(cx-ix,cy)+dep(cx,cy-iy)+dep(cx,cy+iy)+dep(cx+ex,cy-ey)+dep(cx-ex,cy+ey)+dep(cx-ex,cy-ey)+dep(cx+ex,cy+ey))*.125;
    let gx = (dep(cx+ix,cy)-dep(cx-ix,cy))/(2.*f32(ix));
    let gy = (dep(cx,cy+iy)-dep(cx,cy-iy))/(2.*f32(iy));
    let jy = i32(round(.55*hy));
    let cv = (dep(cx,cy+jy)-dep(cx,cy-jy))/(2.*f32(jy));
    return vec4<f32>(pm,gx,gy,cv*.25);
}
// The hole's rims from its centre outward, in depth texels: left, right (one past), top, bottom (one past).
fn hole_measure(cx: i32, cy: i32, pl: vec4<f32>) -> vec4<f32> {
    var xl = cx; var xr = cx; var yt = cy; var yb = cy;
    for (var i = 1; i < 32; i++) {
        if (floor(textureLoad(sc_depth,vec2<i32>(cx-i,cy),0).r*255.+.5)-(pl.x-pl.y*f32(i)) > HOLE_DEEP) { xl = cx-i; } else { break; }
    }
    for (var i = 1; i < 32; i++) {
        if (floor(textureLoad(sc_depth,vec2<i32>(cx+i,cy),0).r*255.+.5)-(pl.x+pl.y*f32(i)) > HOLE_DEEP) { xr = cx+i; } else { break; }
    }
    for (var j = 1; j < 24; j++) {
        if (floor(textureLoad(sc_depth,vec2<i32>(cx,cy-j),0).r*255.+.5)-(pl.x-pl.z*f32(j)) > HOLE_DEEP) { yt = cy-j; } else { break; }
    }
    for (var j = 1; j < 24; j++) {
        if (floor(textureLoad(sc_depth,vec2<i32>(cx,cy+j),0).r*255.+.5)-(pl.x+pl.z*f32(j)) > HOLE_DEEP) { yb = cy+j; } else { break; }
    }
    return vec4<f32>(f32(xl),f32(xr+1),f32(yt),f32(yb+1));
}

// ---- the visit ----
const HOLE_FPS = 15.;
const HOLE_LEN_PEER = 16./15.;
const HOLE_LEN_CROUCH = 8./15.;
const HOLE_LEN_DIVE = 18./15.;
const HOLE_LEN_HIDE0 = 5./15.;
const HOLE_LEN_TAIL = 38./15.;
const HOLE_LEN_HIDE1 = 4./15.;
const HOLE_LEN_PEEK = 47./15.;
const HOLE_LEN_HIDE2 = 6.;
// ph: 0 walk to the rim, 1 peer, 2 crouch and push, 3 leap and dive, 4 gone, 5 the tail swishes, 6 gone,
// 7 the head peeks and blinks, 8 gone for a while; 9 the leap from the floor to the part, before 0; 10 the leap
// from the part back to the floor, last.  q holds where a leap starts and ends.
fn hole_phase_len(ph: f32) -> f32 {
    var l = array<f32,9>(0.,HOLE_LEN_PEER,HOLE_LEN_CROUCH,HOLE_LEN_DIVE,HOLE_LEN_HIDE0,HOLE_LEN_TAIL,HOLE_LEN_HIDE1,HOLE_LEN_PEEK,HOLE_LEN_HIDE2);
    return l[u32(clamp(ph,0.,8.))];
}
fn hole_centre_pt(ac: Act) -> vec2<f32> { return vec2<f32>(ac.e.x+ac.e.y,ac.e.z+ac.e.w)*2.; }
// Is the cat's hole still in the picture?  The centre must still lie deeper than the plane there.
fn hole_centre_ok(ac: Act) -> bool {
    let c = hole_centre_pt(ac)*.25;
    return dep(i32(c.x),i32(c.y)) > ac.g.x+HOLE_DEEP*.5;
}
// How far (points) the top face carries the cat along depth-texel row j, from `a` toward `way`, `most` at the most.
fn hole_run(j: i32, a: f32, way: f32, most: f32, pl: vec4<f32>, cx: f32, cy: f32) -> f32 {
    for (var s = 0.; s <= most; s += 8.) {
        let i = floor((a+way*s)*.25); let d = dep(i32(i),j);
        // (The first texel is still half rim.)
        if (s > 0. && (d < .5 || abs(d-pl.x-pl.y*(i-cx)-pl.z*(f32(j)-cy)) > 3.)) { return s-8.; }
    }
    return most;
}
// Lock a hole for a visit: returns an act (a.x = 0 when it is no good).  `cand` is a scan unit's result,
// `view` the view's size in points, `from_left` the side the cat comes from by default.
fn hole_start(cand: vec4<f32>, view: vec2<f32>, from_left: bool) -> Act {
    var ac = act_zero();
    if (cand.w <= 0. || !depth_ok()) { return ac; }
    let sh = hole_shape(u32(cand.z)-1u);
    var cx = i32(cand.x); var cy = i32(cand.y);
    var pl = hole_plane(cx,cy,sh.x,sh.y);
    var rims = hole_measure(cx,cy,pl);
    // The scan's grid is coarse: once more from the middle of the rims, or a hole met off its centre looks too small.
    let mx = i32(floor((rims.x+rims.y)*.5)); let my = i32(floor((rims.z+rims.w)*.5));
    pl.x += pl.y*f32(mx-cx)+pl.z*f32(my-cy); cx = mx; cy = my;
    rims = hole_measure(cx,cy,pl);
    let w = (rims.y-rims.x)*4.; let h = (rims.w-rims.z)*4.;
    if (w < HOLE_MIN_W || h < HOLE_MIN_H || w > 200. || h > 120.) { return ac; }
    let rs = ride_scale();
    let ctr = vec2<f32>(rims.x+rims.y,rims.z+rims.w)*2.;
    // the hole must be in the open: not under a panel or bar
    for (var j = 0u; j < min(sc.edge_count,16u); j++) {
        let r = sc_edge(j).rect;
        if (ctr.x+w*.5 > r.x-8. && ctr.x-w*.5 < r.x+r.z+8. && ctr.y+h*.5 > r.y-8. && ctr.y-h*.5 < r.y+r.w+8.) { return ac; }
    }
    let yw = rims.z*4.+.30*h;
    let a = w*.5;
    let rim_l = ctr.x-.9165*a; let rim_r = ctr.x+.9165*a;
    let row = i32(yw*.25);
    let ccx = f32(cx); let ccy = f32(cy);
    // From the rim back to where the cat stops, and from there as long a run-up as the face has room for.
    let back = 46.*rs; let most = back+160.*rs;
    var side = select(-1.,1.,from_left);
    var run = hole_run(row,select(rim_r,rim_l,side > 0.)-side*4.,-side,most,pl,ccx,ccy);
    if (run < back) {
        side = -side;
        run = hole_run(row,select(rim_r,rim_l,side > 0.)-side*4.,-side,most,pl,ccx,ccy);
    }
    if (run < back) { return ac; }
    let stop = select(rim_r+back,rim_l-back,side > 0.);
    let start = stop-side*(run-back);
    // the plane at the middle of the rims
    let mid = vec2<f32>(ctr.x*.25-.5,ctr.y*.25-.5);
    let p0 = pl.x+pl.y*(mid.x-ccx)+pl.z*(mid.y-ccy);
    ac.a = vec4<f32>(A_HOLE,0.,0.,side);
    ac = act_at(ac,start,yw);
    ac.e = rims;
    ac.g = vec4<f32>(p0,pl.y,pl.z,pl.w);
    ac.h = vec4<f32>(yw,start,stop,side);
    return ac;
}
fn hole_leave(ac0: Act) -> Act {
    let k = cat_k(); let c = hole_centre_pt(ac0);
    let from_ = select(act_pos(ac0),c,ac0.a.y > 2. && ac0.a.y < 9.);
    let near = free_near(from_.x); let to = select(from_.x,near,near >= 0.);
    var ac = act_ph(ac0,10.);
    ac.a.w = select(-1.,1.,to >= from_.x);
    ac.q = vec4<f32>(from_.x,from_.y-49.*k,to,floor_y()-49.*k);
    return ac;
}
fn hole_update(ac0: Act, dt: f32) -> Act {
    var ac = ac0;
    let k = cat_k(); let side = ac.h.w;
    if (sc.reduced_motion > .5) { return act_end(ac,2.); }
    ac.a.z += dt;
    if (ac.a.y == 10.) {
        if (ac.a.z >= LEAP_LEN) { return act_end(act_at(ac,ac.q.z,floor_y()),1.); }
        return ac;
    }
    // The part turned or went away: down to the floor from where it is.
    if (!depth_ok() || !hole_centre_ok(ac)) { return hole_leave(ac); }
    if (ac.a.y == 9.) {
        if (ac.a.z >= LEAP_LEN) { ac = act_ph(ac,0.); }
        return ac;
    }
    if (ac.a.y == 0.) {
        var p = act_pos(ac);
        p.x += side*WALK_SPEED*k*dt;
        ac = act_at(ac,p.x,ac.h.x);
        ac.a.w = side;
        if ((p.x-ac.h.z)*side >= 0.) { ac = act_at(ac,ac.h.z,ac.h.x); ac = act_ph(ac,1.); }
        return ac;
    }
    if (ac.a.z >= hole_phase_len(ac.a.y)) {
        if (ac.a.y >= 8.) { return hole_leave(ac); }
        ac = act_ph(ac,ac.a.y+1.);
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
    if (ph >= 9.) { return leap_draw(t,ac.q.xy,ac.q.zw,ac.a.w,30.*rs,select(1.,-1.,ph == 9.)); }
    if (ph == 0.) {
        let x = act_pos(ac).x;
        d = draw_stand(gait(x,side,WALK,WALK_STRIDE),snap(x,side,WALK,WALK_STRIDE),yw,side);
        d.pp = vec2<f32>(x,yw);
    } else if (ph == 1.) {
        var sq = array<f32,16>(0.,0.,1.,1.,1.,2.,2.,2.,1.,1.,2.,2.,2.,1.,1.,1.);
        d = draw_stand(PEER.x+sq[u32(min(fr,15.))],xs,yw,side);
        d.pp = vec2<f32>(xs,yw);
    } else if (ph == 2.) {
        var sq = array<f32,8>(1.,2.,2.,2.,3.,4.,3.,12.);
        let c0 = sq[u32(min(fr,7.))];
        d = draw_stand(select(POUNCE.x+c0,POUNCE_PUSH.x,c0 > 11.5),xs,yw,side);
        d.pp = vec2<f32>(xs,yw);
    } else if (ph == 3.) {
        var cl = array<f32,18>(5.,6.,6.,7.,7.,0.,1.,1.,2.,2.,3.,3.,4.,4.,4.,4.,4.,4.);
        let n = u32(min(fr,17.));
        // The head goes in first and sticks out ahead of the cat's middle: what crosses the rim is kept over the centre.
        let xin = c.x-side*clamp(79.-6.*fr,-4.,13.)*rs; let yin = c.y+4.*rs;
        let s = min(1.,(fr+1.)/8.); let s2 = s*s*(3.-2.*s);
        let px = xs+(xin-xs)*s2; let py = yw+(yin-yw)*s2;
        let kk = max(0.,fr+1.-8.);
        let yoff = (-26.*4.*s*(1.-s)+1.4*kk*kk)*rs;
        let duck = n >= 5u;
        let cell_ = select(POUNCE.x+cl[n],DUCK.x+cl[n],duck);
        d = draw_stand(cell_,px,py+yoff,side);
        d.kk = k*select(1.,1.366,duck);
        // On its way in the cat stands ever less on the face: over the hole, the front rim alone cuts it.
        d.pp = vec2<f32>(px,py-8.*s2*rs);
    } else if (ph == 5.) {
        let tx = c.x+8.*rs; let ty = c.y+8.*rs;
        var yoff = 26.*rs; var cell_ = TAIL_UP.x+1.;
        if (fr < 5.) { yoff = (26.+(4.-fr)*9.)*rs; }
        else if (fr < 33.) { cell_ = TAIL_UP.x+floor(((fr-5.)/2.)%4.); }
        else { yoff = (26.+(fr-32.)*11.)*rs; }
        d = draw_stand(cell_,tx,ty+yoff,side);
        d.kk = k*1.3; d.pp = vec2<f32>(tx,ty);
    } else if (ph == 7.) {
        let ky = c.y+12.*rs; let fb = ac.e.w*4.-3.*rs-ky;
        var hold = array<f32,35>(1.,1.,1.,1.,1.,1.,2.,3.,3.,2.,4.,4.,4.,4.,1.,1.,1.,1.,1.,2.,3.,3.,2.,1.,1.,1.,1.,1.,1.,4.,4.,4.,1.,1.,1.);
        var rise = array<f32,6>(64.,54.,44.,34.,28.,24.);
        var yoff = fb; var cell_ = PEEK.x+1.;
        if (fr < 6.) { let i = u32(fr); cell_ = PEEK.x+select(0.,1.,i >= 3u); yoff = fb+(rise[i]-24.)*rs; }
        else if (fr < 41.) { cell_ = PEEK.x+hold[u32(fr-6.)]; }
        else { let i = fr-41.; cell_ = PEEK.x+select(0.,1.,i < 2.); yoff = fb+(i+1.)*9.*rs; }
        d = draw_stand(cell_,c.x,ky+yoff,side);
        d.kk = k*1.4; d.pp = vec2<f32>(c.x,ky);
    }
    d.occl = d.show;
    return d;
}
fn dep_f(i: i32, j: i32, f: vec2<f32>) -> vec2<f32> {
    let v = dep(i,j);
    return vec2<f32>(v*(f.x*f.y),select(0.,f.x*f.y,v > .5));
}
// The host draws the sprite in a box it read back a few frames ago, and a dive falls up to 27 points a picture.
// So the box also holds the cat's next picture, and `overlay` works from the point on the screen, not in the box.
fn hole_box(ac: Act, d: Draw) -> vec4<f32> {
    var on = ac;
    on.a.z += 1./HOLE_FPS;
    let a = draw_box(d); let b = draw_box(hole_draw(on));
    let l = min(a.x,b.x); let t = min(a.y,b.y);
    // (The host takes a box of 256 points at the most.)
    return vec4<f32>(l,t,min(max(a.x+a.z,b.x+b.z)-l,256.),min(max(a.y+a.w,b.y+b.w)-t,256.));
}
// How much of the cat shows at the view point X: 1 in the open, 0 where the model is nearer than the cat.
// The cat is a vertical billboard: its depth is the plane's at its standing point plus the wall's rate per
// point of screen height; the picture's depth at X is compared with it (see hole.py in the study).
fn hole_visible(ac: Act, d: Draw, X: vec2<f32>) -> vec2<f32> {
    // Below the front rim the cat is behind the part, and gone: it doesn't come out again where the part ends.
    if (X.y > ac.e.w*4.+4.) { return vec2<f32>(0.); }
    let rs = ride_scale();
    let pl = ac.g;
    let mid = vec2<f32>((ac.e.x+ac.e.y)*.5,(ac.e.z+ac.e.w)*.5);
    let cxi = floor(mid.x); let cyi = floor(mid.y);   // the texel the plane was measured about (its centre)
    let tx = X.x*.25-.5; let ty = X.y*.25-.5;
    let i0 = i32(floor(tx)); let j0 = i32(floor(ty)); let fx = tx-f32(i0); let fy = ty-f32(j0);
    let a = dep_f(i0,j0,vec2<f32>(1.-fx,1.-fy)); let b = dep_f(i0+1,j0,vec2<f32>(fx,1.-fy));
    let c = dep_f(i0,j0+1,vec2<f32>(1.-fx,fy)); let e = dep_f(i0+1,j0+1,vec2<f32>(fx,fy));
    let vw = a.y+b.y+c.y+e.y;
    var shade = 1.-.5*clamp((X.y-d.pp.y)/(55.*rs),0.,1.);
    if (vw < .5) { return vec2<f32>(1.,shade); }
    let raw = (a.x+b.x+c.x+e.x)/max(vw,.0001);
    let plane_x = pl.x+pl.y*(tx-(mid.x-.5))+pl.z*(ty-(mid.y-.5));
    let model_d = select(raw,plane_x,abs(raw-plane_x) <= 2.);
    let px = d.pp.x*.25-.5; let py = d.pp.y*.25-.5;
    let plane_p = pl.x+pl.y*(px-(mid.x-.5))+pl.z*(py-(mid.y-.5));
    let dcat = plane_p+pl.w*(X.y-d.pp.y);
    let rate = pl.w-pl.z*.25;
    if (rate < .05) { return vec2<f32>(1.,shade); }
    let diff = (model_d-dcat)/rate+4.*rs;
    return vec2<f32>(clamp(diff+.5,0.,1.),shade);
}
