// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! The OCaml runtime can be started only once per process, so there must be a single
//! test here.

use ocaml_interop::OCamlRuntime;
use rust_caller::twice;
use std::panic::catch_unwind;

fn domain_lock_panic_message() -> &'static str {
    let result = catch_unwind(|| OCamlRuntime::with_domain_lock(|cr| twice(cr, 10)));
    *result.unwrap_err().downcast::<&str>().unwrap()
}

#[test]
fn test_domain_lock_needs_a_running_runtime() {
    let message = domain_lock_panic_message();
    assert!(message.contains("not initialized"), "{message}");

    let guard = OCamlRuntime::init().unwrap();
    assert_eq!(OCamlRuntime::with_domain_lock(|cr| twice(cr, 10)), 20);
    assert!(OCamlRuntime::init().is_err());
    drop(guard);

    let message = domain_lock_panic_message();
    assert!(message.contains("shut down"), "{message}");
}
