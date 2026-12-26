// SPDX-License-Identifier: MIT

use proc_macro2::Span;

use crate::common::attr_parsing::OCamlAttributes;
use crate::common::parsing::{EnumKind, FieldRep, TypeRep, TypeRepData, VariantKind, VariantRep};
use crate::common::{OCamlInteropError, Result};

/// Creates an error for when an attribute is used in the wrong context
pub fn invalid_attribute_use(
    attribute_name: impl Into<String>,
    context: impl Into<String>,
    expected_context: impl Into<String>,
    span: Span,
) -> OCamlInteropError {
    let attr_name = attribute_name.into();
    OCamlInteropError::validation_error(
        format!(
            "#[ocaml({attr_name})] is only applicable on {}, but was used on {}.",
            expected_context.into(),
            context.into()
        ),
        span,
        Some(format!("attribute validation: {attr_name}")),
    )
}

/// Validates that the `#[ocaml(polymorphic_variant)]` attribute is only used on enums
pub fn validate_polymorphic_kind(type_rep: &TypeRep) -> Result<()> {
    if type_rep.attrs.is_polymorphic_variant()
        && !matches!(&type_rep.data, TypeRepData::Enum { .. })
    {
        return Err(invalid_attribute_use(
            "polymorphic_variant".to_string(),
            "non-enum type",
            "enum types only",
            type_rep.ident.span(),
        ));
    }
    Ok(())
}

pub fn validate_transparent_attribute(type_rep: &TypeRep) -> Result<()> {
    if !type_rep.attrs.is_transparent() {
        return Ok(());
    }

    let TypeRepData::Struct { fields } = &type_rep.data else {
        return Err(invalid_attribute_use(
            "transparent".to_string(),
            "non-struct type",
            "single-field tuple structs only",
            type_rep.ident.span(),
        ));
    };

    if fields.len() != 1 || fields[0].ident.is_some() {
        return Err(invalid_attribute_use(
            "transparent".to_string(),
            format!("type '{}'", type_rep.ident),
            "single-field tuple structs only",
            type_rep.ident.span(),
        ));
    }

    Ok(())
}

/// Validates that the `#[ocaml(tag="...")]` attribute is only used on polymorphic enum variants
pub fn validate_tag_attribute(variant_rep: &VariantRep, enum_kind: EnumKind) -> Result<()> {
    if enum_kind == EnumKind::Polymorphic && variant_rep.attrs.name.is_some() {
        return Err(OCamlInteropError::validation_error(
            "The variants of a polymorphic enum are renamed with #[ocaml(tag = \"...\")]"
                .to_string(),
            variant_rep.span,
            None::<String>,
        ));
    }

    if let Some(tag) = &variant_rep.attrs.tag {
        if enum_kind != EnumKind::Polymorphic {
            return Err(invalid_attribute_use(
                format!("tag=\"{tag}\""),
                format!("variant '{}' in a regular enum", variant_rep.ident),
                "variants of a polymorphic enum (i.e. enum has #[ocaml(polymorphic_variant)])",
                variant_rep.span,
            ));
        }
    }
    Ok(())
}

/// Rejects the attributes that would be ignored, because they are not for that part of a type.
fn validate_attribute_names(
    attrs: &OCamlAttributes,
    supported: &[&str],
    context: impl Into<String>,
    span: Span,
) -> Result<()> {
    let Some(name) = attrs.names().find(|name| !supported.contains(name)) else {
        return Ok(());
    };
    let expected = match name {
        "name" => "types, variants of a regular enum and named fields",
        "as_" => "types and fields",
        "tag" => "variants of a polymorphic enum",
        "polymorphic_variant" => "enum types only",
        _ => "single-field tuple structs only",
    };
    Err(invalid_attribute_use(name, context, expected, span))
}

/// Validates the attributes of the fields. `has_names` is true if OCaml has names for them.
fn validate_field_attributes(fields: &[FieldRep], has_names: bool) -> Result<()> {
    for field in fields {
        let (supported, context): (&[_], _) = match &field.ident {
            Some(ident) if has_names => (&["name", "as_"], format!("the field '{ident}'")),
            Some(ident) => (
                &["as_"],
                format!("the field '{ident}' of a polymorphic variant"),
            ),
            None => (&["as_"], "a field without a name".to_owned()),
        };
        validate_attribute_names(&field.attrs, supported, context, field.span)?;
    }
    Ok(())
}

/// Validates that enums have at least one variant
pub fn validate_enum_has_variants(type_rep: &TypeRep) -> Result<()> {
    if let TypeRepData::Enum { variants, .. } = &type_rep.data {
        if variants.is_empty() {
            return Err(OCamlInteropError::validation_error(
                "Empty enums are not supported in OCaml interop".to_string(),
                type_rep.ident.span(),
                Some("enum must have at least one variant".to_string()),
            ));
        }
    }
    Ok(())
}

/// How many constructors with arguments OCaml accepts in a variant (`Config.max_tag + 1` in
/// the compiler). Higher block tags are reserved.
const MAX_BLOCK_VARIANTS: usize = 244;

/// Validates that there are enough block tags for the variants with fields of a regular enum
pub fn validate_block_variants_count(type_rep: &TypeRep) -> Result<()> {
    if let TypeRepData::Enum {
        variants,
        kind: EnumKind::Regular,
    } = &type_rep.data
    {
        let mut with_fields = variants.iter().filter(|v| v.kind != VariantKind::Unit);
        if let Some(variant_rep) = with_fields.nth(MAX_BLOCK_VARIANTS) {
            return Err(OCamlInteropError::validation_error(
                format!("OCaml supports at most {MAX_BLOCK_VARIANTS} variants with fields"),
                variant_rep.span,
                None::<String>,
            ));
        }
    }
    Ok(())
}

/// Validation for the types that are converted to or from OCaml
pub fn validate_type_rep(type_rep: &TypeRep) -> Result<()> {
    validate_attributes(type_rep)?;
    validate_enum_has_variants(type_rep)?;
    validate_block_variants_count(type_rep)
}

/// Validation of the attributes, for all the derive macros
pub fn validate_attributes(type_rep: &TypeRep) -> Result<()> {
    // 1. Validate container-level attributes
    validate_polymorphic_kind(type_rep)?;
    validate_transparent_attribute(type_rep)?;
    validate_attribute_names(
        &type_rep.attrs,
        &["name", "as_", "polymorphic_variant", "transparent"],
        format!("the type '{}'", type_rep.ident),
        type_rep.ident.span(),
    )?;

    // 2. Validate type-specific elements
    match &type_rep.data {
        TypeRepData::Enum { variants, kind, .. } => {
            for variant in variants {
                validate_tag_attribute(variant, *kind)?;
                validate_attribute_names(
                    &variant.attrs,
                    &["name", "tag"],
                    format!("the variant '{}'", variant.ident),
                    variant.span,
                )?;
                validate_field_attributes(&variant.fields, *kind == EnumKind::Regular)?;
            }
        }
        TypeRepData::Struct { fields } => {
            validate_field_attributes(fields, true)?;
        }
    }

    Ok(())
}
