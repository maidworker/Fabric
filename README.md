# 🧙‍♂️ Fabric

Fabric is a Rust-implemented interpreted systems language combining an assembly-inspired execution model, Rust-like ownership concepts, C++-style operators, and Luau-like scripting logics.

## Run

```sh
cargo run -- hello.f
cargo run -- run modern.f
cargo run -- --color hello.f
cargo run -- bytecode hello.f
cargo run -- repl
```

## Toolchain

The compiler is a pipeline of independent stages, each usable on its own:

| Stage | Module | Output |
|---|---|---|
| Lexer | `lexer` | Trivia-preserving tokens with spans |
| Parser | `parser` | `ast::Program` with source spans and node ids; recovers from errors; knows nothing about bytecode |
| Semantic analysis | `sema` | Scopes, function signatures, types, borrow state, imports; invalid-operation detection |
| Lowering | `lower` | Bytecode `Program`, one span per instruction, static scope tags |
| Verifier | `verify` | Stack-depth, jump, arity, scope and call-target checks (`V0001`–`V0016`) |
| VM | `vm` | Frame-based interpreter with step and depth limits and runtime errors carrying call traces |
| Codec | `codec` | Binary `.fbc` images, optionally embedding sources |

Every diagnostic has a code (`E` syntax/semantic, `W` warning, `R` runtime, `V` verifier). `fabric explain E0301` describes any code and `fabric explain` lists them all. A test fails if the compiler can emit a code that `explain` does not know.

Diagnostics can carry machine-applicable fixes. The human format prints a `help:` line with the corrected source line, and `--format json` adds `labels` (secondary spans such as "value moved here") and `suggestions` (`message`, span, `replacement`) to every entry, so editors can offer quick fixes. Fixes are attached to misspelled variables, functions and labels, a leftover `end`, capability copies (`E0631`) and ownership mismatches (`E0632`). Identical diagnostics are reported once.

## Commands

```text
fabric new <NAME>            create a project
fabric check [FILE|DIR]      parse, analyse, lower and verify
fabric build [FILE] [-o OUT] write a verified .fbc image (add --no-sources to strip sources)
fabric bundle [FILE] [-o OUT] one self-contained executable (see "Shipping a program")
fabric run [FILE|.fbc]       run a source file, project or bytecode image (--native, --profile, --flame FILE)
fabric debug [FILE|.fbc]     step through a program (--break [FILE:]LINE; commands are read from stdin)
fabric fmt [--check] [PATH]  format source (idempotent, token-preserving)
fabric doc [PATH] [-o FILE]  Markdown reference from `^` comments and signatures
fabric lsp                   language server on stdio (see "Developer tools")
fabric test [PATH...]        run Fabric tests (--filter TEXT, --list)
fabric ast [FILE]            syntax tree with source spans
fabric bytecode [FILE|.fbc]  bytecode listing with source positions
fabric verify [FILE|.fbc]    verifier report
fabric explain [CODE]        diagnostic reference
fabric package [--out DIR]   build a checksummed .fpkg archive
fabric pkg <fpm command>     run any fpm command
fabric bind HEADER [options] turn a C header into a Fabric module (see "C header importer")
fabric repl                  interactive console
```

Shared options: `--format human|short|json`, `--color=always|never|auto`, `--deny-warnings`, `--max-steps N`, `--max-depth N`, `--stats`. Exit status is 0 on success, 1 on compile/runtime failure and 2 on bad usage.

## Tests written in Fabric

`fabric test` runs every `.f` file under `tests/`. Expectations live in comments:

```fabric
^ expect: 42
^ expect-error: E0301 E0302
^ expect-warning: W0201
^ expect-runtime-error: division by zero
```

Each passing run is also encoded to `.fbc`, decoded, verified and re-run, and its behaviour must match.

## Console

`fabric repl` keeps variables, functions and scheduled tasks between inputs and type-checks every input against the session. Commands: `:help :clear :exit :vars :funcs :type <expr> :ast <code> :bytecode <code> :explain <code> :history :save <file> :load <file> :tasks :reset :pwd`, plus `:package` and `:pkg <fpm command>` for package management without leaving the console.

## Packages (fpm)

```text
fpm new <NAME> | init
fpm install [SOURCE]        declared deps, a directory, a Git URL, or a .fpkg archive
fpm install NAME[@REQ]      from the offline registry, e.g. linear@^0.2
fpm available [NAME]        registry packages and versions
fpm uninstall <NAME> [--force]
fpm update                  git pull for Git packages, newest matching registry versions, re-sync local ones
fpm list | info <NAME> | tree
fpm verify                  manifest, Fabric.lock and installed packages (SHA-256 tree hashes)
fpm lock                    regenerate Fabric.lock
fpm package [--out DIR]     build NAME-VERSION.fpkg (compiles the project first)
fpm inspect <FILE> | unpack <FILE> [DIR]
fpm check | build | run | test | clean
```

Packages live in `packages/<name>/src/lib.f` and are compiled before the entry file in dependency order; cycles are reported. Dependencies in `Fabric.toml` are `name = { path = "..." }`, `{ git = "..." }`, `{ archive = "..." }` or a semver requirement, `name = "^0.2.0"`.

Requirements follow Cargo's rules: `^1.2` and a bare `1.2` allow `>=1.2.0, <2.0.0` (for `0.x` the minor version is the breaking one), `~1.2` allows `1.2.x`, `1.*` is a wildcard, and `>=1.2, <1.5` combines comparators. Pre-releases match only when the requirement names one.

The registry is offline: `<project>/registry/` (directories with a `Fabric.toml`, or `.fpkg` archives), every directory in the `FABRIC_REGISTRY` environment variable (a path list), and the packages bundled into the `fabric` binary (`linear`, `glyphs`), so `fpm install linear` works with no network. When several packages ask for the same dependency (the manifest and every installed package), the resolver picks the highest version that satisfies all of them and prefers the version already recorded in `Fabric.lock`, so a rebuild from the lock file reproduces the same tree even after newer releases appear. `fpm update` re-resolves to the newest matching versions. `Fabric.lock` records `source = "registry:NAME@VERSION"`, a SHA-256 tree hash and the resolved `dependencies`; `fpm verify` also reports an installed version that violates a requirement. There is no remote registry or download step.

## Testing

`cargo test` runs the compiler regression suite, frontend/semantic tests, verifier and VM tests, codec fuzzing, CLI, package and console tests, and the Fabric-native tests in `tests/fabric/`.

## Explicit I/O and capabilities

Fabric's target I/O design is capability-based: code may perform I/O only when the caller explicitly supplies the relevant capability. Output must name its target, and each value must be explicitly serialized with `io::push`. There is no implicit `stdout`, string coercion, or newline insertion.

The surface syntax reserves `>>` for I/O capability binding, uses `=` for ordinary value assignment, and keeps `==` for equality comparison:

```fabric
$stdout $[io::Stdout] >> io::stdout()

emit $stdout {
    io::push("Hello, World!\n")
}
```

The implementation boundary has four distinct responsibilities:

1. `emit` establishes a lexical scope around an explicitly supplied `Sink` capability.
2. `io::push` explicitly serializes/appends the supplied value.
3. `Sink::drain` statically dispatches the serialized data to the selected sink implementation.
4. `sys::draw` performs the explicit-length operating-system write using an authorized system capability.

**Current implementation:** the lexer recognizes `>>` as a distinct token; the parser permits it only with an explicit `$[io::Sink]` or `$[io::Stdout]` annotation; and semantic analysis rejects non-Sink values bound with `>>` as well as Sink values assigned with `=`. The parser retains `==` as an equality expression operator. The lexer, parser, semantic analyzer, bytecode lowering, VM, and codec recognize the concrete stdout capability path. `io::stdout()` creates a typed Sink capability; `emit $sink { ... }` establishes a lexical scope; and standalone `io::push($string)` calls write exact bytes without adding a newline. The compiler rejects legacy `out`, pushes outside `emit`, non-string pushes, untyped/non-Sink targets, and untyped or non-Sink targets. Functions must receive a Sink as a typed parameter; they cannot acquire stdout themselves or use a global Sink as ambient authority. The VM uses a statically dispatched `Sink::drain` implementation and an explicit-length `sys_draw` boundary. The native C backend currently rejects `emit` until its string ABI carries explicit lengths.

**Remaining boundary:** this first implementation has one built-in stdout capability routed through the VM's configured host writer. User-defined Sink implementations, multiple independently instantiated runtime sinks, a general effect system for every external resource, and a user-callable raw-pointer `sys::draw` intrinsic remain future work. Filesystem access goes through the `fs::Dir` capability (see Filesystem).

## Variables and mutation

```fabric
$count $[number] = 1
$count++
$count--
++$count
--$count
$count += 10
$count *= 2
```

Prefix and postfix increment/decrement are executable operators in both expressions and standalone statements. Mutation is rejected while a variable is borrowed. Output is available only through explicit `emit` blocks and `io::push` calls.

Supported value types are `$[number]`, `$[string]`, `$[bool]`, and the capability types `$[io::Sink]` / `$[io::Stdout]`, `$[ink::FosWindow]`, `$[brew::Frame]`, `$[brew::Texture]`, `$[bridge::Lib]` and `$[fs::Dir]`. `nil` is the empty value. `??` selects a fallback when its left operand is `nil`.

