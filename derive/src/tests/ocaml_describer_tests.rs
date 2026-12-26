// SPDX-License-Identifier: MIT

//! Only the errors. What is generated is tested in the `ocaml-interop-bindgen` crate, together
//! with the OCaml code for it.

use crate::{
    from_ocaml,
    ocaml_describer::codegen::{expand_default_ocaml_mapping, expand_ocaml_describer},
    to_ocaml,
};
use quote::quote;

#[track_caller]
fn assert_error<T>(result: crate::common::Result<T>, expected: &str) {
    let error = result.err().expect("Expected an error").to_string();
    assert!(error.contains(expected), "Unexpected error: {error}");
}

#[test]
fn test_ocaml_describer_transparent_rejects_non_newtype() {
    let input = quote! {
        #[ocaml(transparent)]
        struct Wrapper {
            value: i32,
        }
    };
    assert_error(
        expand_ocaml_describer(input),
        "single-field tuple structs only",
    );
}

#[test]
fn test_ocaml_describer_rejects_const_parameters() {
    let input = quote! {
        struct Buffer<const N: usize>(String);
    };
    assert_error(expand_ocaml_describer(input), "const parameters");
}

// The name of a tag is part of the values, so `name` would be wrong for the conversions
#[test]
fn test_polymorphic_variants_reject_name() {
    let input = quote! {
        #[ocaml(polymorphic_variant)]
        enum Color {
            #[ocaml(name = "red")]
            Red,
        }
    };
    assert_error(expand_ocaml_describer(input.clone()), "tag = ");
    assert_error(to_ocaml::codegen::expand_to_ocaml(input.clone()), "tag = ");
    assert_error(from_ocaml::codegen::expand_from_ocaml(input), "tag = ");
}

// They are different types for each instance, but there is only one declaration in OCaml
#[test]
fn test_ocaml_describer_rejects_associated_types() {
    for ty in [
        quote! { T::Name },
        quote! { Vec<<T as Kind>::Name> },
        quote! { <Vec<T> as Kind>::Name },
    ] {
        let input = quote! {
            struct Page<T: Kind> {
                kind: #ty,
            }
        };
        assert_error(expand_ocaml_describer(input), "depends on a type parameter");
    }

    // The declaration doesn't use it
    let input = quote! {
        struct Page<T: Kind> {
            #[ocaml(as_ = "String")]
            kind: T::Name,
            #[ocaml(as_ = "OCamlList<<T as ocaml_interop::DefaultOCamlMapping>::OCamlType>")]
            items: Vec<T>,
        }
    };
    assert!(expand_ocaml_describer(input).is_ok());

    // It is a crate, not the parameter
    let input = quote! {
        struct Page<T> {
            kind: ::T::Name,
            item: T,
        }
    };
    let code = expand_ocaml_describer(input).unwrap().to_string();
    assert!(code.contains(":: T :: Name"), "{code}");

    // `Self` is always the same type
    let input = quote! {
        struct Page {
            kind: <Self as Kind>::Name,
        }
    };
    assert!(expand_ocaml_describer(input).is_ok());
}

#[test]
fn test_mapping_is_only_needed_for_the_parameters_that_use_it() {
    let bound = quote! { T: ::ocaml_interop::DefaultOCamlMapping }.to_string();
    for (as_type, needs_mapping) in [
        ("Tagged<T::OCamlType, L>", true),
        ("Tagged<<T as DefaultOCamlMapping>::OCamlType, L>", true),
        ("Tagged<L::OCamlType, T>", false),
        // It is a crate, not the parameter
        ("Tagged<::T::OCamlType, T>", false),
    ] {
        let input = quote! {
            #[ocaml(transparent)]
            struct Labeled<T, L>(#[ocaml(as_ = #as_type)] Label<T, L>);
        };
        let code = expand_default_ocaml_mapping(input).unwrap().to_string();
        assert_eq!(code.contains(&bound), needs_mapping, "{as_type}: {code}");
    }
}

#[test]
fn test_mapping_says_how_transparent_types_are_represented() {
    let expand = |input| expand_default_ocaml_mapping(input).unwrap().to_string();
    let names = ["DeclaredAlias", "KnownRepresentation"];

    let code = expand(quote! {
        #[ocaml(transparent)]
        struct Meters(f64);
    });
    assert!(names.iter().all(|name| code.contains(name)), "{code}");

    // The one in `as_` says it, or the type is not an alias
    for input in [
        quote! {
            #[ocaml(transparent, as_ = "OCamlFloat")]
            struct Meters(f64);
        },
        quote! { struct Meters(f64); },
        quote! { struct Point { x: f64 } },
    ] {
        let code = expand(input);
        assert!(!names.iter().any(|name| code.contains(name)), "{code}");
    }
}

#[test]
fn test_ocaml_describer_rejects_names_that_are_not_constructors() {
    let input = quote! { struct Año(i64); };
    assert_error(expand_ocaml_describer(input), "Rename the type");
    let input = quote! {
        #[ocaml(transparent)]
        struct Año(i64);
    };
    assert!(expand_ocaml_describer(input).is_ok());
}

#[test]
fn test_ocaml_type_derives_everything() {
    let input = quote! {
        #[ocaml(as_ = "OCamlPerson")]
        struct Person {
            name: String,
        }
    };
    let expected = [
        to_ocaml::codegen::expand_to_ocaml(input.clone()).unwrap(),
        from_ocaml::codegen::expand_from_ocaml(input.clone()).unwrap(),
        expand_default_ocaml_mapping(input.clone()).unwrap(),
        expand_ocaml_describer(input.clone()).unwrap(),
    ];
    assert_eq!(
        crate::expand_ocaml_type(input).unwrap().to_string(),
        quote! { #(#expected)* }.to_string()
    );

    let invalid = quote! {
        #[ocaml(transparent)]
        struct Wrapper {
            value: i32,
        }
    };
    assert_error(
        crate::expand_ocaml_type(invalid),
        "single-field tuple structs only",
    );
}
