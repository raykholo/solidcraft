// Mask bytes: part, region, fl u, fl v. See docs/coat-mask.md.
fn coat(c: vec4<f32>, cell_rect: vec4<f32>, fuv: vec2<f32>) -> vec4<f32> {
    if sc_palette(14u).y == 1. { return c; }
    let raw = sc_mask_load(cell_rect, fuv);
    let m = vec4<u32>(raw.x, raw.y & 3u, raw.zw);
    if m.x == 0u || m.x > 8u { return c; }
    var fi = m.x - 1u;
    var fb = vec3<f32>(.9529412,.627451,.3215686);
    if m.x == 2u { fb = vec3<f32>(.7607843,.372549,.1333333); }
    if m.x == 3u || m.x == 4u { fb = vec3<f32>(1.,.9647059,.9176471); }
    if m.x == 6u { fb = vec3<f32>(.5607843,.8156863,.4156863); }
    if m.x == 8u { fb = vec3<f32>(.9490196,.6392157,.6392157); }
    var paint = sc_palette(fi);
    if paint.a == 0. { paint = sc_palette(0u); }
    let fl = vec2<f32>(m.zw) / 255.;
    if m.y == 3u && fl.x > .85 && sc_palette(6u).a > 0. { paint = sc_palette(6u); }
    if m.x <= 5u || m.x == 7u {
        for (var i = 0u; i < 3u; i++) {
            let ink = sc_palette(8u+i); let g = sc_palette(11u+i);
            if ink.a > 0. && u32(g.w)%4u == m.y {
                var distance = length(fl-g.xy);
                if g.w >= 4. { distance = abs(fl.x-g.x); }
                let weight = 1.-smoothstep(g.z*.4,g.z*.5,distance);
                paint = vec4<f32>(mix(paint.rgb,ink.rgb,weight),1.);
            }
        }
    }
    let breed_settings = sc_palette(15u);
    if breed_settings.z > 0. && breed_settings.y == 4. && (m.x == 1u || m.x == 2u || m.x == 7u) {
        // Taper towards the belly; narrower bands on the face and legs.
        let phase = fl.x*6. + sin(fl.y*3.14159)*.32;
        let width = select(.045,.085,m.y == 1u) * (1.-.65*fl.y);
        let stripe = 1.-smoothstep(width,width+.018,abs(fract(phase)-.5));
        paint = vec4<f32>(mix(sc_palette(0u).rgb,sc_palette(1u).rgb,stripe),1.);
    }
    let weights = vec3<f32>(.2126,.7152,.0722);
    let shade = dot(c.rgb,weights)/max(dot(fb,weights),.001);
    // A bounded highlight range keeps both black and white fur modelled.
    let rgb = clamp((paint.rgb*.88+vec3<f32>(.025))*shade,vec3<f32>(.008),vec3<f32>(.98));
    if sc_palette(1u).a == 0. && (m.x <= 5u || m.x == 7u) {
        return vec4<f32>(paint.rgb * (f32(raw.y >> 2u)/63.), c.a);
    }
    return vec4<f32>(rgb,c.a);
}
// Slot 15.z distinguishes old hosts.
fn chonk_uv(cell_rect: vec4<f32>, fuv: vec2<f32>) -> vec2<f32> {
    let fs = sc_palette(15u);
    var amount = clamp(fs.x, 0., 1.);
    if fs.x == 0. && fs.z == 0. { amount = .3; }
    if amount == .3 { return fuv; }
    let n = u32(cell_rect.y/CELL.y)*COLS+u32(cell_rect.x/CELL.x);
    let packed = CHONK_BOUNDS[min(n,u32(CHONK_BOUNDS_COUNT-1))];
    let box = vec4<f32>(f32(packed & 255u),f32((packed>>8u)&255u),f32((packed>>16u)&255u),f32(packed>>24u));
    if box.z <= box.x { return fuv; }
    let strength = select((amount-.3)/.3,(amount-.3)/.7,amount > .3);
    let center = (box.x+box.z)*.5;
    let girth = 1.+strength*.20*sin(fuv.x*3.14159265);
    let x = (fuv.x*CELL.x-center)/girth+center;
    let u = clamp((x-box.x)/(box.z-box.x),0.,1.);
    // Zero displacement at the back; a smooth belly arc joins chest and hips.
    let arc = sin(u*3.14159265);
    let base = min(box.w,GROUND*1.5-1.);
    let sag = strength*min(19.,max(0.,GROUND*1.5-4.-base));
    let lean = min(strength,0.)*14.;
    let bottom = base+(sag+lean)*arc*arc;
    let py = fuv.y*CELL.y;
    let y = select(base+(py-bottom)*(GROUND*1.5-base)/max(1.,GROUND*1.5-bottom),box.y+(py-box.y)*(base-box.y)/max(1.,bottom-box.y),py < bottom);
    let source = vec2<f32>(x,y)/CELL;
    return source;
}
// Breed warps run before chonk; breed zero takes the exact original path.
fn breed_uv(cell_rect: vec4<f32>, fuv: vec2<f32>) -> vec2<f32> {
    let fs = sc_palette(15u);
    if fs.x == 0. && fs.z == 0. { return fuv; }
    let breed = fs.y;
    if breed != 1. && breed != 2. && breed != 3. { return fuv; }
    let original = sc_mask_load(cell_rect,fuv);
    // Dilate tail coverage in pixel space, never along mask UVs: those UVs
    // reverse at curled tips and split a directional warp into separate strokes.
    if breed != 2. && original.x == 0u {
        var distance = 9.1; var tail_source = fuv;
        for (var y = -3; y <= 3; y++) {
            for (var x = -3; x <= 3; x++) {
                let d = vec2<f32>(f32(x),f32(y));
                let m = sc_mask_load(cell_rect,fuv+d/CELL);
                if dot(d,d) < distance && m.x > 0u && (m.y&3u) == 3u && (breed == 1. || m.z > 210u) {
                    distance = dot(d,d); tail_source = fuv+d/CELL;
                }
            }
        }
        if distance < 9.1 { return tail_source; }
    }
    var near = original;
    var offset = vec2<f32>(0.);
    var best = 100.;
    // Include the outline and a narrow fringe outside it.
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let d = vec2<f32>(f32(i)*.024,f32(j)*.036);
            let m = sc_mask_load(cell_rect,fuv+d);
            if m.x > 0u && m.x <= 8u && dot(d,d) < best {
                near = m; offset = d; best = dot(d,d);
            }
        }
    }
    if best == 100. { return fuv; }
    let region = near.y & 3u;
    let fl = vec2<f32>(near.zw)/255. + vec2<f32>(offset.x/.24,-offset.y/.32);
    if breed == 2. {
        // Compress the upper head into a forward, downward ear fold.
        if region == 0u && fl.y < .46 {
            return fuv + vec2<f32>(0., -.11*(1.-smoothstep(0.,.46,fl.y)));
        }
        return fuv;
    }
    if region == 2u { return fuv; }
    if region == 3u { return fuv; }
    var source = fuv;
    if region == 0u && breed == 1. {
        // Move the projecting nose back towards the cheeks.
        source.x += max(0.,.5-fl.x)*.28*smoothstep(.35,.60,fl.y);
    }
    return source;
}
fn coat_sample(cell_rect: vec4<f32>, fuv: vec2<f32>) -> vec4<f32> {
    let source = chonk_uv(cell_rect,breed_uv(cell_rect,fuv));
    let b = sc_palette(15u);
    var c = coat(sc_atlas_sample(cell_rect,source),cell_rect,source);
    let tail = sc_mask_load(cell_rect,source);
    if (tail.y&3u) == 3u && (b.y == 1. || (b.y == 3. && tail.z > 210u)) {
        c = vec4<f32>(select(sc_palette(0u).rgb,sc_palette(6u).rgb,b.y == 3.)*select(.9,.45,length((source-fuv)*CELL)>2.),c.a);
    }
    if b.z == 0. || (b.y != 1. && b.y != 3.) { return c; }
    let n = u32(cell_rect.y/CELL.y)*COLS+u32(cell_rect.x/CELL.x);
    let p = HEAD_BOUNDS[min(n,u32(CHONK_BOUNDS_COUNT-1))];
    let box = vec4<f32>(f32(p&255u),f32((p>>8u)&255u),f32((p>>16u)&255u),f32(p>>24u));
    if box.z <= box.x { return c; }
    let lion = b.y == 3.;
    let center = (box.xy+box.zw)*.5+vec2<f32>(-3.,12.);
    let frad = (box.zw-box.xy)*select(vec2<f32>(.68,.65),vec2<f32>(.72,.73),lion);
    let q = (fuv*CELL-center)/frad;
    let d = length(q)/(1.+.035*cos(10.*atan2(q.y,q.x)));
    let a = 1.-smoothstep(.96,1.02,d);
    let fur = sc_palette(0u).rgb;
    let color = select(mix(fur*1.04,fur*.45,smoothstep(.94,1.02,d)),mix(fur*.88,sc_palette(6u).rgb,smoothstep(.55,.94,d)),lion);
    return vec4<f32>(mix(color,c.rgb,c.a),c.a+a*(1.-c.a));
}
