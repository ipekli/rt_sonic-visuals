// Colours the trail. Empty places stay really black: the projector sends no light there, and its
// frame does not show on the wall.

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var trail: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;

/// Width of the faded edges, in units.
const EDGE: f32 = 90.0;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

/// One triangle that covers the screen.
@vertex
fn cover(@builtin(vertex_index) i: u32) -> Corner {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Corner(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

@fragment
fn colour(corner: Corner) -> @location(0) vec4f {
    let s = textureSampleLevel(trail, linear_sampler, corner.uv, 0.0);
    let p = corner.uv * frame.size.xy;
    let sparkle = frame.music.z;

    // faint dust fades to black; the rest is squeezed under 1
    let density = 1.0 - exp(-2.2 * max(s.x - 0.05, 0.0));
    var c = frame.palette[0].rgb * smoothstep(0.0, 0.35, density);
    c = mix(c, frame.palette[1].rgb, smoothstep(0.2, 0.6, density));
    c = mix(c, frame.palette[2].rgb, smoothstep(0.55, 0.95, density));
    c *= density;

    // where the trail just grew: the edges of what moves
    let growth = clamp(5.0 * (s.x - s.y), 0.0, 1.0);
    c = mix(c, frame.palette[3].rgb * (0.3 + density), 0.75 * growth * smoothstep(0.02, 0.15, density));

    // single particles sparkle with sudden sounds
    c += frame.palette[2].rgb * 0.12 * sparkle * max(s.z - 1.0, 0.0) * smoothstep(0.02, 0.2, density);

    var light = frame.look.x * (1.0 + frame.look.y);
    // a ring passing lights the trail up, toward the colour of its edges
    for (var w = 0; w < 6; w++) {
        let wave = frame.waves[w];
        let crossed = ring(wave, from_centre(wave, p), frame.size.z);
        light += 4.0 * crossed * frame.look.x;
        c = mix(c, frame.palette[3].rgb * density, 0.8 * min(crossed, 1.0));
    }
    // the edges fade out: no line on the wall where the picture ends
    let edge = min(p, frame.size.xy - p) / (EDGE * frame.size.z);
    light *= smoothstep(0.0, 1.0, edge.x) * smoothstep(0.0, 1.0, edge.y);
    // bright places go to white instead of being cut; the brightness then dims them too
    return vec4f(frame.look.z * (1.0 - exp(-1.8 * c * light)), 1.0);
}
