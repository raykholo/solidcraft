// RGBA16F state texels (half floats, so nothing is accumulated past what a half can hold):
//   0: x (high part, normalized), mode, age in the mode (s, capped at 15), facing
//   1: clock (s mod 8), clicks, visit stamp, wait stamp (a stamp is seconds mod 128, divided by 128)
//   2: normalized pointer, quiet time, x (low part: what the half dropped, times 1024)
//   3: pounce/approach start x (normalized), target x (normalized), visit seed, pointer reaction (0 pounce, 1 walk over)
// Modes: 0 hidden, 1 walk, 2 sit, 3 nap, 4 get up, 5 leave, 6 flee (trot), 7 walk over to the pointer,
//        8 watch the pointer, 9 pounce (notice, crouch, wiggle, launch, flight, landing, settle),
//        10 loaf, 11 groom, 12 stretch, 13 stalk, 14 refusal alert/retreat.
// The pointer, resting low in an empty view: the cat sits and watches it (ears, tail), then either a
// short pounce or a plain walk over; once a visit.
// A visit: walk in (sometimes to a spot beside a panel edge) -> sit -> groom, loaf, or stretch in turns ->
// nap after a long idle -> get up, stretch, walk out.  Ears turn toward a near pointer, the tail flicks and
// it gives an occasional slow blink while it sits or loafs; those are chosen when drawing.
// Walking, trotting, and stalking pick the frame from the distance travelled, so a planted paw
// stays put on the ground at any speed, size, or frame rate.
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
    if (px.texel.y == 17u) { return yarn_state(px.texel.x); }
    if (px.texel.y >= 1u) { return hole_scan(px.texel); }   // rows 1 and up: the hole scan
    let v = view_pt(); let s = cat_size(); let k = s.x/170.0;
    let clock = sc.time % 8.0; let clicks = f32(sc.clicks % 1024u);
    var b = textureLoad(sc_state_prev, vec2<i32>(0,0),0);
    var t = textureLoad(sc_state_prev, vec2<i32>(1,0),0);
    var old = textureLoad(sc_state_prev, vec2<i32>(2,0),0);
    var jump = textureLoad(sc_state_prev, vec2<i32>(3,0),0);
    var dt = clamp((clock-t.x+8.0)%8.0,0.0,0.1);
    if (sc.frame < 0.5) {
        b = vec4<f32>((v.x-s.x*0.5-8.0)/v.x,2.0,0.0,-1.0);
        t = vec4<f32>(clock,clicks,stamp_ago(0.0),stamp_ago(0.0)); dt = 0.0;
        old.w = 0.0;
        jump = vec4<f32>(0.0,0.0,rnd(1.0),0.0);
    }
    var ac = act_load(true);
    if (sc.frame < 0.5) { ac = act_zero(); }
    let tr = tree_read();
    let ac_t0 = ac.a.z; let ac_ph0 = ac.a.y; let ac_a0 = ac.a.x;
    var toy = textureLoad(sc_state_prev, vec2<i32>(11,0),0);
    if (sc.frame < 0.5) { toy = vec4<f32>(0.0); }
    let pointer = sc.pointer/max(sc.scale,0.01);
    // Exclusive ownership: bypass every visit, climb, ride, and nudge decision.
    if (behaviour(64u) || ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK) {
        if (behaviour(64u)) {
            var facing = select(-1.0,1.0,b.w >= 0.0);
            let delta = pointer-old.xy*v;
            if (sc.frame > 0.5 && abs(delta.x) > 0.001) { facing = sign(delta.x); }
            var frame = BAT.x; var anchor = vec2<f32>(136.6,30.8);
            if (sc.frame > 0.5 && length(delta)/max(dt,0.001) > 180.0) {
                frame = POUNCE.x+6.0; anchor = vec2<f32>(155.56,72.64);
            }
            if (behaviour(128u)) { frame = BAT.x+1.0; anchor = vec2<f32>(143.8,15.2); }
            if (sc.reduced_motion > 0.5) { frame = SIT.x; anchor = vec2<f32>(99.4,100.4); }
            ac = act_zero(); ac.a = vec4<f32>(A_AGENT,0.0,0.0,facing);
            ac.e = vec4<f32>(frame,anchor,0.0);
            ac = act_at(ac,pointer.x,pointer.y);
        } else {
            if (ac.a.x == A_AGENT) { ac.a.x = A_HAND_BACK; ac.h = vec4<f32>(act_pos(ac),0.0,0.0); }
            ac.a.z = min(ac.a.z+dt,0.45);
            let u = smoothstep(0.0,0.45,ac.a.z);
            let landing_goal = vec2<f32>(ac.h.x,floor_y()+(ac.e.z-GROUND)*k);
            let landing = mix(ac.h.xy,landing_goal,u);
            ac = act_at(ac,landing.x,landing.y);
        }
        let centre = act_pos(ac).x-ac.a.w*(ac.e.y-85.0)*k;
        let xn = centre/v.x; let hi = floor(xn*1024.0)/1024.0;
        let agent_face = ac.a.w;
        if (ac.a.x == A_HAND_BACK && ac.a.z >= 0.45) { ac = act_zero(); }
        if (px.texel.x == 0u) { return vec4<f32>(hi,2.0,0.0,agent_face); }
        if (px.texel.x == 1u) { return vec4<f32>(clock,clicks,stamp_ago(0.0),stamp_ago(0.0)); }
        if (px.texel.x == 2u) { return vec4<f32>(pointer/v,0.0,(xn-hi)*1024.0); }
        if (px.texel.x == 4u) { return ac.a; }
        if (px.texel.x == 5u) { return ac.p; }
        if (px.texel.x == 6u) { return ac.e; }
        if (px.texel.x == 8u) { return ac.h; }
        if (px.texel.x == 15u) { return vec4<f32>(sc_value(15u),0.0,0.0,0.0); }
        return vec4<f32>(0.0);
    }
    let inside = all(sc.pointer >= vec2<f32>(0.0)) && all(sc.pointer < sc.size);
    var empty = inside && sc.activity == 0u;
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        if (all(pointer >= r.xy) && all(pointer <= r.xy+r.zw)) { empty = false; }
    }
    var quiet = 0.0;
    if ((empty || (inside && sc.settings.y > 0.0)) && dt > 0.0 && length(pointer-old.xy*v) <= 18.0*dt+0.25) { quiet = min(old.z+dt,4.0); }
    var x = clamp((b.x+old.w/1024.0)*v.x,-s.x,v.x+s.x);
    var mode = b.y; var age = min(b.z+dt,15.0); var face = b.w;
    // How long the pointer has been left alone (whole seconds and a fraction, so a half can hold it).
    let moved = sc.frame < 0.5 || length(pointer-old.xy*v) > 3.0 || sc.activity != 0u || clicks != t.y;
    var idle_s = ac.m.x; var idle_f = ac.m.y; var flags = u32(ac.m.z);
    if (moved) { idle_s = 0.0; idle_f = 0.0; flags = flags & ~2u; }
    else {
        idle_f += dt;
        if (idle_f >= 1.0) { idle_f -= 1.0; idle_s = min(idle_s+1.0,2000.0); }
    }

    // Texel 12: previous ages and once-per-event consumed flags.
    var events = textureLoad(sc_state_prev,vec2<i32>(12,0),0);
    let saved = sc_value(8u); let refused = sc_value(9u);
    if (sc.frame < 0.5) { events = vec4<f32>(-1.0,-1.0,0.0,0.0); }
    // Tolerance covers half-float rounding.
    if (saved < 0.0 || saved < events.x-0.02) { events.z = 0.0; }
    if (refused < 0.0 || refused < events.y-0.02) { events.w = 0.0; }
    events.x = saved; events.y = refused;
    let signal = sc_value(15u);
