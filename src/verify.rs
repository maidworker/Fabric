// custom compiler - trademarked by wudk

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

use crate::bytecode::{Function, Keep, Name, Op, Program};
use crate::natives::Kind;
use crate::types::{BinOp, Scope};

#[derive(Clone, Debug, PartialEq)]
pub struct VerifyError {
    pub function: String,
    pub index: Option<usize>,
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.index {
            Some(index) => write!(
                f,
                "{}[{}] in {} at instruction {}: {}",
                "verify", self.code, self.function, index, self.message
            ),
            None => write!(f, "verify[{}] in {}: {}", self.code, self.function, self.message),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VerifyReport {
    pub functions: usize,
    pub instructions: usize,
    pub max_stack: usize,
    pub unreachable: usize,
}

pub type Linked = HashMap<Name, Rc<Function>>;

struct Checker<'a> {
    program: &'a Program,
    linked: &'a Linked,
    function: &'a Function,
    is_main: bool,
    emit_at: Vec<usize>,
    errors: Vec<VerifyError>,
}

impl Checker<'_> {
    fn fail(&mut self, index: Option<usize>, code: &'static str, message: impl Into<String>) {
        self.errors.push(VerifyError {
            function: self.function.name.to_string(),
            index,
            code,
            message: message.into(),
        });
    }

    fn find(&self, name: &str) -> Option<&Function> {
        self.program
            .functions
            .get(name)
            .map(|f| f.as_ref())
            .or_else(|| self.linked.get(name).map(|f| f.as_ref()))
    }

    fn effect(&mut self, index: usize, op: &Op) -> (usize, usize) {
        match op {
            Op::Const(_) | Op::Load(..) | Op::Move(..) | Op::LoadNow | Op::State(..) => (0, 1),
            Op::Store(..) | Op::Compound(..) => (1, 0),
            Op::Borrow(..) | Op::Release(..) | Op::BorrowEnter(..) | Op::BorrowExit(..) => (0, 0),
            Op::IncDec(_, _, _, keep) => (0, usize::from(*keep != Keep::Nothing)),
            Op::Binary(_) => (2, 1),
            Op::Neg | Op::Not | Op::AssertBool => (1, 1),
            Op::Jump(_) => (0, 0),
            Op::JumpFalse(_) | Op::SkipFalse(_) => (1, 0),
            Op::Call(name, count) => {
                match self.find(name).map(|f| (f.params.len(), f.yields)) {
                    None => self.fail(Some(index), "V0006", format!("call to undefined function `{name}`")),
                    Some((arity, yields)) => {
                        if arity != *count {
                            self.fail(
                                Some(index),
                                "V0007",
                                format!("`{name}` takes {arity} argument(s), call passes {count}"),
                            );
                        }
                        if yields {
                            self.fail(
                                Some(index),
                                "V0008",
                                format!("`{name}` yields and cannot be called synchronously"),
                            );
                        }
                    }
                }
                (*count, 1)
            }
            Op::Spawn(name, count) => {
                match self.find(name).map(|f| f.params.len()) {
                    None => self.fail(Some(index), "V0006", format!("spawn of undefined function `{name}`")),
                    Some(arity) if arity != *count => self.fail(
                        Some(index),
                        "V0007",
                        format!("`{name}` takes {arity} argument(s), spawn passes {count}"),
                    ),
                    Some(_) => {}
                }
                (*count, 0)
            }
            Op::CallNative(native, count) => {
                if native.kind() == Kind::Frame && self.emit_at.get(index).copied().unwrap_or(0) == 0 {
                    self.fail(
                        Some(index),
                        "V0020",
                        format!("`{}` is outside an emit capability scope", native.name()),
                    );
                }
                if native.kind() == Kind::Scheduler && !self.is_main {
                    self.fail(
                        Some(index),
                        "V0021",
                        format!("`{}` is only allowed in the main program", native.name()),
                    );
                }
                let arity_ok = if native.is_variadic() { *count >= native.arity() } else { native.arity() == *count };
                if !arity_ok {
                    self.fail(
                        Some(index),
                        "V0007",
                        format!("`{}` takes {} argument(s), call passes {count}", native.name(), native.arity()),
                    );
                }
                (*count, 1)
            }
            Op::Yield => {
                if self.is_main {
                    self.fail(Some(index), "V0009", "yield is not allowed in the main program");
                }
                (1, 0)
            }
            Op::Dispatch(limited) => {
                if !self.is_main {
                    self.fail(Some(index), "V0009", "dispatch is only allowed in the main program");
                }
                (usize::from(*limited), 0)
            }
            Op::BeginEmit => (1, 0),
            Op::EndEmit => (0, 0),
            Op::Out(count) => {
                if *count != 1 {
                    self.fail(Some(index), "V0010", "io::push requires exactly one serialized buffer");
                }
                (*count, 0)
            }
            Op::Pop => (1, 0),
            Op::Permute(order) => {
                let mut seen = vec![false; order.len()];
                let valid = order.iter().all(|slot| match seen.get_mut(*slot) {
                    Some(mark) if !*mark => {
                        *mark = true;
                        true
                    }
                    _ => false,
                });
                if !valid {
                    self.fail(Some(index), "V0019", "permute operand is not a permutation of its own length");
                }
                (order.len(), order.len())
            }
            Op::Return => (1, 0),
            Op::Dup => (1, 2),
            Op::MakeRecord(info) => (info.fields().len(), 1),
            Op::MakeVariant(info, tag) => (info.variants().get(*tag).map_or(0, |variant| variant.fields.len()), 1),
            Op::GetField(_) | Op::IsVariant(..) | Op::Payload(_) | Op::Unwrap => (1, 1),
            Op::SetPath(_) => (2, 1),
            Op::TryBegin(_) | Op::TryEnd => (0, 0),
            Op::MakeClosure(name, count) => {
                match self.find(name) {
                    Some(function) if function.params.len() >= *count => {}
                    Some(function) => {
                        let have = function.params.len();
                        self.fail(Some(index), "V0007", format!("closure of {name} captures {count} value(s) but it has {have} parameter(s)"));
                    }
                    None => self.fail(Some(index), "V0006", format!("closure refers to undefined function `{name}`")),
                }
                (*count, 1)
            }
            Op::CallValue(count, labels) => {
                if labels.len() != *count {
                    self.fail(Some(index), "V0010", format!("call-value has {} label slot(s) for {count} argument(s)", labels.len()));
                }
                (count + 1, 1)
            }
        }
    }

