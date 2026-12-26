// SPDX-License-Identifier: MIT

// Check that OCaml<T> values are not accessible after an allocation.
// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # fn test(cr: &mut OCamlRuntime) {
/// let arg1: OCaml<String> = "test".to_owned().to_ocaml(cr);
/// let arg2: OCaml<String> = "test".to_owned().to_ocaml(cr);
/// let arg1_rust: String = arg1.to_rust();
/// # }
/// ```
pub struct LivenessFailureCheck;

// Checks that OCamlRef values made from non-immediate OCaml values cannot be used
// as if they were references to rooted values.
// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # ocaml! { fn ocaml_function(arg1: String) -> String; }
/// # fn test(cr: &'static mut OCamlRuntime) {
/// let arg1: OCaml<String> = "test".to_ocaml(cr);
/// let _ = ocaml_function(cr, &arg1);
/// }
/// ```
pub struct NoStaticDerefsForNonImmediates;

// Checks the same for the references that are obtained explicitly. These ones are passed to
// the function without rooting the value, because OCamlRef is assumed to be a reference to a
// rooted one.
// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # ocaml! { fn ocaml_function(arg1: String) -> String; }
/// # fn test(cr: &'static mut OCamlRuntime) {
/// let arg1: OCaml<String> = "test".to_ocaml(cr);
/// let _ = ocaml_function(cr, arg1.as_ref());
/// # }
/// ```
pub struct NoReferencesToUnrootedArguments;

// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use ocaml_interop::bigarray::Array1;
/// # ocaml! { pub fn ocaml_function(arg1: Array1<u8>); }
/// # fn test(cr: &mut OCamlRuntime, arg: OCamlRef<Array1<u8>>) {
/// let arr: Vec<u8> = (0..16).collect();
/// let oarr: OCaml<Array1<u8>> = arr.as_slice().to_ocaml(cr);
/// let slice: &[u8] = oarr.as_slice();
/// let result = ocaml_function(cr, arg);
/// println!("{:?}", slice);
/// # }
/// ```
pub struct BigarraySliceEscapeCheck;

// Checks that the guard that keeps the runtime alive doesn't give access to it, because the
// domain lock is not held.
// Must fail with:
// error[E0308]: mismatched types
/// ```compile_fail
/// # use ocaml_interop::*;
/// let mut guard = OCamlRuntime::init().unwrap();
/// let value: OCaml<String> = "test".to_ocaml(&mut guard);
/// ```
pub struct StartupGuardIsNotARuntimeHandle;

// Checks that `char` is not accepted as the element of a bigarray: it takes 4 bytes in Rust,
// but only 1 in OCaml.
// Must fail with:
// error[E0277]: the trait bound `char: BigarrayElt` is not satisfied
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use ocaml_interop::bigarray::Array1;
/// # fn test(cr: &mut OCamlRuntime) {
/// let arr: OCaml<Array1<char>> = ['a', 'b'].as_slice().to_ocaml(cr);
/// # }
/// ```
pub struct NoCharBigarrays;

// Checks that values that can't be shared between threads are not accepted by `box_value`,
// because OCaml can access and drop them from any domain.
// Must fail with:
// error[E0277]: `Rc<i32>` cannot be sent between threads safely
/// ```compile_fail
/// # use ocaml_interop::*;
/// # fn test(cr: &mut OCamlRuntime) {
/// let value = OCaml::box_value(cr, std::rc::Rc::new(1));
/// # }
/// ```
pub struct DynBoxNeedsThreadSafeValues;

// Checks that the values created by an exported function can't outlive the call without
// being rooted.
// Must fail with:
// error[E0716]: temporary value dropped while borrowed
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use std::cell::Cell;
/// thread_local! { static KEPT: Cell<Option<OCaml<'static, String>>> = Cell::new(None); }
///
/// #[ocaml_interop::export]
/// pub fn exported(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
///     KEPT.set(Some("test".to_ocaml(cr)));
/// }
/// ```
pub struct NoEscapeOfValuesFromExports;

// Same as above, for the arguments of the function.
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use std::cell::Cell;
/// thread_local! { static KEPT: Cell<Option<OCaml<'static, String>>> = Cell::new(None); }
///
/// #[ocaml_interop::export(noalloc)]
/// pub fn exported(_cr: &OCamlRuntime, arg: OCaml<String>) {
///     KEPT.set(Some(arg));
/// }
/// ```
pub struct NoEscapeOfArgumentsFromExports;

