## Part 6: Advanced Topics

### 6.1 In-depth Examination of Lifetimes and GC Interaction

-   The `'gc` lifetime parameter on [`OCaml<'gc, T>`](OCaml) is of critical importance. It is bound to the
    scope wherein an [`OCamlRuntime`] is active and the domain lock is held
    (e.g., within [`OCamlRuntime::with_domain_lock`](OCamlRuntime::with_domain_lock) or the body of an
    [`#[ocaml_interop::export]`](export)-annotated function).
-   An [`OCaml<'gc, T>`](OCaml) value is guaranteed to be valid only for the duration of that `'gc`
    lifetime. If any invocation into OCaml occurs (which could potentially trigger the GC),
    **or if the OCaml runtime is re-entered through any means (e.g., a callback from OCaml back into
    Rust that then calls OCaml again)**, an unrooted [`OCaml<T>`](OCaml) value may become stale (i.e., a dangling pointer). This is
    because such re-entrancy can lead to GC cycles or other runtime operations that invalidate
    previous, unrooted handles.
-   **It is imperative to root OCaml values using [`BoxRoot<T>`](BoxRoot) if they need to be preserved
    across OCaml calls, runtime re-entrancy, or Rust scopes where the original `'gc` lifetime
    does not apply.**

### 6.2 [`OCamlRef<'a, T>`](OCamlRef) Detailed Explanation

-   [`OCamlRef<'a, T>`](OCamlRef) constitutes a lightweight reference to an OCaml value. The lifetime `'a` is
    typically the lifetime of a borrowed [`OCaml<T>`](OCaml) or [`BoxRoot<T>`](BoxRoot).
-   Its primary application is for passing arguments to OCaml functions declared with the [`ocaml!`]
    macro.
-   It does not, in itself, provide rooting; the value to which it refers must already be valid
    and appropriately rooted for the duration of the call.
-   [`OCamlRef<T>`](OCamlRef) instances possess a `.to_rust(cr)` method for conversion,
    which requires an explicit [`OCamlRuntime`] reference.

### 6.3 Interacting with OCaml Closures

OCaml functions passed as arguments to Rust are represented as `OCaml<fn(A, ...) -> Ret>` or
`BoxRoot<fn(A, ...) -> Ret>` (up to 7 parameters). To invoke a closure, root it as a `BoxRoot` and
call `try_call`:

```rust
use ocaml_interop::{BoxRoot, OCaml, OCamlInt, OCamlRuntime, ToOCaml};

#[ocaml_interop::export]
pub fn apply_to_zero(
    cr: &mut OCamlRuntime,
    callback: BoxRoot<fn(OCamlInt) -> OCamlInt>,
) -> OCaml<Result<OCamlInt, String>> {
    let result: Result<i64, String> = callback
        .try_call(cr, 0i64)
        .map(|val| val.to_rust())
        .map_err(|exn| exn.message().unwrap_or_else(|| "OCaml exception".to_owned()));
    result.to_ocaml(cr)
}
```

-   Arguments to `try_call` accept anything implementing [`OCamlParam`] (direct Rust values or
    already-rooted [`OCamlRef`]/`&BoxRoot` values, without re-rooting values that are already
    rooted).
-   Unlike functions declared with [`ocaml!`], `try_call` catches OCaml exceptions and returns
    `Result<OCaml<'_, Ret>, OCaml<'_, OCamlException>>`.
-   If an exported Rust function *returns* an OCaml closure, wrap the closure type in a
    `#[ocaml(transparent)]` newtype so OCaml does not merge the closure's parameters into the
    `external` arity (see [Part 8](crate::user_guides::part8_binding_generation)).

### 6.4 Tuples

OCaml tuples can be seamlessly converted to and from Rust tuples. The `ocaml-interop` crate
provides implementations of [`ToOCaml<T>`](ToOCaml) and [`FromOCaml<T>`](FromOCaml) for tuples up to a certain arity
(currently 10 elements), mapping OCaml's `*` types to Rust's `()` tuple types.

**Key Concepts:**

*   **Representation:** An OCaml tuple like `int * string` is represented in Rust as
    `OCaml<(OCamlInt, String)>` when received as an argument or an unrooted value.
