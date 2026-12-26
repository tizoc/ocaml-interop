// SPDX-License-Identifier: MIT

pub mod round_trip;

use ocaml_interop::{
    alloc_error, alloc_ok, BoxRoot, DefaultOCamlMapping, FromOCaml, OCaml, OCamlBytes,
    OCamlDescriber, OCamlException, OCamlFloat, OCamlFloatArray, OCamlInt, OCamlInt32, OCamlInt64,
    OCamlList, OCamlRef, OCamlRuntime, OCamlUniformArray, ToOCaml,
};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread, time,
};

#[derive(FromOCaml, OCamlDescriber)]
enum Movement {
    Step {
        #[ocaml(as_ = "OCamlInt")]
        count: i32,
    },
    Expand {
        #[ocaml(as_ = "OCamlInt")]
        width: i64,
        #[ocaml(as_ = "OCamlInt")]
        height: i64,
    },
    RotateLeft,
    RotateRight,
}

#[derive(FromOCaml, OCamlDescriber)]
#[ocaml(polymorphic_variant, name = "movement_polymorphic")]
enum PolymorphicMovement {
    Step {
        #[ocaml(as_ = "OCamlInt")]
        count: i32,
    },
    Expand {
        #[ocaml(as_ = "OCamlInt")]
        width: i64,
        #[ocaml(as_ = "OCamlInt")]
        height: i64,
    },
    RotateLeft,
    RotateRight,
}

