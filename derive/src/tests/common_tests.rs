// SPDX-License-Identifier: MIT

use crate::common::attr_parsing::OCamlAttributes;
use crate::from_ocaml::codegen::expand_from_ocaml;
use crate::ocaml_describer::codegen::expand_ocaml_describer;
use crate::to_ocaml::codegen::expand_to_ocaml;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse_quote;

#[test]
fn test_all_ocaml_attributes_are_read() {
    let attrs: Vec<syn::Attribute> = vec![
        parse_quote!(#[ocaml(name = "a_name")]),
        parse_quote!(#[doc = "Not for us"]),
        parse_quote!(#[ocaml(polymorphic_variant)]),
        parse_quote!(#[ocaml(as_ = "AType", tag = "a_tag")]),
    ];
    let parsed = OCamlAttributes::from_attrs(&attrs).unwrap();
    assert_eq!(parsed.name.as_deref(), Some("a_name"));
    assert_eq!(parsed.as_.as_deref(), Some("AType"));
    assert_eq!(parsed.tag.as_deref(), Some("a_tag"));
    assert!(parsed.polymorphic_variant);
}

#[test]
fn test_unknown_ocaml_attribute_after_the_first_is_an_error() {
    let attrs: Vec<syn::Attribute> = vec![
        parse_quote!(#[ocaml(name = "a_name")]),
        parse_quote!(#[ocaml(unknown)]),
    ];
    assert!(OCamlAttributes::from_attrs(&attrs).is_err());
}

#[test]
fn test_repeated_ocaml_attribute_is_an_error() {
    let repeated: [Vec<syn::Attribute>; 4] = [
        vec![parse_quote!(#[ocaml(name = "a", name = "b")])],
        vec![
            parse_quote!(#[ocaml(as_ = "A")]),
            parse_quote!(#[ocaml(as_ = "A")]),
        ],
        vec![parse_quote!(#[ocaml(tag = "a", as_ = "A", tag = "b")])],
        vec![parse_quote!(#[ocaml(transparent, transparent)])],
    ];
    for attrs in repeated {
        let message = OCamlAttributes::from_attrs(&attrs).unwrap_err().to_string();
        assert!(message.contains("more than once"), "{message}");
    }
}

/// They would be ignored
#[test]
fn test_misplaced_ocaml_attribute_is_an_error() {
    let misplaced = [
        ("tag", quote! { #[ocaml(tag = "a")] struct A { a: i64 } }),
        ("tag", quote! { struct A { #[ocaml(tag = "a")] a: i64 } }),
        ("name", quote! { struct A(#[ocaml(name = "a")] i64); }),
        ("name", quote! { enum A { B(#[ocaml(name = "a")] i64) } }),
        (
            "name",
            quote! { #[ocaml(polymorphic_variant)] enum A { B { #[ocaml(name = "a")] b: i64 } } },
        ),
        (
            "transparent",
            quote! { struct A { #[ocaml(transparent)] a: i64 } },
        ),
        (
            "transparent",
            quote! { enum A { #[ocaml(transparent)] B(i64) } },
        ),
        (
            "polymorphic_variant",
            quote! { enum A { #[ocaml(polymorphic_variant)] B } },
        ),
        (
            "as_",
            quote! { enum A { #[ocaml(as_ = "OCamlInt")] B(i64) } },
        ),
    ];
    for (name, input) in misplaced {
        for result in [
            expand_to_ocaml(input.clone()),
            expand_from_ocaml(input.clone()),
            expand_ocaml_describer(input.clone()),
        ] {
            let message = result.unwrap_err().to_string();
            assert!(message.contains("only applicable on"), "{name}: {message}");
            assert!(message.contains(name), "{name}: {message}");
        }
    }

    let valid = quote! {
        #[ocaml(name = "b", as_ = "B")]
        enum A {
            #[ocaml(name = "D")]
            C {
                #[ocaml(name = "e", as_ = "OCamlInt")]
                d: i64,
            },
        }
    };
    assert!(expand_to_ocaml(valid).is_ok());
}

fn enum_with_variants(unit_count: usize, block_count: usize) -> TokenStream {
    let units = (0..unit_count).map(|n| format_ident!("U{n}"));
    let blocks = (0..block_count).map(|n| format_ident!("B{n}"));
    quote! {
        enum BigEnum { #(#units,)* #(#blocks(String),)* }
    }
}

#[test]
fn test_enum_with_more_than_256_unit_variants() {
    let input = enum_with_variants(300, 0);

    let to_ocaml = expand_to_ocaml(input.clone()).unwrap().to_string();
    let last = quote! { ::ocaml_interop::internal::make_ocaml_int(299isize) }.to_string();
    assert!(to_ocaml.contains(&last));

    let from_ocaml = expand_from_ocaml(input).unwrap().to_string();
    let last = quote! { 299 => Self::U299, }.to_string();
    assert!(from_ocaml.contains(&last));
}

#[test]
fn test_enum_with_too_many_block_variants_is_an_error() {
    // The same limit that OCaml has
    let input = enum_with_variants(1, 244);
    assert!(expand_to_ocaml(input.clone()).is_ok());
    assert!(expand_from_ocaml(input).is_ok());

    let input = enum_with_variants(1, 245);
    for result in [expand_to_ocaml(input.clone()), expand_from_ocaml(input)] {
        let message = result.unwrap_err().to_string();
        assert!(message.contains("at most 244"), "{message}");
    }
}
