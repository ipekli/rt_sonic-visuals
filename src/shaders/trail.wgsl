// The trail left by the particles: it spreads to the next pixels, fades, and grows where particles
// were counted.

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read_write> counts: array<atomic<u32>>;
/// x: trail, y: the same some time ago, z: particles of this step (square root)
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var new_trail: texture_storage_2d<rgba16float, write>;

/// Trail one particle leaves on an empty pixel.
const DEPOSIT: f32 = 0.04;
/// Share of the trail left after a step.
const DECAY: f32 = 0.75;
/// Share of the gap to the trail that the delayed trail closes at each step.
const FOLLOW: f32 = 0.06;
/// Particles counted at most on a pixel.
const MAX_COUNT: u32 = 100u;

@compute @workgroup_size(8, 8)
fn update_trail(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2i(frame.size.xy);
    let pixel = vec2i(id.xy);
    if pixel.x >= size.x || pixel.y >= size.y {
        return;
    }

    // blur over 3x3 pixels, across the joined borders
    var blurred = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            blurred += weight * textureLoad(old, (pixel + vec2i(x, y) + size) % size, 0).x;
        }
    }

    let count = atomicExchange(&counts[pixel.y * size.x + pixel.x], 0u);
    // the square root keeps crowded pixels from outshining everything
    let crowd = frame.size.w * sqrt(f32(min(count, MAX_COUNT)));
    let trail = DECAY * blurred + DEPOSIT * crowd;
    let delayed = textureLoad(old, pixel, 0).y;
    textureStore(new_trail, pixel, vec4f(trail, mix(delayed, trail, FOLLOW), crowd, 0.0));
}
