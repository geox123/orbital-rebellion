//! Periodic linear relief tile for painted armor, generated only on upload.
//! RG is the tangent slope, B is paint loss, A breaks up the oxide boundary.
//! One mip chain keeps distant scratches from becoming sparkling white dots.
use image::{Rgba, RgbaImage};

const N: usize = 1024;

fn index(x: i32, y: i32) -> usize {
    (y as usize & (N - 1)) * N + (x as usize & (N - 1))
}

pub(super) fn relief() -> RgbaImage {
    let mut seed = 0xbba1_7903u32;
    let mut unit = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let mut grain = vec![0.; N * N];
    // Wrap the lattice so small patches of intact paint survive inside a scrape.
    for (step, strength) in [(64, 0.29), (16, 0.26), (4, 0.26), (1, 0.19)] {
        let size = N / step;
        let lattice: Vec<_> = (0..size * size).map(|_| unit()).collect();
        let at = |x: usize, y: usize| lattice[(y % size) * size + x % size];
        for y in 0..N {
            let j = y / step;
            let t = (y % step) as f32 / step as f32;
            let column = |i| at(i, j) * (1. - t) + at(i, j + 1) * t;
            let mut a = column(0);
            for i in 0..size {
                let b = column(i + 1);
                let slope = (b - a) / step as f32;
                for x in 0..step {
                    grain[y * N + i * step + x] += strength * (a + slope * x as f32);
                }
                a = b;
            }
        }
    }
    let mut loss = vec![0_f32; N * N];
    // Clusters of parallel, slightly curved scores with a broken feathered end.
    for group in 0..430 {
        let x = unit() * N as f32;
        let y = unit() * N as f32;
        let (s, c) = (unit() * std::f32::consts::TAU).sin_cos();
        let span = 4. + 114. * unit().powi(4);
        let bow = (unit() - 0.5) * span * 0.12;
        for streak in 0..=if group % 5 == 0 { 3 } else { 0 } {
            let offset = streak as f32 * (1.5 + unit() * 4.);
            let width = 0.68 + unit().powi(3) * 2.1;
            let depth = 0.43 + unit() * 0.57;
            let length = (span * (0.5 + unit() * 0.5)) as usize;
            for l in 0..=length {
                let t = l as f32 / length as f32;
                let side = bow * t * (1. - t) + offset + unit() * 0.47;
                let u = x + c * l as f32 - s * side;
                let v = y + s * l as f32 + c * side;
                let r = 0.73 + width * (1. - (2. * t - 1.).abs());
                let striation = depth * (0.73 + 0.27 * unit());
                for dy in -3..=3 {
                    for dx in -3..=3 {
                        let a = u.round() as i32 + dx;
                        let b = v.round() as i32 + dy;
                        let ds = (u - a as f32).powi(2) + (v - b as f32).powi(2);
                        let k = index(a, b);
                        let amount = striation * (1. - ds / (r * r)) * 1.48;
                        loss[k] = loss[k].max(amount.clamp(0., 1.));
                    }
                }
            }
        }
    }
    let height = |x, y| {
        let k = index(x, y);
        loss[k] + 0.34 * grain[k]
    };
    let byte = |f: f32| (f * 255. + 0.5) as u8;
    RgbaImage::from_fn(N as u32, N as u32, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let k = index(x, y);
        Rgba([
            byte(0.5 + 0.47 * (height(x + 1, y) - height(x - 1, y))),
            byte(0.5 + 0.47 * (height(x, y + 1) - height(x, y - 1))),
            byte(loss[k]),
            byte(grain[k]),
        ])
    })
}

#[test]
fn damage_is_sparse_and_wraps_across_both_seams() {
    assert_eq!(index(-1, -1), N * N - 1);
    assert_eq!(index(N as i32, N as i32), 0);
    let tile = relief();
    let scars = tile.pixels().filter(|p| p[2] > 70).count();
    assert!((2000..90000).contains(&scars), "{scars}");
    assert!(tile.pixels().any(|p| p[3] > 180));
    assert!(tile.pixels().any(|p| p[3] < 80));
}
