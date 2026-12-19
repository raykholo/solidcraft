// The host's occupied regions: its panels, bars, menus, and gizmo, each [x, y, width, height] in view points (sc_edge).
fn cat_occupied_count() -> u32 { return min(sc.edge_count, 16u); }
fn cat_occupied(j: u32) -> vec4f { return sc_edge(j).rect; }
// Sweep the whole body interval, including steps whose endpoint clears an edge.
fn floor_obstacle(x: f32, next: f32) -> vec4f {
    let half = cat_size().x*.5+8.;
    let paws = cat_y()+GROUND*cat_scale();
    var hit = vec4f(0.); var near = 1.0e9;
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let e = sc_edge(j); let r = cat_occupied(j);
        // In the way when it overlaps the body above the paws: a bar can end a little above the floor line.
        if (e.kind > 3u || r.z <= 0. || r.w <= 0. || paws <= r.y+1. || r.y+r.w <= cat_y()) { continue; }
        if (max(x,next)+half <= r.x || min(x,next)-half >= r.x+r.z) { continue; }
        let d = abs(x-clamp(x,r.x-half,r.x+r.z+half));
        if (d < near) { near = d; hit = r; }
    }
    return hit;
}
// Shared by animated and still overlays. Occupied rects are xy/width/height, points.
fn view_pt() -> vec2f { return max(sc.size / max(sc.scale, .01), vec2f(1.)); }
// Scaling the quad and all ground/physics anchors together preserves the sprite cell.
fn cat_scale() -> f32 {
    let p = sc_palette(15u);
    var size = p.z;
    if size == 0. { size = 1.; }
    return clamp(sc.settings.x,.25,1.5)*clamp(size,.5,2.);
}
fn cat_size() -> vec2f { return vec2f(170., 110.)*cat_scale(); }
fn cat_y() -> f32 { var bottom = view_pt().y;
for (var j = 0u; j < cat_occupied_count(); j++) {
let r = cat_occupied(j);
// Only a strip along the bottom is the floor: a panel docked at the right is in the way, it does not lift the floor.
if (r.x+r.z > view_pt().x-cat_size().x-16. && r.y > view_pt().y*.5 && r.z > view_pt().x*.5) { bottom = min(bottom,r.y); }
}
return max(0.,bottom-GROUND*cat_scale()); }
fn free_at(x: f32) -> bool {
    let s = cat_size(); let v = view_pt(); let y = cat_y();
    if (x-s.x*.5 < 0. || x+s.x*.5 > v.x || s.y+8. > v.y) { return false; }
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        // The paws stand on the floor line, so a rectangle whose top is that line (the bar under the cat) is the floor, not in the way.
        let paws = y+GROUND*cat_scale();
        if (x+s.x*.5 > r.x-8. && x-s.x*.5 < r.x+r.z+8. && paws > r.y+1. && y < r.y+r.w+8.) { return false; }
    }
    return true;
}
// Every interval has a candidate at a view edge or an inflated rectangle edge.  With `beside` set, the spot
// next to a panel that reaches into the strip (a toolbar edge, say) comes first, when one is free.
fn free_spot(beside: bool) -> f32 {
    let half = cat_size().x*.5;
    let y = cat_y(); let sy = GROUND*cat_scale();
    if (free_at(view_pt().x-half-8.)) { return view_pt().x-half-8.; }
if (beside) {
        for (var j = 0u; j < cat_occupied_count(); j++) {
            let r = cat_occupied(j);
            if (r.y < y+sy && r.y+r.w > y) {
                let left = r.x-8.5-half; let right = r.x+r.z+8.5+half;
                if (free_at(left)) { return left; }
                if (free_at(right)) { return right; }
            }
        }
    }
    if (free_at(view_pt().x*.5)) { return view_pt().x*.5; }
    if (free_at(half+.5)) { return half+.5; }
    if (free_at(view_pt().x-half-.5)) { return view_pt().x-half-.5; }
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        let left = r.x-8.5-half; let right = r.x+r.z+8.5+half;
        if (free_at(left)) { return left; }
        if (free_at(right)) { return right; }
    }
    return -1.;
}
// The free place nearest to `aim` with the whole body in the view and clear of every panel and bar, or -1.
fn free_near(aim: f32) -> f32 {
    let half = cat_size().x*.5; let v = view_pt().x;
    let a = clamp(aim,half+8.,max(half+8.,v-half-8.));
    if (free_at(a)) { return a; }
    var best = -1.; var bd = 1.0e9;
    for (var j = 0u; j < 2u*cat_occupied_count()+2u; j++) {
        var c = select(half+8.,v-half-8.,j == 1u);
        if (j > 1u) {
            let r = cat_occupied(j/2u-1u);
            c = select(r.x-8.5-half,r.x+r.z+8.5+half,(j&1u) == 1u);
        }
        if (abs(c-a) < bd && free_at(c)) { bd = abs(c-a); best = c; }
    }
    return best;
}
// Whether a box (left, top, right, bottom) is all in the view and off every panel, bar, menu, and gizmo but `own`.
fn box_clear(b: vec4f, own: vec4f) -> bool {
    let v = view_pt();
    if (b.x < 0. || b.y < 0. || b.z > v.x || b.w > v.y) { return false; }
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let e = sc_edge(j); let r = e.rect;
        if (e.kind > 3u || r.z <= 0. || r.w <= 0. || all(abs(r-own) < vec4f(1.))) { continue; }
        if (b.z > r.x && b.x < r.x+r.z && b.w > r.y && b.y < r.y+r.w) { return false; }
    }
    return true;
}
// Points per second at size 1: calm strolls, playful walks, zoomies trot, and chaos runs.
fn pace() -> f32 {
    let e = sc.settings.y;
    return select(select(select(WALK_SPEED*.5,WALK_SPEED*.9,e > .5),RUN_SPEED,e > 1.5),RUN_SPEED*1.25,e > 2.5);
}
fn trots() -> bool { return sc.settings.y > 1.5; }
fn cell(n: u32) -> vec4f {
    return vec4f(vec2f(f32(n % COLS), f32(n / COLS))*CELL, CELL);
}

fn behaviour(bit: u32) -> bool { return (u32(clamp(sc_value(14u),0.0,511.0)) & bit) != 0u; }
fn night_nap() -> bool { return behaviour(16u) && (sc_value(13u) >= 22. || sc_value(13u) < 6.); }
