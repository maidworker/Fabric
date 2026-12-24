# Explicit I/O and sink capabilities

## Language invariant

I/O is an explicitly granted capability, never an ambient privilege. A function can emit only when it receives a value explicitly typed as `io::Sink` (or the compatible concrete `io::Stdout` capability) and names that value in an `emit` block. The compiler rejects legacy `out` and direct `io::push` calls outside an emission scope.

## Syntax

The surface syntax reserves `>>` for I/O capability binding, uses `=` for ordinary value assignment, and keeps `==` for equality comparison. The parser accepts `>>` only after an explicit `$[io::Sink]` or `$[io::Stdout]` annotation; semantic analysis additionally verifies that its value has the `io::Sink` type. Conversely, assigning an `io::Sink` value with `=` is rejected, including when the variable type would otherwise be inferred.

```fabric
$stdout $[io::Stdout] >> io::stdout()

emit $stdout {
    io::push("Hello, World!\n")
}
```

Equality remains available in ordinary expressions:

```fabric
$same $[bool] = ($left == $right)
```

`io::push` accepts exactly one string. Numbers, booleans, and other values must be explicitly formatted by the program before pushing. Newlines are ordinary bytes and must be supplied by the programmer.

## Function capabilities

```fabric
def greet($sink $[io::Sink], $message $[string]) :: {
    emit $sink {
        io::push($message)
    }
}

$message $[string] = "ready\n"
greet($stdout, $message)
```

The capability appears in the function signature and at the call site. A function without a sink parameter cannot emit. `io::stdout()` is the current built-in capability constructor; the VM's host output writer can be replaced with an in-memory writer for tests or redirected execution.

## Compiler and VM implementation

- Lexer recognizes qualified capability annotations such as `$[io::Stdout]`.
- Parser recognizes lexically scoped `emit $target { ... }` blocks and reserves `>>` for explicitly typed Sink bindings; ordinary declarations use `=`.
- Semantic analysis requires the target to have the explicit `io::Sink` type, and permits `io::push` only as a standalone statement inside an emit block.
- Semantic analysis rejects non-string pushes (no implicit coercion), rejects `io::Sink` values assigned with `=`, rejects non-Sink values bound with `>>`, and rejects the legacy `out` statement.
- Lowering emits `BeginEmit` / `EndEmit` bytecode around each lexical scope and statically resolves `io::push` to the bytecode push operation; it does not perform dynamic name lookup for the sink operation.
- The bytecode verifier rejects pushes outside balanced emission scopes and malformed scope nesting.
- `io::stdout()` creates a `Value::Sink` capability marker through a compiler-known native; the VM checks the marker when entering an emission scope.
- Each VM frame owns its own active-sink stack, so a caller's emission scope is not ambient authority inherited by a callee.
- The VM output operation accepts exactly one string buffer and writes its exact bytes without adding a newline.
- The VM uses a statically dispatched Rust `Sink::drain` trait implementation and calls `sys_draw` with an explicit byte length.
- Bytecode serialization includes the sink capability value and uses a new format version.

## Deliberate implementation boundary

This implementation provides a concrete stdout capability and host-level output redirection. The current language does not yet have general user-definable trait implementations or multiple runtime sink backends, so user-defined `Sink::drain` implementations and arbitrary per-call sink objects are not yet supported. The current VM routes the built-in sink through its configured host writer. `sys::draw` is represented by the VM's explicit-length host boundary, not yet exposed as a general user-callable unsafe raw-pointer intrinsic. Filesystem and network natives remain separate capabilities and still need a broader effect/capability audit before the language can claim that all external I/O is capability-gated.
