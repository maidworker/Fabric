// custom compiler - trademarked by wudk

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

use crate::bytecode::{Function, Keep, Name, Op, Program};
use crate::diag::Diagnostics;
use crate::host::state::{self as host_state, Ctx, State, EXIT_PREFIX};
use crate::host::{call as host_call, Ffi, Fs, World};
#[cfg(feature = "jit")]
use crate::jit::Jit;
use crate::natives::{self, Kind, Native};
use crate::span::{SourceMap, Span};
use crate::types::{Scope, Ty};
use crate::typedef::{result_info, TypeInfo};
use crate::value::{eval_binary, eval_neg, number, show, truth, Closure, Record, Value, VariantValue};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_steps: Option<u64>,
    pub max_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_steps: None,
            max_depth: 1000,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeError {
    pub message: String,
    pub span: Span,
    pub trace: Vec<(String, Span)>,
    pub exit: Option<i32>,
}

impl RuntimeError {
    pub fn diagnostics(&self, map: &SourceMap) -> Diagnostics {
        let mut diags = Diagnostics::new();
        let diagnostic = diags.error("R0001", self.span, self.message.clone());
        for (name, span) in self.trace.iter().rev() {
            let at = map.locate(*span);
            let line = map.get(span.file).map(|file| file.line_text(at.line).trim().to_string()).unwrap_or_default();
            if line.is_empty() {
                diagnostic.note(format!("in {name} at {}", map.describe(*span)));
            } else {
                diagnostic.note(format!("in {name} at {}\n    {line}", map.describe(*span)));
            }
        }
        diags
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loan {
    pub shared: u32,
    pub exclusive: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub value: Value,
    pub declared: Option<Ty>,
    pub borrowed: bool,
    pub loan: Loan,
    pub moved: bool,
}

impl Slot {
    pub fn new(value: Value, declared: Option<Ty>) -> Slot {
        Slot { value, declared, borrowed: false, loan: Loan::default(), moved: false }
    }
}

pub type Table = HashMap<Name, Slot>;

struct Frame {
    func: Rc<Function>,
    at: usize,
    locals: Option<Table>,
    base: usize,
    scopes: Vec<Value>,
    loans: Vec<(Scope, Name, bool)>,
    handlers: Vec<Handler>,
}

struct Handler {
    target: usize,
    stack: usize,
    scopes: usize,
    loans: usize,
}

fn failure(message: &str) -> Value {
    Value::Variant(Rc::new(VariantValue { info: result_info(), tag: 1, fields: vec![Value::Text(message.into())] }))
}

fn check_fields(info: &TypeInfo, owner: &str, specs: &[crate::typedef::Field], values: &[Value]) -> Result<(), String> {
    for (spec, value) in specs.iter().zip(values) {
        if let Some(ty) = spec.ty {
            if !value.fits(ty) {
                return Err(format!("field {} of {owner} must be $[{ty}], got {} ({})", spec.name, value.ty(), show(value)));
            }
        }
    }
    let _ = info;
    Ok(())
}

fn set_path(root: Value, path: &[Name], value: Value) -> Result<Value, String> {
    let Value::Record(shared) = root else {
        return Err(format!("cannot assign field .{} of {}", path[0], root.ty()));
    };
    let mut record = Rc::try_unwrap(shared).unwrap_or_else(|shared| (*shared).clone());
    let Some(index) = record.info.fields().iter().position(|field| *field.name == *path[0]) else {
        return Err(format!("{} has no field .{}", record.info.name, path[0]));
    };
    if path.len() == 1 {
        if let Some(ty) = record.info.fields()[index].ty {
            if !value.fits(ty) {
                return Err(format!("field {} of {} must be $[{ty}], got {} ({})", path[0], record.info.name, value.ty(), show(&value)));
            }
        }
        record.fields[index] = value;
    } else {
        let inner = std::mem::replace(&mut record.fields[index], Value::Nil);
        record.fields[index] = set_path(inner, &path[1..], value)?;
    }
    Ok(Value::Record(Rc::new(record)))
}

enum Fault {
    Message(String),
    Runtime(RuntimeError),
}

struct Task {
    id: u64,
    frames: Vec<Frame>,
    stack: Vec<Value>,
}

fn access(slot: &Slot, name: &str, task_id: u64, write: bool) -> Result<(), String> {
    if slot.moved {
        return Err(format!("use of moved value ${name}"));
    }
    if slot.loan.exclusive.is_some_and(|owner| owner != task_id) {
        return Err(format!("${name} is exclusively borrowed by another task"));
    }
    if write && (slot.borrowed || slot.loan.shared > 0) {
        return Err(format!("cannot mutate ${name} while it is borrowed"));
    }
    Ok(())
}

trait Sink {
    fn drain(&mut self, bytes: &[u8]) -> std::io::Result<()>;
}

struct StdoutSink<W: Write> { writer: W }
impl<W: Write> Sink for StdoutSink<W> {
    fn drain(&mut self, bytes: &[u8]) -> std::io::Result<()> { self.writer.write_all(bytes) }
}
mod sys {
    use super::Sink;

    /// Raw-pointer system boundary. The caller must provide a valid readable
    /// buffer for exactly `explicit_length` bytes.
    pub(super) fn draw<S: Sink>(sink: &mut S, data: *const u8, explicit_length: usize) -> std::io::Result<()> {
        if explicit_length == 0 { return sink.drain(&[]); }
        if data.is_null() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "sys::draw received a null pointer with nonzero length"));
        }
        // SAFETY: the VM passes the pointer from a live string byte slice and
        // its exact byte length; the borrow remains live for this call.
        let bytes = unsafe { std::slice::from_raw_parts(data, explicit_length) };
        sink.drain(bytes)
    }
}

