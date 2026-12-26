# ocaml-interop-bindgen

Generates OCaml type definitions and `external` declarations for Rust types and functions exported
with [`ocaml-interop`](https://github.com/tizoc/ocaml-interop).

## Usage

1. Derive `OCamlDescriber` (and `DefaultOCamlMapping` for types used in fields of other types)
   alongside `ToOCaml` / `FromOCaml`.
2. Export functions with `#[ocaml_interop::export]`.
3. Add a small generator binary in your crate that builds a `Module` and prints `root.render()?`:

```rust
use ocaml_interop::{
    DefaultOCamlMapping, FromOCaml, OCaml, OCamlDescriber, OCamlList, OCamlRuntime, ToOCaml,
};
use ocaml_interop_bindgen::{signature, Error, Module};

#[derive(ToOCaml, FromOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Person {
    name: String,
    friends: Vec<Person>,
}

#[ocaml_interop::export]
pub fn friends(cr: &mut OCamlRuntime, person: OCaml<Person>) -> OCaml<OCamlList<Person>> {
    let person: Person = person.to_rust();
    person.friends.to_ocaml(cr)
}

fn main() -> Result<(), Error> {
    let mut root = Module::new();
    root.module("Types", |types| {
        types.ty::<Person>();
    });
    root.external(signature!(friends));
    print!("{}", root.render()?);
    Ok(())
}
```

See [Part 8 of the `ocaml-interop` guide](../docs/part8-binding-generation.md) and the complete
example in [`docs/examples/binding_generation/`](../docs/examples/binding_generation/) for Dune
integration and supported types.
