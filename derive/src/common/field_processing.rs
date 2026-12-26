// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::Ident;

use crate::common::parsing::FieldRep;

pub fn make_field_var(idx: usize, span: Option<Span>) -> Ident {
    let span = span.unwrap_or_else(Span::call_site);
    Ident::new(&format!("field{idx}"), span)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDirection {
    ToOCaml,
    FromOCaml,
}

pub fn get_ocaml_type(field_rep: &FieldRep, _direction: TypeDirection) -> TokenStream {
    match &field_rep.ocaml_as_type_override_ts {
        Some(as_ts) => quote! { #as_ts },
        None => {
            let field_type = &field_rep.ty;
            quote! { <#field_type as ::ocaml_interop::DefaultOCamlMapping>::OCamlType }
        }
    }
}

pub fn generate_field_conversion_and_storage(
    field_rep: &FieldRep,
    field_access: TokenStream,
    var_name: &Ident,
    container_expr: TokenStream,
    field_idx: usize,
) -> TokenStream {
    let ocaml_type = get_ocaml_type(field_rep, TypeDirection::ToOCaml);
    let idx_lit = syn::LitInt::new(&format!("{field_idx}usize"), Span::call_site());

    quote! {
        let #var_name: ::ocaml_interop::OCaml<#ocaml_type> = #field_access.to_ocaml(cr);
        unsafe { ::ocaml_interop::internal::store_field(#container_expr, #idx_lit, #var_name.raw()); }
    }
}

/// Name of the variable that tells, in the generated code, if a record is made
/// only of `float` fields.
fn float_record_flag() -> Ident {
    Ident::new("is_float_record", Span::call_site())
}

/// OCaml stores the records in which every field is a `float` as a flat block of
/// doubles. This generates the check for that, which is resolved at compile time.
///
/// Returns `None` if the fields can't be those of such a record: OCaml tuples are
/// never flat.
pub fn generate_float_record_check(
    fields: &[FieldRep],
    direction: TypeDirection,
) -> Option<TokenStream> {
    if fields.is_empty() || fields.iter().any(|field| field.ident.is_none()) {
        return None;
    }

    let flag = float_record_flag();
    let ocaml_types = fields.iter().map(|field| get_ocaml_type(field, direction));

    Some(quote! {
        let #flag = {
            #[allow(unused_imports)]
            use ::ocaml_interop::internal::NonFloatFieldType as _;
            #(::ocaml_interop::internal::FieldType::<#ocaml_types>::IS_FLOAT)&&*
        };
    })
}

/// Generates the extraction of the fields of a struct. For structs with named fields,
/// the code from [`generate_float_record_check`] must come before.
pub fn generate_struct_field_extractions(
    fields: &[FieldRep],
    ocaml_value_expr: TokenStream,
) -> Vec<TokenStream> {
    let flag = float_record_flag();

    fields
        .iter()
        .enumerate()
        .map(|(idx, field_rep)| {
            let var_name = Ident::new(&format!("rust_field_{idx}"), field_rep.span);
            let ocaml_type = get_ocaml_type(field_rep, TypeDirection::FromOCaml);
            let idx_lit = syn::LitInt::new(&format!("{idx}"), Span::call_site());
            let field_value = quote! {
                #ocaml_value_expr.field::<#ocaml_type>(#idx_lit).to_rust()
            };

            if field_rep.ident.is_none() {
                return quote! { let #var_name = #field_value; };
            }

            // Reading an `f64` directly is only an optimization, but it covers almost
            // every float record.
            let float_field_value = if is_f64(&field_rep.ty) {
                quote! {
                    ::ocaml_interop::internal::float_record_field(#ocaml_value_expr, #idx_lit)
                }
            } else {
                quote! {
                    ::ocaml_interop::internal::boxed_float_record_field::<_, #ocaml_type>(
                        #ocaml_value_expr,
                        #idx_lit
                    ).to_rust()
                }
            };

            quote! {
                let #var_name = if #flag { #float_field_value } else { #field_value };
            }
        })
        .collect()
}

fn is_f64(ty: &syn::Type) -> bool {
    matches!(ty, syn::Type::Path(path) if path.qself.is_none() && path.path.is_ident("f64"))
}

/// Generates the conversion of the fields of a struct. For structs with named fields,
/// the code from [`generate_float_record_check`] must come before.
pub fn generate_struct_field_conversions(
    fields: &[FieldRep],
    container_expr: TokenStream,
    self_access_pattern: impl Fn(usize, &FieldRep) -> TokenStream,
) -> Vec<TokenStream> {
    let flag = float_record_flag();

    fields
        .iter()
        .enumerate()
        .map(|(idx, field_rep)| {
            let field_access = self_access_pattern(idx, field_rep);

            let Some(ident) = &field_rep.ident else {
                return generate_field_conversion_and_storage(
                    field_rep,
                    field_access,
                    &Ident::new(&format!("field_{idx}_ocaml"), field_rep.span),
                    container_expr.clone(),
                    idx,
                );
            };

            let var_name = Ident::new(&format!("field_{ident}_ocaml"), field_rep.span);
            let ocaml_type = get_ocaml_type(field_rep, TypeDirection::ToOCaml);
            let idx_lit = syn::LitInt::new(&format!("{idx}usize"), Span::call_site());

            quote! {
                let #var_name: ::ocaml_interop::OCaml<#ocaml_type> = #field_access.to_ocaml(cr);
                unsafe {
                    ::ocaml_interop::internal::store_record_field(
                        #container_expr, #idx_lit, #var_name.raw(), #flag
                    );
                }
            }
        })
        .collect()
}

/// Allocates the record for a struct with named fields. The code from
/// [`generate_float_record_check`] must come before.
pub fn create_ocaml_record(size: usize) -> TokenStream {
    let flag = float_record_flag();
    let size_lit = syn::LitInt::new(&format!("{size}usize"), Span::call_site());

    quote! {
        unsafe { ::ocaml_interop::internal::alloc_record(cr, #size_lit, #flag) }
    }
}

pub fn create_ocaml_block(size: usize, tag: usize) -> TokenStream {
    let size_lit = syn::LitInt::new(&format!("{size}usize"), Span::call_site());
    let tag_lit = syn::LitInt::new(&format!("{tag}"), Span::call_site());

    quote! {
        ::ocaml_interop::BoxRoot::new(unsafe {
            ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(#size_lit, #tag_lit))
        })
    }
}

pub fn create_ocaml_tuple(size: usize) -> TokenStream {
    let size_lit = syn::LitInt::new(&format!("{size}usize"), Span::call_site());

    quote! {
        ::ocaml_interop::BoxRoot::new(unsafe {
            ::ocaml_interop::internal::alloc_tuple(cr, #size_lit)
        })
    }
}

pub fn create_polymorphic_variant_block(
    polytag_expr: TokenStream,
    payload_expr: TokenStream,
) -> TokenStream {
    quote! {
        unsafe {
            let block = ::ocaml_interop::internal::caml_alloc(
                2usize, // Size is 2: [hash, payload]
                ::ocaml_interop::internal::tag::TAG_POLYMORPHIC_VARIANT,
            );
            ::ocaml_interop::internal::store_field(block, 0, #polytag_expr);
            ::ocaml_interop::internal::store_field(block, 1, #payload_expr);
            ::ocaml_interop::OCaml::new(cr, block)
        }
    }
}