    fn scope_checks(&mut self, index: usize, op: &Op) {
        let scope = match op {
            Op::Load(scope, _)
            | Op::Move(scope, _)
            | Op::BorrowEnter(scope, _, _)
            | Op::BorrowExit(scope, _, _)
            | Op::State(scope, _)
            | Op::Store(scope, _, _)
            | Op::Borrow(scope, _, _)
            | Op::Release(scope, _)
            | Op::IncDec(scope, _, _, _)
            | Op::Compound(scope, _, _) => *scope,
            _ => return,
        };
        if scope == Scope::Local && self.is_main {
            self.fail(Some(index), "V0005", "local variable access in the main program");
        }
    }

    fn run(&mut self) -> (usize, usize) {
        let function = self.function;
        let code = &function.code;
        let length = code.len();

        if length == 0 {
            self.fail(None, "V0001", "function has no instructions");
            return (0, 0);
        }
        if function.spans.len() != length {
            self.fail(
                None,
                "V0002",
                format!("{} span(s) for {length} instruction(s)", function.spans.len()),
            );
        }
        let mut seen = HashSet::new();
        for param in &function.params {
            if !seen.insert(param.name.clone()) {
                self.fail(None, "V0011", format!("duplicate parameter `{}`", param.name));
            }
        }
        if self.is_main && !function.params.is_empty() {
            self.fail(None, "V0011", "the main program cannot take parameters");
        }

        // Emission scopes are lexical capabilities. Validate their structure and
        // reject any bytecode push that is not enclosed by a BeginEmit/EndEmit pair.
        let mut emit_depth = 0usize;
        self.emit_at = Vec::with_capacity(length);
        for (index, op) in code.iter().enumerate() {
            self.emit_at.push(emit_depth);
            match op {
                Op::BeginEmit => emit_depth += 1,
                Op::EndEmit => {
                    if emit_depth == 0 {
                        self.fail(Some(index), "V0016", "emit scope closes without an opening capability");
                    } else {
                        emit_depth -= 1;
                    }
                }
                Op::Out(_) if emit_depth == 0 => self.fail(Some(index), "V0017", "io::push is outside an emit capability scope"),
                _ => {}
            }
        }
        if emit_depth != 0 {
            self.fail(None, "V0018", format!("{emit_depth} emit capability scope(s) are not closed"));
        }

        let mut depth: Vec<Option<usize>> = vec![None; length];
        let mut work: Vec<(usize, usize)> = vec![(0, 0)];
        let mut max_stack = 0usize;

        while let Some((pc, entering)) = work.pop() {
            if pc >= length {
                self.fail(
                    Some(length - 1),
                    "V0003",
                    "execution can fall off the end of the function",
                );
                continue;
            }
            match depth[pc] {
                Some(known) if known == entering => continue,
                Some(known) => {
                    self.fail(
                        Some(pc),
                        "V0004",
                        format!("inconsistent stack depth: {known} on one path, {entering} on another"),
                    );
                    continue;
                }
                None => depth[pc] = Some(entering),
            }

            let op = &code[pc];
            self.scope_checks(pc, op);
            if let Op::Binary(binary) = op {
                if matches!(binary, BinOp::And | BinOp::Or) {
                    self.fail(Some(pc), "V0012", "logical operators must be lowered to jumps");
                }
            }
            let (pops, pushes) = self.effect(pc, op);
            if entering < pops {
                self.fail(
                    Some(pc),
                    "V0013",
                    format!("stack underflow: needs {pops} value(s), has {entering}"),
                );
                continue;
            }
            let after = entering - pops + pushes;
            max_stack = max_stack.max(entering.max(after));

            match op {
                Op::Return => {
                    if entering != 1 {
                        self.fail(
                            Some(pc),
                            "V0014",
                            format!("return with {entering} value(s) on the stack, expected 1"),
                        );
                    }
                }
                Op::Jump(target) => {
                    if *target >= length {
                        self.fail(Some(pc), "V0015", format!("jump target {target} is outside 0..{length}"));
                    } else {
                        work.push((*target, after));
                    }
                }
                Op::JumpFalse(target) | Op::SkipFalse(target) => {
                    if *target >= length {
                        self.fail(Some(pc), "V0015", format!("jump target {target} is outside 0..{length}"));
                    } else {
                        work.push((*target, after));
                    }
                    work.push((pc + 1, after));
                }
                Op::TryBegin(target) => {
                    if *target >= length {
                        self.fail(Some(pc), "V0015", format!("handler target {target} is outside 0..{length}"));
                    } else {
                        work.push((*target, after + 1));
                    }
                    work.push((pc + 1, after));
                }
                _ => work.push((pc + 1, after)),
            }
        }

        let unreachable = depth.iter().filter(|d| d.is_none()).count();
        (max_stack, unreachable)
    }
}

