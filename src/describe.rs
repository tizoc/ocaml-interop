// SPDX-License-Identifier: MIT

//! Descriptions of OCaml types and of exported functions.
//!
//! They are the input of the `ocaml-interop-bindgen` crate, that generates the OCaml
//! declarations for them. Nothing here is needed only to convert values or to export functions.
//!
//! Most of the time `#[derive(OCamlDescriber)]` is all that is needed. For a type that is already
//! defined in OCaml, implement [`OCamlDescriber`] with its name:
//!
//! ```rust
//! use ocaml_interop::{describe::TypeExpr, OCamlDescriber};
//!
//! /// `Calendar.Date.t`
//! struct OCamlDate;
//!
//! impl OCamlDescriber for OCamlDate {
//!     fn describe() -> TypeExpr {
//!         TypeExpr::named("Calendar.Date.t")
//!     }
//! }
//! ```
//!
//! That can't be used for a type that OCaml knows to be a `float` (`type t = float`), because it
//! is not possible to detect it, and then the layout of the records that contain it is wrong. Use
//! `#[ocaml(as_ = "OCamlFloat")]` in the fields of that type instead.
//!
//! The types of this module could have more cases and more fields in the next versions. The ones with
//! fields are created with functions like [`TypeExpr::named`] and [`Field::new`].

use std::{any::TypeId, fmt, marker::PhantomData, ops::Deref};

use crate::{
    mlvalues::bigarray::{Array1, BigarrayElt},
    DynBox, FromOCaml, OCaml, OCamlBytes, OCamlException, OCamlFloat, OCamlFloatArray, OCamlInt,
    OCamlInt32, OCamlInt64, OCamlList, OCamlRuntime, OCamlUniformArray, ToOCaml,
};

/// Describes an OCaml type, to generate bindings that use it.
///
/// It is implemented for the types used as the parameter of [`OCaml<T>`](crate::OCaml). The Rust
/// types that have a [default mapping](crate::DefaultOCamlMapping) in this crate implement it too,
/// because they can be the parameters of a generic type (e.g., `OCaml<Pair<f64>>`).
#[diagnostic::on_unimplemented(
    message = "the OCaml type `{Self}` has no description",
    note = "derive `OCamlDescriber` for the Rust type that defines it",
    note = "if the type is already defined in OCaml, implement `OCamlDescriber` with its name"
)]
pub trait OCamlDescriber {
    fn describe() -> TypeExpr;
}

/// An OCaml type, as it is used in a declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypeExpr {
    /// A type that already exists in OCaml, such as `int`, `list` or `Calendar.Date.t`. See
    /// [`TypeExpr::named`] and [`TypeExpr::named_with`].
    #[non_exhaustive]
    Named {
        path: &'static str,
        args: Vec<TypeExpr>,
    },
    /// A type that has to be declared in the generated code. See [`TypeExpr::declared`].
    #[non_exhaustive]
    Declared {
        decl: TypeDeclRef,
        args: Vec<TypeExpr>,
    },
    Tuple(Vec<TypeExpr>),
    /// See [`TypeExpr::function`].
    #[non_exhaustive]
    Function {
        params: Vec<TypeExpr>,
        result: Box<TypeExpr>,
    },
    /// The type of an array that never has unboxed floats ([`OCamlUniformArray`]). It is an `array`
    /// if the elements can't be floats, but another type is needed if they can.
    UniformArray(Box<TypeExpr>),
    /// A type variable (`'a`), in the declaration of a type with parameters.
    Var(char),
    /// A type that doesn't implement [`OCamlDescriber`], with its name in Rust. Functions that use
    /// one can be exported, but it is not possible to generate bindings for them.
    Undescribed(&'static str),
}

impl TypeExpr {
    /// A type without parameters that already exists in OCaml.
    pub fn named(path: &'static str) -> Self {
        Self::Named {
            path,
            args: Vec::new(),
        }
    }

    /// Same as [`TypeExpr::named`], for types with parameters.
    pub fn named_with(path: &'static str, args: impl Into<Vec<TypeExpr>>) -> Self {
        Self::Named {
            path,
            args: args.into(),
        }
    }

