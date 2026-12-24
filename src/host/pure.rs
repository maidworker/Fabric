use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::args::{int, num, size, string, text};
use crate::value::{show, Value};

type R = Result<Value, String>;

pub fn handles(name: &str) -> bool {
    let Some((namespace, item)) = name.split_once("::") else { return false };
    match namespace {
        "calc" => !item.starts_with("rng"),
        "clock" | "path" | "json" => true,
        "simd" => !item.starts_with("load") && item != "store",
        "str" => !matches!(item, "split" | "join"),
        _ => false,
    }
}

pub fn call(name: &str, args: &[Value]) -> R {
    let (namespace, item) = name.split_once("::").ok_or_else(|| format!("unknown native function '{name}'"))?;
    match namespace {
        "calc" => calc(item, args),
        "clock" => clock(item, args),
        "path" => path(item, args),
        "str" => strings(item, args),
        "json" => json(item, args),
        "simd" => crate::simd::call(item, args),
        _ => Err(format!("unknown native function '{name}'")),
    }
}

fn calc(item: &str, a: &[Value]) -> R {
    let x = || num(a, 0);
    let y = || num(a, 1);
    Ok(Value::Num(match item {
        "pi" => std::f64::consts::PI,
        "tau" => std::f64::consts::TAU,
        "e" => std::f64::consts::E,
        "infinity" => f64::INFINITY,
        "nan" => f64::NAN,
        "sin" => x()?.sin(),
        "cos" => x()?.cos(),
        "tan" => x()?.tan(),
        "asin" => x()?.asin(),
        "acos" => x()?.acos(),
        "atan" => x()?.atan(),
        "atan2" => x()?.atan2(y()?),
        "sinh" => x()?.sinh(),
        "cosh" => x()?.cosh(),
        "tanh" => x()?.tanh(),
        "sqrt" => x()?.sqrt(),
        "cbrt" => x()?.cbrt(),
        "pow" => x()?.powf(y()?),
        "exp" => x()?.exp(),
        "ln" => x()?.ln(),
        "log" => x()?.ln() / y()?.ln(),
        "log2" => x()?.log2(),
        "log10" => x()?.log10(),
        "floor" => x()?.floor(),
        "ceil" => x()?.ceil(),
        "round" => x()?.round(),
        "trunc" => x()?.trunc(),
        "fract" => x()?.fract(),
        "abs" => x()?.abs(),
        "sign" => {
            let v = x()?;
            if v == 0.0 { 0.0 } else { v.signum() }
        }
        "min" => x()?.min(y()?),
        "max" => x()?.max(y()?),
        "clamp" => {
            let (low, high) = (y()?, num(a, 2)?);
            if low > high {
                return Err(format!("calc::clamp: low ({low}) is greater than high ({high})"));
            }
            x()?.clamp(low, high)
        }
        "lerp" => {
            let (from, to, t) = (x()?, y()?, num(a, 2)?);
            from + (to - from) * t
        }
        "inverse_lerp" => {
            let (from, to, v) = (x()?, y()?, num(a, 2)?);
            if from == to { 0.0 } else { (v - from) / (to - from) }
        }
        "smoothstep" => {
            let (e0, e1, v) = (x()?, y()?, num(a, 2)?);
            if e0 == e1 {
                return Err("calc::smoothstep: the edges must differ".into());
            }
            let t = ((v - e0) / (e1 - e0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        "hypot" => x()?.hypot(y()?),
        "radians" => x()?.to_radians(),
        "degrees" => x()?.to_degrees(),
        "is_nan" => return Ok(Value::Bool(x()?.is_nan())),
        other => return Err(format!("unknown native function 'calc::{other}'")),
    }))
}

fn start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn monotonic_ns() -> f64 {
    start().elapsed().as_nanos() as f64 + 1.0
}

fn clock(item: &str, a: &[Value]) -> R {
    Ok(Value::Num(match item {
        "monotonic_ns" => monotonic_ns(),
        "wall_ms" => SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0),
        "sleep" => {
            let ms = num(a, 0)?;
            if !ms.is_finite() || ms < 0.0 {
                return Err("clock::sleep: milliseconds must be a finite, non-negative number".into());
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(ms / 1000.0));
            return Ok(Value::Nil);
        }
        "elapsed_ms" => (monotonic_ns() - num(a, 0)?) / 1e6,
        "delta_seconds" => (monotonic_ns() - num(a, 0)?) / 1e9,
        "deadline" => monotonic_ns() + num(a, 0)? * 1e6,
        "expired" => return Ok(Value::Bool(monotonic_ns() >= num(a, 0)?)),
        other => return Err(format!("unknown native function 'clock::{other}'")),
    }))
}

fn split_path(path: &str) -> (bool, Vec<String>) {
    let unified = path.replace('\\', "/");
    let absolute = unified.starts_with('/');
    let mut parts: Vec<String> = Vec::new();
    for part in unified.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..".into());
                }
            }
            other => parts.push(other.to_string()),
        }
    }
    (absolute, parts)
}

