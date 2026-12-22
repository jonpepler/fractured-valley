//! Seeded 3D gradient noise (Perlin's improved noise with a seeded
//! permutation), for the stand-in planet. Pure Rust, deterministic.

pub struct Noise { perm: [u8; 512] }

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A hash of three integers and a seed, 0..1.
pub fn hash01(seed: u64, a: i64, b: i64, c: i64) -> f64 {
    let mut x = seed ^ (a as u64).wrapping_mul(0x9E37_79B9) ^ (b as u64).wrapping_mul(0x85EB_CA6B_C2B2_AE35) ^ (c as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (splitmix(&mut x) >> 11) as f64 / (1u64 << 53) as f64
}

impl Noise {
    pub fn new(seed: u64) -> Noise {
        let mut p: Vec<u8> = (0..=255).collect();
        let mut s = seed;
        for i in (1..256).rev() {
            let j = (splitmix(&mut s) % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 { perm[i] = p[i & 255] }
        Noise { perm }
    }

    /// Gradient noise at a point, about −1..1.
    pub fn at(&self, x: f64, y: f64, z: f64) -> f64 {
        let (xf, yf, zf) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = ((xf as i64 & 255) as usize, (yf as i64 & 255) as usize, (zf as i64 & 255) as usize);
        let (x, y, z) = (x - xf, y - yf, z - zf);
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v, w) = (fade(x), fade(y), fade(z));
        let p = &self.perm;
        let a = p[xi] as usize + yi;
        let (aa, ab) = (p[a] as usize + zi, p[a + 1] as usize + zi);
        let b = p[xi + 1] as usize + yi;
        let (ba, bb) = (p[b] as usize + zi, p[b + 1] as usize + zi);
        let grad = |h: u8, x: f64, y: f64, z: f64| {
            let h = h & 15;
            let u = if h < 8 { x } else { y };
            let v = if h < 4 { y } else if h == 12 || h == 14 { x } else { z };
            (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
        };
        let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
        lerp(w,
            lerp(v, lerp(u, grad(p[aa], x, y, z), grad(p[ba], x - 1.0, y, z)), lerp(u, grad(p[ab], x, y - 1.0, z), grad(p[bb], x - 1.0, y - 1.0, z))),
            lerp(v, lerp(u, grad(p[aa + 1], x, y, z - 1.0), grad(p[ba + 1], x - 1.0, y, z - 1.0)), lerp(u, grad(p[ab + 1], x, y - 1.0, z - 1.0), grad(p[bb + 1], x - 1.0, y - 1.0, z - 1.0))))
    }

    /// Fractal sum of `octaves` octaves, each twice the frequency and `gain`
    /// times the amplitude of the last; normalised to about −1..1.
    pub fn fbm(&self, p: [f64; 3], octaves: u32, gain: f64) -> f64 {
        let (mut sum, mut amp, mut f, mut total) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..octaves {
            // Offset each octave so their lattices don't line up.
            let off = o as f64 * 17.31;
            sum += amp * self.at(p[0] * f + off, p[1] * f - off, p[2] * f + 0.5 * off);
            total += amp;
            amp *= gain;
            f *= 2.0;
        }
        sum / total
    }
}
