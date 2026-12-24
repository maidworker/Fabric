use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::args::{handle, num, size, text};
use super::cast::Plate;
use super::raw::Raw;
use super::state::Slab;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

const GROUP: u32 = 256;
const MAX_GROUPS: u32 = 65_535;

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: HashMap<String, wgpu::ComputePipeline>,
    errors: Arc<Mutex<Vec<String>>>,
    pub name: String,
    pub id: u32,
}

fn word(value: f32) -> u32 {
    value.to_bits()
}

pub fn open(id: u32) -> Result<Gpu, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .map_err(|e| format!("cast::device: no GPU adapter is available ({e})"))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("fabric cast"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .map_err(|e| format!("cast::device: the GPU refused the device request ({e})"))?;
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = errors.clone();
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        if let Ok(mut list) = sink.lock() {
            list.push(error.to_string());
        }
    }));
    Ok(Gpu { device, queue, pipelines: HashMap::new(), errors, name: info.name, id })
}

fn storage(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (count.max(1) * 4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub fn allocate(gpu: &Gpu, count: usize) -> wgpu::Buffer {
    storage(&gpu.device, count)
}

fn grid(count: usize) -> Result<(u32, u32), String> {
    let groups = count.div_ceil(GROUP as usize).max(1);
    let x = groups.min(MAX_GROUPS as usize) as u32;
    let y = groups.div_ceil(MAX_GROUPS as usize);
    if y > MAX_GROUPS as usize {
        return Err("cast: the buffer is too large to dispatch".into());
    }
    Ok((x, y as u32))
}

const HEAD_1D: &str = "
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = gid.x + gid.y * nwg.x * 256u;
    if (i >= p[0].x) { return; }
";

impl Gpu {
    fn check(&self) -> Result<(), String> {
        let mut list = self.errors.lock().map_err(|_| "cast: the GPU error log is poisoned".to_string())?;
        if list.is_empty() {
            return Ok(());
        }
        let message = list.join("; ");
        list.clear();
        Err(format!("cast: the GPU reported an error: {message}"))
    }

    fn pipeline(&mut self, key: &str, source: &str) -> wgpu::ComputePipeline {
        if let Some(found) = self.pipelines.get(key) {
            return found.clone();
        }
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(key),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(key),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        self.pipelines.insert(key.to_string(), pipeline.clone());
        pipeline
    }

    fn run(&mut self, key: &str, source: &str, buffers: &[&wgpu::Buffer], params: [u32; 8], groups: (u32, u32)) -> Result<(), String> {
        let pipeline = self.pipeline(key, source);
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bytes: Vec<u8> = params.iter().flat_map(|value| value.to_le_bytes()).collect();
        self.queue.write_buffer(&uniform, 0, &bytes);
        let mut entries: Vec<wgpu::BindGroupEntry> = buffers
            .iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry { binding: binding as u32, resource: buffer.as_entire_binding() })
            .collect();
        entries.push(wgpu::BindGroupEntry { binding: buffers.len() as u32, resource: uniform.as_entire_binding() });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        self.queue.submit(Some(encoder.finish()));
        self.check()
    }

    fn read(&mut self, buffer: &wgpu::Buffer, count: usize) -> Result<Vec<u8>, String> {
        let bytes = (count * 4) as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.max(4),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
        self.queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        staging.slice(..bytes).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("cast: waiting for the GPU failed: {e}"))?;
        receiver
            .recv()
            .map_err(|_| "cast: the GPU readback was lost".to_string())?
            .map_err(|e| format!("cast: mapping the GPU buffer failed: {e}"))?;
        let data = staging.slice(..bytes).get_mapped_range().map_err(|e| format!("cast: reading the GPU buffer failed: {e}"))?.to_vec();
        staging.unmap();
        self.check()?;
        Ok(data)
    }
}

fn unary_expression(op: &str) -> Result<&'static str, String> {
    Ok(match op {
        "abs" => "abs(x)",
        "neg" => "-x",
        "sqrt" => "sqrt(x)",
        "square" => "x * x",
        "relu" => "max(x, 0.0)",
        "floor" => "floor(x)",
        "exp" => "exp(x)",
        "ln" => "log(x)",
        "sin" => "sin(x)",
        "cos" => "cos(x)",
        other => return Err(format!("cast::map: unknown op `{other}`")),
    })
}

