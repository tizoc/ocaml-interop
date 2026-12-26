// SPDX-License-Identifier: MIT

//! What is generated for each kind of type and of function, and the errors.

// The types are only described
#![allow(dead_code, clippy::type_complexity)]

use std::sync::Mutex;

use ocaml_interop::{
    bigarray::Array1, describe::TypeExpr, BoxRoot, DefaultOCamlMapping, DynBox, FromOCaml, OCaml,
    OCamlDescriber, OCamlFloat, OCamlInt, OCamlList, OCamlRuntime, OCamlUniformArray, ToOCaml,
};
use ocaml_interop_bindgen::{signature, Module};

fn render(define: impl FnOnce(&mut Module)) -> String {
    let mut root = Module::new();
    define(&mut root);
    root.render().expect("the bindings are valid")
}

fn render_error(define: impl FnOnce(&mut Module)) -> String {
    let mut root = Module::new();
    define(&mut root);
    root.render()
        .expect_err("the bindings are not valid")
        .to_string()
}

/// Checks that an error has all these parts, that are what the user needs to fix it.
#[track_caller]
fn assert_error(error: &str, parts: &[&str]) {
    for part in parts {
        assert!(
            error.contains(part),
            "`{part}` is not in the error: {error}"
        );
    }
}

mod interface {
    use super::*;
    use ocaml_interop::OCamlType;

    #[derive(OCamlType)]
    struct Leaf {
        value: f64,
        branch: Option<Box<Branch>>,
    }

    #[derive(OCamlType)]
    struct Branch {
        value: f64,
        leaves: Vec<Leaf>,
    }

    #[ocaml_interop::export]
    pub fn count_leaves(_cr: &mut OCamlRuntime, branch: OCaml<Branch>, weight: f64) -> f64 {
        let branch: Branch = branch.to_rust();
        branch.leaves.len() as f64 * weight
    }

    #[test]
    fn test_interface() {
        let mut root = Module::new();
        root.module("Types", |types| {
            types.module("Tree", |tree| {
                tree.ty::<Leaf>().ty::<Branch>();
            });
        });
        root.external(signature!(count_leaves));

        let interface = root.render_interface().unwrap();
        assert_eq!(
            interface,
            r#"module Types : sig
  module Tree : sig
    [@@@ocaml.warning "-30"]
    type leaf = {
      value : float;
      branch : branch option;
    }
    and branch = {
      value : float;
      leaves : leaf list;
    }
  end
end
external count_leaves : Types.Tree.branch -> (float [@unboxed]) -> (float [@unboxed]) = "__ocaml_interop_count_leaves_byte" "count_leaves"
"#
        );
        let implementation = root.render().unwrap();
        assert_eq!(interface.replace(" : sig\n", " = struct\n"), implementation);
    }

    #[test]
    fn test_errors_are_the_same_in_an_interface() {
        let mut root = Module::new();
        root.module("not_a_module", |_| ());
        assert_eq!(root.render_interface(), root.render());
        assert!(root.render_interface().is_err());
    }
}

mod shapes {
    use super::*;

    #[derive(OCamlDescriber)]
    struct Record {
        name: String,
        #[ocaml(as_ = "OCamlInt")]
        age: i64,
        #[ocaml(name = "type_")]
        r#type: Option<Vec<i32>>,
    }

    #[derive(OCamlDescriber)]
    struct SingleField {
        value: f64,
    }

    #[derive(OCamlDescriber)]
    struct Newtype(i64);

    #[derive(OCamlDescriber)]
    struct Pair(f64, bool);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct UserId(#[ocaml(as_ = "OCamlInt")] i64);

    #[derive(OCamlDescriber)]
    #[ocaml(name = "renamed")]
    enum Variant {
        Empty,
        One((String, bool)),
        Two(String, bool),
        Named {
            a: f64,
            b: Result<(), String>,
        },
        #[ocaml(name = "Other")]
        Last,
    }

    #[derive(OCamlDescriber)]
    #[ocaml(polymorphic_variant)]
    enum Polymorphic {
        Empty,
        One(String),
        Two(String, bool),
        #[ocaml(tag = "named")]
        Named {
            a: f64,
            b: bool,
        },
    }

    #[derive(OCamlDescriber)]
    struct Token;

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Generic<A: Clone, B: Clone> {
        a: A,
        list: Vec<(A, B)>,
        nested: Option<Box<Generic<B, A>>>,
    }

    #[test]
    fn test_declarations() {
        let code = render(|root| {
            root.ty::<Record>()
                .ty::<SingleField>()
                .ty::<Newtype>()
                .ty::<Pair>()
                .ty::<UserId>()
                .ty::<Variant>()
                .ty::<Polymorphic>()
                .ty::<Token>()
                .ty::<Generic<f64, String>>();
        });
        assert_eq!(
            code,
            "\
type record = {
  name : string;
  age : int;
  type_ : int32 list option;
}
type single_field = {
  value : float;
} [@@boxed]
type newtype =
  | Newtype of int64 [@@boxed]
type pair = (float * bool)
type user_id = int
type renamed =
  | Empty
  | One of (string * bool)
  | Two of string * bool
  | Named of { a : float; b : (unit, string) result }
  | Other
type polymorphic = [
  | `Empty
  | `One of string
  | `Two of (string * bool)
  | `named of (float * bool)
]
type token
type ('a, 'b) generic = {
  a : 'a;
  list : ('a * 'b) list;
  nested : ('b, 'a) generic option;
}
"
        );
    }
}

mod builtin_types {
    use super::*;

