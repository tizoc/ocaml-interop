(* SPDX-License-Identifier: MIT *)

(* The bytecode runtime passes the arguments of a primitive in a different way
   when there are more than 5, so there must be cases on both sides of that. *)

exception RustPanic of string

let () = Callback.register_exception "rust_panic_exn" (RustPanic "")

external teardown : unit -> unit = "ocaml_interop_teardown"

external twice : (int[@untagged]) -> (int[@untagged])
  = "rust_twice_untagged_byte" "rust_twice_untagged"

external negate : (bool[@untagged]) -> (bool[@untagged])
  = "rust_negate_byte" "rust_negate"
[@@noalloc]

external is_odd : (int64[@unboxed]) -> (bool[@untagged])
  = "rust_is_odd_byte" "rust_is_odd"

external is_odd_noalloc : (int64[@unboxed]) -> (bool[@untagged])
  = "rust_is_odd_noalloc_byte" "rust_is_odd_noalloc"
[@@noalloc]

external half : (float[@unboxed]) -> (float[@unboxed])
  = "rust_half_byte" "rust_half"

external concat : string -> string -> string
  = "rust_concat_byte" "rust_concat"

external show_5 :
  (bool[@untagged]) ->
  (float[@unboxed]) ->
  (int64[@unboxed]) ->
  (int32[@unboxed]) ->
  string ->
  string = "rust_show_5_byte" "rust_show_5"

external show_6 :
  (bool[@untagged]) ->
  (float[@unboxed]) ->
  (int64[@unboxed]) ->
  (int32[@unboxed]) ->
  string ->
  (int[@untagged]) ->
  string = "rust_show_6_byte" "rust_show_6"

external panic_with : string -> unit = "rust_panic_with_byte" "rust_panic_with"

(* The stubs of these ones are generated without the [bytecode] attribute, because they
   have primitive arguments *)

external twice_float : (float[@unboxed]) -> (float[@unboxed])
  = "__ocaml_interop_twice_unboxed_float_byte" "twice_unboxed_float"

external add_floats : (float[@unboxed]) -> (float[@unboxed]) -> (float[@unboxed])
  = "__ocaml_interop_add_unboxed_floats_noalloc_byte"
    "add_unboxed_floats_noalloc"
[@@noalloc]

external return_same : string -> (bool[@untagged]) -> string
  = "__ocaml_interop_rust_return_same_byte" "rust_return_same"

external last_text :
  string list -> unit -> string -> (bool[@untagged]) -> string
  = "__ocaml_interop_rust_last_text_byte" "rust_last_text"

let test_primitives () =
  Alcotest.(check int) "int" (-42) (twice (-21));
  Alcotest.(check bool) "true" false (negate true);
  Alcotest.(check bool) "false" true (negate false);
  Alcotest.(check (float 0.0)) "float" 1.25 (half 2.5)

(* The compiled code of these functions can leave the other bits of the number in the
   register that has the result, at least in x86-64 *)
let test_bool_results () =
  for num = 0 to 1000 do
    let expected = num mod 2 = 1 in
    let check = Alcotest.(check int) (string_of_int num) in
    check (Bool.to_int expected) (Bool.to_int (is_odd (Int64.of_int num)));
    check (Bool.to_int expected)
      (Bool.to_int (is_odd_noalloc (Int64.of_int num)));
    Alcotest.(check bool) "In a condition" expected
      (if is_odd_noalloc (Int64.of_int num) then true else false)
  done

let test_values () =
  Alcotest.(check string) "2 arguments" "foobar" (concat "foo" "bar")

let test_automatic_stubs () =
  Alcotest.(check (float 0.0)) "1 argument" 5.0 (twice_float 2.5);
  Alcotest.(check (float 0.0)) "2 arguments" 3.75 (add_floats 1.25 2.5);
  Alcotest.(check string) "Mixed arguments" "text" (return_same "text" true);
  Alcotest.(check string)
    "Mixed arguments" "different"
    (return_same "text" false)

let test_argument_patterns () =
  Alcotest.(check string)
    "Last text" "c"
    (last_text [ "a"; "b"; "c" ] () "ignored" true)

let test_5_arguments () =
  Alcotest.(check string)
    "5 arguments" "true 1.5 -2 3 four"
    (show_5 true 1.5 (-2L) 3l "four")

let test_6_arguments () =
  Alcotest.(check string)
    "6 arguments" "false 1.5 -2 3 four 5"
    (show_6 false 1.5 (-2L) 3l "four" 5)

let test_panic () =
  Alcotest.check_raises "panic" (RustPanic "message") (fun () ->
      panic_with "message")

let () =
  let open Alcotest in
  let backend =
    match Sys.backend_type with
    | Sys.Native -> "native"
    | Sys.Bytecode -> "bytecode"
    | Sys.Other name -> name
  in
  run ~and_exit:false
    ("Bytecode stubs (" ^ backend ^ ")")
    [
      ( "calls",
        [
          test_case "convert_primitives" `Quick test_primitives;
          test_case "convert_bool_results" `Quick test_bool_results;
          test_case "pass_values" `Quick test_values;
          test_case "use_automatic_stubs" `Quick test_automatic_stubs;
          test_case "ignore_arguments" `Quick test_argument_patterns;
          test_case "pass_5_arguments" `Quick test_5_arguments;
          test_case "pass_6_arguments" `Quick test_6_arguments;
          test_case "raise_panic" `Quick test_panic;
        ] );
    ];
  teardown ()
