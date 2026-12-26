// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! The OCaml runtime can be started only once per process, so there must be a single
//! test here.

use ocaml_interop::{BoxRoot, OCamlRuntime, ToOCaml};
use rust_caller::{twice, AT_EXIT_VALUE};
use std::{panic::catch_unwind, sync::atomic::Ordering};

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

    let root: BoxRoot<String> = OCamlRuntime::with_domain_lock(|cr| "root".to_boxroot(cr));
    drop(guard);
    assert_eq!(AT_EXIT_VALUE.load(Ordering::SeqCst), 84);

    let message = domain_lock_panic_message();
    assert!(message.contains("shut down"), "{message}");

    // Nothing prevents a root from outliving the runtime
    drop(root);
}
