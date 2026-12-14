//! Decides what the wall shows: turns the readings of the music into the numbers the shaders use.

use crate::gpu::Frame;
use crate::music::{Dynamics, Reading, approach};
use crate::scenes::{SCENES, Scene, Species};

/// Beats between two scenes.
const SCENE_BEATS: u64 = 32;
/// Seconds between two scenes while no tempo is known.
const SCENE_TIME: f32 = 16.0;
/// Seconds (time constant) a scene takes to become the next.
const MIX_TIME: f32 = 1.2;
/// Seconds (time constant) the blackout takes.
const FADE_TIME: f32 = 0.15;
/// Light of the picture at the start, out of 1. A quarter of the light looks about half as bright.
const BRIGHTNESS: f32 = 0.25;
/// Video frames a hit keeps calling particles.
const BURST_FRAMES: u32 = 2;

/// Ring that expands from a beat. Positions are in units: 1 is a 1080th of the height.
#[derive(Clone, Copy, Default)]
struct Wave {
    centre: [f32; 2],
    radius: f32,
    /// Negative for a ring that pulls the particles in.
    strength: f32,
}

#[derive(Clone, Copy, Default)]
struct Burst {
    centre: [f32; 2],
    frames: u32,
}

pub struct Show {
    dynamics: Dynamics,
    /// Width of the wall, in units; its height is 1080.
    width: f32,
    scene: usize,
    /// What is shown: goes smoothly toward the scene.
    look: Scene,
    /// Change the scene every `SCENE_BEATS`.
    pub auto: bool,
    pub blackout: bool,
    light: f32,
    /// How much the visuals react, 1 is normal.
    intensity: f32,
    /// Light of the whole picture, 1 is all the projector can give.
    brightness: f32,
    time: f32,
    beats: u64,
    /// Beats and seconds since the scene changed.
    scene_beats: u64,
    scene_time: f32,
    waves: [Wave; 6],
    bursts: [Burst; 2],
    /// Rings and bursts made so far.
    rings: u32,
    hits: u32,
}

impl Show {
    /// Starts with the first scene on a wall `aspect` times wider than high. `min_peak` is the
    /// spectral flux under which the input counts as silence.
    pub fn new(aspect: f32, min_peak: f32) -> Self {
        Self {
            dynamics: Dynamics::new(min_peak),
            width: 1080.0 * aspect,
            scene: 0,
            look: SCENES[0],
            auto: true,
            blackout: false,
            light: 0.0,
            intensity: 1.0,
            brightness: BRIGHTNESS,
            time: 0.0,
            beats: 0,
            scene_beats: 0,
            scene_time: 0.0,
            waves: Default::default(),
            bursts: Default::default(),
            rings: 0,
            hits: 0,
        }
    }

    pub fn set_aspect(&mut self, aspect: f32) {
        self.width = 1080.0 * aspect;
    }

