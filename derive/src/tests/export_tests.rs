// SPDX-License-Identifier: MIT

use crate::export_internal_logic;

use pretty_assertions::assert_eq;
use proc_macro2::TokenStream;
use quote::{quote, ToTokens};
use syn::{parse2, Item};

/// Helper function to extract these parts of the generated code:
/// - native function (main export function with #[no_mangle] and extern "C")
/// - bytecode function (optional, for bytecode support)
///
/// The description of the function is tested in the `ocaml-interop-bindgen` crate.
fn extract_generated_functions(tokens: TokenStream) -> (TokenStream, Option<TokenStream>) {
    let parsed: syn::File = parse2(tokens).expect("Failed to parse generated tokens");

    let mut native_fn = None;
    let mut bytecode_fn = None;

    for item in parsed.items {
        if let Item::Fn(func) = item {
            let name = func.sig.ident.to_string();
            if name.starts_with("__ocaml_interop_signature_of_") {
                continue;
            } else if name.ends_with("_byte") {
                bytecode_fn = Some(quote! { #func });
            } else {
                native_fn = Some(quote! { #func });
            }
        }
    }

    let native = native_fn.expect("No native export function found in generated code");
    (native, bytecode_fn)
}

/// Helper function to extract only the main exported function (for backward compatibility)
fn extract_main_export_function(tokens: TokenStream) -> TokenStream {
    let (native_fn, _) = extract_generated_functions(tokens);
    native_fn
}

#[test]
fn test_simple_function_no_args_no_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn simple_test_fn(cr: &mut OCamlRuntime, _unused: OCaml<()>) {
            println!("Test");
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn simple_test_fn(_unused: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let _unused: OCaml<()> = unsafe { ::ocaml_interop::OCaml::<()>::new(cr, _unused) };
                {
                    println!("Test");
                };
                ::ocaml_interop::internal::UNIT
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_f64_arg_and_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn multiply_by_two(cr: &mut OCamlRuntime, num: f64) -> f64 {
            num * 2.0
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn multiply_by_two(num: f64) -> f64 {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let result_from_body: f64 = {
                    num * 2.0
                };
                result_from_body
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_auto_bytecode_generation_for_direct_primitive_export() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn multiply_by_two(cr: &mut OCamlRuntime, num: f64) -> f64 {
            num * 2.0
        }
    };

    let expected_bytecode_part = quote! {
        #[doc(hidden)]
        #[no_mangle]
        pub extern "C" fn __ocaml_interop_multiply_by_two_byte(
            __ocaml_interop_arg_0: ::ocaml_interop::RawOCaml
        ) -> ::ocaml_interop::RawOCaml {
            extern "C" {
                fn multiply_by_two(__ocaml_interop_arg_0: f64) -> f64;
            }
            let result = unsafe { multiply_by_two(::ocaml_interop::internal::float_val(__ocaml_interop_arg_0)) };
            ::ocaml_interop::internal::alloc_float(result)
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    let (_, actual_bytecode) = extract_generated_functions(actual_expansion);

    assert!(
        actual_bytecode.is_some(),
        "Bytecode function should be generated automatically"
    );
    assert_eq!(
        actual_bytecode.unwrap().to_string(),
        expected_bytecode_part.to_string()
    );
}

#[test]
fn test_ocaml_string_arg_and_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn greet(cr: &mut OCamlRuntime, name: OCaml<String>) -> OCaml<String> {
            let rust_name: String = name.to_rust();
            let greeting = format!("Hello, {}!", rust_name);
            OCaml::of_rust(cr, &greeting)
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn greet(name: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let name: OCaml<String> = unsafe { ::ocaml_interop::OCaml::<String>::new(cr, name) };
                let result_from_body: OCaml<String> = {
                    let rust_name: String = name.to_rust();
                    let greeting = format!("Hello, {}!", rust_name);
                    OCaml::of_rust(cr, &greeting)
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    // Extract only the main export function for comparison
    let actual_main_fn = extract_main_export_function(actual_expansion);

    assert_eq!(actual_main_fn.to_string(), expected_expansion.to_string());
}

#[test]
fn test_boxroot_ocaml_string_arg() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn get_string_len(cr: &mut OCamlRuntime, s: BoxRoot<String>) -> OCaml<isize> {
            let rust_s: String = s.to_rust(cr);
            OCaml::of_rust(cr, &(rust_s.len() as isize))
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn get_string_len(s: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let s: BoxRoot<String> = ::ocaml_interop::BoxRoot::new(unsafe {
                    ::ocaml_interop::OCaml::<String>::new(cr, s)
                });
                let result_from_body: OCaml<isize> = {
                    let rust_s: String = s.to_rust(cr);
                    OCaml::of_rust(cr, &(rust_s.len() as isize))
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_no_panic_catch_attribute() {
    let attributes = quote! { no_panic_catch };
    let input_function = quote! {
        pub fn function_that_might_panic(cr: &mut OCamlRuntime, _unused: OCaml<()>) {
            // This function could panic, but with no_panic_catch, it won't be caught by the macro.
            println!("Potentially panicking function");
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn function_that_might_panic(_unused: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
            let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
            let _unused: OCaml<()> = unsafe { ::ocaml_interop::OCaml::<()>::new(cr, _unused) };
            {
                println!("Potentially panicking function");
            };
            ::ocaml_interop::internal::UNIT
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_bytecode_attribute_simple() {
    let attributes = quote! { bytecode = "test_fn_byte" };
    let input_function = quote! {
        pub fn test_fn(cr: &mut OCamlRuntime, _unused: OCaml<()>) {
            println!("Test");
        }
    };

    let expected_native_part = quote! {
        #[no_mangle]
        pub extern "C" fn test_fn(_unused: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let _unused: OCaml<()> = unsafe { ::ocaml_interop::OCaml::<()>::new(cr, _unused) };
                {
                    println!("Test");
                };
                ::ocaml_interop::internal::UNIT
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let expected_bytecode_part = quote! {
        #[doc(hidden)]
        #[no_mangle]
        pub extern "C" fn test_fn_byte(__ocaml_interop_arg_0: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            extern "C" {
                fn test_fn(__ocaml_interop_arg_0: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml;
            }
            let result = unsafe { test_fn(__ocaml_interop_arg_0) };
            result
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    // For bytecode tests, extract and test all three parts
    let (actual_native, actual_bytecode) = extract_generated_functions(actual_expansion);

    // Test native function
    assert_eq!(actual_native.to_string(), expected_native_part.to_string());

    // Test bytecode function
    assert!(
        actual_bytecode.is_some(),
        "Bytecode function should be generated"
    );
    assert_eq!(
        actual_bytecode.unwrap().to_string(),
        expected_bytecode_part.to_string()
    );

    // Signature function should also be present (we can add specific tests for it later)
}

#[test]
fn test_bytecode_attribute_with_int_arg_and_return() {
    let attributes = quote! { bytecode = "add_one_byte" };
    let input_function = quote! {
        pub fn add_one(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> {
            let rust_num: i64 = num.to_rust();
            OCaml::of_rust(cr, &(rust_num + 1))
        }
    };

    let expected_native_part = quote! {
        #[no_mangle]
        pub extern "C" fn add_one(num: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let num: OCaml<OCamlInt> = unsafe { ::ocaml_interop::OCaml::<OCamlInt>::new(cr, num) };
                let result_from_body: OCaml<OCamlInt> = {
                    let rust_num: i64 = num.to_rust();
                    OCaml::of_rust(cr, &(rust_num + 1))
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let expected_bytecode_part = quote! {
        #[doc(hidden)]
        #[no_mangle]
        pub extern "C" fn add_one_byte(__ocaml_interop_arg_0: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            extern "C" {
                fn add_one(__ocaml_interop_arg_0: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml;
            }
            let result = unsafe { add_one(__ocaml_interop_arg_0) };
            result
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    // For bytecode tests, extract and test all three parts
    let (actual_native, actual_bytecode) = extract_generated_functions(actual_expansion);

    // Test native function
    assert_eq!(actual_native.to_string(), expected_native_part.to_string());

    // Test bytecode function
    assert!(
        actual_bytecode.is_some(),
        "Bytecode function should be generated"
    );
    assert_eq!(
        actual_bytecode.unwrap().to_string(),
        expected_bytecode_part.to_string()
    );

    // Signature function should also be present (we can add specific tests for it later)
}

#[test]
fn test_multiple_args_mixed_types() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn process_data(
            cr: &mut OCamlRuntime,
            name: OCaml<String>,
            count: OCaml<OCamlInt>,
            is_active: OCaml<bool>,
            score: f64
        ) -> OCaml<String> {
            let rust_name: String = name.to_rust();
            let rust_count: i64 = count.to_rust();
            let rust_is_active: bool = is_active.to_rust();
            let result_string = format!(
                "Processed: {} with count {}, active: {}, score: {}",
                rust_name,
                rust_count,
                rust_is_active,
                score
            );
            OCaml::of_rust(cr, &result_string)
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn process_data(
            name: ::ocaml_interop::RawOCaml,
            count: ::ocaml_interop::RawOCaml,
            is_active: ::ocaml_interop::RawOCaml,
            score: f64
        ) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let name: OCaml<String> = unsafe { ::ocaml_interop::OCaml::<String>::new(cr, name) };
                let count: OCaml<OCamlInt> = unsafe { ::ocaml_interop::OCaml::<OCamlInt>::new(cr, count) };
                let is_active: OCaml<bool> = unsafe { ::ocaml_interop::OCaml::<bool>::new(cr, is_active) };
                let result_from_body: OCaml<String> = {
                    let rust_name: String = name.to_rust();
                    let rust_count: i64 = count.to_rust();
                    let rust_is_active: bool = is_active.to_rust();
                    let result_string = format!(
                        "Processed: {} with count {}, active: {}, score: {}",
                        rust_name,
                        rust_count,
                        rust_is_active,
                        score
                    );
                    OCaml::of_rust(cr, &result_string)
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_complex_ocaml_types_list_option() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn process_string_list(
            cr: &mut OCamlRuntime,
            list: OCaml<OCamlList<String>>,
            threshold: OCaml<OCamlInt>
        ) -> OCaml<Option<i64>> {
            let rust_list: Vec<String> = list.to_rust();
            let rust_threshold: i64 = threshold.to_rust();
            if rust_list.len() > rust_threshold as usize {
                OCaml::of_rust(cr, &Some(rust_list.len() as i64))
            } else {
                OCaml::of_rust(cr, &None)
            }
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn process_string_list(
            list: ::ocaml_interop::RawOCaml,
            threshold: ::ocaml_interop::RawOCaml
        ) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let list: OCaml<OCamlList<String> > = unsafe { ::ocaml_interop::OCaml::<OCamlList<String> >::new(cr, list) };
                let threshold: OCaml<OCamlInt> = unsafe { ::ocaml_interop::OCaml::<OCamlInt>::new(cr, threshold) };
                let result_from_body: OCaml<Option<i64> > = {
                    let rust_list: Vec<String> = list.to_rust();
                    let rust_threshold: i64 = threshold.to_rust();
                    if rust_list.len() > rust_threshold as usize {
                        OCaml::of_rust(cr, &Some(rust_list.len() as i64))
                    } else {
                        OCaml::of_rust(cr, &None)
                    }
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_fully_qualified_paths_args_and_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn process_fully_qualified(
            cr: &mut ::ocaml_interop::OCamlRuntime,
            name: ::ocaml_interop::OCaml<String>,
            count: ::ocaml_interop::BoxRoot<::ocaml_interop::OCamlInt>
        ) -> ::ocaml_interop::OCaml<String> {
            let rust_name: String = name.to_rust();
            let rust_count: i64 = count.to_rust(cr); // BoxRoot needs cr for to_rust
            let result_string = format!(
                "Name: {}, Count: {}",
                rust_name,
                rust_count
            );
            ::ocaml_interop::OCaml::of_rust(cr, &result_string)
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn process_fully_qualified(
            name: ::ocaml_interop::RawOCaml,
            count: ::ocaml_interop::RawOCaml
        ) -> ::ocaml_interop::RawOCaml {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut ::ocaml_interop::OCamlRuntime = &mut __ocaml_interop_runtime;
                let name: ::ocaml_interop::OCaml<String> = unsafe { ::ocaml_interop::OCaml::<String>::new(cr, name) };
                let count: ::ocaml_interop::BoxRoot<::ocaml_interop::OCamlInt> = ::ocaml_interop::BoxRoot::new(unsafe {
                    ::ocaml_interop::OCaml::<::ocaml_interop::OCamlInt>::new(cr, count)
                });
                let result_from_body: ::ocaml_interop::OCaml<String> = {
                    let rust_name: String = name.to_rust();
                    let rust_count: i64 = count.to_rust(cr);
                    let result_string = format!("Name: {}, Count: {}", rust_name, rust_count);
                    ::ocaml_interop::OCaml::of_rust(cr, &result_string)
                };
                unsafe { result_from_body.raw() }
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_error_unwind_abi() {
    let input_function = quote! {
        pub extern "C-unwind" fn unwinding_fn(cr: &mut OCamlRuntime, num: f64) -> f64 { num }
    };
    let result = export_internal_logic(quote! {}, input_function);
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("must use the `extern \"C\"` ABI"),
        "{message}"
    );
}

#[test]
fn test_lifetimes_in_ocaml_types() {
    let expand =
        |input_function| export_internal_logic(quote! {}, input_function).map(|ts| ts.to_string());
    let explicit = expand(quote! {
        pub fn same(cr: &mut OCamlRuntime, s: OCaml<'_, String>) -> OCaml<'_, String> { s }
    });
    let elided = expand(quote! {
        pub fn same(cr: &mut OCamlRuntime, s: OCaml<String>) -> OCaml<String> { s }
    });
    // The only difference is in the types written by the user
    assert_eq!(
        explicit.unwrap().replace("OCaml < '_ , ", "OCaml < "),
        elided.unwrap()
    );
}

#[test]
fn test_return_leaves_the_body() {
    let expanded = |input_function| {
        export_internal_logic(quote! {}, input_function)
            .unwrap()
            .to_string()
    };
    let count = |text: &str, word: &str| text.split(' ').filter(|w| *w == word).count();

    let with_returns = expanded(quote! {
        pub fn f(cr: &mut OCamlRuntime, a: OCaml<String>, b: bool) -> OCaml<String> {
            let closure = |x: i64| { return x; };
            fn function(x: i64) -> i64 { return x; }
            while b {
                if b { return a; }
            }
            match b { true => return a, false => { return a } }
        }
    });
    assert_eq!(count(&with_returns, "return"), 2, "{with_returns}");
    assert_eq!(count(&with_returns, "break"), 3, "{with_returns}");
    assert!(
        with_returns.contains("break '__ocaml_interop_body a"),
        "{with_returns}"
    );

    // The body is not labelled if it isn't necessary
    let without_returns = expanded(quote! {
        pub fn f(cr: &mut OCamlRuntime, a: OCaml<String>) -> OCaml<String> { a }
    });
    assert!(!without_returns.contains("__ocaml_interop_body"));
}

#[test]
fn test_error_no_args_other_than_runtime() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn only_runtime_arg_fn(cr: &mut OCamlRuntime) {
            // This function should fail to compile because it lacks
            // a non-runtime argument.
            println!("This should not compile successfully.");
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);

    assert!(
        actual_expansion_result.is_err(),
        "Macro expansion should have failed for a function with only a runtime argument."
    );

    if let Err(e) = actual_expansion_result {
        let error_message = e.to_string();
        assert!(
            error_message.contains(
                "OCaml functions must take at least one argument in addition to the OCamlRuntime"
            ),
            "Error message did not contain the expected text. Got: {}",
            error_message
        );
    }
}

#[test]
fn test_noalloc_attribute_simple() {
    let attributes = quote! { noalloc };
    let input_function = quote! {
        pub fn simple_noalloc_fn(cr: &OCamlRuntime, _unused: OCaml<()>) {
            // This function is marked noalloc
            // OCaml values should not be allocated here.
            // Panics are not caught.
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn simple_noalloc_fn(_unused: ::ocaml_interop::RawOCaml) -> ::ocaml_interop::RawOCaml {
            let __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
            let cr : &OCamlRuntime = &__ocaml_interop_runtime;
            let _unused: OCaml<()> = unsafe { ::ocaml_interop::OCaml::<()>::new(cr, _unused) };
            {
                // This function is marked noalloc
                // OCaml values should not be allocated here.
                // Panics are not caught.
            };
            ::ocaml_interop::internal::UNIT
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed for noalloc: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_error_noalloc_with_mutable_runtime() {
    let attributes = quote! { noalloc };
    let input_function = quote! {
        pub fn noalloc_mutable_fail(cr: &mut OCamlRuntime, _unused: OCaml<()>) {
            // This should fail validation
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_err(),
        "Macro expansion should have failed for noalloc with &mut OCamlRuntime"
    );

    if let Err(e) = actual_expansion_result {
        let error_message = e.to_string();
        assert!(
            error_message.contains("When `noalloc` is used, OCaml runtime argument must be an immutable reference (e.g., &OCamlRuntime)"),
            "Error message did not contain the expected text for noalloc with mutable runtime. Got: {}",
            error_message
        );
    }
}

#[test]
fn test_error_alloc_with_immutable_runtime() {
    let attributes = quote! {}; // No noalloc
    let input_function = quote! {
        pub fn alloc_immutable_fail(cr: &OCamlRuntime, _unused: OCaml<()>) {
            // This should fail validation
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_err(),
        "Macro expansion should have failed for alloc (default) with &OCamlRuntime"
    );

    if let Err(e) = actual_expansion_result {
        let error_message = e.to_string();
        assert!(
            error_message.contains("OCaml runtime argument must be a mutable reference (e.g., &mut OCamlRuntime). Use `#[export(noalloc)]` for an immutable reference."),
            "Error message did not contain the expected text for alloc with immutable runtime. Got: {}",
            error_message
        );
    }
}

#[test]
fn test_i64_arg_and_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn process_i64(cr: &mut OCamlRuntime, val: i64) -> i64 {
            val * 2
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn process_i64(val: i64) -> i64 {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let result_from_body: i64 = {
                    val * 2
                };
                result_from_body
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_bool_arg_and_return() {
    let attributes = quote! {};
    let input_function = quote! {
        pub fn process_bool(cr: &mut OCamlRuntime, val: bool) -> bool {
            !val
        }
    };

    let expected_expansion = quote! {
        #[no_mangle]
        pub extern "C" fn process_bool(val: isize) -> isize {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr : &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let val: bool = val != 0;
                let result_from_body: bool = {
                    !val
                };
                result_from_body as isize
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    assert_eq!(
        extract_main_export_function(actual_expansion).to_string(),
        expected_expansion.to_string()
    );
}

#[test]
fn test_bytecode_all_primitives_args_and_return() {
    let attributes = quote! { bytecode = "process_all_primitives_byte" };
    let input_function = quote! {
        pub fn process_all_primitives(
            cr: &mut OCamlRuntime,
            arg_i64: i64,
            arg_f64: f64,
            arg_bool: bool,
            arg_isize: isize,
            arg_i32: i32,
            arg_ocaml_int: OCaml<OCamlInt>
        ) -> i64 {
            let ocaml_int_val: i64 = arg_ocaml_int.to_rust();
            arg_i64 + (arg_f64 as i64) + (if arg_bool { 1 } else { 0 }) + (arg_isize as i64) + (arg_i32 as i64) + ocaml_int_val
        }
    };

    let expected_native_part = quote! {
        #[no_mangle]
        pub extern "C" fn process_all_primitives(
            arg_i64: i64,
            arg_f64: f64,
            arg_bool: isize,
            arg_isize: isize,
            arg_i32: i32,
            arg_ocaml_int: ::ocaml_interop::RawOCaml
        ) -> i64 {
            let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(| | {
                let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::local_runtime_handle() };
                let cr: &mut OCamlRuntime = &mut __ocaml_interop_runtime;
                let arg_bool: bool = arg_bool != 0;
                let arg_ocaml_int: OCaml<OCamlInt> = unsafe { ::ocaml_interop::OCaml::<OCamlInt>::new(cr, arg_ocaml_int) };
                let result_from_body: i64 = {
                    let ocaml_int_val: i64 = arg_ocaml_int.to_rust();
                    arg_i64 + (arg_f64 as i64) + (if arg_bool { 1 } else { 0 }) + (arg_isize as i64) + (arg_i32 as i64) + ocaml_int_val
                };
                result_from_body
            }));
            match result {
                Ok(value) => value,
                Err(panic_payload) => {
                    unsafe {
                        ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                        ::std::unreachable!(
                            "process_panic_payload_and_raise_ocaml_exception should not return"
                        );
                    }
                }
            }
        }
    };

    let expected_bytecode_part = quote! {
        #[doc(hidden)]
        #[no_mangle]
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub extern "C" fn process_all_primitives_byte(
            __ocaml_interop_argv: *mut ::ocaml_interop::RawOCaml,
            __ocaml_interop_argn: ::core::ffi::c_int
        ) -> ::ocaml_interop::RawOCaml {
            extern "C" {
                fn process_all_primitives(
                    __ocaml_interop_arg_0: i64,
                    __ocaml_interop_arg_1: f64,
                    __ocaml_interop_arg_2: isize,
                    __ocaml_interop_arg_3: isize,
                    __ocaml_interop_arg_4: i32,
                    __ocaml_interop_arg_5: ::ocaml_interop::RawOCaml
                ) -> i64;
            }
            if cfg!(debug_assertions) {
                if (__ocaml_interop_argn as usize) != 6usize {
                    panic!(
                        "Bytecode function '{}' called with incorrect number of arguments: expected {}, got {}.",
                        stringify!(process_all_primitives_byte),
                        6usize,
                        __ocaml_interop_argn
                    );
                }
            }
            let __ocaml_interop_arg_0 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(0usize)) };
            let __ocaml_interop_arg_1 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(1usize)) };
            let __ocaml_interop_arg_2 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(2usize)) };
            let __ocaml_interop_arg_3 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(3usize)) };
            let __ocaml_interop_arg_4 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(4usize)) };
            let __ocaml_interop_arg_5 = unsafe { ::core::ptr::read(__ocaml_interop_argv.add(5usize)) };
            let result = unsafe { process_all_primitives(
                ::ocaml_interop::internal::int64_val(__ocaml_interop_arg_0),
                ::ocaml_interop::internal::float_val(__ocaml_interop_arg_1),
                ::ocaml_interop::internal::int_val(__ocaml_interop_arg_2),
                ::ocaml_interop::internal::int_val(__ocaml_interop_arg_3),
                ::ocaml_interop::internal::int32_val(__ocaml_interop_arg_4),
                __ocaml_interop_arg_5
            ) };
            ::ocaml_interop::internal::alloc_int64(result)
        }
    };

    let actual_expansion_result = export_internal_logic(attributes, input_function);
    assert!(
        actual_expansion_result.is_ok(),
        "Macro expansion failed: {:?}",
        actual_expansion_result.err().map(|e| e.to_string())
    );
    let actual_expansion = actual_expansion_result.unwrap();

    // For bytecode tests, extract and test all three parts
    let (actual_native, actual_bytecode) = extract_generated_functions(actual_expansion);

    // Test native function
    assert_eq!(actual_native.to_string(), expected_native_part.to_string());

    // Test bytecode function
    assert!(
        actual_bytecode.is_some(),
        "Bytecode function should be generated"
    );
    assert_eq!(
        actual_bytecode.unwrap().to_string(),
        expected_bytecode_part.to_string()
    );

    // Signature function should also be present (we can add specific tests for it later)
}

#[test]
fn test_bytecode_attribute_rejects_invalid_names() {
    let input_function = quote! {
        pub fn test_fn(cr: &mut OCamlRuntime, arg: OCaml<OCamlInt>) -> OCaml<OCamlInt> { arg }
    };
    let error = export_internal_logic(quote! { bytecode = "test-fn" }, input_function)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("`test-fn` is not a valid name"),
        "Unexpected error: {error}"
    );
}

#[test]
fn test_bytecode_attribute_accepts_raw_identifiers() {
    let input_function = quote! {
        pub fn test_fn(cr: &mut OCamlRuntime, arg: OCaml<OCamlInt>) -> OCaml<OCamlInt> { arg }
    };
    let expansion = export_internal_logic(quote! { bytecode = "r#type" }, input_function)
        .unwrap()
        .to_string();
    assert!(
        expansion.contains("fn r#type"),
        "Unexpected code: {expansion}"
    );
}

#[test]
fn test_bytecode_up_to_5_args_are_passed_directly() {
    for arg_count in 1..=7 {
        let args = (0..arg_count).map(|i| quote::format_ident!("arg{i}"));
        let input_function = quote! {
            pub fn sum(_cr: &mut OCamlRuntime, #(#args: isize),*) -> isize { 0 }
        };
        let expansion = export_internal_logic(quote! { bytecode = "sum_byte" }, input_function)
            .unwrap()
            .to_string();
        assert_eq!(
            expansion.contains("__ocaml_interop_argv"),
            arg_count > 5,
            "{arg_count} args"
        );
    }
}

#[test]
fn test_patterns_of_the_arguments() {
    let input_function = quote! {
        pub fn patterns(_: &mut OCamlRuntime, mut a: OCaml<String>, _: BoxRoot<String>, _: bool, mut b: f64) {}
    };

    let native_fn =
        extract_main_export_function(export_internal_logic(quote! {}, input_function).unwrap())
            .to_string();

    let params = quote! {
        a: ::ocaml_interop::RawOCaml,
        __ocaml_interop_arg_1: ::ocaml_interop::RawOCaml,
        __ocaml_interop_arg_2: isize,
        mut b: f64
    };
    assert!(native_fn.contains(&format!("({params})")), "{native_fn}");
    for initialization in [
        quote! { let __ocaml_interop_cr: &mut OCamlRuntime = &mut __ocaml_interop_runtime; },
        quote! {
            let mut a: OCaml<String> =
                unsafe { ::ocaml_interop::OCaml::<String>::new(__ocaml_interop_cr, a) };
        },
        quote! {
            let _: BoxRoot<String> = ::ocaml_interop::BoxRoot::new(unsafe {
                ::ocaml_interop::OCaml::<String>::new(__ocaml_interop_cr, __ocaml_interop_arg_1)
            });
        },
        quote! { let _: bool = __ocaml_interop_arg_2 != 0; },
    ] {
        assert!(
            native_fn.contains(&initialization.to_string()),
            "{initialization} is not in {native_fn}"
        );
    }
}

#[test]
fn test_attributes_are_kept() {
    let attributes = quote! {
        #[doc = " Documented"]
        #[allow(unused_variables)]
        #[must_use]
    };
    let input_function = quote! {
        #attributes
        pub fn with_attributes(cr: &mut OCamlRuntime, a: f64) -> f64 { a }
    };

    let (native_fn, bytecode_fn) =
        extract_generated_functions(export_internal_logic(quote! {}, input_function).unwrap());

    let start = quote! { #attributes #[no_mangle] pub extern "C" fn with_attributes }.to_string();
    assert!(native_fn.to_string().starts_with(&start), "{native_fn}");
    let bytecode_fn = bytecode_fn.unwrap().to_string();
    assert!(!bytecode_fn.contains("Documented"), "{bytecode_fn}");
}

#[test]
fn test_paths_of_the_runtime() {
    let export = |ty: TokenStream| {
        let input_function = quote! { pub fn function(cr: &mut #ty, a: OCaml<String>) {} };
        export_internal_logic(quote! {}, input_function)
    };

    for ty in [
        quote! { OCamlRuntime },
        quote! { ::ocaml_interop::OCamlRuntime },
        quote! { prelude::OCamlRuntime },
    ] {
        assert!(export(ty.clone()).is_ok(), "{ty}");
    }
    for ty in [
        quote! { Runtime },
        quote! { OCamlRuntime<u8> },
        quote! { (OCamlRuntime,) },
    ] {
        let error = export(ty.clone()).unwrap_err().to_string();
        assert!(error.contains("OCamlRuntime reference"), "{ty}: {error}");
    }
}

#[test]
fn test_error_runtime_pattern_and_export_name() {
    for (input_function, expected) in [
        (
            quote! { pub fn function(ref cr: &mut OCamlRuntime, a: OCaml<String>) {} },
            "an identifier or `_`",
        ),
        (
            quote! {
                #[export_name = "another"]
                pub fn function(cr: &mut OCamlRuntime, a: OCaml<String>) {}
            },
            "`export_name` is not supported",
        ),
        (
            quote! {
                #[unsafe(export_name = "another")]
                pub fn function(cr: &mut OCamlRuntime, a: OCaml<String>) {}
            },
            "`export_name` is not supported",
        ),
    ] {
        let error = export_internal_logic(quote! {}, input_function)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn test_allowed_lints_apply_to_all_the_generated_functions() {
    let input_function = quote! {
        /// Documentation
        #[allow(deprecated, clippy::all)]
        #[expect(unused_variables, reason = "it is a test")]
        #[inline(never)]
        pub fn half(cr: &mut OCamlRuntime, num: f64) -> f64 {
            num / 2.0
        }
    };
    let generated: syn::File =
        parse2(export_internal_logic(quote! {}, input_function).unwrap()).unwrap();
    let attributes = |name: &str| {
        let function = generated.items.iter().find_map(|item| match item {
            syn::Item::Fn(function) if function.sig.ident == name => Some(function),
            _ => None,
        });
        let attributes = function.unwrap().attrs.iter();
        attributes
            .map(|attr| attr.to_token_stream().to_string().replace(' ', ""))
            .collect::<Vec<_>>()
    };

    let native = attributes("half");
    assert!(native.contains(&"#[inline(never)]".to_string()));
    assert!(native.contains(&"#[expect(unused_variables,reason=\"itisatest\")]".to_string()));
    for name in [
        "__ocaml_interop_half_byte",
        "__ocaml_interop_signature_of_half",
    ] {
        let attributes = attributes(name);
        let allowed: Vec<_> = attributes
            .iter()
            .filter(|attr| attr.starts_with("#[allow") || attr.starts_with("#[expect"))
            .collect();
        assert_eq!(
            allowed,
            [
                "#[allow(deprecated,clippy::all)]",
                "#[allow(unused_variables,reason=\"itisatest\")]"
            ],
            "{name}"
        );
        assert!(!attributes.contains(&"#[inline(never)]".to_string()));
    }
}