fn binary_expression(op: &str) -> Result<&'static str, String> {
    Ok(match op {
        "add" => "a[i] + b[i]",
        "sub" => "a[i] - b[i]",
        "mul" => "a[i] * b[i]",
        "div" => "a[i] / b[i]",
        "min" => "min(a[i], b[i])",
        "max" => "max(a[i], b[i])",
        other => return Err(format!("cast::zip: unknown op `{other}`")),
    })
}

fn buffer_of<'a>(plates: &'a mut Slab<Plate>, id: u32, gpu: u32) -> Result<(&'a wgpu::Buffer, usize), String> {
    let plate = plates.get(id, HKind::Plate)?;
    match (&plate.gpu, plate.owner) {
        (Some(buffer), Some(owner)) if owner == gpu => Ok((buffer, plate.length)),
        _ => Err("cast: this buffer was not created on this device".into()),
    }
}

fn pair(plates: &mut Slab<Plate>, first: u32, second: u32, gpu: u32) -> Result<(wgpu::Buffer, usize, wgpu::Buffer, usize), String> {
    let (a, an) = buffer_of(plates, first, gpu).map(|(b, n)| (b.clone(), n))?;
    let (b, bn) = buffer_of(plates, second, gpu).map(|(b, n)| (b.clone(), n))?;
    Ok((a, an, b, bn))
}

