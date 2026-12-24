use std::collections::BTreeMap;
use std::time::Instant;

use super::args::{int, num, string, text};
use super::raw;
use crate::value::Value;

type R = Result<Value, String>;

struct Open {
    name: String,
    start: u64,
    children: u64,
    allocated: u64,
    children_allocated: u64,
}

#[derive(Default, Clone)]
struct Stat {
    calls: u64,
    total: u64,
    own: u64,
    allocated: u64,
}

pub struct Trace {
    manual: bool,
    ticks: u64,
    origin: Instant,
    stack: Vec<Open>,
    paths: BTreeMap<String, Stat>,
    counters: BTreeMap<String, f64>,
    budgets: BTreeMap<String, u64>,
    this_frame: BTreeMap<String, u64>,
    last_frame: BTreeMap<String, u64>,
    frames: u64,
    frame_start: u64,
    frame_sum: u64,
    frame_worst: u64,
    frame_last: u64,
    draws: u64,
    presents: u64,
    user_frames: u64,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            manual: false,
            ticks: 0,
            origin: Instant::now(),
            stack: Vec::new(),
            paths: BTreeMap::new(),
            counters: BTreeMap::new(),
            budgets: BTreeMap::new(),
            this_frame: BTreeMap::new(),
            last_frame: BTreeMap::new(),
            frames: 0,
            frame_start: 0,
            frame_sum: 0,
            frame_worst: 0,
            frame_last: 0,
            draws: 0,
            presents: 0,
            user_frames: 0,
        }
    }
}

impl Trace {
    fn now(&self) -> u64 {
        if self.manual {
            self.ticks
        } else {
            self.origin.elapsed().as_micros() as u64
        }
    }

    fn path(&self) -> String {
        self.stack.iter().map(|open| open.name.as_str()).collect::<Vec<_>>().join(";")
    }

    fn by_name(&self) -> BTreeMap<String, Stat> {
        let mut names: BTreeMap<String, Stat> = BTreeMap::new();
        for (path, stat) in &self.paths {
            let leaf = path.rsplit(';').next().unwrap_or(path).to_string();
            let entry = names.entry(leaf).or_default();
            entry.calls += stat.calls;
            entry.own += stat.own;
            entry.allocated += stat.allocated;
            if !path.contains(';') {
                entry.total += stat.total;
            } else {
                entry.total += stat.total;
            }
        }
        names
    }

    fn report(&self) -> String {
        let mut rows: Vec<(String, Stat)> = self.by_name().into_iter().collect();
        rows.sort_by(|a, b| b.1.own.cmp(&a.1.own).then_with(|| a.0.cmp(&b.0)));
        let mut out = String::from("span                          calls      total us        own us     alloc bytes\n");
        for (name, stat) in rows {
            out.push_str(&format!("{name:<28} {:>6} {:>13} {:>13} {:>15}\n", stat.calls, stat.total, stat.own, stat.allocated));
        }
        let average = if self.frames == 0 { 0 } else { self.frame_sum / self.frames };
        out.push_str(&format!("frames {} average {average} us worst {} us last {} us\n", self.frames, self.frame_worst, self.frame_last));
        for (name, value) in &self.counters {
            out.push_str(&format!("counter {name} = {value}\n"));
        }
        out.push_str(&format!("counter draw_calls = {}\ncounter presents = {}\n", self.draws, self.presents));
        out.push_str(&format!("memory live {} peak {}\n", raw::live_bytes(), raw::peak_bytes()));
        out
    }

    fn flame(&self) -> String {
        let mut out = String::new();
        for (path, stat) in &self.paths {
            if stat.own > 0 {
                out.push_str(&format!("{path} {}\n", stat.own));
            }
        }
        out
    }

    pub fn note_draw(&mut self) {
        self.draws += 1;
    }

    pub fn note_present(&mut self) {
        self.presents += 1;
        if self.user_frames == 0 {
            let _ = self.call("frame", &[]);
            self.user_frames = 0;
        }
    }

    pub fn span_enter(&mut self, name: &str) {
        let clean: String = name.chars().map(|c| if c == ';' || c == ' ' { '_' } else { c }).collect();
        let start = self.now();
        self.stack.push(Open { name: clean, start, children: 0, allocated: raw::allocated_bytes(), children_allocated: 0 });
    }

    pub fn span_leave(&mut self) {
        let _ = self.call("leave", &[]);
    }

    pub fn summary(&self) -> String {
        self.report()
    }

    pub fn folded(&self) -> String {
        self.flame()
    }

