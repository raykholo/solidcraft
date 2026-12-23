// Edges (RFC 0015 amendment 5): the cat climbs a panel, bar, or menu that reaches down to the bottom strip,
// sits on top of it for a while, then goes down the side and steps off.  Menus and bars come first.  Art:
// `side` (the walk turned onto a wall; head up when climbing, mirrored in y) and `corner` (a top edge turning
// into a wall; the study's v7-climb/climb.py).  An edge too low to climb (a bar at the bottom) is hopped onto
// and off.  The cat sits and walks 2 points inside the top outline and grips a wall 2 points inside its side
// outline, so it draws over the frame and in the band the host allows, never further in.
//   ph 0 walk to the foot, 1 climb up, 2 hop onto the top, 3 walk to the middle, 4 rest, 5 walk to the end,
//   6 the corner, 7 down the side, 8 step off, 9 drop (the edge went away, or the end of a wall climb),
//   14 walk to a jump, 11 up, 12 across, 13 down (floor_cross).
// A wall climb (g.w > 0: its height in points) goes up a side of the window, or of a panel, and leaps off again.
const CLIMB_MAX = 360.;      // points of wall at size .66 it will climb
const CLIMB_LOW = 100.;      // cell points: lower than this it hops instead
const LEAP_AIR = .5;
const LEAP_LEN = 1.14;        // the arc, then the landing cells
const CLIMB_BAND = 2.;

