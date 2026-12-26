// SPDX-License-Identifier: MIT

use callable_rust::*;
use ocaml_interop_bindgen::{signature, Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();
    root.external(signature!(twice));
    root.external(signature!(twice_boxed_i64));
    root.external(signature!(twice_boxed_i32));
    root.external(signature!(add_unboxed_floats_noalloc));
    root.external_as(
        "total_distance_noalloc",
        signature!(rust_total_distance_noalloc),
    );
    root.external(signature!(twice_boxed_float));
    root.external(signature!(twice_unboxed_float));
    root.external(signature!(increment_bytes));
    root.external(signature!(increment_ints_list));
    root.external(signature!(increment_ints_uniform_array));
    root.external(signature!(increment_floats_uniform_array));
    root.external(signature!(increment_floats_float_array));
    root.external(signature!(make_tuple));
    root.external(signature!(make_some));
    root.external(signature!(make_ok));
    root.external(signature!(make_error));
    root.external(signature!(sleep_releasing));
    root.external_as("sleep", signature!(rust_sleep));
    root.external(signature!(string_of_movement));
    root.external(signature!(string_of_polymorphic_movement));
    root.external(signature!(call_ocaml_closure));
    root.external(signature!(call_ocaml_closure_and_return_exn));
    root.external_as(
        "call_ocaml_closures_with_mixed_arguments",
        signature!(rust_call_ocaml_closures_with_mixed_arguments),
    );
    root.external(signature!(rust_add_7ints));
    root.external(signature!(should_panic_with_message));
    root.external_as(
        "panic_with_custom_payload",
        signature!(rust_panic_with_custom_payload),
    );
    root.external_as("dropped_payloads", signature!(rust_dropped_payloads));
    root.external_as("nested_domain_lock", signature!(rust_nested_domain_lock));
    root.external_as(
        "twice_in_other_thread",
        signature!(rust_twice_in_other_thread),
    );
    root.external(signature!(panic_while_releasing_lock));
    root.external_as("return_describe", signature!(rust_return_describe));
    root.external_as("return_same", signature!(rust_return_same));
    root.external_as("return_unit", signature!(rust_return_unit));
    root.external_as("return_noalloc", signature!(rust_return_noalloc));
    root.external(signature!(create_asset));
    root.external(signature!(create_position));
    root.external(signature!(create_portfolio));
    root.external(signature!(add_position_to_portfolio));
    root.external(signature!(calculate_position_value));
    root.external(signature!(calculate_portfolio_value));
    root.external(signature!(filter_positions_by_currency));
    print!("{}", root.render()?);
    Ok(())
}
