use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{fence, AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::args::{handle, int, num, text, EXACT};
use crate::bytecode::{Function, Name, Op, Program};
use crate::types::{HKind, Scope};
use crate::value::Value;
use crate::vm::Machine;

#[derive(Clone, Debug)]
pub enum Sendable {
    Nil,
    Num(f64),
    Bool(bool),
    Text(String),
    Sink,
    Handle(HKind, u32),
}

impl Sendable {
    pub fn from_value(value: &Value) -> Result<Sendable, String> {
        Ok(match value {
            Value::Nil => Sendable::Nil,
            Value::Num(n) => Sendable::Num(*n),
            Value::Bool(b) => Sendable::Bool(*b),
            Value::Text(t) => Sendable::Text(t.to_string()),
            Value::Sink => Sendable::Sink,
            Value::Handle(kind, id) if !kind.is_capability() => Sendable::Handle(*kind, *id),
            other => return Err(format!("a {} cannot cross threads; only numbers, strings, bools, nil, sinks and mutex, atomic and channel handles can", other.ty())),
        })
    }

    pub fn into_value(self) -> Value {
        match self {
            Sendable::Nil => Value::Nil,
            Sendable::Num(n) => Value::Num(n),
            Sendable::Bool(b) => Value::Bool(b),
            Sendable::Text(t) => Value::Text(Rc::from(t.as_str())),
            Sendable::Sink => Value::Sink,
            Sendable::Handle(kind, id) => Value::Handle(kind, id),
        }
    }
}

struct MutexCell {
    state: Mutex<(Option<u64>, Sendable)>,
    freed: Condvar,
}

struct ChannelState {
    queue: VecDeque<Sendable>,
    closed: bool,
}

struct Channel {
    state: Mutex<ChannelState>,
    changed: Condvar,
    capacity: usize,
}

struct ThreadEntry {
    handle: Option<JoinHandle<Result<Sendable, String>>>,
    done: Arc<AtomicBool>,
}

#[derive(Default)]
struct Shared {
    mutexes: Mutex<Vec<Arc<MutexCell>>>,
    atomics: Mutex<Vec<Arc<AtomicI64>>>,
    channels: Mutex<Vec<Arc<Channel>>>,
    threads: Mutex<Vec<Option<ThreadEntry>>>,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(Shared::default)
}

pub fn current_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static ME: Cell<u64> = const { Cell::new(0) };
    }
    ME.with(|me| {
        if me.get() == 0 {
            me.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        me.get()
    })
}

fn pick<T: Clone>(list: &Mutex<Vec<T>>, id: u32, what: &str) -> Result<T, String> {
    list.lock()
        .map_err(|_| "strand: the registry is poisoned".to_string())?
        .get(id as usize)
        .cloned()
        .ok_or_else(|| format!("strand: unknown {what}"))
}

fn push<T>(list: &Mutex<Vec<T>>, value: T) -> u32 {
    let mut guard = list.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.push(value);
    (guard.len() - 1) as u32
}

fn order(name: &str) -> Result<Ordering, String> {
    Ok(match name {
        "relaxed" => Ordering::Relaxed,
        "acquire" => Ordering::Acquire,
        "release" => Ordering::Release,
        "acqrel" => Ordering::AcqRel,
        "seqcst" => Ordering::SeqCst,
        other => return Err(format!("strand: unknown memory order `{other}`; use relaxed, acquire, release, acqrel or seqcst")),
    })
}

fn exact(value: i64, what: &str) -> Result<f64, String> {
    if value.unsigned_abs() as f64 > EXACT {
        Err(format!("strand: the {what} no longer fits a Fabric number exactly (limit ±2^53)"))
    } else {
        Ok(value as f64)
    }
}

