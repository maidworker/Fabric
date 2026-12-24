use super::brew::{Stamp, Color, Texture};
use super::state::Slab;
use crate::types::HKind;
use super::ffi::Ffi;
use super::fs::Fs;
use super::world::World;
use super::WindowId;
use crate::natives::Native;
use crate::value::Value;
use std::path::Path;

const COORDINATE_LIMIT: f64 = 1_000_000.0;

fn number(args: &[Value], index: usize) -> Result<f64, String> {
    match args.get(index) {
        Some(Value::Num(n)) => Ok(*n),
        _ => Err(format!("argument {} must be a number", index + 1)),
    }
}

fn text(args: &[Value], index: usize) -> Result<&str, String> {
    match args.get(index) {
        Some(Value::Text(t)) => Ok(t),
        _ => Err(format!("argument {} must be a string", index + 1)),
    }
}

fn flag(args: &[Value], index: usize) -> Result<bool, String> {
    match args.get(index) {
        Some(Value::Bool(b)) => Ok(*b),
        _ => Err(format!("argument {} must be a bool", index + 1)),
    }
}

fn window(args: &[Value], index: usize) -> Result<WindowId, String> {
    match args.get(index) {
        Some(Value::Window(id)) => Ok(*id),
        _ => Err(format!("argument {} must be an ink::Window", index + 1)),
    }
}

fn frame(args: &[Value], index: usize) -> Result<(WindowId, u64), String> {
    match args.get(index) {
        Some(Value::Frame { window, serial }) => Ok((*window, *serial)),
        _ => Err(format!("argument {} must be a brew::Frame", index + 1)),
    }
}

fn active_frame(scopes: &[Value], name: &str) -> Result<(WindowId, u64), String> {
    scopes
        .iter()
        .rev()
        .find_map(|value| match value {
            Value::Frame { window, serial } => Some((*window, *serial)),
            _ => None,
        })
        .ok_or_else(|| format!("{name} executed without an active Frame capability"))
}

fn coordinate(name: &str, value: f64) -> Result<i64, String> {
    if !value.is_finite() || value.abs() > COORDINATE_LIMIT {
        return Err(format!("{name} must be a finite number within ±{COORDINATE_LIMIT}, got {value}"));
    }
    Ok(value.floor() as i64)
}

fn size(name: &str, value: f64) -> Result<i64, String> {
    let value = coordinate(name, value)?;
    if value < 0 {
        return Err(format!("{name} must not be negative, got {value}"));
    }
    Ok(value)
}

fn channel(name: &str, value: f64, max: f64) -> Result<u32, String> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > max {
        return Err(format!("{name} must be a whole number between 0 and {max}, got {value}"));
    }
    Ok(value as u32)
}

