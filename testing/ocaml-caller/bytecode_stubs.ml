(* Copyright (c) Bruno Deferrari
   SPDX-License-Identifier: MIT *)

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

let test_primitives () =
  Alcotest.(check int) "int" (-42) (twice (-21));
  Alcotest.(check bool) "true" false (negate true);
  Alcotest.(check bool) "false" true (negate false);
  Alcotest.(check (float 0.0)) "float" 1.25 (half 2.5)

let test_values () =
  Alcotest.(check string) "2 arguments" "foobar" (concat "foo" "bar")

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
          test_case "pass_values" `Quick test_values;
          test_case "pass_5_arguments" `Quick test_5_arguments;
          test_case "pass_6_arguments" `Quick test_6_arguments;
          test_case "raise_panic" `Quick test_panic;
        ] );
    ];
  teardown ()
