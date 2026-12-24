use super::args::{handle, int, num, size, string, text};
use super::raw::Raw;
use super::state::Slab;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

pub enum Gen {
    Xoshiro([u64; 4]),
    Pcg { state: u64, inc: u64 },
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Gen {
    fn xoshiro(seed: u64) -> Gen {
        let mut sm = seed;
        Gen::Xoshiro([splitmix(&mut sm), splitmix(&mut sm), splitmix(&mut sm), splitmix(&mut sm)])
    }

    fn pcg(seed: u64) -> Gen {
        let mut sm = seed;
        let state = splitmix(&mut sm);
        let inc = splitmix(&mut sm) | 1;
        let mut rng = Gen::Pcg { state: 0, inc };
        rng.step_pcg();
        if let Gen::Pcg { state: s, .. } = &mut rng {
            *s = s.wrapping_add(state);
        }
        rng.step_pcg();
        rng
    }

    fn step_pcg(&mut self) -> u32 {
        let Gen::Pcg { state, inc } = self else { return 0 };
        let old = *state;
        *state = old.wrapping_mul(6364136223846793005).wrapping_add(*inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    #[inline]
    pub fn next(&mut self) -> u64 {
        match self {
            Gen::Xoshiro(s) => {
                let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
                let t = s[1] << 17;
                s[2] ^= s[0];
                s[3] ^= s[1];
                s[1] ^= s[2];
                s[0] ^= s[3];
                s[2] ^= t;
                s[3] = s[3].rotate_left(45);
                result
            }
            Gen::Pcg { .. } => (u64::from(self.step_pcg()) << 32) | u64::from(self.step_pcg()),
        }
    }

    #[inline]
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, span: u64) -> u64 {
        if span == 0 {
            return self.next();
        }
        let zone = u64::MAX - (u64::MAX % span + 1) % span;
        loop {
            let value = self.next();
            if value <= zone {
                return value % span;
            }
        }
    }

    fn normal(&mut self) -> f64 {
        loop {
            let u = self.unit() * 2.0 - 1.0;
            let v = self.unit() * 2.0 - 1.0;
            let s = u * u + v * v;
            if s > 0.0 && s < 1.0 {
                return u * (-2.0 * s.ln() / s).sqrt();
            }
        }
    }

    fn fork(&mut self) -> Gen {
        let seed = self.next();
        match self {
            Gen::Xoshiro(_) => Gen::xoshiro(seed),
            Gen::Pcg { .. } => Gen::pcg(seed),
        }
    }
}

fn hash2(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x27D4_EB2D) ^ (y as u32).wrapping_mul(0x1656_67B1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    hash2(x, y.wrapping_add((z as u32).wrapping_mul(0x9E37_79B9) as i32), seed ^ 0x68E3_1DA4)
}

const GRAD2: [(f64, f64); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.707_106_781, 0.707_106_781),
    (-0.707_106_781, 0.707_106_781),
    (0.707_106_781, -0.707_106_781),
    (-0.707_106_781, -0.707_106_781),
];

const GRAD3: [(f64, f64, f64); 12] = [
    (1.0, 1.0, 0.0),
    (-1.0, 1.0, 0.0),
    (1.0, -1.0, 0.0),
    (-1.0, -1.0, 0.0),
    (1.0, 0.0, 1.0),
    (-1.0, 0.0, 1.0),
    (1.0, 0.0, -1.0),
    (-1.0, 0.0, -1.0),
    (0.0, 1.0, 1.0),
    (0.0, -1.0, 1.0),
    (0.0, 1.0, -1.0),
    (0.0, -1.0, -1.0),
];

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn perlin2(x: f64, y: f64, seed: u32) -> f64 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (dx, dy) = (x - fx, y - fy);
    let corner = |cx: i32, cy: i32, ox: f64, oy: f64| {
        let (gx, gy) = GRAD2[(hash2(ix.wrapping_add(cx), iy.wrapping_add(cy), seed) & 7) as usize];
        gx * ox + gy * oy
    };
    let (u, v) = (fade(dx), fade(dy));
    let a = lerp(corner(0, 0, dx, dy), corner(1, 0, dx - 1.0, dy), u);
    let b = lerp(corner(0, 1, dx, dy - 1.0), corner(1, 1, dx - 1.0, dy - 1.0), u);
    lerp(a, b, v) * std::f64::consts::SQRT_2
}

