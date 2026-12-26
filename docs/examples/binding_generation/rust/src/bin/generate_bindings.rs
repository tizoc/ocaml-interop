// SPDX-License-Identifier: MIT

use binding_generation_rust_lib::{self as lib, Person, Team};
use ocaml_interop_bindgen::{signature, Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();

    root.module("Types", |types| {
        types.ty::<Person>().ty::<Team>();
    });
    root.module("Functions", |functions| {
        functions
            .external(signature!(lib::make_person))
            .external(signature!(lib::add_member))
            .external(signature!(lib::oldest_member));
    });

    print!("{}", root.render()?);
    Ok(())
}
