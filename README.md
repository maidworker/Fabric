### FABRIC - A New Programming Language.
I was bored, so I decided to make it a hobby to make 

### Build and Run
```
rustc --edition 2021 -O fabric.rs
./fabric hello.f
./fabric --color hello.f
./fabric --bytecode hello.f
```
> _On Windows, use .\fabric.exe in place of ./fabric, and `crate` is not required._


| Symbol | Definnition |
|---|---|
| `$name` | Variable |
| `$name.State` | 1 if borrowed, 0 if not |
| `$now` | Simulation clock, read-only |
| `$[string]` `$[number]` `$[bool]` | Type, optional, enforced once declared |
| `==` | Set a value |
| `~` / `!~` | Is / is not |
| `<` `>` `<=` `>=` | Compare numbers |
| `+` `-` `*` `/` | Arithmetic; `+` also joins two strings |
| `and` `or` `not` | Logic |
| `:` | Follows a lib, or opens a block |
| `::` | Then. After a check, the rest of the line runs only if the check is true |
| `>t, 1` | Borrow |
| `<t, 0` | Release |
| `%lint` `%bind` `%crate` `%maid` | Libs |
| `^` | Comment |
