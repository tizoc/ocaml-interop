// SPDX-License-Identifier: MIT

//! Conversions of the types that are provided by the crate.

use crate::with_domain_lock;
use ocaml_interop::{bigarray::Array1, *};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[test]
fn test_slices() {
    let numbers: &[i64] = &[1, 2, 3];
    let texts: &[&str] = &["a", "b"];
    let floats: &[f64] = &[1.5, -2.0];

    with_domain_lock(|cr| {
        let list: OCaml<OCamlList<OCamlInt>> = numbers.to_ocaml(cr);
        assert_eq!(list.to_rust::<Vec<i64>>(), numbers);
        let list: OCaml<OCamlList<String>> = texts.to_ocaml(cr);
        assert_eq!(list.to_rust::<Vec<String>>(), texts);
        let list: OCaml<OCamlList<OCamlInt>> = numbers[..0].as_ref().to_ocaml(cr);
        assert!(list.is_empty());

        let array: OCaml<OCamlUniformArray<String>> = texts.to_ocaml(cr);
        assert_eq!(array.to_rust::<Vec<String>>(), texts);
        let array: OCaml<OCamlFloatArray> = floats.to_ocaml(cr);
        assert_eq!(array.to_rust::<Vec<f64>>(), floats);
        let array: OCaml<OCamlFloatArray> = floats[..0].as_ref().to_ocaml(cr);
        assert!(array.to_rust::<Vec<f64>>().is_empty());

        let array: OCaml<Array1<f64>> = floats.to_vec().to_ocaml(cr);
        assert_eq!(array.as_slice(), floats);
    });
}

#[test]
fn test_isize() {
    const MAX: isize = isize::MAX >> 1;
    const MIN: isize = isize::MIN >> 1;

    with_domain_lock(|cr| {
        for n in [MIN, -1, 0, 1, MAX] {
            let ocaml_n: OCaml<OCamlInt> = n.to_ocaml(cr);
            assert_eq!(ocaml_n.to_rust::<isize>(), n);
            assert_eq!(ocaml_n.to_rust::<i64>(), n as i64);
        }
        for n in [isize::MIN, MIN - 1, MAX + 1, isize::MAX] {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let ocaml_n: OCaml<OCamlInt> = n.to_ocaml(cr);
                ocaml_n.to_rust::<isize>()
            }));
            assert!(result.is_err(), "{n} was converted into {result:?}");
        }
    });
}

#[derive(FromOCaml, Debug, PartialEq)]
struct Report {
    name: String,
    count: isize,
    lines: Vec<String>,
}

#[derive(ToOCaml)]
#[ocaml(as_ = "Report")]
struct BorrowedReport<'a> {
    name: &'a str,
    count: isize,
    lines: &'a [&'a str],
}

#[test]
fn test_default_types_of_borrowed_fields() {
    let report = BorrowedReport {
        name: "name",
        count: -3,
        lines: &["first", "second"],
    };

    with_domain_lock(|cr| {
        let report: Report = report.to_ocaml(cr).to_rust();
        let expected = Report {
            name: "name".to_owned(),
            count: -3,
            lines: vec!["first".to_owned(), "second".to_owned()],
        };
        assert_eq!(report, expected);
    });
}

#[test]
fn test_strings_that_are_not_utf8() {
    with_domain_lock(|cr| {
        let valid: BoxRoot<String> = "été".to_boxroot(cr);
        assert_eq!(cr.get(&valid).try_as_str(), Ok("été"));

        let invalid: BoxRoot<String> = [b'a', 0xFF].as_slice().to_boxroot(cr);
        let error = cr.get(&invalid).try_as_str().unwrap_err();
        assert_eq!(error.valid_up_to(), 1);
        assert!(catch_unwind(AssertUnwindSafe(|| cr.get(&invalid).as_str())).is_err());

        let invalid: BoxRoot<OCamlBytes> = [b'a', 0xFF].as_slice().to_boxroot(cr);
        assert!(cr.get(&invalid).try_as_str().is_err());
    });
}