fn rebuild(absolute: bool, parts: &[String]) -> String {
    let body = parts.join("/");
    match (absolute, body.is_empty()) {
        (true, _) => format!("/{body}"),
        (false, true) => ".".into(),
        (false, false) => body,
    }
}

fn path(item: &str, a: &[Value]) -> R {
    let given = text(a, 0)?;
    let (absolute, parts) = split_path(given);
    Ok(match item {
        "join" => {
            let right = text(a, 1)?;
            if right.starts_with('/') || right.starts_with('\\') || given.is_empty() {
                string(right)
            } else if right.is_empty() {
                string(given)
            } else {
                string(format!("{}/{}", given.trim_end_matches(['/', '\\']), right))
            }
        }
        "parent" => match parts.split_last() {
            Some((_, rest)) if !rest.is_empty() || absolute => string(rebuild(absolute, rest)),
            _ => string(if absolute { "/" } else { "" }),
        },
        "file_name" => string(parts.last().map(String::as_str).filter(|p| *p != "..").unwrap_or("")),
        "stem" => {
            let name = parts.last().map(String::as_str).filter(|p| *p != "..").unwrap_or("");
            string(match name.rfind('.') {
                Some(dot) if dot > 0 => &name[..dot],
                _ => name,
            })
        }
        "extension" => {
            let name = parts.last().map(String::as_str).unwrap_or("");
            string(match name.rfind('.') {
                Some(dot) if dot > 0 => &name[dot + 1..],
                _ => "",
            })
        }
        "with_extension" => {
            let extension = text(a, 1)?.trim_start_matches('.');
            let mut parts = parts;
            let Some(last) = parts.last_mut() else { return Err("path::with_extension: the path has no file name".into()) };
            let stem = match last.rfind('.') {
                Some(dot) if dot > 0 => last[..dot].to_string(),
                _ => last.clone(),
            };
            *last = if extension.is_empty() { stem } else { format!("{stem}.{extension}") };
            string(rebuild(absolute, &parts))
        }
        "normalize" => string(rebuild(absolute, &parts)),
        "is_absolute" => Value::Bool(absolute),
        "components" => {
            let mut all = Vec::new();
            if absolute {
                all.push("/".to_string());
            }
            all.extend(parts);
            string(all.join("\n"))
        }
        other => return Err(format!("unknown native function 'path::{other}'")),
    })
}

fn char_range(t: &str, start: i64, end: i64) -> String {
    let count = t.chars().count() as i64;
    let from = start.clamp(0, count);
    let to = end.clamp(from, count);
    t.chars().skip(from as usize).take((to - from) as usize).collect()
}

