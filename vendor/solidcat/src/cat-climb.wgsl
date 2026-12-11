// Edges (RFC 0015 amendment 5): the cat climbs a panel, bar, or menu that reaches down to the bottom strip,
// sits on top of it for a while, then goes down the side and steps off.  Menus and bars come first.  Art:
// `side` (the walk turned onto a wall; head up when climbing, mirrored in y) and `corner` (a top edge turning
// into a wall; the study's v7-climb/climb.py).  An edge too low to climb (a bar at the bottom) is hopped onto
// and off.  The cat sits and walks 2 points inside the top outline and grips a wall 2 points inside its side
// outline, so it draws over the frame and in the band the host allows, never further in.
//   ph 0 walk to the foot, 1 climb up, 2 hop onto the top, 3 walk to the middle, 4 rest, 5 walk to the end,
//   6 the corner, 7 down the side, 8 step off, 9 drop (the edge went away).
const CLIMB_MAX = 300.0;      // points of wall at size 0.66 it will climb
const CLIMB_LOW = 100.0;      // cell points: lower than this it hops instead
const LEAP_AIR = 0.5;
const LEAP_LEN = 1.14;        // the arc, then the landing cells
const CLIMB_BAND = 2.0;

// The arc of a leap from body centre p0 to p1 (world points), `lift` points of height, then the landing.
fn leap_draw(t: f32, p0: vec2<f32>, p1: vec2<f32>, face: f32, lift: f32) -> Draw {
    let k = cat_k();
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
// A cat on the bottom strip at x: the best edge to climb and the side of it, or an act with a.x = 0.
fn climb_start(x: f32) -> Act {
    var ac = act_zero();
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y(); let half = cat_size().x*0.5;
    var best = -1.0e9; var br = vec4<f32>(0.0); var bs = 0.0; var bf = 0.0;
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i); let r = e.rect;
        if (e.kind > 3u || r.z < 100.0*k || r.y > gy-40.0*k || r.y+r.w < cat_y()) { continue; }
        let h0 = gy-r.y;
        if (h0 > CLIMB_MAX*rs) { continue; }
        let w = select(select(1.0,2.5,e.kind == 1u),3.0,e.kind == 2u);
        for (var s = 0; s < 2; s++) {
            let side = select(-1.0,1.0,s == 0);
            let wall = select(r.x,r.x+r.z,side > 0.0);
            if (!free_at(wall+side*(8.0+half))) { continue; }
            let foot = wall-side*CLIMB_BAND+side*(55.0*k+4.0);
            let rank = w*1000.0-h0-0.2*abs(x-foot);
            if (rank > best) { best = rank; br = r; bs = side; bf = foot; }
        }
    }
    if (best < -1.0e8) { return ac; }
    if (gy-br.y < CLIMB_LOW*k) { return floor_cross(x,select(br.x-half-8.0,br.x+br.z+half+8.0,bs < 0.0)); }
    ac.a = vec4<f32>(A_CLIMB,0.0,0.0,select(-1.0,1.0,bf >= x));
    ac = act_at(ac,x,gy);
    ac.e = br;
    ac.g = vec4<f32>(bs,0.0,0.0,0.0);
    return ac;
}
// A floor crossing rises outside the occupied box before crossing its top.
// The same route handles every occupied surface, including low bars, and gizmos.
fn floor_cross(x: f32, next: f32) -> Act {
    var ac = act_zero(); let r = floor_obstacle(x,next);
    if (r.z == 0.0) { return ac; }
    let face = select(-1.0,1.0,next >= x);
    let half = max(cat_size().x*0.5,101.0*cat_k())+8.0;
    let start = select(r.x+r.z+half,r.x-half,face > 0.0);
    let end = select(r.x-half,r.x+r.z+half,face > 0.0);
    if (!free_at(start) || !free_at(end)) { return ac; }
    ac.a = vec4<f32>(A_CLIMB,14.0,0.0,face);
    ac.e = r; ac.g = vec4<f32>(0.0,0.0,1.0,0.0);
    ac = act_at(ac,x,floor_y());
    return climb_h(ac,start,floor_y()-49.0*cat_k(),start,r.y-49.0*cat_k());
}
// Roaming uses the climb's existing route and art. g.z marks a route;
// g.w marks the view wall, whose top is the ribbon's lower outline.
fn roam_start(x: f32, aim: vec2<f32>) -> Act {
    let crossing = floor_cross(x,aim.x);
    if (crossing.a.x != 0.0) { return crossing; }
    let v = view_pt(); let k = cat_k(); let gy = floor_y();
    var roof = GROUND*k+8.0;
    var best = distance(vec2<f32>(aim.x,gy),aim);
    var r = EDGE_NONE;
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i); let b = e.rect;
        if (e.kind == 1u && b.y < v.y*0.25) { roof = max(roof,b.y+b.w); }
        if (e.kind > 3u || b.z < cat_size().x || b.y < GROUND*k || b.y >= gy || b.y+b.w < cat_y()) { continue; }
        let goal_x = vec2<f32>(clamp(aim.x,b.x+cat_size().x*0.5,b.x+b.z-cat_size().x*0.5),b.y);
        let d = distance(goal_x,aim);
        if (d < best) { best = d; r = b; }
    }
    var view_wall = 0.0;
    if (abs(aim.y-roof) < best) { r = vec4<f32>(0.0,roof,v.x,gy-roof); view_wall = 1.0; }
    var ac = act_zero();
    if (r.z == 0.0) { return ac; }
    let side = select(-1.0,1.0,abs(x-r.x) > abs(x-r.x-r.z));
    ac.a = vec4<f32>(A_CLIMB,10.0,0.0,side);
    ac.e = r; ac.g = vec4<f32>(side,0.0,1.0,view_wall);
    return act_at(ac,x,gy);
}
// Save nudges use the same ledges and climb phases as roaming. q.z owns the route.
fn save_rect() -> vec4<f32> {
    if (!behaviour(32u)) { return EDGE_NONE; }
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i);
        if (e.kind == 4u && e.rect.z > 0.0 && e.rect.w > 0.0) { return e.rect; }
    }
    return EDGE_NONE;
}
fn nudge_start(x: f32, button: vec4<f32>) -> Act {
    let v = view_pt(); let gy = floor_y(); let half = cat_size().x*0.5;
    let cx = clamp(button.x+button.z*0.5,half,v.x-half);
    let bottom = button.y+button.w;
    var ledge = vec4<f32>(0.0,gy,v.x,CLIMB_BAND);
    var virtual_wall = 2.0;
    // The ribbon's lower outline is the view wall used by roaming.
    var roof = GROUND*cat_k()+8.0;
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i);
        if (e.kind == 1u && e.rect.y < v.y*0.25) { roof = max(roof,e.rect.y+e.rect.w); }
    }
    if (roof >= bottom && roof < ledge.y) {
        ledge = vec4<f32>(0.0,roof,v.x,gy-roof); virtual_wall = 1.0;
    }
    for (var i = 0u; i < min(sc.edge_count,16u); i++) {
        let e = sc_edge(i); let r = e.rect;
        if (e.kind > 3u || r.z < cat_size().x || cx < r.x+half || cx > r.x+r.z-half) { continue; }
        if (r.y < bottom || r.y >= ledge.y || r.y < GROUND*cat_k() || r.y+r.w < cat_y()) { continue; }
        ledge = r; virtual_wall = 0.0;
    }
    var ac = act_zero();
    let side = select(-1.0,1.0,abs(x-ledge.x) > abs(x-ledge.x-ledge.z));
    ac.a = vec4<f32>(A_CLIMB,select(0.0,3.0,virtual_wall > 0.5),0.0,side);
    ac.e = ledge; ac.g = vec4<f32>(side,0.0,1.0,virtual_wall);
    ac.q = vec4<f32>(cx,0.0,1.0,0.0);
    return act_at(ac,x,gy);
}
fn climb_h(ac: Act, x0: f32, y0: f32, x1: f32, y1: f32) -> Act { var o = ac; o.h = vec4<f32>(x0,y0,x1,y1); return o; }
fn climb_face(ac: Act, f: f32) -> Act { var o = ac; o.a.w = f; return o; }
fn climb_update(ac0: Act, dt: f32, view: vec2<f32>) -> Act {
    var ac = ac0;
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y(); let half = cat_size().x*0.5;
    if (sc.reduced_motion > 0.5 && ac.q.z < 0.5) { return act_end(ac,2.0); }
    var found = edge_find(ac.e);
    let roaming = ac.g.z > 0.5;
    if (roaming && ac.g.w > 0.5) { found = vec4<f32>(0.0,ac.e.y,view.x,gy-ac.e.y); }
    var ph = ac.a.y; let side = ac.g.x;
    var pos = act_pos(ac);
    if (found.z > 0.0) { ac.e = found; }
    let r = ac.e;
    let wallx = select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side > 0.0);
    // The occupied rectangle begins at the surface; CLIMB_BAND is only a wall inset.
    let topy = r.y;
    let low = gy-topy < CLIMB_LOW*k;
    if (found.z <= 0.0 && (ph < 8.0 || ph == 10.0)) {
        // the edge is gone: if the cat was on it, it drops to the floor where it is
        if (ph == 0.0 || ph == 10.0) { return act_end(ac,1.0); }
        let c0 = select(vec2<f32>(pos.x,pos.y-49.0*k),vec2<f32>(pos.x+side*50.0*k,pos.y+select(26.0*k,-26.0*k,ph == 1.0)),ph == 1.0 || ph == 7.0);
        let x1 = clamp(c0.x,half,view.x-half);
        ac = act_ph(ac,9.0);
        return climb_h(climb_face(ac,select(-1.0,1.0,x1 >= c0.x)),c0.x,c0.y,x1,gy-49.0*k);
    }
    ac.a.z += dt;
    let t = ac.a.z; let face = ac.a.w;
    let energy = clamp(sc.settings.y,0.0,3.0);
    let nudging = ac.q.z > 0.5;
    let stp = select(WALK_SPEED,RUN_SPEED*(0.5+energy*0.25),roaming && !nudging)*k*dt;
    if (ph == 14.0) {
        pos.x += clamp(ac.h.x-pos.x,-stp,stp);
        ac = act_at(ac,pos.x,gy);
        if (abs(ac.h.x-pos.x) < 1.0) { ac = act_ph(ac,11.0); }
    } else if (ph == 11.0 && t >= LEAP_LEN) {
        ac = act_at(act_ph(ac,12.0),ac.h.z,topy);
    } else if (ph == 12.0) {
        let clearance = max(half,101.0*k)+8.0;
        let end = select(r.x-clearance,r.x+r.z+clearance,face > 0.0);
        pos.x += clamp(end-pos.x,-stp,stp);
        ac = act_at(ac,pos.x,topy);
        if (abs(end-pos.x) < 1.0) {
            ac = act_ph(ac,13.0);
            ac = climb_h(ac,end,topy-49.0*k,end,gy-49.0*k);
        }
    } else if (ph == 13.0 && t >= LEAP_LEN) {
        return act_end(act_at(ac,ac.h.z,gy),1.0);
    } else if (ph == 10.0) {
        let aim = clamp(select(sc.pointer.x/max(sc.scale,0.01),ac.q.x,nudging),half,view.x-half);
        let f = select(-1.0,1.0,aim >= pos.x);
        let next = pos.x+clamp(aim-pos.x,-stp,stp);
        if (floor_obstacle(pos.x,next).z > 0.0) {
            let crossing = floor_cross(pos.x,aim);
            if (crossing.a.x != 0.0) { return crossing; }
            return act_end(ac,1.0);
        }
        pos.x = next;
        ac = climb_face(act_at(ac,pos.x,gy),f);
        if (abs(aim-pos.x) < 1.0) { ac = act_ph(ac,0.0); }
    } else if (ph == 0.0) {
        let foot = clamp(wallx+side*(55.0*k+4.0),cat_size().x*0.5,view.x-cat_size().x*0.5);
        let f = select(-1.0,1.0,foot >= pos.x);
        pos.x += clamp(foot-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,gy),f);
        if (abs(foot-pos.x) < 1.0) {
            ac = climb_face(act_at(ac,foot,gy),-side);
            if (low) {
                ac = act_ph(ac,2.0);
                ac = climb_h(ac,foot,gy-49.0*k,wallx-side*30.0*k,topy-49.0*k);
            } else { ac = act_ph(ac,1.0); ac.g.y = 0.0; ac = act_at(ac,wallx,gy-25.0*k); }
        }
    } else if (ph == 1.0) {
        ac.g.y += stp;
        pos = vec2<f32>(wallx,gy-25.0*k-ac.g.y);
        ac = act_at(ac,pos.x,pos.y);
        if (pos.y <= topy+66.0*k) {
            ac = act_ph(ac,2.0);
            ac = climb_h(ac,wallx+side*50.0*k,pos.y-26.0*k,wallx-side*30.0*k,topy-49.0*k);
            ac = climb_face(ac,-side);
        }
    } else if (ph == 2.0 && t >= LEAP_LEN) {
        ac = act_at(act_ph(ac,3.0),ac.h.z,topy);
    } else if (ph == 3.0) {
        var mid = r.x+r.z*0.5;
        if (roaming) { mid = clamp(sc.pointer.x/max(sc.scale,0.01),r.x+half,r.x+r.z-half); }

        if (nudging) { mid = ac.q.x; }
        if (roaming && !nudging && ac.q.y > 0.5) {
            mid = ac.q.x;
            let old = textureLoad(sc_state_prev,vec2<i32>(2,0),0);
            if (length(sc.pointer/max(sc.scale,0.01)-old.xy*view) > 0.25) { ac.q.y = 0.0; }
        }
        let f = select(-1.0,1.0,mid >= pos.x);
        pos.x += clamp(mid-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,topy),f);
        if (abs(mid-pos.x) < 1.0) { ac = act_ph(ac,4.0); }
    } else if (ph == 4.0) {
        ac = act_at(ac,pos.x,topy);
        if (nudging) {
            if (abs(ac.q.x-pos.x) > 1.0) { ac = act_ph(ac,3.0); }
        } else if (roaming) {
            let pointer = sc.pointer/max(sc.scale,0.01);
            let old = textureLoad(sc_state_prev,vec2<i32>(2,0),0);
            let moving = length(pointer-old.xy*view) > 0.25;
            let goal_x = clamp(pointer.x,r.x+half,r.x+r.z-half);
            if (moving && abs(goal_x-pos.x) > 2.0) { ac = act_ph(ac,3.0); }
            else if (energy == 0.0 || (moving && (pointer.y > topy+cat_size().y || pointer.x < r.x || pointer.x > r.x+r.z))) { ac = act_ph(ac,5.0); }
            else if (t > 18.0/max(energy,0.25)) {
                ac = act_ph(ac,3.0);
                // Idle wandering alternates between the two ends of this surface.
                ac.q.x = select(r.x+half,r.x+r.z-half,pos.x < r.x+r.z*0.5);
                ac.q.y = 1.0;
            }
        } else if (t >= climb_rest_len()) { ac = act_ph(ac,5.0); }
    } else if (ph == 5.0) {
        let xe = wallx-side*select(21.0*k,10.0*k,low);
        pos.x += clamp(xe-pos.x,-stp,stp);
        ac = climb_face(act_at(ac,pos.x,topy),side);
        if (abs(xe-pos.x) < 1.0) {
            if (low) {
                ac = act_ph(ac,8.0);
                ac = climb_h(ac,xe,topy-49.0*k,wallx+side*(60.0*k),gy-49.0*k);
            } else { ac = act_ph(ac,6.0); ac = act_at(ac,wallx,topy); }
        }
    } else if (ph == 6.0 && t >= 1.16) {
        ac = act_at(act_ph(ac,7.0),wallx,topy+1.0); ac.g.y = 0.0;
    } else if (ph == 7.0) {
        ac.g.y += stp;
        pos = vec2<f32>(wallx,topy+1.0+ac.g.y);
        ac = act_at(ac,pos.x,pos.y);
        if (pos.y >= gy-70.0*k) {
            ac = act_ph(ac,8.0);
            ac = climb_h(ac,wallx+side*42.0*rs,pos.y+22.0*rs,wallx+side*88.0*rs-side*39.0*k,gy-49.0*k);
            ac = climb_face(ac,side);
        }
    } else if ((ph == 8.0 || ph == 9.0) && t >= LEAP_LEN) {
        return act_end(act_at(ac,ac.h.z,gy),1.0);
    }
    return ac;
}
fn climb_rest_len() -> f32 { return 16.0+groom_len()+stretch_len()+2.0; }
// The rest on top: sit, groom, sit, loaf, stretch, sit, as modes of the plain visit.
fn climb_rest_mode(t: f32) -> vec2<f32> {   // (mode, age)
    let g = groom_len(); let a = 5.0+g; let b = a+3.0; let c = b+8.0; let d = c+stretch_len();
    if (t < 5.0) { return vec2<f32>(2.0,t); }
    if (t < a) { return vec2<f32>(11.0,t-5.0); }
    if (t < b) { return vec2<f32>(2.0,t-a); }
    if (t < c) { return vec2<f32>(10.0,t-b); }
    if (t < d) { return vec2<f32>(12.0,t-c); }
    return vec2<f32>(2.0,t-d);
}
fn climb_draw(ac: Act, seed: f32) -> Draw {
    var corner_ac = array<vec2<f32>,4>(vec2<f32>(106.0,74.0),vec2<f32>(106.0,74.0),vec2<f32>(106.0,52.0),vec2<f32>(106.0,26.0));
    let k = cat_k(); let rs = ride_scale(); let gy = floor_y();
    let ph = ac.a.y; let t = ac.a.z; let face = ac.a.w; let side = ac.g.x;
    let r = ac.e; let pos = act_pos(ac);
    var walk = WALK; var stride = WALK_STRIDE;
    if (ac.g.z > 0.5 && ac.q.z < 0.5) { walk = RUN; stride = RUN_STRIDE; }
    let wallx = select(r.x+CLIMB_BAND,r.x+r.z-CLIMB_BAND,side > 0.0);
    // The occupied rectangle begins at the surface; CLIMB_BAND is only a wall inset.
    let topy = r.y;
    if (ph == 11.0 || ph == 13.0) { return leap_draw(t,ac.h.xy,ac.h.zw,face,0.0); }
    if (ph == 12.0) { return draw_stand(gait(pos.x,face,walk,stride),pos.x,topy,face); }
    if (ph == 0.0 || ph == 10.0 || ph == 14.0) { return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),gy,face); }
    if (ph == 3.0 || ph == 5.0) { return draw_stand(gait(pos.x,face,walk,stride),snap(pos.x,face,walk,stride),topy,face); }
    if (ph == 4.0) {
        if (ac.q.z > 0.5) { return draw_stand(LOOK_UP.x+floor(t*LOOK_UP.z)%LOOK_UP.y,pos.x,topy,face); }
        var m = climb_rest_mode(t);
        if (ac.g.z > 0.5) {
            let b = textureLoad(sc_state,vec2<i32>(0,0),0);
            let quiet = textureLoad(sc_state,vec2<i32>(2,0),0).z;
            m = vec2<f32>(select(2.0,3.0,quiet >= 4.0 && t > 24.0),t);
            if (b.y == 16.0 || b.y == 17.0) { m = b.yz; }
        }
        let cell_ = pose_at(m.x,pos.x,topy-GROUND*k+55.0*k,m.y,face,seed);
        return draw_stand(cell_,pos.x,topy,face);
    }
    if (ph == 1.0 || ph == 7.0) {
        let cyc = max(SIDE_STRIDE*k,1.0);
        let off = select(2.0/16.0,0.0,ph == 1.0);
        let f = SIDE.x+(floor(fract(ac.g.y/cyc+off)*SIDE.y+0.5)%SIDE.y);
        var d = draw_new(f,vec2<f32>(wallx,pos.y),vec2<f32>(50.0,29.0),side,k);
        d.fy = select(1.0,-1.0,ph == 1.0);
        return d;
    }
    if (ph == 6.0) {
        let i = select(select(select(3u,2u,t < 0.96),1u,t < 0.68),0u,t < 0.28);
        return draw_new(CORNER.x+f32(i),vec2<f32>(wallx,topy),corner_ac[i],side,k);
    }
    // 2, 8, 9: a leap from h.xy to h.zw (body centres)
    let lift = select(38.0*rs,min(38.0*rs+0.35*abs(ac.h.y-ac.h.w),120.0*rs),ph == 2.0);
    return leap_draw(t,ac.h.xy,ac.h.zw,face,lift);
}
