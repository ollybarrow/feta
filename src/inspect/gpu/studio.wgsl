struct Camera {
    focus: vec4f, right: vec4f, up: vec4f, view: vec4f,
    center: vec4f, light: vec4f, across: vec4f, vertical: vec4f,
    east: vec4f, sky: vec4f, north: vec4f, sh: array<vec4f,9>,
}
struct Material {
    base: vec4f, surface: vec4f, emission: vec4f, flags: vec4f, maps: vec4f,
}
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var shadow: texture_depth_2d;
@group(0) @binding(2) var comparison: sampler_comparison;
@group(0) @binding(3) var panorama: texture_2d<f32>;
@group(0) @binding(4) var panorama_s: sampler;
@group(1) @binding(0) var<uniform> mat: Material;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var base_s: sampler;
@group(1) @binding(3) var mr_tex: texture_2d<f32>;
@group(1) @binding(4) var mr_s: sampler;
@group(1) @binding(5) var normal_tex: texture_2d<f32>;
@group(1) @binding(6) var normal_s: sampler;
@group(1) @binding(7) var emit_tex: texture_2d<f32>;
@group(1) @binding(8) var emit_s: sampler;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) p: vec3f,
    @location(1) n: vec3f,
    @location(2) uv: vec4f,
    @location(3) color: vec4f,
    @location(4) tangent: vec4f,
}

fn key() -> vec3f {
    return cross(cam.across.xyz, cam.vertical.xyz);
}

fn depth(p: vec3f, axis: vec3f) -> f32 {
    return 0.5 - dot(p - cam.center.xyz, axis) * cam.center.w;
}

fn light_space(p: vec3f) -> vec3f {
    let v = p - cam.light.xyz;
    let xy = vec2f(dot(v,cam.across.xyz), dot(v,cam.vertical.xyz)) * cam.light.w;
    return vec3f(xy, depth(p, key()));
}

@vertex fn depth_vertex(@location(0) p: vec3f, @location(5) pose: vec4f) -> @builtin(position) vec4f {
    return vec4f(light_space(p * pose.w + pose.xyz),1.0);
}

@vertex fn vertex(
    @location(0) position: vec3f, @location(1) n: vec3f, @location(2) uv: vec4f,
    @location(3) color: vec4f, @location(4) tangent: vec4f, @location(5) pose: vec4f
) -> Varyings {
    let p = position * pose.w + pose.xyz;
    let v = p - cam.focus.xyz;
    let x = dot(v,cam.right.xyz) * cam.right.w;
    let y = dot(v,cam.up.xyz) * cam.up.w;
    return Varyings(vec4f(x, y, depth(p, cam.view.xyz), 1.0), p, n, uv, color, tangent);
}

fn uv(pair: vec4f, index: f32) -> vec2f {
    return select(pair.xy, pair.zw, index > 0.5);
}

fn surface_normal(v: Varyings, front: bool) -> vec3f {
    let st = uv(v.uv, mat.maps.z);
    let dp = dpdx(v.p);
    let dq = dpdy(v.p);
    let ds = dpdx(st);
    let dt = dpdy(st);
    let sample = textureSample(normal_tex, normal_s, st).xyz * 2.0 - 1.0;
    // Pixel-space Y points down. Reconstruct the geometric normal when NORMAL is absent.
    let side = select(-1.0, 1.0, front);
    let n = normalize(select(cross(dq, dp) * side, v.n, dot(v.n,v.n) > 0.0001));
    if mat.maps.z < 0.0 { return n * side; }
    var tangent = v.tangent.xyz;
    var handed = v.tangent.w;
    if abs(handed) < 0.5 {
        let det = ds.x * dt.y - ds.y * dt.x;
        tangent = (dp * dt.y - dq * ds.y) * sign(det);
        handed = -side * sign(det);
    }
    let projected = tangent - n * dot(n,tangent);
    if dot(projected,projected) < 1e-30 { return n * side; }
    let t = normalize(projected);
    let b = cross(n,t) * handed;
    return normalize(n * sample.z + (t * sample.x + b * sample.y) * mat.flags.w) * side;
}

@fragment fn fragment(v: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let base = v.color * mat.base * textureSample(base_tex, base_s, uv(v.uv,mat.maps.x));
    let mr = mat.surface.xy * textureSample(mr_tex, mr_s, uv(v.uv,mat.maps.y)).gb;
    let emission = mat.emission.rgb * textureSample(emit_tex, emit_s, uv(v.uv,mat.maps.w)).rgb;
    var n = surface_normal(v, front);
    let face = normalize(cross(dpdy(v.p),dpdx(v.p)));
    if mat.flags.z > 0.0 && dot(n,cam.view.xyz) < 0.0 { n = -n; }
    if (!front && mat.flags.z == 0.0) || (mat.flags.x == 1.0 && base.a < mat.flags.y) {
        discard;
    }
    let alpha = select(1.0, base.a, mat.flags.x == 2.0);
    if mat.emission.w > 0.5 { return vec4f(neutral(base.rgb * cam.focus.w), alpha); }
    let lit = studio(v.p, n, face, base.rgb, clamp(mr.x,0.045,1.0),
        clamp(mr.y,0.0,1.0), mat.surface.z, mat.surface.w);
    return vec4f(neutral((lit + emission) * cam.focus.w), alpha);
}