    /// A type that has to be declared in the generated code, with a value for each one of the
    /// parameters of its declaration.
    pub fn declared(decl: TypeDeclRef, args: Vec<TypeExpr>) -> Self {
        Self::Declared { decl, args }
    }

    /// The type of a function, that has at least one parameter.
    pub fn function(params: Vec<TypeExpr>, result: TypeExpr) -> Self {
        Self::Function {
            params,
            result: Box::new(result),
        }
    }
}

/// Reference to the declaration of a type.
///
/// The declaration is not computed until it is needed, so that types can be recursive.
#[derive(Clone, Copy, Debug)]
pub struct TypeDeclRef {
    id: TypeId,
    decl: fn() -> TypeDecl,
}

impl TypeDeclRef {
    /// `Id` identifies the type. There must be a different one for each declaration, but it has to
    /// be the same one for all the instances of a generic type.
    pub fn new<Id: 'static>(decl: fn() -> TypeDecl) -> Self {
        Self {
            id: TypeId::of::<Id>(),
            decl,
        }
    }

    pub fn id(&self) -> TypeId {
        self.id
    }

    pub fn declaration(&self) -> TypeDecl {
        (self.decl)()
    }
}

impl PartialEq for TypeDeclRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for TypeDeclRef {}

/// The declaration of an OCaml type.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeDecl {
    pub name: String,
    /// The type variables that are its parameters
    pub params: Vec<char>,
    pub body: TypeBody,
}

impl TypeDecl {
    pub fn new(name: impl Into<String>, params: Vec<char>, body: TypeBody) -> Self {
        Self {
            name: name.into(),
            params,
            body,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypeBody {
    Abstract,
    Alias(TypeExpr),
    /// See [`TypeBody::record`].
    #[non_exhaustive]
    Record {
        fields: Vec<Field>,
        /// The ones that the conversions of the type use, that have to be the one of OCaml. The
        /// derive macros don't know the ones of the conversions that were implemented by hand.
        layouts: Vec<RecordLayout>,
    },
    Variant(Vec<Constructor>),
    PolymorphicVariant(Vec<Tag>),
}

impl TypeBody {
    /// `layouts` are the ones that the conversions of the type use. The generator checks that OCaml uses
    /// the same one, so if it is empty there is no check.
    pub fn record(fields: Vec<Field>, layouts: Vec<RecordLayout>) -> Self {
        Self::Record { fields, layouts }
    }
}

/// A field of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Field {
    pub name: &'static str,
    pub ty: TypeExpr,
}

impl Field {
    pub fn new(name: &'static str, ty: TypeExpr) -> Self {
        Self { name, ty }
    }
}

/// How a record is stored in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordLayout {
    /// A block with an OCaml value for each field
    Values,
    /// An array of doubles. OCaml uses this one when it knows that all the fields are of type `float`.
    Floats,
}

/// A constructor of a variant.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Constructor {
    pub name: &'static str,
    pub args: ConstructorArgs,
}

impl Constructor {
    pub fn new(name: &'static str, args: ConstructorArgs) -> Self {
        Self { name, args }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConstructorArgs {
    /// Any number of arguments, including none
    Tuple(Vec<TypeExpr>),
    Record(Vec<Field>),
}

/// A constructor of a polymorphic variant.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Tag {
    pub name: &'static str,
    pub arg: Option<TypeExpr>,
}

impl Tag {
    pub fn new(name: &'static str, arg: Option<TypeExpr>) -> Self {
        Self { name, arg }
    }
}

/// The [`Signature`] of a function exported with [`#[ocaml_interop::export]`](crate::export).
///
/// The parameter is the path of the function: `signature!(my_crate::my_function)`. It can't be a
/// selective import or re-export of only the function (`use my_crate::my_function` or
/// `pub use inner::my_function`), because what this uses is another item, that is next to the
/// function and has a name that starts with `__ocaml_interop_signature_of_`. The path has to work
/// for both, like the ones through modules and glob imports do.
pub use ocaml_interop_derive::signature;

/// How an exported function is called from OCaml. It is what [`signature!`] returns.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Signature {
    /// The name of the native function, both in Rust and for the linker
    pub name: &'static str,
    /// The function for bytecode, if it is not the same one
    pub bytecode_name: Option<&'static str>,
    pub noalloc: bool,
    pub params: Vec<SignatureType>,
    pub result: SignatureType,
}

