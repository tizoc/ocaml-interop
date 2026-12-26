(* SPDX-License-Identifier: MIT *)

exception RustPanic of string

let () = Callback.register_exception "rust_panic_exn" (RustPanic "")

module Rust = struct
  include Generated_bindings

  external tests_teardown : unit -> unit = "ocaml_interop_teardown"
end

type movement = Rust.movement =
  | Step of { count : int }
  | Expand of {
      width : int;
      height : int;
  }
  | RotateLeft
  | RotateRight

type movement_polymorphic = Rust.movement_polymorphic
(* [ `Step of int
   | `Expand of int * int
   | `RotateLeft
   | `RotateRight ] *)

let test_twice () = Alcotest.(check int) "Multiply by 2" 20 (Rust.twice 10)

let test_twice_boxed_i64 () =
  Alcotest.(check int64)
    "Multiply by 2 (boxed int64)" 20L (Rust.twice_boxed_i64 10L)

let test_twice_boxed_i32 () =
  Alcotest.(check int32)
    "Multiply by 2 (boxed int32)" 20l (Rust.twice_boxed_i32 10l)

let test_twice_boxed_float () =
  Alcotest.(check (float 0.0))
    "Multiply boxed float by 2" 20.0
    (Rust.twice_boxed_float 10.0)

let test_twice_unboxed_float () =
  Alcotest.(check (float 0.0))
    "Multiply unboxed float by 2" 20.0
    (Rust.twice_unboxed_float 10.0)

let test_add_unboxed_floats_noalloc () =
  Alcotest.(check (float 0.0))
    "Add two unboxed floats" 60.0
    (Rust.add_unboxed_floats_noalloc 10.0 50.0)

let test_return () =
  let check_string = Alcotest.(check string) in
  check_string "Before the end" "negative" (Rust.return_describe (-1));
  check_string "In a loop" "odd, divided by 3" (Rust.return_describe 9);
  check_string "In a match" "zero" (Rust.return_describe 0);
  check_string "At the end" "big" (Rust.return_describe 102);
  check_string "At the end" "other" (Rust.return_describe 7);
  check_string "An argument" "text" (Rust.return_same "text" true);
  check_string "Not the argument" "different" (Rust.return_same "text" false);
  Alcotest.(check bool) "Unit" true (Rust.return_unit 0 true = ());
  Alcotest.(check bool) "Unit" true (Rust.return_unit 1 false = ());
  Alcotest.(check (float 0.0)) "Without allocations" 0.0
    (Rust.return_noalloc (-1.5));
  Alcotest.(check (float 0.0)) "Without allocations" 1.5
    (Rust.return_noalloc 1.5)

let test_total_distance_noalloc () =
  (* Converting the fields allocates in the major heap, which must not have any
     effect in the values that OCaml has in registers and in the minor heap *)
  let total = ref 0.0 in
  let kept = ref [] in
  for i = 1 to 500_000 do
    let first = float_of_int i in
    let distances = { Rust.first; second = first +. 1.0 } in
    total := !total +. Rust.total_distance_noalloc distances;
    if i mod 1000 = 0 then kept := distances :: !kept
  done;
  Alcotest.(check (float 0.0)) "Total" 250_001_000_000.0 !total;
  List.iteri
    (fun i { Rust.first; second } ->
      let expected = float_of_int ((500 - i) * 1000) in
      Alcotest.(check (float 0.0)) "First" expected first;
      Alcotest.(check (float 0.0)) "Second" (expected +. 1.0) second)
    !kept

let test_increment_bytes () =
  let expected = Bytes.of_string "1111111111000000" in
  let result = Rust.increment_bytes (Bytes.of_string "0000000000000000") 10 in
  Alcotest.(check bytes) "Increment first 10 bytes" expected result

let test_increment_ints_list () =
  let expected = [ 1; 2; 3; 4; 5; 6; 7; 8; 9; 10 ] in
  let result = Rust.increment_ints_list [ 0; 1; 2; 3; 4; 5; 6; 7; 8; 9 ] in
  Alcotest.(check (list int)) "Increment ints in list" expected result

let test_increment_ints_uniform_array () =
  let expected = [ 1; 2; 3; 4; 5; 6; 7; 8; 9; 10 ] in
  let result =
    Array.to_list
      (Rust.increment_ints_uniform_array [| 0; 1; 2; 3; 4; 5; 6; 7; 8; 9 |])
  in
  Alcotest.(check (list int)) "Increment ints in uniform array" expected result

let test_increment_floats_uniform_array () =
  let expected = [ 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9.; 10. ] in
  let result =
    Base.Uniform_array.to_list
      (Rust.increment_floats_uniform_array
         (Base.Uniform_array.of_list [ 0.; 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9. ]))
  in
  Alcotest.(check (list (float 0.)))
    "Increment ints in uniform array" expected result

