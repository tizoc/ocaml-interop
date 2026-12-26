// SPDX-License-Identifier: MIT

use proc_macro2::TokenStream;
use quote::quote;
use syn::{ext::IdentExt, Ident};

/// Generates the value that OCaml uses for the tag of a polymorphic variant
pub fn generate_polytag_hash(variant_ident: &Ident, tag_str: Option<&String>) -> TokenStream {
    let name = match tag_str {
        Some(tag_str) => tag_str.clone(),
        None => variant_ident.unraw().to_string(),
    };

    quote! {{
        const TAG_HASH: ::ocaml_interop::RawOCaml = ::ocaml_interop::internal::hash_variant(#name);
        TAG_HASH
    }}
}
