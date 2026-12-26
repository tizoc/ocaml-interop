## Part 8: Binding Generation

The OCaml side of the bindings (the `external` declarations and the types that they use) can be
generated from the Rust code with the `ocaml-interop-bindgen` crate. Then there is no OCaml
declaration that has to be updated by hand each time that the Rust code changes, and the types always
have the layout that the conversions use.

### 8.1 Overview

1.  Derive `OCamlDescriber` for the types, together with the conversions. `OCamlType` derives everything.
2.  Export the functions with `#[ocaml_interop::export]`, as usual.
3.  Write a small program that chooses what to declare, and in which modules.
4.  Run it in the build, and use its output as an OCaml module.

### 8.2 Describe the Types

```rust
use ocaml_interop::{OCaml, OCamlInt, OCamlRuntime, OCamlType, ToOCaml};

#[derive(OCamlType)]
pub struct Person {
    name: String,
    #[ocaml(as_ = "OCamlInt")]
    age: i64,
}

#[derive(OCamlType)]
pub struct Team {
    name: String,
    members: Vec<Person>,
}

#[ocaml_interop::export]
pub fn add_member(cr: &mut OCamlRuntime, team: OCaml<Team>, person: OCaml<Person>) -> OCaml<Team> {
    let mut team: Team = team.to_rust();
    team.members.push(person.to_rust());
    team.to_ocaml(cr)
}
```

-   `#[derive(OCamlType)]` is the same as
    `#[derive(ToOCaml, FromOCaml, DefaultOCamlMapping, OCamlDescriber)]`. If the type can't have all
    of them, for example because it is only converted in one direction, derive the others.
-   `#[derive(OCamlDescriber)]` describes the OCaml type, and uses the same attributes as
    `#[derive(ToOCaml)]` and `#[derive(FromOCaml)]`.
-   `#[derive(DefaultOCamlMapping)]` is for the types that are used in the fields of others. Without it,
    `members` would need `#[ocaml(as_ = "OCamlList<Person>")]`.

Nothing changes for the functions. The types that they use only have to be described if the function
is going to be declared by the generator.

### 8.3 Choose What to Declare

The generator is a binary in the same crate, that prints the OCaml code:

```rust,ignore
// src/bin/generate_bindings.rs
use my_rust_lib::{Person, Team};
use ocaml_interop_bindgen::{signature, Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();

    root.module("Types", |types| {
        types.ty::<Person>().ty::<Team>();
    });
    root.external(signature!(my_rust_lib::add_member));

    print!("{}", root.render()?);
    Ok(())
}
```

The result is:

```ocaml
module Types = struct
  type person = {
    name : string;
    age : int;
  }
  type team = {
    name : string;
    members : person list;
  }
end
external add_member : Types.team -> Types.person -> Types.team = "add_member"
```

-   The order is not important, because each declaration goes after the ones that it uses.
-   The types that are used but are not declared in any module are declared in the outermost one, so
    `ty` is only needed to choose another module.
-   For a generic type, pass any valid type arguments to `ty` (for example,
    `types.ty::<Entry<String, String>>()`). Those dummy arguments are only for Rust's type checker
    and are not declared or used in the generated OCaml code. If a type parameter has custom trait
    bounds, [`OCamlVar`](crate::describe::OCamlVar) can be used instead.
-   The types are identified by their Rust type. Two of them can have the same name in different
    modules, and each function uses the right one.
-   `external_as("add", signature!(my_rust_lib::add_member))` gives another name to the function in OCaml.
-   `signature!` needs the path of the function, through modules that the generator can access. It
    doesn't work with a selective import or re-export of only the function (`use my_crate::add_member`
    or `pub use inner::add_member`), because it uses another item that `#[ocaml_interop::export]`
    defines next to the function. If you prefer to keep internal modules private, expose a helper
    function inside that module (for example, `pub fn define_bindings(module: &mut Module)`) and call
    it from the generator.

### 8.4 How the Types Are Declared