fn strings(item: &str, a: &[Value]) -> R {
    if item == "format" {
        return format(a);
    }
    Ok(match item {
        "length_bytes" => Value::Num(text(a, 0)?.len() as f64),
        "length_chars" => Value::Num(text(a, 0)?.chars().count() as f64),
        "slice" => string(char_range(text(a, 0)?, int(a, 1)?, int(a, 2)?)),
        "find" => {
            let (t, needle) = (text(a, 0)?, text(a, 1)?);
            let from = int(a, 2)?.max(0) as usize;
            let skipped: usize = t.chars().take(from).map(char::len_utf8).sum();
            match t[skipped.min(t.len())..].find(needle) {
                Some(offset) => Value::Num((t[..skipped + offset].chars().count()) as f64),
                None => Value::Num(-1.0),
            }
        }
        "contains" => Value::Bool(text(a, 0)?.contains(text(a, 1)?)),
        "starts_with" => Value::Bool(text(a, 0)?.starts_with(text(a, 1)?)),
        "ends_with" => Value::Bool(text(a, 0)?.ends_with(text(a, 1)?)),
        "replace" => {
            let from = text(a, 1)?;
            if from.is_empty() {
                return Err("str::replace: `from` must not be empty".into());
            }
            string(text(a, 0)?.replace(from, text(a, 2)?))
        }
        "upper" => string(text(a, 0)?.to_uppercase()),
        "lower" => string(text(a, 0)?.to_lowercase()),
        "trim" => string(text(a, 0)?.trim()),
        "trim_start" => string(text(a, 0)?.trim_start()),
        "trim_end" => string(text(a, 0)?.trim_end()),
        "repeat" => {
            let count = size(a, 1)?;
            let t = text(a, 0)?;
            if t.len().saturating_mul(count) > 64 * 1024 * 1024 {
                return Err("str::repeat: the result would exceed 64 MiB".into());
            }
            string(t.repeat(count))
        }
        "reverse" => string(text(a, 0)?.chars().rev().collect::<String>()),
        "char_at" => {
            let index = size(a, 1)?;
            match text(a, 0)?.chars().nth(index) {
                Some(c) => string(c.to_string()),
                None => return Err(format!("str::char_at: index {index} is outside the string")),
            }
        }
        "byte_at" => {
            let index = size(a, 1)?;
            match text(a, 0)?.as_bytes().get(index) {
                Some(byte) => Value::Num(f64::from(*byte)),
                None => return Err(format!("str::byte_at: byte {index} is outside the string of {} bytes", text(a, 0)?.len())),
            }
        }
        "point" | "point_width" => {
            let (source, offset) = (text(a, 0)?, size(a, 1)?);
            let found = source.get(offset..).and_then(|rest| rest.chars().next());
            match found {
                Some(c) if item == "point" => Value::Num(f64::from(u32::from(c))),
                Some(c) => Value::Num(c.len_utf8() as f64),
                None => {
                    return Err(format!(
                        "str::{item}: byte offset {offset} is not the start of a character in a string of {} bytes",
                        source.len()
                    ))
                }
            }
        }
        "codepoint" => {
            let index = size(a, 1)?;
            match text(a, 0)?.chars().nth(index) {
                Some(c) => Value::Num(f64::from(u32::from(c))),
                None => return Err(format!("str::codepoint: index {index} is outside the string")),
            }
        }
        "from_codepoint" => {
            let code = u32::try_from(int(a, 0)?).ok().and_then(char::from_u32);
            match code {
                Some(c) => string(c.to_string()),
                None => return Err("str::from_codepoint: not a valid Unicode scalar value".into()),
            }
        }
        "compare" => Value::Num(match text(a, 0)?.cmp(text(a, 1)?) {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 1.0,
        }),
        "from_number" => {
            let (value, decimals) = (num(a, 0)?, int(a, 1)?);
            if decimals < 0 {
                string(show(&Value::Num(value)))
            } else {
                string(format!("{value:.*}", decimals.min(100) as usize))
            }
        }
        "to_number" => match text(a, 0)?.trim().parse::<f64>() {
            Ok(n) if n.is_finite() => Value::Num(n),
            _ => Value::Nil,
        },
        "hex" => {
            let value = int(a, 0)?;
            let width = size(a, 1)?;
            let value = u64::try_from(value).map_err(|_| "str::hex: the value must not be negative".to_string())?;
            string(format!("{value:0width$x}"))
        }
        other => return Err(format!("unknown native function 'str::{other}'")),
    })
}

