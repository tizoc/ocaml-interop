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

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct UserId(#[ocaml(as_ = "OCamlInt")] i64);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct Label(String);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct Tags(Vec<String>);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct Height(f64);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct Distance(#[ocaml(as_ = "Height")] Height);

#[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
#[ocaml(transparent)]
struct Wrapper<T>(T)
where
    T: DefaultOCamlMapping,
    T: ToOCaml<<T as DefaultOCamlMapping>::OCamlType>,
    T: FromOCaml<<T as DefaultOCamlMapping>::OCamlType>;

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
#[ocaml(transparent, as_ = "OCamlFloat")]
struct Plain(f64);

/// OCaml stores this one as a flat block of doubles, because all the fields are aliases of it.
#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct TransparentFloats {
    #[ocaml(as_ = "Height")]
    up: Height,
    #[ocaml(as_ = "Distance")]
    down: Distance,
    #[ocaml(as_ = "Wrapper<f64>")]
    left: Wrapper<f64>,
    #[ocaml(as_ = "OCamlFloat")]
    right: Plain,
}

#[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
struct TransparentFields {
    #[ocaml(as_ = "UserId")]
    id: UserId,
    #[ocaml(as_ = "Label")]
    label: Label,
    #[ocaml(as_ = "Option<Tags>")]
    tags: Option<Tags>,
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
    fn make_transparent_fields(id: UserId, label: Label, tags: Tags) -> TransparentFields;
    fn stringify_transparent_fields(record: TransparentFields) -> String;
    fn make_transparent_floats(up: Height, down: Distance, left: Wrapper<f64>, right: OCamlFloat)
        -> TransparentFloats;
    fn stringify_transparent_floats(record: TransparentFloats) -> String;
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
fn test_transparent_types_conversion() {
    with_domain_lock(|cr| {
        let tags = || Tags(vec!["a".to_owned(), "b".to_owned()]);
        let record = TransparentFields {
            id: UserId(42),
            label: Label("text".to_owned()),
            tags: Some(tags()),
        };
        let s: String = stringify_transparent_fields(cr, &record).to_rust(cr);
        assert_eq!(s, "{ id=42; label=text; tags=a,b }");
        let (id, label) = (UserId(42), Label("text".to_owned()));
        let from_ocaml: TransparentFields =
            make_transparent_fields(cr, &id, &label, &tags()).to_rust(cr);
        assert_eq!(from_ocaml, record);

        let (up, down) = (|| Height(1.5), || Distance(Height(2.5)));
        let (left, right) = (|| Wrapper(3.5), || Plain(4.5));
        let record = TransparentFloats {
            up: up(),
            down: down(),
            left: left(),
            right: right(),
        };
        let s: String = stringify_transparent_floats(cr, &record).to_rust(cr);
        assert_eq!(s, "{ up=1.50; down=2.50; left=3.50; right=4.50 }");
        let from_ocaml: TransparentFloats =
            make_transparent_floats(cr, &up(), &down(), &left(), &right()).to_rust(cr);
        assert_eq!(from_ocaml, record);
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

mod generic_transparent_types {
    use super::*;
    use std::marker::PhantomData;

    // These borrow the value of another type, that is an alias of `float` in OCaml
    #[derive(ToOCaml)]
    #[ocaml(transparent, as_ = "Wrapper")]
    struct WrapperRef<'a, T>(#[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")] &'a T)
    where
        T: DefaultOCamlMapping,
        T: ToOCaml<<T as DefaultOCamlMapping>::OCamlType>,
        T: FromOCaml<<T as DefaultOCamlMapping>::OCamlType>;

    #[derive(ToOCaml)]
    #[ocaml(transparent, as_ = "Height")]
    struct HeightRef<'a>(&'a f64);

    #[derive(ToOCaml)]
    struct FloatRefs<'a> {
        #[ocaml(as_ = "Wrapper<f64>")]
        x: WrapperRef<'a, f64>,
        #[ocaml(as_ = "Height")]
        y: HeightRef<'a>,
    }

    /// Only one of the conversions is derived, but the OCaml type is a `float` in both
    #[derive(FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Feet(f64);

    unsafe impl ToOCaml<Feet> for Feet {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, Feet> {
            let value: OCaml<OCamlFloat> = self.0.to_ocaml(cr);
            unsafe { value.cast() }
        }
    }

    #[derive(ToOCaml)]
    #[ocaml(transparent, as_ = "Feet")]
    struct FeetRef<'a>(&'a f64);

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    struct Road {
        #[ocaml(as_ = "Feet")]
        length: Feet,
        #[ocaml(as_ = "Feet")]
        width: Feet,
    }