    // Not described, because OCaml only has pointers to its values
    struct Counter;

    struct OCamlDate;

    impl OCamlDescriber for OCamlDate {
        fn describe() -> TypeExpr {
            TypeExpr::named("Calendar.Date.t")
        }
    }

    #[ocaml_interop::export]
    pub fn arrays(
        cr: &mut OCamlRuntime,
        _floats: OCaml<Array1<f64>>,
        _bytes: OCaml<Array1<u8>>,
        _natives: OCaml<Array1<isize>>,
    ) -> OCaml<DynBox<Counter>> {
        OCaml::box_value(cr, Counter)
    }

    #[ocaml_interop::export]
    pub fn others(
        _cr: &mut OCamlRuntime,
        _date: OCaml<OCamlDate>,
        _function: OCaml<fn(OCamlInt, (String, bool)) -> OCamlFloat>,
    ) {
    }

    #[ocaml_interop::export]
    pub fn boxes(
        _cr: &mut OCamlRuntime,
        _counter: OCaml<DynBox<Counter>>,
        _strings: OCaml<DynBox<Mutex<String>>>,
        _numbers: OCaml<DynBox<Mutex<u8>>>,
    ) {
    }

    #[test]
    fn test_boxed_rust_values() {
        let error = render_error(|root| {
            root.external(signature!(boxes));
        });
        assert_error(&error, &["two types", "`mutex`", "ty_as"]);

        let code = render(|root| {
            root.ty_as::<DynBox<Mutex<String>>>("strings")
                .external(signature!(boxes));
        });
        assert_eq!(
            code,
            "\
type counter
type mutex
type strings
external boxes : counter -> strings -> mutex -> unit = \"boxes\"
"
        );
    }

    // The types of the fields only have to be described if there is no `as_`
    #[derive(ToOCaml, OCamlDescriber)]
    struct Failure<T: std::str::FromStr>
    where
        T::Err: ToOCaml<String>,
    {
        input: String,
        #[ocaml(as_ = "String")]
        error: T::Err,
    }

    #[derive(OCamlDescriber)]
    struct Date(i64);

    impl std::str::FromStr for Date {
        type Err = String;

        fn from_str(_: &str) -> Result<Self, String> {
            unimplemented!("only the type of the error is used")
        }
    }

    #[test]
    fn test_fields_with_a_different_type() {
        let code = render(|root| {
            root.ty::<Failure<Date>>();
        });
        assert!(code.contains("type 'a failure = {"), "{code}");
        assert!(code.contains("error : string;"), "{code}");
    }

    // Each instance would need a different abstract type
    #[derive(OCamlDescriber)]
    struct Named<T: 'static> {
        name: String,
        #[ocaml(as_ = "DynBox<Mutex<T>>")]
        value: BoxRoot<DynBox<Mutex<T>>>,
    }

    struct WrongName;

    impl OCamlDescriber for WrongName {
        fn describe() -> TypeExpr {
            TypeExpr::named("int * int")
        }
    }

    #[derive(OCamlDescriber)]
    struct WithWrongName {
        #[ocaml(as_ = "OCamlList<WrongName>")]
        pairs: Vec<(i64, i64)>,
    }

    #[test]
    fn test_types_that_cannot_be_described() {
        let error = render_error(|root| {
            root.ty::<Named<String>>();
        });
        assert_error(
            &error,
            &["`value`", "`named`", "`DynBox` of a type parameter"],
        );

        let error = render_error(|root| {
            root.ty::<WithWrongName>();
        });
        assert_error(&error, &["`pairs`", "`int * int`", "tuples"]);
    }

    #[test]
    fn test_builtin_types() {
        let code = render(|root| {
            root.external(signature!(arrays))
                .external(signature!(others));
        });
        assert_eq!(
            code,
            "\
type counter
external arrays : \
             (float, Bigarray.float64_elt, Bigarray.c_layout) Bigarray.Array1.t -> \
             (int, Bigarray.int8_unsigned_elt, Bigarray.c_layout) Bigarray.Array1.t -> \
             (nativeint, Bigarray.nativeint_elt, Bigarray.c_layout) Bigarray.Array1.t -> \
             counter = \"arrays\"
external others : Calendar.Date.t -> (int -> (string * bool) -> float) -> unit = \"others\"
"
        );
    }
}

mod functions {
    use super::*;

    mod inner {
        use super::*;

        #[ocaml_interop::export]
        pub fn rust_is_positive(_cr: &mut OCamlRuntime, number: f64, _text: OCaml<String>) -> bool {
            number > 0.0
        }
    }

    #[ocaml_interop::export(noalloc, bytecode = "rust_sum_byte")]
    pub fn rust_sum(_cr: &OCamlRuntime, a: i32, b: i64, c: isize) -> i64 {
        i64::from(a) + b + c as i64
    }

    #[ocaml_interop::export]
    pub fn rust_many(
        _cr: &mut OCamlRuntime,
        _a: OCaml<()>,
        _b: OCaml<()>,
        _c: OCaml<()>,
        _d: OCaml<()>,
        _e: OCaml<()>,
        _f: OCaml<()>,
    ) {
    }