pub fn perlin3(x: f64, y: f64, z: f64, seed: u32) -> f64 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (dx, dy, dz) = (x - fx, y - fy, z - fz);
    let corner = |cx: i32, cy: i32, cz: i32| {
        let (gx, gy, gz) = GRAD3[(hash3(ix.wrapping_add(cx), iy.wrapping_add(cy), iz.wrapping_add(cz), seed) % 12) as usize];
        gx * (dx - f64::from(cx)) + gy * (dy - f64::from(cy)) + gz * (dz - f64::from(cz))
    };
    let (u, v, w) = (fade(dx), fade(dy), fade(dz));
    let x00 = lerp(corner(0, 0, 0), corner(1, 0, 0), u);
    let x10 = lerp(corner(0, 1, 0), corner(1, 1, 0), u);
    let x01 = lerp(corner(0, 0, 1), corner(1, 0, 1), u);
    let x11 = lerp(corner(0, 1, 1), corner(1, 1, 1), u);
    lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
}

pub fn simplex2(x: f64, y: f64, seed: u32) -> f64 {
    const F2: f64 = 0.366_025_403_784_438_6;
    const G2: f64 = 0.211_324_865_405_187_1;
    let s = (x + y) * F2;
    let (i, j) = ((x + s).floor(), (y + s).floor());
    let t = (i + j) * G2;
    let (x0, y0) = (x - (i - t), y - (j - t));
    let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
    let (x1, y1) = (x0 - f64::from(i1) + G2, y0 - f64::from(j1) + G2);
    let (x2, y2) = (x0 - 1.0 + 2.0 * G2, y0 - 1.0 + 2.0 * G2);
    let (ii, jj) = (i as i32, j as i32);
    let contribution = |ox: f64, oy: f64, cx: i32, cy: i32| {
        let falloff = 0.5 - ox * ox - oy * oy;
        if falloff < 0.0 {
            return 0.0;
        }
        let (gx, gy) = GRAD2[(hash2(ii.wrapping_add(cx), jj.wrapping_add(cy), seed) & 7) as usize];
        let f2 = falloff * falloff;
        f2 * f2 * (gx * ox + gy * oy)
    };
    70.0 * (contribution(x0, y0, 0, 0) + contribution(x1, y1, i1, j1) + contribution(x2, y2, 1, 1))
}