impl Signature {
    /// A function that is the same one for bytecode, and that can allocate OCaml values. The other fields
    /// can be changed later.
    pub fn new(name: &'static str, params: Vec<SignatureType>, result: SignatureType) -> Self {
        Self {
            name,
            bytecode_name: None,
            noalloc: false,
            params,
            result,
        }
    }
}

/// The type of a parameter or of the result of an exported function.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignatureType {
    pub ty: TypeExpr,
    pub passing: Passing,
}

impl SignatureType {
    pub fn new(ty: TypeExpr, passing: Passing) -> Self {
        Self { ty, passing }
    }
}

/// How a value is passed between native OCaml code and Rust.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Passing {
    /// As an OCaml value
    Value,
    /// As the number that is inside of the OCaml block (`[@unboxed]`)
    Unboxed,
    /// As an integer without the tag bit (`[@untagged]`)
    Untagged,
}

macro_rules! describe_named {
    ($($t:ty => $path:literal),+ $(,)?) => {
        $(
            impl OCamlDescriber for $t {
                fn describe() -> TypeExpr {
                    TypeExpr::named($path)
                }
            }
        )+
    };
}

describe_named! {
    () => "unit",
    bool => "bool",
    String => "string",
    OCamlBytes => "bytes",
    OCamlInt => "int",
    OCamlInt32 => "int32",
    OCamlInt64 => "int64",
    OCamlFloat => "float",
    OCamlFloatArray => "floatarray",
    OCamlException => "exn",
}

macro_rules! describe_generic {
    ($($t:ident<$($param:ident),+> => $path:literal),+ $(,)?) => {
        $(
            impl<$($param: OCamlDescriber),+> OCamlDescriber for $t<$($param),+> {
                fn describe() -> TypeExpr {
                    TypeExpr::named_with($path, [$($param::describe()),+])
                }
            }
        )+
    };
}

describe_generic! {
    Option<T> => "option",
    Result<T, E> => "result",
    OCamlList<T> => "list",
}

impl<T: OCamlDescriber> OCamlDescriber for OCamlUniformArray<T> {
    fn describe() -> TypeExpr {
        TypeExpr::UniformArray(Box::new(T::describe()))
    }
}

macro_rules! describe_as_default_mapping {
    ($({$($generics:tt)*} $t:ty),+ $(,)?) => {
        $(
            impl<$($generics)*> OCamlDescriber for $t {
                fn describe() -> TypeExpr {
                    <<$t as crate::DefaultOCamlMapping>::OCamlType>::describe()
                }
            }
        )+
    };
}

describe_as_default_mapping! {
    {} f64,
    {} i64,
    {} i32,
    {} Box<[u8]>,
    {} &str,
    {T: crate::DefaultOCamlMapping<OCamlType: OCamlDescriber>} &[T],
    {T: crate::DefaultOCamlMapping<OCamlType: OCamlDescriber>} Vec<T>,
    {T: crate::DefaultOCamlMapping<OCamlType: OCamlDescriber>} Box<T>,
    {T: crate::DefaultOCamlMapping<OCamlType: OCamlDescriber>} &T,
}

/// The type variable `'a`, for `OCamlVar<'a'>`.
///
/// To describe the declaration of a generic type, `#[derive(OCamlDescriber)]` uses these in the
/// place of the parameters, but the values of this type are never used.
///
/// It has to fulfill the constraints of the generic types that are used in the fields. If one of those
/// constraints is a trait of your crate, implement it for all the variables. If it is a trait of another
/// crate, it is not possible to describe the type. The declaration is the same one for all the instances
/// of the type, so its fields can't use the associated types of those traits.
///
/// ```rust
/// use ocaml_interop::{describe::OCamlVar, DefaultOCamlMapping, OCamlDescriber};
///
/// trait Label {}
///
/// impl<const NAME: char> Label for OCamlVar<NAME> {}
///
/// #[derive(DefaultOCamlMapping, OCamlDescriber)]
/// struct Tree<T: Label> {
///     label: T,
///     children: Vec<Tree<T>>,
/// }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OCamlVar<const NAME: char>(());