    #[test]
    fn test_externals() {
        let code = render(|root| {
            root.external(signature!(rust_many))
                .external_as("sum", signature!(rust_sum))
                .external_as("is_positive", signature!(inner::rust_is_positive));
        });
        assert_eq!(
            code,
            "\
external rust_many : unit -> unit -> unit -> unit -> unit -> unit -> unit = \
             \"__ocaml_interop_rust_many_byte\" \"rust_many\"
external sum : (int32 [@unboxed]) -> (int64 [@unboxed]) -> (int [@untagged]) -> \
             (int64 [@unboxed]) = \"rust_sum_byte\" \"rust_sum\" [@@noalloc]
external is_positive : (float [@unboxed]) -> string -> (bool [@untagged]) = \
             \"__ocaml_interop_rust_is_positive_byte\" \"rust_is_positive\"
"
        );
    }

    #[ocaml_interop::export]
    pub fn returns_function(
        _cr: &mut OCamlRuntime,
        function: OCaml<fn(OCamlInt) -> OCamlInt>,
    ) -> OCaml<fn(OCamlInt) -> OCamlInt> {
        function
    }

    struct Opaque;

    #[ocaml_interop::export]
    pub fn uses_opaque(_cr: &mut OCamlRuntime, _value: OCaml<Option<Opaque>>) {}

    #[ocaml_interop::export]
    pub fn method(_cr: &mut OCamlRuntime, _unit: OCaml<()>) {}

    #[test]
    fn test_invalid_functions() {
        let error = render_error(|root| {
            root.external(signature!(returns_function));
        });
        assert_error(&error, &["`returns_function`", "transparent"]);

        let error = render_error(|root| {
            root.external(signature!(uses_opaque));
        });
        assert_error(&error, &["`uses_opaque`", "::Opaque", "OCamlDescriber"]);

        let error = render_error(|root| {
            root.external(signature!(method));
        });
        assert_error(&error, &["`method`", "keyword", "external_as"]);

        let error = render_error(|root| {
            root.external(signature!(rust_many))
                .external_as("rust_many", signature!(rust_sum));
        });
        assert_error(&error, &["two functions", "`rust_many`"]);
    }
}

/// The names that the exported functions have in common with other items can be used by both
mod shared_names {
    use super::*;

    mod nap {
        #[ocaml_interop::export]
        pub fn nap(_cr: &mut ocaml_interop::OCamlRuntime, _unit: ocaml_interop::OCaml<()>) {}
    }
    #[allow(unused_imports)]
    pub use nap::nap;

    #[ocaml_interop::export]
    pub fn ocaml_interop_bindgen(_cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
        let modules = [ocaml_interop_bindgen::Module::new()];
        OCaml::of_i32(modules.len() as i32)
    }

    #[ocaml_interop::export(noalloc)]
    pub fn f64(_cr: &OCamlRuntime, value: f64) -> f64 {
        value.max(f64::EPSILON)
    }

    #[allow(non_camel_case_types)]
    #[derive(OCamlDescriber)]
    struct counter {
        value: bool,
    }

    #[ocaml_interop::export]
    pub fn counter(_cr: &mut OCamlRuntime, value: OCaml<counter>) -> OCaml<counter> {
        value
    }

    #[test]
    fn test_functions_with_the_name_of_other_items() {
        let code = render(|root| {
            root.external(signature!(nap::nap))
                .external(signature!(ocaml_interop_bindgen))
                .external(signature!(f64))
                .external(signature!(counter));
        });
        assert!(
            code.contains("external counter : counter -> counter ="),
            "{code}"
        );
    }
}

/// The Rust type and the OCaml type are not always the same
mod markers {
    use super::*;
    use ocaml_interop::describe::OCamlVar;

    struct OCamlPerson;

    #[derive(ToOCaml, FromOCaml, OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(as_ = "OCamlPerson")]
    struct Person {
        name: String,
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "OCamlPerson")]
    struct PersonRef<'a> {
        #[ocaml(as_ = "String")]
        name: &'a str,
    }

    #[derive(ToOCaml, OCamlDescriber)]
    struct Page<T>
    where
        T: DefaultOCamlMapping + ToOCaml<T::OCamlType>,
    {
        title: String,
        items: Vec<T>,
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "Page")]
    struct PageRef<'a, T>
    where
        T: DefaultOCamlMapping + ToOCaml<T::OCamlType>,
    {
        #[ocaml(as_ = "String")]
        title: &'a str,
        items: Vec<T>,
    }

    #[ocaml_interop::export]
    pub fn list_people(cr: &mut OCamlRuntime, _person: OCaml<OCamlPerson>) -> OCaml<Page<Person>> {
        let page = PageRef::<Person> {
            title: "People",
            items: Vec::new(),
        };
        page.to_ocaml(cr)
    }

    trait Label {}

    impl<const NAME: char> Label for OCamlVar<NAME> {}

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Tree<T: Label + Default + std::fmt::Display> {
        label: T,
        children: Vec<Tree<T>>,
    }

    impl Label for String {}

    #[test]
    fn test_types_with_a_marker() {
        let code = render(|root| {
            root.external(signature!(list_people)).ty::<Tree<String>>();
        });
        assert!(code.contains("type person = {"), "{code}");
        assert!(code.contains(": person -> person page ="), "{code}");
        assert!(code.contains("children : 'a tree list;"), "{code}");
    }
}