fn fbm(kind: &str, x: f64, y: f64, octaves: u32, lacunarity: f64, gain: f64, seed: u32) -> f64 {
    let (mut sum, mut amplitude, mut frequency, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for octave in 0..octaves {
        let layer = seed.wrapping_add(octave.wrapping_mul(0x9E37_79B1));
        let sample = if kind == "simplex" { simplex2(x * frequency, y * frequency, layer) } else { perlin2(x * frequency, y * frequency, layer) };
        sum += sample * amplitude;
        norm += amplitude;
        amplitude *= gain;
        frequency *= lacunarity;
    }
    sum / norm
}

fn uuid(rng: &mut Gen) -> String {
    let (a, b) = (rng.next(), rng.next());
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", hex[0..4].concat(), hex[4..6].concat(), hex[6..8].concat(), hex[8..10].concat(), hex[10..16].concat())
}

fn weights_of(lists: &mut Slab<Vec<Value>>, id: u32) -> Result<Vec<f64>, String> {
    let list = lists.get(id, HKind::List)?;
    let mut weights = Vec::with_capacity(list.len());
    for item in list.iter() {
        match item {
            Value::Num(weight) if weight.is_finite() && *weight >= 0.0 => weights.push(*weight),
            _ => return Err("rand::pick: weights must be non-negative numbers".into()),
        }
    }
    Ok(weights)
}

pub fn call(gens: &mut Slab<Gen>, lists: &mut Slab<Vec<Value>>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    match item {
        "seed" => {
            let seed = int(a, 0)? as u64;
            let rng = match text(a, 1)? {
                "xoshiro" => Gen::xoshiro(seed),
                "pcg" => Gen::pcg(seed),
                other => return Err(format!("rand::seed: the algorithm must be `xoshiro` or `pcg`, got `{other}`")),
            };
            return Ok(gens.add(HKind::Gen, rng));
        }
        "perlin2" => return Ok(Value::Num(perlin2(num(a, 0)?, num(a, 1)?, int(a, 2)? as u32))),
        "perlin3" => return Ok(Value::Num(perlin3(num(a, 0)?, num(a, 1)?, num(a, 2)?, int(a, 3)? as u32))),
        "simplex2" => return Ok(Value::Num(simplex2(num(a, 0)?, num(a, 1)?, int(a, 2)? as u32))),
        "fbm2" => {
            let octaves = int(a, 2)?;
            if !(1..=16).contains(&octaves) {
                return Err("rand::fbm2: octaves must be between 1 and 16".into());
            }
            return Ok(Value::Num(fbm(text(a, 6)?, num(a, 0)?, num(a, 1)?, octaves as u32, num(a, 3)?, num(a, 4)?, int(a, 5)? as u32)));
        }
        "noise_fill" => {
            let (block, offset, width, height) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?, size(a, 3)?);
            let (scale, octaves, seed, kind) = (num(a, 4)?, int(a, 5)?, int(a, 6)? as u32, text(a, 7)?);
            if !(1..=16).contains(&octaves) || scale <= 0.0 {
                return Err("rand::noise_fill: octaves must be 1..16 and the scale positive".into());
            }
            let bytes = width.checked_mul(height).and_then(|cells| cells.checked_mul(4)).ok_or("rand::noise_fill: the grid is too large")?;
            let region = raw.range(block, offset, bytes)?;
            for row in 0..height {
                for column in 0..width {
                    let value = fbm(kind, column as f64 / scale, row as f64 / scale, octaves as u32, 2.0, 0.5, seed) as f32;
                    let at = (row * width + column) * 4;
                    region[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            return Ok(Value::Nil);
        }
        _ => {}
    }
    let id = handle(a, 0, HKind::Gen)?;
    if item == "free" {
        gens.take(id, HKind::Gen)?;
        return Ok(Value::Nil);
    }
    if item == "fork" {
        let child = gens.get(id, HKind::Gen)?.fork();
        return Ok(gens.add(HKind::Gen, child));
    }
    if item == "shuffle" {
        let list = handle(a, 1, HKind::List)?;
        let mut taken = std::mem::take(lists.get(list, HKind::List)?);
        let rng = gens.get(id, HKind::Gen)?;
        for index in (1..taken.len()).rev() {
            let other = rng.below(index as u64 + 1) as usize;
            taken.swap(index, other);
        }
        *lists.get(list, HKind::List)? = taken;
        return Ok(Value::Nil);
    }
    if item == "pick" {
        let list = handle(a, 1, HKind::List)?;
        let weights = weights_of(lists, list)?;
        let total: f64 = weights.iter().sum();
        if weights.is_empty() || total <= 0.0 {
            return Err("rand::pick: the weights need at least one positive entry".into());
        }
        let mut roll = gens.get(id, HKind::Gen)?.unit() * total;
        for (index, weight) in weights.iter().enumerate() {
            if roll < *weight {
                return Ok(Value::Num(index as f64));
            }
            roll -= weight;
        }
        let last = weights.iter().rposition(|weight| *weight > 0.0).unwrap_or(0);
        return Ok(Value::Num(last as f64));
    }
    if item == "fill" {
        let (block, offset, count, kind) = (handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?, text(a, 4)?);
        let width = match kind {
            "f32" | "u32" => 4,
            "f64" => 8,
            other => return Err(format!("rand::fill: the kind must be f32, f64 or u32, got `{other}`")),
        };
        let region = raw.range(block, offset, count.checked_mul(width).ok_or("rand::fill: the count is too large")?)?;
        let rng = gens.get(id, HKind::Gen)?;
        match kind {
            "f32" => region.chunks_exact_mut(4).for_each(|cell| cell.copy_from_slice(&(((rng.next() >> 40) as f32) / 16_777_216.0).to_le_bytes())),
            "f64" => region.chunks_exact_mut(8).for_each(|cell| cell.copy_from_slice(&rng.unit().to_le_bytes())),
            _ => region.chunks_exact_mut(4).for_each(|cell| cell.copy_from_slice(&((rng.next() >> 32) as u32).to_le_bytes())),
        }
        return Ok(Value::Nil);
    }
    let rng = gens.get(id, HKind::Gen)?;
    Ok(match item {
        "float" => Value::Num(rng.unit()),
        "bits" => Value::Num((rng.next() >> 32) as f64),
        "int" => {
            let (low, high) = (int(a, 1)?, int(a, 2)?);
            if low > high {
                return Err(format!("rand::int: low ({low}) is greater than high ({high})"));
            }
            let span = (high - low) as u64 + 1;
            Value::Num((low + rng.below(span) as i64) as f64)
        }
        "range" => {
            let (low, high) = (num(a, 1)?, num(a, 2)?);
            Value::Num(low + (high - low) * rng.unit())
        }
        "bool" => {
            let chance = num(a, 1)?;
            if !(0.0..=1.0).contains(&chance) {
                return Err("rand::bool: the chance must be between 0 and 1".into());
            }
            Value::Bool(rng.unit() < chance)
        }
        "normal" => Value::Num(num(a, 1)? + num(a, 2)? * rng.normal()),
        "exponential" => {
            let rate = num(a, 1)?;
            if rate <= 0.0 {
                return Err("rand::exponential: the rate must be positive".into());
            }
            Value::Num(-(1.0 - rng.unit()).ln() / rate)
        }
        "uuid" => string(uuid(rng)),
        other => return Err(format!("unknown native function 'rand::{other}'")),
    })
}