impl<const NAME: char> fmt::Display for OCamlVar<NAME> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'{NAME}")
    }
}

impl<const NAME: char> OCamlDescriber for OCamlVar<NAME> {
    fn describe() -> TypeExpr {
        TypeExpr::Var(NAME)
    }
}

impl<const NAME: char> crate::DefaultOCamlMapping for OCamlVar<NAME> {
    type OCamlType = Self;
}

unsafe impl<const NAME: char> ToOCaml<OCamlVar<NAME>> for OCamlVar<NAME> {
    fn to_ocaml<'a>(&self, _cr: &'a mut OCamlRuntime) -> OCaml<'a, OCamlVar<NAME>> {
        panic!("`OCamlVar` is only for the descriptions of the types")
    }
}

unsafe impl<const NAME: char> FromOCaml<OCamlVar<NAME>> for OCamlVar<NAME> {
    fn from_ocaml(_: OCaml<OCamlVar<NAME>>) -> Self {
        panic!("`OCamlVar` is only for the descriptions of the types")
    }
}

/// OCaml doesn't know anything about the Rust value, so the type is abstract and it is not necessary
/// to describe `T`. The name of the OCaml type is the one of `T`.
impl<T: 'static> OCamlDescriber for DynBox<T> {
    fn describe() -> TypeExpr {
        // In a generic type, each instance would have a different abstract type, and OCaml can't
        // express that
        let variable = std::any::type_name::<OCamlVar<'a'>>();
        let variable = variable.split_inclusive('<').next().unwrap_or(variable);
        if std::any::type_name::<T>().contains(variable) {
            return TypeExpr::Undescribed(std::any::type_name::<Self>());
        }
        let decl = TypeDeclRef::new::<Self>(|| {
            let name = opaque_type_name(std::any::type_name::<T>());
            TypeDecl::new(name, Vec::new(), TypeBody::Abstract)
        });
        TypeExpr::declared(decl, Vec::new())
    }
}

/// `std::sync::Mutex<my_crate::HttpServer>` -> `mutex`
fn opaque_type_name(rust_name: &str) -> String {
    let path = rust_name.split('<').next().unwrap_or_default();
    let name = path.rsplit("::").next().unwrap_or_default();

    let mut result = String::new();
    let mut previous = None;
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let is_word_start = c.is_uppercase()
            && previous.is_some_and(|previous: char| {
                let is_next_lowercase = chars.peek().is_some_and(|next| next.is_lowercase());
                previous.is_lowercase()
                    || previous.is_numeric()
                    || (previous.is_uppercase() && is_next_lowercase)
            });
        if is_word_start {
            result.push('_');
        }
        result.extend(c.to_lowercase());
        previous = Some(c);
    }
    result
}

impl<T: BigarrayElt> OCamlDescriber for Array1<T> {
    fn describe() -> TypeExpr {
        use ocaml_sys::bigarray::Kind;

        // From the definition of `Bigarray.kind`
        const KINDS: [(i32, &str, &str); 13] = [
            (Kind::FLOAT32 as i32, "float", "Bigarray.float32_elt"),
            (Kind::FLOAT64 as i32, "float", "Bigarray.float64_elt"),
            (Kind::SINT8 as i32, "int", "Bigarray.int8_signed_elt"),
            (Kind::UINT8 as i32, "int", "Bigarray.int8_unsigned_elt"),
            (Kind::SINT16 as i32, "int", "Bigarray.int16_signed_elt"),
            (Kind::UINT16 as i32, "int", "Bigarray.int16_unsigned_elt"),
            (Kind::INT32 as i32, "int32", "Bigarray.int32_elt"),
            (Kind::INT64 as i32, "int64", "Bigarray.int64_elt"),
            (Kind::CAML_INT as i32, "int", "Bigarray.int_elt"),
            (
                Kind::NATIVE_INT as i32,
                "nativeint",
                "Bigarray.nativeint_elt",
            ),
            (
                Kind::COMPLEX32 as i32,
                "Complex.t",
                "Bigarray.complex32_elt",
            ),
            (
                Kind::COMPLEX64 as i32,
                "Complex.t",
                "Bigarray.complex64_elt",
            ),
            (Kind::CHAR as i32, "char", "Bigarray.int8_unsigned_elt"),
        ];
        let Some((_, value, elt)) = KINDS.into_iter().find(|(kind, ..)| *kind == T::KIND) else {
            return TypeExpr::Undescribed(std::any::type_name::<Self>());
        };
        TypeExpr::named_with(
            "Bigarray.Array1.t",
            [value, elt, "Bigarray.c_layout"].map(TypeExpr::named),
        )
    }
}