mod dependencies {
    use super::*;

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Leaf {
        value: f64,
        weight: bool,
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Tree {
        leaf: Leaf,
        children: Forest,
        parent: Option<Box<Self>>,
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    enum Forest {
        Empty,
        Trees(Vec<Tree>),
    }

    #[derive(ToOCaml, FromOCaml, OCamlDescriber)]
    struct Person {
        name: String,
        age: i64,
    }

    #[ocaml_interop::export]
    pub fn rust_grow(
        _cr: &mut OCamlRuntime,
        _tree: OCaml<Tree>,
        _people: OCaml<OCamlList<Person>>,
    ) {
    }

    #[test]
    fn test_types_go_before_their_uses() {
        // In the order in which they are needed, although they were not declared explicitly
        let implicit = render(|root| {
            root.external(signature!(rust_grow));
        });
        let explicit = render(|root| {
            root.external(signature!(rust_grow))
                .ty::<Forest>()
                .ty::<Person>()
                .ty::<Tree>()
                .ty::<Leaf>();
        });
        for code in [&implicit, &explicit] {
            let position = |text| {
                code.find(text)
                    .unwrap_or_else(|| panic!("no `{text}`: {code}"))
            };
            assert!(position("type leaf = {") < position("tree = {"), "{code}");
            assert!(
                position("tree = {") < position("external rust_grow"),
                "{code}"
            );
            assert!(
                position("type person = {") < position("external rust_grow"),
                "{code}"
            );
            let is_group = (code.contains("type tree = {") && code.contains("and forest ="))
                || (code.contains("type forest =") && code.contains("and tree = {"));
            assert!(is_group, "{code}");
        }
    }

    #[test]
    fn test_modules_go_before_their_uses() {
        let code = render(|root| {
            root.module("Functions", |functions| {
                functions.external(signature!(rust_grow));
            })
            .module("Trees", |trees| {
                trees.ty::<Tree>().ty::<Forest>().module("Parts", |parts| {
                    parts.ty::<Leaf>();
                });
            });
        });
        assert_eq!(
            code,
            "\
type person = {
  name : string;
  age : int64;
}
module Trees = struct
  module Parts = struct
    type leaf = {
      value : float;
      weight : bool;
    }
  end
  [@@@ocaml.warning \"-30\"]
  type tree = {
    leaf : Parts.leaf;
    children : forest;
    parent : tree option;
  }
  and forest =
    | Empty
    | Trees of tree list
end
module Functions = struct
  external rust_grow : Trees.tree -> person list -> unit = \"rust_grow\"
end
"
        );
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Even {
        next: Option<Box<Odd>>,
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Odd {
        next: Option<Box<Even>>,
    }

    #[test]
    fn test_the_warning_is_disabled_only_once() {
        let count = |code: String| code.matches("[@@@ocaml.warning").count();

        // It applies to the rest of the module and to the ones inside of it, but not to the others
        let in_one_module = render(|root| {
            root.ty::<Tree>().ty::<Even>();
        });
        assert_eq!(count(in_one_module), 1);
        let in_two_modules = render(|root| {
            root.module("Trees", |trees| {
                trees.ty::<Tree>().ty::<Forest>();
            })
            .module("Numbers", |numbers| {
                numbers.ty::<Even>().ty::<Odd>();
            });
        });
        assert_eq!(count(in_two_modules), 2);
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Node(i64, Option<Box<Node>>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Values(Vec<Value>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum Value {
        Number(f64),
        List(Values),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum JsonNode<T> {
        Text(String),
        List(Vec<T>),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Json(Box<JsonNode<Json>>);

    #[test]
    fn test_recursive_aliases() {
        let error = render_error(|root| {
            root.ty::<Node>();
        });
        assert_error(&error, &["`node`", "recursive", "named fields"]);

        // This one is valid, because the recursion goes through the variant
        let code = render(|root| {
            root.ty::<Values>();
        });
        assert!(
            code.contains("= value list") && code.contains("| `List of values"),
            "{code}"
        );
        let code = render(|root| {
            root.ty::<Json>();
        });
        assert!(code.contains("type json = json json_node"), "{code}");
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum Regular<A, B> {
        Leaf(A),
        Next(Vec<Regular<A, B>>),
        Other(Middle<A, B>),
        Last(B),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Middle<A, B>(Box<Regular<A, B>>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum Swapped<A, B> {
        Leaf(A),
        Next(Box<Swapped<B, A>>),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum Indirect<A> {
        Leaf(A),
        Next(IndirectAlias<A>),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct IndirectAlias<A>(Vec<Indirect<Option<A>>>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum ThroughRecord<A> {
        Leaf(A),
        Next(Box<RecordOfVariant<A>>),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct RecordOfVariant<A> {
        value: ThroughRecord<Option<A>>,
    }

    #[test]
    fn test_polymorphic_variants_with_other_parameters() {
        render(|root| {
            root.ty::<Regular<String, bool>>()
                .ty::<ThroughRecord<String>>();
        });

        let error = render_error(|root| {
            root.ty::<Swapped<String, bool>>();
        });
        assert_error(&error, &["`swapped`", "polymorphic variants", "parameters"]);
        let error = render_error(|root| {
            root.ty::<Indirect<String>>();
        });
        assert_error(&error, &["`indirect", "polymorphic variants", "parameters"]);
        // Here it is only an alias what is used with other parameters
        let error = render_error(|root| {
            root.ty::<Pair<String, bool>>();
        });
        assert_error(&error, &["`pair`", "polymorphic variants", "parameters"]);
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Pair<A, B>(PairTag<A>, B);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(polymorphic_variant)]
    enum PairTag<A> {
        Leaf(A),
        Node(Box<Pair<A, i64>>),
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Page<T> {
        items: Vec<T>,
        next: Option<Box<Page<T>>>,
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Author {
        notes: Page<String>,
    }

    #[test]
    fn test_instance_of_a_generic_type_is_not_used() {
        // The declaration of `page` doesn't use `author`
        let code = render(|root| {
            root.module("Pages", |pages| {
                pages.ty::<Page<Author>>();
            })
            .ty::<Author>();
        });
        assert!(code.contains("notes : string Pages.page;"), "{code}");

        let code = render(|root| {
            root.ty::<Page<Author>>();
        });
        assert!(!code.contains("author"), "{code}");
    }

    #[test]
    fn test_recursion_between_modules_is_rejected() {
        let error = render_error(|root| {
            root.module("A", |a| {
                a.ty::<Tree>();
            })
            .module("B", |b| {
                b.ty::<Forest>();
            });
        });
        assert_error(&error, &["`A`", "`B`", "in the same module"]);

        // Nothing is recursive here, but `tree` is not where the user expects
        let error = render_error(|root| {
            root.module("A", |a| {
                a.ty::<Leaf>().external(signature!(rust_grow));
            });
        });
        assert_error(&error, &["`A`", "`tree`", "outermost module", "Use `ty`"]);
    }
}

mod names {
    use super::*;

    mod other {
        #[derive(super::OCamlDescriber)]
        pub struct Person {
            pub id: String,
        }
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Person {
        name: String,
    }

    #[ocaml_interop::export]
    pub fn compare_people(_cr: &mut OCamlRuntime, _a: OCaml<Person>, _b: OCaml<other::Person>) {}

    #[derive(OCamlDescriber)]
    struct RepeatedField {
        a: bool,
        #[ocaml(name = "a")]
        b: bool,
    }

    #[derive(OCamlDescriber)]
    enum RepeatedConstructor {
        A,
        #[ocaml(name = "A")]
        B,
    }

    // OCaml rejects these two names together, because their hash is the same one
    #[derive(OCamlDescriber)]
    #[ocaml(polymorphic_variant)]
    enum RepeatedTag {
        #[ocaml(tag = "thweqzm")]
        A,
        #[ocaml(tag = "htekgvc")]
        B,
    }

    #[test]
    fn test_repeated_names_in_a_type() {
        let error = render_error(|root| {
            root.ty::<RepeatedField>();
        });
        assert_error(&error, &["`repeated_field`", "two fields", "`a`"]);
        let error = render_error(|root| {
            root.ty::<RepeatedConstructor>();
        });
        assert_error(
            &error,
            &["`repeated_constructor`", "two constructors", "`A`"],
        );
        let error = render_error(|root| {
            root.ty::<RepeatedTag>();
        });
        assert_error(
            &error,
            &["`repeated_tag`", "`thweqzm`", "`htekgvc`", "tag = "],
        );
    }

    #[test]
    fn test_types_with_the_same_name() {
        let code = render(|root| {
            root.module("A", |a| {
                a.ty::<Person>();
            })
            .module("B", |b| {
                b.ty::<other::Person>().external(signature!(compare_people));
            });
        });
        assert!(
            code.contains("external compare_people : A.person -> person ->"),
            "{code}"
        );

        let error = render_error(|root| {
            root.external(signature!(compare_people));
        });
        assert_error(&error, &["two types", "`person`", "#[ocaml(name"]);

        // From inside of `Inner` there is no way to use the one of `Outer`
        let error = render_error(|root| {
            root.module("Outer", |outer| {
                outer.ty::<Person>().module("Inner", |inner| {
                    inner
                        .ty::<other::Person>()
                        .external(signature!(compare_people));
                });
            });
        });
        assert_error(&error, &["`compare_people`", "`person`", "closer"]);

        let error = render_error(|root| {
            root.ty::<Person>().module("Inner", |inner| {
                inner.ty::<Person>();
            });
        });
        assert_error(&error, &["`person`", "more than once"]);
    }

    #[derive(OCamlDescriber)]
    struct UsesPerson {
        person: Person,
    }

    #[test]
    fn test_order_with_names_of_outer_modules() {
        // `uses_person` has to be before the module and the type that hide the ones that it uses
        let with_module = |is_module_first: bool| {
            render(|root| {
                root.module("A", |a| {
                    a.ty::<Person>();
                })
                .module("B", |b| {
                    let define_module = |b: &mut Module| {
                        b.module("A", |a| {
                            a.ty::<other::Person>();
                        });
                    };
                    if is_module_first {
                        define_module(b);
                    }
                    b.ty::<UsesPerson>();
                    if !is_module_first {
                        define_module(b);
                    }
                });
            })
        };
        assert!(with_module(true).contains("person : A.person;"));
        assert_eq!(with_module(true), with_module(false));

        let with_type = render(|root| {
            root.ty::<Person>().module("B", |b| {
                b.ty::<other::Person>().ty::<UsesPerson>();
            });
        });
        let position = |text| with_type.find(text).unwrap_or(usize::MAX);
        assert!(position("person : person;") < position("id : string;"));

        // There is no order for these ones
        let error = render_error(|root| {
            root.ty::<Person>().module("B", |b| {
                b.ty::<other::Person>().external(signature!(compare_people));
            });
        });
        assert_error(
            &error,
            &["`compare_people`", "another type", "#[ocaml(name"],
        );
        let error = render_error(|root| {
            root.module("A", |a| {
                a.ty::<Person>();
            })
            .module("B", |b| {
                b.module("A", |a| {
                    a.ty::<other::Person>();
                })
                .external(signature!(compare_people));
            });
        });
        // Here it is the module what has to be renamed
        assert_error(
            &error,
            &["`compare_people`", "`A.person`", "another module `A`"],
        );
    }

    #[derive(OCamlDescriber)]
    #[ocaml(name = "string")]
    struct Shadowing {
        text: String,
    }

    #[derive(OCamlDescriber)]
    struct WithOwner {
        #[ocaml(as_ = "Array1<u8>")]
        data: Vec<u8>,
        owner: Person,
    }

    #[derive(OCamlDescriber)]
    struct WithBigarray {
        #[ocaml(as_ = "Array1<u8>")]
        data: Vec<u8>,
        size: i64,
    }

    #[derive(OCamlDescriber)]
    #[ocaml(name = "result")]
    struct TestResult {
        passed: bool,
    }

    #[ocaml_interop::export]
    pub fn check(_cr: &mut OCamlRuntime, _value: OCaml<Result<String, String>>) {}

    #[ocaml_interop::export]
    pub fn draw(_cr: &mut OCamlRuntime, _people: OCaml<OCamlUniformArray<Person>>) {}

    #[test]
    fn test_order_with_builtin_types() {
        // The array is not a `Base.Uniform_array.t`, so it doesn't matter that the module hides it
        let code = render(|root| {
            root.ty::<TestResult>()
                .external(signature!(check))
                .module("Base", |base| {
                    base.ty::<Person>();
                })
                .external(signature!(draw));
        });
        let position = |text| code.find(text).unwrap_or(usize::MAX);
        assert!(
            position("external check") < position("type result = {"),
            "{code}"
        );
        assert!(code.contains("draw : Base.person array ->"), "{code}");
    }

    struct OCamlStringMap;

    impl OCamlDescriber for OCamlStringMap {
        fn describe() -> TypeExpr {
            TypeExpr::named_with("Map.Make(String).t", [TypeExpr::named("int")])
        }
    }

    #[derive(OCamlDescriber)]
    struct WithMap {
        #[ocaml(as_ = "OCamlStringMap")]
        ages: Vec<(String, i64)>,
        owner: Person,
    }

    #[test]
    fn test_types_from_functors() {
        let code = render(|root| {
            root.ty::<WithMap>();
        });
        assert!(code.contains("ages : int Map.Make(String).t;"), "{code}");

        let error = render_error(|root| {
            root.module("String", |module| {
                module.ty::<Person>();
            })
            .ty::<WithMap>();
        });
        assert_error(&error, &["`ages`", "another module", "`String`"]);
    }

    #[test]
    fn test_builtin_types_are_not_shadowed() {
        let error = render_error(|root| {
            root.ty::<Shadowing>();
        });
        assert_error(&error, &["`text`", "`string`", "#[ocaml(name"]);

        let error = render_error(|root| {
            root.module("Bigarray", |module| {
                module.ty::<Person>();
            })
            .ty::<WithOwner>();
        });
        assert_error(&error, &["`data`", "`Bigarray.", "another module"]);

        // This is valid if they are in the right order
        let code = render(|root| {
            root.module("Bigarray", |module| {
                module.ty::<Person>();
            })
            .ty::<WithBigarray>();
        });
        assert!(code.starts_with("type with_bigarray = {"), "{code}");
    }

    #[derive(OCamlDescriber)]
    struct Keyword {
        r#type: String,
    }

    #[derive(OCamlDescriber)]
    enum Lowercase {
        #[ocaml(name = "first")]
        First,
    }

    #[derive(OCamlDescriber)]
    struct Unicode {
        año: i64,
    }

    #[test]
    fn test_invalid_names() {
        let error = render_error(|root| {
            root.ty::<Keyword>();
        });
        assert_error(
            &error,
            &["`keyword`", "`type`", "keyword in OCaml", "#[ocaml(name"],
        );

        let error = render_error(|root| {
            root.ty::<Lowercase>();
        });
        assert_error(&error, &["`lowercase`", "`first`", "uppercase"]);

        let error = render_error(|root| {
            root.ty::<Unicode>();
        });
        assert_error(&error, &["`unicode`", "`año`", "ASCII"]);

        let error = render_error(|root| {
            root.module("types", |_| {});
        });
        assert_error(&error, &["module", "`types`", "uppercase"]);

        let error = render_error(|root| {
            root.module("A", |_| {}).module("A", |_| {});
        });
        assert_error(&error, &["`A`", "more than once"]);
    }

    #[test]
    fn test_only_described_types_are_declared() {
        let error = render_error(|root| {
            root.ty::<OCamlInt>();
        });
        assert_error(&error, &["`isize`", "already"]);
        let error = render_error(|root| {
            root.ty::<Vec<Person>>();
        });
        assert_error(&error, &["Vec<", "Person>`", "already"]);
    }
}

/// The derive macros don't generate any of these, but the types of `describe` are public.
mod written_by_hand {
    use super::*;
    use ocaml_interop::describe::{
        Constructor, ConstructorArgs, Field, Passing, Signature, SignatureType, TypeBody, TypeDecl,
        TypeDeclRef,
    };

    struct Id;

    fn render_type(decl: fn() -> TypeDecl, args: Vec<TypeExpr>) -> Result<String, String> {
        render_function(vec![TypeExpr::declared(TypeDeclRef::new::<Id>(decl), args)])
    }

    fn render_function(params: Vec<TypeExpr>) -> Result<String, String> {
        let value = |ty| SignatureType::new(ty, Passing::Value);
        let params = params.into_iter().map(value).collect();
        let signature = Signature::new("f", params, value(TypeExpr::named("unit")));
        let mut root = Module::new();
        // The modules inside are checked too
        root.module("Functions", |functions| {
            functions.external(signature);
        });
        root.render().map_err(|error| error.to_string())
    }

    fn decl(params: &[char], body: TypeBody) -> TypeDecl {
        TypeDecl::new("t", params.to_vec(), body)
    }

    fn int() -> TypeExpr {
        TypeExpr::named("int")
    }

    #[test]
    fn test_valid_descriptions() {
        let code = render_type(
            || decl(&['x'], TypeBody::Alias(TypeExpr::Var('x'))),
            vec![int()],
        );
        assert_eq!(
            code.unwrap(),
            "\
type 'x t = 'x
module Functions = struct
  external f : int t -> unit = \"f\"
end
"
        );
    }

    #[test]
    fn test_number_of_parameters() {
        for args in [vec![], vec![int(), int()]] {
            let error = render_type(|| decl(&['a'], TypeBody::Alias(TypeExpr::Var('a'))), args);
            assert_error(
                &error.unwrap_err(),
                &["function `f`", "`t` has 1 parameters"],
            );
        }
        // In the declaration of a type
        let error = render_type(
            || {
                let same = TypeDeclRef::new::<Id>(|| unreachable!("it is the same type"));
                let field = Field::new("next", TypeExpr::declared(same, vec![]));
                decl(&['a'], TypeBody::record(vec![field], vec![]))
            },
            vec![int()],
        );
        assert_error(&error.unwrap_err(), &["type `t`", "it is used with 0"]);
    }

    #[test]
    fn test_type_variables() {
        let cases: [fn() -> TypeDecl; 3] = [
            || decl(&['a', 'a'], TypeBody::Abstract),
            || decl(&['A', 'b'], TypeBody::Abstract),
            || decl(&['a', 'b'], TypeBody::Alias(TypeExpr::Var('c'))),
        ];
        for (decl, name) in cases.into_iter().zip(["'a", "'A", "'c"]) {
            let error = render_type(decl, vec![int(), int()]).unwrap_err();
            assert_error(&error, &["type `t`", name]);
        }
    }

    #[test]
    fn test_empty_types() {
        let cases: [fn() -> TypeDecl; 4] = [
            || decl(&[], TypeBody::record(vec![], vec![])),
            || decl(&[], TypeBody::Variant(vec![])),
            || decl(&[], TypeBody::PolymorphicVariant(vec![])),
            || {
                let constructor = Constructor::new("A", ConstructorArgs::Record(vec![]));
                decl(&[], TypeBody::Variant(vec![constructor]))
            },
        ];
        for decl in cases {
            let error = render_type(decl, vec![]).unwrap_err();
            assert_error(&error, &["type `t`", "TypeBody::Abstract"]);
        }
    }

    #[test]
    fn test_invalid_types_in_functions() {
        let error = render_function(vec![]).unwrap_err();
        assert_error(&error, &["function `f`", "no parameters"]);

        for types in [vec![], vec![int()]] {
            let error = render_function(vec![TypeExpr::Tuple(types)]).unwrap_err();
            assert_error(&error, &["function `f`", "tuple"]);
        }

        let function = TypeExpr::function(vec![], int());
        let error = render_function(vec![TypeExpr::named_with("list", [function])]).unwrap_err();
        assert_error(&error, &["function `f`", "at least one parameter"]);
    }
}

mod floats {
    use super::*;
    use std::marker::PhantomData;

    #[derive(ToOCaml, OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Meters(f64);

    #[derive(ToOCaml, OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Wrapper<T>(T)
    where
        T: DefaultOCamlMapping + ToOCaml<<T as DefaultOCamlMapping>::OCamlType>;

    #[derive(ToOCaml, OCamlDescriber)]
    struct AllFloats {
        x: f64,
        y: Meters,
        z: Wrapper<Meters>,
    }

    /// The conversions could be implemented by hand, but the description says that it is a `float`
    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Seconds(f64);

    unsafe impl ToOCaml<Seconds> for Seconds {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, Seconds> {
            let value: OCaml<OCamlFloat> = self.0.to_ocaml(cr);
            unsafe { value.cast() }
        }
    }

    #[derive(ToOCaml, OCamlDescriber)]
    #[ocaml(transparent, as_ = "OCamlAlias")]
    struct Alias<T: DefaultOCamlMapping + ToOCaml<<T as DefaultOCamlMapping>::OCamlType>>(T);

    #[derive(DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct OCamlAlias<T>(#[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")] PhantomData<T>);

    #[derive(ToOCaml, OCamlDescriber)]
    struct DescribedFloats {
        seconds: Seconds,
        #[ocaml(as_ = "OCamlAlias<f64>")]
        alias: Alias<f64>,
    }

    // The descriptions don't need the constraints that the conversions need
    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Same<T>(#[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")] T);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Items<T>(#[ocaml(as_ = "OCamlList<<T as DefaultOCamlMapping>::OCamlType>")] Vec<T>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct First<A, B>(#[ocaml(as_ = "A")] PhantomData<(A, B)>);

    // Only `T` needs a mapping
    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Labeled<T, L>(
        #[ocaml(as_ = "First<<T as DefaultOCamlMapping>::OCamlType, L>")] PhantomData<(T, L)>,
    );

    #[derive(OCamlDescriber)]
    struct WithLabel {
        #[ocaml(as_ = "Labeled<f64, OCamlFloat>")]
        labeled: f64,
    }

    #[derive(OCamlDescriber)]
    struct OnlyDescribed {
        same: Same<f64>,
    }

    #[derive(OCamlDescriber)]
    struct WithItems {
        items: Items<f64>,
    }

    #[test]
    fn test_layout_of_float_records() {
        let code = render(|root| {
            root.ty::<AllFloats>()
                .ty::<DescribedFloats>()
                .ty::<OnlyDescribed>()
                .ty::<WithItems>()
                .ty::<WithLabel>();
        });
        for field in [
            "z : meters wrapper;",
            "seconds : seconds;",
            "alias : float alias;",
            "same : float same;",
            "items : float items;",
            "labeled : (float, float) labeled;",
        ] {
            assert!(code.contains(field), "`{field}` is not in {code}");
        }
    }

    /// The derive macros can't know that this is an alias of `float`
    struct Celsius(f64);

    impl OCamlDescriber for Celsius {
        fn describe() -> TypeExpr {
            TypeExpr::named("float")
        }
    }

    impl DefaultOCamlMapping for Celsius {
        type OCamlType = Self;
    }

    unsafe impl ToOCaml<Celsius> for Celsius {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, Celsius> {
            let value: OCaml<OCamlFloat> = self.0.to_ocaml(cr);
            unsafe { value.cast() }
        }
    }

    #[derive(ToOCaml, OCamlDescriber)]
    struct Weather {
        temperature: Celsius,
    }

    #[derive(OCamlDescriber)]
    struct DescribedWeather {
        temperature: Celsius,
    }

    // The conversions know that this is a record of floats, but OCaml doesn't
    #[derive(ToOCaml, OCamlDescriber)]
    struct AlwaysFloats<T: DefaultOCamlMapping<OCamlType = OCamlFloat> + ToOCaml<OCamlFloat>> {
        x: T,
        y: T,
    }

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Id<T>(#[ocaml(as_ = "OCamlFloat")] PhantomData<T>);

    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct BodyId(Id<Body>);

    // The types are declared together, so OCaml doesn't know that `body_id` is a `float`
    #[derive(OCamlDescriber, DefaultOCamlMapping)]
    struct Body {
        id: BodyId,
        mass: f64,
    }

    #[test]
    fn test_different_layouts_are_rejected() {
        for (name, error) in [
            (
                "`weather`",
                render_error(|root| {
                    root.ty::<Weather>();
                }),
            ),
            (
                "`described_weather`",
                render_error(|root| {
                    root.ty::<DescribedWeather>();
                }),
            ),
            (
                "`always_floats`",
                render_error(|root| {
                    root.ty::<AlwaysFloats<f64>>();
                }),
            ),
            (
                "`body`",
                render_error(|root| {
                    root.ty::<Body>();
                }),
            ),
        ] {
            assert_error(&error, &[name, "layouts", "OCamlFloat", "transparent"]);
        }
    }

    #[derive(ToOCaml, OCamlDescriber)]
    struct ExplicitFloats<T: ToOCaml<OCamlFloat>> {
        #[ocaml(as_ = "OCamlFloat")]
        x: T,
    }

    #[test]
    fn test_layout_of_generic_float_records() {
        let code = render(|root| {
            root.ty::<ExplicitFloats<f64>>();
        });
        assert!(code.contains("x : float;"), "{code}");
    }

    #[derive(DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct OCamlQuantity<T>(#[ocaml(as_ = "OCamlFloat")] PhantomData<T>);

    // The type in `as_` is always a float, and the field only for some of the parameters
    #[derive(ToOCaml, OCamlDescriber)]
    #[ocaml(transparent, as_ = "OCamlQuantity")]
    struct Quantity<T: DefaultOCamlMapping + ToOCaml<<T as DefaultOCamlMapping>::OCamlType>>(T);

    struct OCamlUnbounded<T>(PhantomData<T>);

    // The description doesn't need to know the OCaml type of `T`
    #[derive(OCamlDescriber)]
    #[ocaml(transparent, as_ = "OCamlUnbounded")]
    struct Unbounded<T>(T);

    #[derive(ToOCaml, OCamlDescriber)]
    struct Quantities {
        #[ocaml(as_ = "OCamlQuantity<f64>")]
        mass: Quantity<f64>,
        volume: f64,
    }

    #[test]
    fn test_generic_aliases_that_depend_on_the_instance() {
        let code = render(|root| {
            root.ty::<Quantities>().ty::<Unbounded<f64>>();
        });
        assert!(code.contains("type 'a quantity = 'a"), "{code}");
        assert!(code.contains("mass : float quantity;"), "{code}");
        assert!(code.contains("type 'a unbounded = 'a"), "{code}");
    }

    #[derive(OCamlDescriber)]
    struct Arrays<T: DefaultOCamlMapping> {
        #[ocaml(as_ = "OCamlUniformArray<Wrapper<String>>")]
        strings: Vec<String>,
        #[ocaml(as_ = "OCamlUniformArray<OCamlUniformArray<(OCamlFloat, OCamlFloat)>>")]
        pairs: Vec<Vec<(f64, f64)>>,
        #[ocaml(as_ = "OCamlUniformArray<Wrapper<Meters>>")]
        meters: Vec<Meters>,
        #[ocaml(as_ = "OCamlUniformArray<T>")]
        any: Vec<T>,
        #[ocaml(as_ = "OCamlUniformArray<T::OCamlType>")]
        mapped: Vec<T>,
    }

    #[test]
    fn test_uniform_arrays() {
        let code = render(|root| {
            root.ty::<Arrays<String>>();
        });
        for field in [
            "strings : string wrapper array;",
            "pairs : (float * float) array array;",
            "meters : meters wrapper Base.Uniform_array.t;",
            "any : 'a Base.Uniform_array.t;",
            "mapped : 'a Base.Uniform_array.t;",
        ] {
            assert!(code.contains(field), "`{field}` is not in {code}");
        }
    }
}