    pub fn call(&mut self, item: &str, a: &[Value]) -> R {
        match item {
            "clock" => {
                self.manual = match text(a, 0)? {
                    "manual" => true,
                    "real" => false,
                    other => return Err(format!("trace::clock: the mode must be `real` or `manual`, got `{other}`")),
                };
                Ok(Value::Nil)
            }
            "advance" => {
                if !self.manual {
                    return Err("trace::advance needs trace::clock(->mode:\"manual\")".into());
                }
                let micros = int(a, 0)?;
                self.ticks += u64::try_from(micros).map_err(|_| "trace::advance: the time must not be negative".to_string())?;
                Ok(Value::Nil)
            }
            "now" => Ok(Value::Num(self.now() as f64)),
            "enter" => {
                let name = text(a, 0)?;
                if name.contains(';') || name.contains(' ') {
                    return Err("trace::enter: a span name cannot contain spaces or `;`".into());
                }
                let start = self.now();
                self.stack.push(Open { name: name.to_string(), start, children: 0, allocated: raw::allocated_bytes(), children_allocated: 0 });
                Ok(Value::Nil)
            }
            "leave" => {
                let path = self.path();
                let now = self.now();
                let Some(open) = self.stack.pop() else {
                    return Err("trace::leave: there is no open span".into());
                };
                let duration = now.saturating_sub(open.start);
                let allocated = raw::allocated_bytes().saturating_sub(open.allocated);
                let stat = self.paths.entry(path).or_default();
                stat.calls += 1;
                stat.total += duration;
                stat.own += duration.saturating_sub(open.children);
                stat.allocated += allocated.saturating_sub(open.children_allocated);
                if let Some(parent) = self.stack.last_mut() {
                    parent.children += duration;
                    parent.children_allocated += allocated;
                }
                if !self.stack.iter().any(|enclosing| enclosing.name == open.name) {
                    *self.this_frame.entry(open.name).or_insert(0) += duration;
                }
                Ok(Value::Nil)
            }
            "count" => {
                *self.counters.entry(text(a, 0)?.to_string()).or_insert(0.0) += num(a, 1)?;
                Ok(Value::Nil)
            }
            "counter" => Ok(Value::Num(match text(a, 0)? {
                "draw_calls" => self.draws as f64,
                "presents" => self.presents as f64,
                name => self.counters.get(name).copied().unwrap_or(0.0),
            })),
            "budget" => {
                let micros = int(a, 1)?;
                self.budgets.insert(text(a, 0)?.to_string(), u64::try_from(micros).map_err(|_| "trace::budget: the budget must not be negative".to_string())?);
                Ok(Value::Nil)
            }
            "frame" => {
                self.user_frames += 1;
                let now = self.now();
                if self.frames > 0 || self.frame_start > 0 || now > 0 {
                    let length = now.saturating_sub(self.frame_start);
                    if self.frames > 0 || self.frame_start > 0 {
                        self.frame_sum += length;
                        self.frame_worst = self.frame_worst.max(length);
                        self.frame_last = length;
                    }
                }
                self.frames += 1;
                self.frame_start = now;
                self.last_frame = std::mem::take(&mut self.this_frame);
                Ok(Value::Nil)
            }
            "frames" => Ok(Value::Num(self.frames as f64)),
            "frame_micros" => Ok(Value::Num(self.frame_last as f64)),
            "worst_micros" => Ok(Value::Num(self.frame_worst as f64)),
            "micros" => Ok(Value::Num(self.last_frame.get(text(a, 0)?).copied().unwrap_or(0) as f64)),
            "exceeded" => {
                let name = text(a, 0)?;
                let budget = self.budgets.get(name).ok_or_else(|| format!("trace::exceeded: no budget was set for `{name}`"))?;
                Ok(Value::Bool(self.last_frame.get(name).copied().unwrap_or(0) > *budget))
            }
            "memory" => Ok(Value::Num(raw::live_bytes() as f64)),
            "peak" => Ok(Value::Num(raw::peak_bytes() as f64)),
            "reset_peak" => {
                raw::reset_peak();
                Ok(Value::Nil)
            }
            "allocations" => Ok(Value::Num(raw::allocation_count() as f64)),
            "allocated" => Ok(Value::Num(raw::allocated_bytes() as f64)),
            "report" => Ok(string(self.report())),
            "flame" => Ok(string(self.flame())),
            "reset" => {
                let manual = self.manual;
                let ticks = self.ticks;
                *self = Trace::default();
                self.manual = manual;
                self.ticks = ticks;
                Ok(Value::Nil)
            }
            other => Err(format!("unknown native function 'trace::{other}'")),
        }
    }
}
