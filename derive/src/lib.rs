// SPDX-License-Identifier: MIT

extern crate proc_macro;
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ItemFn;

mod common;
mod export;
mod from_ocaml;
mod ocaml_describer;
mod to_ocaml;

fn export_internal_logic(
    attr_ts: proc_macro2::TokenStream,
    item_ts: proc_macro2::TokenStream,
) -> Result<proc_macro2::TokenStream, syn::Error> {
    let input_fn = syn::parse2::<ItemFn>(item_ts.clone()).map_err(|e| {
        syn::Error::new(
            e.span(),
            format!("Failed to parse input item as a function: {e}. Input was: {item_ts}",),
        )
    })?;

    let parsed_data = export::parsing::parse_export_definition(attr_ts, &input_fn)?;

    export::validation::validate_parsed_data(&parsed_data)?;

    export::codegen::expand_function_from_data(&parsed_data)
}

// --- Proc Macro Entry Point ---
#[proc_macro_attribute]
pub fn export(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr_ts2 = proc_macro2::TokenStream::from(attr);
    let item_ts2 = proc_macro2::TokenStream::from(item);

    match export_internal_logic(attr_ts2, item_ts2) {
        Ok(generated_code) => TokenStream::from(generated_code),
        Err(err) => TokenStream::from(err.to_compile_error()),
    }
}