    #[derive(ToOCaml)]
    #[ocaml(as_ = "Road")]
    struct RoadRef<'a> {
        #[ocaml(as_ = "Feet")]
        length: &'a Feet,
        #[ocaml(as_ = "Feet")]
        width: FeetRef<'a>,
    }

    /// The conversion that is derived here is the one that is implemented by hand for `Feet`
    #[derive(ToOCaml, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Length<T: ToOCaml<T> + 'static>(#[ocaml(as_ = "T")] T);

    #[derive(ToOCaml, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Total<T: ToOCaml<T> + 'static>(#[ocaml(as_ = "Length<T>")] Length<T>);

    #[derive(ToOCaml)]
    struct Bridge {
        #[ocaml(as_ = "Length<Feet>")]
        length: Length<Feet>,
        #[ocaml(as_ = "Total<Feet>")]
        width: Total<Feet>,
    }

    /// The fields of the OCaml type are not declared as `float`
    #[derive(ToOCaml)]
    #[ocaml(as_ = "GenericRecord<T>")]
    struct GenericRef<'a, T>
    where
        T: DefaultOCamlMapping,
        T: ToOCaml<<T as DefaultOCamlMapping>::OCamlType>,
        T: FromOCaml<<T as DefaultOCamlMapping>::OCamlType>,
    {
        #[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")]
        first: &'a T,
        #[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")]
        second: &'a T,
    }

    /// An alias of an instance of a generic type, and the type that borrows its data
    #[derive(ToOCaml, FromOCaml, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct FloatPair(#[ocaml(as_ = "GenericRecord<f64>")] GenericRecord<f64>);

    #[derive(ToOCaml)]
    #[ocaml(transparent, as_ = "FloatPair")]
    struct FloatPairRef<'a>(#[ocaml(as_ = "GenericRecord<f64>")] GenericRef<'a, f64>);

    /// In OCaml it is always a `float`, and here it only is when `T` is one
    #[derive(ToOCaml)]
    #[ocaml(transparent, as_ = "Wrapper<f64>")]
    struct FloatRef<'a, T>(#[ocaml(as_ = "<T as DefaultOCamlMapping>::OCamlType")] &'a T)
    where
        T: DefaultOCamlMapping,
        T: ToOCaml<<T as DefaultOCamlMapping>::OCamlType>,
        <T as DefaultOCamlMapping>::OCamlType: 'static;

    /// A record can contain an alias of itself
    #[allow(dead_code)]
    #[derive(ToOCaml, FromOCaml)]
    struct Ring {
        #[ocaml(as_ = "RingRef")]
        next: RingRef,
    }

    #[allow(dead_code)]
    #[derive(ToOCaml, FromOCaml, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct RingRef(#[ocaml(as_ = "Ring")] Box<Ring>);

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    #[ocaml(as_ = "(OCamlFloat, OCamlFloat)")]
    struct Point {
        x: f64,
        y: f64,
    }

    /// The type in `as_` is an instance of this one
    #[derive(ToOCaml, FromOCaml)]
    #[ocaml(as_ = "Name<String>")]
    struct Name<S: ToOCaml<String> + FromOCaml<String>> {
        #[ocaml(as_ = "String")]
        name: S,
    }

    #[test]
    fn test_floats_with_conversions_implemented_by_hand() {
        with_domain_lock(|cr| {
            let road = Road {
                length: Feet(1.5),
                width: Feet(2.5),
            };
            let road_ref = RoadRef {
                length: &road.length,
                width: FeetRef(&2.5),
            };
            for root in [road.to_boxroot(cr), road_ref.to_boxroot(cr)] {
                assert_eq!(root.to_rust::<Road>(cr), road);
                let record: BoxRoot<FloatRecord> =
                    unsafe { root.get(cr).cast::<FloatRecord>() }.root();
                assert_eq!(
                    stringify_float_record(cr, &record).to_rust::<String>(cr),
                    "{ x=1.50; y=2.50 }"
                );
            }

            let bridge = Bridge {
                length: Length(Feet(1.5)),
                width: Total(Length(Feet(2.5))),
            };
            let root = bridge.to_boxroot(cr);
            let record: BoxRoot<FloatRecord> = unsafe { root.get(cr).cast::<FloatRecord>() }.root();
            assert_eq!(
                stringify_float_record(cr, &record).to_rust::<String>(cr),
                "{ x=1.50; y=2.50 }"
            );
        });
    }

    #[test]
    fn test_layout_of_the_type_in_as() {
        with_domain_lock(|cr| {
            let generic_ref = GenericRef {
                first: &1.5,
                second: &2.5,
            };
            assert_eq!(
                stringify_generic_float_record(cr, generic_ref).to_rust::<String>(cr),
                "{ first=1.50; second=2.50 }"
            );

            let pair_ref = FloatPairRef(GenericRef {
                first: &1.5,
                second: &2.5,
            });
            let root: BoxRoot<FloatPair> = pair_ref.to_boxroot(cr);
            let FloatPair(pair) = root.to_rust(cr);
            assert_eq!((pair.first, pair.second), (1.5, 2.5));
            let root: BoxRoot<GenericRecord<f64>> =
                unsafe { root.get(cr).cast::<GenericRecord<f64>>() }.root();
            assert_eq!(
                stringify_generic_float_record(cr, &root).to_rust::<String>(cr),
                "{ first=1.50; second=2.50 }"
            );

            let root: BoxRoot<Wrapper<f64>> = FloatRef(&1.5).to_boxroot(cr);
            assert_eq!(root.to_rust::<Wrapper<f64>>(cr).0, 1.5);

            let point = Point { x: 1.5, y: 2.5 };
            let root: BoxRoot<(OCamlFloat, OCamlFloat)> = point.to_boxroot(cr);
            assert_eq!(root.to_rust::<(f64, f64)>(cr), (1.5, 2.5));
            assert_eq!(root.to_rust::<Point>(cr), point);

            let name = Name {
                name: "a".to_owned(),
            };
            let root: BoxRoot<Name<String>> = name.to_boxroot(cr);
            assert_eq!(root.to_rust::<Name<String>>(cr).name, "a");
        });
    }

    // The lifetimes of the type are not the only ones that can be in its fields
    #[allow(dead_code)]
    #[derive(ToOCaml, FromOCaml)]
    #[ocaml(transparent, as_ = "OCamlCallback")]
    struct Callback(#[ocaml(as_ = "DynBox<OCamlCallback>")] Handler);

    struct OCamlCallback(#[allow(dead_code)] Box<dyn for<'a> Fn(&'a str) -> &'a str + Send + Sync>);

    #[allow(dead_code)]
    struct Handler;

    unsafe impl ToOCaml<DynBox<OCamlCallback>> for Handler {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, DynBox<OCamlCallback>> {
            OCaml::box_value(cr, OCamlCallback(Box::new(|text| text)))
        }
    }

    unsafe impl FromOCaml<DynBox<OCamlCallback>> for Handler {
        fn from_ocaml(_: OCaml<DynBox<OCamlCallback>>) -> Self {
            Self
        }
    }

    // The OCaml type of the field doesn't depend on the parameter
    #[derive(Debug, PartialEq)]
    struct TypedId<T>(i64, PhantomData<T>);

    unsafe impl<T> ToOCaml<OCamlInt> for TypedId<T> {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, OCamlInt> {
            self.0.to_ocaml(cr)
        }
    }

    unsafe impl<T> FromOCaml<OCamlInt> for TypedId<T> {
        fn from_ocaml(v: OCaml<OCamlInt>) -> Self {
            Self(v.to_rust(), PhantomData)
        }
    }

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq, DefaultOCamlMapping)]
    #[ocaml(transparent)]
    struct Id<T>(#[ocaml(as_ = "OCamlInt")] TypedId<T>);

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    struct WithIds {
        #[ocaml(as_ = "Id<f64>")]
        first: Id<f64>,
        #[ocaml(as_ = "Id<String>")]
        second: Id<String>,
    }

    #[test]
    fn test_generic_transparent_types() {
        with_domain_lock(|cr| {
            let ids = WithIds {
                first: Id(TypedId(1, PhantomData)),
                second: Id(TypedId(2, PhantomData)),
            };
            let root: BoxRoot<WithIds> = ids.to_boxroot(cr);
            assert_eq!(root.to_rust::<WithIds>(cr), ids);
        });
    }

    #[test]
    fn test_borrowed_transparent_types() {
        with_domain_lock(|cr| {
            let root: BoxRoot<Wrapper<f64>> = WrapperRef(&1.5).to_boxroot(cr);
            assert_eq!(root.to_rust::<Wrapper<f64>>(cr), Wrapper(1.5));

            let refs = FloatRefs {
                x: WrapperRef(&2.5),
                y: HeightRef(&3.5),
            };
            let root: BoxRoot<FloatRefs> = refs.to_boxroot(cr);
            let record: BoxRoot<FloatRecord> = unsafe { root.get(cr).cast::<FloatRecord>() }.root();
            let expected = FloatRecord {
                x: 2.5,
                y: Meters(3.5),
            };
            assert_eq!(record.to_rust::<FloatRecord>(cr), expected);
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

mod conversions_by_hand {
    use super::*;

    // `DefaultOCamlMapping` says that it is an alias of `float`
    #[derive(DefaultOCamlMapping, Debug, PartialEq)]
    #[ocaml(transparent)]
    struct Celsius(f64);

    unsafe impl ToOCaml<Celsius> for Celsius {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, Celsius> {
            let value: OCaml<OCamlFloat> = self.0.to_ocaml(cr);
            unsafe { value.cast() }
        }
    }

    unsafe impl FromOCaml<Celsius> for Celsius {
        fn from_ocaml(v: OCaml<Celsius>) -> Self {
            let value: OCaml<OCamlFloat> = unsafe { v.cast() };
            Self(value.to_rust())
        }
    }

    // Each one derives a different conversion
    #[derive(FromOCaml, DefaultOCamlMapping, Debug, PartialEq)]
    #[ocaml(transparent)]
    struct Inner<T: FromOCaml<T> + 'static>(#[ocaml(as_ = "T")] T);

    unsafe impl<T: ToOCaml<T> + FromOCaml<T> + 'static> ToOCaml<Inner<T>> for Inner<T> {
        fn to_ocaml<'a>(&self, cr: &'a mut OCamlRuntime) -> OCaml<'a, Inner<T>> {
            let value: OCaml<T> = self.0.to_ocaml(cr);
            unsafe { value.cast() }
        }
    }

    #[derive(ToOCaml, DefaultOCamlMapping, Debug, PartialEq)]
    #[ocaml(transparent)]
    struct Outer<T: ToOCaml<T> + 'static>(#[ocaml(as_ = "T")] T);

    unsafe impl<T: ToOCaml<T> + FromOCaml<T> + 'static> FromOCaml<Outer<T>> for Outer<T> {
        fn from_ocaml(v: OCaml<Outer<T>>) -> Self {
            let value: OCaml<T> = unsafe { v.cast() };
            Self(value.to_rust())
        }
    }

    #[derive(ToOCaml, FromOCaml, Debug, PartialEq)]
    struct Weather {
        temperature: Celsius,
        nested: Outer<Inner<Celsius>>,
        wind: f64,
    }

    #[test]
    fn test_aliases_of_float_with_conversions_by_hand() {
        let value = Weather {
            temperature: Celsius(21.5),
            nested: Outer(Inner(Celsius(-3.5))),
            wind: 12.25,
        };
        with_domain_lock(|cr| {
            let root: BoxRoot<Weather> = value.to_boxroot(cr);
            assert_eq!(root.get(cr).tag_value(), internal::tag::DOUBLE_ARRAY);
            assert_eq!(root.to_rust::<Weather>(cr), value);
        });
    }
}

