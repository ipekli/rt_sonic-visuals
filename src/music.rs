//! What the visuals hear: the readings of `rt_sonic`, and how strong the sound is whatever the
//! input volume.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rt_sonic::{AudioAnalysis, Data};

/// How often the analysis is read. Its spectral flux only lasts 5.8 ms, less than a video frame:
/// read at each frame, most drum hits would be missed.
const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// What happened since the previous video frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    /// Tempo, `None` while searching.
    pub bpm: Option<f32>,
    /// Position in the beat, in `[0, 1)`.
    pub phase: f32,
    /// Beats since the tempo was found.
    pub beats: u64,
    /// Highest spectral flux since the previous reading.
    pub flux: f32,
    /// Times audio was lost.
    pub dropouts: u64,
}

impl Reading {
    /// Takes the latest values of `data`, and keeps the highest flux.
    fn add(&mut self, data: &Data) {
        *self = Self {
            bpm: data.bpm,
            phase: data.phase,
            beats: data.beat_count,
            flux: self.flux.max(data.spectral_flux),
            dropouts: data.dropouts,
        };
    }
}

/// Reads an [`AudioAnalysis`] on a thread of its own, which stops when this is dropped.
pub struct Listener {
    reading: Arc<Mutex<Reading>>,
    tempo: Sender<f32>,
}

impl Listener {
    pub fn new(analysis: AudioAnalysis) -> Self {
        let reading = Arc::new(Mutex::new(Reading::default()));
        let (tempo, tempos) = mpsc::channel();
        let shared = Arc::clone(&reading);
        thread::spawn(move || {
            loop {
                match tempos.recv_timeout(POLL_INTERVAL) {
                    Ok(bpm) => analysis.set_bpm(bpm),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let data = analysis.snapshot();
                shared
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .add(&data);
            }
        });
        Self { reading, tempo }
    }

    /// What happened since the previous call.
    pub fn take(&self) -> Reading {
        let mut reading = self.reading.lock().unwrap_or_else(PoisonError::into_inner);
        let taken = *reading;
        reading.flux = 0.0;
        taken
    }

    /// Corrects the tempo.
    pub fn set_tempo(&self, bpm: f32) {
        // the thread only ends with this sender
        let _ = self.tempo.send(bpm);
    }
}

/// Seconds the automatic gain remembers a loud sound.
const GAIN_TIME: f32 = 20.0;
/// Seconds over which a sudden sound has to stand out from the others.
const MEAN_TIME: f32 = 1.0;
/// Seconds a sound counts in the energy: about a beat, so that drums add up to a steady value.
const RECENT_TIME: f32 = 0.5;
/// Seconds the energy takes to follow the music up, and down.
const ENERGY_TIME: (f32, f32) = (0.25, 1.0);
/// Seconds a hit takes to fade.
const HIT_TIME: f32 = 0.15;
/// A hit has a flux this many times over the average...
const HIT_RATIO: f32 = 2.5;
/// ...and at least this share of the loudest recent one.
const HIT_SHARE: f32 = 0.2;

/// Turns the spectral flux, whose size depends on the input volume, into values from 0 to 1.
pub struct Dynamics {
    /// Flux under which the gain stops rising: hiss stays low.
    min_peak: f32,
    peak: f32,
    mean: f32,
    /// Loudest recent sound, fading.
    recent: f32,
    /// How busy the music is: high with drums, low in a breakdown, 0 in silence.
    pub energy: f32,
    /// 1 on a loud sudden sound, then fading.
    pub hit: f32,
    /// Whether a hit just started.
    pub struck: bool,
}

/// Share of the way a value goes in `dt` seconds toward its target, with time constant `time`.
pub(crate) fn approach(dt: f32, time: f32) -> f32 {
    1.0 - (-dt / time).exp()
}

impl Dynamics {
    pub fn new(min_peak: f32) -> Self {
        Self {
            min_peak,
            peak: 0.0,
            mean: 0.0,
            recent: 0.0,
            energy: 0.0,
            hit: 0.0,
            struck: false,
        }
    }

    /// Takes the highest `flux` of the last `dt` seconds.
    pub fn update(&mut self, flux: f32, dt: f32) {
        self.peak = (self.peak * (1.0 - approach(dt, GAIN_TIME))).max(flux);
        let level = flux / self.peak.max(self.min_peak);

        let faded = self.hit * (1.0 - approach(dt, HIT_TIME));
        let hit = flux > HIT_RATIO * self.mean && level > HIT_SHARE;
        // a loud hit can rise over two frames: it only starts once
        self.struck = hit && level > faded + 0.15 && !self.struck;
        self.hit = if hit { faded.max(level) } else { faded };
        self.mean += approach(dt, MEAN_TIME) * (flux - self.mean);

        // drums are short peaks far over the rest: the square root brings the rest closer
        let faded = self.recent * (1.0 - approach(dt, RECENT_TIME));
        self.recent = faded.max(level.sqrt());
        let time = if self.recent > self.energy {
            ENERGY_TIME.0
        } else {
            ENERGY_TIME.1
        };
        self.energy += approach(dt, time) * (self.recent - self.energy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// Feeds a drum hit of `flux` every 30 frames over a quiet background; returns the hits
    /// started and the energy at the end.
    fn drums(dynamics: &mut Dynamics, flux: f32, frames: usize) -> (usize, f32) {
        let mut started = 0;
        for i in 0..frames {
            let flux = match i % 30 {
                0 => 0.6 * flux,
                1 => flux,
                _ => 0.02 * flux,
            };
            dynamics.update(flux, DT);
            started += usize::from(dynamics.struck);
        }
        (started, dynamics.energy)
    }

    #[test]
    fn each_drum_hit_starts_once_at_any_volume() {
        for flux in [5.0, 100.0] {
            let (started, energy) = drums(&mut Dynamics::new(1.5), flux, 600);
            assert_eq!(started, 20, "flux {flux}");
            assert!(
                (0.6..0.95).contains(&energy),
                "flux {flux}: energy {energy}"
            );
        }
    }

    #[test]
    fn energy_falls_in_a_breakdown_and_hiss_is_calm() {
        let mut dynamics = Dynamics::new(1.5);
        let (_, loud) = drums(&mut dynamics, 60.0, 1200);
        for _ in 0..300 {
            dynamics.update(0.1, DT);
        }
        assert!(
            dynamics.energy < 0.4 * loud,
            "{} after {loud}",
            dynamics.energy
        );

        let mut dynamics = Dynamics::new(1.5);
        let mut started = 0;
        for _ in 0..600 {
            dynamics.update(0.0, DT);
            started += usize::from(dynamics.struck);
        }
        assert_eq!((started, dynamics.energy), (0, 0.0));
    }

    #[test]
    fn a_reading_keeps_the_highest_flux() {
        let mut reading = Reading::default();
        for (spectral_flux, beat_count) in [(1.0, 3), (9.0, 4), (2.0, 4)] {
            // `Data` is non exhaustive: no struct literal outside rt_sonic
            let mut data = Data::default();
            data.spectral_flux = spectral_flux;
            data.beat_count = beat_count;
            reading.add(&data);
        }
        assert_eq!((reading.flux, reading.beats), (9.0, 4));
    }
}