#[derive(Clone, Default)]
pub struct SharedBuf(Rc<RefCell<Vec<u8>>>);

impl SharedBuf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contents(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

impl Write for SharedBuf {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub struct DebugView<'a> {
    pub function: &'a str,
    pub span: Span,
    pub depth: usize,
    frames: &'a [Frame],
    globals: &'a Table,
}

impl DebugView<'_> {
    pub fn trace(&self) -> Vec<(String, Span)> {
        let last = self.frames.len().saturating_sub(1);
        self.frames
            .iter()
            .enumerate()
            .rev()
            .map(|(index, frame)| {
                let at = if index == last { frame.at } else { frame.at.saturating_sub(1) };
                (frame.func.name.to_string(), frame.func.spans.get(at).copied().unwrap_or_default())
            })
            .collect()
    }

    fn listing(table: &Table) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = table.iter().map(|(name, slot)| (name.to_string(), crate::value::show_literal(&slot.value))).collect();
        rows.sort();
        rows
    }

    pub fn locals(&self) -> Vec<(String, String)> {
        self.frames.last().and_then(|frame| frame.locals.as_ref()).map(Self::listing).unwrap_or_default()
    }

    pub fn globals(&self) -> Vec<(String, String)> {
        Self::listing(self.globals)
    }

    pub fn lookup(&self, name: &str) -> Option<String> {
        let local = self.frames.last().and_then(|frame| frame.locals.as_ref()).and_then(|table| table.get::<str>(name));
        local.or_else(|| self.globals.get::<str>(name)).map(|slot| crate::value::show_literal(&slot.value))
    }
}

pub trait Debugger {
    fn at(&mut self, view: &DebugView<'_>) -> bool;
}

pub struct Machine {
    pub functions: HashMap<Name, Rc<Function>>,
    pub globals: Table,
    queue: BTreeMap<(u64, u64), Task>,
    order: u64,
    next_task: u64,
    pub now: f64,
    pub base_dir: PathBuf,
    out: StdoutSink<Box<dyn Write>>,
    pub world: World,
    pub ffi: Ffi,
    pub fs: Fs,
    pub state: State,
    pub native: bool,
    pub profile: bool,
    pub debugger: Option<Box<dyn Debugger>>,
    pub native_error: Option<String>,
    #[cfg(feature = "jit")]
    pub jit: Option<Jit>,
    #[cfg(feature = "jit")]
    global_hints: HashMap<Name, Ty>,
    #[cfg(feature = "jit")]
    closure_targets: std::collections::HashSet<Name>,
    pub limits: Limits,
    pub steps: u64,
    last_result: Option<Value>,
    native_trace: std::cell::RefCell<Vec<(Name, usize)>>,
}

impl Machine {
    pub fn new(base_dir: PathBuf, out: Box<dyn Write>) -> Self {
        Self {
            functions: HashMap::new(),
            globals: HashMap::new(),
            queue: BTreeMap::new(),
            order: 0,
            next_task: 0,
            now: 0.0,
            base_dir,
            out: StdoutSink { writer: out },
            world: World::headless(),
            ffi: Ffi::default(),
            fs: Fs::default(),
            state: State::default(),
            native: false,
            profile: false,
            debugger: None,
            native_error: None,
            #[cfg(feature = "jit")]
            jit: None,
            #[cfg(feature = "jit")]
            global_hints: HashMap::new(),
            #[cfg(feature = "jit")]
            closure_targets: std::collections::HashSet::new(),
            limits: Limits::default(),
            steps: 0,
            last_result: None,
            native_trace: std::cell::RefCell::new(Vec::new()),
        }
    }

    pub fn load(&mut self, program: &Program) {
        for (name, function) in &program.functions {
            self.functions.insert(name.clone(), function.clone());
        }
        #[cfg(feature = "jit")]
        {
            let mut sources: Vec<&crate::bytecode::Function> = vec![&*program.main];
            sources.extend(program.functions.values().map(|function| &**function));
            self.global_hints.extend(crate::jit::global_hints(&sources));
            for function in &sources {
                for op in &function.code {
                    if let Op::MakeClosure(name, _) = op {
                        self.closure_targets.insert(name.clone());
                    }
                }
            }
        }
        self.rebuild_native();
    }

    #[cfg(feature = "jit")]
    fn rebuild_native(&mut self) {
        if !self.native {
            return;
        }
        match Jit::compile(self.functions.values(), &self.global_hints, &self.closure_targets) {
            Ok(jit) => {
                self.jit = Some(jit);
                self.native_error = None;
            }
            Err(message) => {
                self.jit = None;
                self.native_error = Some(message);
            }
        }
    }