// Documented in `ocaml_interop::describe`
#[proc_macro]
pub fn signature(input: TokenStream) -> TokenStream {
    syn::parse(input)
        .and_then(export::codegen::expand_signature)
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Describes the OCaml type for a Rust type, to generate its declaration.
///
/// It is the type that `ToOCaml` and `FromOCaml` use for the same attributes: the Rust type itself,
/// or the one in `#[ocaml(as_ = "...")]`, that must be in the same crate and have the same type
/// parameters. The fields without that attribute need an implementation of `DefaultOCamlMapping`,
/// that can be derived too.
#[proc_macro_derive(OCamlDescriber, attributes(ocaml))]
pub fn ocaml_describer_derive(input: TokenStream) -> TokenStream {
    // Convert proc_macro::TokenStream to proc_macro2::TokenStream for internal use
    let input_pm2 = proc_macro2::TokenStream::from(input);
    ocaml_describer::codegen::expand_ocaml_describer(input_pm2)
        .unwrap_or_else(|err| err.to_compile_error())
        .into() // Convert proc_macro2::TokenStream back to proc_macro::TokenStream
}

/// Uses the OCaml type for a Rust type also when it is in the fields of other types.
///
/// Without this, those fields need the attribute `#[ocaml(as_ = "...")]`. The type parameters have to
/// be `'static`, because the OCaml types can't borrow anything.
///
/// The `#[ocaml(transparent)]` types need it even if they are not used in other types, because it also
/// says that they are aliases. The layout of the records that contain them depends on that.
#[proc_macro_derive(DefaultOCamlMapping, attributes(ocaml))]
pub fn default_ocaml_mapping_derive(input: TokenStream) -> TokenStream {
    ocaml_describer::codegen::expand_default_ocaml_mapping(input.into())
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Derives `ToOCaml` for a Rust struct or enum, mapping it to an OCaml record, tuple, variant,
/// or polymorphic variant.
///
/// Supported container attributes:
/// - `#[ocaml(as_ = "OCamlType")]`: implement `ToOCaml<OCamlType>` instead of `ToOCaml<Self>`.
/// - `#[ocaml(transparent)]`: for single-field tuple structs, use the same representation as the
///   inner field (an OCaml type alias). The type has to derive `DefaultOCamlMapping` too, unless it has
///   an `as_` attribute.
/// - `#[ocaml(polymorphic_variant)]`: on enums, map variants to OCaml polymorphic variants.
///
/// Supported variant/field attributes:
/// - `#[ocaml(as_ = "OCamlType")]`: on fields, override the OCaml type inferred from
///   `DefaultOCamlMapping`.
/// - `#[ocaml(tag = "...")]`: on variants of a polymorphic enum, override the OCaml tag name.
///
/// See Part 6 of the `ocaml-interop` user guide for details and examples.
#[proc_macro_derive(ToOCaml, attributes(ocaml))]
pub fn to_ocaml_derive(input: TokenStream) -> TokenStream {
    // Convert proc_macro::TokenStream to proc_macro2::TokenStream for internal use
    let input_pm2 = proc_macro2::TokenStream::from(input);
    to_ocaml::codegen::expand_to_ocaml(input_pm2)
        .unwrap_or_else(|err| err.to_compile_error())
        .into() // Convert proc_macro2::TokenStream back to proc_macro::TokenStream
}

/// Derives `FromOCaml` for a Rust struct or enum, mapping it from an OCaml record, tuple, variant,
/// or polymorphic variant.
///
/// Supported container attributes:
/// - `#[ocaml(as_ = "OCamlType")]`: implement `FromOCaml<OCamlType>` instead of `FromOCaml<Self>`.
/// - `#[ocaml(transparent)]`: for single-field tuple structs, use the same representation as the
///   inner field (an OCaml type alias). The type has to derive `DefaultOCamlMapping` too, unless it has
///   an `as_` attribute.
/// - `#[ocaml(polymorphic_variant)]`: on enums, map from OCaml polymorphic variants.
///
/// Supported variant/field attributes:
/// - `#[ocaml(as_ = "OCamlType")]`: on fields, override the OCaml type inferred from
///   `DefaultOCamlMapping`.
/// - `#[ocaml(tag = "...")]`: on variants of a polymorphic enum, override the OCaml tag name.
///
/// See Part 6 of the `ocaml-interop` user guide for details and examples.
#[proc_macro_derive(FromOCaml, attributes(ocaml))]
pub fn from_ocaml_derive(input: TokenStream) -> TokenStream {
    // Convert proc_macro::TokenStream to proc_macro2::TokenStream for internal use
    let input_pm2 = proc_macro2::TokenStream::from(input);
    from_ocaml::codegen::expand_from_ocaml(input_pm2)
        .unwrap_or_else(|err| err.to_compile_error())
        .into() // Convert proc_macro2::TokenStream back to proc_macro::TokenStream
}

/// Derives everything that is needed to use a Rust type from OCaml: [`ToOCaml`](macro@ToOCaml),
/// [`FromOCaml`](macro@FromOCaml), [`DefaultOCamlMapping`](macro@DefaultOCamlMapping) and
/// [`OCamlDescriber`](macro@OCamlDescriber).
///
/// It accepts the same attributes, and has the same requirements as all of them together. Derive the
/// ones that are necessary instead if the type can't have the others, for example because it is only
/// converted in one direction.
#[proc_macro_derive(OCamlType, attributes(ocaml))]
pub fn ocaml_type_derive(input: TokenStream) -> TokenStream {
    expand_ocaml_type(input.into())
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

fn expand_ocaml_type(input: TokenStream2) -> common::Result<TokenStream2> {
    // Only the first error, because the others could be the same one
    let to_ocaml = to_ocaml::codegen::expand_to_ocaml(input.clone())?;
    let from_ocaml = from_ocaml::codegen::expand_from_ocaml(input.clone())?;
    let mapping = ocaml_describer::codegen::expand_default_ocaml_mapping(input.clone())?;
    let describer = ocaml_describer::codegen::expand_ocaml_describer(input)?;
    Ok(quote! { #to_ocaml #from_ocaml #mapping #describer })
}

#[cfg(test)]
mod tests {
    mod common_tests;
    mod expected;
    mod export_tests;
    mod from_ocaml_tests;
    mod ocaml_describer_tests;
    mod to_ocaml_tests;
    mod to_ocaml_type_safety_tests;
}