fn timeout(args: &[Value], index: usize) -> Result<Option<Duration>, String> {
    let ms = num(args, index)?;
    if ms.is_nan() {
        return Err("strand: the timeout must be a number".into());
    }
    Ok(if ms < 0.0 { None } else { Some(Duration::from_secs_f64(ms / 1000.0)) })
}

pub fn call(item: &str, a: &[Value], functions: &HashMap<Name, Rc<Function>>, base: &Path) -> Result<Value, String> {
    let sh = shared();
    match item {
        "spawn" => spawn(text(a, 0)?, &a[1..], functions, base),
        "join" => {
            let id = handle(a, 0, HKind::Thread)?;
            let entry = {
                let mut threads = sh.threads.lock().map_err(|_| "strand: the registry is poisoned".to_string())?;
                threads.get_mut(id as usize).and_then(Option::take).ok_or("strand::join: the thread was already joined")?
            };
            let handle = entry.handle.ok_or("strand::join: the thread was already joined")?;
            match handle.join() {
                Ok(Ok(value)) => Ok(value.into_value()),
                Ok(Err(message)) => Err(format!("strand::join: the thread failed: {message}")),
                Err(_) => Err("strand::join: the thread panicked".into()),
            }
        }
        "is_finished" => {
            let id = handle(a, 0, HKind::Thread)?;
            let threads = sh.threads.lock().map_err(|_| "strand: the registry is poisoned".to_string())?;
            let entry = threads.get(id as usize).and_then(Option::as_ref).ok_or("strand::is_finished: the thread was already joined")?;
            Ok(Value::Bool(entry.done.load(Ordering::Acquire)))
        }
        "current_id" => Ok(Value::Num(current_id() as f64)),
        "yield_now" => {
            std::thread::yield_now();
            Ok(Value::Nil)
        }
        "mutex_new" => {
            let initial = Sendable::from_value(&a[0])?;
            let cell = Arc::new(MutexCell { state: Mutex::new((None, initial)), freed: Condvar::new() });
            Ok(Value::Handle(HKind::Mutex, push(&sh.mutexes, cell)))
        }
        "lock" | "try_lock" | "unlock" | "mutex_get" | "mutex_set" => {
            let cell = pick(&sh.mutexes, handle(a, 0, HKind::Mutex)?, "mutex")?;
            let me = current_id();
            let mut state = cell.state.lock().map_err(|_| "strand: the mutex is poisoned".to_string())?;
            match item {
                "lock" => {
                    if state.0 == Some(me) {
                        return Err("strand::lock: this thread already holds the mutex (it would deadlock)".into());
                    }
                    while state.0.is_some() {
                        state = cell.freed.wait(state).map_err(|_| "strand: the mutex is poisoned".to_string())?;
                    }
                    state.0 = Some(me);
                    Ok(Value::Nil)
                }
                "try_lock" => {
                    if state.0.is_some() {
                        return Ok(Value::Bool(false));
                    }
                    state.0 = Some(me);
                    Ok(Value::Bool(true))
                }
                "unlock" => {
                    if state.0 != Some(me) {
                        return Err("strand::unlock: this thread does not hold the mutex".into());
                    }
                    state.0 = None;
                    cell.freed.notify_one();
                    Ok(Value::Nil)
                }
                "mutex_get" => {
                    if state.0 != Some(me) {
                        return Err("strand::mutex_get: lock the mutex first".into());
                    }
                    Ok(state.1.clone().into_value())
                }
                _ => {
                    if state.0 != Some(me) {
                        return Err("strand::mutex_set: lock the mutex first".into());
                    }
                    state.1 = Sendable::from_value(&a[1])?;
                    Ok(Value::Nil)
                }
            }
        }
        "atomic_new" => {
            let value = int(a, 0)?;
            Ok(Value::Handle(HKind::Atomic, push(&sh.atomics, Arc::new(AtomicI64::new(value)))))
        }
        "atomic_fence" => {
            let ordering = order(text(a, 0)?)?;
            if ordering == Ordering::Relaxed {
                return Err("strand::atomic_fence: a relaxed fence does nothing; use acquire, release, acqrel or seqcst".into());
            }
            fence(ordering);
            Ok(Value::Nil)
        }
        name if name.starts_with("atomic_") => {
            let cell = pick(&sh.atomics, handle(a, 0, HKind::Atomic)?, "atomic")?;
            atomic(name, &cell, a)
        }
        "channel" => {
            let capacity = int(a, 0)?;
            let capacity = usize::try_from(capacity).map_err(|_| "strand::channel: the capacity must not be negative".to_string())?;
            let channel = Arc::new(Channel { state: Mutex::new(ChannelState { queue: VecDeque::new(), closed: false }), changed: Condvar::new(), capacity });
            Ok(Value::Handle(HKind::Chan, push(&sh.channels, channel)))
        }
        "send" | "recv" | "close" | "pending" | "is_closed" => {
            let channel = pick(&sh.channels, handle(a, 0, HKind::Chan)?, "channel")?;
            channel_op(item, &channel, a)
        }
        other => Err(format!("unknown native function 'strand::{other}'")),
    }
}

