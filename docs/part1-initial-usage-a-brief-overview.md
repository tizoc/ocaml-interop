## Part 1: Initial Usage - A Brief Overview

This section introduces the core usage patterns of `ocaml-interop`.

### 1.1 Exporting Rust Functions to OCaml: An Introduction

Rust functions can be exposed to OCaml with the [`#[ocaml_interop::export]`](export) procedural macro.

**Rust (`src/lib.rs` or your Rust library):**
```rust
use ocaml_interop::{OCaml, OCamlInt, OCamlRuntime, ToOCaml};

#[ocaml_interop::export]
pub fn rust_add_one(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> {
    let rust_num: i64 = num.to_rust();
    let result = rust_num + 1;
    result.to_ocaml(cr)
}
```

**OCaml (e.g., `main.ml`):**
```ocaml
(* Declare the external Rust function *)
external rust_add_one : int -> int = "rust_add_one"

let () =
  let five = rust_add_one 4 in
  Printf.printf "4 + 1 = %d\n" five (* Output: 4 + 1 = 5 *)
```

The [`#[ocaml_interop::export]`](export) macro generates the FFI boilerplate and catches Rust panics
so they don't unwind into OCaml. It passes OCaml values into Rust with type-safe wrappers; converting
between OCaml and Rust types is explicit. The OCaml `external` declarations and type definitions can
also be generated automatically—see [Part 8](crate::user_guides::part8_binding_generation).

### 1.2 Invoking OCaml Functions from Rust: An Introduction

To call an OCaml function from Rust, register it on the OCaml side with `Callback.register` and
declare it on the Rust side with [`ocaml!`].

**OCaml (e.g., `my_ocaml_lib.ml`):**
```ocaml
let multiply_by_two x = x * 2

let () =
  Callback.register "multiply_by_two" multiply_by_two
```
This OCaml code must be compiled and linked with the Rust program (see
[Part 7](crate::user_guides::part7_build_and_link_instructions)).

**Rust (`main.rs`):**
```rust,no_run
use ocaml_interop::{
    BoxRoot, OCamlInt, OCamlRuntime, OCamlRuntimeStartupGuard, ToOCaml,
};

// Declare the OCaml function signature
mod ocaml_bindings {
    use ocaml_interop::{ocaml, OCamlInt};

    ocaml! {
        pub fn multiply_by_two(num: OCamlInt) -> OCamlInt;
    }
}

fn main() -> Result<(), String> {
    // Initialize the OCaml runtime when Rust drives the program
    let _guard: OCamlRuntimeStartupGuard = OCamlRuntime::init()?;

    OCamlRuntime::with_domain_lock(|cr| {
        let rust_val: i64 = 10;

        // Pass direct Rust values - they are converted automatically
        let result_root: BoxRoot<OCamlInt> = ocaml_bindings::multiply_by_two(cr, rust_val);
        let rust_result: i64 = result_root.to_rust(cr);
        println!("10 * 2 = {}", rust_result); // Output: 10 * 2 = 20

        // Or pass already-rooted OCaml values directly
        let ocaml_val: BoxRoot<OCamlInt> = rust_val.to_boxroot(cr);
        let result_root: BoxRoot<OCamlInt> = ocaml_bindings::multiply_by_two(cr, &ocaml_val);
        let rust_result: i64 = result_root.to_rust(cr);
        println!("10 * 2 = {}", rust_result); // Output: 10 * 2 = 20
    });
    Ok(())
}
```

### 1.3 The OCaml Runtime Handle: [`OCamlRuntime`]

Interactions with the OCaml runtime require an [`OCamlRuntime`] handle, conventionally named `cr`.
-   A mutable reference, [`&mut OCamlRuntime`](OCamlRuntime), is needed for operations that may
    allocate OCaml values or trigger the OCaml Garbage Collector (GC).
-   An immutable reference, [`&OCamlRuntime`](OCamlRuntime), is sufficient for operations that only
    read from the OCaml heap without allocating (such as `BoxRoot::to_rust` or functions exported
    with `noalloc`).
-   In functions exported with [`#[ocaml_interop::export]`](export), [`cr: &mut OCamlRuntime`](OCamlRuntime)
    (or `&OCamlRuntime` with `noalloc`) is supplied as the first argument.
-   In Rust-driven programs, `cr` is obtained via
    [`OCamlRuntime::with_domain_lock`](OCamlRuntime::with_domain_lock) after initializing the
    runtime.
