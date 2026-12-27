## Part 5: Managing the OCaml Runtime (for Rust-driven programs)

When Rust drives the program and calls into OCaml, Rust must initialize and manage the OCaml
runtime.
**When OCaml drives the program and calls into a Rust library, the OCaml runtime is already
initialized; do not call [`OCamlRuntime::init()`](OCamlRuntime::init).**

### 5.1 Runtime Initialization

-   **[`OCamlRuntime::init`]`() -> Result<`[`OCamlRuntimeStartupGuard`]`, String>`:**
    -   Initializes the OCaml C runtime and `boxroot`.
    -   Call it once at startup on the main thread. It returns an error if the runtime was already
        started, by another call or because the program is an OCaml one.
-   **[`OCamlRuntimeStartupGuard`]:**
    -   An RAII guard returned by [`OCamlRuntime::init()`](OCamlRuntime::init).
    -   When dropped, it calls `caml_shutdown`, running any OCaml `at_exit` hooks and shutting down
        the runtime.
    -   It is `!Send` and `!Sync`.
    -   It does not grant access to the runtime itself; acquire the domain lock as shown below.

```rust,no_run
use ocaml_interop::{OCamlRuntime, OCamlRuntimeStartupGuard};

fn main() -> Result<(), String> {
    let _guard: OCamlRuntimeStartupGuard = OCamlRuntime::init()?;
    // The OCaml runtime is now active.
    // ... OCaml operations are performed here ...
    Ok(())
} // _guard is dropped here, shutting down the OCaml runtime.
```

### 5.2 Acquiring the Domain Lock

Operations on the OCaml heap require the current thread to hold the OCaml domain lock.
-   **[`OCamlRuntime::with_domain_lock`]`(|cr: &mut OCamlRuntime| { /* ... */ })`:**
    -   Registers the current thread with OCaml if needed, acquires the domain lock, and passes
        `cr: &mut OCamlRuntime` to the closure. The lock is released when the closure returns.
    -   Panics if the runtime is not running, or if the current thread already holds the lock (calls
        cannot be nested). To let other threads acquire the lock in the middle of a closure or an
        exported function, use [`OCamlRuntime::releasing_runtime`](OCamlRuntime::releasing_runtime).

```rust,no_run
# use ocaml_interop::{OCamlRuntime, OCamlRuntimeStartupGuard, ToOCaml, OCaml};
# fn main() -> Result<(), String> {
# let _guard = OCamlRuntime::init()?;
OCamlRuntime::with_domain_lock(|cr| {
    // 'cr' is &mut OCamlRuntime.
    let _ocaml_string: OCaml<String> = "Hello, OCaml!".to_ocaml(cr);
    // ... invoke functions declared with ocaml!, etc. ...
});
# Ok(())
# }
```