*   **Conversion from OCaml to Rust:**
    *   You can convert an entire `OCaml<(OCamlTypeA, OCamlTypeB, ...)>` to a Rust tuple
        `(RustTypeA, RustTypeB, ...)` using the `.to_rust()` method. This is generally the most
        direct way.
    *   Individual elements of an `OCaml<(OCamlTypeA, OCamlTypeB)>` can be accessed as
        `OCaml<OCamlTypeA>` and `OCaml<OCamlTypeB>` using `.fst()` and `.snd()` methods
        respectively (with `.tuple_3()`, `.tuple_4()`, etc., for larger tuples if those
        accessors are defined on the `OCaml<T>` type for tuples). These individual [`OCaml<T>`](OCaml)
        elements can then be converted to their Rust counterparts using `.to_rust()`.
*   **Conversion from Rust to OCaml:**
    *   A Rust tuple `(RustTypeA, RustTypeB, ...)` can be converted to an
        `OCaml<(OCamlTypeA, OCamlTypeB, ...)>` using `.to_ocaml(cr)` or, more commonly for
        return values, to a `BoxRoot<(OCamlTypeA, OCamlTypeB, ...)>` using `.to_boxroot(cr)`.

**Example:**

For a complete buildable example demonstrating OCaml-Rust tuple interoperability, please see the `docs/examples/tuples/` directory.

### 6.5 Records

OCaml records can be seamlessly converted to and from Rust structs using the
`#[derive(ToOCaml, FromOCaml)]` macros provided by `ocaml-interop`. These derive macros automatically
generate the necessary trait implementations for your Rust struct, handling the
field-by-field mapping.

**Key Concepts:**

*   **Rust Struct Definition:** Define a plain Rust struct that mirrors the OCaml record's
    structure.
