//! The looks the show goes through.

/// How particles behave: `Species` of common.wgsl, where the numbers are explained.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Species {
    pub base: [f32; 4],
    pub gain: [f32; 4],
    pub power: [f32; 4],
    pub extra: [f32; 4],
}

/// Two species that share the wall, and their colours (linear RGB, the last number is not used).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub name: &'static str,
    pub a: Species,
    pub b: Species,
    pub palette: [[f32; 4]; 4],
}

impl Species {
    const fn new(
        base: [f32; 4],
        gain: [f32; 4],
        power: [f32; 4],
        smell: f32,
        respawn: f32,
    ) -> Self {
        Self {
            base,
            gain,
            power,
            extra: [smell, respawn, 0.0, 0.0],
        }
    }
}

// The species were found by drawing random numbers and keeping the ones that look good
// from afar. Any small change can give something quite different.

const NEURONS: Species = Species::new(
    [15.33, 0.20, 0.33, 1.13],
    [32.26, -0.43, -0.13, 0.89],
    [1.18, 1.74, 0.94, 2.02],
    1.17,
    0.0004,
);
const NERVES: Species = Species::new(
    [9.31, 0.42, 0.36, 0.88],
    [29.74, -0.19, 0.85, 2.65],
    [0.82, 0.94, 1.19, 0.76],
    0.99,
    0.0004,
);
const LABYRINTH: Species = Species::new(
    [23.93, 1.45, 0.79, 0.70],
    [31.34, 0.74, -0.12, -0.11],
    [0.88, 1.42, 0.69, 3.17],
    1.15,
    0.0004,
);
const CORAL: Species = Species::new(
    [28.99, 1.21, 1.10, 0.52],
    [19.96, 0.73, -0.14, 1.84],
    [0.65, 3.76, 0.97, 3.69],
    1.32,
    0.0004,
);
const HEXAGONS: Species = Species::new(
    [34.31, 1.12, 0.26, 2.15],
    [-8.34, 0.54, 0.36, -0.51],
    [1.53, 3.39, 2.89, 2.92],
    0.42,
    0.0004,
);
const HONEYCOMB: Species = Species::new(
    [36.33, 0.89, 0.57, 1.55],
    [33.88, 0.76, -0.16, 2.01],
    [2.00, 3.71, 1.02, 0.84],
    0.66,
    0.0004,
);
const JELLYFISH: Species = Species::new(
    [25.22, 1.92, 0.09, 0.37],
    [-9.52, 0.42, -0.16, 0.65],
    [1.08, 2.07, 2.30, 0.76],
    0.31,
    0.0004,
);
const WORMS: Species = Species::new(
    [7.39, 1.85, 0.45, 0.97],
    [17.10, 0.57, -0.32, -0.18],
    [2.53, 3.74, 2.67, 2.28],
    0.79,
    0.0004,
);
const THREADS: Species = Species::new(
    [31.61, 0.21, 0.15, 0.67],
    [-24.37, 0.53, 0.19, 0.07],
    [1.13, 1.10, 0.86, 1.60],
    0.80,
    0.0004,
);
const VEINS: Species = Species::new(
    [31.86, 0.36, 0.66, 1.53],
    [-13.98, 0.06, 0.56, 2.41],
    [2.11, 0.50, 0.75, 2.10],
    2.39,
    0.0004,
);
const FISH: Species = Species::new(
    [9.54, 1.84, 1.28, 1.57],
    [-3.42, 0.73, 0.17, 1.95],
    [0.63, 1.11, 1.14, 2.62],
    0.69,
    0.0004,
);
const BUBBLES: Species = Species::new(
    [34.96, 0.49, 0.23, 0.42],
    [31.51, -0.58, 0.38, 1.14],
    [1.01, 2.07, 0.86, 1.40],
    0.63,
    0.0004,
);

pub const SCENES: &[Scene] = &[
    Scene {
        name: "neurons",
        a: NEURONS,
        b: NERVES,
        palette: [
            [0.007, 0.030, 0.578, 1.0],
            [0.028, 0.456, 1.000, 1.0],
            [0.888, 0.982, 1.000, 1.0],
            [1.000, 0.027, 0.246, 1.0],
        ],
    },
    Scene {
        name: "labyrinth",
        a: LABYRINTH,
        b: CORAL,
        palette: [
            [0.352, 0.006, 0.002, 1.0],
            [1.000, 0.144, 0.007, 1.0],
            [1.000, 0.871, 0.527, 1.0],
            [1.000, 0.023, 0.102, 1.0],
        ],
    },
    Scene {
        name: "honeycomb",
        a: HEXAGONS,
        b: HONEYCOMB,
        palette: [
            [0.000, 0.138, 0.107, 1.0],
            [0.014, 0.745, 0.352, 1.0],
            [0.871, 1.000, 0.905, 1.0],
            [1.000, 0.434, 0.014, 1.0],
        ],
    },
    Scene {
        name: "jellyfish",
        a: JELLYFISH,
        b: WORMS,
        palette: [
            [0.102, 0.007, 0.456, 1.0],
            [0.871, 0.068, 0.578, 1.0],
            [1.000, 0.871, 0.956, 1.0],
            [0.021, 0.687, 1.000, 1.0],
        ],
    },
    Scene {
        name: "threads",
        a: THREADS,
        b: VEINS,
        palette: [
            [0.254, 0.068, 0.002, 1.0],
            [1.000, 0.479, 0.040, 1.0],
            [1.000, 0.965, 0.807, 1.0],
            [0.042, 0.202, 1.000, 1.0],
        ],
    },
    Scene {
        name: "swarm",
        a: FISH,
        b: BUBBLES,
        palette: [
            [0.023, 0.058, 0.138, 1.0],
            [0.392, 0.658, 0.871, 1.0],
            [1.000, 1.000, 1.000, 1.0],
            [1.000, 0.034, 0.009, 1.0],
        ],
    },
];
