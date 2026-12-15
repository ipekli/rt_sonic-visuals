# visuals

Physarum visuals that follow the music, fullscreen on a projector. Two million particles behave
like a slime mould ([Jones 2010](https://uwe-repository.worktribe.com/output/980579/characteristics-of-pattern-formation-and-evolution-in-approximations-of-physarum-transport-networks),
[explained by Etienne Jacob](https://bleuje.com/physarum-explanation/)). They follow the tempo,
phase, beat count and spectral flux of `rt_sonic`, which is used as it is.

It uses [rt_sonic](https://crates.io/crates/rt_sonic) from crates.io:

```sh
git clone git@github.com:ipekli/rt_sonic-visuals.git
cd rt_sonic-visuals
```

```sh
cargo run --release              # lists the audio inputs and asks for one
cargo run --release -- --kick    # follows the kick only: best for house and techno
cargo run --release -- --demo    # no audio input
```

The picture goes to the second screen if there is one. `--help` lists the options. The terminal
shows the tempo, the sound level, the scene and the frame rate.

| Key | |
|---|---|
| Space, Right / Left | next / previous scene |
| A | automatic scene changes (every 32 beats) on / off |
| B | blackout |
| Up / Down | react more / less |
| + / - | brighter / darker (starts at 25 %) |
| T | tap the tempo, 4 times or more |
| H / D | halve / double the tempo |
| S | scatter the particles |
| F | fullscreen on / off |
| Esc | quit |

On macOS, the terminal needs access to the microphone (System Settings, Privacy & Security), for any
audio input. On Linux, building needs the ALSA headers and pkg-config (`libasound2-dev` and
`pkg-config` on Debian and Ubuntu).

## What follows what

- **Beat**: a ring pushes the particles away or pulls them in, the network stretches and lights up. One ring in four
  is strong and starts from the middle.
- **Sudden sounds** (spectral flux): particles burst out of a spot.
- **How busy the music is** (spectral flux): speed and brightness. A breakdown is calm.
- **32 beats**: next scene.

## Code

- `src/music.rs`: reads `rt_sonic`, and turns the spectral flux into values from 0 to 1.
- `src/show.rs`: decides what the wall shows.
- `src/scenes.rs`: the species of particles and the colours.
- `src/gpu.rs`, `src/shaders/`: the simulation.
- `examples/offline.rs`: renders the demo to a video.
