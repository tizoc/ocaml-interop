// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

use crate::common::attr_parsing::OCamlAttributes;
use crate::from_ocaml::codegen::expand_from_ocaml;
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
