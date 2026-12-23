// RGBA16F state texels (half floats, so nothing is accumulated past what a half can hold):
//   0: x (high part, normalized), mode, age in the mode (s, capped at 15), facing
//   1: clock (s mod 8), clicks, visit stamp, wait stamp (a stamp is seconds mod 128, divided by 128)
//   2: normalized pointer, quiet time, x (low part: what the half dropped, times 1024)
//  15: last action signal, goal x (normalized), way it last walked (-1, 0, 1), seconds since it last turned (capped at 15)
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
fn ring(stamp: f32) -> f32 { return (sc.time % 128. - stamp*128. + 128.) % 128.; }
fn stamp_ago(seconds: f32) -> f32 { return ((sc.time - seconds) % 128. + 128.) % 128. / 128.; }
fn rnd(salt: f32) -> f32 { return fract(sin((sc.time % 977.)*12.9898 + salt*78.233)*43758.5453); }
fn groom_len() -> f32 { return 28./GROOM.z; }
fn stretch_len() -> f32 { return 15./STRETCH.z; }
const GETUP_LEN = 1.;
// The pounce, phase by phase (art/make_cat.py POUNCE_TIMING): frame, seconds, how far along the leap
// the cat is at the end of it.  The anticipation is slow, the launch and flight fast, then it settles.
const POUNCE_LEN = 1.98;
fn pounce_at(age: f32) -> vec2f {
    var f = array<f32,15>(0.,1.,2.,3.,4.,3.,4.,12.,5.,6.,7.,8.,9.,10.,11.);
    var d = array<f32,15>(.2,.2,.2,.12,.12,.12,.12,.06,.06,.1,.13,.07,.1,.18,.2);
    var p = array<f32,15>(0.,0.,0.,0.,0.,0.,0.,0.,0.,.62,.88,1.,1.,1.,1.);
    var t0 = 0.; var p0 = 0.;
    for (var i = 0u; i < 15u; i++) {
        if (age < t0+d[i]) { return vec2f(f[i],mix(p0,p[i],(age-t0)/d[i])); }
        t0 += d[i]; p0 = p[i];
    }
    return vec2f(11.,1.);
}
fn state(px: ScStatePixel) -> vec4f {
    if (px.texel.y == 17u) { return yarn_state(px.texel.x); }
    if (px.texel.y >= 1u) { return hole_scan(px.texel); }   // rows 1 and up: the hole scan
    let v = view_pt(); let s = cat_size(); let k = s.x/170.;
    let clock = sc.time % 8.; let clicks = f32(sc.clicks % 1024u);
    var b = textureLoad(sc_state_prev, vec2<i32>(0,0),0);
    var t = textureLoad(sc_state_prev, vec2<i32>(1,0),0);
    var old = textureLoad(sc_state_prev, vec2<i32>(2,0),0);
    var jump = textureLoad(sc_state_prev, vec2<i32>(3,0),0);
    var dt = clamp((clock-t.x+8.)%8.,0.,.1);
    if (sc.frame < .5) {
        b = vec4f((v.x-s.x*.5-8.)/v.x,2.,0.,-1.);
        t = vec4f(clock,clicks,stamp_ago(0.),stamp_ago(0.)); dt = 0.;
        old.w = 0.;
        jump = vec4f(0.,0.,rnd(1.),0.);
    }
    var ac = act_load(true);
    if (sc.frame < .5) { ac = act_zero(); }
    let tr = tree_read();
    let ac_t0 = ac.a.z; let ac_ph0 = ac.a.y; let ac_a0 = ac.a.x;
    var toy = textureLoad(sc_state_prev, vec2<i32>(11,0),0);
    if (sc.frame < .5) { toy = vec4f(0.); }
    let pointer = sc.pointer/max(sc.scale,.01);
    // Exclusive ownership: bypass every visit, climb, ride, and nudge decision.
    if (behaviour(64u) || ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK) {
        if (behaviour(64u)) {
            var facing = select(-1.,1.,b.w >= 0.);
            let delta = pointer-old.xy*v;
            if (sc.frame > .5 && abs(delta.x) > .001) { facing = sign(delta.x); }
            var frame = BAT.x; var anchor = vec2f(136.6,30.8);
            if (sc.frame > .5 && length(delta)/max(dt,.001) > 180.) {
                frame = POUNCE.x+6.; anchor = vec2f(155.56,72.64);
            }
            if (behaviour(128u)) { frame = BAT.x+1.; anchor = vec2f(143.8,15.2); }
            if (sc.reduced_motion > .5) { frame = SIT.x; anchor = vec2f(99.4,100.4); }
            ac = act_zero(); ac.a = vec4f(A_AGENT,0.,0.,facing);
            ac.e = vec4f(frame,anchor,0.);
            ac = act_at(ac,pointer.x,pointer.y);
        } else {
            if (ac.a.x == A_AGENT) { ac.a.x = A_HAND_BACK; ac.h = vec4f(act_pos(ac),0.,0.); }
            ac.a.z = min(ac.a.z+dt,.45);
            let u = smoothstep(0.,.45,ac.a.z);
            // Hand the cat back on free floor, wherever the agent left the pointer.
            let lean = ac.a.w*(ac.e.y-85.)*k;
            let landing_goal = vec2f(free_near(ac.h.x-lean)+lean,floor_y()+(ac.e.z-GROUND)*k);
            let landing = mix(ac.h.xy,landing_goal,u);
            ac = act_at(ac,landing.x,landing.y);
        }
        let centre = act_pos(ac).x-ac.a.w*(ac.e.y-85.)*k;
        let xn = centre/v.x; let hi = floor(xn*1024.)/1024.;
        let agent_face = ac.a.w;
        if (ac.a.x == A_HAND_BACK && ac.a.z >= .45) { ac = act_zero(); }
        if (px.texel.x == 0u) { return vec4f(hi,2.,0.,agent_face); }
        if (px.texel.x == 1u) { return vec4f(clock,clicks,stamp_ago(0.),stamp_ago(0.)); }
        if (px.texel.x == 2u) { return vec4f(pointer/v,0.,(xn-hi)*1024.); }
        if (px.texel.x == 4u) { return ac.a; }
        if (px.texel.x == 5u) { return ac.p; }
        if (px.texel.x == 6u) { return ac.e; }
        if (px.texel.x == 8u) { return ac.h; }
        if (px.texel.x == 15u) { return vec4f(sc_value(15u),hi,0.,15.); }
        return vec4f(0.);
    }
    let inside = all(sc.pointer >= vec2f(0.)) && all(sc.pointer < sc.size);
    var empty = inside && sc.activity == 0u;
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        if (all(pointer >= r.xy) && all(pointer <= r.xy+r.zw)) { empty = false; }
    }
    var quiet = 0.;
    if ((empty || (inside && sc.settings.y > 0.)) && dt > 0. && length(pointer-old.xy*v) <= 18.*dt+.25) { quiet = min(old.z+dt,4.); }
    var x = clamp((b.x+old.w/1024.)*v.x,-s.x,v.x+s.x);
    var mode = b.y; var age = min(b.z+dt,15.); var face = b.w;
    // How long the pointer has been left alone (whole seconds and a fraction, so a half can hold it).
    let moved = sc.frame < .5 || length(pointer-old.xy*v) > 3. || sc.activity != 0u || clicks != t.y;
    var idle_s = ac.m.x; var idle_f = ac.m.y; var flags = u32(ac.m.z);
    if (moved) { idle_s = 0.; idle_f = 0.; flags = flags & ~2u; }
    else {
        idle_f += dt;
        if (idle_f >= 1.) { idle_f -= 1.; idle_s = min(idle_s+1.,2000.); }
    }

    // Texel 12: previous ages and once-per-event consumed flags.
    var events = textureLoad(sc_state_prev,vec2<i32>(12,0),0);
    let saved = sc_value(8u); let refused = sc_value(9u);
    if (sc.frame < .5) { events = vec4f(-1.,-1.,0.,0.); }
    // Tolerance covers half-float rounding.
    if (saved < 0. || saved < events.x-.02) { events.z = 0.; }
    if (refused < 0. || refused < events.y-.02) { events.w = 0.; }
    events.x = saved; events.y = refused;
    let signal = sc_value(15u);
