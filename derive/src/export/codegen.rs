// SPDX-License-Identifier: MIT

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{ext::IdentExt, spanned::Spanned, Error, Ident, Pat};

use crate::export::{
    core::{ExportedFnData, InteropTypeDetail, PrimitiveInteropType, ProcessedArg},
    returns::body_as_expression,
};

/// The name of an argument in the generated code: the same that the user gave to it, unless the
/// pattern is something else, like `_`.
fn argument_ident(pattern: &Pat, default: impl FnOnce() -> Ident) -> Ident {
    match pattern {
        Pat::Ident(pattern) => pattern.ident.clone(),
        _ => default(),
    }
}

/// The name of the runtime. The arguments borrow it from the variable of the user, so that they
/// can't be used after anything that could move the values.
fn runtime_ident(data: &ExportedFnData) -> Ident {
    argument_ident(&data.runtime_arg_pat, || {
        format_ident!("__ocaml_interop_cr")
    })
}

/// Generate function parameter signature and initialization code for arguments
fn process_function_arguments(
    data: &ExportedFnData,
) -> Result<(Vec<TokenStream>, Vec<TokenStream>), Error> {
    let mut extern_c_fn_params_sig_parts = Vec::new();
    let mut initializations = Vec::new();
    let runtime_ident = runtime_ident(data);

    for (idx, arg) in data.processed_args.iter().enumerate() {
        let original_pat = &arg.pattern;
        let original_rust_ty = &arg.original_rust_type;
        let raw_ident = argument_ident(original_pat, || {
            format_ident!("__ocaml_interop_arg_{}", idx)
        });

        match &arg.type_detail {
            InteropTypeDetail::Primitive {
                primitive_type: PrimitiveInteropType::Bool,
                ..
            } => {
                let sig_part = quote_spanned! {original_rust_ty.span()=> #raw_ident: isize };
                extern_c_fn_params_sig_parts.push(sig_part);

                let init_part = quote_spanned! {original_rust_ty.span()=>
                    let #original_pat: #original_rust_ty = #raw_ident != 0;
                };
                initializations.push(init_part);
            }
            InteropTypeDetail::Primitive { .. } => {
                let sig_part =
                    quote_spanned! {original_rust_ty.span()=> #original_pat: #original_rust_ty };
                extern_c_fn_params_sig_parts.push(sig_part);
                // No special initialization for primitives
            }
            InteropTypeDetail::OCaml { inner_type, .. } => {
                let sig_part = quote_spanned! {original_rust_ty.span()=> #raw_ident: ::ocaml_interop::RawOCaml };
                extern_c_fn_params_sig_parts.push(sig_part);

                let init_part = quote_spanned! {original_rust_ty.span()=>
                    let #original_pat : #original_rust_ty = unsafe { ::ocaml_interop::OCaml::<#inner_type>::new(#runtime_ident, #raw_ident) };
                };
                initializations.push(init_part);
            }
            InteropTypeDetail::BoxRoot { inner_type, .. } => {
                let sig_part = quote_spanned! {original_rust_ty.span()=> #raw_ident: ::ocaml_interop::RawOCaml };
                extern_c_fn_params_sig_parts.push(sig_part);

                let init_part = quote_spanned! {original_rust_ty.span()=>
                    let #original_pat : #original_rust_ty = ::ocaml_interop::BoxRoot::new(unsafe {
                        ::ocaml_interop::OCaml::<#inner_type>::new(#runtime_ident, #raw_ident)
                    });
                };
                initializations.push(init_part);
            }
            InteropTypeDetail::Unit => {
                // This should be caught during parsing
                return Err(Error::new_spanned(
                    original_rust_ty,
                    "Internal error: Unit type encountered for argument in expansion phase.",
                ));
            }
        }
    }

    Ok((extern_c_fn_params_sig_parts, initializations))
}

/// Generate return type signature and expression logic
fn process_return_type(data: &ExportedFnData) -> Result<(TokenStream, TokenStream), Error> {
    let user_return_type_ast = &data.user_return_type_ast;
    let body_span = data.original_fn_block.span();
    let fn_body = body_as_expression(&data.original_fn_block);

    match &data.return_interop_detail {
        InteropTypeDetail::Unit => Ok((
            quote_spanned! {user_return_type_ast.span()=> -> ::ocaml_interop::RawOCaml },
            quote_spanned! {body_span=>
                #fn_body; // Execute for side effects
                ::ocaml_interop::internal::UNIT // Return OCaml's unit
            },
        )),
        // An `[@untagged]` value is an `intnat` for OCaml, that uses the whole register. A
        // Rust `bool` only sets the lowest byte in some architectures (e.g., x86-64), and the
        // others can have anything.
        InteropTypeDetail::Primitive {
            original_rust_type,
            primitive_type: PrimitiveInteropType::Bool,
        } => Ok((
            quote_spanned! {user_return_type_ast.span()=> -> isize },
            quote_spanned! {body_span=>
                let result_from_body: #original_rust_type = #fn_body;
                result_from_body as isize
            },
        )),
        InteropTypeDetail::Primitive {
            original_rust_type, ..
        } => {
            let ort_for_sig = original_rust_type.clone();
            Ok((
                quote_spanned! {user_return_type_ast.span()=> -> #ort_for_sig },
                quote_spanned! {body_span=>
                    let result_from_body: #original_rust_type = #fn_body;
                    result_from_body
                },
            ))
        }
        InteropTypeDetail::OCaml { wrapper_type, .. } => Ok((
            quote_spanned! {user_return_type_ast.span()=> -> ::ocaml_interop::RawOCaml },
            quote_spanned! {body_span=>
                let result_from_body: #wrapper_type = #fn_body;
                unsafe { result_from_body.raw() } // OCaml<T>.raw() returns RawOCaml
            },
        )),
        InteropTypeDetail::BoxRoot { .. } => {
            // This should have been caught by validation
            Err(Error::new_spanned(
                user_return_type_ast,
                "Internal error: BoxRoot<T> should not be possible as a return type in expansion phase.",
            ))
        }
    }
}

/// OCaml bytecode passes the arguments directly to the C functions that take up to this
/// many. The ones that take more receive an array with all the arguments, and its length.
const MAX_DIRECT_BYTECODE_ARGS: usize = 5;

/// Generate the expression that converts an argument received by the bytecode function
/// into what the native function expects
fn process_bytecode_argument(
    p_arg: &ProcessedArg,
    raw_val_ident: &syn::Ident,
) -> Result<TokenStream, Error> {
    match &p_arg.type_detail {
        InteropTypeDetail::OCaml { .. } | InteropTypeDetail::BoxRoot { .. } => {
            Ok(quote! { #raw_val_ident })
        }
        InteropTypeDetail::Primitive { .. } => {
            let conversion_fn_name_str = p_arg.type_detail.get_ocaml_to_rust_fn_name()?;
            let conversion_fn_name = format_ident!("{}", conversion_fn_name_str);
            let conversion_path = p_arg.type_detail.get_conversion_module_path_tokens();
            Ok(quote! { #conversion_path #conversion_fn_name(#raw_val_ident) })
        }
        InteropTypeDetail::Unit => Err(Error::new_spanned(
            &*p_arg.pattern,
            "Internal error: Unit type encountered for argument in bytecode generation.",
        )),
    }
}

/// The type of a parameter of the native function, as it is declared by [`process_function_arguments`]
fn native_param_type(arg: &ProcessedArg) -> TokenStream {
    match &arg.type_detail {
        InteropTypeDetail::Primitive {
            primitive_type: PrimitiveInteropType::Bool,
            ..
        } => quote! { isize },
        InteropTypeDetail::Primitive {
            original_rust_type, ..
        } => quote! { #original_rust_type },
        _ => quote! { ::ocaml_interop::RawOCaml },
    }
}

/// Generate bytecode version of the function if requested
fn generate_bytecode_function(
    data: &ExportedFnData,
    bytecode_fn_name: &syn::Ident,
) -> Result<TokenStream, Error> {
    let native_fn_name = &data.native_fn_name;
    let native_param_types = data.processed_args.iter().map(native_param_type);
    let (native_return_type, _) = process_return_type(data)?;
    let visibility = &data.visibility;
    let arg_count = data.processed_args.len();

    let raw_arg_idents = (0..arg_count)
        .map(|index| format_ident!("__ocaml_interop_arg_{}", index))
        .collect::<Vec<_>>();
    let native_call_args = data
        .processed_args
        .iter()
        .zip(&raw_arg_idents)
        .map(|(p_arg, raw_val_ident)| process_bytecode_argument(p_arg, raw_val_ident))
        .collect::<Result<Vec<_>, _>>()?;

    let return_conversion_logic = if data.return_interop_detail.is_primitive() {
        let alloc_fn_name_str = data.return_interop_detail.get_rust_to_ocaml_fn_name()?;
        let alloc_fn_name = format_ident!("{}", alloc_fn_name_str);
        let conversion_path = data
            .return_interop_detail
            .get_conversion_module_path_tokens();
        quote! { #conversion_path #alloc_fn_name(result) }
    } else {
        quote! { result }
    };

    let (attrs, params, raw_args_setup) = if arg_count <= MAX_DIRECT_BYTECODE_ARGS {
        let params = quote! { #(#raw_arg_idents: ::ocaml_interop::RawOCaml),* };
        (quote! {}, params, quote! {})
    } else {
        let params = quote! {
            __ocaml_interop_argv: *mut ::ocaml_interop::RawOCaml,
            __ocaml_interop_argn: ::core::ffi::c_int
        };
        let indices = 0..arg_count;
        let setup = quote! {
            if cfg!(debug_assertions) {
                if (__ocaml_interop_argn as usize) != #arg_count {
                    panic!("Bytecode function '{}' called with incorrect number of arguments: expected {}, got {}.",
                           stringify!(#bytecode_fn_name), #arg_count, __ocaml_interop_argn);
                }
            }
            #(
                let #raw_arg_idents = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(#indices)) };
            )*
        };
        // Only the OCaml runtime calls this function
        let attrs = quote! { #[allow(clippy::not_unsafe_ptr_arg_deref)] };
        (attrs, params, setup)
    };

    let allowed_lints = generate_allowed_lints(data);

    Ok(quote! {
        #[doc(hidden)]
        #[no_mangle]
        #attrs
        #allowed_lints
        #visibility extern "C" fn #bytecode_fn_name(#params) -> ::ocaml_interop::RawOCaml {
            // The path of the native function is not known, because it can be inside of an `impl`
            extern "C" {
                fn #native_fn_name(#(#raw_arg_idents: #native_param_types),*) #native_return_type;
            }

            #raw_args_setup
            let result = unsafe { #native_fn_name(#(#native_call_args),*) };
            #return_conversion_logic
        }
    })
}

/// Generate the description of a type of the signature
fn describe_signature_type(type_detail: &InteropTypeDetail) -> TokenStream {
    let (ty, passing) = match type_detail {
        InteropTypeDetail::Unit => (
            quote! { ::ocaml_interop::describe::TypeExpr::named("unit") },
            quote! { Value },
        ),
        InteropTypeDetail::Primitive { primitive_type, .. } => {
            let (name, passing) = match primitive_type {
                PrimitiveInteropType::F64 => ("float", quote! { Unboxed }),
                PrimitiveInteropType::I64 => ("int64", quote! { Unboxed }),
                PrimitiveInteropType::I32 => ("int32", quote! { Unboxed }),
                PrimitiveInteropType::Bool => ("bool", quote! { Untagged }),
                PrimitiveInteropType::ISize => ("int", quote! { Untagged }),
            };
            (
                quote! { ::ocaml_interop::describe::TypeExpr::named(#name) },
                passing,
            )
        }
        InteropTypeDetail::OCaml { inner_type, .. }
        | InteropTypeDetail::BoxRoot { inner_type, .. } => (
            quote! { ::ocaml_interop::internal::Describe::<#inner_type>::new().__ocaml_interop_describe() },
            quote! { Value },
        ),
    };
    quote! {
        ::ocaml_interop::describe::SignatureType::new(
            #ty,
            ::ocaml_interop::describe::Passing::#passing,
        )
    }
}

/// Generate the description of the function, that is used to generate its OCaml declaration.
///
/// It is a function that is found by the `signature!` macro. Its name must not be one that the crate
/// can use for something else, like the name of the exported function in another namespace.
fn generate_signature(data: &ExportedFnData) -> TokenStream {
    let native_fn_name = &data.native_fn_name;
    let signature_fn_name = signature_fn_name(native_fn_name, Span::call_site());
    let visibility = &data.visibility;
    let name = native_fn_name.unraw().to_string();
    let bytecode_name = match bytecode_stub_name(data) {
        Some(bytecode_fn_name) => {
            let bytecode_name = bytecode_fn_name.unraw().to_string();
            quote! { ::core::option::Option::Some(#bytecode_name) }
        }
        None => quote! { ::core::option::Option::None },
    };
    let noalloc = data.noalloc;
    let params = data
        .processed_args
        .iter()
        .map(|arg| describe_signature_type(&arg.type_detail));
    let result = describe_signature_type(&data.return_interop_detail);
    let allowed_lints = generate_allowed_lints(data);

    quote! {
        #[doc(hidden)]
        #allowed_lints
        #visibility fn #signature_fn_name() -> ::ocaml_interop::describe::Signature {
            let mut __signature = ::ocaml_interop::describe::Signature::new(
                #name,
                ::ocaml_interop::internal::vec![#(#params),*],
                #result,
            );
            __signature.bytecode_name = #bytecode_name;
            __signature.noalloc = #noalloc;
            __signature
        }
    }
}

fn signature_fn_name(native_fn_name: &syn::Ident, span: Span) -> syn::Ident {
    format_ident!(
        "__ocaml_interop_signature_of_{}",
        native_fn_name,
        span = span
    )
}

/// `signature!(path::of::function)`
pub(crate) fn expand_signature(mut path: syn::Path) -> Result<TokenStream, Error> {
    let error = Error::new(path.span(), "expected the path of an exported function");
    match path.segments.last_mut() {
        Some(function) if function.arguments.is_none() => {
            function.ident = signature_fn_name(&function.ident, function.ident.span());
            Ok(quote! { #path() })
        }
        _ => Err(error),
    }
}

/// The lints that the exported function allows, for the other functions that are generated from it.
///
/// They use the same types, so they can trigger the same lints, but not always. That is why
/// `expect` is replaced by `allow`.
fn generate_allowed_lints(data: &ExportedFnData) -> TokenStream {
    let lints = data.attrs.iter().filter_map(|attr| match &attr.meta {
        syn::Meta::List(list) if list.path.is_ident("allow") || list.path.is_ident("expect") => {
            Some(&list.tokens)
        }
        _ => None,
    });
    quote! { #(#[allow(#lints)])* }
}

fn requires_bytecode_stub(data: &ExportedFnData) -> bool {
    let has_many_args = data.processed_args.len() > 5;
    let has_primitive_arg = data
        .processed_args
        .iter()
        .any(|arg| arg.type_detail.is_primitive());
    let has_primitive_return = data.return_interop_detail.is_primitive();
    has_many_args || has_primitive_arg || has_primitive_return
}

fn bytecode_stub_name(data: &ExportedFnData) -> Option<syn::Ident> {
    data.bytecode_fn_name_opt.clone().or_else(|| {
        requires_bytecode_stub(data).then(|| {
            let native_fn_name = &data.native_fn_name;
            format_ident!("__ocaml_interop_{}_byte", native_fn_name)
        })
    })
}

/// Main entry point for generating export function code
pub(crate) fn expand_function_from_data(data: &ExportedFnData) -> Result<TokenStream, Error> {
    // Step 1: Generate runtime handle recovery code
    let runtime_ident = runtime_ident(data);
    let runtime_mutability = match &*data.runtime_arg_pat {
        Pat::Ident(pattern) => pattern.mutability,
        _ => None,
    };
    let runtime_arg_ty = &data.runtime_arg_ty;
    // The handle must be a local variable. With a `'static` reference, the values created
    // or received by the function could outlive the call without being rooted.
    let runtime_handle_recovery = if data.noalloc {
        quote! {
            let __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
            let #runtime_mutability #runtime_ident : #runtime_arg_ty = &__ocaml_interop_runtime;
        }
    } else {
        quote! {
            let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
            let #runtime_mutability #runtime_ident : #runtime_arg_ty = &mut __ocaml_interop_runtime;
        }
    };

    // Step 2: Process function arguments
    let (extern_c_fn_params_sig_parts, initializations) = process_function_arguments(data)?;

    // Step 3: Process return type
    let (extern_c_return_type_sig, final_return_expression_logic) = process_return_type(data)?;

    // Step 4: Build the main logic block
    let main_logic_block = quote! {
        #runtime_handle_recovery
        #(#initializations)*
        #final_return_expression_logic
    };

    // Step 5: Apply panic handling if needed
    let final_panic_handled_logic = if data.noalloc || data.no_panic_catch {
        main_logic_block.clone() // No panic catching
    } else {
        // Default: catch panics
        quote! {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| {
                #main_logic_block
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        // This part should be unreachable as the above function raises an OCaml exception and doesn't return.
                        ::std::unreachable!("process_panic_payload_and_raise_ocaml_exception should not return");
                    }
                }
            }
        }
    };

    // Step 6: Generate the native function implementation
    let attrs = &data.attrs;
    let visibility = &data.visibility;
    let native_fn_name = &data.native_fn_name;
    let native_fn_impl = quote! {
        #(#attrs)*
        #[no_mangle]
        #visibility extern "C" fn #native_fn_name(#(#extern_c_fn_params_sig_parts),*) #extern_c_return_type_sig {
            #final_panic_handled_logic
        }
    };

    // Step 7: Build result collection, starting with the native function and its description
    let mut all_generated_code = vec![native_fn_impl, generate_signature(data)];

    // Step 8: Generate bytecode function if needed
    if let Some(bytecode_fn_name) = bytecode_stub_name(data) {
        let bytecode_fn_impl = generate_bytecode_function(data, &bytecode_fn_name)?;
        all_generated_code.push(bytecode_fn_impl);
    }

    Ok(quote! { #(#all_generated_code)* })
}