let test_increment_floats_float_array () =
  let expected = [ 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9.; 10. ] in
  let result =
    Float.Array.to_list
      (Rust.increment_floats_float_array
         (Float.Array.of_list [ 0.; 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9. ]))
  in
  Alcotest.(check (list (float 0.)))
    "Increment ints in uniform array" expected result

let test_make_tuple () =
  let expected = ("fst", 9) in
  let result = Rust.make_tuple "fst" 9 in
  Alcotest.(check (pair string int)) "Make a tuple" expected result

let test_make_some () =
  let expected = Some "some" in
  let result = Rust.make_some "some" in
  Alcotest.(check (option string)) "Make a Some(string)" expected result

let test_make_ok () =
  let expected = Ok 10 in
  let result = Rust.make_ok 10 in
  Alcotest.(check (result int string)) "Make an Ok(int)" expected result

let test_make_error () =
  let expected = Error "error" in
  let result = Rust.make_error "error" in
  Alcotest.(check (result int string)) "Make an Error(string)" expected result

let test_interpret_movement () =
  let expected =
    [ "RotateLeft"; "Step(10)"; "Expand { width: 1, height: 2 }" ]
  in
  let result =
    [
      Rust.string_of_movement RotateLeft;
      Rust.string_of_movement (Step { count = 10 });
      Rust.string_of_movement (Expand { height = 2; width = 1 });
    ]
  in
  Alcotest.(check (list string)) "Interpret a variant" expected result

