struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) radii: vec4<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) stroke: vec4<f32>,
    @location(4) clip: vec4<f32>,
    @location(5) params: vec4<f32>,
    @location(6) kind: vec4<u32>,
    @location(7) matrix: vec4<f32>,
    @location(8) offset: vec4<f32>,
    @location(9) clip_shape: vec4<f32>,
    @location(10) clip_radii: vec4<f32>,
    @location(11) fill2: vec4<f32>,
    @location(12) grad: vec4<f32>,
};

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) pixel: vec2<f32>,
    @location(2) @interpolate(flat) half_size: vec2<f32>,
    @location(3) @interpolate(flat) radii: vec4<f32>,
    @location(4) @interpolate(flat) fill: vec4<f32>,
    @location(5) @interpolate(flat) stroke: vec4<f32>,
    @location(6) @interpolate(flat) clip: vec4<f32>,
    @location(7) @interpolate(flat) params: vec4<f32>,
    @location(8) @interpolate(flat) kind: u32,
    @location(9) @interpolate(flat) clip_shape: vec4<f32>,
    @location(10) @interpolate(flat) clip_radii: vec4<f32>,
    @location(11) @interpolate(flat) fill2: vec4<f32>,
    @location(12) @interpolate(flat) grad: vec4<f32>,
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

    var pad = 1.0;
    if instance.kind.x == 1u {
        pad = instance.params.y * 1.5 + max(instance.params.z, 0.0) + 1.0;
    }

    let origin = instance.rect.xy - vec2<f32>(pad);
    let size = instance.rect.zw + vec2<f32>(pad * 2.0);
    let placed = origin + corner * size;
    let centre = instance.rect.xy + instance.rect.zw * 0.5;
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
    out.local = placed - centre;
    out.pixel = pixel;
    out.half_size = instance.rect.zw * 0.5;
    out.radii = instance.radii;
    out.fill = instance.fill;
    out.stroke = instance.stroke;
    out.clip = instance.clip;
    out.clip_shape = instance.clip_shape;
    out.clip_radii = instance.clip_radii;
    out.fill2 = instance.fill2;
    out.grad = instance.grad;
    out.params = instance.params;
    out.kind = instance.kind.x;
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

fn coverage(distance: f32, width: f32) -> f32 {
    return clamp(0.5 - distance / width, 0.0, 1.0);
}

fn erf_approx(x: f32) -> f32 {
    let a = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let poly = ((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592;
    let y = 1.0 - poly * t * exp(-a * a);
    return sign(x) * y;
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
    let smoothing = in.params.w;
    let distance = shape_distance(in.local, in.half_size, in.radii, smoothing);
    let width = max(length(vec2<f32>(dpdx(distance), dpdy(distance))), 0.0001);
    let inside_clip = f32(
        in.pixel.x >= in.clip.x && in.pixel.y >= in.clip.y && in.pixel.x <= in.clip.z && in.pixel.y <= in.clip.w
    ) * clip_rounded(in.pixel, in.clip_shape, in.clip_radii);

    if in.kind == 1u {
        let sigma = max(in.params.y * 0.5, 0.01);
        let grown = distance - in.params.z;
        let alpha = 0.5 * (1.0 - erf_approx(grown / (sigma * 1.41421356)));
        return in.fill * alpha * inside_clip;
    }

    let shape = coverage(distance, width);
    var base = in.fill;
    if in.grad.z > 0.5 {
        let direction = in.grad.xy;
        let reach = abs(direction.x) * in.half_size.x + abs(direction.y) * in.half_size.y;
        let t = clamp(dot(in.local, direction) / max(reach, 0.0001) * 0.5 + 0.5, 0.0, 1.0);
        base = mix(in.fill, in.fill2, t);
    }
    var colour = base * shape;
    let stroke_width = in.params.x;
    if stroke_width > 0.0 {
        let inner = coverage(distance + stroke_width, width);
        let band = max(shape - inner, 0.0);
        colour = in.stroke * band + colour * (1.0 - in.stroke.a * band);
    }
    return colour * inside_clip;
}
