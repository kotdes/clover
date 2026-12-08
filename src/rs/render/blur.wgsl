struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var linear_sampler: sampler;
@group(1) @binding(2) var nearest_sampler: sampler;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) radii: vec4<f32>,
    @location(3) uv: vec4<f32>,
    @location(4) tint: vec4<f32>,
    @location(5) clip: vec4<f32>,
    @location(6) params: vec4<f32>,
    @location(7) matrix: vec4<f32>,
    @location(8) offset: vec4<f32>,
    @location(9) clip_shape: vec4<f32>,
    @location(10) clip_radii: vec4<f32>,
};

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) pixel: vec2<f32>,
    @location(2) local: vec2<f32>,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) radii: vec4<f32>,
    @location(5) @interpolate(flat) tint: vec4<f32>,
    @location(6) @interpolate(flat) clip: vec4<f32>,
    @location(7) @interpolate(flat) params: vec4<f32>,
    @location(8) @interpolate(flat) clip_shape: vec4<f32>,
    @location(9) @interpolate(flat) clip_radii: vec4<f32>,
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
    let placed = instance.rect.xy + corner * instance.rect.zw;
    let centre = instance.shape.xy + instance.shape.zw * 0.5;
    let pixel = vec2<f32>(
        instance.matrix.x * placed.x + instance.matrix.z * placed.y + instance.offset.x,
        instance.matrix.y * placed.x + instance.matrix.w * placed.y + instance.offset.y,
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
    out.local = placed - centre;
    out.half_size = instance.shape.zw * 0.5;
    out.radii = instance.radii;
    out.tint = instance.tint;
    out.clip = instance.clip;
    out.params = instance.params;
    out.clip_shape = instance.clip_shape;
    out.clip_radii = instance.clip_radii;
    return out;
}

fn shape_distance(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>, smoothing: f32) -> f32 {
    let left = select(radii.x, radii.w, p.y > 0.0);
    let right = select(radii.y, radii.z, p.y > 0.0);
    var radius = select(left, right, p.x > 0.0);
    radius = min(radius * (1.0 + 0.35 * smoothing), min(half_size.x, half_size.y));

    let q = abs(p) - half_size + vec2<f32>(radius);
    let outside = max(q, vec2<f32>(0.0));
    var corner = length(outside);
    if smoothing > 0.001 && outside.x > 0.0 && outside.y > 0.0 {
        let n = 2.0 + 3.0 * smoothing;
        corner = pow(pow(outside.x, n) + pow(outside.y, n), 1.0 / n);
    }
    return min(max(q.x, q.y), 0.0) + corner - radius;
}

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
    let dir = in.params.zw;
    let step_uv = dir * (in.params.y * 0.25) / globals.size;
    let w0 = 0.227027;
    let w1 = 0.1945946;
    let w2 = 0.1216216;
    let w3 = 0.054054;
    let w4 = 0.016216;

    let base_uv = select(in.uv, in.pixel / globals.size, dir.y > 0.5);
    var acc = textureSample(picture, linear_sampler, base_uv) * w0;
    acc += textureSample(picture, linear_sampler, base_uv + step_uv * 1.0) * w1;
    acc += textureSample(picture, linear_sampler, base_uv - step_uv * 1.0) * w1;
    acc += textureSample(picture, linear_sampler, base_uv + step_uv * 2.0) * w2;
    acc += textureSample(picture, linear_sampler, base_uv - step_uv * 2.0) * w2;
    acc += textureSample(picture, linear_sampler, base_uv + step_uv * 3.0) * w3;
    acc += textureSample(picture, linear_sampler, base_uv - step_uv * 3.0) * w3;
    acc += textureSample(picture, linear_sampler, base_uv + step_uv * 4.0) * w4;
    acc += textureSample(picture, linear_sampler, base_uv - step_uv * 4.0) * w4;

    let distance = shape_distance(in.local, in.half_size, in.radii, in.params.x);
    let width = max(length(vec2<f32>(dpdx(distance), dpdy(distance))), 0.0001);
    if dir.y > 0.5 {
        let shape = clamp(0.5 - distance / width, 0.0, 1.0);
        let inside_clip = f32(
            in.pixel.x >= in.clip.x && in.pixel.y >= in.clip.y && in.pixel.x <= in.clip.z && in.pixel.y <= in.clip.w
        ) * clip_rounded(in.pixel, in.clip_shape, in.clip_radii);
        let tinted = in.tint + acc * (1.0 - in.tint.a);
        return tinted * shape * inside_clip;
    }
    return acc;
}
