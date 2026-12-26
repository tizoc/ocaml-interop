// SPDX-License-Identifier: MIT

//! Types of every shape. The declarations that are generated for them must have the same layout
//! that the conversions use, and that can only be checked by using them from OCaml.

use std::{borrow::Borrow, collections::BTreeMap};

use ocaml_interop::{
    bigarray::Array1, BoxRoot, DefaultOCamlMapping, DynBox, FromOCaml, OCaml, OCamlBytes,
    OCamlDescriber, OCamlFloat, OCamlFloatArray, OCamlInt, OCamlInt32, OCamlInt64, OCamlList,
    OCamlRuntime, OCamlUniformArray, ToOCaml,
};
use ocaml_interop_bindgen::{signature, Module};

/// Exports functions that convert a value to Rust and back. They also return the text of the Rust
/// value, because otherwise the same mistake in both conversions would not be noticed.
macro_rules! round_trip {
    ($($name:ident: $ocaml:ty => $rust:ty;)*) => {
        $(
            #[ocaml_interop::export]
            pub fn $name(cr: &mut OCamlRuntime, value: OCaml<$ocaml>) -> OCaml<(String, $ocaml)> {
                let value: $rust = value.to_rust();
                (format!("{value:?}"), value).to_ocaml(cr)
            }
        )*

        fn define_round_trips(module: &mut Module) {
            $(module.external(signature!($name));)*
        }
    };
}