| Rust                                                        | OCaml                                          |
|-------------------------------------------------------------|------------------------------------------------|
| `struct Point { x: f64, y: f64 }`                           | `type point = { x : float; y : float; }`       |
| `struct Pair(i64, bool)`                                    | `type pair = (int64 * bool)`                   |
| `struct Name(String)`                                       | <code>type name = \| Name of string</code>     |
| `#[ocaml(transparent)] struct Name(String)`                 | `type name = string`                           |
| `struct Token;`                                             | `type token` (abstract)                        |
| `enum Shape { Empty, Circle(f64), Rect { w: f64, h: f64 } }`| <code>type shape = \| Empty \| Circle of float \| Rect of { w : float; h : float }</code> |
| `#[ocaml(polymorphic_variant)] enum Color { Red, Gray(f64) }`| <code>type color = [ \| \`Red \| \`Gray of float ]</code> |
| `struct Entry<K, V> { key: K, value: V }`                   | `type ('a, 'b) entry = { key : 'a; value : 'b; }` |

The declarations with a single value inside have a `[@@boxed]` attribute too, because the conversions
always use a block for them and OCaml can be configured to not do it.

These attributes change the names:

-   `#[ocaml(name = "...")]` in a type, a field or a variant. By default, the types are in `snake_case`
    and the rest have the same name as in Rust. The constructor of a single-field tuple struct like
    `Name` always keeps the Rust struct's name (so `#[ocaml(name = "...")]` only renames the OCaml
    type; if two such structs share a Rust name, declare them in different OCaml modules or use
    `#[ocaml(transparent)]` or an enum instead).
-   `#[ocaml(tag = "...")]` in the variants of a polymorphic variant, where the name is part of the value.

The parameters of a generic type need the bounds for the conversions, if it has them:

```rust
# use ocaml_interop::{DefaultOCamlMapping, FromOCaml, OCamlDescriber, ToOCaml};
#[derive(FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
struct Entry<T>
where
    T: DefaultOCamlMapping + ToOCaml<T::OCamlType> + FromOCaml<T::OCamlType>,
{
    key: String,
    value: T,
}
```

If the type is recursive, like `struct Tree<T> { value: T, children: Vec<Tree<T>> }`, it needs
`T: 'static` too. If a field uses another generic type that has more bounds than these ones, see
[`OCamlVar`](crate::describe::OCamlVar).

There is only one declaration in OCaml for all the instances of the type, so a field can't have a type
like `T::Name`, that is a different one in each of them, unless it has an `as_` attribute that says which
one it is in OCaml. The alternative is another type parameter for the type of the field.

The Rust values inside of a [`DynBox<T>`](crate::DynBox) have an abstract type in OCaml, so `T` doesn't
need a description. `T` can't be the parameter of a generic type, because each instance would need a
different abstract type. The name is the one of `T`, and `ty_as` chooses a different one:

```rust,ignore
#[ocaml_interop::export]
pub fn create_counter(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<DynBox<Mutex<u64>>> {
    OCaml::box_value(cr, Mutex::new(0))
}

// In the generator. Without this, it is `type mutex`
root.ty_as::<DynBox<Mutex<u64>>>("counter");
```

A type that borrows its data has the same OCaml type as the one that owns it. Only the second one
has to be described:

```rust
# use ocaml_interop::{FromOCaml, OCamlDescriber, ToOCaml};
#[derive(FromOCaml, ToOCaml, OCamlDescriber)]
struct Message {
    text: String,
}

#[derive(ToOCaml)]
#[ocaml(as_ = "Message")]
struct MessageRef<'a> {
    #[ocaml(as_ = "String")]
    text: &'a str,
}
```

If the type that owns the data is generic, the other one has to be generic too, instead of using one of
its instances: `struct PairRef<'a, T>` for `Pair<T>`, and not `struct PairRef<'a>` for `Pair<f64>`.
Otherwise it could be a [record of floats](crate::user_guides::part6_advanced_topics), that has a
different layout. That is an error when the program is compiled, as long as the type in `as_` uses the
derive macros. If it is only a name for a type that is defined in OCaml, there is nothing to compare with.

### 8.5 Types That Are Already Defined in OCaml

Implement [`OCamlDescriber`](crate::OCamlDescriber) with the name of the type:

```rust
use ocaml_interop::{describe::TypeExpr, OCamlDescriber};

/// `Calendar.Date.t`
struct OCamlDate;

impl OCamlDescriber for OCamlDate {
    fn describe() -> TypeExpr {
        TypeExpr::named("Calendar.Date.t")
    }
}
```

[`TypeExpr::named`](crate::describe::TypeExpr::named) is only for names. The other cases of
[`TypeExpr`](crate::describe::TypeExpr) are for the types that have a syntax of their own, like tuples.

The generator doesn't know anything else about it. If OCaml knows that the type is a `float`
(`type t = float`), use `#[ocaml(as_ = "OCamlFloat")]` in the fields instead, because the
[records of floats](crate::user_guides::part6_advanced_topics) have a different layout.

### 8.6 What Is Not Possible