macro_rules! describe_tuple {
    ($($t:ident),+) => {
        impl<$($t: OCamlDescriber),+> OCamlDescriber for ($($t),+) {
            fn describe() -> TypeExpr {
                TypeExpr::Tuple(vec![$($t::describe()),+])
            }
        }
    };
}

describe_tuple!(A, B);
describe_tuple!(A, B, C);
describe_tuple!(A, B, C, D);
describe_tuple!(A, B, C, D, E);
describe_tuple!(A, B, C, D, E, F);
describe_tuple!(A, B, C, D, E, F, G);
describe_tuple!(A, B, C, D, E, F, G, H);
describe_tuple!(A, B, C, D, E, F, G, H, I);
describe_tuple!(A, B, C, D, E, F, G, H, I, J);

macro_rules! describe_function {
    ($($t:ident),+) => {
        impl<$($t: OCamlDescriber),+, Ret: OCamlDescriber> OCamlDescriber for fn($($t),+) -> Ret {
            fn describe() -> TypeExpr {
                TypeExpr::function(vec![$($t::describe()),+], Ret::describe())
            }
        }
    };
}

describe_function!(A);
describe_function!(A, B);
describe_function!(A, B, C);
describe_function!(A, B, C, D);
describe_function!(A, B, C, D, E);
describe_function!(A, B, C, D, E, F);
describe_function!(A, B, C, D, E, F, G);
describe_function!(A, B, C, D, E, F, G, H);

/// Describes the types in the signatures of the exported functions.
///
/// The method is the one of this type if `T` implements [`OCamlDescriber`]. If not, that one can't be
/// used and the compiler looks for it in [`UndescribedType`]. The functions can be exported in both
/// cases, and it is an error only if bindings are generated for them.
#[doc(hidden)]
pub struct Describe<T>(UndescribedType<T>);

// The function type avoids a compile error for some recursive types: this doesn't own a `T`
#[doc(hidden)]
pub struct UndescribedType<T>(PhantomData<fn() -> T>);

impl<T> Describe<T> {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(UndescribedType(PhantomData))
    }
}

impl<T: OCamlDescriber> Describe<T> {
    pub fn __ocaml_interop_describe(&self) -> TypeExpr {
        T::describe()
    }
}

impl<T> Deref for Describe<T> {
    type Target = UndescribedType<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> UndescribedType<T> {
    pub fn __ocaml_interop_describe(&self) -> TypeExpr {
        TypeExpr::Undescribed(std::any::type_name::<T>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Undescribed;

    #[test]
    fn test_types_without_description() {
        let described = Describe::<Option<String>>::new().__ocaml_interop_describe();
        let string = TypeExpr::named("string");
        assert_eq!(described, TypeExpr::named_with("option", [string]));

        let undescribed = Describe::<Undescribed>::new().__ocaml_interop_describe();
        assert!(matches!(undescribed, TypeExpr::Undescribed(name) if name.contains("Undescribed")));
    }

    #[test]
    fn test_opaque_type_names() {
        for (rust_name, expected) in [
            ("u16", "u16"),
            ("my_crate::Counter", "counter"),
            ("my_crate::HTTPServer", "http_server"),
            ("my_crate::Utf8Text", "utf8_text"),
            ("std::sync::Mutex<my_crate::Counter>", "mutex"),
        ] {
            assert_eq!(opaque_type_name(rust_name), expected);
        }
    }
}
