// SPDX-License-Identifier: MIT

use proc_macro2::TokenStream;
use quote::quote;
use syn::{ext::IdentExt, Ident};

/// Generates the call that calculates the value that OCaml uses for the tag of a polymorphic
/// variant. It should be the value of a constant, to not calculate it when the program runs.
pub fn generate_hash_variant_call(variant_ident: &Ident, tag_str: Option<&String>) -> TokenStream {
    let name = match tag_str {
        Some(tag_str) => tag_str.clone(),
        None => variant_ident.unraw().to_string(),
    };

    quote! { ::ocaml_interop::internal::hash_variant(#name) }
}

/// Generates the value that OCaml uses for the tag of a polymorphic variant
pub fn generate_polytag_hash(variant_ident: &Ident, tag_str: Option<&String>) -> TokenStream {
    let hash_variant_call = generate_hash_variant_call(variant_ident, tag_str);

    quote! {{
        const TAG_HASH: ::ocaml_interop::RawOCaml = #hash_variant_call;
        TAG_HASH
    }}
}