The generator fails, with a message that explains the problem, if the code would not be valid in OCaml or
if it would not have the layout that the conversions use. Some of the cases are:

-   Names that OCaml doesn't accept, like its keywords, and names that hide a type that is needed.
-   Tuple structs that are recursive. In OCaml only records and variants can be, including the
    polymorphic ones.
-   Types that use themselves with other type parameters through a polymorphic variant.
-   Records in which all the fields are floats, if the derive macros don't know it because one of the
    types implements [`OCamlDescriber`](trait@crate::OCamlDescriber) by hand.
-   Generic records in which a constraint makes all the fields floats, like
    `T: DefaultOCamlMapping<OCamlType = OCamlFloat>`. OCaml doesn't know that `'a` is a `float`. Use
    `#[ocaml(as_ = "OCamlFloat")]` in the fields.
-   Types that are mutually recursive but are in different modules.
-   Functions that return a function. Use a `#[ocaml(transparent)]` type for the result.

There are two more things to know:

-   [`OCamlUniformArray<T>`](crate::OCamlUniformArray) is declared as an `array` when `T` can't be a
    `float`. Otherwise it is a `Base.Uniform_array.t`, that needs the `base` library. Use
    [`OCamlFloatArray`](crate::OCamlFloatArray) for the arrays of floats to avoid it.
-   The functions with `bool` parameters or results that are not inside of `OCaml<T>` need OCaml 5.2,
    because it doesn't support `[@untagged]` for them before that version.

### 8.7 Dune Integration

The crate needs the `rlib` type in `crate-type`, so that the generator can use it, and
`ocaml-interop-bindgen` as a dependency:

```toml
[lib]
crate-type = ["staticlib", "cdylib", "rlib"]

[dependencies]
ocaml-interop = "0.13"
ocaml-interop-bindgen = "0.13"
```

If you want library-only builds to avoid pulling in `ocaml-interop-bindgen`, make it an optional
dependency and gate the generator binary with `required-features`:

```toml
[dependencies]
ocaml-interop = "0.13"
ocaml-interop-bindgen = { version = "0.13", optional = true }

[[bin]]
name = "generate_bindings"
required-features = ["bindgen"]

[features]
bindgen = ["dep:ocaml-interop-bindgen"]
```

Then build with `cargo build --features bindgen` in the Dune rule.

The rule that builds the Rust library (see
[Part 7](crate::user_guides::part7_build_and_link_instructions)) can capture the output of the generator
too, because `cargo build` creates both. In the directory of the crate:

```lisp
(rule
 (targets libmy_rust_lib.a dllmy_rust_lib.so generated_bindings.ml)
 (deps (source_tree src) Cargo.toml)
 (action
  (no-infer
   (progn
    ; ... build with cargo and copy the libraries, as usual ...
    (with-stdout-to generated_bindings.ml (run target/debug/generate_bindings))))))

(library
 (name my_rust_lib)
 (modules) ; generated_bindings.ml is not a part of this library
 (foreign_archives my_rust_lib))
```

And where the bindings are used:

```lisp
(rule
 (copy rust/generated_bindings.ml generated_bindings.ml))
```

The `.mli` file is optional. `Module::render_interface` generates it, with the same contents as the
`.ml` one, for the projects that need an interface for each module. The generator can choose what to
print from its arguments:

```rust,ignore
let is_interface = std::env::args().any(|arg| arg == "--interface");
print!("{}", if is_interface { root.render_interface()? } else { root.render()? });
```

Then add `generated_bindings.mli` to the `targets`, another action, and another `copy` rule:

```lisp
(with-stdout-to generated_bindings.mli (run target/debug/generate_bindings --interface))
```

Don't use a separate rule with its own call to `cargo` for the generator: Dune runs the rules in
parallel, and both would write in the same directory.

The generator is not linked with the OCaml runtime. It doesn't need it, because it never calls the
exported functions or the conversions, and the linker removes them. There is an error about undefined
symbols that start with `caml_` if it calls them, if the linker is configured to keep the code that is
not used (`-C link-dead-code`), or if an exported function has the name of a function of the C library,
like `sleep`. The last one is a problem in any case, because then the whole program uses that function
instead of the original one.

### 8.8 Use the Bindings

```ocaml
open Generated_bindings

let () =
  let team = { Types.name = "Analysts"; members = [] } in
  let team = add_member team { name = "Ada"; age = 36 } in
  List.iter (fun { Types.name; age } -> Printf.printf "%s (%d)\n" name age) team.members
```

There is a complete example in the `docs/examples/binding_generation/` directory.
