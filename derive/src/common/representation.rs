// SPDX-License-Identifier: MIT

//! What the generated code has to know about the layout of the OCaml types: see `src/record.rs`.

use proc_macro2::{TokenStream, TokenTree};
use quote::quote;
use syn::{visit_mut::VisitMut, GenericParam, Ident, Type};

use crate::common::{
    field_processing::{float_record_flag, get_ocaml_type, TypeDirection},
    parsing::{FieldRep, TypeRep, TypeRepData},
};

/// An expression that is true if the OCaml type is `float`
fn is_float_type(ocaml_type: &TokenStream) -> TokenStream {
    quote! { ::ocaml_interop::internal::is_float!(#ocaml_type) }
}

/// If the OCaml type is a record that contains only `float` fields, when it is known.
pub fn known_float_record(ocaml_type: &TokenStream) -> TokenStream {
    quote! { ::ocaml_interop::internal::known_record!(#ocaml_type) }
}

/// The name of the type with its parameters
pub fn rust_type(type_rep: &TypeRep) -> TokenStream {
    let type_ident = &type_rep.ident;
    let ty_generics = type_rep.generics.split_for_impl().1;
    quote! { #type_ident #ty_generics }
}

/// The type in `as_`, if it is not the type itself
fn as_type(type_rep: &TypeRep) -> Option<&TokenStream> {
    let ocaml_type = &type_rep.ocaml_target_type_ts;
    (type_rep.attrs.as_.is_some() && ocaml_type.to_string() != rust_type(type_rep).to_string())
        .then_some(ocaml_type)
}

/// If a struct is a record that contains only `float` fields. OCaml stores those as a flat block of
/// doubles.
fn is_float_record(type_rep: &TypeRep, fields: &[FieldRep]) -> TokenStream {
    let ocaml_types = fields
        .iter()
        .map(|field| get_ocaml_type(field, TypeDirection::ToOCaml));
    are_all_floats(type_rep, fields, ocaml_types)
}

fn are_all_floats(
    type_rep: &TypeRep,
    fields: &[FieldRep],
    ocaml_types: impl Iterator<Item = TokenStream>,
) -> TokenStream {
    let is_tuple = fields.iter().any(|field| field.ident.is_none())
        || matches!(
            syn::parse2(type_rep.ocaml_target_type_ts.clone()),
            Ok(syn::Type::Tuple(_))
        );
    if is_tuple || fields.is_empty() {
        return quote! { false };
    }
    let is_float = ocaml_types.map(|ocaml_type| is_float_type(&ocaml_type));
    quote! { #(#is_float)&&* }
}

/// Defines the variable with the layout of the record, and checks that it is the one of `as_`.
pub fn generate_float_record_flag(type_rep: &TypeRep, fields: &[FieldRep]) -> TokenStream {
    let flag = float_record_flag();
    let is_float_record = is_float_record(type_rep, fields);
    let check = as_type(type_rep).filter(|_| !fields.is_empty()).map(|as_type| {
        let as_type_is_float_record = known_float_record(as_type);
        generate_check(
            type_rep,
            quote! {
                ::ocaml_interop::internal::check_struct(#is_float_record, #as_type_is_float_record)
            },
        )
    });
    let is_record = fields.iter().any(|field| field.ident.is_some());
    let flag = is_record.then(|| quote! { let #flag = const { #is_float_record }; });
    quote! {
        #check
        #flag
    }
}

/// Checks that the records that contain a `#[ocaml(transparent)]` type use the right layout.
///
/// `field_type` is the OCaml type of the field, that doesn't have the parameters of the type if it is the
/// one of a description.
pub fn generate_transparent_check(
    type_rep: &TypeRep,
    field: &FieldRep,
    field_type: &TokenStream,
) -> TokenStream {
    let Some(as_type) = as_type(type_rep) else {
        return quote! { ::ocaml_interop::internal::check_alias::<Self>(); };
    };
    let type_with_params = get_ocaml_type(field, TypeDirection::ToOCaml);
    let depends_on_instance = type_rep
        .generics
        .type_params()
        .any(|param| contains_ident(&type_with_params, &param.ident));
    let is_float = is_float_type(field_type);
    let is_float_as_type = is_float_type(as_type);
    let is_float_record = known_float_record(field_type);
    let is_float_record_as_type = known_float_record(as_type);
    generate_check(
        type_rep,
        quote! {
            ::ocaml_interop::internal::check_transparent(
                #is_float,
                #depends_on_instance,
                #is_float_as_type,
                #is_float_record,
                #is_float_record_as_type,
            )
        },
    )
}

/// Without type parameters it is a constant that is evaluated by `cargo check` too. Otherwise it depends
/// on them, so it is evaluated for each instance that is used.
fn generate_check(type_rep: &TypeRep, check: TokenStream) -> TokenStream {
    let is_lifetime = |param: &GenericParam| matches!(param, GenericParam::Lifetime(_));
    let generics = &type_rep.generics;
    if !generics.params.iter().all(is_lifetime) {
        return quote! { const { #check }; };
    }

    // The constant can't use `Self` nor the lifetimes of the type, but the trait can
    let type_ident = &type_rep.ident;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let lifetimes = generics.lifetimes().map(|_| quote! { 'static });
    quote! {
        const _: () = {
            trait __OCamlInteropCheck {
                const CHECK: ();
            }
            impl #impl_generics __OCamlInteropCheck for #type_ident #ty_generics #where_clause {
                const CHECK: () = #check;
            }
            <#type_ident <#(#lifetimes),*> as __OCamlInteropCheck>::CHECK
        };
    }
}

/// Says which layout a conversion uses for a struct, for the types that are converted to the same OCaml
/// type
pub fn implement_record(
    type_rep: &TypeRep,
    fields: &[FieldRep],
    direction: TypeDirection,
) -> TokenStream {
    let direction = match direction {
        TypeDirection::ToOCaml => quote! { ToOCaml },
        TypeDirection::FromOCaml => quote! { FromOCaml },
    };
    let is_float_record = is_float_record(type_rep, fields);
    implement_known_record(
        type_rep,
        fields,
        direction,
        &rust_type(type_rep),
        &is_float_record,
    )
}

/// The same for the description, that is also the one of the type in `as_`. The conversions could be
/// implemented by hand.
pub fn implement_described_record(
    type_rep: &TypeRep,
    fields: &[FieldRep],
    ocaml_types: Vec<TokenStream>,
) -> TokenStream {
    let is_float_record = are_all_floats(type_rep, fields, ocaml_types.into_iter());
    [Some(&rust_type(type_rep)), as_type(type_rep)]
        .into_iter()
        .flatten()
        .map(|ty| {
            let direction = quote! { OCamlDescriber };
            implement_known_record(type_rep, fields, direction, ty, &is_float_record)
        })
        .collect()
}

fn implement_known_record(
    type_rep: &TypeRep,
    fields: &[FieldRep],
    direction: TokenStream,
    ty: &TokenStream,
    is_float_record: &TokenStream,
) -> TokenStream {
    if fields.is_empty() {
        return quote! {};
    }
    let (impl_generics, _, where_clause) = type_rep.generics.split_for_impl();
    quote! {
        impl #impl_generics ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::#direction>
            for #ty #where_clause
        {
            const IS_FLOAT_RECORD: bool = #is_float_record;
        }
    }
}

/// The part of `#[derive(DefaultOCamlMapping)]` that says how a `#[ocaml(transparent)]` type is
/// represented. If the OCaml type is another one, that one has to say it.
pub fn implement_representation(type_rep: &TypeRep) -> TokenStream {
    let field = match &type_rep.data {
        TypeRepData::Struct { fields } if type_rep.attrs.is_transparent() => &fields[0],
        _ => return quote! {},
    };
    if as_type(type_rep).is_some() {
        return quote! {};
    }
    let rust_type = rust_type(type_rep);
    let generics = &type_rep.generics;
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let internal = quote! { ::ocaml_interop::internal };
    let field_type = get_ocaml_type(field, TypeDirection::ToOCaml);
    let type_params = generics
        .type_params()
        .map(|param| &param.ident)
        .collect::<Vec<_>>();

    let representation = if type_params.is_empty() {
        let is_float = is_float_type(&field_type);
        let is_float_record = known_float_record(&field_type);
        quote! {
            impl #impl_generics #internal::KnownRepresentation for #rust_type #where_clause {
                const IS_FLOAT: bool = #is_float;
                const IS_FLOAT_RECORD: ::core::option::Option<bool> =
                    #internal::first_known(#is_float_record);
            }
        }
    } else {
        // Without the constraint, the values would be the ones of the parameter and not of its instances
        let params = quote! { (#(*const #type_params,)*) };
        let (field_type, mappings) = match &field.ocaml_as_type_override_ts {
            Some(_) => (
                quote! { #internal::GenericFieldType<#field_type, #params> },
                types_with_mapping(&field_type, &type_params),
            ),
            None => {
                let ty = &field.ty;
                (
                    quote! { #internal::GenericRustFieldType<#ty, #params> },
                    vec![],
                )
            }
        };
        let predicates = where_clause
            .map(|clause| clause.predicates.iter())
            .into_iter()
            .flatten()
            .map(|predicate| quote! { #predicate, })
            .chain(
                mappings
                    .iter()
                    .map(|ty| quote! { #ty: ::ocaml_interop::DefaultOCamlMapping, }),
            )
            .collect::<TokenStream>();
        let mut generics_with_direction = generics.clone();
        generics_with_direction
            .params
            .push(syn::parse_quote! { __OCamlInteropDirection });
        let impl_generics_with_direction = generics_with_direction.split_for_impl().0;
        quote! {
            impl #impl_generics #internal::KnownRepresentation for #rust_type
            where #predicates #field_type: #internal::KnownRepresentation
            {
                const IS_FLOAT: bool = <#field_type as #internal::KnownRepresentation>::IS_FLOAT;
                const IS_FLOAT_RECORD: ::core::option::Option<bool> =
                    <#field_type as #internal::KnownRepresentation>::IS_FLOAT_RECORD;
            }

            impl #impl_generics_with_direction #internal::KnownRecord<__OCamlInteropDirection> for #rust_type
            where #predicates #field_type: #internal::KnownRecord<__OCamlInteropDirection>
            {
                const IS_FLOAT_RECORD: bool =
                    <#field_type as #internal::KnownRecord<__OCamlInteropDirection>>::IS_FLOAT_RECORD;
            }
        }
    };
    quote! {
        impl #impl_generics #internal::DeclaredAlias for #rust_type #where_clause {}

        #representation
    }
}

/// The types that have to implement `DefaultOCamlMapping` to use this one: `T` in `T::OCamlType` and
/// in `<T as DefaultOCamlMapping>::OCamlType`
fn types_with_mapping(ty: &TokenStream, type_params: &[&Ident]) -> Vec<Type> {
    struct Finder<'a> {
        type_params: &'a [&'a Ident],
        found: Vec<Type>,
    }

    impl VisitMut for Finder<'_> {
        fn visit_type_path_mut(&mut self, type_path: &mut syn::TypePath) {
            let segments = type_path.path.segments.iter().collect::<Vec<_>>();
            match (&type_path.qself, segments.as_slice()) {
                (Some(qself), [.., mapping, ty])
                    if mapping.ident == "DefaultOCamlMapping" && ty.ident == "OCamlType" =>
                {
                    self.found.push((*qself.ty).clone());
                }
                // `::T` is a crate
                (None, [param, ty])
                    if type_path.path.leading_colon.is_none()
                        && self.type_params.contains(&&param.ident)
                        && ty.ident == "OCamlType" =>
                {
                    let param = &param.ident;
                    self.found.push(syn::parse_quote! { #param });
                }
                _ => {}
            }
            syn::visit_mut::visit_type_path_mut(self, type_path);
        }
    }

    let mut finder = Finder {
        type_params,
        found: Vec::new(),
    };
    if let Ok(mut ty) = syn::parse2::<Type>(ty.clone()) {
        finder.visit_type_mut(&mut ty);
    }
    finder.found
}

fn contains_ident(tokens: &TokenStream, name: &Ident) -> bool {
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == *name,
        TokenTree::Group(group) => contains_ident(&group.stream(), name),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}
