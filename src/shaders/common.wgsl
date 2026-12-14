// Shared by all the shaders: what changes at each video frame (`Frame` in gpu.rs).

/// How particles behave. Each of the four numbers of a particle (x: sensor distance in pixels,
/// y: sensor angle, z: turn angle, w: step in pixels) is base + gain * trail^power, with the trail
/// where the particle is: crowded places behave differently from empty ones.
struct Species {
    base: vec4f,
    gain: vec4f,
    power: vec4f,
    /// x: factor from the trail to the 0-1 value used above, y: chance to respawn at each step
    extra: vec4f,
}

struct Frame {
    /// Width and height of the simulation in pixels, pixels per unit (1 at 1080 lines), weight of a
    /// particle (1 at the density the species were tuned for)
    size: vec4f,
    /// Seconds, beats (with the position in the current one), seconds since the last beat
    time: vec4f,
    /// Pulse (1 on the beat, then falling), energy (how busy the music is), sparkle (1 on a sudden
    /// sound, then falling), already scaled by the intensity
    music: vec4f,
    /// Light of the trail, beat flash, brightness of the whole picture
    look: vec4f,
    /// Particles, simulation step, 1 to scatter the particles again
    ids: vec4u,
    a: Species,
    b: Species,
    /// Rings that expand from a beat: centre, radius (pixels), strength, negative for a ring that
    /// pulls the particles in instead of pushing them away
    waves: array<vec4f, 6>,
    /// Spots where particles jump on a hit: centre, radius (pixels), chance to jump
    bursts: array<vec4f, 2>,
    /// Colours from the faintest trail to the densest, then the one of growing trails
    palette: array<vec4f, 4>,
}

/// Width of a wave's ring, in units.
const WAVE_WIDTH: f32 = 70.0;

/// Way from the centre of wave `w` to `p`, the shortest one across the joined borders.
fn from_centre(w: vec4f, p: vec2f) -> vec2f {
    let d = p - w.xy;
    return d - round(d / frame.size.xy) * frame.size.xy;
}

/// How much the ring of wave `w` covers the point `d` away from its centre.
fn ring(w: vec4f, d: vec2f, scale: f32) -> f32 {
    let x = (length(d) - w.z) / (WAVE_WIDTH * scale);
    return abs(w.w) * exp(-x * x);
}
