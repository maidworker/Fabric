// custom compiler - trademarked by wudk

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

use crate::bytecode::{Function, Keep, Name, Op, Program};
use crate::diag::Diagnostics;
use crate::natives;
use crate::span::{SourceMap, Span};
use crate::types::{Scope, Ty};
use crate::value::{eval_binary, eval_neg, number, show, truth, Value};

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
}

impl RuntimeError {
    pub fn diagnostics(&self, map: &SourceMap) -> Diagnostics {
        let mut diags = Diagnostics::new();
        let diagnostic = diags.error("R0001", self.span, self.message.clone());
        for (name, span) in self.trace.iter().rev() {
            diagnostic.note(format!("in {name} at {}", map.describe(*span)));
        }
        diags
    }
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub value: Value,
    pub declared: Option<Ty>,
    pub borrowed: bool,
}

pub type Table = HashMap<Name, Slot>;

struct Frame {
    func: Rc<Function>,
    at: usize,
    locals: Option<Table>,
    base: usize,
}

struct Task {
    frames: Vec<Frame>,
    stack: Vec<Value>,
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

pub struct Machine {
    pub functions: HashMap<Name, Rc<Function>>,
    pub globals: Table,
    queue: BTreeMap<(u64, u64), Task>,
    order: u64,
    pub now: f64,
    pub base_dir: PathBuf,
    out: Box<dyn Write>,
    pub limits: Limits,
    pub steps: u64,
}

impl Machine {
    pub fn new(base_dir: PathBuf, out: Box<dyn Write>) -> Self {
        Self {
            functions: HashMap::new(),
            globals: HashMap::new(),
            queue: BTreeMap::new(),
            order: 0,
            now: 0.0,
            base_dir,
            out,
            limits: Limits::default(),
            steps: 0,
        }
    }

    pub fn load(&mut self, program: &Program) {
        for (name, function) in &program.functions {
            self.functions.insert(name.clone(), function.clone());
        }
    }

    pub fn run_main(&mut self, program: &Program) -> Result<(), RuntimeError> {
        self.load(program);
        let mut task = Task {
            frames: vec![Frame {
                func: program.main.clone(),
                at: 0,
                locals: None,
                base: 0,
            }],
            stack: Vec::new(),
        };
        self.resume(&mut task).map(|_| ())
    }

    pub fn reset(&mut self) {
        self.functions.clear();
        self.globals.clear();
        self.queue.clear();
        self.order = 0;
        self.now = 0.0;
        self.steps = 0;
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
        let _ = self.out.flush();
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
        RuntimeError { message, span, trace }
    }

    fn resume(&mut self, task: &mut Task) -> Result<Option<f64>, RuntimeError> {
        loop {
            let Some(frame) = task.frames.last_mut() else {
                return Ok(None);
            };
            let func = frame.func.clone();
            let at = frame.at;
            let Some(op) = func.code.get(at) else {
                task.frames.pop();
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

            match self.step(op, task) {
                Ok(Some(delay)) => return Ok(Some(delay)),
                Ok(None) => {}
                Err(message) => return Err(self.fail(task, at, &func, message)),
            }
        }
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
            locals.insert(
                param.name.clone(),
                Slot {
                    value,
                    declared: param.ty,
                    borrowed: false,
                },
            );
        }
        Ok(Frame {
            func: function.clone(),
            at: 0,
            locals: Some(locals),
            base: stack.len(),
        })
    }

    fn step(&mut self, op: &Op, task: &mut Task) -> Result<Option<f64>, String> {
        let depth = task.frames.len();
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
                let value = slot!(*scope, name).value.clone();
                stack.push(value);
            }
            Op::State(scope, name) => {
                let borrowed = slot!(*scope, name).borrowed;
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
                if old.is_some_and(|slot| slot.borrowed) {
                    return Err(format!("cannot assign to ${name} while it is borrowed"));
                }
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
                table.insert(
                    name.clone(),
                    Slot {
                        value,
                        declared,
                        borrowed: false,
                    },
                );
            }
            Op::Borrow(scope, name, flag) => {
                slot!(*scope, name).borrowed = *flag;
            }
            Op::Release(scope, name) => {
                if slot!(*scope, name).borrowed {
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
                if slot.borrowed {
                    return Err(format!("cannot mutate ${name} while it is borrowed"));
                }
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
                if slot.borrowed {
                    return Err(format!("cannot mutate ${name} while it is borrowed"));
                }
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
            Op::Out(count) => {
                if stack.len() < *count {
                    return Err("stack underflow".into());
                }
                let values = stack.split_off(stack.len() - count);
                let line = values.iter().map(show).collect::<String>();
                writeln!(self.out, "{line}").map_err(|e| format!("cannot write output: {e}"))?;
            }
            Op::Call(name, count) => {
                if depth >= self.limits.max_depth {
                    return Err("too much recursion".into());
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
                let result = natives::call(*native, args, &self.base_dir)?;
                stack.push(result);
            }
            Op::Spawn(name, count) => {
                let next = self.enter(name, *count, stack)?;
                self.schedule(
                    0.0,
                    Task {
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
                task.frames.pop();
                if !task.frames.is_empty() {
                    stack.push(result);
                }
            }
        }
        Ok(None)
    }
}