pub fn call(gpu: &mut Gpu, plates: &mut Slab<Plate>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    let id = gpu.id;
    match item {
        "upload" => {
            let (plate, block, offset, count) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Block)?, size(a, 3)?, size(a, 4)?);
            let (buffer, length) = buffer_of(plates, plate, id).map(|(b, n)| (b.clone(), n))?;
            if count > length {
                return Err(format!("cast::upload: {count} floats do not fit a buffer of {length}"));
            }
            let bytes = raw.range(block, offset, count * 4)?;
            gpu.queue.write_buffer(&buffer, 0, bytes);
            gpu.check()?;
            Ok(Value::Nil)
        }
        "download" => {
            let (plate, block, offset) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Block)?, size(a, 3)?);
            let (buffer, length) = buffer_of(plates, plate, id).map(|(b, n)| (b.clone(), n))?;
            let data = gpu.read(&buffer, length)?;
            raw.range(block, offset, length * 4)?.copy_from_slice(&data);
            Ok(Value::Nil)
        }
        "fill" => {
            let (plate, value) = (handle(a, 1, HKind::Plate)?, num(a, 2)? as f32);
            let (buffer, length) = buffer_of(plates, plate, id).map(|(b, n)| (b.clone(), n))?;
            let source = format!(
                "@group(0) @binding(0) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(1) var<uniform> p: array<vec4<u32>, 2>;{HEAD_1D}    dst[i] = bitcast<f32>(p[0].y);\n}}"
            );
            gpu.run("fill", &source, &[&buffer], [length as u32, word(value), 0, 0, 0, 0, 0, 0], grid(length)?)?;
            Ok(Value::Nil)
        }
        "map" => {
            let expression = unary_expression(text(a, 1)?)?;
            let (src, dst) = (handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            if src == dst {
                return Err("cast: the output buffer must differ from the input buffers".into());
            }
            let (x, xn, y, yn) = pair(plates, src, dst, id)?;
            if xn != yn {
                return Err("cast::map: the buffers must have the same length".into());
            }
            let source = format!(
                "@group(0) @binding(0) var<storage, read> src: array<f32>;\n@group(0) @binding(1) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(2) var<uniform> p: array<vec4<u32>, 2>;{HEAD_1D}    let x = src[i];\n    dst[i] = {expression};\n}}"
            );
            gpu.run(&format!("map:{expression}"), &source, &[&x, &y], [xn as u32, 0, 0, 0, 0, 0, 0, 0], grid(xn)?)?;
            Ok(Value::Nil)
        }
        "zip" => {
            let expression = binary_expression(text(a, 1)?)?;
            let (first, second, dst) = (handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?, handle(a, 4, HKind::Plate)?);
            if dst == first || dst == second {
                return Err("cast: the output buffer must differ from the input buffers".into());
            }
            let (p, pn, q, qn) = pair(plates, first, second, id)?;
            let (y, yn) = buffer_of(plates, dst, id).map(|(b, n)| (b.clone(), n))?;
            if pn != yn || qn != yn {
                return Err("cast::zip: the buffers must have the same length".into());
            }
            let source = format!(
                "@group(0) @binding(0) var<storage, read> a: array<f32>;\n@group(0) @binding(1) var<storage, read> b: array<f32>;\n@group(0) @binding(2) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(3) var<uniform> p: array<vec4<u32>, 2>;{HEAD_1D}    dst[i] = {expression};\n}}"
            );
            gpu.run(&format!("zip:{expression}"), &source, &[&p, &q, &y], [yn as u32, 0, 0, 0, 0, 0, 0, 0], grid(yn)?)?;
            Ok(Value::Nil)
        }
        "saxpy" => {
            let (scalar, src, dst) = (num(a, 1)? as f32, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            if src == dst {
                return Err("cast: the output buffer must differ from the input buffers".into());
            }
            let (x, xn, y, yn) = pair(plates, src, dst, id)?;
            if xn != yn {
                return Err("cast::saxpy: the buffers must have the same length".into());
            }
            let source = format!(
                "@group(0) @binding(0) var<storage, read> src: array<f32>;\n@group(0) @binding(1) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(2) var<uniform> p: array<vec4<u32>, 2>;{HEAD_1D}    dst[i] = dst[i] + bitcast<f32>(p[0].y) * src[i];\n}}"
            );
            gpu.run("saxpy", &source, &[&x, &y], [xn as u32, word(scalar), 0, 0, 0, 0, 0, 0], grid(xn)?)?;
            Ok(Value::Nil)
        }
        "reduce" => {
            let (op, src) = (text(a, 1)?, handle(a, 2, HKind::Plate)?);
            let (identity, step) = match op {
                "sum" => ("0.0", "s[lid.x] + s[lid.x + stride]"),
                "min" => ("3.4028235e38", "min(s[lid.x], s[lid.x + stride])"),
                "max" => ("-3.4028235e38", "max(s[lid.x], s[lid.x + stride])"),
                other => return Err(format!("cast::reduce: the op must be sum, min or max, got `{other}`")),
            };
            let (buffer, length) = buffer_of(plates, src, id).map(|(b, n)| (b.clone(), n))?;
            if length == 0 {
                return Ok(Value::Num(match op {
                    "sum" => 0.0,
                    "min" => f64::INFINITY,
                    _ => f64::NEG_INFINITY,
                }));
            }
            let source = format!(
                "@group(0) @binding(0) var<storage, read> src: array<f32>;\n@group(0) @binding(1) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(2) var<uniform> p: array<vec4<u32>, 2>;\nvar<workgroup> s: array<f32, 256>;\n@compute @workgroup_size(256)\nfn main(@builtin(local_invocation_id) lid: vec3<u32>, @builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {{\n    let group = wid.x + wid.y * nwg.x;\n    let i = group * 256u + lid.x;\n    s[lid.x] = select({identity}, src[i], i < p[0].x);\n    workgroupBarrier();\n    var stride = 128u;\n    loop {{\n        if (stride == 0u) {{ break; }}\n        if (lid.x < stride) {{ s[lid.x] = {step}; }}\n        workgroupBarrier();\n        stride = stride / 2u;\n    }}\n    if (lid.x == 0u) {{ dst[group] = s[0]; }}\n}}"
            );
            let mut current = buffer;
            let mut count = length;
            while count > 1 {
                let groups = count.div_ceil(GROUP as usize);
                let next = storage(&gpu.device, groups);
                gpu.run(&format!("reduce:{op}"), &source, &[&current, &next], [count as u32, 0, 0, 0, 0, 0, 0, 0], grid(count)?)?;
                current = next;
                count = groups;
            }
            let data = gpu.read(&current, 1)?;
            Ok(Value::Num(f64::from(f32::from_le_bytes([data[0], data[1], data[2], data[3]]))))
        }
        "matmul" => {
            let (first, second, dst) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Plate)?, handle(a, 3, HKind::Plate)?);
            let (m, k, n) = (size(a, 4)?, size(a, 5)?, size(a, 6)?);
            if dst == first || dst == second {
                return Err("cast: the output buffer must differ from the input buffers".into());
            }
            let (p, pn, q, qn) = pair(plates, first, second, id)?;
            let (y, yn) = buffer_of(plates, dst, id).map(|(b, n)| (b.clone(), n))?;
            if pn != m * k || qn != k * n || yn != m * n {
                return Err(format!("cast::matmul: expected buffers of {}, {} and {} floats", m * k, k * n, m * n));
            }
            if m == 0 || n == 0 {
                return Ok(Value::Nil);
            }
            let (gx, gy) = (n.div_ceil(8), m.div_ceil(8));
            if gx > MAX_GROUPS as usize || gy > MAX_GROUPS as usize {
                return Err("cast::matmul: the matrix is too large to dispatch".into());
            }
            let source = "@group(0) @binding(0) var<storage, read> a: array<f32>;\n@group(0) @binding(1) var<storage, read> b: array<f32>;\n@group(0) @binding(2) var<storage, read_write> c: array<f32>;\n@group(0) @binding(3) var<uniform> p: array<vec4<u32>, 2>;\n@compute @workgroup_size(8, 8)\nfn main(@builtin(global_invocation_id) gid: vec3<u32>) {\n    let row = gid.y;\n    let col = gid.x;\n    let m = p[0].x;\n    let k = p[0].y;\n    let n = p[0].z;\n    if (row >= m || col >= n) { return; }\n    var acc = 0.0;\n    for (var t = 0u; t < k; t = t + 1u) {\n        acc = acc + a[row * k + t] * b[t * n + col];\n    }\n    c[row * n + col] = acc;\n}";
            gpu.run("matmul", source, &[&p, &q, &y], [m as u32, k as u32, n as u32, 0, 0, 0, 0, 0], (gx as u32, gy as u32))?;
            Ok(Value::Nil)
        }
        "blur" => {
            let (src, dst, width, height, radius) = (handle(a, 1, HKind::Plate)?, handle(a, 2, HKind::Plate)?, size(a, 3)?, size(a, 4)?, size(a, 5)?);
            if src == dst {
                return Err("cast: the output buffer must differ from the input buffers".into());
            }
            let (x, xn, y, yn) = pair(plates, src, dst, id)?;
            if xn != width * height || yn != xn {
                return Err(format!("cast::blur: both buffers must hold {width}x{height} floats"));
            }
            if width == 0 || height == 0 {
                return Ok(Value::Nil);
            }
            let (gx, gy) = (width.div_ceil(8), height.div_ceil(8));
            if gx > MAX_GROUPS as usize || gy > MAX_GROUPS as usize {
                return Err("cast::blur: the image is too large to dispatch".into());
            }
            let source = "@group(0) @binding(0) var<storage, read> src: array<f32>;\n@group(0) @binding(1) var<storage, read_write> dst: array<f32>;\n@group(0) @binding(2) var<uniform> p: array<vec4<u32>, 2>;\n@compute @workgroup_size(8, 8)\nfn main(@builtin(global_invocation_id) gid: vec3<u32>) {\n    let w = p[0].x;\n    let h = p[0].y;\n    let r = p[0].z;\n    let x = gid.x;\n    let y = gid.y;\n    if (x >= w || y >= h) { return; }\n    let top = select(y - r, 0u, y < r);\n    let bottom = min(y + r, h - 1u);\n    let left = select(x - r, 0u, x < r);\n    let right = min(x + r, w - 1u);\n    var sum = 0.0;\n    for (var yy = top; yy <= bottom; yy = yy + 1u) {\n        for (var xx = left; xx <= right; xx = xx + 1u) {\n            sum = sum + src[yy * w + xx];\n        }\n    }\n    dst[y * w + x] = sum / f32((bottom - top + 1u) * (right - left + 1u));\n}";
            gpu.run("blur", source, &[&x, &y], [width as u32, height as u32, radius as u32, 0, 0, 0, 0, 0], (gx as u32, gy as u32))?;
            Ok(Value::Nil)
        }
        other => Err(format!("unknown native function 'cast::{other}'")),
    }
}
