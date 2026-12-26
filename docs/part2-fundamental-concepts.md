## Part 2: Fundamental Concepts

Understanding these core types is essential for working safely with `ocaml-interop`.

### 2.1 Representing OCaml Values within Rust

-   **[`OCaml<'gc, T>`](OCaml):** The primary wrapper for an unrooted OCaml value in Rust.
    -   `'gc`: Tied to the borrow of an active [`OCamlRuntime`] handle. Any operation that mutably
        borrows `cr` (allocating or calling into OCaml) could run the OCaml Garbage Collector (GC)
        and relocate or collect unrooted values, so Rust's borrow checker rejects using an unrooted
        `OCaml<'gc, T>` afterwards.
    -   `T`: The OCaml type represented in Rust (e.g., [`OCamlInt`], `String`,
        [`OCamlList<OCamlFloat>`](OCamlList)).

-   **[`BoxRoot<T>`](BoxRoot):** An RAII container that roots an OCaml value with the GC.
    -   While a [`BoxRoot<T>`](BoxRoot) is alive, the GC will not collect the value and will update
        the root if the value is moved during compaction or promotion.
    -   When the [`BoxRoot<T>`](BoxRoot) is dropped, the value is automatically unrooted.
    -   Create a `BoxRoot<T>` by:
        - Calling [`.to_boxroot(cr)`](ToOCaml::to_boxroot) on a Rust value to convert and root it.
        - Calling [`.root()`](OCaml::root) on an existing [`OCaml<T>`](OCaml) value.
        - Calling [`BoxRoot::new(ocaml_val)`](BoxRoot::new) (panics if boxroot allocation fails or
          if the current thread does not hold the domain lock).
    -   [`BoxRoot<T>`](BoxRoot) is `!Send` and `!Sync` because it interacts directly with OCaml's
        domain-specific GC state.

-   **[`RawOCaml`]:** An unsafe, pointer-sized raw OCaml value. Direct use is rarely needed since
    [`OCaml<T>`](OCaml) and [`BoxRoot<T>`](BoxRoot) provide safe abstractions.

### 2.2 Converting Data Between Rust and OCaml

The [`ToOCaml<T>`](ToOCaml) and [`FromOCaml<T>`](FromOCaml) traits handle conversions between Rust
and OCaml types.

-   **[`ToOCaml<OCamlType>`](ToOCaml):**
    -   Implemented by Rust types that can be converted to OCaml values of `OCamlType`.
    -   [`.to_ocaml(cr: &mut OCamlRuntime)`](ToOCaml::to_ocaml) creates an unrooted
        [`OCaml<OCamlType>`](OCaml).
    -   [`.to_boxroot(cr: &mut OCamlRuntime)`](ToOCaml::to_boxroot) creates a rooted
        [`BoxRoot<OCamlType>`](BoxRoot).
    -   Example: `let ocaml_string: OCaml<String> = "hello".to_ocaml(cr);`

-   **[`FromOCaml<OCamlType>`](FromOCaml):**
    -   Implemented by Rust types that can be created from OCaml values of `OCamlType`.
    -   [`OCaml<T>`](OCaml) provides [`.to_rust::<RustType>()`](OCaml::to_rust).
    -   [`BoxRoot<T>`](BoxRoot) (via [`OCamlRef<T>`](OCamlRef)) provides
        `.to_rust::<RustType>(cr: &OCamlRuntime)`.
    -   Example: `let rust_int: i64 = ocaml_int_value.to_rust();`

**Common Type Mappings:**
-   OCaml `int` is represented as [`OCamlInt`] (63-bit signed integer, default mapping for Rust
    `isize`). Rust `isize`, `i64` and `i32` convert to/from [`OCamlInt`], panicking if the value
    doesn't fit in the other type. Use [`OCaml::of_i64`] and [`OCaml::to_i64`] to handle
    out-of-range values.
-   OCaml `int64` is represented as [`OCamlInt64`], which is the [`DefaultOCamlMapping`] for Rust
    `i64` in derived structs and enums. Use `#[ocaml(as_ = "OCamlInt")]` on an `i64` field when the
    OCaml field has type `int`.
-   OCaml `int32` is represented as [`OCamlInt32`] (default mapping for Rust `i32`).
-   OCaml `float` is represented as [`OCamlFloat`] (default mapping for Rust `f64`).
-   OCaml `string` uses Rust `String` (converts to/from `String`, and from `&str`).
-   OCaml strings can have any contents. Those that are not UTF-8 are replaced in the conversion to
    `String`. Use [`try_as_str`](OCaml::try_as_str) to detect them.
-   OCaml `bytes` is represented as [`OCamlBytes`] (converts to/from `Box<[u8]>`, `Vec<u8>`, `&[u8]`).
-   OCaml `list` and arrays use [`OCamlList<T>`](OCamlList) (default mapping for `Vec<T>`
    and `&[T]`), [`OCamlUniformArray<T>`](OCamlUniformArray), and [`OCamlFloatArray`]. All of them
    convert to/from `Vec<T>`, and from `&[T]`.
-   OCaml `option` uses `Option<T>`, and OCaml `result` uses `Result<T, E>`.