struct Spec {
    fill: char,
    align: Option<char>,
    zero: bool,
    width: usize,
    precision: Option<usize>,
    kind: char,
}

fn parse_spec(spec: &str) -> Result<Spec, String> {
    let chars: Vec<char> = spec.chars().collect();
    let mut at = 0;
    let mut out = Spec { fill: ' ', align: None, zero: false, width: 0, precision: None, kind: ' ' };
    if chars.len() >= 2 && matches!(chars[1], '<' | '>' | '^') {
        out.fill = chars[0];
        out.align = Some(chars[1]);
        at = 2;
    } else if !chars.is_empty() && matches!(chars[0], '<' | '>' | '^') {
        out.align = Some(chars[0]);
        at = 1;
    }
    if chars.get(at) == Some(&'0') {
        out.zero = true;
        at += 1;
    }
    let mut width = String::new();
    while let Some(c) = chars.get(at).filter(|c| c.is_ascii_digit()) {
        width.push(*c);
        at += 1;
    }
    out.width = width.parse().unwrap_or(0);
    if chars.get(at) == Some(&'.') {
        at += 1;
        let mut digits = String::new();
        while let Some(c) = chars.get(at).filter(|c| c.is_ascii_digit()) {
            digits.push(*c);
            at += 1;
        }
        out.precision = Some(digits.parse().map_err(|_| format!("str::format: bad precision in `{{:{spec}}}`"))?);
    }
    if let Some(c) = chars.get(at) {
        if !matches!(c, 'x' | 'X' | 'b' | 'o' | 'e') {
            return Err(format!("str::format: unknown format `{{:{spec}}}`"));
        }
        out.kind = *c;
        at += 1;
    }
    if at != chars.len() {
        return Err(format!("str::format: unknown format `{{:{spec}}}`"));
    }
    Ok(out)
}

fn render(value: &Value, spec: &Spec) -> Result<String, String> {
    let mut body = match (value, spec.kind) {
        (Value::Num(n), 'x' | 'X' | 'b' | 'o') => {
            if n.fract() != 0.0 || *n < 0.0 || *n > 9_007_199_254_740_992.0 {
                return Err(format!("str::format: `{n}` cannot be written in base notation"));
            }
            let n = *n as u64;
            match spec.kind {
                'x' => format!("{n:x}"),
                'X' => format!("{n:X}"),
                'b' => format!("{n:b}"),
                _ => format!("{n:o}"),
            }
        }
        (Value::Num(n), 'e') => format!("{n:e}"),
        (Value::Num(n), _) => match spec.precision {
            Some(p) => format!("{n:.p$}"),
            None => show(value),
        },
        (other, _) => {
            let shown = show(other);
            match spec.precision {
                Some(p) => shown.chars().take(p).collect(),
                None => shown,
            }
        }
    };
    let length = body.chars().count();
    if length < spec.width {
        let pad = spec.width - length;
        let numeric = matches!(value, Value::Num(_));
        if spec.zero && numeric {
            let negative = body.starts_with('-');
            let digits = body.trim_start_matches('-').to_string();
            body = format!("{}{}{}", if negative { "-" } else { "" }, "0".repeat(pad), digits);
        } else {
            let align = spec.align.unwrap_or(if numeric { '>' } else { '<' });
            let fill = |n: usize| spec.fill.to_string().repeat(n);
            body = match align {
                '<' => format!("{body}{}", fill(pad)),
                '>' => format!("{}{body}", fill(pad)),
                _ => format!("{}{body}{}", fill(pad / 2), fill(pad - pad / 2)),
            };
        }
    }
    Ok(body)
}