let previous_signal = textureLoad(sc_state_prev,vec2<i32>(15,0),0).x;
if (signal != previous_signal && signal != 0.0) {
if (ac.a.x != A_CLIMB || ac.g.z < 0.5) { ac = act_zero(); } mode = select(17.0,16.0,signal > 0.0); age = 0.0;
}
if ((mode == 16.0 || mode == 17.0) && age > 3.0) { mode = 2.0; }
let energy = clamp(sc.settings.y,0.0,3.0);
let s_mode = mode; let s_age = age; let s_face = face; let s_x = x; let s_t = t; let s_jump = jump;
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
    if ((mode == 2.0 || (mode >= 10.0 && mode <= 14.0)) && !free_at(x)) { mode = 1.0; }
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
    if (mode == 2.0 && b.y == mode && age > (6.0+4.0*jump.z)/max(energy,0.25)) {
        let prey = x+face*s.x*1.5;
        if (visit > 30.0) { mode = 10.0; }
        else if (r < 0.1 && free_at(prey) && free_at(prey+face*s.x*0.6)) { mode = 13.0; jump.y = prey/v.x; }
        else if (r < 0.4) { mode = 11.0; }
        else if (r < 0.75) { mode = 10.0; }
        else { mode = 12.0; }
    }
    if (mode == 11.0 && b.y == mode && age >= groom_len()) { mode = select(2.0,10.0,r < 0.5); }
    if (mode == 10.0 && b.y == mode && age > 8.0+6.0*jump.z) {
        if (visit > 30.0 && (energy == 0.0 || quiet >= 4.0)) { mode = 3.0; } else { mode = select(2.0,11.0,r < 0.5); }
    }
    // A night nap waits for the pointer to rest: a moving pointer keeps the cat up.
    if (night_nap() && (mode == 2.0 || mode == 10.0) && visit > 10.0 && quiet >= 4.0) { mode = 3.0; }
    // One optional play per visit, early on, only within the bottom strip.
    if (energy > 0.0 && (mode == 1.0 || mode == 2.0) && visit < 14.0 && quiet > 1.0 && abs(pointer.y-(cat_y()+s.y*0.5)) < s.y*0.5) {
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
    if (mode == 3.0 && energy > 0.0 && visit > 58.0) { mode = 4.0; }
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

    let reacting = sc.reduced_motion < 0.5 && ac.a.x == 0.0 && sc.activity == 0u && clicks == t.y && free_at(x);
    if (reacting && (mode == 2.0 || mode == 10.0)) {
        if (behaviour(2u) && refused >= 0.0 && refused < 4.0 && events.w < 0.5 && sc_value(10u) >= 0.0 && sc_value(11u) >= 0.0) {
            events.w = 1.0; mode = 14.0;
        } else if (behaviour(1u) && saved >= 0.0 && saved < 3.0 && events.z < 0.5) {
            events.z = 1.0; mode = 12.0;
        } else if (behaviour(4u) && abs(sc_value(12u)) > 0.15) { face = select(-1.0,1.0,sc_value(12u) > 0.0); }
    }
    if (mode == 14.0) {
        let point = vec2<f32>(sc_value(10u),sc_value(11u));
        face = select(-1.0,1.0,point.x >= x);
        if (!behaviour(2u) || refused < 0.0 || refused >= 4.0 || !reacting) { mode = 2.0; }
        else if (age < 0.65 && length(point-vec2<f32>(x,floor_y())) < s.x*2.0) {
            let away = x-face*RUN_SPEED*k*dt;
            if (free_at(away)) { x = away; }
        }
    }
    // ---- acts: they take the cat over, the visit above is paused and its values put back ----
    if (energy == 0.0 && mode == 2.0 && age > 4.0) { mode = 3.0; }
if (mode == 0.0 || mode == 5.0 || mode == 6.0) { mode = 1.0; }
let started_visit = b.y == 0.0 && mode == 1.0;
    let button = save_rect();
    if (button.z > 0.0) {
        if (ac.a.x != A_CLIMB || ac.q.z < 0.5) { ac = nudge_start(s_x,button); }
        ac.q.x = clamp(button.x+button.z*0.5,s.x*0.5,v.x-s.x*0.5);
    } else if (ac.a.x == A_CLIMB && ac.q.z > 0.5) {
        ac.q.z = 0.0; ac.q.y = 0.0;
        if (ac.g.w > 1.5) { ac = act_end(ac,1.0); }
    }
    if (ac.a.x != 0.0) { mode = s_mode; age = s_age; face = s_face; x = s_x; t = s_t; jump = s_jump; }
    let reduced = sc.reduced_motion > 0.5;
    if (reduced && ac.a.x != 0.0 && !(ac.a.x == A_CLIMB && ac.q.z > 0.5)) { ac = act_end(ac,2.0); }
    else if (ac.a.x == A_CLIMB) {
        if (ac.q.z > 0.5 || (s_mode != 16.0 && s_mode != 17.0)) { ac = climb_update(ac,dt,v); }
    }
    else if (ac.a.x == A_RIDE) {
        ac = ride_update(ac,pointer,dt,v,sc.activity != 0u || !inside);
    }
    else if (ac.a.x == A_HOLE) { ac = hole_update(ac,dt); }
    else if (ac.a.x == A_IDLE) { ac = idle_update(ac,dt,v,moved); }
    else if (ac.a.x == A_TREE) { ac = tree_update(ac,dt,v,moved,tr); }
    else if (!reduced && !behaviour(256u)) {
        let rs = ride_scale(); let gy = floor_y();
        if (started_visit) { flags = flags & ~1u; }
        // the idle visit: to the cat tree when the host shows one, else to the view gizmo
        let due = b.y == 0.0 && idle_s >= IDLE_AFTER && (flags & 2u) == 0u;
        let g = select(EDGE_NONE,edge_gizmo(),due && !tr.ok);
        let roam = energy > 0.0 && inside && mode != 16.0 && mode != 17.0 &&
            (idle_s < 1.0 || age > 18.0/max(energy,0.25));
        if (roam) {
            x = s_x;
            ac = roam_start(x,pointer);
        } else if (due && tr.ok) {
            ac = tree_start(tr,v); flags = flags | 2u;
        } else if (g.z > 0.0) {
            ac = idle_start(g,v); flags = flags | 2u;
        } else if (started_visit) {
            // a new visit may start with a hole or a climb, when the host gives the cat the inputs for them
            let r7 = rnd(7.0);
            if (r7 < 0.2 && depth_ok()) { ac = hole_start(hole_best(),v,rnd(8.0) < 0.5); }
            else if (r7 < 0.55 && sc.edge_count > 0u) { ac = climb_start(-s.x); }
        } else if ((mode == 2.0 || mode == 10.0) && b.y == mode && quiet > 0.5 && (flags & 1u) == 0u && visit < 50.0
                   && abs(pointer.x-x) < R_REACH_X*rs && pointer.y > gy-R_REACH_UP*rs && pointer.y < gy-62.0*rs) {
            ac = ride_start(act_zero(),x,pointer/rs,select(-1.0,1.0,pointer.x >= x));
            flags = flags | 1u;
        }
        if (energy > 0.0 && inside && ac.a.x == 0.0 && mode != 16.0 && mode != 17.0 && (idle_s < 4.0 || idle_s > 18.0/energy)) {
            var aim = clamp(pointer.x,s.x*0.5,v.x-s.x*0.5);
            if (idle_s > 18.0/energy) {
                aim = mix(s.x*0.5,v.x-s.x*0.5,step(0.5,fract(sc.time*energy/36.0)));
            }
            x = s_x;
            if (free_at(aim)) {
                face = select(-1.0,1.0,aim >= x);
                let speed = RUN_SPEED*k*(0.5+energy*0.25)*dt;
                x += clamp(aim-x,-speed,speed);
                mode = select(6.0,2.0,abs(aim-x) < 1.0);
            } else { mode = 2.0; }
        }
        if (ac.a.x != 0.0) { mode = 15.0; }
    }
    // Yarn overrides pointer and tree play; naps, Save, and agent signals win.
    if (behaviour(256u) && !behaviour(64u) && button.z <= 0.0 && s_mode != 3.0 && s_mode != 16.0 && s_mode != 17.0 && ac.a.x == 0.0) {
        let ball = textureLoad(sc_state_prev,vec2<i32>(0,17),0);
        let aim = clamp(ball.x-face*40.0*k,s.x*0.5,v.x-s.x*0.5);
        face = select(-1.0,1.0,ball.x >= x);
        let step_x = x+clamp(aim-x,-RUN_SPEED*k*dt,RUN_SPEED*k*dt);
        if (free_at(step_x)) { x = step_x; }
        mode = select(6.0,8.0,abs(aim-x) < 3.0);
    }
    // Placement must check the swept path as well as a free destination.
    if (ac.a.x == 0.0 && floor_obstacle(s_x,x).z > 0.0) {
        let next = x; x = s_x; face = -face; mode = 2.0;
        if (!reduced && energy > 0.0) { ac = floor_cross(s_x,next); }
        if (ac.a.x != 0.0) { mode = 15.0; }
    }
    if (ac.a.x == 0.0 && ac.m.w != 0.0) {
        // an act has just ended: the visit sits where the cat is, or the cat is gone until the next visit
        if (ac.m.w == 1.0) { mode = 2.0; x = act_pos(ac).x; face = select(-1.0,1.0,ac.a.w >= 0.0); }
        else { mode = 0.0; t.w = stamp_ago(0.0); }
        age = 0.0; b.y = mode;
    }
    if (energy == 0.0 && ac.a.x == 0.0 && idle_s > 10.0 && (mode == 2.0 || mode == 3.0 || mode == 10.0)) {
x = select(x,spot,spot >= 0.0);
}
ac.m = vec4<f32>(idle_s,idle_f,f32(flags),0.0);
    if (mode != b.y) { age = 0.0; }
    // x is stored as a multiple of 1/1024 (exact in a half) plus the remainder, so a slow step is not rounded away.
    let xn = x/v.x;
    let hi = floor(xn*1024.0)/1024.0;
    if (px.texel.x == 15u) { return vec4<f32>(signal,0.0,0.0,0.0); }
if (px.texel.x == 0u) { return vec4<f32>(hi,mode,age,face); }
    if (px.texel.x == 1u) { return vec4<f32>(clock,clicks,t.z,t.w); }
    if (px.texel.x == 2u) { return vec4<f32>(pointer/v,quiet,(xn-hi)*1024.0); }
    if (px.texel.x == 3u) { return jump; }
    if (px.texel.x == 4u) { return ac.a; }
    if (px.texel.x == 5u) { return ac.p; }
    if (px.texel.x == 6u) { return ac.e; }
    if (px.texel.x == 7u) { return ac.g; }
    if (px.texel.x == 8u) { return ac.h; }
    if (px.texel.x == 9u) { return ac.q; }
    if (px.texel.x == 10u) { return ac.m; }
    if (px.texel.x == 11u) {
        var kick = 0.0;
        if (ac_a0 == A_TREE && ac.a.x == A_TREE && ac_ph0 == 7.0 && ac.a.y == 7.0) { kick = tree_kick(ac_t0,ac.a.z,ac.a.w); }
        return toy_state(toy,kick,dt,tr.ok && sc.reduced_motion < 0.5);
    }

    if (px.texel.x == 12u) { return events; }
    // Two print-pair ring entries, using the remaining two host sprites.
    if (px.texel.x == 13u || px.texel.x == 14u) {
        var p = textureLoad(sc_state_prev,vec2<i32>(px.texel),0);
        if (sc.frame < 0.5 || !behaviour(8u) || reduced) { return vec4<f32>(0.0); }
        if (p.z > 0.5 && ring(p.y) >= 4.0) { p.z = 0.0; }
        let slot = 13u+u32(floor((sc.time % 128.0)*2.0) % 2.0);
        let walking = mode == 1.0 || mode == 5.0 || mode == 6.0 || mode == 7.0 || mode == 13.0;
        if (px.texel.x == slot && walking && ac.a.x == 0.0 && free_at(x) && abs(x-s_x) > 0.001 && (p.z < 0.5 || ring(p.y) >= 0.9)) {
            p = vec4<f32>(x/v.x,stamp_ago(0.0),1.0,0.0);
        }
        return p;
    }
    return vec4<f32>(0.0);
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
fn act_draw(ac: Act) -> Draw {
    if (ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK) { return agent_draw(ac); }
    let seed = textureLoad(sc_state,vec2<i32>(3,0),0).z;
    if (ac.a.x == A_CLIMB) { return climb_draw(ac,seed); }
    if (ac.a.x == A_RIDE) { return ride_draw(ac); }
    if (ac.a.x == A_HOLE) { return hole_draw(ac); }
    if (ac.a.x == A_TREE) { return tree_draw(ac,seed); }
    return idle_draw(ac);
}

fn print_place(i: u32) -> ScSprite {
    let p = textureLoad(sc_state,vec2<i32>(i32(i)+11,0),0);
    let k = cat_k(); let x = p.x*view_pt().x;
    let show = behaviour(8u) && sc.reduced_motion < 0.5 && p.z > 0.5 && ring(p.y) < 4.0 && free_at(x);
    return ScSprite(vec4<f32>(x-12.0*k,floor_y()-5.0*k,24.0*k,10.0*k),u32(show),0u);
}
fn print_overlay(px: ScSpritePixel) -> vec4<f32> {
    let p = textureLoad(sc_state,vec2<i32>(i32(px.index)+11,0),0);
    let a = (px.uv-vec2<f32>(0.25,0.3))/vec2<f32>(0.16,0.25);
    let b = (px.uv-vec2<f32>(0.75,0.7))/vec2<f32>(0.16,0.25);
    let oval = 1.0-smoothstep(0.5,1.0,min(dot(a,a),dot(b,b)));
    return vec4<f32>(mix(sc.bottom.rgb,sc.text.rgb,0.5),oval*0.16*max(0.0,1.0-ring(p.y)/4.0));
}
fn place(i: u32) -> ScSprite {
    if (i == 1u) { return toy_place(); }   // the cat tree's toy, whenever the tree is there
    if (i == 3u && yarn_visible()) { return yarn_place(); }
    if (i == 2u || i == 3u) { return print_place(i); }
    if (i > 3u) { return ScSprite(vec4<f32>(0.0),0u,0u); }
    let ac = act_load(false);
    if (ac.a.x != 0.0 && (ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK || sc.reduced_motion < 0.5 || (ac.a.x == A_CLIMB && ac.q.z > 0.5))) {
        // an act: its own box, and no clicks (a pointer that is ridden must not be caught)
        let d = act_draw(ac);
        return ScSprite(draw_box(d),u32(d.show),u32(d.show && ac.a.x == A_CLIMB && ac.g.z > 0.5));
    }
    let b = textureLoad(sc_state,vec2<i32>(0,0),0); let s = cat_size();
    var x = cat_x(b); var show = b.y != 0.0;
    if (sc.reduced_motion > 0.5) {
        x = select(free_spot(false),x,behaviour(256u)); show = x >= 0.0 && free_at(x);
    }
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
    return pose_at(mode,x,cat_y()+cat_size().y*0.5,age,face,seed);
}
// `yc` is the height of the cat's centre: the ears turn toward a pointer near it.
fn pose_at(mode: f32, x: f32, yc: f32, age: f32, face: f32, seed: f32) -> f32 {

    let s = cat_size(); let t = sc.time;
    if (behaviour(256u) && mode == 8.0) {
        let ball = textureLoad(sc_state,vec2<i32>(2,17),0);
        if (ball.w > 2.5) { return BAT.x+min(BAT.y-1.0,floor((3.0-ball.w)*BAT.z)); }
        return WATCH.x+floor(sc.time*WATCH.z)%WATCH.y;
    }
if (mode == 16.0) { return SIT.x+4.0; }
if (mode == 17.0) { return EAT.x+floor(age*EAT.z)%EAT.y; }
    if (mode == 14.0) {
        if (age < 0.65 && length(vec2<f32>(sc_value(10u),sc_value(11u))-vec2<f32>(x,floor_y())) < s.x*2.0) { return gait(x,-face,RUN,RUN_STRIDE); }
        return rest(SIT.x,0.0,4.0,7.0,9.0,1.0,true,seed);
    }
    if ((mode == 2.0 || mode == 10.0) && behaviour(4u) && abs(sc_value(12u)) > 0.15) { return 161.0+floor(sc.time*3.0)%3.0; }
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
    let near = inside && length(pp-vec2<f32>(x,yc)) < 240.0;
    let ear = select(2.0,1.0,(pp.x-x)*face >= 0.0);
    if (mode == 10.0) {
        let q = floor(t*LOAF.z)%4.0;
        return rest(LOAF.x,select(q,1.0,q == 3.0),3.0,6.0,8.0,ear,near,seed);
    }
    return rest(SIT.x,floor(t*SIT.z)%4.0,4.0,7.0,9.0,ear,near,seed);
}
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    if (px.index == 3u && yarn_visible()) { return yarn_overlay(px); }
    if (px.index == 2u || px.index == 3u) { return print_overlay(px); }
    if (px.index == 1u) { return toy_overlay(px); }
    let ac = act_load(false);
    if (ac.a.x != 0.0 && (ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK || sc.reduced_motion < 0.5 || (ac.a.x == A_CLIMB && ac.q.z > 0.5))) {
        let d = act_draw(ac);
        var c = draw_sample(d,px.uv);
        if (d.occl && c.a > 0.0 && depth_ok()) {
            let box = draw_box(d);
            let vs = hole_visible(ac,d,box.xy+px.uv*box.zw);
            c = vec4<f32>(c.rgb*vs.y,c.a)*vs.x;
        }
        if (ac.a.x == A_TREE) { c = c*tree_clip(ac,draw_box(d).xy+px.uv*draw_box(d).zw); }
        return c*d.fade;
    }
    let b = textureLoad(sc_state,vec2<i32>(0,0),0);
    let j = textureLoad(sc_state,vec2<i32>(3,0),0);
    var n = NAP.x+2.0;
    if (behaviour(256u)) { n = WATCH.x; }
    if (sc.reduced_motion < 0.5) { n = pose(b.y,cat_x(b),b.z,b.w,j.z); }
    var draw_face = b.w;
    if (b.y == 14.0 && b.z < 0.65 && length(vec2<f32>(sc_value(10u),sc_value(11u))-vec2<f32>(cat_x(b),floor_y())) < cat_size().x*2.0) { draw_face = -draw_face; }
    var uv = px.uv; if (draw_face < 0.0) { uv.x = 1.0-uv.x; }
    return coat_sample(cell(u32(n)),uv);
}
