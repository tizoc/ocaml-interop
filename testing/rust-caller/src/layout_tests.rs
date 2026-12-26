// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! Round trips for the memory layouts that OCaml uses for each shape of type.

use crate::with_domain_lock;
use ocaml_interop::*;

/// A Rust type other than `f64` that converts to and from an OCaml `float`.
#[derive(Debug, PartialEq)]
struct Meters(f64);

unsafe impl ToOCaml<OCamlFloat> for Meters {
    fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, OCamlFloat> {
        self.0.to_ocaml(cr)
    }
}

unsafe impl FromOCaml<OCamlFloat> for Meters {
    fn from_ocaml(v: OCaml<OCamlFloat>) -> Self {
        Meters(v.to_rust())
    }
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct FloatRecord {
    x: f64,
    #[ocaml(as_ = "OCamlFloat")]
    y: Meters,
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct SingleFloatRecord {
    value: f64,
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct MixedRecord {
    weight: f64,
    #[ocaml(as_ = "OCamlInt")]
    count: i64,
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct GenericRecord<T>
where
    T: DefaultOCamlMapping,
    T: ToOCaml<<T as DefaultOCamlMapping>::OCamlType>,
    T: FromOCaml<<T as DefaultOCamlMapping>::OCamlType>,
{
    first: T,
    second: T,
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
enum FloatVariant {
    Pair(f64, f64),
    Inline { a: f64, b: f64 },
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
#[ocaml(as_ = "(OCamlFloat, OCamlFloat)")]
struct FloatTuple(f64, f64);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
#[ocaml(polymorphic_variant)]
enum PolymorphicPayloads {
    Nothing,
    One(f64),
    Two(#[ocaml(as_ = "OCamlInt")] i64, String),
    Three(#[ocaml(as_ = "OCamlInt")] i64, f64, String),
    Named {
        name: String,
        #[ocaml(as_ = "OCamlInt")]
        id: i64,
    },
}

ocaml! {
    fn make_float_record(x: OCamlFloat, y: OCamlFloat) -> FloatRecord;
    fn stringify_float_record(record: FloatRecord) -> String;
    fn make_single_float_record(value: OCamlFloat) -> SingleFloatRecord;
    fn stringify_single_float_record(record: SingleFloatRecord) -> String;
    fn make_mixed_record(weight: OCamlFloat, count: OCamlInt) -> MixedRecord;
    fn stringify_mixed_record(record: MixedRecord) -> String;
    fn make_generic_float_record(first: OCamlFloat, second: OCamlFloat)
        -> GenericRecord<f64>;
    fn stringify_generic_float_record(record: GenericRecord<f64>) -> String;
    fn make_float_variants(unit: ()) -> OCamlList<FloatVariant>;
    fn stringify_float_variant(variant: FloatVariant) -> String;
    fn make_polymorphic_payloads(unit: ()) -> OCamlList<PolymorphicPayloads>;
    fn is_polymorphic_payloads(variants: OCamlList<PolymorphicPayloads>) -> bool;
    fn gc_compact(unit: ());
}

#[test]
fn test_float_record_conversion() {
    with_domain_lock(|cr| {
        let record = FloatRecord {
            x: 1.5,
            y: Meters(-2.25),
        };
        let s: String = stringify_float_record(cr, &record).to_rust(cr);
        assert_eq!(s, "{ x=1.50; y=-2.25 }");
        let from_ocaml: FloatRecord = make_float_record(cr, 1.5, -2.25).to_rust(cr);
        assert_eq!(from_ocaml, record);

        let record = SingleFloatRecord { value: 3.5 };
        let s: String = stringify_single_float_record(cr, &record).to_rust(cr);
        assert_eq!(s, "{ value=3.50 }");
        let from_ocaml: SingleFloatRecord = make_single_float_record(cr, 3.5).to_rust(cr);
        assert_eq!(from_ocaml, record);
    });
}

#[test]
fn test_boxed_float_field_conversion() {
    // None of these is stored as a flat block of doubles by OCaml
    with_domain_lock(|cr| {
        let record = MixedRecord {
            weight: 1.5,
            count: 7,
        };
        let s: String = stringify_mixed_record(cr, &record).to_rust(cr);
        assert_eq!(s, "{ weight=1.50; count=7 }");
        let from_ocaml: MixedRecord = make_mixed_record(cr, 1.5, 7).to_rust(cr);
        assert_eq!(from_ocaml, record);

        let record = GenericRecord {
            first: 1.5,
            second: 2.5,
        };
        let s: String = stringify_generic_float_record(cr, &record).to_rust(cr);
        assert_eq!(s, "{ first=1.50; second=2.50 }");
        let from_ocaml: GenericRecord<f64> = make_generic_float_record(cr, 1.5, 2.5).to_rust(cr);
        assert_eq!(from_ocaml, record);

        let variants = vec![
            FloatVariant::Pair(1.5, 2.5),
            FloatVariant::Inline { a: 3.5, b: 4.5 },
        ];
        let from_ocaml: Vec<FloatVariant> = make_float_variants(cr, ()).to_rust(cr);
        assert_eq!(from_ocaml, variants);
        let strings: Vec<String> = variants
            .iter()
            .map(|variant| stringify_float_variant(cr, variant).to_rust(cr))
            .collect();
        assert_eq!(strings, ["Pair(1.50, 2.50)", "Inline{ a=3.50; b=4.50 }"]);

        let tuple = FloatTuple(1.5, 2.5).to_boxroot(cr);
        assert_eq!(tuple.to_rust::<(f64, f64)>(cr), (1.5, 2.5));
        assert_eq!(tuple.to_rust::<FloatTuple>(cr), FloatTuple(1.5, 2.5));
    });
}

#[test]
fn test_polymorphic_variant_payloads() {
    with_domain_lock(|cr| {
        let variants = vec![
            PolymorphicPayloads::Nothing,
            PolymorphicPayloads::One(1.5),
            PolymorphicPayloads::Two(7, "seven".to_owned()),
            PolymorphicPayloads::Three(8, 2.5, "eight".to_owned()),
            PolymorphicPayloads::Named {
                name: "nine".to_owned(),
                id: 9,
            },
        ];
        assert!(is_polymorphic_payloads(cr, &variants).to_rust::<bool>(cr));
        let from_ocaml: Vec<PolymorphicPayloads> = make_polymorphic_payloads(cr, ()).to_rust(cr);
        assert_eq!(from_ocaml, variants);
    });
}

#[test]
fn test_polymorphic_variant_payload_survives_gc() {
    // The number of values is high enough for the allocation of the variant itself
    // (as opposed to that of its payload) to be what triggers some of the collections.
    with_domain_lock(|cr| {
        let roots: Vec<BoxRoot<PolymorphicPayloads>> = (0..400_000)
            .map(|n| PolymorphicPayloads::One(n as f64).to_boxroot(cr))
            .collect();
        gc_compact(cr, ());
        for (n, root) in roots.iter().enumerate() {
            let expected = PolymorphicPayloads::One(n as f64);
            assert_eq!(root.to_rust::<PolymorphicPayloads>(cr), expected);
        }
    });
}

#[test]
fn test_bigarray_element_sizes() {
    use bigarray::Array1;

    macro_rules! check {
        ($cr:expr, $elt:ty, $data:expr) => {{
            ocaml! {
                // Polymorphic, so it accepts all kinds
                fn bigarray_size_in_bytes(array: Array1<$elt>) -> OCamlInt;
            }
            let data: &[$elt] = &$data;
            let array: BoxRoot<Array1<$elt>> = data.to_boxroot($cr);
            let size: i64 = bigarray_size_in_bytes($cr, &array).to_rust($cr);
            assert_eq!(size as usize, std::mem::size_of_val(data));
            assert_eq!($cr.get(&array).as_slice(), data);
        }};
    }

    with_domain_lock(|cr| {
        check!(cr, f32, [1.5, 2.5, 3.5]);
        check!(cr, f64, [1.5, 2.5, 3.5]);
        check!(cr, i8, [-1, 0, i8::MAX]);
        check!(cr, u8, [0, 1, u8::MAX]);
        check!(cr, i16, [-1, 0, i16::MAX]);
        check!(cr, u16, [0, 1, u16::MAX]);
        check!(cr, i32, [-1, 0, i32::MAX]);
        check!(cr, i64, [-1, 0, i64::MAX]);
        check!(cr, isize, [-1, 0, isize::MAX]);
    });
}

#[test]
fn test_bytes_to_string_is_valid_utf8() {
    with_domain_lock(|cr| {
        let bytes: BoxRoot<OCamlBytes> = b"abc\xff\xfe".to_vec().to_boxroot(cr);
        let string: String = bytes.to_rust(cr);
        assert!(std::str::from_utf8(string.as_bytes()).is_ok());
        assert_eq!(string, "abc\u{fffd}\u{fffd}");

        let bytes: BoxRoot<OCamlBytes> = "áé".to_boxroot(cr);
        assert_eq!(bytes.to_rust::<String>(cr), "áé");
    });
}

#[test]
fn test_mapped_bigarrays() {
    use bigarray::Array1;
    use std::borrow::Borrow;

    ocaml! {
        fn map_floats(path: String, pos: OCamlInt64, len: OCamlInt) -> Array1<f64>;
    }

    let path = std::env::temp_dir().join(format!("map-floats-{}", std::process::id()));
    let contents: Vec<u8> = [1.5f64, 2.5, 3.5]
        .iter()
        .flat_map(|n| n.to_ne_bytes())
        .collect();
    std::fs::write(&path, contents).unwrap();
    let path_str = path.to_str().unwrap();

    with_domain_lock(|cr| {
        let array = map_floats(cr, path_str, 8i64, 2i64);
        assert_eq!(cr.get(&array).as_slice(), [2.5, 3.5]);

        // The data pointer is null
        let array = map_floats(cr, path_str, 0i64, 0i64);
        let array = cr.get(&array);
        assert_eq!(array.as_slice(), []);
        let slice: &[f64] = array.borrow();
        assert_eq!(slice, []);

        // OCaml can access it, but it is not a valid slice
        let array = map_floats(cr, path_str, 1i64, 2i64);
        let array = cr.get(&array);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| array.as_slice()));
        assert!(result.is_err());
    });
    std::fs::remove_file(path).unwrap();
}

#[test]
fn test_invalid_utf8_to_ocaml_string() {
    with_domain_lock(|cr| {
        let string: BoxRoot<String> = b"abc\xff".as_slice().to_boxroot(cr);
        assert_eq!(cr.get(&string).as_bytes(), b"abc\xff");
    });
}

// The names of these fields are also the ones of variables in the generated code
#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
enum FieldNames {
    Unit,
    One {
        v: String,
    },
    Many {
        cr: String,
        block_root: f64,
        field0: String,
        value: bool,
    },
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
#[ocaml(polymorphic_variant)]
enum PolymorphicFieldNames {
    Unit,
    One {
        cr: String,
    },
    Many {
        v: String,
        cr: f64,
        block_root: String,
        tuple_root: bool,
        polytag: String,
        payload: String,
        field1: String,
        field0: String,
    },
}

#[test]
fn test_field_names_of_struct_variants() {
    let s = |s: &str| s.to_owned();
    with_domain_lock(|cr| {
        for value in [
            FieldNames::Unit,
            FieldNames::One { v: s("v") },
            FieldNames::Many {
                cr: s("cr"),
                block_root: 1.5,
                field0: s("field0"),
                value: true,
            },
        ] {
            let root: BoxRoot<FieldNames> = value.to_boxroot(cr);
            assert_eq!(root.to_rust::<FieldNames>(cr), value);
        }

        for value in [
            PolymorphicFieldNames::Unit,
            PolymorphicFieldNames::One { cr: s("cr") },
            PolymorphicFieldNames::Many {
                v: s("v"),
                cr: 1.5,
                block_root: s("block_root"),
                tuple_root: true,
                polytag: s("polytag"),
                payload: s("payload"),
                field1: s("field1"),
                field0: s("field0"),
            },
        ] {
            let root: BoxRoot<PolymorphicFieldNames> = value.to_boxroot(cr);
            assert_eq!(root.to_rust::<PolymorphicFieldNames>(cr), value);
        }
    });
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct WithLongTuple {
    values: (i64, i64, i64, i64, i64, i64, i64, i64, f64, String),
}

#[test]
fn test_longest_tuple() {
    let value = WithLongTuple {
        values: (1, 2, 3, 4, 5, 6, 7, 8, 9.5, "ten".to_owned()),
    };
    with_domain_lock(|cr| {
        let root: BoxRoot<WithLongTuple> = value.to_boxroot(cr);
        assert_eq!(root.to_rust::<WithLongTuple>(cr), value);
    });
}

mod generic_targets {
    use super::*;
    use std::marker::PhantomData;

    // The parameters of the OCaml type can be written or not
    struct OCamlPair<T>(PhantomData<T>);

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    #[ocaml(as_ = "OCamlPair")]
    struct ImplicitPair<T: ToOCaml<T> + FromOCaml<T> + DefaultOCamlMapping<OCamlType = T>> {
        first: T,
        second: T,
    }

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    #[ocaml(as_ = "OCamlPair<T>")]
    struct ExplicitPair<T: ToOCaml<T> + FromOCaml<T> + DefaultOCamlMapping<OCamlType = T>> {
        first: T,
        second: T,
    }

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    #[ocaml(as_ = "OCamlPair<T>")]
    enum PairOrUnit<T: ToOCaml<T> + FromOCaml<T> + DefaultOCamlMapping<OCamlType = T>> {
        Unit,
        Pair(T, T),
    }

    #[test]
    fn test_generic_target_types() {
        let s = |s: &str| s.to_owned();
        with_domain_lock(|cr| {
            let explicit = ExplicitPair {
                first: s("a"),
                second: s("b"),
            };
            let root: BoxRoot<OCamlPair<String>> = explicit.to_boxroot(cr);
            assert_eq!(root.to_rust::<ExplicitPair<String>>(cr), explicit);
            let implicit = ImplicitPair {
                first: s("a"),
                second: s("b"),
            };
            assert_eq!(root.to_rust::<ImplicitPair<String>>(cr), implicit);

            for value in [PairOrUnit::Unit, PairOrUnit::Pair(s("a"), s("b"))] {
                let root: BoxRoot<OCamlPair<String>> = value.to_boxroot(cr);
                assert_eq!(root.to_rust::<PairOrUnit<String>>(cr), value);
            }
        });
    }
}

// Blocks are allocated before their fields are converted, so the garbage collector can find
// them when some of the fields are not set yet.
mod collections_between_fields {
    use super::*;
    use ocaml_interop::{OCamlRuntime, OCamlUniformArray};

    /// A string whose conversion fills the minor heap with bytes that are not valid values,
    /// and then runs the garbage collector.
    #[derive(Debug, PartialEq)]
    struct Collecting(&'static str);

    unsafe impl ToOCaml<String> for Collecting {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, String> {
            for _ in 0..40_000 {
                let _: OCaml<String> = "AAAAAAAABBBBBBBBCCCCCCCCDDDDDDDDEEEEEEEE".to_ocaml(cr);
            }
            gc_compact(cr, ());
            self.0.to_ocaml(cr)
        }
    }

    impl DefaultOCamlMapping for Collecting {
        type OCamlType = String;
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "OCamlRecord")]
    struct Record {
        a: Collecting,
        b: Collecting,
        c: Collecting,
    }

    #[derive(FromOCaml, Debug, PartialEq)]
    struct OCamlRecord {
        a: String,
        b: String,
        c: String,
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "OCamlVariant")]
    enum Variant {
        Abc(Collecting, Collecting, Collecting),
    }

    #[derive(FromOCaml, Debug, PartialEq)]
    enum OCamlVariant {
        Abc(String, String, String),
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "OCamlPolymorphicVariant", polymorphic_variant)]
    enum PolymorphicVariant {
        A(Collecting),
        Abc(Collecting, Collecting, Collecting),
    }

    #[derive(FromOCaml, Debug, PartialEq)]
    #[ocaml(polymorphic_variant)]
    enum OCamlPolymorphicVariant {
        A(String),
        Abc(String, String, String),
    }

    #[test]
    fn test_collections_between_fields() {
        let (a, b, c) = ("a".to_owned(), "b".to_owned(), "c".to_owned());
        let collecting = || (Collecting("a"), Collecting("b"), Collecting("c"));

        with_domain_lock(|cr| {
            let root: BoxRoot<(String, String, String)> = collecting().to_boxroot(cr);
            let expected = (a.clone(), b.clone(), c.clone());
            assert_eq!(root.to_rust::<(String, String, String)>(cr), expected);

            let (x, y, z) = collecting();
            let root: BoxRoot<OCamlUniformArray<String>> = vec![x, y, z].to_boxroot(cr);
            let expected = vec![a.clone(), b.clone(), c.clone()];
            assert_eq!(root.to_rust::<Vec<String>>(cr), expected);

            let (x, y, z) = collecting();
            let root: BoxRoot<OCamlRecord> = Record { a: x, b: y, c: z }.to_boxroot(cr);
            let expected = OCamlRecord {
                a: a.clone(),
                b: b.clone(),
                c: c.clone(),
            };
            assert_eq!(root.to_rust::<OCamlRecord>(cr), expected);

            let (x, y, z) = collecting();
            let root: BoxRoot<OCamlVariant> = Variant::Abc(x, y, z).to_boxroot(cr);
            let expected = OCamlVariant::Abc(a.clone(), b.clone(), c.clone());
            assert_eq!(root.to_rust::<OCamlVariant>(cr), expected);

            let (x, y, z) = collecting();
            let root: BoxRoot<OCamlPolymorphicVariant> =
                PolymorphicVariant::Abc(x, y, z).to_boxroot(cr);
            let expected = OCamlPolymorphicVariant::Abc(a.clone(), b, c);
            assert_eq!(root.to_rust::<OCamlPolymorphicVariant>(cr), expected);

            let root: BoxRoot<OCamlPolymorphicVariant> =
                PolymorphicVariant::A(Collecting("a")).to_boxroot(cr);
            let expected = OCamlPolymorphicVariant::A(a);
            assert_eq!(root.to_rust::<OCamlPolymorphicVariant>(cr), expected);
        });
    }
}
