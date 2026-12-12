// The host's occupied regions: its panels, bars, menus, and gizmo, each [x, y, width, height] in view points (sc_edge).
fn cat_occupied_count() -> u32 { return min(sc.edge_count, 16u); }
fn cat_occupied(j: u32) -> vec4<f32> { return sc_edge(j).rect; }
// Sweep the whole body interval, including steps whose endpoint clears an edge.
fn floor_obstacle(x: f32, next: f32) -> vec4<f32> {
    let half = cat_size().x*0.5+8.0;
    let paws = cat_y()+GROUND*cat_scale();
    var hit = vec4<f32>(0.0); var near = 1.0e9;
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let e = sc_edge(j); let r = cat_occupied(j);
        // In the way when it overlaps the body above the paws: a bar can end a little above the floor line.
        if (e.kind > 3u || r.z <= 0.0 || r.w <= 0.0 || paws <= r.y+1.0 || r.y+r.w <= cat_y()) { continue; }
        if (max(x,next)+half <= r.x || min(x,next)-half >= r.x+r.z) { continue; }
        let d = abs(x-clamp(x,r.x-half,r.x+r.z+half));
        if (d < near) { near = d; hit = r; }
    }
    return hit;
}
// Shared by animated and still overlays. Occupied rects are xy/width/height, points.
fn view_pt() -> vec2<f32> { return max(sc.size / max(sc.scale, 0.01), vec2<f32>(1.0)); }
// Scaling the quad and all ground/physics anchors together preserves the sprite cell.
fn cat_scale() -> f32 {
    let p = sc_palette(15u);
    var size = p.z;
    if size == 0.0 { size = 1.0; }
    return clamp(sc.settings.x,0.25,1.5)*clamp(size,0.5,2.0);
}
fn cat_size() -> vec2<f32> { return vec2<f32>(170.0, 110.0)*cat_scale(); }
fn cat_y() -> f32 { var bottom = view_pt().y;
for (var j = 0u; j < cat_occupied_count(); j++) {
let r = cat_occupied(j);
if (r.x+r.z > view_pt().x-cat_size().x-16.0 && r.y > view_pt().y*0.5) { bottom = min(bottom,r.y); }
}
return max(0.0,bottom-GROUND*cat_scale()); }
fn free_at(x: f32) -> bool {
    let s = cat_size(); let v = view_pt(); let y = cat_y();
    if (x-s.x*0.5 < 0.0 || x+s.x*0.5 > v.x || s.y+8.0 > v.y) { return false; }
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        // The paws stand on the floor line, so a rectangle whose top is that line (the bar under the cat) is the floor, not in the way.
        let paws = y+GROUND*cat_scale();
        if (x+s.x*0.5 > r.x-8.0 && x-s.x*0.5 < r.x+r.z+8.0 && paws > r.y+1.0 && y < r.y+r.w+8.0) { return false; }
    }
    return true;
}
// Every interval has a candidate at a view edge or an inflated rectangle edge.  With `beside` set, the spot
// next to a panel that reaches into the strip (a toolbar edge, say) comes first, when one is free.
fn free_spot(beside: bool) -> f32 {
    let half = cat_size().x*0.5;
    let y = cat_y(); let sy = GROUND*cat_scale();
    if (free_at(view_pt().x-half-8.0)) { return view_pt().x-half-8.0; }
if (beside) {
        for (var j = 0u; j < cat_occupied_count(); j++) {
            let r = cat_occupied(j);
            if (r.y < y+sy && r.y+r.w > y) {
                let left = r.x-8.0-half; let right = r.x+r.z+8.0+half;
                if (free_at(left)) { return left; }
                if (free_at(right)) { return right; }
            }
        }
    }
    if (free_at(view_pt().x*0.5)) { return view_pt().x*0.5; }
    if (free_at(half)) { return half; }
    if (free_at(view_pt().x-half)) { return view_pt().x-half; }
    for (var j = 0u; j < cat_occupied_count(); j++) {
        let r = cat_occupied(j);
        let left = r.x-8.0-half; let right = r.x+r.z+8.0+half;
        if (free_at(left)) { return left; }
        if (free_at(right)) { return right; }
    }
    return -1.0;
}
fn cell(n: u32) -> vec4<f32> {
    return vec4<f32>(vec2<f32>(f32(n % COLS), f32(n / COLS))*CELL, CELL);
}

fn behaviour(bit: u32) -> bool { return (u32(clamp(sc_value(14u),0.0,511.0)) & bit) != 0u; }
fn night_nap() -> bool { return behaviour(16u) && (sc_value(13u) >= 22.0 || sc_value(13u) < 6.0); }