// The arc of a leap from body centre p0 to p1 (world points), `lift` points of height, then the landing.
// `bend` -1 rises before it moves across; 1 moves across before it drops: round a corner, not through it.
fn leap_draw(t: f32, p0: vec2<f32>, p1: vec2<f32>, face: f32, lift: f32, bend: f32) -> Draw {
    let k = cat_k();
    if (t < LEAP_AIR) {
        let u = t/LEAP_AIR;
        let early = 1.-(1.-u)*(1.-u); let late = u*u*u;
        let w = select(select(vec2<f32>(u),vec2<f32>(early,late),bend > 0.),vec2<f32>(late,early),bend < 0.);
        let c = mix(p0,p1,w)-vec2<f32>(0.,lift*sin(PI*u));
        return draw_new(POUNCE.x+select(7.,6.,u < .45),c,vec2<f32>(85.,55.),face,k);
    }
    let tt = t-LEAP_AIR;
    var f = 8.;
    if (tt >= .08) { f = 9.; }
    if (tt >= .20) { f = 10.; }
    if (tt >= .40) { f = 11.; }
    return draw_new(POUNCE.x+f,vec2<f32>(p1.x+face*39.*k,p1.y+49.*k),vec2<f32>(124.,GROUND),face,k);
}
// A cat on the bottom strip at x: the best edge to climb and the side of it, or an act with a.x = 0.
fn climb_start(x: f32) -> Act {
    var ac = act_zero();
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y(); let half = cat_size().x*.5;
    var best = -1.0e9; var br = vec4<f32>(0.); var bs = 0.; var bf = 0.;
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i); let r = e.rect;
        if (e.kind > 3u || r.z < 100.*k || r.y > gy-40.*k || r.y+r.w < cat_y()) { continue; }
        let h0 = gy-r.y;
        if (h0 > CLIMB_MAX*rs) { continue; }
        let w = select(select(1.,2.5,e.kind == 1u),3.,e.kind == 2u);
        for (var s = 0; s < 2; s++) {
            let side = select(-1.,1.,s == 0);
            let wall = select(r.x,r.x+r.z,side > 0.);
            if (!free_at(wall+side*(8.+half))) { continue; }
            let foot = wall-side*CLIMB_BAND+side*(55.*k+4.);
            let rank = w*1000.-h0-.2*abs(x-foot);
            if (rank > best) { best = rank; br = r; bs = side; bf = foot; }
        }
    }
    if (best < -1.0e8) { return ac; }
    if (gy-br.y < CLIMB_LOW*k) { return floor_cross(x,select(br.x-half-8.,br.x+br.z+half+8.,bs < 0.)); }
    ac.a = vec4<f32>(A_CLIMB,0.,0.,select(-1.,1.,bf >= x));
    ac = act_at(ac,x,gy);
    ac.e = br;
    ac.g = vec4<f32>(bs,0.,0.,0.);
    return ac;
}
// Where a cat stands at the left (-1) or right (1) end of a surface.
fn ledge_in(r: vec4<f32>, side: f32) -> f32 {
    let inset = min(r.z*.5,30.*cat_k());
    return select(r.x+inset,r.x+r.z-inset,side > 0.);
}
// A floor crossing rises outside the occupied box before crossing its top.
// The same route handles every occupied surface, including low bars, and gizmos.
fn floor_cross(x: f32, next: f32) -> Act {
    var ac = act_zero(); let r = floor_obstacle(x,next);
    if (r.z == 0.) { return ac; }
    let face = select(-1.,1.,next >= x);
    let half = max(cat_size().x*.5,101.*cat_k())+8.;
    // From where it stands when it is already that close: no step back first.
    let start = select(min(x,r.x+r.z+half),max(x,r.x-half),face > 0.);
    let end = select(r.x-half,r.x+r.z+half,face > 0.);
    if (!free_at(start) || !free_at(end) || floor_y()-r.y > CLIMB_MAX*ride_scale()) { return ac; }
    if (!box_clear(vec4<f32>(min(start,end)-half+8.,r.y-GROUND*cat_k()-CLIMB_BAND,max(start,end)+half-8.,r.y-1.),r)) { return ac; }
    ac.a = vec4<f32>(A_CLIMB,14.,0.,face);
    ac.e = r; ac.g = vec4<f32>(0.,0.,1.,0.);
    ac = act_at(ac,x,floor_y());
    return climb_h(ac,start,floor_y()-49.*cat_k(),ledge_in(r,-face),r.y-49.*cat_k());
}
// A ledge is used only when the whole cat stays in view on it: room on top and room beside the wall it climbs.
fn ledge_ok(r: vec4<f32>, side: f32) -> bool {
    let k = cat_k(); let gy = floor_y();
    let wall = select(r.x,r.x+r.z,side > 0.); let out = wall+side*148.*k;
    return box_clear(vec4<f32>(r.x,r.y-GROUND*k-CLIMB_BAND,r.x+r.z,r.y-1.),r)
        && box_clear(vec4<f32>(min(wall,out),r.y-GROUND*k,max(wall,out),gy-1.),r);
}
// The pointer is at a ledge the cat may stand on: climb it. g.z marks a roaming climb.
fn roam_start(x: f32, aim: vec2<f32>) -> Act {
    var ac = act_zero(); let s = cat_size(); let k = cat_k(); let gy = floor_y();
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i); let b = e.rect;
        if (e.kind > 3u || b.z < s.x || b.y >= gy-40.*k || b.y+b.w < cat_y()) { continue; }
        if (aim.x < b.x || aim.x > b.x+b.z || aim.y > b.y+s.y*.5 || aim.y < b.y-s.y*2.) { continue; }
        var side = select(-1.,1.,abs(x-b.x) > abs(x-b.x-b.z));
        for (var n = 0; n < 2; n++) {
            let foot = select(b.x,b.x+b.z,side > 0.)+side*(74.*k+6.);
            let way = floor_obstacle(x,foot);
            if (ledge_ok(b,side) && (way.z == 0. || all(abs(way-b) < vec4<f32>(1.)))) {
                ac.a = vec4<f32>(A_CLIMB,0.,0.,side);
                ac.e = b; ac.g = vec4<f32>(side,0.,1.,0.);
                return act_at(ac,x,gy);
            }
            side = -side;
        }
    }
    return ac;
}
// The Save button while its reminder is due: the cat waits on the floor below it.
fn save_rect() -> vec4<f32> {
    if (!behaviour(32u)) { return EDGE_NONE; }
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i);
        if (e.kind == 4u && e.rect.z > 0. && e.rect.w > 0.) { return e.rect; }
    }
    return EDGE_NONE;
}
// The wall of the window or of a panel to climb, nearest first when `near`: an act with a.x = 0 for none.
fn wall_start(x: f32, near: bool) -> Act {
    var ac = act_zero(); let v = view_pt(); let k = cat_k(); let gy = floor_y(); let rs = ride_scale();
    let reach = 148.*k; let half = 85.*k; let n = min(sc.edge_count,16u);
    var best = 1.0e9;
    for (var i = 0u; i < 2u*n+2u; i++) {
        var side = select(-1.,1.,(i&1u) == 0u);
        // The window's own walls are rectangles just outside it.
        var r = vec4<f32>(select(v.x-5.,-95.,side > 0.),0.,100.,v.y);
        if (i > 1u) {
            let e = sc_edge(i/2u-1u); r = e.rect;
            if (e.kind != 0u || r.y > gy-130.*rs || r.y+r.w < gy-1.) { continue; }
        }
        let wall = select(r.x,r.x+r.z,side > 0.); let out = wall+side*reach;
        if (min(wall,out) < -8. || max(wall,out) > v.x+8.) { continue; }
        let foot = clamp(wall-side*CLIMB_BAND+side*(76.*k+6.),half,v.x-half);
        let far = abs(x-foot)*select(rnd(20.+f32(i)),1.,near);
        if (far >= best) { continue; }
        let way = floor_obstacle(x,foot);
        if (way.z > 0. && any(abs(way-r) >= vec4<f32>(1.))) { continue; }
        // How high the way is open.
        var top = max(r.y,gy-CLIMB_MAX*rs);
        for (var j = 0u; j < n; j++) {
            let o = sc_edge(j).rect;
            if (max(wall,out) > o.x && min(wall,out) < o.x+o.z && o.y < gy-1. && any(abs(o-r) >= vec4<f32>(1.))) { top = max(top,o.y+o.w+8.); }
        }
        if (gy-top < 130.*rs) { continue; }
        best = far;
        ac.a = vec4<f32>(A_CLIMB,0.,0.,select(-1.,1.,foot >= x));
        ac.e = r; ac.g = vec4<f32>(side,0.,0.,gy-top);
    }
    if (ac.a.x == 0.) { return ac; }
    return act_at(ac,x,gy);
}
fn wall_ok(r: vec4<f32>, side: f32, high: f32) -> bool {
    let k = cat_k(); let gy = floor_y();
    let wall = select(r.x,r.x+r.z,side > 0.); let out = wall+side*148.*k;
    return box_clear(vec4<f32>(max(min(wall,out),0.),gy-high,min(max(wall,out),view_pt().x),gy-1.),r);
}
fn climb_h(ac: Act, x0: f32, y0: f32, x1: f32, y1: f32) -> Act { var o = ac; o.h = vec4<f32>(x0,y0,x1,y1); return o; }
fn climb_face(ac: Act, f: f32) -> Act { var o = ac; o.a.w = f; return o; }
fn climb_update(ac0: Act, dt: f32, view: vec2<f32>) -> Act {
    var ac = ac0;
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y(); let half = cat_size().x*.5;
    if (sc.reduced_motion > .5) { return act_end(ac,2.); }
    var found = edge_find(ac.e);
    let roaming = ac.g.z > .5;
    var ph = ac.a.y; let side = ac.g.x;
    var pos = act_pos(ac);
    let high = ac.g.w;
    if (high > 0. && (ac.e.x < 0. || ac.e.x+ac.e.z > view.x)) { found = ac.e; }   // the window's wall stays
    if (found.z > 0.) { ac.e = found; }
    let r = ac.e;
    let wallx = select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side > 0.);
    // The occupied rectangle begins at the surface; CLIMB_BAND is only a wall inset.
    let topy = select(r.y,gy-high,high > 0.);
    let low = gy-topy < CLIMB_LOW*k;
    if (ph < 8. && found.z > 0.) {
        if (high > 0.) { if (!wall_ok(found,side,high) || (ph == 1. && pos.y <= topy+66.*k)) { found.z = 0.; } }
        else if (!ledge_ok(found,side)) { found.z = 0.; }
    }
    if (found.z <= 0. && ph < 8.) {
        // the edge is gone: if the cat was on it, it drops to the floor where it is
        if (ph == 0.) { return act_end(ac,1.); }
        let c0 = select(vec2<f32>(pos.x,pos.y-49.*k),vec2<f32>(pos.x+side*62.*k,pos.y+select(26.*k,-26.*k,ph == 1.)),ph == 1. || ph == 7.);
        let aim = c0.x+select(0.,side*90.*k,high > 0.); let near = free_near(aim);
        let x1 = select(clamp(c0.x,half,view.x-half),near,near >= 0.);
        ac = act_ph(ac,9.);
        return climb_h(climb_face(ac,select(-1.,1.,x1 >= c0.x)),c0.x,c0.y,x1,gy-49.*k);
    }
    ac.a.z += dt;
    let t = ac.a.z; let face = ac.a.w;
    let energy = clamp(sc.settings.y,0.,3.);
    let stp = pace()*k*dt;
    if (ph == 14.) {
        pos.x += clamp(ac.h.x-pos.x,-stp,stp);
        ac = act_at(ac,pos.x,gy);
        if (abs(ac.h.x-pos.x) < 1.) { ac = act_ph(ac,11.); }
    } else if (ph == 11. && t >= LEAP_LEN) {
        ac = act_at(act_ph(ac,12.),ac.h.z,topy);
    } else if (ph == 12.) {
        let clearance = max(half,101.*k)+8.;
        let off = select(r.x-clearance,r.x+r.z+clearance,face > 0.);
        let end = ledge_in(r,face);
        pos.x += clamp(end-pos.x,-stp,stp);
        ac = act_at(ac,pos.x,topy);
        if (abs(end-pos.x) < 1.) {
            ac = act_ph(ac,13.);
            ac = climb_h(ac,end,topy-49.*k,off,gy-49.*k);
        }
    } else if (ph == 13. && t >= LEAP_LEN) {
        return act_end(act_at(ac,ac.h.z,gy),1.);
    } else if (ph == 0.) {
        let foot = clamp(wallx+side*(76.*k+6.),cat_size().x*.5,view.x-cat_size().x*.5);
        let f = select(-1.,1.,foot >= pos.x);
        pos.x += clamp(foot-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,gy),f);
        if (abs(foot-pos.x) < 1.) {
            ac = climb_face(act_at(ac,foot,gy),-side);
            if (low) {
                ac = act_ph(ac,2.);
                ac = climb_h(ac,foot,gy-49.*k,wallx-side*30.*k,topy-49.*k);
            } else { ac = act_ph(ac,1.); ac.g.y = 0.; ac = act_at(ac,wallx,gy-25.*k); }
        }
    } else if (ph == 1.) {
        ac.g.y += stp;
        pos = vec2<f32>(wallx,gy-25.*k-ac.g.y);
        ac = act_at(ac,pos.x,pos.y);
        if (high <= 0. && pos.y <= topy+66.*k) {
            ac = act_ph(ac,2.);
            ac = climb_h(ac,wallx+side*82.*k,pos.y-26.*k,wallx-side*30.*k,topy-49.*k);
            ac = climb_face(ac,-side);
        }
    } else if (ph == 2. && t >= LEAP_LEN) {
        ac = act_at(act_ph(ac,3.),ac.h.z,topy);
    } else if (ph == 3.) {
        // The goal is chosen once, when the walk along the top starts, so a moving pointer can't turn the cat around.
        let mid = select(r.x+r.z*.5,clamp(ac.q.x,r.x+half,r.x+r.z-half),ac.q.y > .5);
        let f = select(-1.,1.,mid >= pos.x);
        pos.x += clamp(mid-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,topy),f);
        if (abs(mid-pos.x) < 1.) { ac = act_ph(ac,4.); }
    } else if (ph == 4.) {
        ac = act_at(ac,pos.x,topy);
        if (roaming) {
            let pointer = sc.pointer/max(sc.scale,.01);
            let old = textureLoad(sc_state_prev,vec2<i32>(2,0),0);
            let moving = length(pointer-old.xy*view) > .25;
            let goal_x = clamp(pointer.x,r.x+half,r.x+r.z-half);
            let away = any(sc.pointer < vec2<f32>(0.)) || pointer.y > topy+cat_size().y || pointer.y < topy-cat_size().y*3. || pointer.x < r.x-half || pointer.x > r.x+r.z+half;
            if (energy == 0. || (away && t > 1.5) || (t > 18. && !trots())) { ac = act_ph(ac,5.); }
            else if (moving && t > .5 && abs(goal_x-pos.x) > cat_size().x*.6) { ac = act_ph(ac,3.); ac.q.x = goal_x; ac.q.y = 1.; }
            else if (t > 18./max(energy,.25)) {
                ac = act_ph(ac,3.);
                // Idle wandering alternates between the two ends of this surface.
                ac.q.x = select(r.x+half,r.x+r.z-half,pos.x < r.x+r.z*.5);
                ac.q.y = 1.;
            }
        } else if (t >= climb_rest_len()) { ac = act_ph(ac,5.); }
    } else if (ph == 5.) {
        let xe = wallx-side*select(21.*k,10.*k,low);
        pos.x += clamp(xe-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,topy),side);
        if (abs(xe-pos.x) < 1.) {
            if (low) {
                ac = act_ph(ac,8.);
                ac = climb_h(ac,xe,topy-49.*k,wallx+side*(60.*k),gy-49.*k);
            } else { ac = act_ph(ac,6.); ac = act_at(ac,wallx,topy); }
        }
    } else if (ph == 6. && t >= 1.16) {
        ac = act_at(act_ph(ac,7.),wallx,topy+1.); ac.g.y = 0.;
    } else if (ph == 7.) {
        ac.g.y += stp;
        pos = vec2<f32>(wallx,topy+1.+ac.g.y);
        ac = act_at(ac,pos.x,pos.y);
        if (pos.y >= gy-70.*k) {
            ac = act_ph(ac,8.);
            ac = climb_h(ac,wallx+side*42.*rs,pos.y+22.*rs,wallx+side*88.*rs-side*39.*k,gy-49.*k);
            ac = climb_face(ac,side);
        }
    } else if ((ph == 8. || ph == 9.) && t >= LEAP_LEN) {
        return act_end(act_at(ac,ac.h.z,gy),1.);
    }
    return ac;
}
fn climb_rest_len() -> f32 { return 16.+groom_len()+stretch_len()+2.; }
// The rest on top: sit, groom, sit, loaf, stretch, sit, as modes of the plain visit.
fn climb_rest_mode(t: f32) -> vec2<f32> {   // (mode, age)
    let g = groom_len(); let a = 5.+g; let b = a+3.; let c = b+8.; let d = c+stretch_len();
    if (t < 5.) { return vec2<f32>(2.,t); }
    if (t < a) { return vec2<f32>(11.,t-5.); }
    if (t < b) { return vec2<f32>(2.,t-a); }
    if (t < c) { return vec2<f32>(10.,t-b); }
    if (t < d) { return vec2<f32>(12.,t-c); }
    return vec2<f32>(2.,t-d);
}
fn climb_draw(ac: Act, seed: f32) -> Draw {
    var corner_ac = array<vec2<f32>,4>(vec2<f32>(106.,74.),vec2<f32>(106.,74.),vec2<f32>(106.,52.),vec2<f32>(106.,26.));
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y();
    let ph = ac.a.y; let t = ac.a.z; let face = ac.a.w; let side = ac.g.x;
    let r = ac.e; let pos = act_pos(ac);
    var walk = WALK; var stride = WALK_STRIDE;
    if (trots()) { walk = RUN; stride = RUN_STRIDE; }
    let wallx = select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side > 0.);
    // The occupied rectangle begins at the surface; CLIMB_BAND is only a wall inset.
    let topy = r.y;
    if (ph == 11. || ph == 13.) { return leap_draw(t,ac.h.xy,ac.h.zw,face,14.*rs,ph-12.); }
    if (ph == 12.) { return draw_stand(gait(pos.x,face,walk,stride),pos.x,topy,face); }
    if (ph == 0. || ph == 14.) { return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),gy,face); }
    if (ph == 3. || ph == 5.) { return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),topy,face); }
    if (ph == 4.) {
        var m = climb_rest_mode(t);
        if (ac.g.z > .5) {
            let b = textureLoad(sc_state,vec2<i32>(0,0),0);
            let quiet = textureLoad(sc_state,vec2<i32>(2,0),0).z;
            m = vec2<f32>(select(2.,3.,quiet >= 4. && t > 24.),t);
            if (b.y == 16. || b.y == 17.) { m = b.yz; }
        }
        let cell_ = pose_at(m.x,pos.x,topy-GROUND*k+55.*k,m.y,face,seed);
        return draw_stand(cell_,pos.x,topy,face);
    }
    if (ph == 1. || ph == 7.) {
        let cyc = max(SIDE_STRIDE*k,1.);
        let off = select(2./16.,0.,ph == 1.);
        let f = SIDE.x+(floor(fract(ac.g.y/cyc+off)*SIDE.y+.5)%SIDE.y);
        var d = draw_new(f,vec2<f32>(wallx,pos.y),vec2<f32>(50.,29.),side,k);
        d.fy = select(1.,-1.,ph == 1.);
        return d;
    }
    if (ph == 6.) {
        let i = select(select(select(3u,2u,t < .96),1u,t < .68),0u,t < .28);
        return draw_new(CORNER.x+f32(i),vec2<f32>(wallx,topy),corner_ac[i],side,k);
    }
    // 2, 8, 9: a leap from h.xy to h.zw (body centres)
    let lift = select(38.*rs,min(38.*rs+.35*abs(ac.h.y-ac.h.w),120.*rs),ph == 2.);
    return leap_draw(t,ac.h.xy,ac.h.zw,face,lift,select(0.,-1.,ph == 2.)+select(0.,1.,ph == 8. && gy-topy < CLIMB_LOW*k));
}