*   **Derive Macros:** Use `#[derive(ToOCaml, FromOCaml)]` on your Rust struct to enable
    bidirectional conversion. You can also derive just one trait if only one-way conversion is needed.
    *   The derive macros automatically generate implementations based on the struct's fields.
    *   For custom type mappings, use the `#[ocaml(as_ = "OCamlType")]` attribute on individual fields
        (e.g., `#[ocaml(as_ = "OCamlInt")] count: i64` to map a Rust `i64` field to OCaml's `int` type).
    *   **Crucially, the order of fields in your Rust struct must exactly match the order
        of fields in the OCaml record definition.**
    *   Use `#[ocaml(as_ = "OCamlMarkerType")]` on the struct itself if the OCaml type name differs
        from the Rust struct name. For example, if your Rust struct is `MyPersonStruct` and the 
        OCaml record type should be represented as `OCamlPersonRecord`, use
        `#[derive(ToOCaml, FromOCaml)] #[ocaml(as_ = "OCamlPersonRecord")] struct MyPersonStruct { ... }`.
        If the Rust type is generic, the marker type gets the same parameters, unless they are written
        (e.g., `#[ocaml(as_ = "OCamlPair<T>")]`).
    *   To use the struct in the fields of others without an `as_` attribute in each one of them, derive
        [`DefaultOCamlMapping`](derive@DefaultOCamlMapping) too.
    *   `#[derive(OCamlType)]` derives both conversions, `DefaultOCamlMapping`, and
        [`OCamlDescriber`](derive@OCamlDescriber), that is for [Part 8](crate::user_guides::part8_binding_generation).
*   **Newtypes:** `#[ocaml(transparent)]` in a tuple struct with a single field makes it use the same
    representation as the field (e.g., `struct Meters(f64)` for `type meters = float`), instead of a
    variant with one constructor. Derive [`DefaultOCamlMapping`](derive@DefaultOCamlMapping) too, because
    it also says that the type is an alias, and the layout of the records that contain it depends on that.
    It is an error to derive a conversion or a description without it, but nothing checks it if everything
    is implemented by hand.
    It is not needed if the type has an `as_` attribute. In that case, if it contains a `float`, the type
    in `as_` has to be a `float` too: `OCamlFloat`, or another transparent one that contains a `float` and
    derives `DefaultOCamlMapping`. That is checked when the program is compiled, except when the type is
    generic.
*   **Records of Floats:** OCaml stores a record in which *every* field is declared as `float` as a
    flat block of unboxed doubles. The derive macros use that layout for structs with named fields
    when the OCaml type of every field is [`OCamlFloat`], or a `#[ocaml(transparent)]` type that
    contains one. If the OCaml definition uses another type that is represented as a `float`, map the
    field with `#[ocaml(as_ = "OCamlFloat")]`, otherwise the layouts will not match. The fields of type
    `'a` are not declared as `float`, not even in a `float t`. Note that when converting an all-float
    record from OCaml, `f64` fields are read directly without allocation, while non-`f64` fields
    (such as a transparent float newtype) allocate a temporary boxed float in the OCaml major heap
    without triggering a GC cycle.
*   **OCaml Definition:** Instead of writing it by hand, it can be generated. See
    [Part 8](crate::user_guides::part8_binding_generation).
*   **Conversion Methods:**
    *   **From OCaml to Rust:** Once the [`FromOCaml<T>`](FromOCaml) trait is implemented via the derive macro,
        an `OCaml<YourRecordMarker>` (where `YourRecordMarker` is the Rust marker type for the OCaml
        record) can be converted to an instance of your Rust struct using the `.to_rust()` method.
    *   **From Rust to OCaml:** Similarly, with the [`ToOCaml<T>`](ToOCaml) trait implemented via the derive macro,
        an instance of your Rust struct can be converted to `OCaml<YourRecordMarker>` using `.to_ocaml(cr)` or,
        more commonly for return values from exported functions, to `BoxRoot<YourRecordMarker>` using
        `.to_boxroot(cr)`.

**Example:**

For a complete buildable example demonstrating OCaml-Rust record interoperability, please see the `docs/examples/records/` directory.

### 6.6 Variants and Enums

OCaml variants, akin to Rust enums, define a type that can be one of
several distinct forms (constructors), each optionally carrying data.
The `ocaml-interop` crate provides derive macros to simplify conversions
between Rust enums and OCaml variants.

**Key Concepts:**

*   **Rust Enum Definition:** Define a Rust enum where each variant mirrors an
    OCaml constructor.
    *   OCaml constructors without arguments (e.g., `| Nothing`) map to Rust
        unit variants (e.g., `Nothing`).
    *   OCaml constructors with a single argument (e.g., `| IntVal of int`)
        map to single-field tuple variants (e.g., `IntVal(#[ocaml(as_ = "OCamlInt")] i64)`—note
        that without `as_ = "OCamlInt"`, `i64` defaults to OCaml `int64`).
    *   OCaml constructors with multiple arguments (e.g., `| PairVal of string * int`)
        map to multi-field tuple variants (e.g.,
        `PairVal(String, #[ocaml(as_ = "OCamlInt")] i64)`).
    *   OCaml constructors with inline records (e.g., `| Rect of { w : float; h : float }`)
        map to struct variants (e.g., `Rect { w: f64, h: f64 }`). Inline records in OCaml
        constructors never use the flat-float-record layout; their float fields are always boxed.

*   **Order is Crucial:** The most critical aspect when mapping OCaml variants
    is that **the order of variants in your Rust enum definition
    must exactly match the order of constructors in the OCaml variant type
    definition.** OCaml assigns tags to variant constructors based on this
    order (separately for constructors with and without arguments), and the
    derive macros rely on this positional correspondence.

*   **Derive Macros:** Use `#[derive(ToOCaml, FromOCaml)]` on your Rust enum to enable
    bidirectional conversion. These derive macros generate [`ToOCaml`] (Rust to OCaml)
    and [`FromOCaml`] (OCaml to Rust) trait implementations automatically.
    *   If only one-way conversion is needed, you can derive just `ToOCaml` or `FromOCaml`.

*   **Derive Macro Usage:**
    The derive macros work directly on your Rust enum definition. Use attributes
    for custom type mappings when needed.

    ```rust
    # use ocaml_interop::*;
    // OCaml definition:
    // type status =
    //   | Ok                (* First constructor, no arguments *)
    //   | Error of string   (* Second constructor, one argument *)
    //   | Retrying of int   (* Third constructor, one argument *)

    #[derive(Debug, PartialEq, ToOCaml, FromOCaml)]
    #[ocaml(as_ = "OCamlStatus")]
    pub enum Status {
        Ok,
        Error(String),
        Retrying(#[ocaml(as_ = "OCamlInt")] i64),
    }

    // Rust marker type for the OCaml `status`
    pub enum OCamlStatus {}
    ```

    *   **Field Attribute Details:**
        *   For enum variants with data, use `#[ocaml(as_ = "OCamlType")]` attributes on fields
            to specify the OCaml representation (e.g., `#[ocaml(as_ = "OCamlInt")]` for an OCaml
            `int` that corresponds to a Rust `i64` field).
        *   For variants without payloads, no attributes are needed.
    *   **Enum Attribute:** Use `#[ocaml(as_ = "OCamlMarkerTypeName")]` on the enum itself if the Rust
        enum and the OCaml marker type (used as `OCaml<OCamlMarkerTypeName>`) have different names.

*   **Conversion Methods:**
    *   **From OCaml to Rust:** An `OCaml<YourVariantMarker>` is converted to
        your Rust enum using `.to_rust()`.
    *   **From Rust to OCaml:** An instance of your Rust enum is converted to
        `OCaml<YourVariantMarker>` using `.to_ocaml(cr)` or to
        `BoxRoot<YourVariantMarker>` using `.to_boxroot(cr)`.

*   **OCaml Variant Tags:**
    *   OCaml constructors without arguments are represented as
        immediate integers. Their tag is effectively their index among
        other argument-less constructors (0, 1, 2...).
    *   OCaml constructors with arguments are represented as "blocks" (a
        pointer to a memory region). Their tag is their index among other
        argument-bearing constructors (0, 1, 2...).
    *   The `ocaml-interop` derive macros correctly derive and use these tags based
        on the ordering of variants in your Rust enum definition.

**Example:**

For a complete buildable example demonstrating OCaml-Rust variant/enum interoperability, please see the `docs/examples/variants/` directory.

### 6.7 Polymorphic Variants

Interaction with OCaml polymorphic variants is supported via derive macros
that leverage name-based matching. Polymorphic variants are particularly useful
for flexible data modeling and interoperability scenarios.

**Key Concepts:**

1.  **Name-Based Matching:**
    *   Unlike regular variants, polymorphic variants are matched by their
        **name** (e.g., Rust `MyVariant` for OCaml `` `MyVariant ``). Names must
        match exactly, including casing (e.g., `Set_speed` in Rust for
        `` `Set_speed `` in OCaml).
    *   The order of constructors in OCaml or Rust definitions is not
        significant for the mapping, only the names.

2.  **Rust Enum Equivalence:**
    *   A corresponding Rust enum is typically defined to represent the
        OCaml polymorphic variant.

3.  **Derive Macros:**
    *   Use `#[derive(ToOCaml, FromOCaml)]` on your Rust enum to enable conversion
        to and from OCaml polymorphic variants.
    *   The derive macros automatically handle the name-based matching and generate
        the appropriate conversion code.

**Polymorphic Variant Attributes:**

*   **Enum-Level Attributes:**
    *   **`#[ocaml(polymorphic_variant)]`** - **Required**. Marks the enum as representing
        a polymorphic variant type. This distinguishes it from regular OCaml variants.
    *   **`#[ocaml(as_ = "OCamlMarkerType")]`** - Optional. Specifies a custom OCaml marker
        type name if different from the Rust enum name.

*   **Variant-Level Attributes:**
    *   **`#[ocaml(tag = "custom_tag_name")]`** - Optional. Overrides the default tag name
        for a specific variant. Use this when the OCaml polymorphic variant tag differs
        from the Rust variant name.
        ```rust,ignore
        #[derive(ToOCaml, FromOCaml)]
        #[ocaml(polymorphic_variant)]
        enum Action {
            Start,                                    // Maps to `Start
            #[ocaml(tag = "set_speed")]
            SetSpeed(i64),                           // Maps to `set_speed instead of `SetSpeed
        }
        ```

*   **Field-Level Attributes:**
    *   **`#[ocaml(as_ = "OCamlType")]`** - Optional. Specifies the OCaml type for individual
        fields when the default mapping is not suitable.
        ```rust,ignore
        #[ocaml(tag = "set_speed")]
        SetSpeed(#[ocaml(as_ = "OCamlInt")] i64),   // Field mapped to OCamlInt
        ```

