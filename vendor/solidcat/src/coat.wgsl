const INK = vec3f(.29,.15,.08);
fn mask_at(r: vec4f, tex: vec2f) -> vec4<u32> {
    return sc_mask_load(r,tex);
}
// Mask bytes: part, reg, fl u, fl v. See docs/coat-mask.md.
fn coat(c: vec4f, r: vec4f, tex: vec2f) -> vec4f {
    if sc_palette(14u).y == 1. { return c; }
    let raw = mask_at(r, tex);
    let m = vec4<u32>(raw.x & 15u, raw.y & 3u, raw.zw);
    if m.x == 0 || m.x > 8 { return c; }
    var fb = vec3f(.9529,.6275,.3216);
    if m.x == 2 { fb = vec3f(.7608,.3725,.1333); }
    if m.x == 3 || m.x == 4 { fb = vec3f(1.,.9647,.9176); }
    if m.x == 6 { fb = vec3f(.5608,.8157,.4157); }
    if m.x == 8 { fb = vec3f(.949,.6392,.6392); }
    var paint = sc_palette(m.x-1u);
    if paint.a == 0. { paint = sc_palette(0u); }
    let fl = vec2f(m.zw) / 255.;
    if m.y == 3 && fl.x > .85 && sc_palette(6u).a > 0. { paint = sc_palette(6u); }
    if m.x <= 5 || m.x == 7 {
        for (var i = 0u; i < 3; i++) {
            let ink = sc_palette(8u+i); let g = sc_palette(11u+i);
            if ink.a > 0. && u32(g.w)%4u == m.y {
                let dist = select(length(fl-g.xy),abs(fl.x-g.x),g.w >= 4.);
                paint = vec4f(mix(paint.rgb,ink.rgb,1.-smoothstep(g.z*.4,g.z*.5,dist)),1.);
            }
        }
    }
    let weights = vec3f(.2126,.7152,.0722);
    let shade = dot(c.rgb,weights)/max(dot(fb,weights),.001);
    // A bounded highlight range keeps both black and white fur modelled.
    if sc_palette(1u).a == 0. && (m.x <= 5 || m.x == 7) {
        var light = f32(raw.y >> 2)/63.;
        // The Persian's long coat takes a softer shade.
        if sc_palette(15u).y == 1. { light = mix(1.,max(light,.75),.35); }
        return vec4f(paint.rgb * light, c.a);
    }
    return vec4f(clamp((paint.rgb*.88+vec3f(.025))*shade,vec3f(.008),vec3f(.98)),c.a);
}
// The cell's place in the packed per-cell tables.
fn cell_no(r: vec4f) -> u32 {
    return min(u32(r.y/CELL.y)*COLS+u32(r.x/CELL.x),u32(CHONK_BOUNDS_COUNT-1));
}
// Slot 15.z distinguishes old hosts.
fn chonk_uv(r: vec4f, tex: vec2f) -> vec2f {
    let fs = sc_palette(15u);
    var amount = clamp(fs.x, 0., 1.);
    if fs.x == 0. && fs.z == 0. { amount = .3; }
    if amount == .3 { return tex; }
    let packed = CHONK_BOUNDS[cell_no(r)];
    let box = vec4f(f32(packed & 255u),f32((packed>>8u)&255u),f32((packed>>16u)&255u),f32(packed>>24u));
    if box.z <= box.x { return tex; }
    let st = (amount-.3)/select(.3,.7,amount > .3);
    let center = (box.x+box.z)*.5;
    let girth = 1.+st*.20*sin(tex.x*3.14159);
    let x = (tex.x*CELL.x-center)/girth+center;
    let floor_y = GROUND*1.5;
    // Zero displacement at the back; a smooth belly arc joins chest and hips.
    let arc = sin(clamp((x-box.x)/(box.z-box.x),0.,1.)*3.14159);
    // The belly warp takes the Persian's fur along.
    let bs = min(box.w+8.*f32(fs.y == 1.),floor_y-1.);
    let sag = max(st,0.)*min(19.,max(0.,floor_y-4.-bs));
    let bt = bs+sag*arc*arc;
    let py = tex.y*CELL.y;
    let y = select(bs+(py-bt)*(floor_y-bs)/max(1.,floor_y-bt),box.y+(py-box.y)*(bs-box.y)/max(1.,bt-box.y),py < bt);
    return vec2f(x,y)/CELL;
}
// Breed warps run before chonk; breed zero takes the exact orig path.
fn breed_uv(r: vec4f, tex: vec2f) -> vec2f {
    let fs = sc_palette(15u);
    if fs.x == 0. && fs.z == 0. { return tex; }
    let breed = fs.y;
    if breed != 2. { return tex; }
    let h = mask_at(cell(215u),vec2f((f32(cell_no(r))+.5)/CELL.x,.5/CELL.y));
    if h.w == 0 { return tex; }
    let turn = f32(h.z)*.02454369;
    let k = vec2f(cos(turn),sin(turn));
    let scale = f32(h.w)/64.;
    let d = (tex*CELL-vec2f(h.xy))/scale;
    let p = vec2f(dot(d,k),d.y*k.x-d.x*k.y);
    // Compress ears in the head rig, including the entire original ear silhouette.
    if abs(p.x) < 25. && p.y < -6. && p.y > -40. {
        return tex + vec2f(-k.y,k.x)*(p.y+6.)*1.5*scale/CELL;
    }
    return tex;
}
// Assign the entire atlas stroke, including its filtered fringe, to its own
// region from the mask, else the nearest painted reg. Never warp unlabelled head or tail ink as torso ink.
fn art_region(r: vec4f, tex: vec2f) -> u32 {
    let m = mask_at(r,tex);
    if m.x > 0 { return m.y&3u; }
    // An outline texel carries its own stroke's region (G bit 2, region in bits 3-4).
    if (m.y&4u) != 0 { return m.y>>3u&3u; }
    var reg = 4u; var best = 17.;
    for (var j = -4; j <= 4; j++) {
        for (var i = -4; i <= 4; i++) {
            let d = vec2f(vec2(i,j));
            let adj = mask_at(r,tex+d/CELL);
            if adj.x > 0 && dot(d,d) < best {
                best = dot(d,d); reg = adj.y&3u;
            }
        }
    }
    return reg;
}
fn body_source(r: vec4f, tex: vec2f) -> vec2f {
    let grown = chonk_uv(r,tex);
    let reg = art_region(r,grown);
    // Persian body and plume share one warp so their join stays closed.
    let lean = sc_palette(15u).x < .3 || sc_palette(15u).y == 1.;
    if reg == 1 || (lean && reg == 3) { return grown; }
    // Keep the head and atlas legs at their orig coordinates.
    if reg == 2 {
        if sc_palette(15u).x < .3 && art_region(r,tex) == 1 { return tex; }
        // The mask says where the body goes on beneath the legs.
        let g = mask_at(r,grown);
        if (g.x > 15 || (g.x == 0 && g.y > 127)) {
            for (var k = 1.; k < 48.; k += 1.) {
                let q = grown-vec2f(0.,k)/CELL;
                let a = mask_at(r,q);
                if a.x > 0 && (a.y&3u) == 1 { return q-vec2f(0.,3./CELL.y); }
            }
        }
        return vec2f(-1.);
    }
    let o = art_region(r,tex);
    return select(tex,vec2f(-1.),reg != 0 && (o == 1 || (lean && o == 3)));
}
fn coat_sample(r: vec4f, tex: vec2f) -> vec4f {
    let orig = breed_uv(r,tex);
    let fs = sc_palette(15u);
    let warp = fs.z != 0. && fs.x != .3;
    var src = orig;
    if warp {
        src = body_source(r,orig);
    }
    var c = vec4f(0.);
    if src.x >= 0. { c = coat(sc_atlas_sample(r,src),r,src); }
    if warp {
        if (mask_at(r,src).y&3u) == 1 {
            for (var j = -1; j <= 1; j++) {
                for (var i = -1; i <= 1; i++) {
                    let d = orig+vec2f(vec2(i,j))*2./CELL;
                    // Where the Persian's fur goes on, it closes the outline itself.
                    let m = fur(r,d);
                    if sc_atlas_sample(r,body_source(r,d)).a < .5 && !(fs.y == 1. && m.x == 0 && m.z > 80) {
                        c = vec4f(INK,c.a);
                    }
                }
            }
        }
        // Near legs lie over the body; far legs and the baked leg outline lie behind it.
        let o = mask_at(r,orig);
        var leg = vec4f(INK,f32(o.w)/255.);
        if fs.x < .3 && (o.y&3u) != 2 { leg.a = 0.; }
        var adj = false;
        if o.x > 0 {
            leg.a = 0.;
            if (o.y&3u) == 2 {
                let a = sc_atlas_sample(r,orig);
                leg = coat(a,r,orig);
                adj = a.r > .79;
            }
        }
        if adj { c = over(leg,c); } else { c = over(c,leg); }
    }
    if fs.z == 0. || fs.y != 1. { return c; }
    return persian(c,r,tex);
}
fn fur(r: vec4f, tex: vec2f) -> vec4<u32> {
    let uv = chonk_uv(r,tex);
    let m = mask_at(r,uv);
    let xy = vec2u(clamp(uv*CELL,vec2f(0.),CELL-1.));
    let n = cell_no(r);
    if n < 24 && xy.y >= 55 {
        let index = (n*110+xy.y-55)*255+xy.x;
        let pixel = (index%168300)/4;
        let field = mask_at(cell(211+index/168300),(vec2f(f32(pixel%255),f32(pixel/255))+.5)/CELL);
        if field[index%4] > 0 || (m.x > 0 && (m.y&3u) == 2) { return vec4u(0,1,field[index%4],0); }
    }
    if n >= 24 && m.x > 0 && (m.y&3u) == 2 { return mask_at(r,tex); }
    return m;
}
// The Persian: fur standing off the body and tail (baked into the mask's blue byte), then the
// frontal head and ruff from their own cells in place of the house head.
fn persian(c: vec4f, r: vec4f, tex: vec2f) -> vec4f {
    let leg = art_region(r,tex) == 2;
    let m = fur(r,tex);
    var out = c;
    let o = mask_at(r,tex);
    let walking = cell_no(r) < 24;
    let warped = mask_at(r,chonk_uv(r,tex));
    if walking && tex.y*CELL.y >= 55. && (warped.x == 0 || (warped.y&3u) == 2) { out = vec4f(0.); }
    let h = PERSIAN_HEADS[cell_no(r)];
    let d = tex*CELL-vec2f(f32(h&255u),f32((h>>8u)&255u));
    let turn = f32((h>>16u)&63u)*.0981748;
    let k = vec2f(cos(turn),sin(turn));
    let p = vec2f(dot(d,k),d.y*k.x-d.x*k.y)*128./f32(max((h>>22u)&255u,1u));
    // Clear the house head, its ears and whiskers; the fur edge then closes the outline.
    if !leg && h != 0 && (m.x == 0 || (m.y&3u) == 0) && length(p-vec2f(1.,-9.)) < 40. { out = vec4f(0.); }
    if m.x == 0 && m.z > 0 {
        let e = 3.-f32(m.z)/32.;
        let f = vec4f(mix(sc_palette(0u).rgb*.95,INK,clamp(e+1.5,0.,1.)),clamp(1.5-e,0.,1.));
        // Behind a leg, over everything else.
        if !walking && leg { out = over(out,f); } else { out = over(f,out); }
    }
    if walking {
        if o.x > 0 && (o.y&3u) == 2 { out = over(coat(sc_atlas_sample(r,tex),r,tex),out); }
        if o.x == 0 && o.w > 0 { out = over(vec4f(INK,f32(o.w)/255.),out); }
    }
    if h == 0 { return out; }
    let q = (p+vec2f(127.5,55.2))/CELL;
    if any(q < vec2f(0.)) || any(q > vec2f(1.)) { return out; }
    let head = cell(u32(PERSIAN_HEAD.x)+(h>>30u));
    let t = coat(sc_atlas_sample(head,q),head,q);
    return over(t,out);
}
fn over(upper: vec4f, under: vec4f) -> vec4f {
    let rest = under.a*(1.-upper.a);
    let alpha = upper.a+rest;
    return vec4f((upper.rgb*upper.a+under.rgb*rest)/max(alpha,.001),alpha);
}