    #[cfg(not(feature = "jit"))]
    fn rebuild_native(&mut self) {
        if self.native {
            self.native_error = Some("this build of Fabric has no native backend; rebuild with the `jit` feature".into());
        }
    }

    #[cfg(feature = "jit")]
    pub fn native_report(&self) -> Option<&[(Name, Result<(), String>)]> {
        self.jit.as_ref().map(Jit::report)
    }

    #[cfg(not(feature = "jit"))]
    pub fn native_report(&self) -> Option<&[(Name, Result<(), String>)]> {
        None
    }

    pub fn run_main(&mut self, program: &Program) -> Result<(), RuntimeError> {
        self.load(program);
        let mut task = Task {
            id: self.new_task_id(),
            frames: vec![Frame {
                func: program.main.clone(),
                at: 0,
                locals: None,
                base: 0,
                scopes: Vec::new(),
                loans: Vec::new(),
                handlers: Vec::new(),
            }],
            stack: Vec::new(),
        };
        self.resume(&mut task).map(|_| ())
    }

    pub fn call_function(&mut self, closure: &Closure, args: Vec<Value>) -> Result<Value, String> {
        let function = self.functions.get(&*closure.name).ok_or_else(|| format!("{} is not defined", closure.name))?.clone();
        if function.yields {
            return Err(format!("{} yields and cannot be used as a callback", closure.name));
        }
        let mut stack: Vec<Value> = closure.captured.iter().cloned().chain(args).collect();
        let frame = self.enter(&closure.name, function.params.len(), &mut stack)?;
        let mut task = Task { id: self.new_task_id(), frames: vec![frame], stack };
        self.last_result = None;
        match self.resume(&mut task) {
            Ok(None) => self.last_result.take().ok_or_else(|| format!("{} returned nothing", closure.name)),
            Ok(Some(_)) => Err(format!("{} waited, which a callback cannot do", closure.name)),
            Err(error) => Err(error.message),
        }
    }

    fn new_task_id(&mut self) -> u64 {
        self.next_task += 1;
        self.next_task
    }

    fn release_loans(&mut self, frame: &Frame) {
        for (scope, name, exclusive) in &frame.loans {
            if *scope != Scope::Global {
                continue;
            }
            if let Some(slot) = self.globals.get_mut::<str>(name) {
                if *exclusive {
                    slot.loan.exclusive = None;
                } else {
                    slot.loan.shared = slot.loan.shared.saturating_sub(1);
                }
            }
        }
    }

    pub fn reset(&mut self) {
        self.functions.clear();
        self.globals.clear();
        self.queue.clear();
        self.order = 0;
        self.next_task = 0;
        self.now = 0.0;
        self.steps = 0;
        self.world = World::headless();
        self.ffi = Ffi::default();
        self.fs = Fs::default();
        let (args, program, spawned) = (std::mem::take(&mut self.state.args), std::mem::take(&mut self.state.program), self.state.spawned);
        self.state = State::default();
        self.state.args = args;
        self.state.program = program;
        self.state.spawned = spawned;
        #[cfg(feature = "jit")]
        {
            self.jit = None;
        }
    }

    pub fn pending_tasks(&self) -> usize {
        self.queue.len()
    }

