// SPDX-License-Identifier: MIT

//! Code that is the same one in the expansion of many types.

use proc_macro2::TokenStream;
use quote::quote;

/// The condition that is true if all the OCaml types are floats
pub fn are_floats(ocaml_types: &[TokenStream]) -> TokenStream {
    let is_float = ocaml_types
        .iter()
        .map(|ty| quote! { ::ocaml_interop::internal::is_float!(#ty) });
    quote! { #(#is_float)&&* }
}

/// The variable that says if the type is a record of floats
pub fn float_record_flag(are_floats: &TokenStream) -> TokenStream {
    quote! { let is_float_record = const { #are_floats }; }
}
