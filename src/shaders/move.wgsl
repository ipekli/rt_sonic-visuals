// Physarum particles (Jones 2010): each one smells the trail ahead, left and right, turns toward
// the strongest and steps forward, then is counted on its pixel.

@group(0) @binding(0) var<uniform> frame: Frame;
/// Position (pixels), heading, speed left from a kick (pixels per step)
@group(0) @binding(1) var<storage, read_write> particles: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(3) var trail: texture_2d<f32>;

const TAU: f32 = 6.2831853;

/// PCG random number generator, one step.
fn next(state: ptr<function, u32>) -> f32 {
    *state = *state * 747796405u + 2891336453u;
    let word = ((*state >> ((*state >> 28u) + 4u)) ^ *state) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967296.0;
}

/// The borders are joined: what leaves on a side comes back on the other.
fn wrap(p: vec2f) -> vec2f {
    let size = frame.size.xy;
    // the division can round up to the size itself
    return min(p - floor(p / size) * size, size - 0.01);
}

fn smell(p: vec2f) -> f32 {
    return textureLoad(trail, vec2i(wrap(p)), 0).x;
}

fn direction(angle: f32) -> vec2f {
    return vec2f(cos(angle), sin(angle));
}

/// Which species rules at `p`, from 0 (a) to 1 (b): slow drifting regions, b gains on the beat.
fn territory(p: vec2f) -> f32 {
    let u = (p - 0.5 * frame.size.xy) / frame.size.y;
    let t = frame.time.y * 0.06 + frame.time.x * 0.02;
    let n = sin(3.1 * u.x + t + 1.7 * sin(2.3 * u.y - 0.8 * t))
        * sin(2.7 * u.y - 1.3 * t + 1.3 * sin(1.9 * u.x + 0.5 * t));
    return smoothstep(-0.35, 0.65, n + 0.45 * frame.music.x);
}

@compute @workgroup_size(256)
fn move_particles(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= frame.ids.x {
        return;
    }
    let size = frame.size.xy;
    let scale = frame.size.z;
    var seed = (i * 1973u) ^ (frame.ids.y * 9277u + 26699u);
    _ = next(&seed);

    if frame.ids.z == 1u {
        let p = vec2f(next(&seed), next(&seed)) * size;
        particles[i] = vec4f(wrap(p), next(&seed) * TAU, 0.0);
        return;
    }

    let particle = particles[i];
    var p = particle.xy;
    var heading = particle.z;
    var kick = particle.w;

    let t = territory(p);
    let extra = mix(frame.a.extra, frame.b.extra, t);
    let here = vec4f(clamp(smell(p) * extra.x, 0.0001, 1.0));
    let rule = mix(frame.a.base, frame.b.base, t)
        + mix(frame.a.gain, frame.b.gain, t) * pow(here, mix(frame.a.power, frame.b.power, t));
    let pulse = frame.music.x;
    let energy = frame.music.y;
    // the beat stretches the network, busy music makes it faster and curlier
    let reach = rule.x * scale * (1.0 + 0.5 * pulse);
    let spread = rule.y;
    let turn = rule.z * (1.0 + 0.4 * energy);
    let stride = rule.w * scale * (0.6 + 0.5 * energy + 0.8 * pulse);

    let ahead = smell(p + reach * direction(heading));
    let left = smell(p + reach * direction(heading - spread));
    let right = smell(p + reach * direction(heading + spread));
    let dice = next(&seed);
    if ahead < left && ahead < right {
        heading += select(-turn, turn, dice < 0.5);
    } else if left > ahead || right > ahead {
        heading += select(-turn, turn, right > left);
    }

    // a beat's ring throws the particles it meets away from its centre, or toward it
    for (var w = 0; w < 6; w++) {
        let wave = frame.waves[w];
        if wave.w == 0.0 {
            continue;
        }
        let d = from_centre(wave, p);
        let push = ring(wave, d, scale);
        if next(&seed) < 0.4 * push {
            heading = atan2(wave.w * d.y, wave.w * d.x) + 0.6 * (next(&seed) - 0.5);
            kick = max(kick, 11.0 * push * scale);
        }
    }

    p += (stride + kick) * direction(heading);
    kick *= 0.9;

    // a hit calls some particles to a spot, from where they fly outward
    for (var b = 0; b < 2; b++) {
        let burst = frame.bursts[b];
        if next(&seed) < burst.w {
            heading = next(&seed) * TAU;
            p = burst.xy + burst.z * sqrt(next(&seed)) * direction(heading);
            kick = (3.0 + 7.0 * next(&seed)) * scale;
        }
    }
    if next(&seed) < extra.y {
        p = vec2f(next(&seed), next(&seed)) * size;
    }

    p = wrap(p);
    // kept small: a heading that only grows would lose its precision over a night
    heading = heading - floor(heading / TAU) * TAU;
    particles[i] = vec4f(p, heading, kick);
    let pixel = vec2u(p);
    atomicAdd(&counts[pixel.y * u32(size.x) + pixel.x], 1u);
}
