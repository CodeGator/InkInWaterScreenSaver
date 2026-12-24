//! Decides where and when ink enters the water.

use crate::options::Options;
use bytemuck::{Pod, Zeroable};

pub const MAX_SPLATS: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Splat {
    pos: [f32; 2],
    vel: [f32; 2],
    color: [f32; 4],
    radius: f32,
    push: f32,
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub dt: f32,
    pub time: f32,
    pub aspect: f32,
    pub splat_count: u32,
    /// How hard the water is made to curl.
    pub swirl: f32,
    _pad: [f32; 3],
    pub splats: [Splat; MAX_SPLATS],
}

/// Small xorshift generator; no need for a crate.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// The sets of colors, in the order `options::PALETTES` names them.
const INKS: [[[f32; 3]; 3]; 4] = [
    // Indigo, crimson, gold
    [[0.16, 0.22, 0.95], [0.90, 0.07, 0.20], [0.95, 0.62, 0.08]],
    // Lagoon
    [[0.02, 0.70, 0.62], [0.08, 0.30, 0.90], [0.70, 0.90, 0.80]],
    // Orchid
    [[0.62, 0.10, 0.85], [0.95, 0.25, 0.50], [0.20, 0.45, 0.95]],
    // Ember
    [[0.95, 0.28, 0.02], [0.70, 0.02, 0.06], [0.95, 0.75, 0.35]],
];

/// What each step of the swirl setting multiplies the curl by; the third is as designed.
const SWIRL: [f32; 5] = [0.25, 0.6, 1.0, 1.8, 3.0];
const CURL: f32 = 4.0;

struct Drop {
    pos: [f32; 2],
    vel: [f32; 2],
    color: [f32; 3],
    weight: f32,
    radius: f32,
    age: f32,
    life: f32,
    sway: f32,
}

pub struct Inkwell {
    rng: Rng,
    drops: Vec<Drop>,
    until_next: f32,
    first_palette: usize,
    /// The one set of colors to keep to, if they are not to take turns.
    kept: Option<usize>,
    turn_seconds: f32,
    swirl: f32,
    time: f32,
}

impl Inkwell {
    pub fn new(seed: u64, options: &Options) -> Self {
        let mut rng = Rng::new(seed);
        let first_palette = rng.range(0.0, INKS.len() as f32) as usize;
        Inkwell {
            rng,
            drops: Vec::new(),
            until_next: 0.0,
            first_palette,
            kept: options.palette(),
            turn_seconds: options.turn_seconds as f32,
            swirl: CURL * SWIRL[(options.swirl - 1).clamp(0, 4) as usize],
            time: 0.0,
        }
    }

    fn new_drop(&mut self) -> Drop {
        let turn = self.first_palette + (self.time / self.turn_seconds) as usize;
        let palette = INKS[self.kept.unwrap_or(turn) % INKS.len()];
        let color = palette[self.rng.range(0.0, 3.0) as usize % 3];
        let r = &mut self.rng;
        // Mostly heavy drops from above; now and then a light one from below.
        let from_top = r.unit() < 0.72;
        let dir = if from_top { 1.0 } else { -1.0 };
        Drop {
            pos: [
                r.range(0.1, 0.9),
                if from_top {
                    r.range(0.03, 0.12)
                } else {
                    r.range(0.88, 0.97)
                },
            ],
            vel: [r.range(-0.08, 0.08), dir * r.range(0.22, 0.48)],
            color,
            weight: dir * r.range(0.7, 1.4),
            radius: r.range(0.018, 0.038),
            age: 0.0,
            life: r.range(0.9, 2.4),
            sway: r.range(0.0, std::f32::consts::TAU),
        }
    }

    pub fn step(&mut self, dt: f32, aspect: f32) -> Globals {
        self.time += dt;
        self.until_next -= dt;
        if self.until_next <= 0.0 && self.drops.len() < MAX_SPLATS {
            let drop = self.new_drop();
            self.drops.push(drop);
            // Wider screens get drops more often.
            self.until_next = self.rng.range(2.0, 5.5) / (aspect / 1.6).max(0.7);
        }

        let mut globals = Globals::zeroed();
        globals.dt = dt;
        globals.time = self.time;
        globals.aspect = aspect;
        globals.swirl = self.swirl;
        for d in &mut self.drops {
            d.age += dt;
        }
        self.drops.retain(|d| d.age < d.life);
        for (slot, d) in globals.splats.iter_mut().zip(&self.drops) {
            // Ease the pour in and out, and wobble it so plumes are never symmetric.
            let flow = (std::f32::consts::PI * d.age / d.life).sin();
            let wobble = (d.sway + d.age * 9.0).sin() * 0.09;
            let amount = 9.0 * flow;
            *slot = Splat {
                pos: d.pos,
                vel: [d.vel[0] + wobble, d.vel[1]],
                color: [
                    d.color[0] * amount,
                    d.color[1] * amount,
                    d.color[2] * amount,
                    d.weight * amount,
                ],
                radius: d.radius,
                push: 14.0 * flow,
                _pad: [0.0; 2],
            };
        }
        globals.splat_count = self.drops.len() as u32;
        globals
    }
}