## Operators

- Arithmetic: `+`, `-`, `*`, `/`, `//`, `%`, `**`
- Comparison: `==`, `~`, `!~`, `<`, `>`, `<=`, `>=`
- Assignment: `=` for ordinary values; `>>` exclusively for capability binding
- Boolean: `and`, `or`, `not`
- Fallback: `??`
- Mutation: prefix/postfix `++` and `--`, plus `+=`, `-=`, `*=`, `/=`
- Composition: `++` chains executable parts in the same statement
- Namespace paths: `::` or `--` qualify modules and functions

`//` performs floor division. `**` performs exponentiation. `%` is remainder. `==` and the original `~` are equivalent equality operators. `>>` is not a general assignment or shift operator; it is reserved for explicitly typed capability binding (`io::Sink`, `ink::FosWindow`, `brew::Frame`).

**Operator migration:** ordinary declarations and assignments now use `=` (for example, `$count $[number] = 1`). `==` is exclusively equality comparison (for example, `if $count == 1 :: {`). I/O capabilities require an explicit Sink type annotation and `>>` (for example, `$stdout $[io::Stdout] >> io::stdout()`).

## Control flow and functions

```fabric
$stdout $[io::Sink] >> io::stdout()

def calculate($base, $exponent) :: {
    return $base ** $exponent
}

$result $[number] = calculate(2, 8)
if $result == 256 :: {
    emit $stdout {
        io::push("calculation succeeded\n")
    }
} else :: {
    emit $stdout {
        io::push("calculation failed\n")
    }
}
```

### Counted loops

```fabric
for $i in 0 to 8 :: {
    project_corner($screen, $i)
}

for $t in 10 to 0 step 0 - 2 :: {
    emit $stdout {
        io::push(str::from_number(->value:$t))
    }
}
```

`for $var in START to STOP [step STEP] :: { ... }` counts from `START` up to but not including `STOP` (or down to it, with a negative step). `START`, `STOP` and `STEP` are ordinary expressions and are evaluated once, before the first pass. The default step is `1`. A literal step fixes the direction at compile time, and a literal `0` is `E0114`; a computed step picks its direction at run time, and a computed step of `0` runs no passes rather than hanging. The loop variable is an ordinary variable: it keeps its final value after the loop, and the body may change it, which changes the pass count. `for`, `in`, `to` and `step` are contextual words; they are only special in this exact header shape, so `$for` and `$step` remain legal variable names.

A `for` loop is sugar for a `while`: the parser expands it into an initial assignment, a hidden `$for_stop_N` (and `$for_step_N` when the step is computed) and a `while`, so every later stage, including ownership and the native backend, sees a plain `while`. The hidden names include the position of the loop, so they do not collide with each other; as with every function local, avoid reusing `for_stop_*` or `for_step_*` names yourself.

`examples/cube.f` shows the style these loops are meant for: a cube's eight corners come from the bits of the corner index (`raw::bit_get`), and its twelve edges are exactly the corner pairs whose indexes differ in one bit (`raw::popcount` of `raw::bit_xor`), so no corner or edge is written out by hand.

Blocks use `if`, `else`, `while`, `for`, and `def`, and every header ends with `:: {` and closes with `}`. `else` follows the closing brace on the same line (`} else :: {`, `} else if $cond :: {`). An `if` without an `else` may use a single statement instead of a block: `if $key == "escape" :: eng::stop()`. `while`, `def`, `else` and `emit` always need braces, and `emit $target {` keeps its own form. There is no `end`; writing one is `E0102`.

## Structs, enums, results and closures

```fabric
struct Body :: {
    $pos $[Vec2]
    $mass $[number] = 1
}
enum Shape :: {
    circle($r $[number])
    rect($w $[number], $h $[number])
    dot
}

def area($s $[Shape]) -> $[number] :: {
    match $s :: {
        Shape::circle($r) :: {
            return 3 * $r * $r
        }
        Shape::rect($w, $h) :: {
            return $w * $h
        }
        Shape::dot :: {
            return 0
        }
    }
    return 0 - 1
}

def half($n $[number]) -> $[result] :: {
    if $n % 2 !~ 0 :: {
        return fail("odd")
    }
    return ok($n / 2)
}
def quarter($n $[number]) -> $[result] :: {
    $h = try half($n)
    return half($h)
}
$r = attempt quarter(6)

$offset = 10
$add = def ($n) :: {
    return $n + $offset
}
$twice = def double
$total = $add(5) + $twice(->n:4)
```

- `struct Name :: { $field $[type] = default ... }` declares a record. Construct it with labeled arguments (`Point(->x:3)`), read and write fields with `$p.x`, `$p.pos.x += 1`, and nest structs. Records are values: `$copy = $p` copies. A struct whose fields are all scalar (`$[f32]`, `$[i32]`, ... `$[f64]`) also gets C-layout helpers generated from the same layout engine as the header importer: `Name::sizeof()`, `alignof()`, `offset_f()`, `get_f($block, $base)`, `set_f(...)`, `load` and `store`, so particle tables over a `raw::Block` read like records and still compile natively.
- `enum` variants carry labeled payloads; `Shape::circle(->r:2)` builds one and `Shape::dot()` builds a variant without payload.
- `match` works on enums, on `ok`/`fail`, and on literals with a wildcard. A match that misses a variant is a compile error.
- `result` is the built-in enum `ok($value)` / `fail($message)`. `try expr` unwraps `ok` or returns the `fail` from the enclosing function (in the main program an unhandled failure is a runtime error). `attempt expr` turns a runtime error raised by the call (a missing file, a failed `bridge::call`, an out-of-range access) into `fail(message)` so the program can recover.
- Functions are values: `def name` refers to a function, `def ($x) :: { ... }` is a lambda, and `$f(args)` (positional or labeled) calls either. Annotate parameters with `$[fn]`. Lambdas capture variables by value at creation and cannot capture capabilities (`E0440`). The result of calling through a value has type `any`, and the loan checker does not follow calls made through function values.

## Imports and namespaces

Fabric accepts three introduction styles. They all populate the same compile-time import table:

```fabric
^ Rust-style: import a module item, grouped items, or an alias
use sys::Task
use sys::{Task, Sync}
use math::square as sq

^ C#-style: import a namespace or give a namespace an alias
using System
using IO = System.IO

^ Original Fabric form: retain the documented * put vocabulary
* put Lint, Bind, Crate, Maid
* put Push, upd, ts, wait, @cbin, instruct as inst, reframe as refr, Dart, tell
* put os from sys
* put integrity, Sys from sys
```

A plain Rust-style `use` imports the final path item. A grouped import binds each listed item. `using Namespace` makes unqualified function calls resolve through that namespace; `using Alias = Namespace` and `use path as alias` create namespace aliases. Imported aliases can be used with `::`, for example `IO::open()` or `math::square()`.

`::` has three roles that never overlap. Written with no whitespace on either side, it qualifies namespaces in names and function definitions (`def math::square(...)`). Surrounded by whitespace after a block header, it introduces the body (`if $ready :: {`). Surrounded by whitespace on an ordinary line, it keeps its original role as the statement-chain operator (`check :: action`). `--` is an alternate namespace separator in qualified names (`Sys--Fetch()` normalizes to `Sys::Fetch()`), while remaining the decrement operator for `$variables`. `++` remains prefix/postfix increment and also composes statement parts (`action() ++ nextAction()`). The compiler resolves imported names at compile time. This archive's runtime does not yet load external module files or provide implementations for every documented system symbol; imports establish names and aliases; packages installed by `fpm` are compiled in alongside the entry file.

## Ownership and borrowing

Ownership is checked by the compiler, with runtime checks behind it for things only the scheduler can see.

**Moves.** `move $x` hands a value over and leaves `$x` empty. Reading, borrowing or modifying it afterwards is `E0630` ("use of moved value", or "may have been moved" when only some paths moved it, including a move inside a loop). Assigning a fresh value revives the variable.

```
$a = 1
$b = move $a
$a = 2
```

Capabilities (`io::Sink`, `ink::FosWindow`, `brew::Frame`, `bridge::Lib`, `fs::Dir`, and every handle below except `strand::Mutex`, `strand::Atomic` and `strand::Channel`) are never copied. Binding or returning one from another variable needs `move` (`E0631`), and the functions that end a capability's life take it by value:

```
fs::close(move $dir)
bridge::close(move $lib)
ink::close(->window:move $window)
```

A function parameter borrows for the length of the call. Write `move $d $[fs::Dir]` to take ownership; the caller must then write `move $x` (`E0632` for a mismatch in either direction). A function can only move values it owns: its `move` parameters and its own locals (`E0633`).

**Borrow blocks.** A loan lasts exactly as long as its block, on every exit including `return`:

```
borrow $level {
    $copy = $level + 1
}

borrow $level exclusive {
    $level++
}
```