fn color(args: &[Value], color_index: usize, alpha_index: usize) -> Result<Color, String> {
    let rgb = channel("color", number(args, color_index)?, 16_777_215.0)?;
    let alpha = channel("alpha", number(args, alpha_index)?, 255.0)?;
    Ok(Color::rgba((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, alpha as u8))
}

pub fn call(world: &mut World, textures: &Slab<Texture>, native: Native, args: Vec<Value>, scopes: &[Value]) -> Result<Value, String> {
    let name = native.name();
    let args = args.as_slice();
    Ok(match name {
        "eng::poll" => Value::Num(world.poll()? as f64),
        "eng::next" => Value::Bool(world.next(window(args, 0)?)?),
        "eng::kind" => Value::Text(world.kind(window(args, 0)?)?.into()),
        "eng::key" => Value::Text(world.key(window(args, 0)?)?.into()),
        "eng::pressed" => Value::Bool(world.pressed(window(args, 0)?)?),
        "eng::x" => Value::Num(world.x(window(args, 0)?)?),
        "eng::y" => Value::Num(world.y(window(args, 0)?)?),
        "eng::running" => Value::Bool(world.running()),
        "eng::stop" => {
            world.stop();
            Value::Nil
        }
        "eng::frames" => Value::Num(world.frames() as f64),
        "eng::post" => {
            world.post(window(args, 0)?, text(args, 1)?, text(args, 2)?, flag(args, 3)?, number(args, 4)?, number(args, 5)?)?;
            Value::Nil
        }
        "ink::open" => {
            Value::Window(world.open(text(args, 0)?, number(args, 1)?, number(args, 2)?, flag(args, 3)?)?)
        }
        "ink::frame" => {
            let id = window(args, 0)?;
            Value::Frame { window: id, serial: world.lend_frame(id)? }
        }
        "ink::present" => {
            let id = window(args, 0)?;
            let (owner, serial) = frame(args, 1)?;
            if owner != id {
                return Err(format!("frame belongs to window #{}, not window #{}", owner.index(), id.index()));
            }
            world.present(id, serial)?;
            Value::Nil
        }
        "ink::redraw" => {
            world.redraw(window(args, 0)?)?;
            Value::Nil
        }
        "ink::resize" => {
            world.resize(window(args, 0)?, number(args, 1)?, number(args, 2)?)?;
            Value::Nil
        }
        "ink::set_title" => {
            world.set_title(window(args, 0)?, text(args, 1)?)?;
            Value::Nil
        }
        "ink::title" => Value::Text(world.title(window(args, 0)?)?.into()),
        "ink::width" => Value::Num(f64::from(world.extent(window(args, 0)?)?.width)),
        "ink::height" => Value::Num(f64::from(world.extent(window(args, 0)?)?.height)),
        "ink::resizable" => Value::Bool(world.resizable(window(args, 0)?)?),
        "ink::frames" => Value::Num(world.presented(window(args, 0)?)? as f64),
        "ink::close" => {
            world.close(window(args, 0)?)?;
            Value::Nil
        }
        "brew::clear" => {
            let (id, serial) = active_frame(scopes, name)?;
            let paint = color(args, 0, 1)?;
            world.with_frame(id, serial, |frame| {
                let extent = frame.extent();
                if paint.a == 255 {
                    frame.clear(paint);
                } else {
                    frame.fill_rect(0, 0, i64::from(extent.width), i64::from(extent.height), paint);
                }
            })?;
            Value::Nil
        }
        "brew::pixel" => {
            let (id, serial) = active_frame(scopes, name)?;
            let (x, y) = (coordinate("x", number(args, 0)?)?, coordinate("y", number(args, 1)?)?);
            let paint = color(args, 2, 3)?;
            world.with_frame(id, serial, |frame| frame.blend(x, y, paint))?;
            Value::Nil
        }
        "brew::draw" => {
            let (id, serial) = active_frame(scopes, name)?;
            let (x, y) = (coordinate("x", number(args, 0)?)?, coordinate("y", number(args, 1)?)?);
            let (width, height) = (size("width", number(args, 2)?)?, size("height", number(args, 3)?)?);
            let paint = color(args, 4, 5)?;
            world.with_frame(id, serial, |frame| frame.fill_rect(x, y, width, height, paint))?;
            Value::Nil
        }
        "brew::line" => {
            let (id, serial) = active_frame(scopes, name)?;
            let x1 = coordinate("x1", number(args, 0)?)?;
            let y1 = coordinate("y1", number(args, 1)?)?;
            let x2 = coordinate("x2", number(args, 2)?)?;
            let y2 = coordinate("y2", number(args, 3)?)?;
            let paint = color(args, 4, 5)?;
            world.with_frame(id, serial, |frame| frame.line(x1, y1, x2, y2, paint))?;
            Value::Nil
        }
        "brew::stamp" => {
            let (id, serial) = active_frame(scopes, name)?;
            let texture_id = match args.first() {
                Some(Value::Handle(HKind::Texture, id)) => *id,
                _ => return Err("argument 1 must be a brew::Texture".into()),
            };
            let texture = textures.peek(texture_id, HKind::Texture)?;
            let whole = |label: &str, index: usize| -> Result<i64, String> {
                let n = number(&args, index)?;
                if !n.is_finite() || n.fract() != 0.0 || n.abs() > COORDINATE_LIMIT {
                    return Err(format!("{label} must be a whole number within ±{COORDINATE_LIMIT}, got {n}"));
                }
                Ok(n as i64)
            };
            let (source_x, source_y) = (whole("src_x", 1)?, whole("src_y", 2)?);
            let (source_width, source_height) = (whole("src_w", 3)?, whole("src_h", 4)?);
            let (x, y) = (whole("dst_x", 5)?, whole("dst_y", 6)?);
            let (width, height) = (whole("dst_w", 7)?, whole("dst_h", 8)?);
            if source_width < 0 || source_height < 0 || width < 0 || height < 0 {
                return Err("brew::stamp: widths and heights must not be negative".into());
            }
            if source_x < 0
                || source_y < 0
                || source_x + source_width > i64::from(texture.width)
                || source_y + source_height > i64::from(texture.height)
            {
                return Err(format!(
                    "brew::stamp: source rectangle {source_width}x{source_height} at ({source_x}, {source_y}) is outside the {}x{} texture",
                    texture.width, texture.height
                ));
            }
            let tint = color(&args, 9, 10)?;
            let job = Stamp { source_x, source_y, source_width, source_height, x, y, width, height, tint };
            world.with_frame(id, serial, |frame| frame.stamp(texture, &job))?;
            Value::Nil
        }
        "brew::sample" => {
            let (id, serial) = active_frame(scopes, name)?;
            let (x, y) = (coordinate("x", number(args, 0)?)?, coordinate("y", number(args, 1)?)?);
            let found = world.with_frame(id, serial, |frame| {
                u32::try_from(x).ok().zip(u32::try_from(y).ok()).and_then(|(x, y)| frame.pixel(x, y))
            })?;
            match found {
                Some(p) => Value::Num(f64::from((u32::from(p.r) << 16) | (u32::from(p.g) << 8) | u32::from(p.b))),
                None => return Err(format!("pixel ({x}, {y}) is outside the frame")),
            }
        }
        "react::due" => Value::Bool(world.due(window(args, 0)?)?),
        other => return Err(format!("{other} is not a host native")),
    })
}

pub fn call_fs(fs: &mut Fs, native: Native, args: Vec<Value>, base: &Path) -> Result<Value, String> {
    let name = native.name();
    if name == "fs::open" {
        let write = flag(&args, 1)?;
        let create = flag(&args, 2)?;
        return Ok(Value::Dir(fs.open(text(&args, 0)?, write, create, base)?));
    }
    let dir = match args.first() {
        Some(Value::Dir(id)) => *id,
        _ => return Err(format!("{name}: argument 1 must be an fs::Dir")),
    };
    Ok(match name {
        "fs::narrow" => Value::Dir(fs.narrow(dir, text(&args, 1)?, flag(&args, 2)?)?),
        "fs::close" => {
            fs.close(dir)?;
            Value::Nil
        }
        "fs::read" => Value::Text(fs.read(dir, text(&args, 1)?)?.into()),
        "fs::write" => {
            fs.write(dir, text(&args, 1)?, text(&args, 2)?)?;
            Value::Bool(true)
        }
        "fs::append" => {
            fs.append(dir, text(&args, 1)?, text(&args, 2)?)?;
            Value::Bool(true)
        }
        "fs::exists" => Value::Bool(fs.exists(dir, text(&args, 1)?)?),
        "fs::is_file" => Value::Bool(fs.is_file(dir, text(&args, 1)?)?),
        "fs::is_dir" => Value::Bool(fs.is_dir(dir, text(&args, 1)?)?),
        "fs::mkdir" => {
            fs.mkdir(dir, text(&args, 1)?)?;
            Value::Bool(true)
        }
        "fs::list" => Value::Text(fs.list(dir, text(&args, 1)?)?.into()),
        "fs::delete" => {
            fs.delete(dir, text(&args, 1)?)?;
            Value::Bool(true)
        }
        "fs::copy" => {
            fs.copy(dir, text(&args, 1)?, text(&args, 2)?)?;
            Value::Bool(true)
        }
        "fs::move" => {
            fs.rename(dir, text(&args, 1)?, text(&args, 2)?)?;
            Value::Bool(true)
        }
        "fs::walk" => Value::Text(fs.walk(dir, text(&args, 1)?)?.into()),
        "fs::size" => Value::Num(fs.size(dir, text(&args, 1)?)? as f64),
        "fs::modified" => Value::Num(fs.modified(dir, text(&args, 1)?)?),
        other => return Err(format!("unknown native function '{other}'")),
    })
}

pub fn call_ffi(ffi: &Ffi, native: Native, args: Vec<Value>, lengths: &[Option<usize>], base: &Path) -> Result<Value, String> {
    match native.name() {
        "bridge::open" => Ok(Value::Lib(ffi.open(text(&args, 0)?, base)?)),
        "bridge::call" => {
            let lib = match args.first() {
                Some(Value::Lib(id)) => *id,
                _ => return Err("argument 1 must be an bridge::Lib".into()),
            };
            ffi.call(lib, text(&args, 1)?, &args[2..], lengths.get(2..).unwrap_or(&[]))
        }
        "bridge::close" => {
            let lib = match args.first() {
                Some(Value::Lib(id)) => *id,
                _ => return Err("argument 1 must be an bridge::Lib".into()),
            };
            ffi.close(lib)?;
            Ok(Value::Nil)
        }
        "bridge::symbol" => match args.first() {
            Some(Value::Lib(id)) => ffi.symbol(*id, text(&args, 1)?),
            _ => Err("argument 1 must be an bridge::Lib".into()),
        },
        "bridge::peek" => ffi.peek(&args),
        "bridge::poke" => ffi.poke(&args),
        "bridge::callback" => ffi.callback(text(&args, 0)?, args.get(1).ok_or("bridge::callback needs a function")?),
        "bridge::callback_free" => ffi.release_callback(args.first().ok_or("bridge::callback_free needs an address")?),
        other => Err(format!("unknown native function '{other}'")),
    }
}