fn atomic(name: &str, cell: &AtomicI64, a: &[Value]) -> Result<Value, String> {
    let operand = |index: usize| int(a, index);
    let result = match name {
        "atomic_load" => {
            let ordering = order(text(a, 1)?)?;
            if matches!(ordering, Ordering::Release | Ordering::AcqRel) {
                return Err("strand::atomic_load: a load cannot use release or acqrel".into());
            }
            cell.load(ordering)
        }
        "atomic_store" => {
            let ordering = order(text(a, 2)?)?;
            if matches!(ordering, Ordering::Acquire | Ordering::AcqRel) {
                return Err("strand::atomic_store: a store cannot use acquire or acqrel".into());
            }
            cell.store(operand(1)?, ordering);
            return Ok(Value::Nil);
        }
        "atomic_add" => cell.fetch_add(operand(1)?, order(text(a, 2)?)?),
        "atomic_sub" => cell.fetch_sub(operand(1)?, order(text(a, 2)?)?),
        "atomic_and" => cell.fetch_and(operand(1)?, order(text(a, 2)?)?),
        "atomic_or" => cell.fetch_or(operand(1)?, order(text(a, 2)?)?),
        "atomic_xor" => cell.fetch_xor(operand(1)?, order(text(a, 2)?)?),
        "atomic_swap" => cell.swap(operand(1)?, order(text(a, 2)?)?),
        "atomic_compare_swap" => {
            let (expected, desired) = (operand(1)?, operand(2)?);
            let (success, failure) = (order(text(a, 3)?)?, order(text(a, 4)?)?);
            if matches!(failure, Ordering::Release | Ordering::AcqRel) {
                return Err("strand::atomic_compare_swap: the failure order cannot be release or acqrel".into());
            }
            return Ok(Value::Bool(cell.compare_exchange(expected, desired, success, failure).is_ok()));
        }
        other => return Err(format!("unknown native function 'strand::{other}'")),
    };
    Ok(Value::Num(exact(result, "atomic value")?))
}