- `borrow $x { }` is shared. Any number of shared loans may overlap. While one is live `$x` cannot be assigned, incremented or moved (`E0501`, `E0505`).
- `borrow $x exclusive { }` allows the borrowing code itself to write `$x` but cannot overlap any other loan of `$x` (`E0504`).
- A `%task` started inside a loan runs concurrently with it, so the compiler follows the task's calls to see which globals it reads and writes. A shared loan forbids tasks that write the variable; an exclusive loan forbids tasks that read or write it (`E0506`). Synchronous calls that write a shared-borrowed global are rejected the same way.
- Tasks started earlier are checked at runtime: while a block holds an exclusive loan, any other task that touches the variable fails, and while a shared loan is held no task can write it. Loans are released when a frame ends or a runtime error unwinds it.

The older `%task : $x >t, 1` and `%sched : $x <t, 0` borrow syntax still works. A live legacy borrow counts as a shared loan, so it conflicts with `borrow $x exclusive`.

`move` and `borrow` are contextual: they are keywords only when followed by a `$variable`, so `fs::move(...)` is unaffected.

## Filesystem

There is no ambient file access. A program opens a directory handle at the boundary and every `fs::` operation takes that handle first:

```
$dir $[fs::Dir] >> fs::open(->path:"data", ->write:true)
fs::write($dir, "notes/today.txt", "hello")
$text = fs::read($dir, "notes/today.txt")

def load($d $[fs::Dir], $name $[string]) :: {
    return fs::read($d, $name)
}
```

- `fs::open(->path, ->write:false, ->create:false)` returns an `fs::Dir`. Relative paths resolve against the program directory. Handles are read-only unless `->write:true`; `->create:true` makes the directory and needs `->write:true`. It is only allowed in the main program (`E0622`); functions receive the handle as a typed parameter.
- `fs::narrow($dir, ->path, ->write:false)` returns a handle for a subdirectory. It can only remove authority: a read-only handle cannot be narrowed into a writable one.
- `fs::close(move $dir)` consumes the handle; any later use is a compile error (`E0630`).
- Operations: `fs::read`, `fs::write`, `fs::append`, `fs::exists`, `fs::is_file`, `fs::is_dir`, `fs::mkdir`, `fs::list`, `fs::delete`, `fs::copy`, `fs::move`. Each takes `($dir, path[, path])`. `fs::list` returns one name per line, with `/` after directories.
- Paths are relative to the handle. Absolute paths, `..`, and empty paths are rejected, and the deepest existing ancestor of every path is canonicalized, so a symlink that points outside the handle is refused. The handle itself cannot be deleted.
- `fs::Dir` values cannot be stored in bytecode constants, so a `.fbc` file never carries a directory.

## Native libraries (FFI)

Fabric can call C-ABI functions in shared libraries (`.so`, `.dll`, `.dylib`) through `libloading` and `libffi`, behind the default cargo feature `ffi`. Without the feature, `bridge::open` fails at runtime with a clear message.

```fabric
$math $[bridge::Lib] >> bridge::open(->path:"native_math")
$d = bridge::call($math, "distance(f64, f64) -> f64", 3, 4)
bridge::close(move $math)
```

