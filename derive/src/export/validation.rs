// SPDX-License-Identifier: MIT

use syn::{Attribute, Error, Meta, Pat, Type};

use crate::export::core::{ExportedFnData, InteropTypeDetail};

/// Validates that the runtime argument is a proper OCamlRuntime reference
fn validate_runtime_arg(data: &ExportedFnData) -> Result<(), Error> {
    let type_ref = match &*data.runtime_arg_ty {
        Type::Reference(type_ref) if is_runtime_type(&type_ref.elem) => type_ref,
        _ => return Err(Error::new_spanned(
            &data.runtime_arg_ty,
            "Exported functions must take an OCamlRuntime reference (e.g., `rt: &OCamlRuntime` or `rt: &mut OCamlRuntime`) as their first argument.",
        )),
    };

    // The arguments borrow the runtime from this variable
    match &*data.runtime_arg_pat {
        Pat::Ident(pattern) if pattern.by_ref.is_none() && pattern.subpat.is_none() => (),
        Pat::Wild(_) => (),
        pattern => {
            return Err(Error::new_spanned(
                pattern,
                "The OCaml runtime argument must be an identifier or `_`.",
            ))
        }
    }

    // Validate OCamlRuntime argument mutability based on noalloc
    validate_runtime_mutability(data, type_ref.mutability.is_some())
}

/// Tells if this is `OCamlRuntime`, with any path. If it is another type with the same name, the
/// compiler reports it when the generated code passes the runtime.
fn is_runtime_type(ty: &Type) -> bool {
    match ty {
        Type::Path(type_path) => {
            type_path.path.segments.last().is_some_and(|segment| {
                segment.ident == "OCamlRuntime" && segment.arguments.is_none()
            })
        }
        _ => false,
    }
}

/// Validates that the mutability of OCamlRuntime is consistent with noalloc
fn validate_runtime_mutability(
    data: &ExportedFnData,
    is_mutable_runtime: bool,
) -> Result<(), Error> {
    if data.noalloc {
        if is_mutable_runtime {
            Err(Error::new_spanned(
                &data.runtime_arg_ty,
                "When `noalloc` is used, OCaml runtime argument must be an immutable reference (e.g., &OCamlRuntime)",
            ))
        } else {
            Ok(())
        }
    } else {
        // Default case (allocations allowed, noalloc is false)
        if !is_mutable_runtime {
            Err(Error::new_spanned(
                &data.runtime_arg_ty,
                "OCaml runtime argument must be a mutable reference (e.g., &mut OCamlRuntime). Use `#[export(noalloc)]` for an immutable reference.",
            ))
        } else {
            Ok(())
        }
    }
}

// Performs validation checks on the fully parsed ExportedFnData.
pub fn validate_parsed_data(data: &ExportedFnData) -> Result<(), Error> {
    validate_runtime_arg(data)?;
    validate_argument_constraints(data)?;
    validate_return_type(data)?;
    validate_function_properties(data)?;

    Ok(())
}

/// Validates argument constraints - minimum count and allowed types
fn validate_argument_constraints(data: &ExportedFnData) -> Result<(), Error> {
    // Validate that there is at least one non-runtime argument
    if data.processed_args.is_empty() {
        return Err(syn::Error::new(
            data.original_fn_ident_span, // Using the function name's span for this error
            "OCaml functions must take at least one argument in addition to the OCamlRuntime.",
        ));
    }

    // Validate that Unit type `()` is not used as an argument type
    for arg in &data.processed_args {
        if let InteropTypeDetail::Unit = &arg.type_detail {
            return Err(Error::new_spanned(
                &arg.original_rust_type,
                "Unit type `()` is not a supported argument type directly. Use OCaml<()> if needed for placeholder.",
            ));
        }
    }

    // Additional constraints for noalloc functions
    if data.noalloc {
        validate_noalloc_arguments(data)?;
    }

    Ok(())
}

/// Validates arguments specific to noalloc functions
fn validate_noalloc_arguments(data: &ExportedFnData) -> Result<(), Error> {
    // Disallow BoxRoot<T> arguments when noalloc is used
    for arg in &data.processed_args {
        if let InteropTypeDetail::BoxRoot { .. } = &arg.type_detail {
            return Err(Error::new_spanned(
                &arg.original_rust_type,
                "`BoxRoot<T>` arguments are not allowed when `noalloc` is used because BoxRoot implies allocation for rooting.",
            ));
        }
    }

    Ok(())
}

/// Validates return type constraints
fn validate_return_type(data: &ExportedFnData) -> Result<(), Error> {
    // Validate that BoxRoot<T> is not used as a return type
    if let InteropTypeDetail::BoxRoot { .. } = &data.return_interop_detail {
        return Err(Error::new_spanned(
            &data.user_return_type_ast, // Span of the user's return type
            "BoxRoot<T> cannot be used as a return type directly. Return OCaml<T> instead.",
        ));
    }

    Ok(())
}

/// Validates general function properties like visibility, async status, etc.
fn validate_function_properties(data: &ExportedFnData) -> Result<(), Error> {
    // Validate function visibility (must be public)
    if !matches!(data.visibility, syn::Visibility::Public(_)) {
        return Err(Error::new_spanned(
            &data.native_fn_name, // Span of the function name
            "Exported functions must be public (`pub`).",
        ));
    }

    // Validate function is not async
    if data.is_async {
        return Err(Error::new_spanned(
            &data.native_fn_name,
            "Exported functions cannot be `async`.",
        ));
    }

    // Validate function is not generic
    if data.has_generics {
        return Err(Error::new_spanned(
            &data.native_fn_name,
            "Exported functions cannot have generic parameters.",
        ));
    }

    // Validate function is not variadic
    if data.is_variadic {
        return Err(Error::new_spanned(
            &data.native_fn_name,
            "Exported functions cannot be variadic (e.g., `...`).",
        ));
    }

    // The declaration of the function in OCaml uses its name
    if let Some(attr) = data.attrs.iter().find(|attr| is_export_name(attr)) {
        return Err(Error::new_spanned(
            attr,
            "Exported functions always have their own name in OCaml, `export_name` is not supported.",
        ));
    }

    // Validate ABI
    validate_function_abi(data)?;

    Ok(())
}

/// Tells if this is `#[export_name = "..."]` or `#[unsafe(export_name = "...")]`
fn is_export_name(attr: &Attribute) -> bool {
    match &attr.meta {
        Meta::List(list) if list.path.is_ident("unsafe") => list
            .parse_args::<Meta>()
            .is_ok_and(|meta| meta.path().is_ident("export_name")),
        meta => meta.path().is_ident("export_name"),
    }
}

/// Validates the function's ABI
fn validate_function_abi(data: &ExportedFnData) -> Result<(), Error> {
    if let Some(abi) = &data.abi {
        if let Some(name) = &abi.name {
            // Not `C-unwind`: OCaml doesn't support unwinding through its frames
            if name.value() != "C" {
                return Err(Error::new_spanned(
                    abi,
                    "Exported functions must use the `extern \"C\"` ABI. Other ABIs are not supported.",
                ));
            }
        }
    }

    Ok(())
}