let test_interpret_polymorphic_movement () =
  let expected =
    [ "`RotateLeft"; "`Step(10)"; "`Expand(1, 2)" ]
  in
  let result =
    [
      Rust.string_of_polymorphic_movement `RotateLeft;
      Rust.string_of_polymorphic_movement (`Step 10);
      Rust.string_of_polymorphic_movement (`Expand (1, 2));
    ]
  in
  Alcotest.(check (list string))
    "Interpret a polymorphic variant" expected result

let test_call_ocaml_closure () =
  let expected = [ Ok 1; Error "some error message"; Error "no message" ] in
  let result =
    [
      Rust.call_ocaml_closure (fun x -> x + 1);
      Rust.call_ocaml_closure (fun _ -> failwith "some error message");
      Rust.call_ocaml_closure (fun _ -> raise Not_found);
    ]
  in
  Alcotest.(check (list (result int string))) "Call a closure" expected result

let test_call_ocaml_closures_with_mixed_arguments () =
  (* The collections happen while Rust has the arguments of the next calls *)
  let concat args =
    Gc.compact ();
    String.concat "," args
  in
  for i = 1 to 20 do
    let text = string_of_int i in
    Alcotest.(check (pair string string))
      "Results"
      (text ^ ",a", String.concat "," [ text; "b"; text; "c" ])
      (Rust.call_ocaml_closures_with_mixed_arguments
         (fun a b -> concat [ a; b ])
         (fun a b c d -> concat [ a; b; c; d ])
         text)
  done

let test_call_ocaml_closure_and_return_exn () =
  let expected =
    [ Ok 1; Error (Failure "some error message"); Error Not_found ]
  in
  let result =
    [
      Rust.call_ocaml_closure_and_return_exn (fun x -> x + 1);
      Rust.call_ocaml_closure_and_return_exn (fun _ ->
          failwith "some error message");
      Rust.call_ocaml_closure_and_return_exn (fun _ -> raise Not_found);
    ]
  in
  let exn = Alcotest.of_pp Base.Exn.pp in
  Alcotest.(check (list (result int exn)))
    "Call a closure and return exn" expected result

let test_byte_function () =
  let expected = 1 + 2 + 3 + 4 + 5 + 6 + 7 in
  let result = Rust.rust_add_7ints 1 2 3 4 5 6 7 in
  Alcotest.(check int) "Call a bytecode function" expected result

let test_rust_panic_with_message () =
  let panic_message_from_ocaml = "This is a custom panic message" in
  Alcotest.check_raises "Rust function panics with a specific message when bool is true"
    (RustPanic panic_message_from_ocaml)
    (fun () -> Rust.should_panic_with_message panic_message_from_ocaml true);
  try
    Rust.should_panic_with_message panic_message_from_ocaml false;
    Alcotest.(check pass) "Rust function does not panic when bool is false" () ()
  with
  | RustPanic msg -> Alcotest.fail ("Expected no panic, but got RustPanic: " ^ msg)
  | exn -> Alcotest.fail ("Expected no panic, but got unexpected exception: " ^ Printexc.to_string exn)

(* The exception is a heap allocated value like any other, so it moves *)
let test_rust_panic_exception_moved_by_gc () =
  let exception Fresh of string in
  Callback.register_exception "rust_panic_exn" (Fresh "");
  let check_panic message =
    Alcotest.check_raises message (Fresh message) (fun () ->
        Rust.should_panic_with_message message true)
  in
  Fun.protect
    ~finally:(fun () ->
      Callback.register_exception "rust_panic_exn" (RustPanic ""))
    (fun () ->
      check_panic "before minor collection";
      Gc.minor ();
      check_panic "after minor collection";
      let garbage = List.init 100_000 string_of_int in
      check_panic "after reusing the minor heap";
      Gc.compact ();
      check_panic "after compaction";
      ignore (Sys.opaque_identity garbage))

let test_rust_panic_with_null_bytes () =
  let message = "null \000 bytes \000" in
  Alcotest.check_raises "The message is preserved" (RustPanic message)
    (fun () -> Rust.should_panic_with_message message true)

(* Raising an exception skips the destructors of the Rust values in the stack *)
let test_rust_panic_payload_is_dropped () =
  let before = Rust.dropped_payloads () in
  Alcotest.check_raises "Panic with a payload that isn't a string"
    (RustPanic "Rust panic occurred, but unable to extract panic message.")
    Rust.panic_with_custom_payload;
  Alcotest.(check int) "Dropped payloads" 1 (Rust.dropped_payloads () - before)

let test_nested_domain_lock () =
  Alcotest.check_raises "The lock is held in exported functions"
    (RustPanic "the current thread already holds the OCaml domain lock")
    Rust.nested_domain_lock

let test_domain_lock_in_other_thread () =
  Alcotest.(check int) "Multiply by 2" 20 (Rust.twice_in_other_thread 10)

let test_panic_while_releasing_lock () =
  let panic_message = "Testing panic during lock release" in
  Alcotest.check_raises
    "Rust function panics with specific message while lock released"
    (RustPanic panic_message)
    (fun () -> Rust.panic_while_releasing_lock panic_message true);
  try
    Rust.panic_while_releasing_lock "This message should not be used in panic" false;
    Alcotest.(check pass)
      "Rust function does not panic while lock released when bool is false"
      () ()
  with
  | RustPanic msg ->
      Alcotest.fail
        ("Expected no panic (lock released), but got RustPanic: " ^ msg)
  | exn ->
      Alcotest.fail
        ("Expected no panic (lock released), but got unexpected exception: "
        ^ Printexc.to_string exn)

(* Sleeps on the Rust thread releasing the OCaml runtime lock *)
let test_blocking_section () =
  let before = Unix.gettimeofday () in
  let p = Thread.create (fun () -> Rust.sleep_releasing 500) () in
  Thread.delay 0.01;
  let after = Unix.gettimeofday () in
  Thread.join p;
  let testable =
    if after -. before > 0.2 then
      Alcotest.fail "Blocking section releases the runtime lock"
    else Alcotest.pass
  in
  Alcotest.check testable "Blocking section releases the runtime lock" () ()

(* Sleeps on the Rust thread without releasing the OCaml runtime lock *)
let test_regular_section () =
  let before = Unix.gettimeofday () in
  let p = Thread.create (fun () -> Rust.sleep 500) () in
  Thread.delay 0.01;
  let after = Unix.gettimeofday () in
  Thread.join p;
  let testable =
    if after -. before < 0.5 then Alcotest.fail "Acquires the runtime lock"
    else Alcotest.pass
  in
  Alcotest.check testable "Acquires the runtime lock" () ()

(* --- Portfolio Management Types and Bindings --- *)

(* Type equality verification for basic types *)

(* Type equality verification for portfolio management domain *)
type currency = Rust.currency = USD | EUR | GBP | JPY | BTC | ETH

type asset = Rust.asset = {
  symbol : string;
  name : string;
  currency : currency;
}

type position = Rust.position = {
  asset : asset;
  quantity : float;
  price_per_unit : float;
}

type portfolio = Rust.portfolio = {
  id : string;
  name : string;
  positions : position list;
}

(* --- Portfolio Management Business Logic --- *)
let create_sample_asset symbol name currency =
  Rust.create_asset symbol name currency

let create_sample_position asset quantity price_per_unit =
  Rust.create_position asset quantity price_per_unit

let create_sample_portfolio id name positions =
  Rust.create_portfolio id name positions

let test_portfolio_creation () =
  let portfolio = create_sample_portfolio "P001" "Growth Portfolio" [] in
  Alcotest.(check string) "Portfolio ID" "P001" portfolio.id;
  Alcotest.(check string) "Portfolio name" "Growth Portfolio" portfolio.name;
  Alcotest.(check int) "Initial positions" 0 (List.length portfolio.positions)

let test_add_position_to_portfolio () =
  let asset = create_sample_asset "AAPL" "Apple Inc." USD in
  let position = create_sample_position asset 100.0 150.0 in
  let portfolio = create_sample_portfolio "P002" "Tech Portfolio" [] in
  let updated_portfolio = Rust.add_position_to_portfolio portfolio position in
  Alcotest.(check int) "Position count" 1 (List.length updated_portfolio.positions);
  let p = List.hd updated_portfolio.positions in
  Alcotest.(check string) "Asset symbol" "AAPL" p.asset.symbol;
  Alcotest.(check (float 0.01)) "Quantity" 100.0 p.quantity;
  Alcotest.(check (float 0.01)) "Price per unit" 150.0 p.price_per_unit

let test_portfolio_value_calculation () =
  let asset1 = create_sample_asset "AAPL" "Apple Inc." USD in
  let asset2 = create_sample_asset "GOOGL" "Alphabet Inc." USD in
  let pos1 = create_sample_position asset1 100.0 150.0 in
  let pos2 = create_sample_position asset2 10.0 2800.0 in
  let portfolio = create_sample_portfolio "P003" "Tech Portfolio" [pos1; pos2] in
  let total_value = Rust.calculate_portfolio_value portfolio in
  Alcotest.(check (float 0.01)) "Portfolio value" 43000.0 total_value

(* --- Test Suite Organization --- *)
let portfolio_tests = [
  Alcotest.test_case "portfolio_creation" `Quick test_portfolio_creation;
  Alcotest.test_case "add_position_to_portfolio" `Quick test_add_position_to_portfolio;
  Alcotest.test_case "portfolio_value_calculation" `Quick test_portfolio_value_calculation;
]

