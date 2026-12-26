// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! Usage of the domain lock when the OCaml runtime is running. What happens before
//! and after that is in `tests/runtime_lifecycle.rs`, because it needs its own process.

use crate::{twice, with_domain_lock};
use ocaml_interop::{ocaml, OCamlInt, OCamlRuntime};
use std::panic::{catch_unwind, AssertUnwindSafe};

ocaml! {
    fn register_late_function(unit: ());
    fn late_function(num: OCamlInt) -> OCamlInt;
}

#[test]
fn test_function_registered_after_a_failed_call() {
    with_domain_lock(|cr| {
        let result = catch_unwind(AssertUnwindSafe(|| {
            late_function(cr, &1i64);
        }));
        let message = *result.unwrap_err().downcast::<String>().unwrap();
        assert!(
            message.contains("'late_function' not registered"),
            "{message}"
        );

        register_late_function(cr, &());
        assert_eq!(late_function(cr, &1i64).to_rust::<i64>(cr), 2);
        // Once found, it is not looked up again
        assert_eq!(late_function(cr, &2i64).to_rust::<i64>(cr), 3);
    });
}

#[test]
fn test_nested_domain_lock_panics() {
    with_domain_lock(|cr| {
        let result = catch_unwind(|| OCamlRuntime::with_domain_lock(|_| ()));
        let message = *result.unwrap_err().downcast::<&str>().unwrap();
        assert!(message.contains("already holds"), "{message}");

        // The outer lock is not affected
        assert_eq!(twice(cr, 10), 20);
    });
    with_domain_lock(|cr| assert_eq!(twice(cr, 10), 20));
}

#[test]
fn test_domain_lock_while_releasing_runtime() {
    with_domain_lock(|cr| {
        let result = cr.releasing_runtime(|| OCamlRuntime::with_domain_lock(|cr| twice(cr, 10)));
        assert_eq!(result, 20);
        assert_eq!(twice(cr, 10), 20);
    });
}

#[test]
fn test_domain_lock_is_released_after_panic() {
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_domain_lock(|_| panic!("message"));
    }));
    assert!(result.is_err());
    with_domain_lock(|cr| assert_eq!(twice(cr, 10), 20));
}
