# ocaml-interop

![build](https://github.com/tizoc/ocaml-interop/workflows/build/badge.svg)
[![crate](https://img.shields.io/crates/v/ocaml-interop.svg)](https://crates.io/crates/ocaml-interop)
[![documentation](https://docs.rs/ocaml-interop/badge.svg)](https://docs.rs/ocaml-interop)
[![license](https://img.shields.io/crates/l/ocaml-interop.svg)](https://github.com/tizoc/ocaml-interop/blob/master/LICENSE)

_Zinc-iron alloy coating is used in parts that need very good corrosion protection._

**API IS CONSIDERED UNSTABLE AT THE MOMENT AND IS LIKELY TO CHANGE IN THE FUTURE**

**IMPORTANT: Starting with version `0.11.0` only OCaml 5.x is supported**

[ocaml-interop](https://github.com/tizoc/ocaml-interop) is an OCaml<->Rust FFI with an emphasis on safety inspired by [caml-oxide](https://github.com/stedolan/caml-oxide), [ocaml-rs](https://github.com/zshipko/ocaml-rs) and [CAMLroot](https://arxiv.org/abs/1812.04905).

Read the API reference and documentation [here](https://docs.rs/ocaml-interop/).

Report issues on [Github](https://github.com/tizoc/ocaml-interop/issues).

## A quick taste

### Convert between plain OCaml and Rust values

```rust
let rust_string = ocaml_string.to_rust();
// `cr` = OCaml runtime handle
let new_ocaml_string = rust_string.to_ocaml(cr);
```

### Convert between Rust and OCaml structs/records

```ocaml
(* OCaml *)
type my_record = {
  string_field: string;
  tuple_field: (string * int64);
}
```

```rust
// Rust
#[derive(ToOCaml, FromOCaml)]
struct MyStruct {
    string_field: String,
    tuple_field: (String, i64),
}

// ...

let rust_struct = ocaml_record.to_rust();
let new_ocaml_record = rust_struct.to_ocaml(cr);
```

### Convert between OCaml and Rust variants/enums

```ocaml
(* OCaml *)
type my_variant =
  | EmptyTag
  | TagWithInt of int
```

```rust
// Rust
#[derive(ToOCaml, FromOCaml)]
enum MyEnum {
    EmptyTag,
    TagWithInt(isize),
}

// ...

let rust_enum = ocaml_variant.to_rust();
let new_ocaml_variant = rust_enum.to_ocaml(cr);
```

### Call OCaml functions from Rust

```ocaml
(* OCaml *)
Callback.register "ocaml_print_endline" print_endline
```

```rust
// Rust
ocaml! {
    fn ocaml_print_endline(s: String);
}

// ...

ocaml_print_endline(cr, "hello OCaml!");
```

### Call Rust functions from OCaml

```rust
#[ocaml_interop::export]
pub fn twice_boxed_int(cr: &mut OCamlRuntime, num: OCaml<OCamlInt64>) -> OCaml<OCamlInt64> {
    let num = num.to_rust();
    let result = num * 2;
    result.to_ocaml(cr)
}
```

```ocaml
(* OCaml *)
external rust_twice_boxed_int: int64 -> int64 = "twice_boxed_int"

(* ... *)

let result = rust_twice_boxed_int 123L in
(* ... *)
```

### Generate the OCaml declarations

```rust
// In a program that is a part of the build
use ocaml_interop_bindgen::{signature, Module};

let mut root = Module::new();
root.external_as(
    "rust_twice_boxed_int",
    signature!(my_rust_lib::twice_boxed_int),
);
print!("{}", root.render()?);
```

The types are generated too—derive `OCamlType` on your structs and enums to implement conversions
and type descriptions together. See the
[guide](https://docs.rs/ocaml-interop/latest/ocaml_interop/user_guides/part8_binding_generation/).

## Crates in this repository

| Crate | Purpose |
| :--- | :--- |
| `ocaml-interop` | Core runtime handle, `OCaml<T>`, `BoxRoot<T>`, conversions, `ocaml!`, and re-exported derive/export macros. |
| `ocaml-interop-derive` | Proc-macro crate providing `#[export]`, `signature!`, and derives (`ToOCaml`, `FromOCaml`, `DefaultOCamlMapping`, `OCamlDescriber`, and `OCamlType` for all of them). |
| `ocaml-interop-bindgen` | Generates OCaml type definitions and `external` declarations from Rust definitions. |
| `ocaml-interop-dune-builder` | Helper for `build.rs` scripts that compile OCaml code with Dune and link it into Rust. |
| `ocaml-interop-inspect` | Runtime inspection utilities for debugging raw OCaml values. |

## References and links

- OCaml Manual: [Chapter 20  Interfacing C with OCaml](https://ocaml.org/manual/latest/intfc.html).
- [Safely Mixing OCaml and Rust](https://docs.google.com/viewer?a=v&pid=sites&srcid=ZGVmYXVsdGRvbWFpbnxtbHdvcmtzaG9wcGV8Z3g6NDNmNDlmNTcxMDk1YTRmNg) paper by Stephen Dolan.
- [Safely Mixing OCaml and Rust](https://www.youtube.com/watch?v=UXfcENNM_ts) talk by Stephen Dolan.
- [CAMLroot: revisiting the OCaml FFI](https://arxiv.org/abs/1812.04905).
- [caml-oxide](https://github.com/stedolan/caml-oxide), the code from that paper.
- [ocaml-rs](https://github.com/zshipko/ocaml-rs), another OCaml<->Rust FFI library.
- [ocaml-boxroot](https://gitlab.com/ocaml-rust/ocaml-boxroot)
