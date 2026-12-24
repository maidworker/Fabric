# FOS ABI smoke test

This project is the first Fabric-side migration foundation for FOS 0.6.0.

The canonical package lives at `../../packages/fos`; the matching
`examples/fos/packages/fos` directory is the installed package copy used by
the project loader. The integration test checks that the two stay identical.

It depends on `packages/fos`, which defines C-compatible layouts for `FosRect`,
`FosColor`, `FosWindow`, `FosTheme`, `FosAppEntry`, and `FosApi`. The package exposes
geometry and window helpers that operate on pointers represented by
`raw::Block`, rather than passing records by value.

Build from this directory:

```powershell
fabric build --freestanding --boot multiboot src/main.f -o build/fos-smoke.elf
```

Boot with QEMU:

```powershell
fabric qemu src/main.f --timeout 30
```

The smoke test writes `HIT` or `MISS` to COM1 and exits through the QEMU
debug-exit port. The host-side Cargo integration test verifies that the
freestanding image can be built; it does not require QEMU.

## ABI policy

- Layouts use explicit scalar storage (`u8`, `u32`, `i32`, `u64`).
- `@size` and `@align` make ABI drift a compile-time error.
- Records cross the C/Fabric boundary as pointers (`raw::Block`).
- The package deliberately avoids strings, heap allocation, and record
  values in the freestanding call graph.
- Pointer values are stored as `u64`; code must not convert arbitrary
  64-bit pointers to Fabric `number` values because `number` is an `f64`.
