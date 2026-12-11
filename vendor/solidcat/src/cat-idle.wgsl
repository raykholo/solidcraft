// The idle visit.  After five minutes with the pointer unmoved (and nothing held, running, or clicked) a cat that
// is out of sight walks in at the height of the view gizmo (an edge of kind 3), sits beside it, bats it, and
// then, while it sits and watches, asks the host to turn the view slowly (`idle_turn`).  The host stops and puts
// the view back on the first input of any kind; the cat sees the pointer move or a button press, flicks its
// tail once more if it has the time and trots off.  Study: v8-idle/studies.py.
//   ph 0 walk in, 1 sit, 2 look up, 3 tap, 4 side swipe, 5 watch the view turn, 6 satisfied flick, 7 trot off.
const IDLE_WATCH_MAX = 40.0;   // the host's own turn ends by itself after two turns, about 36 s at 20 degrees
fn idle_start(g: vec4<f32>, view: vec2<f32>) -> Act {
    var ac = act_zero();
    let s = cat_size(); let rs = ride_scale();
    let from_left = g.x+g.z*0.5 > view.x*0.5;
    let face = select(-1.0,1.0,from_left);
    ac.a = vec4<f32>(A_IDLE,0.0,0.0,face);
    ac = act_at(ac,select(view.x+s.x,-s.x,from_left),g.y+g.w+16.0*rs);
    ac.e = g;
    return ac;
}
fn idle_stop_x(ac: Act) -> f32 { return ac.e.x+ac.e.z*0.5-ac.a.w*52.0*ride_scale(); }
fn idle_update(ac0: Act, dt: f32, view: vec2<f32>, moved: bool) -> Act {
    var ac = ac0; let k = cat_k(); let s = cat_size();
    if (sc.reduced_motion > 0.5) { return act_end(ac,2.0); }
    var ph = ac.a.y; var pos = act_pos(ac);
    let g = edge_gizmo();
    if (g.z > 0.0) { ac.e = g; }
    if (ph < 7.0 && (moved || g.z <= 0.0)) {
        if (ph == 0.0) { return act_end(ac,2.0); }
        ac = act_ph(ac,7.0); ph = 7.0;
    }
    ac.a.z += dt;
    let t = ac.a.z;
    let face = ac.a.w;
    if (ph == 0.0) {
        let xs = idle_stop_x(ac);
        pos.x += face*WALK_SPEED*k*dt;
        if ((pos.x-xs)*face >= 0.0) { pos.x = xs; ac = act_ph(ac,1.0); }
        ac = act_at(ac,pos.x,g.y+g.w+16.0*ride_scale());
    } else if (ph == 1.0 && t >= 0.5) { ac = act_ph(ac,2.0); }
    else if (ph == 2.0 && t >= 0.4) { ac = act_ph(ac,3.0); }
    else if (ph == 3.0 && t >= 0.5625) { ac = act_ph(ac,4.0); }
    else if (ph == 4.0 && t >= 0.375) { ac = act_ph(ac,5.0); }
    else if (ph == 5.0 && t >= IDLE_WATCH_MAX) { ac = act_ph(ac,6.0); }
    else if (ph == 6.0 && t >= 2.5) { ac = act_ph(ac,7.0); }
    else if (ph == 7.0) {
        pos.x -= face*RUN_SPEED*k*dt;
        ac = act_at(ac,pos.x,pos.y);
        if (pos.x < -s.x || pos.x > view.x+s.x) { return act_end(ac,2.0); }
    }
    return ac;
}
// How fast the host should turn the view, degrees per second: only while the cat watches.
fn idle_turn() -> f32 {
    let a = textureLoad(sc_state,vec2<i32>(4,0),0);
    if (sc.reduced_motion > 0.5 || a.x != A_IDLE || a.y != 5.0) { return tree_turn(); }
    return IDLE_SPIN;
}
fn idle_draw(ac: Act) -> Draw {
    let t = ac.a.z; let ph = ac.a.y; let face = ac.a.w; let pos = act_pos(ac);
    let gy = pos.y;
    if (ph == 0.0) { return draw_stand(gait(pos.x,face,WALK,WALK_STRIDE),snap(pos.x,face,WALK,WALK_STRIDE),gy,face); }
    if (ph == 7.0) {
        let out = -face;
        return draw_stand(gait(pos.x,out,RUN,RUN_STRIDE),snap(pos.x,out,RUN,RUN_STRIDE),gy,out);
    }
    var c = SIT.x+floor(t*SIT.z)%4.0;
    if (ph == 2.0) { c = WATCH.x+1.0; }
    else if (ph == 3.0) { c = BAT.x+select(0.0,1.0,t >= 0.25 && t < 0.4375); }
    else if (ph == 4.0) { c = BAT.x+select(3.0,2.0,t < 0.25); }
    else if (ph == 5.0) {
        var look = array<f32,4>(0.0,1.0,2.0,1.0);
        c = WATCH.x+look[u32(floor(t/1.2))%4u];
    } else if (ph == 6.0) {
        var fl = array<f32,4>(0.0,1.0,2.0,1.0);
        c = FLICK.x+fl[u32(floor(t*FLICK.z))%4u];
    }
    return draw_stand(c,pos.x,gy,face);
}
