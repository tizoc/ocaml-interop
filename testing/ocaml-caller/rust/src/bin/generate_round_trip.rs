// SPDX-License-Identifier: MIT

use callable_rust::round_trip::define_bindings;
use ocaml_interop_bindgen::{Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();
    define_bindings(&mut root);
    let is_interface = std::env::args().any(|arg| arg == "--interface");
    let bindings = if is_interface {
        root.render_interface()?
    } else {
        root.render()?
    };
    print!("{bindings}");
    Ok(())
}