fn format(a: &[Value]) -> R {
    let template = text(a, 0)?;
    let rest = &a[1..];
    let mut out = String::new();
    let mut next = 0usize;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut field = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => field.push(c),
                        None => return Err("str::format: unclosed `{` in the template".into()),
                    }
                }
                let (position, spec) = match field.split_once(':') {
                    Some((position, spec)) => (position, spec),
                    None => (field.as_str(), ""),
                };
                let index = if position.is_empty() {
                    next += 1;
                    next - 1
                } else {
                    position.parse::<usize>().map_err(|_| format!("str::format: `{{{field}}}` is not a valid field"))?
                };
                let value = rest
                    .get(index)
                    .ok_or_else(|| format!("str::format: the template uses argument {index} but only {} were given", rest.len()))?;
                out.push_str(&render(value, &parse_spec(spec)?)?);
            }
            '}' => return Err("str::format: unmatched `}` in the template".into()),
            other => out.push(other),
        }
    }
    Ok(string(out))
}

fn parse_json(source: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(source).map_err(|error| format!("json: invalid JSON: {error}"))
}

fn walk<'a>(root: &'a serde_json::Value, path: &str) -> Result<&'a serde_json::Value, String> {
    let mut current = root;
    let mut chars = path.chars().peekable();
    let mut first = true;
    while chars.peek().is_some() {
        match chars.peek() {
            Some('[') => {
                chars.next();
                let mut digits = String::new();
                loop {
                    match chars.next() {
                        Some(']') => break,
                        Some(c) => digits.push(c),
                        None => return Err(format!("json: unclosed `[` in path `{path}`")),
                    }
                }
                let index: usize = digits.parse().map_err(|_| format!("json: `[{digits}]` is not an index"))?;
                current = current.get(index).ok_or_else(|| format!("json: index {index} does not exist"))?;
            }
            _ => {
                if !first {
                    if chars.next() != Some('.') {
                        return Err(format!("json: malformed path `{path}`"));
                    }
                }
                let mut key = String::new();
                while let Some(c) = chars.peek() {
                    if *c == '.' || *c == '[' {
                        break;
                    }
                    key.push(*c);
                    chars.next();
                }
                current = current.get(&key).ok_or_else(|| format!("json: key `{key}` does not exist"))?;
            }
        }
        first = false;
    }
    Ok(current)
}

fn json(item: &str, a: &[Value]) -> R {
    let source = text(a, 0)?;
    if item == "valid" {
        return Ok(Value::Bool(serde_json::from_str::<serde_json::Value>(source).is_ok()));
    }
    if item == "quote" {
        return Ok(string(serde_json::Value::String(source.to_string()).to_string()));
    }
    let root = parse_json(source)?;
    if item == "has" {
        return Ok(Value::Bool(walk(&root, text(a, 1)?).is_ok()));
    }
    match item {
        "minify" => Ok(string(root.to_string())),
        "pretty" => {
            let indent = size(a, 1)?.min(16);
            let pretty = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
            let lines: Vec<String> = pretty
                .lines()
                .map(|line| {
                    let spaces = line.len() - line.trim_start_matches(' ').len();
                    format!("{}{}", " ".repeat(spaces / 2 * indent), line.trim_start_matches(' '))
                })
                .collect();
            Ok(string(lines.join("\n")))
        }
        "get" | "length" | "keys" => {
            let node = walk(&root, text(a, 1)?)?;
            match item {
                "get" => Ok(match node {
                    serde_json::Value::Null => Value::Nil,
                    serde_json::Value::Bool(b) => Value::Bool(*b),
                    serde_json::Value::Number(n) => Value::Num(n.as_f64().unwrap_or(f64::NAN)),
                    serde_json::Value::String(s) => string(s.clone()),
                    other => string(other.to_string()),
                }),
                "length" => Ok(Value::Num(match node {
                    serde_json::Value::Array(items) => items.len(),
                    serde_json::Value::Object(map) => map.len(),
                    serde_json::Value::String(s) => s.chars().count(),
                    _ => return Err("json::length: the value is not an array, object or string".into()),
                } as f64)),
                _ => match node {
                    serde_json::Value::Object(map) => {
                        let mut keys: Vec<&String> = map.keys().collect();
                        keys.sort();
                        Ok(string(keys.into_iter().cloned().collect::<Vec<_>>().join("\n")))
                    }
                    _ => Err("json::keys: the value is not an object".into()),
                },
            }
        }
        other => Err(format!("unknown native function 'json::{other}'")),
    }
}