**Example:**

For a complete buildable example demonstrating OCaml-Rust polymorphic variant interoperability, please see the `docs/examples/polymorphic_variants/` directory.

### 6.8 Opaque Rust Values (`DynBox<T>`)

[`DynBox<T>`](DynBox) wraps an arbitrary Rust value inside an OCaml custom block whose finalizer
drops the Rust value when the OCaml GC collects it.

```rust
use std::borrow::Borrow;
use std::sync::Mutex;
use ocaml_interop::{DynBox, OCaml, OCamlInt, OCamlRuntime, ToOCaml};

pub struct Counter(Mutex<i64>);

#[ocaml_interop::export]
pub fn make_counter(cr: &mut OCamlRuntime, initial: OCaml<OCamlInt>) -> OCaml<DynBox<Counter>> {
    OCaml::box_value(cr, Counter(Mutex::new(initial.to_rust())))
}

#[ocaml_interop::export]
pub fn inc_counter(cr: &mut OCamlRuntime, counter: OCaml<DynBox<Counter>>) -> OCaml<OCamlInt> {
    let next = {
        let counter: &Counter = counter.borrow();
        let mut guard = counter.0.lock().unwrap();
        *guard += 1;
        *guard
    };
    next.to_ocaml(cr)
}
```

-   `T` must be `Send + Sync + 'static`, because OCaml 5 can share the value across domains and
    run its finalizer on any domain. Use `Mutex` or `RwLock` for interior mutability instead of
    `RefCell`.
