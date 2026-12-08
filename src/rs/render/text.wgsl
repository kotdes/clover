struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(4) var smooth_sampler: sampler;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) matrix: vec4<f32>,
    @location(5) offset: vec4<f32>,
    @location(6) clip_shape: vec4<f32>,
    @location(7) clip_radii: vec4<f32>,
};

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) pixel: vec2<f32>,
    @location(9) @interpolate(flat) transformed: f32,
    @location(2) @interpolate(flat) colour: vec4<f32>,
    @location(3) @interpolate(flat) clip: vec4<f32>,
    @location(10) @interpolate(flat) clip_shape: vec4<f32>,
    @location(11) @interpolate(flat) clip_radii: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, instance: Instance) -> Varying {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let corner = corners[index];
    let local = instance.rect.xy + corner * instance.rect.zw;
    let pixel = vec2<f32>(
        instance.matrix.x * local.x + instance.matrix.z * local.y + instance.offset.x,
        instance.matrix.y * local.x + instance.matrix.w * local.y + instance.offset.y,
    );

    var out: Varying;
    out.position = vec4<f32>(
        pixel.x / globals.size.x * 2.0 - 1.0,
        1.0 - pixel.y / globals.size.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = mix(instance.uv.xy, instance.uv.zw, corner);
    out.pixel = pixel;
    out.transformed = instance.offset.z;
    out.colour = instance.colour;
    out.clip = instance.clip;
    out.clip_shape = instance.clip_shape;
    out.clip_radii = instance.clip_radii;
    return out;
}

const LIGHT_TEXT_GAMMA: f32 = 2.2;


fn clip_rounded(pixel: vec2<f32>, shape: vec4<f32>, radii: vec4<f32>) -> f32 {
    if radii.x + radii.y + radii.z + radii.w <= 0.0 {
        return 1.0;
    }
    let half_size = shape.zw * 0.5;
    let p = pixel - (shape.xy + half_size);
    let left = select(radii.x, radii.w, p.y > 0.0);
    let right = select(radii.y, radii.z, p.y > 0.0);
    let radius = min(select(left, right, p.x > 0.0), min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(radius);
    let distance = min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - radius;
    return clamp(0.5 - distance, 0.0, 1.0);
}

@fragment
fn fs_main(in: Varying) -> @location(0) vec4<f32> {
    let raw = select(
        textureSample(atlas, atlas_sampler, in.uv).r,
        textureSample(atlas, smooth_sampler, in.uv).r,
        in.transformed > 0.5,
    );
    let straight = in.colour.rgb / max(in.colour.a, 0.0001);
    let luminance = dot(straight, vec3<f32>(0.2126, 0.7152, 0.0722));
    let light = smoothstep(0.5, 0.8, luminance);
    let coverage = pow(raw, mix(1.0, 1.0 / LIGHT_TEXT_GAMMA, light));
    let inside_clip = f32(
        in.pixel.x >= in.clip.x && in.pixel.y >= in.clip.y && in.pixel.x <= in.clip.z && in.pixel.y <= in.clip.w
    ) * clip_rounded(in.pixel, in.clip_shape, in.clip_radii);
    return in.colour * coverage * inside_clip;
}
