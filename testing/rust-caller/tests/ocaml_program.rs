// SPDX-License-Identifier: MIT

//! What happens in the programs in which OCaml starts the runtime. It can be started only once per
//! process, so there must be a single test here.

use ocaml_interop::OCamlRuntime;
use rust_caller::twice;
use std::{ffi::c_char, ptr::null};

extern "C" {
    fn caml_startup(argv: *const *const c_char);
    fn caml_enter_blocking_section();
}

#[test]
fn test_runtime_of_an_ocaml_program_is_not_started_again() {
    // The same as the `main` function of an OCaml program
    let argv = [c"program".as_ptr(), null()];
    unsafe { caml_startup(argv.as_ptr()) };

    let error = OCamlRuntime::init().err().unwrap();
    assert!(error.contains("by an OCaml program"), "{error}");

    // The runtime can still be used
    unsafe { caml_enter_blocking_section() };
    assert_eq!(OCamlRuntime::with_domain_lock(|cr| twice(cr, 10)), 20);
}
