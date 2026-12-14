//! Invented readings, to try the visuals without music.

use crate::music::Reading;

/// Tempo of the invented track.
pub const BPM: f32 = 124.0;
/// Flux under which [`Dynamics`](crate::music::Dynamics) takes the invented track for silence.
pub const MIN_PEAK: f32 = 1.5;

/// The reading `t` seconds into a house track: kicks on the beats, hats between them, and a
/// breakdown without kicks on the last 8 beats of every 64.
pub fn reading(t: f32, dt: f32) -> Reading {
    let position = t * BPM / 60.0;
    let frame = dt * BPM / 60.0;
    // whether the last frame went over this point of the beat
    let crossed = |point: f32| (position - point).rem_euclid(1.0) < frame;
    let breakdown = position as u64 % 64 >= 56;
    let flux = if crossed(0.0) && !breakdown {
        60.0
    } else if crossed(0.5) && !breakdown {
        14.0
    } else {
        0.8
    };
    Reading {
        bpm: Some(BPM),
        phase: position.fract(),
        beats: position as u64,
        flux,
        dropouts: 0,
    }
}
