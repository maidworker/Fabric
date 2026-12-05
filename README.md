# Fabric

Fabric is a Rust-implemented interpreted systems language combining an assembly-inspired execution model, Rust-like ownership concepts, C++-style operators, and Luau-like scripting ergonomics.

It retains Fabric's `$` variables, `out` instruction, explicit borrow-state syntax, stack bytecode, deterministic task scheduler, and cooperative yielding model.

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

Every diagnostic has a code (`E` syntax/semantic, `W` warning, `R` runtime, `V` verifier). `fabric explain E0301` describes any code and `fabric explain` lists them all.

## Commands

```text
fabric new <NAME>            create a project
fabric check [FILE|DIR]      parse, analyse, lower and verify
fabric build [FILE] [-o OUT] write a verified .fbc image (add --no-sources to strip sources)
fabric run [FILE|.fbc]       run a source file, project or bytecode image
fabric test [PATH...]        run Fabric tests (--filter TEXT, --list)
fabric ast [FILE]            syntax tree with source spans
fabric bytecode [FILE|.fbc]  bytecode listing with source positions
fabric verify [FILE|.fbc]    verifier report
fabric explain [CODE]        diagnostic reference
fabric package [--out DIR]   build a checksummed .fpkg archive
fabric pkg <fpm command>     run any fpm command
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
fpm uninstall <NAME> [--force]
fpm update                  git pull for Git packages, re-sync local ones
fpm list | info <NAME> | tree
fpm verify                  manifest, Fabric.lock and installed packages (SHA-256 tree hashes)
fpm lock                    regenerate Fabric.lock
fpm package [--out DIR]     build NAME-VERSION.fpkg (compiles the project first)
fpm inspect <FILE> | unpack <FILE> [DIR]
fpm check | build | run | test | clean
```

Packages live in `packages/<name>/src/lib.f` and are compiled before the entry file in dependency order; cycles are reported. Dependencies in `Fabric.toml` are `name = { path = "..." }`, `{ git = "..." }` or `{ archive = "..." }`. There is no registry, so bare version requirements are rejected with an explanation.

## Testing

`cargo test` runs the compiler regression suite, frontend/semantic tests, verifier and VM tests, codec fuzzing, CLI, package and console tests, and the Fabric-native tests in `tests/fabric/`.

## Output

`out` is a Fabric output instruction, not a function. Its comma-separated operands are evaluated left-to-right, concatenated exactly, and emitted as one line.

```fabric
$name $[string] == "Fabric"
$health $[number] == 100
out "name: ", $name, " / hp: ", $health
```

## Variables and mutation

```fabric
$count $[number] == 1
$count++
$count--
++$count
--$count
$count += 10
$count *= 2
```

Prefix and postfix increment/decrement are executable operators in both expressions and standalone statements. `out $count++` emits the old value and then increments; `out ++$count` increments first and emits the new value. Mutation is rejected while a variable is borrowed.

Supported value types are `$[number]`, `$[string]`, and `$[bool]`. `nil` is the empty value. `??` selects a fallback when its left operand is `nil`.

## Operators

- Arithmetic: `+`, `-`, `*`, `/`, `//`, `%`, `**`
- Comparison: `==`, `~`, `!~`, `<`, `>`, `<=`, `>=`
- Boolean: `and`, `or`, `not`
- Fallback: `??`
- Mutation: prefix/postfix `++` and `--`, plus `+=`, `-=`, `*=`, `/=`
- Composition: `++` chains executable parts in the same statement
- Namespace paths: `::` or `--` qualify modules and functions

`//` performs floor division. `**` performs exponentiation. `%` is remainder. `==` and the original `~` are equivalent equality operators.

## Control flow and functions

```fabric
def calculate($base, $exponent):
    return $base ** $exponent
end

$result $[number] == calculate(2, 8)
if $result == 256:
    out "calculation succeeded"
else:
    out "calculation failed"
end
```

Blocks use `if`, `else`, `while`, and `end`. Functions use `def name($parameter, ...) :` and `return`.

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

`::` is context-sensitive: it qualifies namespaces in names and function definitions (`def math::square(...)`), while retaining its original role as the statement-chain operator (`check :: action`). `--` is an alternate namespace separator in qualified names (`Sys--Fetch()` normalizes to `Sys::Fetch()`), while remaining the decrement operator for `$variables`. `++` remains prefix/postfix increment and also composes statement parts (`action() ++ nextAction()`). The compiler resolves imported names at compile time. This archive's runtime does not yet load external module files or provide implementations for every documented system symbol; imports establish names and aliases; packages installed by `fpm` are compiled in alongside the entry file.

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

## Compatibility

Existing `%lint`, `%bind`, `%crate`, `%maid`, `wait`, `run`, and `clean` programs remain supported. The original `out` instruction, `$variable.State`, `>t, 1` and `<t, 0` borrow syntax, `::` conditional chaining, and `^` comments are retained.

Examples: `hello.f`, `modern.f`, and `sim.f`.