    pub fn scene(&self) -> &'static str {
        SCENES[self.scene].name
    }

    pub fn intensity(&self) -> f32 {
        self.intensity
    }

    pub fn change_intensity(&mut self, by: f32) {
        self.intensity = (self.intensity + by).clamp(0.0, 2.0);
    }

    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    pub fn change_brightness(&mut self, by: f32) {
        self.brightness = (self.brightness + by).clamp(0.05, 1.0);
    }

    pub fn energy(&self) -> f32 {
        self.dynamics.energy
    }

    /// Goes `by` scenes further, or back.
    pub fn change_scene(&mut self, by: isize) {
        self.scene = (self.scene as isize + by).rem_euclid(SCENES.len() as isize) as usize;
        self.scene_beats = 0;
        self.scene_time = 0.0;
    }

    /// Numbers for the next video frame, `dt` seconds after the previous one.
    pub fn update(&mut self, reading: &Reading, dt: f32) -> Frame {
        self.time += dt;
        self.dynamics.update(reading.flux, dt);
        let energy = self.dynamics.energy;

        let new_beats = match reading.bpm {
            Some(_) => reading.beats.saturating_sub(self.beats),
            None => 0,
        };
        self.beats = reading.beats;
        self.scene_beats += new_beats;
        self.scene_time += dt;
        let scene_over = match reading.bpm {
            Some(_) => self.scene_beats >= SCENE_BEATS,
            None => self.scene_time >= SCENE_TIME,
        };
        if self.auto && scene_over {
            self.change_scene(1);
        }
        self.look = mix_scenes(&self.look, &SCENES[self.scene], approach(dt, MIX_TIME));

        // without a tempo, the hits are the beats
        let beat = new_beats > 0 || (reading.bpm.is_none() && self.dynamics.struck);
        let seconds_per_beat = 60.0 / reading.bpm.unwrap_or(120.0);
        self.move_waves(beat, energy, dt / seconds_per_beat);
        self.call_bursts(energy);

        // the clock runs on in silence and breakdowns: the pulse must follow the sound too
        let pulse = match reading.bpm {
            Some(_) => (-4.0 * reading.phase).exp() * energy.sqrt(),
            None => self.dynamics.hit,
        };
        let light = if self.blackout { 0.0 } else { 1.0 };
        self.light += approach(dt, FADE_TIME) * (light - self.light);

        let react = self.intensity;
        Frame {
            time: [
                self.time,
                reading.beats as f32 + reading.phase,
                reading.phase * seconds_per_beat,
                0.0,
            ],
            music: [
                pulse * react,
                energy * react,
                self.dynamics.hit * react,
                0.0,
            ],
            look: [
                self.light * (0.4 + 0.4 * energy),
                0.9 * pulse * react,
                self.brightness,
                0.0,
            ],
            a: self.look.a,
            b: self.look.b,
            waves: self
                .waves
                .map(|w| [w.centre[0], w.centre[1], w.radius, w.strength * react]),
            bursts: self.bursts.map(|b| {
                let chance = if b.frames > 0 { 0.006 * react } else { 0.0 };
                [b.centre[0], b.centre[1], 45.0, chance]
            }),
            palette: self.look.palette,
            ..Frame::default()
        }
    }

    /// Expands the rings, `beats` further, and starts one on a beat.
    fn move_waves(&mut self, beat: bool, energy: f32, beats: f32) {
        for wave in &mut self.waves {
            wave.radius += 900.0 * beats;
            wave.strength *= (-1.1 * beats).exp();
            if wave.strength.abs() < 0.02 {
                wave.strength = 0.0;
            }
        }
        if !beat || energy < 0.05 {
            return;
        }
        // one beat in four opens a strong ring from the middle, the others from around it
        let strong = self.rings.is_multiple_of(4);
        let centre = if strong {
            [0.5 * self.width, 540.0]
        } else {
            self.spot(self.rings)
        };
        let oldest = self
            .waves
            .iter_mut()
            .min_by(|a, b| a.strength.abs().total_cmp(&b.strength.abs()))
            .expect("there are waves");
        // half of the rings pull, the strong ones in turn: if all pushed, the particles would pile up
        // along the borders after some minutes
        let pulls = (self.rings / 4 + self.rings) % 2 == 1;
        let size = if strong { 1.0 } else { 0.5 } * energy;
        *oldest = Wave {
            centre,
            radius: 0.0,
            strength: if pulls { -size } else { size },
        };
        self.rings += 1;
    }

    fn call_bursts(&mut self, energy: f32) {
        for burst in &mut self.bursts {
            burst.frames = burst.frames.saturating_sub(1);
        }
        if self.dynamics.struck && energy > 0.05 {
            self.hits += 1;
            // away from the rings, which take the same places
            let centre = self.spot(self.hits + 5);
            self.bursts[self.hits as usize % 2] = Burst {
                centre,
                frames: BURST_FRAMES,
            };
        }
    }

    /// The `n`-th of a series of places away from the borders. The golden ratio spreads them.
    fn spot(&self, n: u32) -> [f32; 2] {
        let n = (n % 1000) as f32;
        let x = (n * 0.618_034 + 0.31).fract();
        let y = (n * 0.754_878 + 0.17).fract();
        [self.width * (0.15 + 0.7 * x), 1080.0 * (0.2 + 0.6 * y)]
    }
}

fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

fn mix_species(a: &Species, b: &Species, t: f32) -> Species {
    Species {
        base: mix(a.base, b.base, t),
        gain: mix(a.gain, b.gain, t),
        power: mix(a.power, b.power, t),
        extra: mix(a.extra, b.extra, t),
    }
}

fn mix_scenes(a: &Scene, b: &Scene, t: f32) -> Scene {
    Scene {
        name: b.name,
        a: mix_species(&a.a, &b.a, t),
        b: mix_species(&a.b, &b.b, t),
        palette: std::array::from_fn(|i| mix(a.palette[i], b.palette[i], t)),
    }
}