fn channel_op(item: &str, channel: &Channel, a: &[Value]) -> Result<Value, String> {
    let poisoned = || "strand: the channel is poisoned".to_string();
    let mut state = channel.state.lock().map_err(|_| poisoned())?;
    match item {
        "send" => {
            let value = Sendable::from_value(&a[1])?;
            if matches!(value, Sendable::Nil) {
                return Err("strand::send: nil cannot be sent because recv uses nil for \"nothing arrived\"".into());
            }
            while channel.capacity > 0 && state.queue.len() >= channel.capacity && !state.closed {
                state = channel.changed.wait(state).map_err(|_| poisoned())?;
            }
            if state.closed {
                return Ok(Value::Bool(false));
            }
            state.queue.push_back(value);
            channel.changed.notify_all();
            Ok(Value::Bool(true))
        }
        "recv" => {
            let limit = timeout(a, 1)?.map(|wait| Instant::now() + wait);
            loop {
                if let Some(value) = state.queue.pop_front() {
                    channel.changed.notify_all();
                    return Ok(value.into_value());
                }
                if state.closed {
                    return Ok(Value::Nil);
                }
                match limit {
                    None => state = channel.changed.wait(state).map_err(|_| poisoned())?,
                    Some(limit) => {
                        let now = Instant::now();
                        if now >= limit {
                            return Ok(Value::Nil);
                        }
                        state = channel.changed.wait_timeout(state, limit - now).map_err(|_| poisoned())?.0;
                    }
                }
            }
        }
        "close" => {
            state.closed = true;
            channel.changed.notify_all();
            Ok(Value::Nil)
        }
        "pending" => Ok(Value::Num(state.queue.len() as f64)),
        _ => Ok(Value::Bool(state.closed)),
    }
}

fn spawn(name: &str, args: &[Value], functions: &HashMap<Name, Rc<Function>>, base: &Path) -> Result<Value, String> {
    let function = functions.get(name).ok_or_else(|| format!("strand::spawn: there is no function `{name}`"))?;
    if function.params.len() != args.len() {
        return Err(format!("strand::spawn: `{name}` takes {} argument(s), got {}", function.params.len(), args.len()));
    }
    let yields = function.yields;
    let sent: Vec<Sendable> = args.iter().map(Sendable::from_value).collect::<Result<_, _>>()?;
    let stub = Rc::new(Function { attrs: Vec::new(), name: "<main>".into(), params: Vec::new(), ret: None, yields: false, code: vec![Op::Const(Value::Nil), Op::Return], spans: vec![Default::default(); 2] });
    let program = Program { main: stub, functions: functions.iter().map(|(key, value)| (key.clone(), value.clone())).collect() };
    let image = crate::codec::encode(&program, None);
    let (name, base) = (name.to_string(), base.to_path_buf());
    let done = Arc::new(AtomicBool::new(false));
    let flag_done = done.clone();
    let handle = std::thread::Builder::new()
        .name(format!("fabric-{name}"))
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let outcome = run_thread(&image, &name, sent, yields, base);
            flag_done.store(true, Ordering::Release);
            outcome
        })
        .map_err(|error| format!("strand::spawn: {error}"))?;
    let id = push(&shared().threads, Some(ThreadEntry { handle: Some(handle), done }));
    Ok(Value::Handle(HKind::Thread, id))
}

fn run_thread(image: &[u8], name: &str, args: Vec<Sendable>, yields: bool, base: std::path::PathBuf) -> Result<Sendable, String> {
    let decoded = crate::codec::decode(image)?;
    let count = args.len();
    let mut code: Vec<Op> = args.into_iter().map(|arg| Op::Const(arg.into_value())).collect();
    if yields {
        code.push(Op::Spawn(name.into(), count));
        code.push(Op::Dispatch(false));
        code.push(Op::Const(Value::Nil));
    } else {
        code.push(Op::Call(name.into(), count));
    }
    code.push(Op::Store(Scope::Global, "__result".into(), None));
    code.push(Op::Const(Value::Nil));
    code.push(Op::Return);
    let spans = vec![Default::default(); code.len()];
    let main = Rc::new(Function { attrs: Vec::new(), name: "<main>".into(), params: Vec::new(), ret: None, yields: false, code, spans });
    let program = Program { main, functions: decoded.program.functions };
    let mut machine = Machine::new(base, Box::new(std::io::stdout()));
    machine.state.spawned = true;
    machine.run_main(&program).map_err(|error| error.message)?;
    let result = machine.globals.get("__result").map(|slot| slot.value.clone()).unwrap_or(Value::Nil);
    Sendable::from_value(&result)
}