pub fn verify(program: &Program, linked: &Linked) -> Result<VerifyReport, Vec<VerifyError>> {
    let mut errors = Vec::new();
    let mut report = VerifyReport::default();

    let mut all: Vec<(&Function, bool)> = vec![(program.main.as_ref(), true)];
    all.extend(program.functions.values().map(|f| (f.as_ref(), false)));

    for (function, is_main) in all {
        if !is_main && function.name.is_empty() {
            errors.push(VerifyError {
                function: "<unnamed>".into(),
                index: None,
                code: "V0016",
                message: "function has an empty name".into(),
            });
        }
        let mut checker = Checker {
            program,
            linked,
            function,
            is_main,
            emit_at: Vec::new(),
            errors: Vec::new(),
        };
        let (max_stack, unreachable) = checker.run();
        errors.extend(checker.errors);
        report.functions += 1;
        report.instructions += function.code.len();
        report.max_stack = report.max_stack.max(max_stack);
        report.unreachable += unreachable;
    }

    for (key, function) in &program.functions {
        if **key != *function.name {
            errors.push(VerifyError {
                function: key.to_string(),
                index: None,
                code: "V0016",
                message: format!("function table key `{key}` does not match its name `{}`", function.name),
            });
        }
    }

    if errors.is_empty() { Ok(report) } else { Err(errors) }
}