let () =
  let open Alcotest in
  run "Tests"
    [
      ( "basic",
        [
          test_case "Rust.twice" `Quick test_twice;
          test_case "Rust.twice_boxed_i64" `Quick test_twice_boxed_i64;
          test_case "Rust.twice_boxed_i32" `Quick test_twice_boxed_i32;
          test_case "Rust.twice_boxed_float" `Quick test_twice_boxed_float;
          test_case "Rust.twice_unboxed_float" `Quick test_twice_unboxed_float;
          test_case "Rust.add_unboxed_floats_noalloc" `Quick
            test_add_unboxed_floats_noalloc;
          test_case "Rust.return" `Quick test_return;
          test_case "Rust.total_distance_noalloc" `Quick
            test_total_distance_noalloc;
          test_case "Rust.increment_bytes" `Quick test_increment_bytes;
          test_case "Rust.increment_ints_list" `Quick test_increment_ints_list;
          test_case "Rust.increment_ints_uniform_array" `Quick
            test_increment_ints_uniform_array;
          test_case "Rust.increment_floats_uniform_array" `Quick
            test_increment_floats_uniform_array;
          test_case "Rust.increment_floats_float_array" `Quick
            test_increment_floats_float_array;
          test_case "Rust.make_tuple" `Quick test_make_tuple;
          test_case "Rust.make_some" `Quick test_make_some;
          test_case "Rust.make_ok" `Quick test_make_ok;
          test_case "Rust.make_error" `Quick test_make_error;
          test_case "Rust.sleep_releasing" `Quick test_blocking_section;
          test_case "Rust.sleep" `Quick test_regular_section;
          test_case "Rust.string_of_movement" `Quick test_interpret_movement;
          test_case "Rust.string_of_polymorphic_movement" `Quick
            test_interpret_polymorphic_movement;
          test_case "Rust.call_ocaml_closure" `Quick test_call_ocaml_closure;
          test_case "Rust.call_ocaml_closures_with_mixed_arguments" `Quick
            test_call_ocaml_closures_with_mixed_arguments;
          test_case "Rust.call_ocaml_closure_and_return_exn" `Quick
            test_call_ocaml_closure_and_return_exn;
          test_case "Rust.rust_rust_add_7ints" `Quick test_byte_function;
          test_case "Rust.rust_should_panic_with_message" `Quick test_rust_panic_with_message;
          test_case "Rust.panic_exception_moved_by_gc" `Quick
            test_rust_panic_exception_moved_by_gc;
          test_case "Rust.panic_with_null_bytes" `Quick
            test_rust_panic_with_null_bytes;
          test_case "Rust.panic_payload_is_dropped" `Quick
            test_rust_panic_payload_is_dropped;
          test_case "Rust.nested_domain_lock" `Quick test_nested_domain_lock;
          test_case "Rust.twice_in_other_thread" `Quick
            test_domain_lock_in_other_thread;
          test_case "Rust.panic_while_releasing_lock" `Quick test_panic_while_releasing_lock;
        ] );
      ("OCaml-Rust Portfolio Management", portfolio_tests);
    ];
  Rust.tests_teardown ()
