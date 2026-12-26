// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

use crate::common::attr_parsing::OCamlAttributes;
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