// Records

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Mixed {
    text: String,
    #[ocaml(as_ = "OCamlInt")]
    int: i64,
    float: f64,
    #[ocaml(name = "type_")]
    r#type: bool,
    boxed: i32,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Floats {
    x: f64,
    y: f64,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct OneFloat {
    only: f64,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct OneString {
    only_text: String,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
#[ocaml(transparent)]
pub struct Meters(f64);

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct TransparentFloats {
    width: Meters,
    height: Meters,
}

/// The same OCaml type as `OneString`, with borrowed data
#[derive(ToOCaml)]
#[ocaml(as_ = "OneString")]
struct OneStringRef<'a> {
    #[ocaml(as_ = "String")]
    only_text: &'a str,
}

// Tuple structs

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Newtype(#[ocaml(as_ = "OCamlInt")] i64);

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct FloatNewtype(f64);

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Pair(f64, f64);

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
#[ocaml(transparent)]
pub struct Names(Vec<String>);

// Variants

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub enum Constant {
    First,
    #[ocaml(name = "Second_one")]
    Second,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub enum Shape {
    Empty,
    One(String),
    Tuple((f64, f64)),
    Two(f64, f64),
    Unknown,
    Record { a: f64, b: f64 },
    SingleField { field: f64 },
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub enum SingleConstructor {
    Only(String),
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
#[ocaml(polymorphic_variant)]
pub enum Tags {
    Empty,
    One(#[ocaml(as_ = "OCamlInt")] i64),
    Tuple((f64, String)),
    Two(f64, String),
    Record {
        a: f64,
        b: bool,
    },
    #[ocaml(tag = "lowercase")]
    Renamed(String),
    // Named like the type of its value
    Floats(Floats),
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
#[ocaml(polymorphic_variant)]
pub enum ConstantTags {
    Left,
    r#Right,
}

// Generic and recursive types

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Entry<A, B>
where
    A: DefaultOCamlMapping + ToOCaml<A::OCamlType> + FromOCaml<A::OCamlType>,
    B: DefaultOCamlMapping + ToOCaml<B::OCamlType> + FromOCaml<B::OCamlType>,
{
    key: A,
    value: B,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Tree {
    label: String,
    children: Vec<Tree>,
    parent: Option<Link>,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub enum Link {
    Missing,
    // The same name as in the record above
    To { label: String, tree: Box<Tree> },
}

/// Only its name is known by OCaml
pub struct Registry(BTreeMap<String, i64>);

round_trip! {
    mixed: Mixed => Mixed;
    floats: Floats => Floats;
    one_float: OneFloat => OneFloat;
    one_string: OneString => OneString;
    transparent_floats: TransparentFloats => TransparentFloats;
    newtype: Newtype => Newtype;
    float_newtype: FloatNewtype => FloatNewtype;
    pair: Pair => Pair;
    meters: Meters => Meters;
    names: Names => Names;
    constant: Constant => Constant;
    shape: Shape => Shape;
    single_constructor: SingleConstructor => SingleConstructor;
    tags: Tags => Tags;
    constant_tags: ConstantTags => ConstantTags;
    tree: Tree => Tree;
    // The fields of a generic record are never unboxed, not even if all of them are floats
    entry: Entry<String, i64> => Entry<String, i64>;
    float_entry: Entry<f64, Meters> => Entry<f64, Meters>;
    options: Option<Option<OCamlInt>> => Option<Option<i64>>;
    results: OCamlList<Result<OCamlFloat, String>> => Vec<Result<f64, String>>;
    tuples: (OCamlInt, (OCamlInt32, OCamlInt64), bool) => (i64, (i32, i64), bool);
    floatarray: OCamlFloatArray => Vec<f64>;
    int_array: OCamlUniformArray<OCamlInt> => Vec<i64>;
    record_array: OCamlUniformArray<Floats> => Vec<Floats>;
    float_uniform_array: OCamlUniformArray<Meters> => Vec<Meters>;
    byte_string: OCamlBytes => Vec<u8>;
}

#[ocaml_interop::export]
pub fn trim_one_string(cr: &mut OCamlRuntime, value: OCaml<OneString>) -> OCaml<OneString> {
    let value: OneString = value.to_rust();
    let only_text = value.only_text.trim();
    OneStringRef { only_text }.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn create_registry(
    cr: &mut OCamlRuntime,
    entries: OCaml<OCamlList<Entry<String, i64>>>,
) -> OCaml<DynBox<Registry>> {
    let entries: Vec<Entry<String, i64>> = entries.to_rust();
    let entries = entries.into_iter().map(|entry| (entry.key, entry.value));
    OCaml::box_value(cr, Registry(entries.collect()))
}

#[ocaml_interop::export]
pub fn find_in_registry(
    cr: &mut OCamlRuntime,
    registry: OCaml<DynBox<Registry>>,
    key: OCaml<String>,
) -> OCaml<Option<OCamlInt64>> {
    let key: String = key.to_rust();
    let registry: &Registry = registry.borrow();
    registry.0.get(&key).copied().to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn double_floats(cr: &mut OCamlRuntime, array: OCaml<Array1<f64>>) -> OCaml<Array1<f64>> {
    let doubled = array.as_slice().iter().map(|value| value * 2.0);
    doubled.collect::<Vec<_>>().as_slice().to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn double_nativeints(
    cr: &mut OCamlRuntime,
    array: OCaml<Array1<isize>>,
) -> OCaml<Array1<isize>> {
    let doubled = array.as_slice().iter().map(|value| value * 2);
    doubled.collect::<Vec<_>>().as_slice().to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn update_mixed(
    cr: &mut OCamlRuntime,
    update: BoxRoot<fn(Mixed, OCamlInt) -> Mixed>,
    value: OCaml<Mixed>,
) -> OCaml<Mixed> {
    let value = value.root();
    let updated = update.try_call(cr, &value, 12i64);
    updated.unwrap_or_else(|error| panic!("{:?}", error.message()))
}

#[ocaml_interop::export]
#[allow(clippy::too_many_arguments)]
pub fn show_arguments(
    cr: &mut OCamlRuntime,
    float: f64,
    text: OCaml<String>,
    int: isize,
    boolean: bool,
    boxed_float: OCaml<OCamlFloat>,
    int64: i64,
    int32: i32,
    floats: OCaml<Floats>,
    other_float: f64,
    other_int: isize,
    last: OCaml<Option<Constant>>,
) -> OCaml<String> {
    let text: String = text.to_rust();
    let boxed_float: f64 = boxed_float.to_rust();
    let floats: Floats = floats.to_rust();
    let last: Option<Constant> = last.to_rust();
    let result = format!(
        "{float} {text} {int} {boolean} {boxed_float} {int64} {int32} {floats:?} {other_float} \
         {other_int} {last:?}"
    );
    result.to_ocaml(cr)
}

/// The bytecode stubs of these functions have to find them, although they are not in the module.
pub struct Api;

impl Api {
    #[ocaml_interop::export]
    pub fn api_scale(_cr: &mut OCamlRuntime, value: f64, factor: f64) -> f64 {
        value * factor
    }

    #[ocaml_interop::export]
    pub fn api_repeat(cr: &mut OCamlRuntime, text: OCaml<String>, times: isize) -> OCaml<String> {
        let text: String = text.to_rust();
        text.repeat(times as usize).to_ocaml(cr)
    }

    /// The names must not be mixed up with the ones in the generated code.
    #[ocaml_interop::export]
    pub fn argv(
        _cr: &mut OCamlRuntime,
        argv: i64,
        argn: i64,
        result: i64,
        cr: i64,
        value: i64,
        name: i64,
    ) -> bool {
        [argn, result, cr, value, name]
            .iter()
            .all(|value| *value == argv)
    }
}

pub fn define_bindings(root: &mut Module) {
    root.module("Records", |records| {
        records
            .ty::<Mixed>()
            .ty::<Floats>()
            .ty::<OneFloat>()
            .ty::<OneString>()
            .ty::<TransparentFloats>()
            .ty::<Entry<String, String>>();
    });
    root.module("Variants", |variants| {
        variants.ty::<Constant>().ty::<Shape>().ty::<Tags>();
    });
    define_round_trips(root);
    root.external(signature!(trim_one_string))
        .external(signature!(create_registry))
        .external(signature!(find_in_registry))
        .external(signature!(double_floats))
        .external(signature!(double_nativeints))
        .external(signature!(update_mixed))
        .external(signature!(show_arguments))
        .external(signature!(Api::api_scale))
        .external(signature!(Api::api_repeat))
        .external(signature!(Api::argv));
}
