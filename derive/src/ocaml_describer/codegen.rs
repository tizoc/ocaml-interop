// SPDX-License-Identifier: MIT

use std::collections::{HashMap, HashSet};

use heck::ToSnakeCase;
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{quote, ToTokens};
use syn::{ext::IdentExt, fold::Fold, DeriveInput, Ident, Lifetime, Type};

use crate::common::{
    parsing::{parse_input, EnumKind, FieldRep, TypeRep, TypeRepData, VariantKind, VariantRep},
    representation::{
        generate_transparent_check, implement_described_record, implement_representation,
        known_float_record, rust_type,
    },
    validation, OCamlInteropError, Result,
};

/// Replaces the parameters of a generic type in the types of its fields.
///
/// The declaration in OCaml is the same one for all the instances of the type, so it can't depend
/// on them: the type parameters become type variables (`OCamlVar<'a'>`).
struct ParameterReplacer {
    types: HashMap<Ident, Type>,
    lifetimes: HashSet<Ident>,
    /// The first type that can't be replaced
    error: Option<OCamlInteropError>,
}

impl ParameterReplacer {
    fn new(type_rep: &TypeRep, variables: &[char]) -> Self {
        let generics = &type_rep.generics;
        let mut replacer = Self {
            types: generics
                .type_params()
                .zip(variables)
                .map(|(param, variable)| {
                    let variable = syn::LitChar::new(*variable, Span::call_site());
                    let ty = syn::parse_quote!(::ocaml_interop::describe::OCamlVar<#variable>);
                    (param.ident.clone(), ty)
                })
                .collect(),
            lifetimes: generics
                .lifetimes()
                .map(|param| param.lifetime.ident.clone())
                .collect(),
            error: None,
        };

        // `Self` can be used in the fields too
        let type_ident = &type_rep.ident;
        let ty_generics = generics.split_for_impl().1;
        let self_type = replacer.fold_type(syn::parse_quote!(#type_ident #ty_generics));
        replacer
            .types
            .insert(Ident::new("Self", Span::call_site()), self_type);

        replacer
    }

    fn replace(&mut self, ty: Type) -> Result<Type> {
        let ty = self.fold_type(ty);
        self.error.take().map_or(Ok(ty), Err)
    }

    /// `T` and `T::OCamlType`
    fn replace_path(&mut self, path: &syn::Path) -> Option<Type> {
        // `::T` is a crate
        if path.leading_colon.is_some() {
            return None;
        }
        let mut segments = path.segments.iter();
        let replacement = self.types.get(&segments.next()?.ident)?.clone();
        let Some(associated_type) = segments.next() else {
            return Some(replacement);
        };
        if associated_type.ident != "OCamlType" || segments.next().is_some() {
            self.reject_associated_type(path);
        }
        Some(syn::parse_quote!(
            <#replacement as ::ocaml_interop::DefaultOCamlMapping>::OCamlType
        ))
    }

    /// `<T as Trait>::Name`
    fn check_qualified_path(&mut self, qself: &syn::QSelf, path: &syn::Path) {
        let mut names = path.segments.iter().rev().map(|segment| &segment.ident);
        let is_ocaml_type = names.next().is_some_and(|name| name == "OCamlType")
            && names
                .next()
                .is_some_and(|name| name == "DefaultOCamlMapping");
        if !is_ocaml_type && self.uses_parameter(qself.ty.to_token_stream()) {
            self.reject_associated_type(&qself.ty);
        }
    }

    /// The type depends on the instance, but in OCaml there is only one declaration for all of them.
    /// If the user implemented the trait for `OCamlVar`, it would be the one in that implementation.
    fn reject_associated_type(&mut self, tokens: &impl ToTokens) {
        self.error.get_or_insert_with(|| {
            OCamlInteropError::type_error_spanned(
                "The OCaml type of this field depends on a type parameter in a way that a declaration in \
                 OCaml can't express. Choose the type with `#[ocaml(as_ = \"...\")]`, add another type \
                 parameter for it, or implement `OCamlDescriber` for each instance instead of deriving \
                 it",
                tokens,
            )
        });
    }

    /// `Self` only depends on the instance if the type has parameters
    fn is_parameter(&self, ident: &Ident) -> bool {
        self.types.contains_key(ident) && (ident != "Self" || self.types.len() > 1)
    }

    fn uses_parameter(&self, tokens: TokenStream) -> bool {
        tokens.into_iter().any(|token| match token {
            TokenTree::Ident(ident) => self.is_parameter(&ident),
            TokenTree::Group(group) => self.uses_parameter(group.stream()),
            TokenTree::Punct(_) | TokenTree::Literal(_) => false,
        })
    }
}

impl Fold for ParameterReplacer {
    fn fold_type(&mut self, ty: Type) -> Type {
        if let Type::Path(type_path) = &ty {
            if let Some(qself) = &type_path.qself {
                self.check_qualified_path(qself, &type_path.path);
            } else if let Some(replacement) = self.replace_path(&type_path.path) {
                return replacement;
            }
        }
        syn::fold::fold_type(self, ty)
    }

    fn fold_lifetime(&mut self, lifetime: Lifetime) -> Lifetime {
        if self.lifetimes.contains(&lifetime.ident) {
            Lifetime::new("'static", lifetime.span())
        } else {
            lifetime
        }
    }
}

/// The names of the type variables, in the same order as the type parameters
fn type_variables(generics: &syn::Generics) -> Result<Vec<char>> {
    if let Some(param) = generics.const_params().next() {
        return Err(OCamlInteropError::type_error_spanned(
            "Types with const parameters are not supported by `OCamlDescriber`",
            param,
        ));
    }

    generics
        .type_params()
        .enumerate()
        .map(|(idx, param)| {
            ('a'..='z').nth(idx).ok_or_else(|| {
                OCamlInteropError::type_error_spanned(
                    "`OCamlDescriber` supports up to 26 type parameters",
                    param,
                )
            })
        })
        .collect()
}

/// The name in OCaml of a field or of a variant
fn ocaml_name(name: Option<&String>, ident: Option<&Ident>) -> String {
    match (name, ident) {
        (Some(name), _) => name.clone(),
        (None, Some(ident)) => ident.unraw().to_string(),
        (None, None) => String::new(),
    }
}

/// The OCaml type of a field, for the declaration of the type
fn field_ocaml_type(field: &FieldRep, replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    Ok(match &field.ocaml_as_type_override_ts {
        Some(ocaml_type) => {
            let ocaml_type = replacer.replace(syn::parse2(ocaml_type.clone())?)?;
            quote! { #ocaml_type }
        }
        None => {
            let ty = replacer.replace(field.ty.clone())?;
            quote! { <#ty as ::ocaml_interop::DefaultOCamlMapping>::OCamlType }
        }
    })
}

fn describe_field_type(field: &FieldRep, replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    let ocaml_type = field_ocaml_type(field, replacer)?;
    Ok(quote! { <#ocaml_type as ::ocaml_interop::OCamlDescriber>::describe() })
}

fn describe_field_types(
    fields: &[FieldRep],
    replacer: &mut ParameterReplacer,
) -> Result<Vec<TokenStream>> {
    fields
        .iter()
        .map(|field| describe_field_type(field, replacer))
        .collect()
}

/// The fields of a record or of a constructor
fn describe_fields(fields: &[FieldRep], replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    let fields = fields
        .iter()
        .map(|field| {
            let name = ocaml_name(field.attrs.name.as_ref(), field.ident.as_ref());
            let ty = describe_field_type(field, replacer)?;
            Ok(quote! { ::ocaml_interop::describe::Field::new(#name, #ty) })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(quote! { ::ocaml_interop::internal::vec![#(#fields),*] })
}

/// Several types that are stored in a block of their own
fn describe_tuple(fields: &[FieldRep], replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    let types = describe_field_types(fields, replacer)?;
    Ok(match types.as_slice() {
        [ty] => quote! { #ty },
        types => {
            quote! { ::ocaml_interop::describe::TypeExpr::Tuple(::ocaml_interop::internal::vec![#(#types),*]) }
        }
    })
}

fn describe_struct(
    type_rep: &TypeRep,
    fields: &[FieldRep],
    replacer: &mut ParameterReplacer,
) -> Result<TokenStream> {
    let is_record = fields.iter().any(|field| field.ident.is_some());

    Ok(if fields.is_empty() {
        quote! { Abstract }
    } else if is_record {
        let fields = describe_fields(fields, replacer)?;
        let is_float_record = known_float_record(&rust_type(type_rep));
        quote! {
            record(#fields, ::ocaml_interop::internal::record_layouts(#is_float_record))
        }
    } else if fields.len() == 1 && !type_rep.attrs.is_transparent() {
        let name = type_rep.ident.unraw().to_string();
        // It would be found when the bindings are generated, but there is no attribute to solve it
        if !name.is_ascii() || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(OCamlInteropError::type_error_spanned(
                "The name of this type is also the one of its constructor in OCaml, where it has to \
                 start with an uppercase letter and have only ASCII characters. Rename the type, or \
                 use `#[ocaml(transparent)]` if it doesn't need a constructor",
                &type_rep.ident,
            ));
        }
        let ty = describe_field_type(&fields[0], replacer)?;
        quote! {
            Variant(::ocaml_interop::internal::vec![::ocaml_interop::describe::Constructor::new(
                #name,
                ::ocaml_interop::describe::ConstructorArgs::Tuple(::ocaml_interop::internal::vec![#ty]),
            )])
        }
    } else {
        let ty = describe_tuple(fields, replacer)?;
        quote! { Alias(#ty) }
    })
}

fn describe_constructor(
    variant: &VariantRep,
    replacer: &mut ParameterReplacer,
) -> Result<TokenStream> {
    let name = ocaml_name(variant.attrs.name.as_ref(), Some(&variant.ident));
    let args = match variant.kind {
        VariantKind::Unit | VariantKind::Tuple => {
            let types = describe_field_types(&variant.fields, replacer)?;
            quote! { Tuple(::ocaml_interop::internal::vec![#(#types),*]) }
        }
        VariantKind::Struct => {
            let fields = describe_fields(&variant.fields, replacer)?;
            quote! { Record(#fields) }
        }
    };
    Ok(quote! {
        ::ocaml_interop::describe::Constructor::new(
            #name,
            ::ocaml_interop::describe::ConstructorArgs::#args,
        )
    })
}

fn describe_tag(variant: &VariantRep, replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    let name = ocaml_name(variant.attrs.tag.as_ref(), Some(&variant.ident));
    let arg = match variant.kind {
        VariantKind::Unit => quote! { ::core::option::Option::None },
        // OCaml doesn't have records in polymorphic variants, only one value
        VariantKind::Tuple | VariantKind::Struct => {
            let ty = describe_tuple(&variant.fields, replacer)?;
            quote! { ::core::option::Option::Some(#ty) }
        }
    };
    Ok(quote! { ::ocaml_interop::describe::Tag::new(#name, #arg) })
}

/// A variant or a function of `TypeBody`
fn describe_body(type_rep: &TypeRep, replacer: &mut ParameterReplacer) -> Result<TokenStream> {
    match &type_rep.data {
        TypeRepData::Struct { fields } => describe_struct(type_rep, fields, replacer),
        TypeRepData::Enum { variants, .. } if variants.is_empty() => Ok(quote! { Abstract }),
        TypeRepData::Enum {
            variants,
            kind: EnumKind::Regular,
        } => {
            let constructors = variants
                .iter()
                .map(|variant| describe_constructor(variant, replacer))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! { Variant(::ocaml_interop::internal::vec![#(#constructors),*]) })
        }
        TypeRepData::Enum {
            variants,
            kind: EnumKind::Polymorphic,
        } => {
            let tags = variants
                .iter()
                .map(|variant| describe_tag(variant, replacer))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! { PolymorphicVariant(::ocaml_interop::internal::vec![#(#tags),*]) })
        }
    }
}

pub fn expand_ocaml_describer(input: TokenStream) -> Result<TokenStream> {
    let type_rep = parse_input(syn::parse2::<DeriveInput>(input)?)?;
    validation::validate_attributes(&type_rep)?;

    let name = type_rep
        .attrs
        .name
        .clone()
        .unwrap_or_else(|| type_rep.ident.unraw().to_string().to_snake_case());
    let variables = type_variables(&type_rep.generics)?;
    let mut replacer = ParameterReplacer::new(&type_rep, &variables);
    let body = describe_body(&type_rep, &mut replacer)?;

    let mut generics = type_rep.generics.clone();
    let params = generics
        .type_params()
        .map(|param| param.ident.clone())
        .collect::<Vec<_>>();
    generics
        .make_where_clause()
        .predicates
        .extend(params.iter().map(|param| -> syn::WherePredicate {
            syn::parse_quote! { #param: ::ocaml_interop::OCamlDescriber }
        }));
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let ocaml_type = &type_rep.ocaml_target_type_ts;

    // If the OCaml type is another one, the Rust type can still be the parameter of a generic type:
    // `OCaml<Entry<Person>>`
    let rust_type = rust_type(&type_rep);
    let rust_type_impl = (rust_type.to_string() != ocaml_type.to_string()).then(|| {
        quote! {
            impl #impl_generics ::ocaml_interop::OCamlDescriber for #rust_type #where_clause {
                fn describe() -> ::ocaml_interop::describe::TypeExpr {
                    <#ocaml_type as ::ocaml_interop::OCamlDescriber>::describe()
                }
            }
        }
    });

    let (record, check) = match &type_rep.data {
        TypeRepData::Struct { fields } => {
            let ocaml_types = fields
                .iter()
                .map(|field| field_ocaml_type(field, &mut replacer))
                .collect::<Result<Vec<_>>>()?;
            match ocaml_types.as_slice() {
                [field_type] if type_rep.attrs.is_transparent() => (
                    None,
                    Some(generate_transparent_check(
                        &type_rep, &fields[0], field_type,
                    )),
                ),
                _ => (
                    Some(implement_described_record(&type_rep, fields, ocaml_types)),
                    None,
                ),
            }
        }
        TypeRepData::Enum { .. } => (None, None),
    };

    Ok(quote! {
        #record

        impl #impl_generics ::ocaml_interop::OCamlDescriber for #ocaml_type #where_clause {
            fn describe() -> ::ocaml_interop::describe::TypeExpr {
                #check
                // The items inside of a function can't use its parameters, so there is only
                // one for all the instances of the type
                struct __OCamlInteropDeclaration;

                ::ocaml_interop::describe::TypeExpr::declared(
                    ::ocaml_interop::describe::TypeDeclRef::new::<__OCamlInteropDeclaration>(
                        || ::ocaml_interop::describe::TypeDecl::new(
                            #name,
                            ::ocaml_interop::internal::vec![#(#variables),*],
                            ::ocaml_interop::describe::TypeBody::#body,
                        ),
                    ),
                    ::ocaml_interop::internal::vec![#(<#params as ::ocaml_interop::OCamlDescriber>::describe()),*],
                )
            }
        }

        #rust_type_impl
    })
}

/// `#[derive(DefaultOCamlMapping)]`
pub fn expand_default_ocaml_mapping(input: TokenStream) -> Result<TokenStream> {
    let type_rep = parse_input(syn::parse2::<DeriveInput>(input)?)?;
    validation::validate_attributes(&type_rep)?;

    let type_ident = &type_rep.ident;
    let ocaml_type = &type_rep.ocaml_target_type_ts;

    // The OCaml types have to be `'static`, and these are usually the parameters of this one
    let mut generics = type_rep.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(syn::parse_quote!('static));
    }
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let representation = implement_representation(&type_rep);
    Ok(quote! {
        #representation

        impl #impl_generics ::ocaml_interop::DefaultOCamlMapping for #type_ident #ty_generics #where_clause {
            type OCamlType = #ocaml_type;
        }
    })
}
