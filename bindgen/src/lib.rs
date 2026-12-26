// SPDX-License-Identifier: MIT

//! Generates the OCaml declarations for the types and the functions of a crate that uses
//! [`ocaml-interop`](ocaml_interop).
//!
//! ```rust
//! use ocaml_interop::{OCaml, OCamlList, OCamlRuntime, OCamlType, ToOCaml};
//! use ocaml_interop_bindgen::{signature, Module};
//!
//! #[derive(OCamlType)]
//! struct Person {
//!     name: String,
//!     friends: Vec<Person>,
//! }
//!
//! #[ocaml_interop::export]
//! pub fn friends(cr: &mut OCamlRuntime, person: OCaml<Person>) -> OCaml<OCamlList<Person>> {
//!     let person: Person = person.to_rust();
//!     person.friends.to_ocaml(cr)
//! }
//!
//! let mut root = Module::new();
//! root.module("Types", |types| {
//!     types.ty::<Person>();
//! });
//! root.external(signature!(friends));
//!
//! assert_eq!(
//!     root.render()?,
//!     r#"module Types = struct
//!   type person = {
//!     name : string;
//!     friends : person list;
//!   }
//! end
//! external friends : Types.person -> Types.person list = "friends"
//! "#
//! );
//! # Ok::<(), ocaml_interop_bindgen::Error>(())
//! ```
//!
//! See [Part 8 of the guide](ocaml_interop::user_guides::part8_binding_generation) to learn how
//! to use it in the build of a project.

mod layout;
mod names;
mod render;

use std::fmt;

use ocaml_interop::{
    describe::{Signature, TypeExpr},
    OCamlDescriber,
};

use render::FileKind;

pub use ocaml_interop::describe::signature;

/// The contents of an OCaml module.
///
/// The one that is rendered is the file with the generated code, and it can have others inside.
///
/// The order is not important: each declaration goes after the ones that it uses.
#[derive(Clone, Debug, Default)]
pub struct Module {
    items: Vec<Item>,
}

#[derive(Clone, Debug)]
enum Item {
    Type {
        ty: TypeExpr,
        rust_name: &'static str,
        /// If it is not the one in its declaration
        name: Option<String>,
    },
    External {
        name: String,
        signature: Signature,
    },
    Module {
        name: String,
        contents: Module,
    },
}

impl Module {
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares a type here.
    ///
    /// This is only needed to choose the module of the type. The types that are used but were not
    /// declared in any module are declared in the outermost one.
    ///
    /// For a generic type, pass any valid type arguments (for example, `ty::<Entry<String, String>>()`
    /// or [`OCamlVar`](ocaml_interop::describe::OCamlVar) when a parameter has custom bounds). Those
    /// arguments are not declared or used in the generated OCaml code.
    pub fn ty<T: OCamlDescriber>(&mut self) -> &mut Self {
        self.items.push(Item::Type {
            ty: T::describe(),
            rust_name: std::any::type_name::<T>(),
            name: None,
        });
        self
    }

    /// Same as [`Module::ty`], with a different name for the type in OCaml.
    ///
    /// This is for the types in a [`DynBox`](ocaml_interop::DynBox). The others can have an
    /// `#[ocaml(name = "...")]` attribute instead.
    pub fn ty_as<T: OCamlDescriber>(&mut self, name: impl Into<String>) -> &mut Self {
        self.items.push(Item::Type {
            ty: T::describe(),
            rust_name: std::any::type_name::<T>(),
            name: Some(name.into()),
        });
        self
    }

    /// Declares a function that has the `#[ocaml_interop::export]` attribute. Use [`signature!`] to
    /// get its signature.
    pub fn external(&mut self, signature: Signature) -> &mut Self {
        self.external_as(signature.name, signature)
    }

    /// Same as [`Module::external`], with a different name for the function in OCaml.
    pub fn external_as(&mut self, name: impl Into<String>, signature: Signature) -> &mut Self {
        self.items.push(Item::External {
            name: name.into(),
            signature,
        });
        self
    }

    /// Declares a module with the contents that `define` adds to it.
    pub fn module(&mut self, name: impl Into<String>, define: impl FnOnce(&mut Self)) -> &mut Self {
        let mut contents = Self::new();
        define(&mut contents);
        self.items.push(Item::Module {
            name: name.into(),
            contents,
        });
        self
    }

    /// Generates the OCaml code.
    ///
    /// It is an error if the code would not be valid, or if it would not match the values that the
    /// Rust functions use.
    pub fn render(&self) -> Result<String, Error> {
        render::render(&layout::Layout::new(self)?, FileKind::Implementation)
    }

    /// Generates the interface (`.mli`) for the code that [`Module::render`] generates.
    ///
    /// Everything is public in it, and the functions are still `external` ones, so that OCaml calls
    /// them directly.
    pub fn render_interface(&self) -> Result<String, Error> {
        render::render(&layout::Layout::new(self)?, FileKind::Interface)
    }
}

/// The reason why the bindings can't be generated.
#[derive(Clone, PartialEq, Eq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The same as `Display`, because this is what is shown when `main` returns the error.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for Error {}

/// For the cases of the types of `describe` that didn't exist when this was written.
const NOT_SUPPORTED: &str =
    "it uses something that this version of `ocaml-interop-bindgen` doesn't \
    support. Use the same version of `ocaml-interop` and `ocaml-interop-bindgen`";

fn error<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}