    pub fn vars(&self) -> Vec<(String, Value, Option<Ty>, bool)> {
        let mut items: Vec<_> = self
            .globals
            .iter()
            .map(|(name, slot)| (name.to_string(), slot.value.clone(), slot.declared, slot.borrowed))
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    pub fn flush(&mut self) {
        let _ = self.out.writer.flush();
    }

    fn schedule(&mut self, delay: f64, task: Task) {
        self.order += 1;
        self.queue
            .insert(((self.now + delay).to_bits(), self.order), task);
    }

    fn run(&mut self, limit: Option<f64>) -> Result<(), RuntimeError> {
        while let Some((&(time, _), _)) = self.queue.first_key_value() {
            if limit.is_some_and(|l| f64::from_bits(time) >= l) {
                break;
            }
            let (_, mut task) = self.queue.pop_first().unwrap();
            self.now = f64::from_bits(time);
            if let Some(delay) = self.resume(&mut task)? {
                self.schedule(delay, task);
            }
        }
        if let Some(l) = limit {
            self.now = self.now.max(l);
        }
        Ok(())
    }

    fn fail(&self, task: &Task, at: usize, func: &Function, message: String) -> RuntimeError {
        let span = func.spans.get(at).copied().unwrap_or_default();
        let mut trace: Vec<(String, Span)> = task
            .frames
            .iter()
            .map(|frame| {
                let index = frame.at.saturating_sub(1);
                (
                    frame.func.name.to_string(),
                    frame.func.spans.get(index).copied().unwrap_or_default(),
                )
            })
            .collect();
        if trace.is_empty() {
            trace.push((func.name.to_string(), span));
        }
        let native = std::mem::take(&mut *self.native_trace.borrow_mut());
        let mut span = span;
        for (index, (name, pc)) in native.iter().enumerate().rev() {
            let at = self.functions.get(&**name).and_then(|function| function.spans.get(*pc).copied()).unwrap_or_default();
            if index == 0 {
                span = at;
            }
            trace.push((name.to_string(), at));
        }
        match message.strip_prefix(EXIT_PREFIX) {
            Some(code) => RuntimeError {
                message: format!("the program exited with code {code}"),
                span,
                trace,
                exit: Some(code.parse().unwrap_or(1)),
            },
            None => RuntimeError { message, span, trace, exit: None },
        }
    }

    fn resume(&mut self, task: &mut Task) -> Result<Option<f64>, RuntimeError> {
        let mut open = 0usize;
        let result = self.resume_steps(task, &mut open);
        while open > 0 {
            self.state.trace_leave();
            open -= 1;
        }
        if result.is_err() {
            while let Some(frame) = task.frames.pop() {
                self.release_loans(&frame);
            }
        }
        result
    }

    fn sync_spans(&mut self, task: &Task, open: &mut usize) {
        while *open > task.frames.len() {
            self.state.trace_leave();
            *open -= 1;
        }
        while *open < task.frames.len() {
            let name = task.frames[*open].func.name.clone();
            self.state.trace_enter(&name);
            *open += 1;
        }
    }

    fn debug_hook(&mut self, task: &Task) -> bool {
        let Some(frame) = task.frames.last() else { return true };
        if frame.func.code.get(frame.at).is_none() {
            return true;
        }
        let Some(mut debugger) = self.debugger.take() else { return true };
        self.flush();
        let span = frame.func.spans.get(frame.at).copied().unwrap_or_default();
        let view = DebugView { function: &frame.func.name, span, depth: task.frames.len(), frames: &task.frames, globals: &self.globals };
        let proceed = debugger.at(&view);
        self.debugger = Some(debugger);
        proceed
    }

    fn resume_steps(&mut self, task: &mut Task, open: &mut usize) -> Result<Option<f64>, RuntimeError> {
        loop {
            if self.profile {
                self.sync_spans(task, open);
            }
            if self.debugger.is_some() && !self.debug_hook(task) {
                let Some(frame) = task.frames.last() else { return Ok(None) };
                let func = frame.func.clone();
                let at = frame.at;
                return Err(self.fail(task, at, &func, format!("{EXIT_PREFIX}0")));
            }
            let Some(frame) = task.frames.last_mut() else {
                return Ok(None);
            };
            let func = frame.func.clone();
            let at = frame.at;
            let Some(op) = func.code.get(at) else {
                if let Some(done) = task.frames.pop() {
                    self.release_loans(&done);
                }
                continue;
            };
            frame.at += 1;

            self.steps += 1;
            if let Some(max) = self.limits.max_steps {
                if self.steps > max {
                    return Err(self.fail(
                        task,
                        at,
                        &func,
                        format!("step limit of {max} instructions exceeded"),
                    ));
                }
            }

            if let Op::Dispatch(limited) = op {
                let limit = if *limited {
                    match task.stack.pop().ok_or_else(|| "stack underflow".to_string()).and_then(number) {
                        Ok(limit) if limit.is_finite() => Some(limit),
                        Ok(_) => {
                            return Err(self.fail(task, at, &func, "dispatch limit must be finite".into()));
                        }
                        Err(message) => return Err(self.fail(task, at, &func, message)),
                    }
                } else {
                    None
                };
                self.run(limit)?;
                continue;
            }

            if let Op::CallNative(native, count) = op {
                if native.kind() == Kind::Scheduler {
                    match self.tick(task, *native, *count) {
                        Ok(()) => continue,
                        Err(Fault::Message(message)) => return Err(self.fail(task, at, &func, message)),
                        Err(Fault::Runtime(error)) => return Err(error),
                    }
                }
            }

            match self.step(op, task) {
                Ok(Some(delay)) => return Ok(Some(delay)),
                Ok(None) => {}
                Err(message) => {
                    if self.catch(task, &message) {
                        continue;
                    }
                    return Err(self.fail(task, at, &func, message));
                }
            }
        }
    }

    fn catch(&mut self, task: &mut Task, message: &str) -> bool {
        if message.starts_with(EXIT_PREFIX) {
            return false;
        }
        let Some(index) = task.frames.iter().rposition(|frame| !frame.handlers.is_empty()) else {
            return false;
        };
        while task.frames.len() > index + 1 {
            if let Some(done) = task.frames.pop() {
                self.release_loans(&done);
            }
        }
        let frame = task.frames.last_mut().unwrap();
        let handler = frame.handlers.pop().unwrap();
        frame.scopes.truncate(handler.scopes);
        while frame.loans.len() > handler.loans {
            let Some((scope, name, exclusive)) = frame.loans.pop() else { break };
            let slot = match scope {
                Scope::Local => frame.locals.as_mut().and_then(|table| table.get_mut::<str>(&name)),
                Scope::Global => self.globals.get_mut::<str>(&name),
            };
            if let Some(slot) = slot {
                if exclusive {
                    slot.loan.exclusive = None;
                } else {
                    slot.loan.shared = slot.loan.shared.saturating_sub(1);
                }
            }
        }
        frame.at = handler.target;
        task.stack.truncate(handler.stack);
        task.stack.push(failure(message));
        true
    }

    fn tick(&mut self, task: &mut Task, native: Native, count: usize) -> Result<(), Fault> {
        let in_main = task.frames.len() == 1 && &*task.frames[0].func.name == "<main>";
        if !in_main {
            return Err(Fault::Message(format!("{} is only allowed in the main program", native.name())));
        }
        if task.stack.len() < count {
            return Err(Fault::Message("stack underflow".into()));
        }
        let args = task.stack.split_off(task.stack.len() - count);
        natives::check_args(native, &args).map_err(Fault::Message)?;
        let dt = number(args[0].clone()).map_err(Fault::Message)?;
        let continuous = truth(args[1].clone()).map_err(Fault::Message)?;
        if !dt.is_finite() || dt < 0.0 {
            return Err(Fault::Message(format!("{}: dt must be a finite, non-negative number", native.name())));
        }
        let running = self.world.begin_tick(continuous).map_err(Fault::Message)?;
        if running {
            self.run(Some(self.now + dt)).map_err(Fault::Runtime)?;
        }
        task.stack.push(Value::Bool(running));
        Ok(())
    }

    fn enter(&self, name: &str, count: usize, stack: &mut Vec<Value>) -> Result<Frame, String> {
        let function = self
            .functions
            .get(name)
            .ok_or_else(|| format!("{name} is not defined"))?;
        if function.params.len() != count {
            return Err(format!(
                "{name} takes {} argument(s), got {count}",
                function.params.len()
            ));
        }
        if stack.len() < count {
            return Err("stack underflow".into());
        }
        let args = stack.split_off(stack.len() - count);
        let mut locals = HashMap::new();
        for (index, (param, value)) in function.params.iter().zip(args).enumerate() {
            if let Some(ty) = param.ty {
                if !value.fits(ty) {
                    return Err(format!(
                        "argument {} of {name} must be $[{ty}], got {} ({})",
                        index + 1,
                        value.ty(),
                        show(&value)
                    ));
                }
            }
            locals.insert(param.name.clone(), Slot::new(value, param.ty));
        }
        Ok(Frame {
            func: function.clone(),
            at: 0,
            locals: Some(locals),
            base: stack.len(),
            scopes: Vec::new(),
            loans: Vec::new(),
            handlers: Vec::new(),
        })
    }

    fn step(&mut self, op: &Op, task: &mut Task) -> Result<Option<f64>, String> {
        let depth = task.frames.len();
        let task_id = task.id;
        let frame = task.frames.last_mut().unwrap();
        let stack = &mut task.stack;

        macro_rules! pop {
            () => {
                stack.pop().ok_or_else(|| "stack underflow".to_string())?
            };
        }
        macro_rules! slot {
            ($scope:expr, $name:expr) => {{
                let table = match $scope {
                    Scope::Local => frame
                        .locals
                        .as_mut()
                        .ok_or_else(|| format!("${} has no local scope here", $name))?,
                    Scope::Global => &mut self.globals,
                };
                table
                    .get_mut::<str>($name)
                    .ok_or_else(|| format!("${} does not exist", $name))?
            }};
        }

        match op {
            Op::Const(value) => stack.push(value.clone()),
            Op::LoadNow => stack.push(Value::Num(self.now)),
            Op::Load(scope, name) => {
                let slot = slot!(*scope, name);
                access(slot, name, task_id, false)?;
                let value = slot.value.clone();
                stack.push(value);
            }
            Op::Move(scope, name) => {
                let slot = slot!(*scope, name);
                access(slot, name, task_id, false)?;
                if slot.borrowed || slot.loan.shared > 0 || slot.loan.exclusive.is_some() {
                    return Err(format!("cannot move ${name} while it is borrowed"));
                }
                let value = std::mem::replace(&mut slot.value, Value::Nil);
                slot.moved = true;
                stack.push(value);
            }
            Op::BorrowEnter(scope, name, exclusive) => {
                let slot = slot!(*scope, name);
                if slot.moved {
                    return Err(format!("use of moved value ${name}"));
                }
                if *exclusive {
                    if slot.borrowed || slot.loan.shared > 0 || slot.loan.exclusive.is_some() {
                        return Err(format!("cannot borrow ${name} exclusively: it is already borrowed"));
                    }
                    slot.loan.exclusive = Some(task_id);
                } else {
                    if slot.loan.exclusive.is_some() {
                        return Err(format!("cannot borrow ${name} as shared: it is exclusively borrowed"));
                    }
                    slot.loan.shared += 1;
                }
                frame.loans.push((*scope, name.clone(), *exclusive));
            }
            Op::BorrowExit(scope, name, exclusive) => {
                match frame.loans.pop() {
                    Some((held_scope, held_name, held_exclusive)) if held_scope == *scope && held_name == *name && held_exclusive == *exclusive => {}
                    _ => return Err(format!("borrow scope of ${name} ended out of order")),
                }
                if let Some(slot) = match scope {
                    Scope::Local => frame.locals.as_mut().and_then(|table| table.get_mut::<str>(name)),
                    Scope::Global => self.globals.get_mut::<str>(name),
                } {
                    if *exclusive {
                        slot.loan.exclusive = None;
                    } else {
                        slot.loan.shared = slot.loan.shared.saturating_sub(1);
                    }
                }
            }
            Op::State(scope, name) => {
                let slot = slot!(*scope, name);
                access(slot, name, task_id, false)?;
                let borrowed = slot.borrowed || slot.loan.shared > 0 || slot.loan.exclusive.is_some();
                stack.push(Value::Num(if borrowed { 1.0 } else { 0.0 }));
            }
            Op::Store(scope, name, declared) => {
                let value = pop!();
                let table = match scope {
                    Scope::Local => frame
                        .locals
                        .as_mut()
                        .ok_or_else(|| format!("${name} has no local scope here"))?,
                    Scope::Global => &mut self.globals,
                };
                let old = table.get::<str>(name);
                if let Some(old) = old {
                    if old.borrowed || old.loan.shared > 0 {
                        return Err(format!("cannot assign to ${name} while it is borrowed"));
                    }
                    if old.loan.exclusive.is_some_and(|owner| owner != task_id) {
                        return Err(format!("${name} is exclusively borrowed by another task"));
                    }
                }
                let loan = old.map(|slot| slot.loan).unwrap_or_default();
                let declared = declared.or_else(|| old.and_then(|slot| slot.declared));
                if let Some(ty) = declared {
                    if !value.fits(ty) {
                        return Err(format!(
                            "${name} is $[{ty}], cannot hold {} ({})",
                            value.ty(),
                            show(&value)
                        ));
                    }
                }
                let mut slot = Slot::new(value, declared);
                slot.loan = loan;
                table.insert(name.clone(), slot);
            }
            Op::Borrow(scope, name, flag) => {
                slot!(*scope, name).borrowed = *flag;
            }
            Op::Release(scope, name) => {
                let held = slot!(*scope, name);
                if held.borrowed || held.loan.shared > 0 || held.loan.exclusive.is_some() {
                    return Err(format!("%drop cannot release ${name} while it is borrowed"));
                }
                let table = match scope {
                    Scope::Local => frame.locals.as_mut().unwrap(),
                    Scope::Global => &mut self.globals,
                };
                table.remove::<str>(name);
            }
            Op::IncDec(scope, name, delta, keep) => {
                let slot = slot!(*scope, name);
                access(slot, name, task_id, true)?;
                let Value::Num(old) = slot.value else {
                    return Err(format!("${name} can only be incremented when it is a number"));
                };
                let new = old + f64::from(*delta);
                slot.value = Value::Num(new);
                match keep {
                    Keep::Nothing => {}
                    Keep::Old => stack.push(Value::Num(old)),
                    Keep::New => stack.push(Value::Num(new)),
                }
            }
            Op::Compound(scope, name, binary) => {
                let rhs = pop!();
                let slot = slot!(*scope, name);
                access(slot, name, task_id, true)?;
                let result = eval_binary(*binary, slot.value.clone(), rhs)?;
                if let Some(ty) = slot.declared {
                    if !result.fits(ty) {
                        return Err(format!(
                            "${name} is $[{ty}], cannot hold {} ({})",
                            result.ty(),
                            show(&result)
                        ));
                    }
                }
                slot.value = result;
            }
            Op::Binary(binary) => {
                let b = pop!();
                let a = pop!();
                stack.push(eval_binary(*binary, a, b)?);
            }
            Op::Neg => {
                let value = pop!();
                stack.push(eval_neg(value)?);
            }
            Op::Not => {
                let value = truth(pop!())?;
                stack.push(Value::Bool(!value));
            }
            Op::AssertBool => {
                let value = truth(pop!())?;
                stack.push(Value::Bool(value));
            }
            Op::Jump(target) => frame.at = *target,
            Op::JumpFalse(target) => {
                if !truth(pop!())? {
                    frame.at = *target;
                }
            }
            Op::SkipFalse(target) => {
                if pop!() == Value::Bool(false) {
                    frame.at = *target;
                }
            }
            Op::BeginEmit => {
                match pop!() {
                    capability @ (Value::Sink | Value::Frame { .. }) => frame.scopes.push(capability),
                    other => return Err(format!("emit requires a Sink or Frame capability, got {}", other.ty())),
                }
            }
            Op::EndEmit => {
                if frame.scopes.pop().is_none() { return Err("emit scope underflow".into()); }
            }
            Op::Out(count) => {
                if !frame.scopes.iter().any(|scope| matches!(scope, Value::Sink)) {
                    return Err("io::push executed without an active Sink capability".into());
                }
                if stack.len() < *count {
                    return Err("stack underflow".into());
                }
                let values = stack.split_off(stack.len() - count);
                if *count != 1 { return Err("explicit io::push writes exactly one serialized buffer".into()); }
                match &values[0] {
                    Value::Text(bytes) => {
                        let data = bytes.as_bytes();
                        let explicit_length = data.len();
                        sys::draw(&mut self.out, data.as_ptr(), explicit_length).map_err(|e| format!("sys::draw failed: {e}"))?;
                    },
                    other => return Err(format!("io::push requires serialized string bytes, got {}", other.ty())),
                }
            }
            Op::Call(name, count) => {
                if depth >= self.limits.max_depth {
                    return Err("too much recursion".into());
                }
                #[cfg(feature = "jit")]
                if self.limits.max_steps.is_none() && !self.profile && stack.len() >= *count {
                    if let Some(jit) = self.jit.as_mut() {
                        let start = stack.len() - count;
                        if let Some(result) = {
                            let mut host = crate::jitrt::Host { state: &mut self.state, out: &mut *self.out.writer, functions: &self.functions, base: &self.base_dir, fs: &mut self.fs };
                            jit.call(name, &stack[start..], depth, self.limits.max_depth, &mut self.globals, &mut host)
                        } {
                            stack.truncate(start);
                            match result {
                                Ok(value) => stack.push(value),
                                Err(message) => {
                                    *self.native_trace.borrow_mut() = jit.trace();
                                    return Err(message);
                                }
                            }
                            return Ok(None);
                        }
                    }
                }
                let next = self.enter(name, *count, stack)?;
                if next.func.yields {
                    return Err(format!("{name} yields, so start it with %task : {name}(...)"));
                }
                task.frames.push(next);
            }
            Op::CallNative(native, count) => {
                if stack.len() < *count {
                    return Err("stack underflow".into());
                }
                let args = stack.split_off(stack.len() - count);
                natives::check_args(*native, &args)?;
                let result = if host_state::handles(*native) {
                    let mut ctx = Ctx {
                        out: &mut *self.out.writer,
                        functions: &self.functions,
                        base: &self.base_dir,
                        fs: &mut self.fs,
                    };
                    self.state.call(*native, args, &mut ctx)?
                } else if native.is_fs() {
                    host_call::call_fs(&mut self.fs, *native, args, &self.base_dir)?
                } else if native.is_ffi() {
                    let mut args = args;
                    let mut lengths = vec![None; args.len()];
                    for (index, value) in args.iter_mut().enumerate() {
                        if let Value::Handle(kind @ crate::types::HKind::Block, id) = value {
                            let handle = [Value::Handle(*kind, *id)];
                            if let Value::Num(size) = self.state.raw.call("size", &handle)? {
                                lengths[index] = Some(size as usize);
                            }
                            *value = self.state.raw.call("address", &handle)?;
                        }
                    }
                    let ffi = self.ffi.clone();
                    let previous = crate::host::ffi::activate(self as *mut Machine);
                    let outcome = host_call::call_ffi(&ffi, *native, args, &lengths, &self.base_dir);
                    crate::host::ffi::activate(previous);
                    outcome?
                } else if native.is_host() {
                    if native.kind() == Kind::Frame {
                        self.state.trace_draw();
                    } else if native.name() == "ink::present" {
                        self.state.trace_present();
                    }
                    host_call::call(&mut self.world, &self.state.textures, *native, args, &frame.scopes)?
                } else {
                    natives::call(*native, args)?
                };
                stack.push(result);
            }
            Op::Spawn(name, count) => {
                let next = self.enter(name, *count, stack)?;
                let id = self.new_task_id();
                self.schedule(
                    0.0,
                    Task {
                        id,
                        frames: vec![next],
                        stack: Vec::new(),
                    },
                );
            }
            Op::Yield => {
                let delay = number(pop!())?;
                if !delay.is_finite() || delay < 0.0 {
                    return Err("yield delay must be a finite, non-negative number".into());
                }
                return Ok(Some(delay));
            }
            Op::Dispatch(_) => return Err("dispatch must run from the main program".into()),
            Op::Pop => {
                pop!();
            }
            Op::Permute(order) => {
                if stack.len() < order.len() {
                    return Err("stack underflow".into());
                }
                let taken = stack.split_off(stack.len() - order.len());
                for slot in order {
                    stack.push(taken.get(*slot).cloned().ok_or("permute index out of range")?);
                }
            }
            Op::Return => {
                let result = pop!();
                if let Some(ty) = frame.func.ret {
                    if !result.fits(ty) {
                        return Err(format!(
                            "{} returned {} ({}) but is declared to return $[{ty}]",
                            frame.func.name,
                            result.ty(),
                            show(&result)
                        ));
                    }
                }
                let base = frame.base;
                stack.truncate(base);
                if let Some(done) = task.frames.pop() {
                    self.release_loans(&done);
                }
                if task.frames.is_empty() {
                    self.last_result = Some(result);
                } else {
                    stack.push(result);
                }
            }
            Op::Dup => {
                let top = stack.last().cloned().ok_or_else(|| "stack underflow".to_string())?;
                stack.push(top);
            }
            Op::MakeRecord(info) => {
                let count = info.fields().len();
                if stack.len() < count {
                    return Err("stack underflow".into());
                }
                let fields = stack.split_off(stack.len() - count);
                check_fields(info, &info.name, info.fields(), &fields)?;
                stack.push(Value::Record(Rc::new(Record { info: info.clone(), fields })));
            }
            Op::MakeVariant(info, tag) => {
                let spec = &info.variants()[*tag];
                if stack.len() < spec.fields.len() {
                    return Err("stack underflow".into());
                }
                let fields = stack.split_off(stack.len() - spec.fields.len());
                check_fields(info, &format!("{}::{}", info.name, spec.name), &spec.fields, &fields)?;
                stack.push(Value::Variant(Rc::new(VariantValue { info: info.clone(), tag: *tag, fields })));
            }
            Op::GetField(name) => {
                let value = pop!();
                let found = match &value {
                    Value::Record(record) => record.info.fields().iter().position(|field| *field.name == **name).map(|index| record.fields[index].clone()),
                    Value::Variant(variant) => variant.info.variants()[variant.tag].fields.iter().position(|field| *field.name == **name).map(|index| variant.fields[index].clone()),
                    other => return Err(format!("cannot read field .{name} of {}", other.ty())),
                };
                stack.push(found.ok_or_else(|| format!("{} has no field .{name}", value.ty()))?);
            }
            Op::SetPath(path) => {
                let root = pop!();
                let value = pop!();
                stack.push(set_path(root, path, value)?);
            }
            Op::IsVariant(info, tag) => {
                let value = pop!();
                stack.push(Value::Bool(matches!(&value, Value::Variant(found) if found.info.name == info.name && found.tag == *tag)));
            }
            Op::Payload(index) => {
                let value = pop!();
                match value {
                    Value::Variant(variant) => stack.push(variant.fields.get(*index).cloned().ok_or("payload index out of range")?),
                    other => return Err(format!("cannot take the payload of {}", other.ty())),
                }
            }
            Op::TryBegin(target) => {
                frame.handlers.push(Handler { target: *target, stack: stack.len(), scopes: frame.scopes.len(), loans: frame.loans.len() });
            }
            Op::TryEnd => {
                frame.handlers.pop();
            }
            Op::Unwrap => {
                let value = pop!();
                let Value::Variant(variant) = &value else {
                    return Err(format!("`try` needs a result, got {}", value.ty()));
                };
                if &*variant.info.name != "result" {
                    return Err(format!("`try` needs a result, got {}", value.ty()));
                }
                if variant.tag == 0 {
                    stack.push(variant.fields[0].clone());
                } else if depth == 1 {
                    let Value::Text(message) = &variant.fields[0] else { return Err("unhandled failure".into()) };
                    return Err(format!("unhandled failure: {message}"));
                } else {
                    let base = frame.base;
                    stack.truncate(base);
                    if let Some(done) = task.frames.pop() {
                        self.release_loans(&done);
                    }
                    stack.push(value);
                }
            }
            Op::MakeClosure(name, count) => {
                if stack.len() < *count {
                    return Err("stack underflow".into());
                }
                let captured = stack.split_off(stack.len() - count);
                stack.push(Value::Func(Rc::new(Closure { name: name.clone(), captured })));
            }
            Op::CallValue(count, labels) => {
                if depth >= self.limits.max_depth {
                    return Err("too much recursion".into());
                }
                if stack.len() < count + 1 {
                    return Err("stack underflow".into());
                }
                let provided = stack.split_off(stack.len() - count);
                let callee = pop!();
                let Value::Func(closure) = callee else {
                    return Err(format!("cannot call a value of type {}", callee.ty()));
                };
                let function = self.functions.get(&closure.name).cloned().ok_or_else(|| format!("{} is not defined", closure.name))?;
                let skip = closure.captured.len();
                let declared = function.params.len() - skip;
                let mut ordered: Vec<Option<Value>> = vec![None; declared];
                let mut next = 0;
                for (value, label) in provided.into_iter().zip(labels) {
                    let index = match label {
                        None => {
                            next += 1;
                            next - 1
                        }
                        Some(label) => function.params[skip..]
                            .iter()
                            .position(|param| *param.name == **label)
                            .ok_or_else(|| format!("{} has no parameter ${label}", closure.name))?,
                    };
                    if index >= declared {
                        return Err(format!("{} takes {declared} argument(s)", closure.name));
                    }
                    if ordered[index].replace(value).is_some() {
                        return Err(format!("argument ${} of {} is given twice", function.params[skip + index].name, closure.name));
                    }
                }
                let start = stack.len();
                stack.extend(closure.captured.iter().cloned());
                for (index, value) in ordered.into_iter().enumerate() {
                    stack.push(value.ok_or_else(|| format!("{} needs an argument for ${}", closure.name, function.params[skip + index].name))?);
                }
                #[cfg(feature = "jit")]
                if self.limits.max_steps.is_none() && !self.profile {
                    if let Some(jit) = self.jit.as_mut() {
                        if let Some(result) = {
                            let mut host = crate::jitrt::Host { state: &mut self.state, out: &mut *self.out.writer, functions: &self.functions, base: &self.base_dir, fs: &mut self.fs };
                            jit.call(&closure.name, &stack[start..], depth, self.limits.max_depth, &mut self.globals, &mut host)
                        } {
                            stack.truncate(start);
                            match result {
                                Ok(value) => stack.push(value),
                                Err(message) => {
                                    *self.native_trace.borrow_mut() = jit.trace();
                                    return Err(message);
                                }
                            }
                            return Ok(None);
                        }
                    }
                }
                let next = self.enter(&closure.name, function.params.len(), stack)?;
                if next.func.yields {
                    return Err(format!("{} yields and cannot be called as a value", closure.name));
                }
                task.frames.push(next);
            }
        }
        Ok(None)
    }
}