-   Access the wrapped value via [`Borrow<T>`](std::borrow::Borrow) (`counter.borrow()`).

### 6.9 Bigarrays

One-dimensional C-layout OCaml bigarrays (`Bigarray.Array1.t`) are represented by
[`bigarray::Array1<T>`](bigarray::Array1) for any element type implementing
[`bigarray::BigarrayElt`](bigarray::BigarrayElt) (`f32`, `f64`, `i8`, `u8`, `i16`, `u16`, `i32`,
`i64`, and `isize` for OCaml `nativeint`). Rust `char` is intentionally not implemented because it
is 4 bytes while OCaml's `char` is 1 byte—use `u8` instead.

```rust
use ocaml_interop::{bigarray::Array1, OCaml, OCamlRuntime, ToOCaml};

#[ocaml_interop::export]
pub fn scale_floats(cr: &mut OCamlRuntime, arr: OCaml<Array1<f64>>, factor: f64) -> OCaml<Array1<f64>> {
    let scaled: Vec<f64> = arr.as_slice().iter().map(|x| x * factor).collect();
    scaled.to_ocaml(cr)
}
```

-   `arr.as_slice()` returns a zero-copy `&[T]` tied to the `'gc` lifetime of `arr`, so Rust's
    borrow checker prevents keeping the slice alive across OCaml allocations.
-   `as_slice()` returns `&[]` for empty bigarrays (even if their underlying data pointer is null)
    and panics if the data pointer is not aligned for `T` (which can occur with `Unix.map_file` at
    an unaligned offset).
-   The data is not copied, so nothing must change it while Rust uses the slice. OCaml code of the
    same domain can't run in the meantime, but another domain that has the same bigarray (or one
    that shares its data) can, and then the behavior of the program is undefined. If the program has
    more than one domain, don't share the bigarray while the function runs, or protect it with a
    lock. The same is true for [`as_bytes`](OCaml::as_bytes) with an OCaml `bytes` value.

### 6.10 Threading and OCaml 5 Domains

-   **Thread affinity:** [`OCamlRuntime`], [`OCamlRuntimeStartupGuard`], and [`BoxRoot<T>`](BoxRoot)
    are all `!Send` and `!Sync`. Keep rooted values on the thread/domain that owns them, or convert
    them to plain Rust data before sending across threads.
-   **Releasing the domain lock:** When an exported Rust function performs blocking I/O or heavy
    pure-Rust computation, wrap that work in
    [`cr.releasing_runtime(|| ...)`](OCamlRuntime::releasing_runtime) so other OCaml threads and
    domains can run concurrently:

    ```rust
    use std::{thread, time::Duration};
    use ocaml_interop::{OCaml, OCamlInt, OCamlRuntime};

    #[ocaml_interop::export]
    pub fn sleep_ms(cr: &mut OCamlRuntime, millis: OCaml<OCamlInt>) {
        let millis: i64 = millis.to_rust();
        cr.releasing_runtime(|| thread::sleep(Duration::from_millis(millis as u64)));
    }
    ```

    Because `releasing_runtime` borrows `cr` mutably, Rust's borrow checker ensures no unrooted
    `OCaml<'gc, T>` value is used inside the closure.
-   **Calling OCaml from Rust-spawned threads:** A thread spawned in Rust can enter OCaml using
    [`OCamlRuntime::with_domain_lock`](OCamlRuntime::with_domain_lock), which registers the thread
    with the OCaml runtime automatically (ensure the OCaml project links `threads`/`threads.posix`,
    as shown in [Part 7](crate::user_guides::part7_build_and_link_instructions)). Do not call
    `with_domain_lock` on a thread that already holds the lock—it will panic instead of deadlocking.
