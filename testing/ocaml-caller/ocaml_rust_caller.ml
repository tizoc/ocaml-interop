(* Copyright (c) Viable Systems and TezEdge Contributors
   SPDX-License-Identifier: MIT *)

type movement =
  | Step of int
  | Expand of {
      width : int;
      height : int;
  }
  | RotateLeft
  | RotateRight

type movement_polymorphic =
  [ `Step of int
  | `Expand of int * int
  | `RotateLeft
  | `RotateRight ]

exception RustPanic of string

let () = Callback.register_exception "rust_panic_exn" (RustPanic "")

module Rust = struct
  external tests_teardown : unit -> unit = "ocaml_interop_teardown"
  external twice : int -> int = "rust_twice"
  external twice_boxed_i64 : int64 -> int64 = "rust_twice_boxed_i64"
  external twice_boxed_i32 : int32 -> int32 = "rust_twice_boxed_i32"
  external twice_boxed_float : float -> float = "rust_twice_boxed_float"

  external twice_unboxed_float : (float[@unboxed]) -> (float[@unboxed])
    = "" "rust_twice_unboxed_float"

  external add_unboxed_floats_noalloc : float -> float -> float
    = "" "rust_add_unboxed_floats_noalloc"
  [@@unboxed] [@@noalloc]

  external return_describe : int -> string = "rust_return_describe"

  external return_same : string -> (bool[@untagged]) -> string
    = "" "rust_return_same"

  external return_unit : int -> (bool[@untagged]) -> unit
    = "" "rust_return_unit"

  external return_noalloc : (float[@unboxed]) -> (float[@unboxed])
    = "" "rust_return_noalloc"
  [@@noalloc]

  type distances = { first : float; second : float }

  external total_distance_noalloc : distances -> (float[@unboxed])
    = "" "rust_total_distance_noalloc"
  [@@noalloc]

  external increment_bytes : bytes -> int -> bytes = "rust_increment_bytes"

  external increment_ints_list : int list -> int list
    = "rust_increment_ints_list"

  external increment_ints_uniform_array :
    int Base.Uniform_array.t -> int Base.Uniform_array.t
    = "rust_increment_ints_uniform_array"

  external increment_floats_uniform_array :
    float Base.Uniform_array.t -> float Base.Uniform_array.t
    = "rust_increment_floats_uniform_array"

  external increment_floats_float_array : floatarray -> floatarray
    = "rust_increment_floats_float_array"

  external make_tuple : string -> int -> string * int = "rust_make_tuple"
  external make_some : string -> string option = "rust_make_some"
  external make_ok : int -> (int, string) result = "rust_make_ok"
  external make_error : string -> (int, string) result = "rust_make_error"
  external sleep_releasing : int -> unit = "rust_sleep_releasing"
  external sleep : int -> unit = "rust_sleep"
  external string_of_movement : movement -> string = "rust_string_of_movement"

  external string_of_polymorphic_movement : movement_polymorphic -> string
    = "rust_string_of_polymorphic_movement"

  external call_ocaml_closure : (int -> int) -> (int, string) result
    = "rust_call_ocaml_closure"

  external call_ocaml_closures_with_mixed_arguments :
    (string -> string -> string) ->
    (string -> string -> string -> string -> string) ->
    string ->
    string * string = "rust_call_ocaml_closures_with_mixed_arguments"

  external call_ocaml_closure_and_return_exn : (int -> int) -> (int, exn) result
    = "rust_call_ocaml_closure_and_return_exn"

  external rust_rust_add_7ints :
    int -> int -> int -> int -> int -> int -> int -> int
    = "rust_rust_add_7ints_byte" "rust_rust_add_7ints"
  external rust_should_panic_with_message : string -> bool -> unit = "rust_should_panic_with_message"
  external panic_with_custom_payload : unit -> unit = "rust_panic_with_custom_payload"
  external dropped_payloads : unit -> int = "rust_dropped_payloads"
  external nested_domain_lock : unit -> unit = "rust_nested_domain_lock"
  external twice_in_other_thread : int -> int = "rust_twice_in_other_thread"
  external panic_while_releasing_lock : string -> bool -> unit = "rust_panic_while_releasing_lock"
end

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
    Base.Uniform_array.to_list
      (Rust.increment_ints_uniform_array
         (Base.Uniform_array.of_list [ 0; 1; 2; 3; 4; 5; 6; 7; 8; 9 ]))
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
      Rust.string_of_movement (Step 10);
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
  let result = Rust.rust_rust_add_7ints 1 2 3 4 5 6 7 in
  Alcotest.(check int) "Call a bytecode function" expected result

let test_rust_panic_with_message () =
  let panic_message_from_ocaml = "This is a custom panic message" in
  Alcotest.check_raises "Rust function panics with a specific message when bool is true"
    (RustPanic panic_message_from_ocaml)
    (fun () -> Rust.rust_should_panic_with_message panic_message_from_ocaml true);
  try
    Rust.rust_should_panic_with_message panic_message_from_ocaml false;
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
        Rust.rust_should_panic_with_message message true)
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
    (fun () -> Rust.rust_should_panic_with_message message true)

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
    ];
  Rust.tests_teardown ()