// Checks that it is known which types are aliases of `float`, because the records that contain them
// would have the wrong layout.
// Must fail with:
// error[E0277]: `Meters` is `#[ocaml(transparent)]`, so it has to derive `DefaultOCamlMapping` too
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[derive(ToOCaml, FromOCaml)]
/// #[ocaml(transparent)]
/// struct Meters(f64);
/// ```
pub struct NoUndeclaredTransparentTypes;

// Checks that a transparent type over a float doesn't hide it behind another OCaml type,
// because the records that contain it would have the wrong layout.
// Must fail with:
// error[E0080]: evaluation panicked: the field of this transparent type is a float, so `as_` must be [...]
/// ```compile_fail
/// # use ocaml_interop::*;
/// struct OCamlMeters;
///
/// #[derive(ToOCaml)]
/// #[ocaml(transparent, as_ = "OCamlMeters")]
/// struct Meters(f64);
/// ```
pub struct NoHiddenFloatsInTransparentTypes;

// Checks that a record is only converted to an OCaml type that has the same layout. The fields of a
// generic type are not declared as `float`, not even when they are floats.
// Must fail with:
// error[E0080]: evaluation panicked: this struct doesn't have the same layout as the type in `as_` [...]
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[derive(ToOCaml)]
/// struct Point<T: ToOCaml<T::OCamlType> + DefaultOCamlMapping> {
///     x: T,
///     y: T,
/// }
///
/// #[derive(ToOCaml)]
/// #[ocaml(as_ = "Point<f64>")]
/// struct PointRef<'a> {
///     x: &'a f64,
///     y: &'a f64,
/// }
/// ```
///
/// OCaml sees through the transparent types:
///
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[derive(ToOCaml)]
/// struct Point<T: ToOCaml<T::OCamlType> + DefaultOCamlMapping> {
///     x: T,
///     y: T,
/// }
///
/// #[derive(ToOCaml, DefaultOCamlMapping)]
/// #[ocaml(transparent)]
/// struct FloatPoint(#[ocaml(as_ = "Point<f64>")] Point<f64>);
///
/// #[derive(ToOCaml)]
/// #[ocaml(as_ = "FloatPoint")]
/// struct FloatPointRef<'a> {
///     x: &'a f64,
///     y: &'a f64,
/// }
/// ```
///
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[derive(ToOCaml)]
/// struct FloatPoint {
///     x: f64,
///     y: f64,
/// }
///
/// #[derive(ToOCaml, DefaultOCamlMapping)]
/// #[ocaml(transparent)]
/// struct Boxed<T: ToOCaml<T> + 'static>(#[ocaml(as_ = "T")] T);
///
/// #[derive(ToOCaml)]
/// #[ocaml(as_ = "Boxed<FloatPoint>")]
/// struct NamedPoint {
///     name: String,
///     x: f64,
/// }
/// ```
///
/// ```compile_fail
/// # use ocaml_interop::*;
/// type FloatPair = (OCamlFloat, OCamlFloat);
///
/// #[derive(ToOCaml)]
/// #[ocaml(as_ = "FloatPair")]
/// struct FloatPoint {
///     x: f64,
///     y: f64,
/// }
/// ```
pub struct NoDifferentLayoutsForTheSameType;

// The same, but for the field of a transparent type.
// Must fail with:
// error[E0080]: evaluation panicked: the field of this transparent type doesn't have the same layout [...]
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[derive(ToOCaml)]
/// struct Point<T: ToOCaml<T::OCamlType> + DefaultOCamlMapping> {
///     x: T,
///     y: T,
/// }
///
/// #[derive(ToOCaml)]
/// struct FloatPoint {
///     x: f64,
///     y: f64,
/// }
///
/// #[derive(ToOCaml)]
/// #[ocaml(transparent, as_ = "FloatPoint")]
/// struct SamePoint(#[ocaml(as_ = "Point<f64>")] Point<f64>);
/// ```
pub struct NoDifferentLayoutsInTransparentTypes;

// Must fail with:
// error: unreachable pattern
/// ```compile_fail
/// #![deny(unreachable_patterns)]
/// # use ocaml_interop::*;
/// #[derive(FromOCaml)]
/// #[ocaml(polymorphic_variant)]
/// enum Level {
///     #[ocaml(tag = "high")]
///     High,
///     #[ocaml(tag = "high")]
///     Low,
/// }
/// ```
pub struct NoRepeatedVariantTags;