mod recursive_targets {
    use super::*;

    #[derive(ToOCaml, FromOCaml, DefaultOCamlMapping, Debug, PartialEq)]
    struct Chain {
        weight: f64,
        next: Option<Box<Chain>>,
    }

    #[derive(ToOCaml, FromOCaml, DefaultOCamlMapping, Debug, PartialEq)]
    #[ocaml(as_ = "Chain")]
    struct SameChain {
        weight: f64,
        next: Option<Box<Self>>,
    }

    #[test]
    fn test_target_of_type_that_uses_self() {
        let value = SameChain {
            weight: 1.5,
            next: Some(Box::new(SameChain {
                weight: 2.5,
                next: None,
            })),
        };
        with_domain_lock(|cr| {
            let root: BoxRoot<Chain> = value.to_boxroot(cr);
            assert_eq!(root.to_rust::<SameChain>(cr), value);
            assert_eq!(root.to_rust::<Chain>(cr).weight, 1.5);
        });
    }
}

#[test]
fn test_tags_are_the_same_as_the_ones_of_ocaml() {
    extern "C" {
        fn caml_hash_variant(tag: *const std::ffi::c_char) -> ocaml_interop::RawOCaml;
    }

    let long_name = "Name".repeat(50);
    let tags = ["", "A", "a", "Ok", "RotateLeft", "Élan", "été", &long_name];
    let numbered = (0..1000).map(|n| format!("Tag_{n}"));
    let (negative, positive): (Vec<_>, Vec<_>) = tags
        .into_iter()
        .map(str::to_owned)
        .chain(numbered)
        .map(|tag| {
            let value = ocaml_interop::internal::hash_variant(&tag);
            let c_tag = std::ffi::CString::new(tag).unwrap();
            assert_eq!(
                value,
                unsafe { caml_hash_variant(c_tag.as_ptr()) },
                "{c_tag:?}"
            );
            value
        })
        .partition(|value| *value < 0);
    assert!(!negative.is_empty() && !positive.is_empty());
}
