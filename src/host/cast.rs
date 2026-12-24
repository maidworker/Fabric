use super::args::{handle, int, num, size, string, text};
use super::raw::Raw;
use super::state::Slab;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

#[cfg(feature = "gpu")]
pub type GpuState = super::gpu::Gpu;
#[cfg(not(feature = "gpu"))]
pub struct GpuState {
    pub name: String,
}

#[cfg(feature = "gpu")]
pub type GpuBuffer = wgpu::Buffer;
#[cfg(not(feature = "gpu"))]
pub struct GpuBuffer;

pub struct Device {
    threads: usize,
    gpu: Option<GpuState>,
}

pub struct Plate {
    pub data: Vec<f32>,
    pub gpu: Option<GpuBuffer>,
    pub owner: Option<u32>,
    pub length: usize,
}

const PARALLEL_FROM: usize = 1 << 16;

fn spread<F>(threads: usize, out: &mut [f32], work: F)
where
    F: Fn(usize, &mut [f32]) + Sync,
{
    if threads <= 1 || out.len() < PARALLEL_FROM {
        work(0, out);
        return;
    }
    let chunk = out.len().div_ceil(threads);
    std::thread::scope(|scope| {
        for (index, part) in out.chunks_mut(chunk).enumerate() {
            let work = &work;
            scope.spawn(move || work(index * chunk, part));
        }
    });
}

fn host_plate(plates: &mut Slab<Plate>, id: u32) -> Result<&mut Plate, String> {
    let plate = plates.get(id, HKind::Plate)?;
    if plate.owner.is_some() {
        return Err("cast: this buffer lives on a GPU device; use it with that device".into());
    }
    Ok(plate)
}

fn view(plates: &mut Slab<Plate>, id: u32) -> Result<(*const f32, usize), String> {
    let plate = host_plate(plates, id)?;
    Ok((plate.data.as_ptr(), plate.data.len()))
}

