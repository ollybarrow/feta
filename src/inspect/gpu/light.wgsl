// Khronos PBR Neutral curve. The sRGB output attachment applies the display transfer.
fn neutral(rgb: vec3f) -> vec3f {
    let x = min(rgb.r, min(rgb.g, rgb.b));
    let c = rgb - select(0.04, x - 6.25*x*x, x < 0.08);
    let peak = max(c.r, max(c.g, c.b));
    if peak < 0.76 { return c; }
    let roll = 1.0 - 0.24*0.24/(peak - 0.52);
    let white = 1.0 - 1.0/(1.0 + 0.15*(peak - roll));
    return mix(c * (roll / peak), vec3f(roll), white);
}

fn visibility(p: vec3f) -> f32 {
    let q = light_space(p);
    let st = vec2f(0.5) + q.xy * vec2f(0.5, -0.5);
    var lit = 0.0;
    for (var i = -1; i <= 1; i++) {
        for (var j = -1; j <= 1; j++) {
            let tap = vec2f(f32(i),f32(j)) / 2048.0;
            lit += textureSampleCompareLevel(shadow, comparison, st + tap, q.z - 0.00008);
        }
    }
    return lit / 9.0;
}

fn local(d: vec3f) -> vec3f {
    return vec3f(dot(d,cam.east.xyz), dot(d,cam.sky.xyz), dot(d,cam.north.xyz));
}

fn irradiance(d: vec3f) -> vec3f {
    let n = local(d);
    let a = cam.sh[0] + n.x*cam.sh[1] + n.y*cam.sh[2] + n.z*cam.sh[3];
    let b = n.x*n.y*cam.sh[4] + n.x*n.z*cam.sh[5] + n.y*n.z*cam.sh[6];
    let c = (3.0*n.y*n.y-1.0)*cam.sh[7] + (n.x*n.x-n.z*n.z)*cam.sh[8];
    return max((a+b+c).rgb,vec3f(0.0));
}

fn environment(r: vec3f, rough: f32) -> vec3f {
    let d = local(r);
    var u = 0.5;
    if d.x != 0.0 || d.z != 0.0 { u += atan2(d.x,d.z)/6.2831853; }
    let v = acos(clamp(d.y,-1.0,1.0))/3.14159265;
    let lod = log2(max(1.0, rough * rough * cam.east.w * 0.34));
    let filtered = textureSampleLevel(panorama, panorama_s, vec2f(u,v), lod).rgb;
    return mix(filtered, irradiance(r), rough*rough*rough);
}

fn studio(
    p: vec3f, n: vec3f, face: vec3f, base: vec3f, rough: f32, metal: f32, coat: f32, polish: f32
) -> vec3f {
    let v = cam.view.xyz;
    let ndv = clamp(dot(n,v),0.0,1.0);
    var r = n*(2.0*ndv) - v;
    // A strong normal map can turn the reflected ray into the surface.
    if dot(r,face) < 0.0 { r = normalize(reflect(r, face)); }
    let grazing = pow(1.0 - ndv, 5.0);
    let lit = visibility(p);
    let incidence = max(dot(n,key()),0.0);
    let diffuse = irradiance(n) * (1.0 - 0.64*incidence*(1.0-lit));
    let f0 = mix(vec3f(0.04), base, metal);
    let f = mix(f0, vec3f(1.0), grazing*(1.0-rough));
    let sheen = f * environment(r,rough) * (1.0-0.43*rough*rough);
    let color = base * (1.0-metal) * diffuse * (1.0-f) + sheen;
    if coat == 0.0 { return color; }
    return mix(color, environment(r,polish), coat * mix(0.04,1.0,grazing));
}

struct Ground {
    @builtin(position) clip: vec4f,
    @location(0) st: vec2f,
}

@vertex fn floor_vertex(@builtin(vertex_index) i: u32) -> Ground {
    let points = array<vec2f,3>(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));
    return Ground(vec4f(points[i],1,1),points[i]);
}

fn contact(st: vec2f) -> f32 {
    let slope = dot(cam.view.xyz,cam.sky.xyz);
    if slope < 0.001 { return 1.0; }
    let p = cam.focus.xyz + cam.right.xyz*(st.x/cam.right.w) + cam.up.xyz*(st.y/cam.up.w);
    let t = (dot(p,cam.sky.xyz) - cam.sky.w)/slope;
    let q = light_space(p - cam.view.xyz*t);
    if any(abs(q.xy) > vec2f(1.05)) { return 1.0; }
    let uv = vec2f(0.5) + q.xy * vec2f(0.5,-0.5);
    var lit = 0.0;
    // Soft contact approximation from a small disc on the static key shadow map.
    for (var i = 0; i < 24; i++) {
        let a = f32(i) * 2.399963;
        let tap = vec2f(cos(a),sin(a)) * sqrt(f32(i)) * 0.003;
        lit += textureSampleCompareLevel(shadow, comparison, uv+tap, min(q.z,1.0) - 0.0001);
    }
    return 0.6 + lit / 60.0;
}

@fragment fn floor_fragment(g: Ground) -> @location(0) vec4f {
    let uv = g.st * vec2f(0.5, -0.5);
    let back = vec3f(1.03,1.01,0.96) * (1.1 - 0.44*uv.y - 0.72*dot(uv,uv));
    return vec4f(neutral(back * (contact(g.st) * cam.focus.w)), 1.0);
}