var walk = textureLoad(sc_state_prev,vec2<i32>(15,0),0);
let previous_signal = walk.x;
if (signal != previous_signal && signal != 0.) {
if (ac.a.x != A_CLIMB || ac.g.z < .5) { ac = act_zero(); } mode = select(17.,16.,signal > 0.); age = 0.;
}
if ((mode == 16. || mode == 17.) && age > 3.) { mode = 2.; }
let energy = clamp(sc.settings.y,0.,3.);
let s_mode = mode; let s_age = age; let s_face = face; let s_x = x; let s_t = t; let s_jump = jump;
    let visit = ring(t.z);
    let spot = free_near(v.x);   // the bottom right corner, or the free floor nearest to it
    // A panel that opens on the cat moves it to the nearest free floor at once, so it is never underneath.
    if (ac.a.x == 0. && !free_at(x)) {
        let to = free_near(x);
        if (to >= 0.) { x = to; walk.y = to/v.x; if (mode != 16. && mode != 17.) { mode = 2.; } }
    }
    if (mode >= 7. && mode <= 8. && (!empty || quiet < .5) && !behaviour(256u)) { mode = 2.; }
    let x0 = x;
    // Resting: then move on to the next idle behaviour.
    // (A near pointer only turns the ears, see pose(); the cat turns round only for one farther off.)
    let afar = length(pointer-vec2f(x,cat_y()+s.y*.5)) >= 240.;
    if ((mode == 2. || mode == 10.) && inside && afar && abs(pointer.x-x) > s.x*.35) { face = select(-1.,1.,pointer.x >= x); }
    let r = rnd(4.);
    if (mode == 2. && b.y == mode && age > (6.+4.*jump.z)/max(energy,.25)) {
        let prey = x+face*s.x*1.5;
        if (visit > 30.) { mode = 10.; }
        else if (r < .1 && free_at(prey) && free_at(prey+face*s.x*.6)) { mode = 13.; jump.y = prey/v.x; }
        else if (r < .4) { mode = 11.; }
        else if (r < .75) { mode = 10.; }
        else { mode = 12.; }
    }
    if (mode == 11. && b.y == mode && age >= groom_len()) { mode = select(2.,10.,r < .5); }
    if (mode == 10. && b.y == mode && age > 8.+6.*jump.z) {
        if (visit > 30. && (energy == 0. || quiet >= 4.)) { mode = 3.; } else { mode = select(2.,11.,r < .5); }
    }
    // A night nap waits for the pointer to rest: a moving pointer keeps the cat up.
    if (night_nap() && (mode == 2. || mode == 10.) && visit > 10. && quiet >= 4.) { mode = 3.; }
    // One optional play per visit, early on, only within the bottom strip.
    if (energy > 0. && mode == 2. && visit < 14. && quiet > 1. && abs(pointer.y-(cat_y()+s.y*.5)) < s.y*.5) {
        let aim = pointer.x-select(-1.,1.,pointer.x >= x)*(s.x*.5+12.);
        if (free_at(aim)) { mode = 8.; jump.y = aim/v.x; jump.w = step(.5,rnd(6.)); face = select(-1.,1.,pointer.x >= x); }
    }
    // Watch for a moment, then pounce (a short one: never more than two body lengths) or walk over.
    if (mode == 8. && b.y == mode && age > 1.2) {
        if (jump.w < .5) {
            jump.x = x/v.x;
            let reach = s.x*.5;   // about 1.5-2 body lengths
            let land = x+clamp(jump.y*v.x-x,-reach,reach);
            if (free_at(land)) { mode = 9.; jump.y = land/v.x; } else { mode = 7.; }
        } else { mode = 7.; }
    }
    if (mode == 7.) {
        face = select(-1.,1.,jump.y*v.x >= x);
        x += clamp(jump.y*v.x-x,-pace()*k*dt,pace()*k*dt);
        if (abs(jump.y*v.x-x) < 1.) { mode = 2.; t.z = stamp_ago(20.); }
    }
    // The rare hunt: a slow stalk forward, a wiggle, a small pounce, then sit again.
    if (mode == 13.) {
        x += clamp(jump.y*v.x-x,-STALK_SPEED*k*dt,STALK_SPEED*k*dt);
        if (abs(jump.y*v.x-x) < 1.) { mode = 9.; jump.x = x/v.x; jump.y = (x+face*s.x*.4)/v.x; }
    }
    if (mode == 9.) {
        let flight_age = select(0.,age,b.y == mode);
        x = mix(jump.x*v.x,jump.y*v.x,pounce_at(flight_age).y);
        if (!free_at(x)) { x = x0; mode = 2.; }
        if (flight_age >= POUNCE_LEN) { mode = 2.; t.z = stamp_ago(20.); }
    }
    if (mode == 3. && visit > 58.) { mode = 4.; t.z = stamp_ago(0.); flags = flags & ~1u; }
    if (mode == 4. && b.y == mode && age >= GETUP_LEN) { mode = 12.; }
    if (mode == 12. && b.y == mode && age >= stretch_len()) { mode = 2.; }

    let reacting = sc.reduced_motion < .5 && ac.a.x == 0. && sc.activity == 0u && clicks == t.y && free_at(x);
    if (reacting && (mode == 2. || mode == 10.)) {
        if (behaviour(2u) && refused >= 0. && refused < 4. && events.w < .5 && sc_value(10u) >= 0. && sc_value(11u) >= 0.) {
            events.w = 1.; mode = 14.;
        } else if (behaviour(1u) && saved >= 0. && saved < 3. && events.z < .5) {
            events.z = 1.; mode = 12.;
        } else if (behaviour(4u) && abs(sc_value(12u)) > .15) { face = select(-1.,1.,sc_value(12u) > 0.); }
    }
    if (mode == 14.) {
        let point = vec2f(sc_value(10u),sc_value(11u));
        face = select(-1.,1.,point.x >= x);
        if (!behaviour(2u) || refused < 0. || refused >= 4. || !reacting) { mode = 2.; }
        else if (age < .65 && length(point-vec2f(x,floor_y())) < s.x*2.) {
            let away = x-face*RUN_SPEED*k*dt;
            if (free_at(away)) { x = away; }
        }
    }
    // ---- acts: they take the cat over, the visit above is paused and its values put back ----
    let button = save_rect();
    if (ac.a.x != 0.) { mode = s_mode; age = s_age; face = s_face; x = s_x; t = s_t; jump = s_jump; }
    let reduced = sc.reduced_motion > .5;
    let was = ac.a;
    if (reduced && ac.a.x != 0.) { ac = act_end(ac,2.); }
    else if (ac.a.x == A_CLIMB) {
        if (s_mode != 16. && s_mode != 17.) { ac = climb_update(ac,dt,v); }
    }
    else if (ac.a.x == A_RIDE) {
        ac = ride_update(ac,pointer,dt,v,sc.activity != 0u || !inside);
    }
    else if (ac.a.x == A_HOLE) { ac = hole_update(ac,dt); }
    else if (ac.a.x == A_IDLE) { ac = idle_update(ac,dt,v,moved); }
    else if (ac.a.x == A_TREE) { ac = tree_update(ac,dt,v,moved,tr); }
    // ---- the one walker: it picks a goal, keeps it, and turns round only for a goal well behind it ----
    let busy = (mode >= 7. && mode <= 9.) || mode == 13. || mode == 14. || mode == 16. || mode == 17.;
    let yarn = behaviour(256u);
    var goal = walk.y*v.x;
    if (sc.frame < .5) { goal = x; walk = vec4f(signal,0.,0.,15.); }
    walk.w = min(walk.w+dt,15.);
    if (ac.a.x == 0. && ac.m.w == 0. && !reduced && (!busy || (yarn && mode == 8.))) {
        let rs = ride_scale(); let gy = floor_y();
        if (yarn && button.z <= 0. && mode != 3.) {
            // Beside the ball, a paw's reach away.
            let ball = textureLoad(sc_state_prev,vec2<i32>(0,17),0).x; let off = abs(ball-x);
            if (off < 20.*k || off > 48.*k) { goal = ball-select(-1.,1.,ball >= x)*40.*k; }
            mode = 8.;
        } else if (energy > 0. && button.z > 0.) { goal = button.x+button.z*.5; }
        else if (energy > 0. && inside && !(trots() && idle_s > 18./energy)) {
            if ((b.y == 1. || b.y == 6. || abs(pointer.x-x) > s.x*.75) && abs(pointer.x-goal) > s.x*.25) { goal = pointer.x; }
        } else if (trots() && inside) {
            goal = mix(s.x*.5,v.x-s.x*.5,step(.5,fract(sc.time*energy/36.)));
        } else if (energy == 0. || idle_s > 18.) { goal = spot; }   // home only when the pointer has left the view
        let aim = goal; goal = free_near(aim);
        // Something in the way with the pointer over it: wait on this side, don't hop from one side to the other.
        let over = floor_obstacle(x,goal);
        if (over.z > 0. && aim > over.x && aim < over.x+over.z) { goal = free_near(select(over.x-s.x*.5-9.,over.x+over.z+s.x*.5+9.,x > over.x)); }
        if (energy > 0. && inside && !yarn && button.z <= 0. && idle_s < 1. && ring(t.w) > 8. && walk.w > 1.5) { ac = roam_start(x,pointer); }
        if (ac.a.x == 0. && energy > 0. && (mode == 2. || mode == 10.) && b.y == mode && quiet > .5 && (flags & 1u) == 0u && visit < 50. && !yarn
            && abs(pointer.x-x) < R_REACH_X*rs && pointer.y > gy-R_REACH_UP*rs && pointer.y < gy-62.*rs && ride_room(pointer)) {
            ac = ride_start(act_zero(),x,pointer/rs,select(-1.,1.,pointer.x >= x));
            flags = flags | 1u;
        }
        // Outings: every so often a resting cat goes to hide in a hole of the part, or runs up a wall. A cat that runs laps hardly ever rests, so it leaves from the run.
        let wait = max(20./max(energy,.01),13.);
        if (ac.a.x == 0. && energy > 0. && !yarn && button.z <= 0. && ring(t.w) > wait && walk.w > 1.5
            && (((mode == 2. || mode == 10.) && b.y == mode) || (trots() && inside && idle_s > 18./energy && (b.y == 1. || b.y == 6.)))) {
            if (rnd(7.) < .5 && depth_ok()) {
                ac = hole_start(hole_pick(rnd(9.)),v,x < v.x*.5);
                if (ac.a.x != 0.) {
                    ac.a.y = 9.; ac.a.w = select(-1.,1.,ac.h.y >= x);
                    ac.q = vec4f(x,gy-49.*k,ac.h.y,ac.h.x-49.*k);
                }
            } else { ac = wall_start(x,false); }
            if (ac.a.x == 0.) { t.w = stamp_ago(wait-4.); }   // nothing there: again in four seconds
        }
        let d = goal-x; let way = sign(d); let going = b.y == 1. || b.y == 6.;
        var step_x = x;
        if (ac.a.x == 0. && goal >= 0. && abs(d) > select(2.,.01,going)) {
            if (way == walk.z || walk.z == 0. || walk.w > 1.5) {
                step_x = x+clamp(d,-pace()*k*dt,pace()*k*dt);
                // The swept path must be free, not only the place it ends in.
                if (floor_obstacle(x,step_x).z > 0.) { ac = floor_cross(x,step_x); step_x = x; }
            }
        }
        if (step_x != x) {
            if (way != walk.z) { walk.z = way; walk.w = 0.; }
            x = step_x; face = way; mode = select(1.,6.,trots());
        } else if (mode == 1. || mode == 6.) { mode = select(2.,mode,dt <= 0.); }
        else if (mode == 8.) { face = select(-1.,1.,textureLoad(sc_state_prev,vec2<i32>(0,17),0).x >= x); }
    } else if (busy) { goal = x; }
    if (ac.a.x != 0.) { mode = 15.; }
    if (ac.a.x == 0. && ac.m.w != 0.) {
        // an act has just ended: the visit sits where the cat is, or the cat is gone until the next visit
        mode = 2.; x = act_pos(ac).x; face = select(-1.,1.,ac.a.w >= 0.);
        if (ac.m.w == 2.) { x = spot; }
        // On free floor in full view, whatever the act did.
        if (!free_at(x)) { x = free_near(x); }
        goal = x; walk.z = face; walk.w = 0.;
        // (Over a bar in its way is no outing: a cat that runs laps would never get to one.)
        if (!(trots() && inside && idle_s > 18./energy) || was.x != A_CLIMB || was.y < 11.) { t.w = stamp_ago(0.); }
        age = 0.; b.y = mode;
    }