fn input<'a>(plates: &mut Slab<Plate>, id: u32) -> Result<&'a [f32], String> {
    let (ptr, len) = view(plates, id)?;
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn output<'a>(plates: &mut Slab<Plate>, id: u32, avoid: &[u32]) -> Result<&'a mut [f32], String> {
    if avoid.contains(&id) {
        return Err("cast: the output buffer must differ from the input buffers".into());
    }
    let plate = host_plate(plates, id)?;
    Ok(unsafe { std::slice::from_raw_parts_mut(plate.data.as_mut_ptr(), plate.data.len()) })
}

fn unary(op: &str) -> Result<fn(f32) -> f32, String> {
    Ok(match op {
        "abs" => f32::abs,
        "neg" => |x| -x,
        "sqrt" => f32::sqrt,
        "square" => |x| x * x,
        "relu" => |x| x.max(0.0),
        "floor" => f32::floor,
        "exp" => f32::exp,
        "ln" => f32::ln,
        "sin" => f32::sin,
        "cos" => f32::cos,
        other => return Err(format!("cast::map: unknown op `{other}`")),
    })
}

fn binary(op: &str) -> Result<fn(f32, f32) -> f32, String> {
    Ok(match op {
        "add" => |a, b| a + b,
        "sub" => |a, b| a - b,
        "mul" => |a, b| a * b,
        "div" => |a, b| a / b,
        "min" => f32::min,
        "max" => f32::max,
        other => return Err(format!("cast::zip: unknown op `{other}`")),
    })
}

pub fn call(devices: &mut Slab<Device>, plates: &mut Slab<Plate>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    if item == "device" {
        let threads = match int(a, 1)? {
            0 => std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            n if n > 0 => n as usize,
            _ => return Err("cast::device: the thread count must not be negative".into()),
        };
        return match text(a, 0)? {
            "auto" | "cpu" => Ok(devices.add(HKind::Device, Device { threads, gpu: None })),
            #[cfg(feature = "gpu")]
            "gpu" => {
                let gpu = super::gpu::open(0)?;
                let value = devices.add(HKind::Device, Device { threads: 1, gpu: Some(gpu) });
                if let Value::Handle(_, id) = &value {
                    if let Some(gpu) = devices.get(*id, HKind::Device)?.gpu.as_mut() {
                        gpu.id = *id;
                    }
                }
                Ok(value)
            }
            #[cfg(not(feature = "gpu"))]
            "gpu" => Err("cast::device: this build has no GPU support; rebuild with the `gpu` feature or use `cpu`".into()),
            other => Err(format!("cast::device: the backend must be auto, cpu or gpu, got `{other}`")),
        };
    }
    let id = handle(a, 0, HKind::Device)?;
    if item == "device_free" {
        devices.take(id, HKind::Device)?;
        return Ok(Value::Nil);
    }
    let device = devices.get(id, HKind::Device)?;
    let threads = device.threads;
    match item {
        "threads" => return Ok(Value::Num(threads as f64)),
        "backend" => {
            return Ok(string(match &device.gpu {
                Some(gpu) => format!("gpu: {}", gpu.name),
                None => format!("cpu: {threads} threads"),
            }))
        }
        "buffer" => {
            let count = size(a, 1)?;
            if count > 1 << 28 {
                return Err("cast::buffer: a buffer holds at most 268435456 floats".into());
            }
            #[cfg(feature = "gpu")]
            if let Some(gpu) = &device.gpu {
                let buffer = super::gpu::allocate(gpu, count);
                return Ok(plates.add(HKind::Plate, Plate { data: Vec::new(), gpu: Some(buffer), owner: Some(gpu.id), length: count }));
            }
            return Ok(plates.add(HKind::Plate, Plate { data: vec![0.0; count], gpu: None, owner: None, length: count }));
        }
        "buffer_free" => {
            plates.take(handle(a, 1, HKind::Plate)?, HKind::Plate)?;
            return Ok(Value::Nil);
        }
        "length" => return Ok(Value::Num(plates.get(handle(a, 1, HKind::Plate)?, HKind::Plate)?.length as f64)),
        _ => {}
    }
    #[cfg(feature = "gpu")]
    if let Some(gpu) = device.gpu.as_mut() {
        return super::gpu::call(gpu, plates, raw, item, a);
    }
    match item {
        "upload" => {
            let (plate, block, offset, count) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Block)?, size(a, 3)?, size(a, 4)?);
            let bytes = raw.range(block, offset, count * 4)?;
            let target = &mut host_plate(plates, plate)?.data;
            if count > target.len() {
                return Err(format!("cast::upload: {count} floats do not fit a buffer of {}", target.len()));
            }
            for (cell, chunk) in target.iter_mut().zip(bytes.chunks_exact(4)) {
                *cell = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            }
            Ok(Value::Nil)
        }
        "download" => {
            let (plate, block, offset) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Block)?, size(a, 3)?);
            let source = &host_plate(plates, plate)?.data;
            let bytes = raw.range(block, offset, source.len() * 4)?;
            for (chunk, value) in bytes.chunks_exact_mut(4).zip(source) {
                chunk.copy_from_slice(&value.to_le_bytes());
            }
            Ok(Value::Nil)
        }
        "fill" => {
            let (plate, value) = (handle(a, 1, HKind::Plate)?, num(a, 2)? as f32);
            host_plate(plates, plate)?.data.fill(value);
            Ok(Value::Nil)
        }
        "map" => {
            let (op, src, dst) = (unary(text(a, 1)?)?, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            let (x, y) = (input(plates, src)?, output(plates, dst, &[src])?);
            if x.len() != y.len() {
                return Err("cast::map: the buffers must have the same length".into());
            }
            spread(threads, y, |start, part| part.iter_mut().zip(&x[start..]).for_each(|(o, i)| *o = op(*i)));
            Ok(Value::Nil)
        }
        "zip" => {
            let (op, first, second, dst) = (binary(text(a, 1)?)?, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?, handle(a, 4, HKind::Plate)?);
            let (p, q, y) = (input(plates, first)?, input(plates, second)?, output(plates, dst, &[first, second])?);
            if p.len() != y.len() || q.len() != y.len() {
                return Err("cast::zip: the buffers must have the same length".into());
            }
            spread(threads, y, |start, part| {
                for (index, cell) in part.iter_mut().enumerate() {
                    *cell = op(p[start + index], q[start + index]);
                }
            });
            Ok(Value::Nil)
        }
        "saxpy" => {
            let (scalar, src, dst) = (num(a, 1)? as f32, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            let (x, y) = (input(plates, src)?, output(plates, dst, &[src])?);
            if x.len() != y.len() {
                return Err("cast::saxpy: the buffers must have the same length".into());
            }
            spread(threads, y, |start, part| part.iter_mut().zip(&x[start..]).for_each(|(o, i)| *o += scalar * *i));
            Ok(Value::Nil)
        }
        "reduce" => {
            let (op, src) = (text(a, 1)?, handle(a, 2, HKind::Plate)?);
            let x = input(plates, src)?;
            Ok(Value::Num(match op {
                "sum" => x.iter().map(|v| f64::from(*v)).sum(),
                "min" => x.iter().fold(f64::INFINITY, |acc, v| acc.min(f64::from(*v))),
                "max" => x.iter().fold(f64::NEG_INFINITY, |acc, v| acc.max(f64::from(*v))),
                other => return Err(format!("cast::reduce: the op must be sum, min or max, got `{other}`")),
            }))
        }
        "matmul" => {
            let (first, second, dst) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            let (m, k, n) = (size(a, 4)?, size(a, 5)?, size(a, 6)?);
            let (p, q, y) = (input(plates, first)?, input(plates, second)?, output(plates, dst, &[first, second])?);
            if p.len() != m * k || q.len() != k * n || y.len() != m * n {
                return Err(format!("cast::matmul: expected buffers of {}, {} and {} floats", m * k, k * n, m * n));
            }
            let rows_per = (m.div_ceil(threads.max(1))).max(1);
            let work = |first_row: usize, part: &mut [f32]| {
                for (offset, row) in part.chunks_mut(n).enumerate() {
                    let r = first_row + offset;
                    row.fill(0.0);
                    for inner in 0..k {
                        let scale = p[r * k + inner];
                        let line = &q[inner * n..(inner + 1) * n];
                        row.iter_mut().zip(line).for_each(|(o, v)| *o += scale * *v);
                    }
                }
            };
            if threads <= 1 || m * k * n < PARALLEL_FROM {
                work(0, y);
            } else {
                std::thread::scope(|scope| {
                    for (index, part) in y.chunks_mut(rows_per * n).enumerate() {
                        let work = &work;
                        scope.spawn(move || work(index * rows_per, part));
                    }
                });
            }
            Ok(Value::Nil)
        }
        "blur" => {
            let (src, dst, width, height, radius) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Plate)?, size(a, 3)?, size(a, 4)?, size(a, 5)?);
            let (x, y) = (input(plates, src)?, output(plates, dst, &[src])?);
            if x.len() != width * height || y.len() != x.len() {
                return Err(format!("cast::blur: both buffers must hold {width}x{height} floats"));
            }
            let rows = |first_row: usize, part: &mut [f32]| {
                for (offset, row) in part.chunks_mut(width).enumerate() {
                    let r = first_row + offset;
                    let (top, bottom) = (r.saturating_sub(radius), (r + radius).min(height - 1));
                    for (c, cell) in row.iter_mut().enumerate() {
                        let (left, right) = (c.saturating_sub(radius), (c + radius).min(width - 1));
                        let mut sum = 0.0f32;
                        for yy in top..=bottom {
                            sum += x[yy * width + left..=yy * width + right].iter().sum::<f32>();
                        }
                        *cell = sum / ((bottom - top + 1) * (right - left + 1)) as f32;
                    }
                }
            };
            if width == 0 || height == 0 {
                return Ok(Value::Nil);
            }
            if threads <= 1 || x.len() < PARALLEL_FROM {
                rows(0, y);
            } else {
                let per = height.div_ceil(threads).max(1);
                std::thread::scope(|scope| {
                    for (index, part) in y.chunks_mut(per * width).enumerate() {
                        let rows = &rows;
                        scope.spawn(move || rows(index * per, part));
                    }
                });
            }
            Ok(Value::Nil)
        }
        other => Err(format!("unknown native function 'cast::{other}'")),
    }
}
