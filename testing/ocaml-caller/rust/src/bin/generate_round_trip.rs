// SPDX-License-Identifier: MIT

use callable_rust::round_trip::define_bindings;
use ocaml_interop_bindgen::{Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();
    define_bindings(&mut root);
    print!("{}", root.render()?);
    Ok(())
}
