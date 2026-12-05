// custom compiler - trademarked by wudk

pub struct CodeInfo {
    pub code: &'static str,
    pub title: &'static str,
    pub help: &'static str,
}

pub const CODES: &[CodeInfo] = &[
    CodeInfo { code: "E0001", title: "unexpected character", help: "The lexer found a character that is not part of Fabric syntax. Variables are written `$name`; comments start with `^`." },
    CodeInfo { code: "E0002", title: "unterminated string literal", help: "A string started with `\"` but did not end on the same line. Close it, or use the `\\n` escape for a newline." },
    CodeInfo { code: "E0003", title: "invalid string literal", help: "A string contains an unknown or incomplete escape. Valid escapes: \\n \\r \\t \\0 \\\\ \\\" and \\u{HEX}." },
    CodeInfo { code: "E0004", title: "unknown type annotation", help: "Type annotations are $[number], $[string], and $[bool]." },
    CodeInfo { code: "E0005", title: "invalid numeric literal", help: "A number is malformed or outside the range of a 64-bit float." },
    CodeInfo { code: "E0101", title: "unexpected token", help: "The parser expected something else here. Note that Fabric assigns with `==`, not `=`." },
    CodeInfo { code: "E0102", title: "`end` or `else` without an open block", help: "Every `end` closes an `if`, `while`, or `def`; `else` belongs inside an `if`." },
    CodeInfo { code: "E0103", title: "block is missing its `end`", help: "An `if`, `while`, or `def` was never closed. In the console this means the input continues on the next line." },
    CodeInfo { code: "E0104", title: "name used like a function without `(`", help: "A bare name is not a value. Variables begin with `$`; function calls need parentheses." },
    CodeInfo { code: "E0105", title: "keyword used as a name", help: "Keywords such as `end`, `if`, `out`, and `use` cannot name functions or imports." },
    CodeInfo { code: "E0106", title: "definition or import in a nested block", help: "`def`, `use`, `using`, and `* put` are only allowed at the top level." },
    CodeInfo { code: "E0107", title: "check without an action", help: "A bare expression is a check and must be followed by `:: action`. Calls may stand alone." },
    CodeInfo { code: "E0108", title: "invalid parameter", help: "Parameters are plain `$names`, optionally followed by a type: `$count $[number]`." },
    CodeInfo { code: "E0109", title: "`out` without operands", help: "`out` needs at least one comma-separated operand." },
    CodeInfo { code: "E0110", title: "invalid import", help: "An import alias must be a single name: `using Alias = some::namespace`." },
    CodeInfo { code: "E0201", title: "undefined variable", help: "The variable is not defined at this point. Inside functions, variables resolve to locals first, then to globals assigned at the top level." },
    CodeInfo { code: "E0207", title: "duplicate parameter", help: "A function declares two parameters with the same name." },
    CodeInfo { code: "E0211", title: "read-only variable", help: "`$now` and `$x.State` can be read but never assigned, incremented, borrowed, or released." },
    CodeInfo { code: "E0301", title: "invalid operation for these types", help: "The operator is not defined for the operand types. `+` joins strings or adds numbers; arithmetic and ordering need numbers; `and`, `or`, and `not` need bools." },
    CodeInfo { code: "E0302", title: "type mismatch in assignment", help: "A variable declared with $[type] can only hold values of that type. `nil` is not accepted by a typed variable." },
    CodeInfo { code: "E0303", title: "condition is not a bool", help: "Fabric has no truthiness. Conditions in `if`, `while`, and checks must be bool, for example `$n > 0`." },
    CodeInfo { code: "E0305", title: "argument type mismatch", help: "An argument does not match the parameter's declared type." },
    CodeInfo { code: "E0306", title: "division by zero", help: "The divisor of `/`, `//`, or `%` is a constant zero." },
    CodeInfo { code: "E0307", title: "return type mismatch", help: "A `return` does not match the function's declared `-> $[type]`." },
    CodeInfo { code: "E0308", title: "missing return", help: "A function declared with `-> $[type]` can reach its `end` without returning a value." },
    CodeInfo { code: "E0309", title: "cannot increment a non-number", help: "`++` and `--` work on numeric variables only." },
    CodeInfo { code: "E0401", title: "wrong number of arguments", help: "The call passes a different number of arguments than the function declares." },
    CodeInfo { code: "E0402", title: "undefined function", help: "No function, import alias, or `using` namespace provides this name." },
    CodeInfo { code: "E0403", title: "invalid release operand", help: "`release` and `clean` take exactly one plain `$variable`." },
    CodeInfo { code: "E0404", title: "yielding function called synchronously", help: "A function that calls `yield` suspends, so it must be started with `%task : name(...)`." },
    CodeInfo { code: "E0405", title: "native function started as a task", help: "Native functions such as `fs::read` run immediately and cannot be started with `%task`." },
    CodeInfo { code: "E0406", title: "builtin redefined", help: "`wait`, `yield`, `run`, `dispatch`, `clean`, and `release` are builtins." },
    CodeInfo { code: "E0407", title: "reserved namespace", help: "The `fs` namespace belongs to native functions." },
    CodeInfo { code: "E0408", title: "duplicate function", help: "A function with this name is already defined." },
    CodeInfo { code: "E0501", title: "mutation of a borrowed variable", help: "A variable borrowed with `%task : $x >t, 1` cannot be assigned, incremented, or released until it is returned with `%sched : $x <t, 0`." },
    CodeInfo { code: "E0503", title: "operation used under the wrong lib", help: "Borrow belongs to %task, unborrow to %sched, yield to %sync, dispatch to %sched, release to %drop." },
    CodeInfo { code: "E0510", title: "yield outside a function", help: "`yield` suspends a task, so it is only valid inside `def`." },
    CodeInfo { code: "E0511", title: "dispatch inside a function", help: "`dispatch` advances the scheduler and is only valid in the main program." },
    CodeInfo { code: "E0512", title: "builtin used inside an expression", help: "`yield`, `dispatch`, and `release` are statements, not values." },
    CodeInfo { code: "E0513", title: "return outside a function", help: "`return` is only valid inside `def`." },
    CodeInfo { code: "W0201", title: "unreachable code", help: "Statements after an unconditional `return` never run." },
    CodeInfo { code: "W0202", title: "possibly uninitialized variable", help: "The variable is assigned on some control-flow paths but not all of them." },
    CodeInfo { code: "W0203", title: "unused import", help: "A `use` or `using` introduced a name that is never referenced." },
    CodeInfo { code: "W0204", title: "variable redeclared with a different type", help: "A typed variable was declared again with another type." },
    CodeInfo { code: "W0205", title: "comparison is always constant", help: "Two values of different known types are never equal." },
    CodeInfo { code: "W0206", title: "fallback is never used", help: "The left side of `??` can never be nil, so the right side is dead." },
    CodeInfo { code: "R0001", title: "runtime error", help: "The program failed while running. The notes list the active calls, innermost first." },
    CodeInfo { code: "V0001", title: "empty function body", help: "Bytecode verifier: a function has no instructions." },
    CodeInfo { code: "V0002", title: "span table mismatch", help: "Bytecode verifier: instruction and span counts differ." },
    CodeInfo { code: "V0003", title: "execution can fall off the end", help: "Bytecode verifier: some path never reaches `return`." },
    CodeInfo { code: "V0004", title: "inconsistent stack depth", help: "Bytecode verifier: two control-flow paths reach one instruction with different stack heights." },
    CodeInfo { code: "V0005", title: "local access in main", help: "Bytecode verifier: the main program has no local variables." },
    CodeInfo { code: "V0006", title: "undefined call target", help: "Bytecode verifier: a call or spawn names a function that is not loaded." },
    CodeInfo { code: "V0007", title: "call arity mismatch", help: "Bytecode verifier: argument count differs from the callee's parameter count." },
    CodeInfo { code: "V0008", title: "synchronous call of a yielding function", help: "Bytecode verifier: yielding functions must be spawned." },
    CodeInfo { code: "V0009", title: "scheduler op in the wrong place", help: "Bytecode verifier: yield only in functions, dispatch only in main." },
    CodeInfo { code: "V0010", title: "empty out", help: "Bytecode verifier: `out` with zero operands." },
    CodeInfo { code: "V0011", title: "invalid parameters", help: "Bytecode verifier: duplicate parameter names, or parameters on main." },
    CodeInfo { code: "V0012", title: "logical operator not lowered", help: "Bytecode verifier: `and`/`or` must be compiled to jumps." },
    CodeInfo { code: "V0013", title: "stack underflow", help: "Bytecode verifier: an instruction pops more values than exist." },
    CodeInfo { code: "V0014", title: "bad stack at return", help: "Bytecode verifier: `return` needs exactly one value on the stack." },
    CodeInfo { code: "V0015", title: "jump target out of range", help: "Bytecode verifier: a jump leaves the function." },
    CodeInfo { code: "V0016", title: "function table inconsistency", help: "Bytecode verifier: a table key does not match the function name." },
];

pub fn lookup(code: &str) -> Option<&'static CodeInfo> {
    let wanted = code.trim().to_ascii_uppercase();
    CODES.iter().find(|info| info.code == wanted)
}

pub fn explain(code: &str) -> Option<String> {
    lookup(code).map(|info| format!("{}: {}\n\n{}\n", info.code, info.title, info.help))
}
