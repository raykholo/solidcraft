// Row 17 (rows 1..16 remain the hole scan): 0 position/velocity in points;
// 1 previous pointer/filtered velocity; 2 grabbed, visibility, wind, bat cooldown;
// 3 previous clock/buttons. Sprite 3 borrows the second paw-print slot while visible.
fn yarn_visible() -> bool { return textureLoad(sc_state,vec2<i32>(2,17),0).y > 0.01; }
fn yarn_state(col: u32) -> vec4<f32> {
    let v = view_pt(); let radius = 10.0;
    var b = textureLoad(sc_state_prev,vec2<i32>(0,17),0);
    var p = textureLoad(sc_state_prev,vec2<i32>(1,17),0);
    var a = textureLoad(sc_state_prev,vec2<i32>(2,17),0);
    let old = textureLoad(sc_state_prev,vec2<i32>(3,17),0);
    let pt = sc.pointer/max(sc.scale,0.01);
    let clock = sc.time % 8.0;
    let dt = clamp((clock-old.x+8.0)%8.0,0.0,0.1);
    let held = (sc.buttons & 1u) != 0u;
    let yarn_out = behaviour(256u);
    if (sc.frame < 0.5) { b = vec4<f32>(v.x*0.5,radius,0.0,0.0); p = vec4<f32>(pt,0.0,0.0); a = vec4<f32>(0.0); }
    if (yarn_out && a.y <= 0.0) { b = vec4<f32>(v.x*0.5,radius,0.0,0.0); a = vec4<f32>(0.0,1.0,0.0,0.0); }
    a.y = select(max(0.0,a.y-dt*2.0),1.0,yarn_out);
    a.w = max(0.0,a.w-dt);
    if (dt > 0.0005) {
        // Same exponential pointer velocity filter as ride_step, before release.
        let pv = mix(p.zw,clamp((pt-p.xy)/dt,vec2<f32>(-1800.0),vec2<f32>(1800.0)),1.0-exp(-dt/R_V_TAU)); p = vec4<f32>(p.xy, pv);
    }
    p = vec4<f32>(pt, p.zw);
    if (yarn_out && held && old.y < 0.5 && distance(pt,b.xy) <= radius+5.0) { a.x = 1.0; }
    if (!held || !yarn_out) {
        if (a.x > 0.5) { b = vec4<f32>(b.xy, p.zw); }
        a.x = 0.0;
    }
    if (sc.reduced_motion > 0.5) { b = vec4<f32>(b.x,floor_y()-radius,0.0,0.0); a.x = 0.0; }
    else if (a.x > 0.5) { b = vec4<f32>(clamp(pt,vec2<f32>(radius),vec2<f32>(max(radius,v.x-radius),max(radius,floor_y()-radius))),0.0,0.0); }
    else if (a.y > 0.0) {
        let steps = max(1u,u32(ceil(dt/0.004)));
        let h = dt/f32(steps);
        for (var i = 0u; i < steps; i++) {
            let before = b.xy;
            b.w += 900.0*h; b = vec4<f32>(b.xy + b.zw*h, b.zw);
            if (b.x < radius || b.x > v.x-radius) { b.x = clamp(b.x,radius,max(radius,v.x-radius)); b.z = -b.z*0.58; }
            b.y = max(radius,b.y);
            var ground = floor_y()-radius;
            for (var j = 0u; j < cat_occupied_count(); j++) {
                let e = sc_edge(j); let r = e.rect;
                if (e.kind > 1u || r.z <= 0.0 || r.w <= 0.0) { continue; }
                if (b.x+radius > r.x && b.x-radius < r.x+r.z && before.y+radius <= r.y+0.5) { ground = min(ground,r.y-radius); }
                // Side and underside collisions keep the sphere outside panels.
                if (b.x+radius > r.x && b.x-radius < r.x+r.z && b.y+radius > r.y && b.y-radius < r.y+r.w && before.y+radius > r.y+0.5) {
                    if (before.y-radius >= r.y+r.w) { b.y = r.y+r.w+radius; b.w = abs(b.w)*0.58; }
                    else { b.x = select(r.x-radius,r.x+r.z+radius,before.x > r.x+r.z*0.5); b.z = -b.z*0.58; }
                }
            }
            if (b.y >= ground) {
                b.y = ground; b.w = select(-abs(b.w)*0.48,0.0,abs(b.w) < 35.0);
                b.z *= exp(-3.0*h); if (abs(b.z) < 2.0) { b.z = 0.0; }
            }
        }
        let cat = textureLoad(sc_state_prev,vec2<i32>(0,0),0);
        let cx = cat.x*v.x;
        if (yarn_out && !behaviour(64u) && cat.y == 8.0 && a.w <= 0.0 && abs(cx-b.x) < 50.0*cat_k() && abs(b.y-floor_y()) < 25.0 && save_rect().z <= 0.0) {
            b.z = select(-180.0,180.0,b.x >= cx); b.w = -180.0; a.w = 3.0;
        }
    }
    a.z = clamp(a.z+select(-dt*0.3,length(b.zw)*dt/1500.0,length(b.zw) > 2.0),0.0,1.0);
    if (col == 0u) { return b; }
    if (col == 1u) { return p; }
    if (col == 2u) { return a; }
    if (col == 3u) { return vec4<f32>(clock,f32(held),0.0,0.0); }
    return vec4<f32>(0.0);
}
fn yarn_place() -> ScSprite {
    let b = textureLoad(sc_state,vec2<i32>(0,17),0);
    return ScSprite(vec4<f32>(b.xy-vec2<f32>(55.0,20.0),110.0,40.0),1u,1u);
}
fn yarn_overlay(px: ScSpritePixel) -> vec4<f32> {
    let a = textureLoad(sc_state,vec2<i32>(2,17),0);
    let b = textureLoad(sc_state,vec2<i32>(0,17),0);
    let q = (px.uv-vec2<f32>(0.5))*vec2<f32>(110.0,40.0);
    let wind = min(2.0,floor(a.z*3.0));
    let roll = floor(b.x/8.0)%4.0;
    let uv = (q+vec2<f32>(85.0,55.0))/vec2<f32>(170.0,110.0);
    var c = sc_atlas_sample(cell(u32(YARN.x+wind*4.0+roll)),uv);
    if (q.x < -10.0 && q.x > -10.0-40.0*a.z && abs(q.y-8.0-sin(q.x*0.25)*2.0) < 0.8) { c = vec4<f32>(0.69,0.38,0.74,1.0); }
    return c*a.y;
}