- `bridge::open(->path)` loads a library and returns an `bridge::Lib` capability, bound with `>>` like every other capability. A bare name such as `native_math` is looked up next to the program as `libnative_math.so` / `native_math.dll` / `libnative_math.dylib`, then through the system loader. It is only allowed in the main program (`E0622`); functions receive the capability as a typed parameter.
- `bridge::call($lib, "symbol(type, ...) -> type", args...)` calls one function. The signature is a string in Fabric's own `->` return style; omit the return (or write `-> void`) for no result.
- Types: `i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 bool str ptr`. Numbers are Fabric numbers (f64) converted to the declared C type: integers must be whole and in range, and 64-bit integers must stay within ±2^53. `str` arguments are NUL-terminated copies; a `str` result is copied and never freed, and a null result is a runtime error.
- When the signature is a string literal the compiler checks it and the call: `E0620` malformed signature, `E0621` wrong argument count, `E0305` wrong argument type, and the call takes the declared result type. A non-literal signature is checked at run time instead.
- `ptr` passes a raw address. Give it a `raw::Block` (the block's real address is passed, so C can read and write the memory) or a non-negative whole number (`0` is null). A `ptr` result comes back as a number. Passing a block borrows it; the block stays owned by Fabric and must outlive any pointer C keeps. Structs are passed by value as brace groups, see the next section.
- Variadic C functions: write `...` in the signature where the fixed part ends, `"printf(str, ..., i32, f64) -> i32"` (extra argument types: `i32 u32 i64 u64 f64 str ptr`). libffi's variadic call interface is used, so the promotion rules match C.
- Callbacks: `bridge::callback(->signature:"cmp(ptr, ptr) -> i32", ->function:def compare)` turns a Fabric function or closure into a C function pointer (the number it returns is the address; parameters and result are scalars or `ptr`). `bridge::callback_free(->address)` releases it. The callback runs the VM re-entrantly on the calling thread, so a callback invoked from another C thread is an error, and an error inside a callback is reported when the C call returns. Tested with libc `qsort`.
- `bridge::symbol($lib, ->name)` returns a symbol address (a global variable, or a function pointer to hand to C); `bridge::peek(->address, ->type)` and `bridge::poke(->address, ->type, ->value)` read and write memory at an address, which is how generated bindings reach global variables.
- `bridge::close(move $lib)` unloads the library and consumes the capability; later use is a compile error (`E0630`).

The compiler cannot verify that a signature matches the compiled function. A wrong signature, or native code that crashes or never returns, takes the whole process down; there is no sandbox. Keep native libraries to code you trust.

`.fbc` images store natives by name (format version `FBC\x06`), so adding natives no longer shifts existing ids; an image that names a native the running build lacks is rejected when it is loaded.

Example: `examples/bridge/native_math.rs` and `examples/bridge/call_native.f`. Build the library with `rustc --edition 2024 --crate-type cdylib -O -o examples/bridge/libnative_math.so examples/bridge/native_math.rs` (use `.dll` or `.dylib` on Windows or macOS), then `fabric run examples/bridge/call_native.f --headless`. Avoid exporting names that libm also defines, such as `hypot`: the library then calls itself.

## Standard modules

These modules are part of the runtime. Calls use labeled arguments (`->name:value`). The "handle" types below are move-only capabilities bound with `>>` and ended with their `free`/`close` function written as `move $x`; `strand::Mutex`, `strand::Atomic` and `strand::Channel` are shared synchronization handles that copy freely and are bound with `=`.

Authority: `calc`, `str`, `json`, `path` and `raw` are pure computation. `host`, `console`, `clock`, `wire` and `strand` are ambient authority (they reach the process, the terminal, the clock, the network and OS threads) and are not capability-gated. File access stays behind `fs::Dir`. `bridge` has no sandbox.

### `raw`: memory and bits

```fabric
$b $[raw::Block] >> raw::alloc(->bytes:64, ->align:16)
raw::store(->block:$b, ->offset:0, ->type:"u32", ->value:305419896, ->endian:"big")
$low = raw::load(->block:$b, ->offset:3, ->type:"u8")
raw::free(move $b)
```

- Blocks are managed: there is no arbitrary dereference. Every access is bounds-checked, and a freed block is unusable. `raw::alloc(->bytes, ->align:8, ->zeroed:true)` allows up to 1 GiB and alignment up to 4096 (a power of two). `->zeroed:false` fills the block with `0xA5` so reads of uninitialised memory are visible.
- `raw::load`/`raw::store` take `->type` (`u8 i8 u16 i16 u32 i32 u64 i64 f32 f64`) and `->endian` (`little`, `big`, `native`). Stores reject values that do not fit the type. `raw::fill`, `raw::copy` (overlap-safe), `raw::load_text`, `raw::store_text`, `raw::size`, `raw::address` (the real address, for `bridge`).
- Arenas: `raw::arena(->bytes)`, `raw::arena_alloc(->arena, ->bytes, ->align)`, `raw::arena_used`, `raw::arena_reset` (zeroes the arena and invalidates every block taken from it; using one is a runtime error) and `raw::arena_free(move $a)`.
- Bit operations work at an exact `->width` of 8, 16, 32 or 64 (default 32): `bit_and bit_or bit_xor bit_not shift_left shift_right` (`->arithmetic:true` for a signed shift) `rotate_left rotate_right popcount leading_zeros trailing_zeros byte_swap wrap` (`->signed`) `bit_get bit_set`. Negative inputs are read as two's complement in that width; a value that does not fit is an error, and `raw::wrap` truncates on purpose.
- Fabric numbers are f64, so integers are exact only up to ±2^53. A 64-bit load or result beyond that is an error rather than a rounded value.

### `host`, `console`, `clock`

- `host::arg_count()`, `host::arg(->index)` (nil past the end), `host::program()`: program arguments come after `--` (`fabric run app.f -- a b`).
- `host::env(->name)` (nil when unset), `host::env_set`, `host::env_remove`, `host::env_names()`: the environment is a per-program overlay; changes never touch the real process environment.
- `host::exit(->code)` ends the program with that exit code. It is an error inside a `strand` thread.
- `host::os() arch() family() pointer_width() endian() cpu_count() pid() cwd()`.
- `console::read_line()` (nil at end of input), `console::read_all()`, `console::write(->text, ->stream:"stdout")` (stdout goes through the program's output; `"stderr"` is also accepted), `console::is_terminal(->stream)`. Explicit `emit` output through a `Sink` is unchanged.
- `clock::monotonic_ns()`, `clock::wall_ms()`, `clock::sleep(->milliseconds)`, `clock::elapsed_ms(->since_ns)`, `clock::delta_seconds(->previous_ns)` for `dt` loops, `clock::deadline(->milliseconds)` and `clock::expired(->deadline_ns)`.

### `calc`, `str`, `json`, `path`

- `calc`: `pi tau e infinity nan`, trig and hyperbolic functions, `sqrt cbrt pow exp ln log log2 log10 floor ceil round trunc fract abs sign min max clamp lerp inverse_lerp smoothstep hypot radians degrees is_nan`. `clamp` rejects `low > high`.
- `calc::rng(->seed)` is a deterministic generator (splitmix64): `rng_float`, `rng_int(->low, ->high)` (inclusive), `rng_bool(->chance)`, `rng_free(move $r)`. The same seed always gives the same sequence.
- `str` is UTF-8 aware: `length_bytes length_chars slice` (`->start`, `->stop`, in characters) `find contains starts_with ends_with replace upper lower trim trim_start trim_end repeat reverse char_at byte_at point point_width codepoint from_codepoint compare from_number to_number hex split join`. `str::format("{} {1} {:.2} {:x} {:>8} {:*^9} {:05}", args...)` supports positions, precision, `x X b o`, width, fill and alignment, and `{{`/`}}`.
- `json` works on text: `valid`, `has(->text, ->path)`, `get` (paths like `a.b[0].c`; objects and arrays come back as JSON text, `null` as nil, a missing path is an error), `length`, `keys`, `quote`, `minify`, `pretty`.
- `path` works on `/`-separated strings: `join parent file_name stem extension with_extension normalize is_absolute components`.

### Containers

`list::List`, `map::Map` (string keys, kept sorted), `set::Set` and `queue::Queue` (a double-ended queue) are move-only handles with `new`, `free`, `length`, `clear` and their own operations (`list::push pop get set insert remove contains index_of reverse sort slice extend`, `map::set get has remove keys`, `set::add has remove values`, `queue::push_back push_front pop_front pop_back peek_front peek_back`). They hold numbers, strings, bools and nil only; storing a handle is a runtime error. Out-of-range indexes are errors, and empty `pop`/`peek` return nil.

### Files and directories

Beyond the `fs::` operations above, `fs::walk($dir, "path")` lists every descendant as a sorted, `/`-separated relative path (directories end in `/`, symlinks are not followed), `fs::size` and `fs::modified` (seconds since the epoch) report metadata, and `fs::open_stream($dir, "path", ->mode:"read")` returns an `fs::Stream` (`read`, `write`, `append`, `readwrite`). Streams are buffered: `stream::read_line`, `read_text(->max_bytes)`, `read_block`, `write_text`, `write_block`, `flush`, `seek(->position, ->from:"start"|"current"|"end")` (`end` counts back from the end), `position` and `stream::close(move $s)`. Opening for writing needs a writable directory, and every path passes the same sandbox checks as the rest of `fs`.

### `wire`: networking

`wire::resolve`/`resolve_all` (DNS), `wire::tcp_connect(->host, ->port, ->timeout_ms)`, `tcp_listen`, `accept`, `udp_bind`, `local_port` (bind to port `0` to get a free one), `send`, `recv(->max_bytes, ->timeout_ms)`, `send_block`/`recv_block` (move bytes straight to and from a `raw::Block`), `udp_send_to`, `udp_recv`, `last_sender`, `wait_readable`, `wire::close(move $s)`. A timeout of `-1` waits forever. A receive that times out is an error; end of a TCP stream returns an empty string.

### `strand`: threads, mutexes, atomics, channels

```fabric
def work($hits $[strand::Atomic], $times $[number]) :: {
    $i = 0
    while $i < $times :: {
        strand::atomic_add(->atomic:$hits, ->delta:1)
        $i++
    }
}

$hits $[strand::Atomic] = strand::atomic_new(->initial:0)
$t $[strand::Thread] >> strand::spawn("work", $hits, 1000)
strand::join(move $t)
```

- `strand::spawn("function", args...)` runs a function on a new OS thread in its own machine. Nothing is shared: only numbers, strings, bools, nil and the three synchronization handles can be passed (`E0305` otherwise). `strand::join(move $t)` waits and returns the function's result, or raises its error. A thread that yields (a `%task` style function) runs its scheduler to completion and `join` returns nil. `strand::is_finished`, `strand::current_id()`, `strand::yield_now()`.
- `strand::mutex_new(->initial)` holds one value: `lock`, `try_lock`, `unlock`, `mutex_get`, `mutex_set`. Reading or writing needs the lock, only the owning thread can unlock, and locking twice from one thread is an error rather than a deadlock.
- `strand::atomic_new(->initial)` is a 64-bit integer cell: `atomic_load store add sub and or xor swap compare_swap fence` with `->order` of `relaxed acquire release acqrel seqcst`. Invalid orderings (an `acquire` store, a `release` load) are rejected, as are non-whole values and values beyond ±2^53. `add`, `sub`, `and`, `or`, `xor` and `swap` return the previous value.
- `strand::channel(->capacity)` (0 is unbounded; a bounded channel blocks senders when full): `send` (returns false once closed; nil cannot be sent), `recv(->timeout_ms)` (nil when closed and drained or on timeout), `close`, `pending`, `is_closed`.

All handle tables are per program except the `strand` registry, which is process-wide so threads can share synchronization handles.

### C header importer (`fabric bind`)

`fabric bind` reads a C header and writes a Fabric module that calls the library through `bridge::call`, so you do not write signatures by hand. It is a preprocessor and declaration parser written in Rust inside Fabric (`src/cheader/`), not `bindgen` (needs libclang and emits Rust) or `tree-sitter-c` (parses but does not preprocess). It runs when you bind, not at build time of Fabric.

```text
fabric bind HEADER [-I DIR] [-isystem DIR] [-D NAME[=VALUE]] [--name NAME] [--library LIB] [-o FILE] [-v]
```

- `-I DIR` adds an include directory whose declarations are exported. `-isystem DIR` adds one that is parsed for types but whose declarations are not exported. System headers are only read when you pass such a directory.
- The preprocessor handles `#define` (object and function-like, `#`, `##`), `#if`/`#ifdef`/`#elif`, `#include`, `#pragma once`/`pack`, `#error`, `defined`, and predefines the host OS and architecture macros plus `FABRIC_BIND`.
- Output is a module named after `--name` (default: the header file name). It defines `NAME::library()` (the library path, from `--library` or the header name), constants and enum members as zero-argument functions (`NAME::MODE_ON()`; a macro is exported only if it evaluates to a constant), and for every struct `Rec_sizeof()`, `Rec_alignof()`, `Rec_field()` (the byte offset), `Rec_get_field($block, $base[, $index])` and `Rec_set_field(...)`. Nested structs flatten to `path_x`; array indexes are range checked. Offsets and sizes come from a C layout engine (alignment, padding, `pack`, bitfield packing), so they index a `raw::Block` the C library reads and writes directly.
- Each function becomes `NAME::f($lib $[bridge::Lib], ...)` with the C parameter names as labels, so you call `sample::add($lib, ->a:1, ->b:2)`. `const char *` is a Fabric string, other pointers are untyped (a `raw::Block` or a number), enums and integers are numbers. A struct parameter is a `raw::Block` holding the struct; a struct result is written into an extra `$result $[raw::Block]` you pass.
- Variadic functions get wrappers `NAME::printf_v0` to `_v4` that take the fixed arguments plus, for each extra argument, a type label and a value (`say_v2($lib, $out, "%d-%s", "i32", 5, "str", "x")`; types `i32 u32 i64 u64 f64 str ptr`). Global variables get `address_NAME`, `get_NAME` and (when not `const` or a string) `set_NAME`. Bit-fields get `S_get_f` / `S_set_f` accessors that mask, shift and sign-extend inside the storage unit (units up to 32 bits). A function-pointer parameter takes the address returned by `bridge::callback`.
- Declarations Fabric cannot express are still skipped and listed as notes (`-v` shows them in full): `va_list`, unions by value, structs with bitfields by value, `long double`, 64-bit bit-fields.

Projects can bind in the manifest, and `fabric run`/`check`/`build` regenerate the module before compiling:

```toml
[bindings]
sdl = { header = "vendor/SDL3/SDL.h", include = ["vendor"], define = ["SDL_MAIN_HANDLED"], library = "SDL3" }
```

Struct-by-value calls use `{f32,f32}` brace groups of scalars in a `bridge::call` signature (for example `scale({f32,f32}, f32) -> {f32,f32}`; a struct result takes the out block as its first argument). libffi classifies them for the platform ABI (SysV and Win64), so the importer targets the same `bridge::call` path as hand-written bindings; it does not emit Cranelift calling-convention code. Struct-by-value is tested on x86-64 SysV only. Pointers a library returns are opaque numeric addresses, and 64-bit integers are exact only to 2^53. Checked against real zlib and sqlite3 (both called through generated bindings) and by parsing `sqlite3.h`, `png.h` and `bzlib.h`.

### `rand`, `trace`, `rack`, `atlas`, `track`, `cast`

- **`rand`**: seedable generators (`rand::seed(->seed, ->algo:"xoshiro"|"pcg")`, `fork` for independent streams), `float`, `bits`, `int`, `range`, `bool`, `normal`, `exponential`, `uuid` (version 4), `shuffle`, weighted `pick`, bulk `fill` into a block, and noise: `perlin2`, `perlin3`, `simplex2`, `fbm2`, `noise_fill`. The same seed gives the same numbers on every platform.
- **`trace`**: `enter`/`leave` spans nested into a call tree, `count` counters, per-span `budget` with `exceeded`, `frame` markers (`frame_micros`, `worst_micros`, `micros(->name)` for the last frame), memory watermarks (`memory`, `peak`, `allocations`, `allocated`), `report` and `flame` (folded stacks) text, and `clock("manual")` with `advance` for deterministic tests. The built-in counters `draw_calls` (every `brew` drawing call) and `presents` are kept for you, and each `ink::present` marks a frame unless the program calls `trace::frame` itself. `fabric run --profile` fills the same tables from every function call.
- **`rack`**: structure-of-arrays tables. `rack::table(->columns:"x:f32, vx:f32, hp:i32", ->capacity)` (types `u8 i8 u16 i16 u32 i32 u64 i64 f32 f64 f32x4 i32x4`) with generational entity ids, dense storage with swap-removal (`spawn`, `despawn`, `alive`, `row`, `entity`), per-entity `get`/`set`, bulk `fill`, `scale`, `combine(->target, ->source, ->op, ->scale)`, `sum`, `min`, `max`, `dot`, `sort`, and `column(->name)` which returns the column as a `raw::Block` for SIMD and compiled loops.
- **`atlas`**: binary serialization buffers (`put`/`get` of every scalar type in either endianness, text, blocks, `align`, `seek`), CRC-32, packet framing (`frame_begin`/`frame_end`/`frame_ready`/`frame_take`), and asset archives (`pack`, `add`, `finish`, `open`, `find`, `view` for a zero-copy block view, `extract`, `verify`).
- **`track`**: PCM sounds (`tone`, `decode_wav`, `sound_from_block`), a software mixer with voices, volume, pan, pitch, master volume and 3D listener/`spatial` attenuation (`mix` renders frames into a block, `wav` encodes them), and outputs: `track::output(->backend:"null")` counts frames for tests, and on Linux with the `ffi` feature the default backend loads `libasound` at run time; the optional `->device` label (default `"default"`) names the PCM device. The ALSA path is tested through the real `libasound` against a file-backed PCM (the submitted samples arrive byte for byte), but never against actual sound hardware.
- **`cast`**: a data-parallel device with plates (buffers), `upload`/`download`, `fill`, `map`, `zip`, `saxpy`, `reduce`, `matmul` and `blur`, executed on a CPU thread pool by default, or on a GPU with `->backend:"gpu"` (cargo feature `gpu`, on by default, built on `wgpu` over Vulkan, Metal or DX12; WGSL compute kernels, with `reduce` as a multi-pass tree). `"auto"` means the CPU. Without an adapter the request fails with "no GPU adapter", and a build without the feature fails with "no GPU support". `cast::backend(->device)` reports `"cpu: N threads"` or `"gpu: <adapter name>"`. A plate belongs to the device that made it, and `download` copies back to the host; mixing devices is an error. GPU results match the CPU backend within 1e-3 relative (float order differs). It was verified on the llvmpipe software Vulkan driver only, not on a physical GPU.

## SIMD vectors

`f32x4`, `i32x4` and `f32x8` are value types (annotate with `$[f32x4]`). Build them with `simd::f32x4(->x, ->y, ->z, ->w)`, `simd::i32x4(...)`, `simd::splat_f32x4(->value)`, `simd::f32x8(->low, ->high)`. `+ - * /` work lane-wise on two vectors of the same type, or on a vector and a number (which is broadcast); `i32x4` has no `/` and wraps on overflow; unary `-` negates. Everything else is a function in `simd`:

```text
lane with_lane sum dot min max abs sqrt            lt le gt ge eq (masks are i32x4, -1 or 0)
select(->mask, ->yes, ->no)  shuffle(->vector, ->mask)  to_f32x4 to_i32x4
band bor bxor shl shr  low high  load_f32x4 load_i32x4 load_f32x8 store(->block, ->offset, ->vector)
```

`shuffle` takes a mask of four 2-bit lane selectors, lane 0 in the low bits, so `27` reverses and `85` broadcasts lane 1. `sum` and `dot` add as `((l0 + l1) + (l2 + l3))` in f32 and return a number, in the VM and in compiled code alike. `load`/`store` take a byte offset and need no alignment. Vectors are values, not borrowed handles, and cannot be stored in containers or in `.fbc` constants.

In `--native` mode a function with f32x4/i32x4 parameters, results and locals compiles to Cranelift's `F32X4`/`I32X4` types: arithmetic is `fadd`/`fmul`/..., comparisons are vector `fcmp`/`icmp`, `select` is `bitselect`, `shuffle` is a byte shuffle, `min`/`max`/`abs`/`sqrt` are the vector instructions. Results are bit-for-bit those of the VM (tested). Limits to know:

- Cranelift vectors are 128 bits, so compiled `f32x8` is a pair of `f32x4` halves (`+ - * /`, `low`, `high`, `sum`, `min`, `max`, `abs`, `load_f32x8`, `store`); comparisons, `select`, `shuffle`, negation and `==` on an `f32x8` are not compiled, and an `f32x8` cannot be a compiled parameter or result.
- Lane indexes, shuffle masks and shift counts must be literals, and `i32x4` constructors and `with_lane` on `i32x4` need whole-number literals (the VM checks these at run time, compiled code cannot). Otherwise the function falls back to the VM, and `fabric native` says why.
- Compiled functions load and store vectors directly from a `raw::Block` (bounds checked, no alignment needed), so SIMD pays off in loops over blocks as well as in register math.
- On the VM a vector operation allocates one small `Rc`, so the VM is not faster than scalar code; only compiled code is. Measured on release x86-64, 20,000,000 iterations of 8 independent chains of four lanes: scalar f64 code 270 ms, f32x4 code 39 ms (6.8x; the scalar version has 32 live values and spills past 16 vector registers). A single dependent chain is latency bound and gains only about 13% (47 ms to 41 ms).
- Compiled `calc::sqrt`, `abs`, `floor` and `ceil` on numbers are supported as well, so scalar helpers around vectors compile.

`packages/linear` (0.2.0) adds `axpy_f32`, `scale_f32`, `sum_f32` and `dot_f32`, SIMD kernels over f32 blocks and `rack` columns, and `vec3_random_unit` (uses `rand`). It also has an f32x4 layer next to the f64 block API: `f4`, `f3`, `f4_splat`, `f4_x/y/z/w`, `f4_dot`, `f3_dot`, `f3_cross`, `f3_length`, `f4_length`, `f3_normalize`, `f4_lerp`, `m4_mul_vec(c0, c1, c2, c3, v)` (a column-major matrix held as four vectors, compiled when called from compiled code), and block forms over 64-byte f32 matrices: `m4f_identity`, `m4f_load`, `m4f_store`, `m4f_mul` (`$out` may alias either input) and `m4f_mul_vec`.

## Example: embers

`examples/embers` is a small game that uses most of the system together: an `ink` window and `brew` drawing, a `rack` table of embers whose columns are updated by the compiled `linear::axpy_f32` kernel, `rand` for spawns and noise (a `strand` worker computes the wind from `rand::fbm2` while the window opens), `track` for a stereo blip on every catch, and `trace` spans, budgets and counters. It installs `linear` from the bundled registry. Run `fabric run --headless examples/embers` (or `fabric run examples/embers play` and use the arrow keys). The headless run is deterministic, prints the same summary on the VM and with `--native`, and is checked by `tests/examples.rs`, which also bundles it into one executable.

## Linear algebra package

Vectors and matrices are a package, not core. `packages/linear` provides `Vec2`, `Vec3` and column-major `Mat4` over `raw::Block` memory holding f64 values (16, 24 and 128 bytes; `linear::vec2_bytes()` and friends return the sizes). Functions write into an `$out` block you allocate and take other blocks by borrow, so nothing allocates behind your back and `$out` may alias an input. It has `vec3_set add sub scale dot cross length normalize lerp distance`, the Vec2 equivalents, and `mat4_identity zero copy get set mul transpose translation scaling rotation_x rotation_y rotation_z perspective determinant cofactor inverse transform_point`. `mat4_inverse` returns `false` for a singular matrix.

Locals inside the package are named `$lin_*`, because a function that assigns to a name a global already has changes that global; avoid `lin_` names in your own globals. See `examples/vectors` (install with `fpm install`, then `fpm run` and `fpm test`).

## Text rendering

`brew` has no text function on purpose. Text is two pieces of data and a loop you write: a texture holding the glyph images, and a `raw::Block` holding one row of metrics per character. `brew` only knows how to draw filled rectangles and textured sub-rectangles, so spacing, kerning, tracking, wave and shake effects, per-character color, clipping, typewriter cutoffs and wrapping are ordinary Fabric code.

**Textures.** `brew::texture(->block, ->width, ->height, ->offset:0)` copies `width * height * 4` bytes of RGBA8 (byte order r, g, b, a) out of a `raw::Block` into a `brew::Texture`, a move-only capability bound with `>>` and ended with `brew::texture_free(move $t)`. Later changes to the block do not affect the texture. Sizes are 1 to 16384 pixels per side. `brew::texture_width` and `brew::texture_height` report the size.

**Stamping.** Inside `emit $frame { }`:

```
brew::stamp($atlas,
    ->src_x:$u, ->src_y:$v, ->src_w:$w, ->src_h:$h,
    ->dst_x:$px, ->dst_y:$py, ->dst_w:$w, ->dst_h:$h,
    ->color:0xFFFFFF, ->alpha:255)
```

The source rectangle must lie inside the texture and the destination is clipped to the frame. Destination sizes different from the source scale with nearest-neighbor sampling. `->color` multiplies every channel of the texel (so white leaves it alone) and `->alpha` multiplies its alpha before blending over what is already in the frame. All coordinates and sizes must be whole numbers within 1e6, and sizes must not be negative; use `calc::round` on fractional pen positions. Zero-sized rectangles draw nothing.

**Strings.** Walking text needs no allocation: `str::length_bytes(->text)`, `str::byte_at(->text, ->index)` (0 to 255), `str::point(->text, ->offset)` (the Unicode scalar starting at a byte offset) and `str::point_width(->text, ->offset)` (its width in bytes, 1 to 4). The last two are errors when the offset is not the start of a character.

**Glyph table.** A font is 256 rows of 64 bytes, indexed `code * 64`, each row eight little-endian f64 values: `u v w h x_offset y_offset advance present`. `present` is 1 when the atlas holds an image for that code. Row 0 is a header instead: `u` and `v` are the atlas width and height, `w` is the line height, `h` is the ascent and `present` holds the glyph count. Codes above 255 are not in the table; the `glyphs` package falls back to `?`.

```
$off = str::byte_at(->text:$s, ->index:$i) * 64
$u   = raw::load(->block:$table, ->offset:$off,      ->type:"f64")
$adv = raw::load(->block:$table, ->offset:$off + 48, ->type:"f64")
```

**Making fonts.** `tools/make_font.py` (Pillow) rasterizes a TrueType font into the two files: `python3 tools/make_font.py FONT.ttf SIZE NAME OUT_DIR` (it writes `NAME.atlas` and `NAME.glyphs`; the atlas is 256 pixels wide and grows in height to a power of two, and its size is stored in the table header). The shipped `assets/font/dejavu-sans-16.atlas` (256x256 RGBA8, white glyphs with coverage in alpha) and `.glyphs` cover ASCII and Latin-1 and are under the Bitstream Vera license (`assets/font/LICENSE-DejaVu.txt`). Advances are stored fractional (the `glyphs` package rounds them); glyph rectangles and offsets are whole pixels. Because the table is plain bytes, any other tool can produce it, or a `bridge` library can fill a block.

**The `glyphs` package.** `packages/glyphs` is one way to write the loops: `read_into` (file to block), `metric advance lookup line_height ascent atlas_width atlas_height`, `measure`, `print`, `print_wave`, `print_wrapped` (word wrap, returns the line count). Locals are named `$gl_*`. `examples/text` shows it, plus a hand-written per-character-color loop (`rainbow` in `src/main.f`); `fpm install`, then `fabric run . --headless` and `fabric test --headless .`.

Limits: Latin-1 only; no kerning pairs in the shipped table (add them in your loop); no flipping or rotation in `stamp`; scaling is nearest-neighbor; there is no TTF rasterizer in the runtime.

## Developer tools

- `fabric fmt [--check] [--stdout] [PATH...]` reindents by block depth (4 spaces), indents bracket continuations, normalises comma spacing and blank lines, and trims trailing space. It is idempotent, never changes a token, and does not touch operator spacing; tests format every `.f` file in the repository and compile the result to identical bytecode.
- `fabric doc [PATH...] [-o FILE]` writes Markdown from the `^` comment lines directly above a `def`, `struct` or `enum`, with each signature.
- `fabric lsp` is a JSON-RPC language server on stdio: diagnostics on open, change and save (project-aware, so imports and packages resolve), go-to-definition for functions, structs, enums, variants and `$variables` (a variable resolves to its first occurrence in the enclosing function), hover with native signatures and your own signatures and docs, completion (keywords, natives, your declarations, `$variables`), document symbols and formatting. Point any editor's generic LSP client at the command `fabric lsp` for `.f` files.
- Runtime errors show a stack trace with the source line of every frame, including frames inside `--native` compiled code.
- `fabric debug [FILE|.fbc] [--break [FILE:]LINE]...` runs the program on the VM under a line debugger that reads commands from standard input and starts stopped on the first line. Commands: `step`/`s` (run to the next line, entering calls), `next`/`n` (next line in this function), `finish`/`f` (until this function returns), `continue`/`c`, `break [FILE:]LINE` (no argument: the current line), `delete [LINE]`, `breaks`, `list`, `bt`, `locals`, `globals`, `print $name`, `help` and `quit`; an empty line repeats the previous command. At the end of the input the program runs to completion. It works on source files and on `.fbc` images that carry their sources, and it stops at every line event in every task, so it also steps through functions started with `%task`. `--native` is ignored while debugging.
- `fabric run --profile [--flame FILE]` wraps every function call in a `trace` span and prints a per-function report (calls, total and own microseconds, allocated bytes) plus frame statistics and counters; `--flame` writes folded stacks for flamegraph tools. It runs on the VM.

## Shipping a program

`fabric bundle [FILE|PROJECT] [-o OUT] [--native] [--headless] [--no-sources]` copies the running `fabric` binary and appends the compiled program (a verified `.fbc` image plus flags and a trailer). The result is one executable that needs no Fabric installation: at startup `fabric` looks for the trailer and runs the embedded program, passing every command-line argument to it (`host::arg`). Bundling a bundle replaces the program instead of stacking it. A bundle has the same feature set as the binary that made it (window, ffi, jit); `--headless` or the environment variable `FABRIC_HEADLESS` runs without a window. Bundles are per platform, so build on each target. Packages are compiled in, but native libraries opened with `bridge::open` are not and must ship beside the executable.

## Native backend (Cranelift)

Fabric is a hybrid: the bytecode VM stays the primary tier, and `fabric run --native` additionally compiles eligible functions to machine code with Cranelift (default cargo feature `jit`). The backend reads the verified bytecode, so there is no second front end to keep in sync.

```
fabric run --native FILE      compile eligible functions, run everything else on the VM
fabric run --native-report F  also print, per function, "compiled" or why it stays on the VM
fabric native FILE            list which functions compile and why the others do not
```

A function is compiled when every parameter and the result are declared `$[number]`, `$[bool]`, `$[f32x4]`, `$[i32x4]`, `$[f32x8]`, `$[raw::Block]` (parameters only) or nothing, it does not yield, and its body sticks to what the backend supports:

- locals, number/bool constants, arithmetic, comparisons, `and`/`or`/`not`, `if`/`while`/`for`, `++`/`--`, compound assignment, `return`, and calls to other compiled functions (recursion included); every local keeps one type and is assigned before it is read
- `raw::size`, `raw::load` and `raw::store` with a literal type (`u8 i8 u16 i16 u32 i32 u64 i64 f32 f64`) and a literal byte order (`little`, `big`, `native`), bounds, whole-number and range checks included; `u64`/`i64` loads fault with the VM's "does not fit a Fabric number exactly" error beyond 2^53
- reads and writes of global numbers and bools, for globals whose type the program fixes with a `$[number]`/`$[bool]` declaration or by assigning number or bool literals (a global that also receives other types stays on the VM); the compiled call works on a copy of the globals it touches and writes it back afterwards, even when it faults, and it falls back to the VM for that call if a global is missing, moved, borrowed or of another type at that moment
- `f32x8` parameters and results, passed by pointer to a 32-byte slot, so wide helpers can call each other
- `simd::load_f32x4`, `load_i32x4`, `load_f32x8`, `store` and every SIMD operation listed under "SIMD vectors"
- `calc::` constants and functions (`sqrt sin cos tan asin acos atan atan2 sinh cosh tanh exp ln log2 log10 pow round floor ceil trunc abs sign min max clamp lerp ...`; transcendental functions call libm)
- `struct` helper functions generated for scalar structs (`S::get_x($block, $base)`), so particle-style loops over a block compile as is

Faults keep the VM's exact messages and runtime-error text (division by zero, out-of-range offsets, `raw::store` range errors, recursion), and the error reports the full call chain with the source line of each compiled frame. `--max-steps` and `--profile` turn native calls off.

Compiled through handles: strings, records, enums and `match`, `try` and `attempt`, closures (when every function a closure can name is itself compiled), globals of any type, containers and every other pure or filesystem native. Compiled code keeps these values as slots in a per-call heap and calls runtime helpers that reuse the VM's own code, so results and error messages are identical. Still on the VM: `yield` and tasks, `emit`, capability and borrow operations, FFI and window natives, `raw::` calls that cannot be typed (they could free a block that compiled code still points into), and a declared vector result or variable that receives an untyped value. A function that returns a value without declaring its type is compiled as returning an arbitrary value. Assigning a name that is also a script-level global writes the global, so give function locals distinct names. `f32x8` is compiled as two `f32x4` halves held in a 32-byte stack slot.

Measured on a release build (Linux x86-64): `fib(30)` 0.78 s on the VM and 0.01 s compiled; Collatz counts for 1 to 20,000 0.61 s and 0.06 s; a particle update of 20,000 structs in a block over 50 frames, written with the generated struct helpers, 4.88 s on the VM and 0.045 s compiled (about 108x, identical output). The `linear::axpy_f32`, `scale_f32`, `sum_f32` and `dot_f32` kernels compile to 4-wide SIMD loops over `rack` columns. Programs that mostly draw, print or manage tasks gain nothing, which is why the VM stays.

Without the `jit` feature `--native` reports that the build has no native backend. Compiled code runs in-process with no sandbox beyond the checks above.

## Freestanding target (kernels and bare metal)

`fabric build --freestanding FILE` compiles a program ahead of time to an x86-64 ELF with no host OS, no VM, no heap and no hosted startup code, using the same Cranelift back end as `--native`. Fabric links the result itself: no `ld`, `objcopy`, assembler or C compiler is needed unless you pass your own `.S`/`.asm` files. `fabric qemu FILE` builds and boots a kernel in QEMU, prints its serial output and returns the exit code the kernel wrote to port 0xf4.

```
fabric build --freestanding kernel.f --boot multiboot -o kernel.elf
fabric qemu kernel.f --timeout 30
```

Flags: `--boot multiboot|none` (a Multiboot v1 header plus a 32-to-64-bit long-mode stub that identity-maps 4 GiB, or nothing so Limine or your own stub enters `@entry`), `--no-entry`, `--base ADDR` (default 0x100000), `--asm FILE` (extra `.o`, `.S`/`.s` or `.asm` objects), `--linker builtin|system` (builtin is the default; `system` runs `ld.lld`/`ld` and `objcopy`, and is what `--linker-script FILE` needs), `--emit elf|bin|obj|clif` (`bin` is a flat binary loaded at `--base`, `obj` writes the object plus `.rt.o`, `.boot.o` and `.ld`, `clif` dumps the Cranelift IR of every function), `--max-depth N` (recursion limit, default 256), `--max-frame BYTES` (error E0644 when a function reserves more stack). Builds are reproducible: the same source gives byte-identical images and IR text. A `<out>.map` file lists the function index, symbol and stack frame of every function. With `--boot multiboot`, `-o` is the ELF32 container QEMU's `-kernel` accepts and `<out>.elf64` is the ELF64 copy with symbols.

Attributes (on the line before `def`):

- `@entry` (optionally `@entry("name")`, default `_start`), `@export("symbol")` (a C-ABI symbol; `number` is `f64`, `bool` is `i8`), `@section(".text.boot")` (output section, placed before `.text`), `@extern("symbol")` (implemented in assembly or C; the body is ignored).
- `@interrupt("N")`: handler for vector N, called with `($vector, $error, $frame)`; `$frame` is the address of the saved registers (r15..rax at offsets 0 to 119, vector 120, error 128, rip 136, cs 144, rflags 152, rsp 160, ss 168). The trampoline saves every general register and the SSE state and returns with `iretq`. `asm::isr_stub(->vector:N)` gives the address for an IDT gate. Cranelift never uses the red zone, so handlers need no special stack rules.
- `@panic_handler`: receives `($code, $function, $pc)` when compiled code faults (division by zero 1, recursion 2, access 3, range 4, plain 5, exact 6, message 7). Without one the runtime halts. Nothing unwinds.
- `@init`: runs before `@entry`, in source order, through a table in `.init_array` (`fabric_run_init` walks `__init_array_start..__init_array_end`; call it yourself with `--boot none`).
- `@indirect`: a call to the declared function jumps through the address passed as its first parameter; the body is ignored.
- `@abi("ptr,i32->i32")` on `@extern`, `@export` or `@indirect` gives the C types of the parameters and result (`ptr`, `i32`, `u64` and so on) where they are not `f64`.
- `@naked`: the body is only `asm::text(->source:"...")` calls, joined line by line and assembled into the function with no prologue. It needs `@entry` or `@export`. Call it from Fabric through an `@extern` declaration of its symbol.
- `@unsafe`: required on any function that uses `asm::` or `raw::map` (error E0642), so the places that touch hardware are easy to audit. Calling an `@unsafe` function needs no mark.
- On a `struct` of scalar fields: `@packed` (no padding), `@align(N)` and `@size(N)` (the build fails with E0643 when the layout is not exactly N bytes). `Name::sizeof()`, `alignof()` and `offset_field()` give the layout for descriptors such as GDT/IDT entries or virtio rings.

Memory and hardware primitives:

- `raw::volatile_load` / `raw::volatile_store` take the arguments of `raw::load`/`raw::store` and are never merged, reordered or removed. `raw::map(->address, ->length)` makes a block over a fixed address (bind with `>>`). `raw::static(->text:"...")` makes a read-only block from a literal. `raw::fill` and `raw::copy` compile to `memset`/`memmove`. `raw::blend32(->block, ->offset, ->count, ->color, ->alpha)` blends one 0xRRGGBB colour over `count` 32-bit pixels, and `raw::mask32(->block, ->offset, ->mask, ->mask_offset, ->count, ->color)` does the same with one alpha byte per pixel. Both compile to integer loops and leave written pixels opaque.
- Atomics, usable on the VM, native code and bare metal: `raw::atomic_load`, `atomic_store`, `atomic_add`, `atomic_sub`, `atomic_and`, `atomic_or`, `atomic_xor`, `atomic_exchange`, `atomic_cas(->expected, ->desired)` (returns the old value) with `->type` (`u8`..`i64`) and `->order` (`relaxed`, `acquire`, `release`, `acq_rel`, `seq_cst`, default `seq_cst`). The address must be aligned to the type's size. `raw::fence(->order)` and `raw::compiler_fence()` are barriers; compiled code uses a full fence for both, and each atomic access is sequentially consistent whatever order you name (on x86 the weaker orders cost the same).
- `asm::` intrinsics: `cli sti hlt pause int3 fence sfence lfence`, `inb inw inl outb outw outl`, `read_cr0 read_cr2 read_cr3 read_cr4 write_cr0 write_cr3 write_cr4`, `invlpg lgdt lidt ltr`, `rdmsr wrmsr rdtsc`, `read_rsp read_rflags`, `cpuid_eax cpuid_ebx cpuid_ecx cpuid_edx`, `read_fs_base read_gs_base write_fs_base write_gs_base swapgs`, `set_segments`, `isr_stub`, `boot_info`. On the VM they report that they exist only in freestanding builds.
- `asm::inline(->source:"mov rcx, 3\nagain:\ndec rcx\njnz again")`: assembly text, assembled by Fabric's own x86-64 assembler (Intel syntax: general-purpose moves and arithmetic, shifts, jumps and calls to labels, push/pop, `mov crN`, segment loads, `in`/`out`, `lgdt`/`lidt`/`ltr`, `cpuid`/`rdmsr`/`wrmsr`/`swapgs`/`syscall`, `iretq`, `rep`/`lock` prefixes, scalar `movq`/`movsd`/`cvttsd2si`/`cvtsi2sd`/`addsd`..., `.byte`/`.word`/`.dword`/`.qword`/`.align`/`.zero`). The snippet runs inside a thunk that saves and restores every general register and the flags, which is the clobber list (xmm registers are yours to save); it has no inputs or outputs, so pass data through memory.

Limits: single core only (atomics and spinlocks work, there is no SMP start-up code); a fault is detected when control returns to the entry, export, init or interrupt wrapper, not at the faulting instruction; no strings, records, containers, closures, tasks or natives that need the host runtime (error E0641 names the function); numbers are f64, so control registers, MSRs and 64-bit atomics are exact to 2^53, and kernel code always uses SSE (there is no soft-float or no-SIMD mode; the interrupt trampoline saves the SSE state for you); SSE4.1 is required (QEMU needs `-cpu max`); the built-in x87 maths is accurate to about 1e-9 for sin/cos/tan of arguments around 1e10; `@section` applies to functions (globals live in `.data`); `raw::fill`/`raw::copy` report out-of-range spans with a slightly different message than the VM; the built-in assembler has no rip-relative addressing, SSE beyond the scalar double moves above, or symbols other than labels inside one snippet; the built-in linker handles absolute and relative 32/64-bit relocations only (no GOT, TLS or shared objects) and writes ELF64 or the ELF32 Multiboot container, not PE or Mach-O. Limine's higher-half layout is not generated: use `--boot none --linker system --linker-script FILE`.

Not part of the language yet: generics and traits, a Fabric-written compiler driver (self-hosting), a versioned syscall/IDL layer, and PE/Mach-O output.

## FOS migration foundation

`packages/fos` is the first shared Fabric-side layer for migrating the FOS
desktop away from C. It defines ABI-checked layouts for `FosRect`, `FosColor`,
`FosWindow`, `FosTheme`, `FosAppEntry`, and `FosApi`, plus pointer-based geometry and
window helpers. The matching `examples/fos` project is a freestanding
Multiboot smoke test; `cargo test --test fos` checks that the package can be
compiled into a kernel image without requiring QEMU.

This is deliberately a foundation, not a claim that the desktop has already
been ported. The current freestanding backend still cannot pass Fabric records
by value or use strings, containers, closures, or host-runtime natives in the
kernel call graph. FOS records therefore cross the ABI as `raw::Block`
pointers, and function pointers are represented as `u64` slots until the
compiler gains a typed pointer/function-pointer ABI.

Build the smoke test from `examples/fos`:

```sh
fabric build --freestanding --boot multiboot src/main.f -o build/fos-smoke.elf
fabric qemu src/main.f --timeout 30
```

## Runtime systems

Fabric's runtime systems have modern names. The original names remain accepted as compatibility aliases.

| Current directive | Legacy alias | Purpose |
|---|---|---|
| `%task` | `%lint` | Register and start a function task; establish borrowed execution |
| `%sync` | `%bind` | Cooperative yield/wait and synchronization boundary |
| `%sched` | `%crate` | Run scheduled tasks and release borrowed state |
| `%drop` | `%maid` | Reclaim values after they are no longer borrowed |

The built-in operations follow the same vocabulary:

- `yield(delay)` (`wait` remains an alias) suspends a task.
- `dispatch(limit)` (`run` remains an alias) advances the scheduler, optionally to a time limit.
- `release($value)` (`clean` remains an alias) removes an unborrowed variable.

The runtime keeps a stack of execution frames per task, a deterministic time-ordered scheduler, and borrow-state checks. `%task` starts functions; functions that yield must be started as tasks. `%sched` advances the scheduler and releases borrowed state using the existing lifecycle rules.

## Status and known limits

- Everything is built and tested on Linux x86-64 only. The Windows and macOS builds, struct-by-value calls on Windows x64 and ARM64, ALSA against real sound hardware, the GPU backend on a physical GPU (only llvmpipe was available) and real windows (the tests are headless) have not been run.
- The native backend does not compile `yield`/tasks, `emit`, capabilities and loans, FFI or window natives; such functions run on the VM. Heap values in compiled code go through a slot table and helper calls, so they are faster than the VM but slower than the typed number, bool and vector paths.
- The debugger is a line debugger: no watchpoints, no expression evaluation, no frame selection (`print` reads the innermost frame), and it runs on the VM.
- C callbacks run on the thread that called into C. `fabric lsp` resolves a `$variable` to its first occurrence in the function. The FFI re-enters the VM through a raw pointer, which works in practice but is not formally sound under Rust's aliasing rules.
- The package registry is offline (project `registry/`, `FABRIC_REGISTRY`, bundled packages); there is no remote registry.

## Compatibility

Existing `%lint`, `%bind`, `%crate`, `%maid`, `wait`, `run`, and `clean` programs remain supported. The original `out` instruction, `$variable.State`, `>t, 1` and `<t, 0` borrow syntax, `::` conditional chaining, and `^` comments are retained.

Examples: `hello.f`, `modern.f`, and `sim.f`.

## FosWindow and rendering architecture

The host-side window subsystem uses four distinct Fabric roles:

| Module | Responsibility |
|---|---|
| `fabric::eng` | Event-loop state, OS event polling, and normalized input/window events |
| `fabric::ink` | Explicitly acquired OS window, its title, dimensions, and lifecycle |
| `fabric::brew` | A borrowed render frame; drawing operations such as `clear`, `draw` and `line` |
| `fabric::react` | Coordinates `eng` events, cooperative `%task` workers, `ink` windows, and `brew` frames |
| `fabric::sys::out` | Narrow explicit-length compositor/output boundary |

`ink` creates and owns the window capability. `ink::FosWindow::frame()` lends a frame to drawing code; `brew` does not create windows. Presenting a completed frame remains an explicit operation through the `sys::out` boundary. There is no ambient/current window.

### Labeled arguments

A call may name its arguments with `->label:value`. Labels bind by parameter name, so order does not matter, required parameters must be supplied, and omitted optional parameters take their defaults. The compiler checks every label and type.

```fabric
* put ink, brew, eng, react from fabric

$display $[ink::FosWindow] >> ink::open(
    ->title:"Echoes of the Fallen King",
    ->width:1280,
    ->height:720,
    ->resizable:true
)

$frame $[brew::Frame] >> ink::frame(->window:$display)
emit $frame {
    brew::clear(->color:0x101020)
    brew::draw(->x:120, ->y:80, ->width:240, ->height:120, ->color:0xFFFFFF)
}
ink::present(->window:$display, ->frame:$frame)
```

Rules:

- `->name:value` supplies one argument. Positional arguments, if any, come first; a positional argument after a labeled one is `E0111`. Argument lists may span lines.
- `->` here is distinct from the return arrow in `def f() -> $[number]:`; the position decides which it is. `~` was not usable as the label marker because it is already the equality operator.
- User functions take labels too, and may declare defaults: `def area($w $[number], $h $[number] = 1):`. A default is a compile-time constant, and optional parameters come last (`E0413`, `E0414`).
- FosWindow and drawing functions are label-only for their configuration parameters (`ink::open`, `brew::draw`, ...), so `brew::draw(120, 80, 240, 120, 0xFFFFFF)` is `E0412`. Handle parameters (`->window`, `->frame`) may be positional.
- Diagnostics: `E0409` unknown label (with a nearest-name suggestion), `E0410` argument given twice, `E0411` missing required argument, `E0412` label-only parameter passed positionally, `E0305` type mismatch, `E0401` too many or, for calls without labels, the wrong number of arguments. `yield`, `dispatch`, `release` and `io::push` reject labels (`E0415`).
- Arguments are evaluated in the order written. Lowering then emits defaults and, when the written order differs from the parameter order, a `permute` instruction. Calls written in parameter order compile to exactly the bytecode they did before. The verifier checks that every `permute` is a real permutation (`V0019`) and that native calls pass full arity; the VM type-checks native arguments against the signature table, so a hand-edited `.fbc` cannot bypass the compiler's checks.
- Hexadecimal literals (`0xFFFFFF`) are numbers.

### FosWindow libraries

| Module | Capability / role | Functions |
|---|---|---|
| `ink` | `$[ink::FosWindow]`: an explicitly opened OS window | `open`, `frame`, `present`, `redraw`, `resize`, `set_title`, `title`, `width`, `height`, `resizable`, `frames`, `close` |
| `brew` | `$[brew::Frame]`: a borrowed render frame; drawing happens inside `emit $frame { ... }` | `clear`, `pixel`, `draw` (filled rectangle), `line`, `sample`, `stamp` (textured rectangle) |
| `eng` | the event loop and normalized window events | `poll`, `next`, `kind`, `key`, `pressed`, `x`, `y`, `running`, `stop`, `frames`, `post` |
| `react` | coordinates events, `%task` workers and rendering | `tick`, `due` |

`ink::open(->title, ->width=800, ->height=600, ->resizable=true)` returns a window. `ink::frame` lends its frame and `ink::present` returns it; a second `ink::frame` while one is outstanding, or drawing into a presented frame, is a runtime error. `brew` functions are only legal inside an `emit` of a frame (`E0611`, `V0020`) and take `->color:0xRRGGBB` plus an optional `->alpha:0..255`. Out-of-window drawing is clipped.

`eng::next(->window)` moves to the next queued event for that window; `eng::kind` is one of `close resize redraw focus key pointer button wheel scale suspend resume none`. `eng::post` injects a synthetic event, which is how headless programs are driven.

`react::tick(->dt=16, ->continuous=true)` is one reactor step: poll events, apply them (OS resizes are applied to resizable windows and ignored for fixed ones), advance scheduled `%task` workers by `dt` virtual time units, and return whether the loop is still running. `react::due(->window)` says whether a redraw is pending: always after a continuous tick, or only after the OS or `ink::redraw` asked for one when `->continuous:false`. `react::tick` is main-program only (`E0511`, `V0021`).

```fabric
while react::tick(->dt:16) :: {
    while eng::next(->window:$display) :: {
        if eng::kind(->window:$display) == "close" :: {
            ^ handle shutdown here
        }
    }
    if react::due(->window:$display) :: {
        ^ draw and present
    }
}
```

Windows, frames and the event loop live in the VM's `World`, backed by the `Platform` trait. `fabric run` opens a real window through the `minifb` backend (default cargo feature `window`); `--headless` and `fabric run FILE --snapshot out.ppm` use `HeadlessPlatform`, which creates no desktop window and writes the last presented frame as a PPM image. Another backend (for example winit) means implementing `Platform`; nothing else in the compiler changes.

Examples: `examples/labeled/window.f`, `examples/labeled/react_demo.f`; Fabric-native tests in `tests/fabric/`; host-side Rust example in `examples/window/headless.rs`.
