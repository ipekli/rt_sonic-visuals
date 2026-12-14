//! Projects the visuals fullscreen, following an audio input. `--help` lists the options and keys.

use std::error::Error;
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use visuals::demo;
use visuals::gpu::{self, Simulation};
use visuals::music::{Listener, Reading};
use visuals::show::Show;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

const HELP: &str = "\
Usage: visuals [options]

  --device <n>      audio input, as numbered in the list (asked if not given)
  --kick            follow the kick only (20-150 Hz): best for house and techno
  --demo            invented music, no audio input
  --monitor <n>     screen to use (default: the second one if there is one)
  --windowed        in a window
  --particles <m>   millions of particles (default 2): fewer if it is not smooth

Keys
  Space, Right / Left   next / previous scene
  A                     automatic scene changes on / off
  B                     blackout on / off
  Up / Down             react more / less
  + / -                 brighter / darker
  T                     tap the tempo (4 times or more)
  H / D                 halve / double the tempo
  S                     scatter the particles
  F                     fullscreen on / off
  Esc                   quit";

/// Simulation steps per second, whatever the refresh rate of the screen.
const STEP: f32 = 1.0 / 60.0;
/// Spectral flux under which the input counts as silence: over the whole band, and for the kick.
const MIN_PEAK: f32 = 1.5;
const MIN_PEAK_KICK: f32 = 0.1;
/// Longest pause between two taps of the tempo.
const TAP_PAUSE: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Options {
    device: Option<u32>,
    kick: bool,
    demo: bool,
    monitor: Option<usize>,
    windowed: bool,
    particles: Option<f32>,
}

impl Options {
    /// Reads the command line; `None` if it asks for help.
    fn read() -> Result<Option<Self>, Box<dyn Error>> {
        let mut options = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--device" => options.device = Some(value()?.parse()?),
                "--kick" => options.kick = true,
                "--demo" => options.demo = true,
                "--monitor" => options.monitor = Some(value()?.parse()?),
                "--windowed" => options.windowed = true,
                "--particles" => options.particles = Some(value()?.parse()?),
                "--help" | "-h" => return Ok(None),
                _ => return Err(format!("unknown option {arg}, see --help").into()),
            }
        }
        Ok(Some(options))
    }
}

enum Sound {
    Live(Listener),
    Demo(Instant),
}

/// The window and what draws in it.
struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    simulation: Simulation,
    particles: u32,
}

/// Size of the simulation for a window: 1080 lines, stretched by the screen if it has more.
fn simulation_size(config: &wgpu::SurfaceConfiguration) -> (u32, u32) {
    (1080 * config.width / config.height, 1080)
}

impl Screen {
    fn open(window: Window, particles: u32) -> Result<Self, Box<dyn Error>> {
        let window = Arc::new(window);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(Arc::clone(&window))?;
        let (adapter, device, queue) = gpu::open(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw on this screen")?;
        // the shaders give linear light
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|format| format.has_srgb_suffix())
            .ok_or("this screen has no sRGB format")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let simulation =
            Simulation::new(&device, config.format, simulation_size(&config), particles);
        Ok(Self {
            window,
            surface,
            config,
            device,
            queue,
            simulation,
            particles,
        })
    }

    fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let before = simulation_size(&self.config);
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&self.device, &self.config);
        let size = simulation_size(&self.config);
        if size != before {
            self.simulation =
                Simulation::new(&self.device, self.config.format, size, self.particles);
        }
    }

    fn draw(&mut self, frame: gpu::Frame, advance: bool) {
        use wgpu::CurrentSurfaceTexture::{Lost, Outdated, Suboptimal, Success};
        match self.surface.get_current_texture() {
            Success(texture) | Suboptimal(texture) => {
                let view = texture.texture.create_view(&Default::default());
                self.simulation
                    .draw(&self.device, &self.queue, &view, frame, advance);
                self.window.pre_present_notify();
                self.queue.present(texture);
            }
            Outdated | Lost => self.surface.configure(&self.device, &self.config),
            // hidden or busy: no picture to wait for, so pause instead of spinning
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

struct App {
    options: Options,
    sound: Sound,
    show: Show,
    screen: Option<Screen>,
    /// What stopped the app.
    failure: Option<Box<dyn Error>>,
    last_frame: Instant,
    /// Time not simulated yet, in seconds.
    pending: f32,
    reading: Reading,
    taps: Vec<Instant>,
    last_status: Instant,
    frames: u32,
}

impl App {
    /// The screen asked for, else the second one: the projector.
    fn monitor(&self, event_loop: &ActiveEventLoop) -> Option<MonitorHandle> {
        let monitors: Vec<_> = event_loop.available_monitors().collect();
        for (i, monitor) in monitors.iter().enumerate() {
            let size = monitor.size();
            println!(
                "[SCREEN {i}] {} {}x{}",
                monitor.name().unwrap_or_default(),
                size.width,
                size.height
            );
        }
        let primary = event_loop.primary_monitor();
        match self.options.monitor {
            Some(n) => monitors.get(n).cloned(),
            None => monitors.into_iter().find(|m| Some(m) != primary.as_ref()),
        }
        .or(primary)
    }

    fn set_tempo(&self, bpm: f32) {
        if let Sound::Live(listener) = &self.sound {
            listener.set_tempo(bpm);
        }
    }

    /// Takes a tap of the tempo, and sets it from the fourth on.
    fn tap(&mut self) {
        let now = Instant::now();
        if self.taps.last().is_some_and(|last| now - *last > TAP_PAUSE) {
            self.taps.clear();
        }
        self.taps.push(now);
        let gaps = self.taps.len() - 1;
        if gaps >= 3 {
            self.set_tempo(60.0 * gaps as f32 / (now - self.taps[0]).as_secs_f32());
        }
    }

    fn press(&mut self, event_loop: &ActiveEventLoop, key: &Key) {
        match key.as_ref() {
            Key::Named(NamedKey::Escape) => event_loop.exit(),
            Key::Named(NamedKey::Space | NamedKey::ArrowRight) => self.show.change_scene(1),
            Key::Named(NamedKey::ArrowLeft) => self.show.change_scene(-1),
            Key::Named(NamedKey::ArrowUp) => self.show.change_intensity(0.1),
            Key::Named(NamedKey::ArrowDown) => self.show.change_intensity(-0.1),
            Key::Character(c) => match c.to_lowercase().as_str() {
                "a" => self.show.auto = !self.show.auto,
                "b" => self.show.blackout = !self.show.blackout,
                "+" | "=" => self.show.change_brightness(0.05),
                "-" => self.show.change_brightness(-0.05),
                "t" => self.tap(),
                "h" => self
                    .reading
                    .bpm
                    .into_iter()
                    .for_each(|b| self.set_tempo(0.5 * b)),
                "d" => self
                    .reading
                    .bpm
                    .into_iter()
                    .for_each(|b| self.set_tempo(2.0 * b)),
                "s" => self.screen.iter_mut().for_each(|s| s.simulation.scatter()),
                "f" => {
                    if let Some(screen) = &self.screen {
                        let fullscreen = match screen.window.fullscreen() {
                            Some(_) => None,
                            None => Some(Fullscreen::Borderless(None)),
                        };
                        screen.window.set_cursor_visible(fullscreen.is_none());
                        screen.window.set_fullscreen(fullscreen);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn draw(&mut self) {
        let now = Instant::now();
        // after a pause (window hidden), go on from there instead of catching up
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.reading = match &self.sound {
            Sound::Live(listener) => listener.take(),
            Sound::Demo(start) => demo::reading((now - *start).as_secs_f32(), dt),
        };
        let frame = self.show.update(&self.reading, dt);

        // one step per frame on a 60 Hz screen, one every other frame at 120 Hz
        self.pending += dt;
        let advance = self.pending > 0.9 * STEP;
        if advance {
            self.pending = (self.pending - STEP).clamp(-0.1 * STEP, STEP);
        }
        if let Some(screen) = &mut self.screen {
            screen.draw(frame, advance);
            screen.window.request_redraw();
        }
        self.frames += 1;
        self.print_status(now);
    }

    fn print_status(&mut self, now: Instant) {
        let elapsed = (now - self.last_status).as_secs_f32();
        if elapsed < 0.5 {
            return;
        }
        let tempo = match self.reading.bpm {
            Some(bpm) => format!("{bpm:.1} BPM"),
            None => "searching tempo".to_string(),
        };
        let bar = "#".repeat((self.show.energy() * 10.0).round() as usize);
        let line = format!(
            "{tempo} | sound [{bar:<10}] | {}{}{} | reaction {:.0} % | light {:.0} % | {:.0} fps | {} dropouts",
            self.show.scene(),
            if self.show.auto { "" } else { " (held)" },
            if self.show.blackout { " BLACKOUT" } else { "" },
            self.show.intensity() * 100.0,
            self.show.brightness() * 100.0,
            self.frames as f32 / elapsed,
            self.reading.dropouts,
        );
        print!("\r{line:<125}");
        // only the status line: nothing to do if the terminal is gone
        let _ = std::io::stdout().flush();
        self.last_status = now;
        self.frames = 0;
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let mut attributes = Window::default_attributes()
            .with_title("visuals")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        if !self.options.windowed {
            let monitor = self.monitor(event_loop);
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(monitor)));
        }
        let particles = (self.options.particles.unwrap_or(2.0) * 1e6) as u32;
        let screen = event_loop
            .create_window(attributes)
            .map_err(Into::into)
            .and_then(|window| Screen::open(window, particles));
        match screen {
            Ok(screen) => {
                screen.window.set_cursor_visible(self.options.windowed);
                self.show.set_aspect(screen.aspect());
                screen.window.request_redraw();
                self.screen = Some(screen);
                self.last_frame = Instant::now();
            }
            Err(error) => {
                self.failure = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(screen) = &mut self.screen {
                    screen.resize(size.width, size.height);
                    self.show.set_aspect(screen.aspect());
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => self.press(event_loop, &logical_key),
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }
}

/// Keeps the Mac and its screens awake until this program ends.
#[cfg(target_os = "macos")]
fn stay_awake() {
    let pid = std::process::id().to_string();
    if let Err(error) = std::process::Command::new("caffeinate")
        .args(["-d", "-w", &pid])
        .spawn()
    {
        eprintln!("the screen may go to sleep: {error}");
    }
}

#[cfg(not(target_os = "macos"))]
fn stay_awake() {}

fn main() -> Result<(), Box<dyn Error>> {
    let Some(options) = Options::read()? else {
        println!("{HELP}");
        return Ok(());
    };
    let (sound, min_peak) = if options.demo {
        (Sound::Demo(Instant::now()), demo::MIN_PEAK)
    } else {
        let config = rt_sonic::Config::default();
        let (config, min_peak) = if options.kick {
            let config = config.with_spectral_flux_frequency_range(20.0, 150.0);
            (config, MIN_PEAK_KICK)
        } else {
            (config, MIN_PEAK)
        };
        let analysis = rt_sonic::init(config, options.device)?;
        (Sound::Live(Listener::new(analysis)), min_peak)
    };
    stay_awake();

    let now = Instant::now();
    let mut app = App {
        options,
        sound,
        show: Show::new(16.0 / 9.0, min_peak),
        screen: None,
        failure: None,
        last_frame: now,
        pending: 0.0,
        reading: Reading::default(),
        taps: Vec::new(),
        last_status: now,
        frames: 0,
    };
    EventLoop::new()?.run_app(&mut app)?;
    println!();
    app.failure.map_or(Ok(()), Err)
}
