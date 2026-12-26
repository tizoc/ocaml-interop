# ocaml-interop-inspect

Debugging utilities for inspecting runtime OCaml values from Rust.

`ocaml-interop-inspect` analyzes a raw OCaml value (`RawOCaml`) and formats its internal
representation—whether it is an immediate integer or a heap block, its tag, size, and field
contents—to help diagnose FFI and conversion issues.

## Usage

```rust
use ocaml_interop::OCaml;
use ocaml_interop_inspect::inspect_raw_value;

fn debug_value<T>(value: OCaml<'_, T>) {
    let inspection = unsafe { inspect_raw_value(value.raw()) };
    println!("{inspection}");
}
```

See `examples/` for runnable examples.