#[ocaml_interop::export]
pub fn twice(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> {
    let num: i64 = num.to_rust();
    unsafe { OCaml::of_i64_unchecked(num * 2) }
}

#[ocaml_interop::export]
pub fn twice_boxed_i64(cr: &mut OCamlRuntime, num: OCaml<OCamlInt64>) -> OCaml<OCamlInt64> {
    let num: i64 = num.to_rust();
    let result = num * 2;
    result.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn twice_boxed_i32(cr: &mut OCamlRuntime, num: OCaml<OCamlInt32>) -> OCaml<OCamlInt32> {
    let num: i32 = num.to_rust();
    let result = num * 2;
    result.to_ocaml(cr)
}

#[ocaml_interop::export(noalloc)]
pub fn add_unboxed_floats_noalloc(_cr: &OCamlRuntime, num: f64, num2: f64) -> f64 {
    num + num2
}

/// A type that needs an OCaml `float` for its conversion, unlike `f64`.
struct Meters(f64);

unsafe impl FromOCaml<OCamlFloat> for Meters {
    fn from_ocaml(v: OCaml<OCamlFloat>) -> Self {
        Meters(v.to_rust())
    }
}

#[derive(FromOCaml, OCamlDescriber)]
struct Distances {
    #[ocaml(as_ = "OCamlFloat")]
    first: Meters,
    #[ocaml(as_ = "OCamlFloat")]
    second: Meters,
}

#[ocaml_interop::export(noalloc)]
pub fn rust_total_distance_noalloc(_cr: &OCamlRuntime, distances: OCaml<Distances>) -> f64 {
    let distances: Distances = distances.to_rust();
    distances.first.0 + distances.second.0
}

#[ocaml_interop::export]
pub fn twice_boxed_float(cr: &mut OCamlRuntime, num: OCaml<OCamlFloat>) -> OCaml<OCamlFloat> {
    let num: f64 = num.to_rust();
    let result = num * 2.0;
    result.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn twice_unboxed_float(_cr: &mut OCamlRuntime, num: f64) -> f64 {
    num * 2.0
}

#[ocaml_interop::export]
pub fn increment_bytes(
    cr: &mut OCamlRuntime,
    bytes: OCaml<OCamlBytes>,
    first_n: OCaml<OCamlInt>,
) -> OCaml<OCamlBytes> {
    let first_n: i64 = first_n.to_rust();
    let first_n = first_n as usize;
    let mut vec: Vec<u8> = bytes.to_rust();

    for i in 0..first_n {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn increment_ints_list(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlList<OCamlInt>>,
) -> OCaml<OCamlList<OCamlInt>> {
    let mut vec: Vec<i64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn increment_ints_uniform_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlUniformArray<OCamlInt>>,
) -> OCaml<OCamlUniformArray<OCamlInt>> {
    let mut vec: Vec<i64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn increment_floats_uniform_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlUniformArray<OCamlFloat>>,
) -> OCaml<OCamlUniformArray<OCamlFloat>> {
    let mut vec: Vec<f64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1.;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn increment_floats_float_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlFloatArray>,
) -> OCaml<OCamlFloatArray> {
    let mut vec: Vec<f64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1.;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn make_tuple(
    cr: &mut OCamlRuntime,
    fst: OCaml<String>,
    snd: OCaml<OCamlInt>,
) -> OCaml<(String, OCamlInt)> {
    let fst: String = fst.to_rust();
    let snd: i64 = snd.to_rust();
    let tuple = (fst, snd);
    tuple.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn make_some(cr: &mut OCamlRuntime, value: OCaml<String>) -> OCaml<Option<String>> {
    let value: String = value.to_rust();
    let some_value = Some(value);
    some_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn make_ok(cr: &mut OCamlRuntime, value: OCaml<OCamlInt>) -> OCaml<Result<OCamlInt, String>> {
    let value: i64 = value.to_rust();
    let ok_value: Result<i64, String> = Ok(value);
    ok_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn make_error(cr: &mut OCamlRuntime, value: OCaml<String>) -> OCaml<Result<OCamlInt, String>> {
    let value: String = value.to_rust();
    let error_value: Result<i64, String> = Err(value);
    error_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn sleep_releasing(cr: &mut OCamlRuntime, millis: OCaml<OCamlInt>) {
    let millis: i64 = millis.to_rust();
    cr.releasing_runtime(|| thread::sleep(time::Duration::from_millis(millis as u64)));
}

#[ocaml_interop::export]
pub fn rust_sleep(cr: &mut OCamlRuntime, millis: OCaml<OCamlInt>) {
    let millis: i64 = millis.to_rust();
    thread::sleep(time::Duration::from_millis(millis as u64));
}

#[ocaml_interop::export]
pub fn string_of_movement(cr: &mut OCamlRuntime, movement: OCaml<Movement>) -> OCaml<String> {
    let m = movement.to_rust();
    let s = match m {
        Movement::Step { count } => format!("Step({})", count),
        Movement::Expand { width, height } => {
            format!("Expand {{ width: {width}, height: {height} }}")
        }
        Movement::RotateLeft => "RotateLeft".to_owned(),
        Movement::RotateRight => "RotateRight".to_owned(),
    };
    s.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn string_of_polymorphic_movement(
    cr: &mut OCamlRuntime,
    polymorphic_movement: OCaml<PolymorphicMovement>,
) -> OCaml<String> {
    let pm = polymorphic_movement.to_rust();
    let s = match pm {
        PolymorphicMovement::Step { count } => format!("`Step({})", count),
        PolymorphicMovement::Expand { width, height } => {
            format!("`Expand({}, {})", width, height)
        }
        PolymorphicMovement::RotateLeft => "`RotateLeft".to_owned(),
        PolymorphicMovement::RotateRight => "`RotateRight".to_owned(),
    };
    s.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn call_ocaml_closure(
    cr: &mut OCamlRuntime,
    ocaml_function: BoxRoot<fn(OCamlInt) -> OCamlInt>,
) -> OCaml<Result<OCamlInt, String>> {
    let call_result: Result<i64, String> = ocaml_function
        .try_call(cr, &0i64)
        .map(|call_result| call_result.to_rust())
        .map_err(|exception| exception.message().unwrap_or("no message".to_string()));
    call_result.to_ocaml(cr)
}

/// The arguments are values that are already rooted, and others that have to be converted.
#[ocaml_interop::export]
#[allow(clippy::type_complexity)]
pub fn rust_call_ocaml_closures_with_mixed_arguments(
    cr: &mut OCamlRuntime,
    concat_2: BoxRoot<fn(String, String) -> String>,
    concat_4: BoxRoot<fn(String, String, String, String) -> String>,
    text: BoxRoot<String>,
) -> OCaml<(String, String)> {
    let text_ref: OCamlRef<String> = &text;
    let result_2: String = match concat_2.try_call(cr, &text, "a") {
        Ok(result) => result.to_rust(),
        Err(exception) => panic!("{:?}", exception.message()),
    };
    let result_4: String = match concat_4.try_call(cr, text_ref, "b", &text_ref, "c".to_owned()) {
        Ok(result) => result.to_rust(),
        Err(exception) => panic!("{:?}", exception.message()),
    };
    (result_2, result_4).to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn call_ocaml_closure_and_return_exn(
    cr: &mut OCamlRuntime,
    ocaml_function: BoxRoot<fn(OCamlInt) -> OCamlInt>,
) -> OCaml<Result<OCamlInt, OCamlException>> {
    let call_result: Result<OCaml<OCamlInt>, OCaml<OCamlException>> =
        ocaml_function.try_call(cr, &0i64);

    match call_result {
        Ok(value) => {
            let ocaml_value = value.root();
            alloc_ok(cr, &ocaml_value)
        }
        Err(error) => {
            let ocaml_error = error.root();
            alloc_error(cr, &ocaml_error)
        }
    }
}

#[ocaml_interop::export(bytecode = "rust_add_7ints_byte")]
pub fn rust_add_7ints(
    cr: &mut OCamlRuntime,
    int1: OCaml<OCamlInt>,
    int2: OCaml<OCamlInt>,
    int3: OCaml<OCamlInt>,
    int4: OCaml<OCamlInt>,
    int5: OCaml<OCamlInt>,
    int6: OCaml<OCamlInt>,
    int7: OCaml<OCamlInt>,
) -> OCaml<OCamlInt> {
    let int1: i64 = int1.to_rust();
    let int2: i64 = int2.to_rust();
    let int3: i64 = int3.to_rust();
    let int4: i64 = int4.to_rust();
    let int5: i64 = int5.to_rust();
    let int6: i64 = int6.to_rust();
    let int7: i64 = int7.to_rust();
    unsafe { OCaml::of_i64_unchecked(int1 + int2 + int3 + int4 + int5 + int6 + int7) }
}

#[ocaml_interop::export]
pub fn should_panic_with_message(
    cr: &mut OCamlRuntime,
    message: OCaml<String>,
    should_panic: OCaml<bool>,
) {
    let message: String = message.to_rust();
    let should_panic: bool = should_panic.to_rust();
    if should_panic {
        panic!("{message}");
    }
}

static DROPPED_PAYLOADS: AtomicUsize = AtomicUsize::new(0);

struct CustomPayload;

impl Drop for CustomPayload {
    fn drop(&mut self) {
        DROPPED_PAYLOADS.fetch_add(1, Ordering::SeqCst);
    }
}

#[ocaml_interop::export]
pub fn rust_panic_with_custom_payload(_cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    std::panic::panic_any(CustomPayload);
}

#[ocaml_interop::export]
pub fn rust_dropped_payloads(_cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
    unsafe { OCaml::of_i64_unchecked(DROPPED_PAYLOADS.load(Ordering::SeqCst) as i64) }
}

#[ocaml_interop::export]
pub fn rust_nested_domain_lock(_cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    OCamlRuntime::with_domain_lock(|_| ());
}

#[ocaml_interop::export]
pub fn rust_twice_in_other_thread(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> {
    let num: i64 = num.to_rust();
    let result = cr.releasing_runtime(|| {
        thread::spawn(move || {
            OCamlRuntime::with_domain_lock(|cr| {
                let num: BoxRoot<OCamlInt64> = num.to_boxroot(cr);
                num.to_rust::<i64>(cr) * 2
            })
        })
        .join()
        .unwrap()
    });
    unsafe { OCaml::of_i64_unchecked(result) }
}

#[ocaml_interop::export]
pub fn panic_while_releasing_lock(
    cr: &mut OCamlRuntime,
    message: OCaml<String>,
    should_panic: OCaml<bool>,
) {
    let message_rs: String = message.to_rust();
    let should_panic_rs: bool = should_panic.to_rust();

    cr.releasing_runtime(|| {
        if should_panic_rs {
            // Simulate some work before panicking
            println!("Rust: About to panic while lock is released!");
            panic!("{}", message_rs);
        } else {
            println!("Rust: Executing normally while lock is released.");
        }
    });
}

// Exports with bytecode stubs, used by bytecode_stubs.ml

#[ocaml_interop::export(bytecode = "rust_twice_untagged_byte")]
pub fn rust_twice_untagged(_cr: &mut OCamlRuntime, num: isize) -> isize {
    num * 2
}

#[ocaml_interop::export(bytecode = "rust_is_odd_byte")]
pub fn rust_is_odd(_cr: &mut OCamlRuntime, num: i64) -> bool {
    num & 1 != 0
}

#[ocaml_interop::export(noalloc, bytecode = "rust_is_odd_noalloc_byte")]
pub fn rust_is_odd_noalloc(_cr: &OCamlRuntime, num: i64) -> bool {
    num & 1 != 0
}

#[ocaml_interop::export(noalloc, bytecode = "rust_negate_byte")]
pub fn rust_negate(_cr: &OCamlRuntime, b: bool) -> bool {
    !b
}

#[ocaml_interop::export(bytecode = "rust_half_byte")]
pub fn rust_half(_cr: &mut OCamlRuntime, num: f64) -> f64 {
    num / 2.0
}

#[ocaml_interop::export(bytecode = "rust_concat_byte")]
pub fn rust_concat(cr: &mut OCamlRuntime, a: OCaml<String>, b: BoxRoot<String>) -> OCaml<String> {
    let a: String = a.to_rust();
    let b: String = b.to_rust(cr);
    (a + &b).to_ocaml(cr)
}

#[ocaml_interop::export(bytecode = "rust_show_5_byte")]
pub fn rust_show_5(
    cr: &mut OCamlRuntime,
    a: bool,
    b: f64,
    c: i64,
    d: i32,
    e: OCaml<String>,
) -> OCaml<String> {
    let e: String = e.to_rust();
    format!("{a} {b} {c} {d} {e}").to_ocaml(cr)
}

#[ocaml_interop::export(bytecode = "rust_show_6_byte")]
pub fn rust_show_6(
    cr: &mut OCamlRuntime,
    a: bool,
    b: f64,
    c: i64,
    d: i32,
    e: OCaml<String>,
    f: isize,
) -> OCaml<String> {
    let e: String = e.to_rust();
    format!("{a} {b} {c} {d} {e} {f}").to_ocaml(cr)
}

#[ocaml_interop::export(bytecode = "rust_panic_with_byte")]
pub fn rust_panic_with(_cr: &mut OCamlRuntime, message: OCaml<String>) {
    let message: String = message.to_rust();
    panic!("{message}");
}

#[ocaml_interop::export]
pub fn rust_return_describe(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<String> {
    let num: i64 = num.to_rust();
    // These ones don't return from the exported function
    let is_even = |n: i64| {
        return n % 2 == 0;
    };
    fn is_big(n: i64) -> bool {
        return n > 100;
    }
    if num < 0 {
        return "negative".to_ocaml(cr);
    }
    for divisor in 2..num {
        if num % divisor == 0 && !is_even(num) {
            return format!("odd, divided by {divisor}").to_ocaml(cr);
        }
    }
    match num {
        0 => return "zero".to_ocaml(cr),
        n if is_big(n) => "big".to_ocaml(cr),
        _ => "other".to_ocaml(cr),
    }
}

#[ocaml_interop::export]
pub fn rust_return_same(cr: &mut OCamlRuntime, text: OCaml<String>, same: bool) -> OCaml<String> {
    if same {
        return text;
    }
    "different".to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_return_unit(cr: &mut OCamlRuntime, counter: BoxRoot<OCamlInt>, unwind: bool) {
    if counter.to_rust::<i64>(cr) == 0 {
        return;
    }
    if unwind {
        panic!("not zero");
    }
}

#[ocaml_interop::export(noalloc)]
pub fn rust_return_noalloc(_cr: &OCamlRuntime, num: f64) -> f64 {
    if num < 0.0 {
        return 0.0;
    }
    num
}

/// Returns the last text of a list that is not empty. The other arguments have no names.
#[ocaml_interop::export]
pub fn rust_last_text(
    _: &mut OCamlRuntime,
    mut texts: OCaml<OCamlList<String>>,
    _: OCaml<()>,
    _: BoxRoot<String>,
    _: bool,
) -> OCaml<String> {
    let mut last = texts.hd().expect("empty list");
    while let Some((text, rest)) = texts.uncons() {
        last = text;
        texts = rest;
    }
    last
}

// --- Portfolio Management Types and Functions for OCaml Interop ---

#[derive(FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber, PartialEq, Eq)]
pub enum Currency {
    USD,
    EUR,
    GBP,
    JPY,
    BTC,
    ETH,
}

#[derive(FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Asset {
    pub symbol: String,
    pub name: String,
    pub currency: Currency,
}

#[derive(FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Position {
    pub asset: Asset,
    pub quantity: f64,
    pub price_per_unit: f64,
}

#[derive(FromOCaml, ToOCaml, OCamlDescriber)]
pub struct Portfolio {
    pub id: String,
    pub name: String,
    pub positions: Vec<Position>,
}

#[ocaml_interop::export]
pub fn create_asset(
    cr: &mut OCamlRuntime,
    symbol: OCaml<String>,
    name: OCaml<String>,
    currency: OCaml<Currency>,
) -> OCaml<Asset> {
    let asset = Asset {
        symbol: symbol.to_rust(),
        name: name.to_rust(),
        currency: currency.to_rust(),
    };
    asset.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn create_position(
    cr: &mut OCamlRuntime,
    asset: OCaml<Asset>,
    quantity: OCaml<OCamlFloat>,
    price_per_unit: OCaml<OCamlFloat>,
) -> OCaml<Position> {
    let position = Position {
        asset: asset.to_rust(),
        quantity: quantity.to_rust(),
        price_per_unit: price_per_unit.to_rust(),
    };
    position.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn create_portfolio(
    cr: &mut OCamlRuntime,
    id: OCaml<String>,
    name: OCaml<String>,
    positions: OCaml<OCamlList<Position>>,
) -> OCaml<Portfolio> {
    let portfolio = Portfolio {
        id: id.to_rust(),
        name: name.to_rust(),
        positions: positions.to_rust(),
    };
    portfolio.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn add_position_to_portfolio(
    cr: &mut OCamlRuntime,
    portfolio: OCaml<Portfolio>,
    position: OCaml<Position>,
) -> OCaml<Portfolio> {
    let mut port: Portfolio = portfolio.to_rust();
    port.positions.push(position.to_rust());
    port.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn calculate_position_value(
    cr: &mut OCamlRuntime,
    position: OCaml<Position>,
) -> OCaml<OCamlFloat> {
    let pos: Position = position.to_rust();
    let value = pos.quantity * pos.price_per_unit;
    value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn calculate_portfolio_value(
    cr: &mut OCamlRuntime,
    portfolio: OCaml<Portfolio>,
) -> OCaml<OCamlFloat> {
    let port: Portfolio = portfolio.to_rust();
    let total: f64 = port
        .positions
        .iter()
        .map(|p| p.quantity * p.price_per_unit)
        .sum();
    total.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn filter_positions_by_currency(
    cr: &mut OCamlRuntime,
    portfolio: OCaml<Portfolio>,
    currency: OCaml<Currency>,
) -> OCaml<OCamlList<Position>> {
    let port: Portfolio = portfolio.to_rust();
    let currency: Currency = currency.to_rust();
    let filtered: Vec<Position> = port
        .positions
        .into_iter()
        .filter(|p| p.asset.currency == currency)
        .collect();
    filtered.to_ocaml(cr)
}