ac.m = vec4f(idle_s,idle_f,f32(flags),0.);
    if (mode != b.y) { age = 0.; }
    // x is stored as a multiple of 1/1024 (exact in a half) plus the remainder, so a slow step is not rounded away.
    let xn = x/v.x;
    let hi = floor(xn*1024.)/1024.;
    if (px.texel.x == 15u) { return vec4f(signal,goal/v.x,walk.z,walk.w); }
if (px.texel.x == 0u) { return vec4f(hi,mode,age,face); }
    if (px.texel.x == 1u) { return vec4f(clock,clicks,t.z,t.w); }
    if (px.texel.x == 2u) { return vec4f(pointer/v,quiet,(xn-hi)*1024.); }
    if (px.texel.x == 3u) { return jump; }
    if (px.texel.x == 4u) { return ac.a; }
    if (px.texel.x == 5u) { return ac.p; }
    if (px.texel.x == 6u) { return ac.e; }
    if (px.texel.x == 7u) { return ac.g; }
    if (px.texel.x == 8u) { return ac.h; }
    if (px.texel.x == 9u) { return ac.q; }
    if (px.texel.x == 10u) { return ac.m; }
    if (px.texel.x == 11u) {
        var kick = 0.;
        if (ac_a0 == A_TREE && ac.a.x == A_TREE && ac_ph0 == 7. && ac.a.y == 7.) { kick = tree_kick(ac_t0,ac.a.z,ac.a.w); }
        return toy_state(toy,kick,dt,tr.ok && sc.reduced_motion < .5);
    }

    if (px.texel.x == 12u) { return events; }
    // Two print-pair ring entries, using the remaining two host sprites.
    if (px.texel.x == 13u || px.texel.x == 14u) {
        var p = textureLoad(sc_state_prev,vec2<i32>(px.texel),0);
        if (sc.frame < .5 || !behaviour(8u) || reduced) { return vec4f(0.); }
        if (p.z > .5 && ring(p.y) >= 4.) { p.z = 0.; }
        let slot = 13u+u32(floor((sc.time % 128.)*2.) % 2.);
        let walking = mode == 1. || mode == 5. || mode == 6. || mode == 7. || mode == 13.;
        if (px.texel.x == slot && walking && ac.a.x == 0. && free_at(x) && abs(x-s_x) > .001 && (p.z < .5 || ring(p.y) >= .9)) {
            p = vec4f(x/v.x,stamp_ago(0.),1.,0.);
        }
        return p;
    }
    return vec4f(0.);
}
fn cat_x(b: vec4f) -> f32 {
    let o = textureLoad(sc_state,vec2<i32>(2,0),0);
    return (b.x+o.w/1024.)*view_pt().x;
}
// The sprite steps along in whole frames of the gait, so a planted paw is exactly still on the ground.
fn snap(x: f32, face: f32, a: vec3f, stride: f32) -> f32 {
    let q = max(stride*cat_size().x/170.,1.)/a.y;
    return floor(x*face/q+.5)*q*face;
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
    let show = behaviour(8u) && sc.reduced_motion < .5 && p.z > .5 && ring(p.y) < 4. && free_at(x);
    return ScSprite(vec4f(x-12.*k,floor_y()-5.*k,24.*k,10.*k),u32(show),0u);
}
fn print_overlay(px: ScSpritePixel) -> vec4f {
    let p = textureLoad(sc_state,vec2<i32>(i32(px.index)+11,0),0);
    let a = (px.uv-vec2f(.25,.3))/vec2f(.16,.25);
    let b = (px.uv-vec2f(.75,.7))/vec2f(.16,.25);
    let oval = 1.-smoothstep(.5,1.,min(dot(a,a),dot(b,b)));
    return vec4f(mix(sc.bottom.rgb,sc.text.rgb,.5),oval*.16*max(0.,1.-ring(p.y)/4.));
}
fn place(i: u32) -> ScSprite {
    if (i == 1u) { return toy_place(); }   // the cat tree's toy, whenever the tree is there
    if (i == 3u && yarn_visible()) { return yarn_place(); }
    if (i == 2u || i == 3u) { return print_place(i); }
    if (i > 3u) { return ScSprite(vec4f(0.),0u,0u); }
    let ac = act_load(false);
    if (ac.a.x != 0. && (ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK || sc.reduced_motion < .5)) {
        // an act: its own box, and no clicks (a pointer that is ridden must not be caught)
        let d = act_draw(ac);
        var box = draw_box(d);
        if (d.occl) { box = hole_box(ac,d); }
        return ScSprite(box,u32(d.show),u32(d.show && ac.a.x == A_CLIMB && ac.g.z > .5 && !yarn_target()));
    }
    let b = textureLoad(sc_state,vec2<i32>(0,0),0); let s = cat_size();
    var x = cat_x(b); var show = b.y != 0.;
    if (sc.reduced_motion > .5) {
        x = select(free_spot(false),x,behaviour(256u)); show = x >= 0. && free_at(x);
    }
    else {
        if (b.y == 1. || b.y == 5.) { x = snap(x,b.w,WALK,WALK_STRIDE); }
        if (b.y == 6.) { x = snap(x,b.w,RUN,RUN_STRIDE); }
        if (b.y == 7.) { x = snap(x,b.w,WALK,WALK_STRIDE); }
        if (b.y == 13.) { x = snap(x,b.w,STALK,STALK_STRIDE); }
        if (b.y == 2. || b.y == 3. || b.y == 4. || b.y == 8. || b.y >= 10.) { show = show && free_at(x); }
    }
    return ScSprite(vec4f(x-s.x*.5,cat_y(),s),u32(show),u32(show && !yarn_target()));
}
// Frame of a gait cycle from the distance travelled in the facing direction.
fn gait(x: f32, face: f32, a: vec3f, stride: f32) -> f32 {
    let cycle = max(stride*cat_size().x/170.,1.);
    let ph = fract(x*face/cycle);
    return a.x+(floor(ph*a.y+.5)%a.y);
}
// Sit and loaf share the idle behaviours; only the cell offsets differ.  A near pointer turns the ears
// toward it (ear 1 front, 2 back) and now and then flicks the tail; otherwise the cat breathes and,
// once in a while, gives a slow blink.
fn rest(first: f32, loop_frame: f32, blink0: f32, ears0: f32, flick0: f32, ear: f32, near: bool, seed: f32) -> f32 {
    let t = sc.time;
    if (near) {
        let fl = fract(t/2.6+seed);
        if (fl < .36) { return first+flick0+min(floor(fl/.12),2.); }
        return first+ears0+ear-1.;
    }
    let bp = fract(t/9.+seed*.37)*9.;
    if (bp > 6. && bp < 7.2) {
        let q = min(floor((bp-6.)/.3),3.);
        var bi = q;
        if (q == 2.) { bi = 1.; }
        if (q == 3.) { bi = 2.; }
        return first+blink0+bi;
    }
    return first+loop_frame;
}
fn pose(mode: f32, x: f32, age: f32, face: f32, seed: f32) -> f32 {
    return pose_at(mode,x,cat_y()+cat_size().y*.5,age,face,seed);
}
// `yc` is the height of the cat's centre: the ears turn toward a pointer near it.
fn pose_at(mode: f32, x: f32, yc: f32, age: f32, face: f32, seed: f32) -> f32 {

    let s = cat_size(); let t = sc.time;
    if (behaviour(256u) && mode == 8.) {
        let ball = textureLoad(sc_state,vec2<i32>(2,17),0);
        if (ball.w > 2.5) { return BAT.x+min(BAT.y-1.,floor((3.-ball.w)*BAT.z)); }
        return WATCH.x+floor(sc.time*WATCH.z)%WATCH.y;
    }
if (mode == 16.) { return SIT.x+4.; }
if (mode == 17.) { return EAT.x+floor(age*EAT.z)%EAT.y; }
    if (mode == 14.) {
        if (age < .65 && length(vec2f(sc_value(10u),sc_value(11u))-vec2f(x,floor_y())) < s.x*2.) { return gait(x,-face,RUN,RUN_STRIDE); }
        return rest(SIT.x,0.,4.,7.,9.,1.,true,seed);
    }
    if ((mode == 2. || mode == 10.) && behaviour(4u) && abs(sc_value(12u)) > .15) { return 161.+floor(sc.time*3.)%3.; }
    if (mode == 1. || mode == 5.) { return gait(x,face,WALK,WALK_STRIDE); }
    if (mode == 6.) { return gait(x,face,RUN,RUN_STRIDE); }
    if (mode == 7.) { return gait(x,face,WALK,WALK_STRIDE); }
    if (mode == 13.) { return gait(x,face,STALK,STALK_STRIDE); }
    if (mode == 9.) {
        let pf = pounce_at(age).x;
        // pounce frame 12 (the early push) lives in the spare cell after nap
        return select(POUNCE.x+pf,POUNCE_PUSH.x,pf > 11.5);
    }
    if (mode == 4.) { return NAP.x+2.-min(floor(age*3.),2.); }
    if (mode == 3.) {
        if (age < 1.5) { return NAP.x+min(floor(age*2.),2.); }
        let tp = fract(t/11.+seed*.5)*11.;
        if (tp < .5) { return NAP.x+7.+(floor(tp*4.)%2.); }
        return NAP.x+3.+(floor(t*1.25)%4.);
    }
    if (mode == 11.) {
        var g = array<f32,28>(0.,0.,1.,2.,3.,2.,3.,2.,3.,7.,4.,5.,6.,5.,4.,5.,6.,5.,4.,7.,3.,2.,8.,8.,0.,0.,0.,0.);
        return GROOM.x+g[u32(min(floor(age*GROOM.z),27.))];
    }
    if (mode == 12.) {
        var g = array<f32,15>(0.,1.,2.,3.,3.,3.,3.,4.,5.,6.,6.,6.,5.,7.,7.);
        return STRETCH.x+g[u32(min(floor(age*STRETCH.z),14.))];
    }
    let pp = sc.pointer/max(sc.scale,.01);
    let inside = all(sc.pointer >= vec2f(0.)) && all(sc.pointer < sc.size);
    let near = inside && length(pp-vec2f(x,yc)) < 240.;
    let ear = select(2.,1.,(pp.x-x)*face >= 0.);
    if (mode == 10.) {
        let q = floor(t*LOAF.z)%4.;
        return rest(LOAF.x,select(q,1.,q == 3.),3.,6.,8.,ear,near,seed);
    }
    return rest(SIT.x,floor(t*SIT.z)%4.,4.,7.,9.,ear,near,seed);
}
fn overlay(px: ScSpritePixel) -> vec4f {
    if (px.index == 3u && yarn_visible()) { return yarn_overlay(px); }
    if (px.index == 2u || px.index == 3u) { return print_overlay(px); }
    if (px.index == 1u) { return toy_overlay(px); }
    let ac = act_load(false);
    if (ac.a.x != 0. && (ac.a.x == A_AGENT || ac.a.x == A_HAND_BACK || sc.reduced_motion < .5)) {
        let d = act_draw(ac);
        if (!d.show) { return vec4f(0.); }   // the box from before stays for some frames after the cat is gone
        var uv = px.uv;
        let at = px.position/sc.scale;
        if (d.occl) { let box = draw_box(d); uv = (at-box.xy)/box.zw; }
        var c = draw_sample(d,uv);
        if (d.occl && c.a > 0. && depth_ok()) {
            let vs = hole_visible(ac,d,at);
            c = vec4f(c.rgb*vs.y,c.a)*vs.x;
        }
        if (ac.a.x == A_TREE) { c = c*tree_clip(ac,draw_box(d).xy+px.uv*draw_box(d).zw); }
        return c*d.fade;
    }
    let b = textureLoad(sc_state,vec2<i32>(0,0),0);
    let j = textureLoad(sc_state,vec2<i32>(3,0),0);
    var n = NAP.x+2.;
    if (behaviour(256u)) { n = WATCH.x; }
    if (sc.reduced_motion < .5) { n = pose(b.y,cat_x(b),b.z,b.w,j.z); }
    var draw_face = b.w;
    if (b.y == 14. && b.z < .65 && length(vec2f(sc_value(10u),sc_value(11u))-vec2f(cat_x(b),floor_y())) < cat_size().x*2.) { draw_face = -draw_face; }
    var uv = px.uv; if (draw_face < 0.) { uv.x = 1.-uv.x; }
    return coat_sample(cell(u32(n)),uv);
}
