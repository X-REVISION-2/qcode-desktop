// Window coordinates are physical pixels. Rune supplies clip_alpha and the
// pass's color space, including when the whole panel is painted offscreen.
struct Uniform {
    frame: vec4f,
    clip: vec4f,
    fade: vec4u,
    rect: vec4f,
    palette: vec4f, // dark, stem, counter, counter opacity
    params: vec4f,  // elapsed seconds, device scale, surface, sRGB blending
    motion: vec4f,  // scatter progress for wordmarks, strength for stars
}
@group(0) @binding(0) var<uniform> u: Uniform;

struct Grain {
    @builtin(position) position: vec4f,
    @location(0) offset: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) shape: vec3f, // core radius, rays, square
}

fn unit(seed: u32) -> f32 {
    var n = seed * 747796405u + 2891336453u;
    n = ((n >> ((n >> 28u) + 4u)) ^ n) * 277803737u;
    return f32((n >> 22u) ^ n) / 4294967296.0;
}

fn unpack_rgb(v: f32) -> vec3f {
    let bits = u32(v);
    return vec3f(vec3u(bits >> 16u, bits >> 8u, bits) & vec3u(255u)) / 255.0;
}

const TAU = 6.2831853;

@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) id: u32, @location(0) pin: vec4f) -> Grain {
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let t = u.params.x;
    let scale = u.params.y;
    let dark = u.palette.x > 0.5;
    let size = u.rect.zw;
    let seed = id * 10u + u32(u.params.z) * 100003u;
    let a = unit(seed);
    let b = unit(seed + 1u);
    let c = unit(seed + 2u);
    let d = unit(seed + 3u);
    let e = unit(seed + 4u);
    let f = unit(seed + 5u);
    let pulse = 0.5 + 0.5 * sin(TAU * f + t * (1.3 + 1.8 * e));
    let violet = select(vec3f(0.35, 0.11, 0.75), vec3f(0.55, 0.32, 1.0), dark);
    let ice = select(vec3f(0.37, 0.23, 0.9), vec3f(0.91, 0.86, 1.0), dark);
    var color = mix(violet, ice, d);
    var pos: vec2f;
    var alpha: f32;
    var radius: f32;
    var rays = 0.0;
    var square = 0.0;

    if u.params.z >= 3.0 {
        // Release the actual logo pins in a wave from the center. Each shard
        // keeps its own velocity as the cloud contracts onto the orbit.
        let initial = pin.xy - 0.5;
        let age = max(0.0, 1.96 * u.motion.x - length(initial) * 0.22 - 0.09 * e);
        let burst = 1.0 - exp(-age * 7.0);
        let collect = smoothstep(0.20, 1.23 + 0.48 * f, age);
        let angle = TAU * a + 0.8 * burst;
        let scatter = (initial * 0.40 + vec2f(cos(angle), sin(angle)) * (0.13 + 0.85 * b * b)) * size.y;
        // Bernoulli lemniscate. A narrow central stream, two braiding strands
        // and a dust fringe share the same continuous path through the crossing.
        let phase = TAU * c + t * (0.75 + 0.33 * e);
        let s = sin(phase);
        let h = cos(phase);
        let path = vec2f(h, s * h) / (1.0 + s * s);
        let strand = select(0.0, select(-1.0, 1.0, d > 0.5), a > 0.52);
        let braid = strand * (0.041 + 0.037 * sin(phase * 3.0 + t * 1.3));
        let dust = (b - 0.5) * (0.062 + 0.40 * pow(f, 6.0));
        let side = vec2f(cos(TAU * d), sin(TAU * d)) * dust;
        let orbit = path * vec2f(1.25, 1.10) * (1.0 + braid) + side;
        pos = size * 0.5 + mix(initial * size + scatter * burst, orbit * size.y, collect);
        let head = pow(max(0.0, cos(2.0 * phase - 2.9 * t)), 7.0);
        color = mix(violet, ice, clamp(0.23 + 0.5 * d + 0.34 * head + 0.17 * h, 0.0, 1.0));
        square = 1.0 - smoothstep(0.0, 0.19, age);
        let counter = pin.w < 2.0;
        color = mix(color, unpack_rgb(select(u.palette.y, u.palette.z, counter)), square);
        let grain = max(0.42, (0.31 + d * 0.47 + head * 0.19) * min(scale, size.y / 85.0));
        radius = mix(grain, pin.z * size.x * 0.5, square);
        let density = clamp(size.y / (85.0 * scale), 0.36, 1.0);
        alpha = mix((0.33 + 0.48 * pulse + 0.17 * head) * density,
                    0.65 * select(1.0, u.palette.w, counter), square);
        rays = select(0.0, pulse * collect, e > 0.994);
    } else {
        // Three depths of slowly rising dust and faster glints. Fade on both
        // sides of each wrap and dim the session's central reading column.
        let editor = u.params.z == 2.0;
        let depth = 0.24 + 0.76 * c * c;
        let drift = t * depth * scale * select(24.0, 13.0, editor);
        let x = a * size.x + drift * (0.25 + e) + sin(b * TAU + t * 0.56) * 16.0 * scale;
        let y = b * size.y - drift + sin(a * TAU + t * 0.43) * 7.0 * scale;
        pos = fract(vec2f(x, y) / max(size, vec2f(1.0))) * size;
        let margin = min(pos, size - pos);
        let edge = smoothstep(1.0, 12.0, min(margin.x, margin.y) / scale);
        let gutter = smoothstep(0.20, 0.47, abs(pos.x / size.x - 0.5));
        let star = e > 0.88;
        let light = select(0.38 + 0.57 * gutter, 0.56, editor);
        // Fade a subset of the dust out first so the gentler Ultra field still
        // has distinct stars. Seed positions stay stable across mode switches.
        let strength = u.motion.x;
        let density = 0.5 + strength * 0.5;
        let visible = smoothstep(0.0, 0.12, density - unit(seed + 6u) * 0.88);
        alpha = light * (0.34 + depth * 0.38 + 0.24 * pulse) * edge * strength * visible;
        radius = max(0.56, (0.42 + 0.7 * depth) * scale);
        if star {
            rays = 0.46 + 0.54 * pulse;
            radius = (0.80 + depth * 0.65) * scale;
            color = mix(color, ice, 0.55);
            alpha = alpha * 1.25;
        }
    }
    let offset = corner * (radius * (3.2 + 3.2 * rays) + 1.0);
    let pixel = u.rect.xy + pos + offset - u.frame.xy;
    var out: Grain;
    out.position = vec4f(pixel / u.frame.zw * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
    out.offset = offset;
    out.color = vec4f(color, alpha);
    out.shape = vec3f(radius, rays, square);
    return out;
}

@fragment
fn fs(i: Grain) -> @location(0) vec4f {
    let p = abs(i.offset);
    let r = i.shape.x;
    let l = length(p);
    let dist = mix(l, max(p.x, p.y), i.shape.z);
    let core = 1.0 - smoothstep(r - 0.58, r + 0.58, dist);
    let bloom = 0.18 * exp(-0.38 * l * l / (r * r)) * (1.0 - i.shape.z);
    let ray = i.shape.y * exp(-(2.7 * min(p.x, p.y) + 0.30 * l) / r);
    let alpha = clamp((core + bloom + ray) * i.color.a, 0.0, 1.0)
        * clip_alpha(i.position.xy + u.frame.xy, u.clip, u.fade);
    var rgb = i.color.rgb;
    if u.params.w < 0.5 {
        rgb = select(pow((rgb + 0.055) / 1.055, vec3f(2.4)), rgb / 12.92, rgb <= vec3f(0.04045));
    }
    return vec4f(rgb * alpha, alpha);
}
