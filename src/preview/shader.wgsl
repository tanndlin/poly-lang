// Sphere traces `sdf`, which is added to the end of this file for each shape

struct View {
    eye: vec4f,
    // From the middle of the screen to its right and top edges, one unit in front of the eye
    right: vec4f,
    up: vec4f,
    forward: vec4f,
    bounds_min: vec4f,
    bounds_max: vec4f,
    // The height of a pixel, one unit in front of the eye
    pixel_size: f32,
    // How big the shape is
    radius: f32,
}

@group(0) @binding(0) var<uniform> view: View;

struct Pixel {
    @builtin(position) position: vec4f,
    // From -1 to 1 across the screen
    @location(0) screen: vec2f,
}

// A single triangle that covers the whole screen
@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Pixel {
    let screen = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return Pixel(vec4f(screen, 0.0, 1.0), screen);
}

const MAX_STEPS = 512;

// How close to the surface counts as a hit: half a pixel, but no less than rounding errors
fn tolerance(t: f32) -> f32 {
    return max(t * view.pixel_size * 0.5, view.radius * 2e-5);
}

fn normal_at(p: vec3f, t: f32) -> vec3f {
    let h = vec2f(max(tolerance(t), view.radius * 1e-4), 0.0);
    return normalize(vec3f(
        sdf(p + h.xyy) - sdf(p - h.xyy),
        sdf(p + h.yxy) - sdf(p - h.yxy),
        sdf(p + h.yyx) - sdf(p - h.yyx),
    ));
}

@fragment
fn fragment(pixel: Pixel) -> @location(0) vec4f {
    let background = mix(vec3f(0.016, 0.018, 0.022), vec3f(0.05, 0.056, 0.068), pixel.screen.y * 0.5 + 0.5);
    let direction = normalize(
        view.forward.xyz + view.right.xyz * pixel.screen.x + view.up.xyz * pixel.screen.y
    );

    // Skip to where the ray enters the bounds. A direction of exactly 0 would divide by zero
    let safe = select(direction, vec3f(1e-9), abs(direction) < vec3f(1e-9));
    let a = (view.bounds_min.xyz - view.eye.xyz) / safe;
    let b = (view.bounds_max.xyz - view.eye.xyz) / safe;
    let near = min(a, b);
    let far = max(a, b);
    var t = max(max(near.x, max(near.y, near.z)), 0.0);
    let end = min(far.x, min(far.y, far.z));

    for (var i = 0; i < MAX_STEPS && t < end; i++) {
        let p = view.eye.xyz + direction * t;
        let distance = sdf(p);
        if distance < tolerance(t) {
            let normal = normal_at(p, t);
            // One light from over the left shoulder, and a dim one from the eye
            let light = normalize(
                normalize(view.up.xyz) - normalize(view.right.xyz) * 0.6 - view.forward.xyz
            );
            let key = max(dot(normal, light), 0.0);
            let fill = max(dot(normal, -direction), 0.0);
            return vec4f(vec3f(0.35, 0.5, 0.72) * (0.08 + 0.7 * key + 0.22 * fill), 1.0);
        }
        t += distance;
    }
    return vec4f(background, 1.0);
}
