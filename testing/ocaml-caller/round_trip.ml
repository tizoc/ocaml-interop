(* SPDX-License-Identifier: MIT *)

(* The values go to Rust and back, using only the generated declarations. If one of
   them doesn't have the layout that the conversions use, the values are different. *)

open Round_trip_bindings

exception RustPanic of string

let () = Callback.register_exception "rust_panic_exn" (RustPanic "")

external teardown : unit -> unit = "ocaml_interop_teardown"

(* [compare] also compares the tags of the blocks, so it notices, for example, a record of
   floats that is not stored as one. *)
let check name convert expected_text value =
  let text, result = convert value in
  Gc.compact ();
  Alcotest.(check string) name expected_text text;
  Alcotest.(check bool) (name ^ " is the same") true (compare value result = 0);
  Alcotest.(check int)
    (name ^ " has the same tag")
    (Obj.tag (Obj.repr value))
    (Obj.tag (Obj.repr result))

let test_records () =
  let open Records in
  check "mixed" mixed
    {|Mixed { text: "a", int: -5, float: 1.5, type: true, boxed: 7 }|}
    { text = "a"; int = -5; float = 1.5; type_ = true; boxed = 7l };
  check "floats" floats "Floats { x: 1.5, y: 2.5 }" { x = 1.5; y = 2.5 };
  check "one float" one_float "OneFloat { only: 1.5 }" { only = 1.5 };
  check "one string" one_string {|OneString { only_text: "a" }|}
    { only_text = "a" };
  Alcotest.(check string)
    "from a borrowed string" "a"
    (trim_one_string { only_text = " a " }).only_text;
  check "transparent floats" transparent_floats
    "TransparentFloats { width: Meters(1.5), height: Meters(2.5) }"
    { width = 1.5; height = 2.5 }

let test_tuple_structs () =
  check "newtype" newtype "Newtype(5)" (Newtype 5);
  check "float newtype" float_newtype "FloatNewtype(1.5)" (FloatNewtype 1.5);
  check "pair" pair "Pair(1.5, 2.5)" (1.5, 2.5);
  check "meters" meters "Meters(1.5)" 1.5;
  check "names" names {|Names(["a", "b"])|} [ "a"; "b" ]

let test_variants () =
  let open Variants in
  check "constant" constant "Second" Second_one;
  check "single constructor" single_constructor {|Only("a")|} (Only "a");
  List.iter
    (fun (text, value) -> check text shape text value)
    [
      ("Empty", Empty);
      ({|One("a")|}, One "a");
      ("Tuple((1.5, 2.5))", Tuple (1.5, 2.5));
      ("Two(1.5, 2.5)", Two (1.5, 2.5));
      ("Unknown", Unknown);
      ("Record { a: 1.5, b: 2.5 }", Record { a = 1.5; b = 2.5 });
      ("SingleField { field: 1.5 }", SingleField { field = 1.5 });
    ]

let test_polymorphic_variants () =
  check "constant tags" constant_tags "Right" `Right;
  List.iter
    (fun (text, value) -> check text tags text value)
    [
      ("Empty", `Empty);
      ("One(5)", `One 5);
      ({|Tuple((1.5, "a"))|}, `Tuple (1.5, "a"));
      ({|Two(1.5, "a")|}, `Two (1.5, "a"));
      ("Record { a: 1.5, b: true }", `Record (1.5, true));
      ({|Renamed("a")|}, `lowercase "a");
      ("Floats(Floats { x: 1.5, y: 2.5 })", `Floats { Records.x = 1.5; y = 2.5 });
    ]

let test_generic_and_recursive_types () =
  check "entry" entry {|Entry { key: "a", value: 5 }|}
    { Records.key = "a"; value = 5L };
  check "entry of floats" float_entry "Entry { key: 1.5, value: Meters(2.5) }"
    { Records.key = 1.5; value = 2.5 };
  let leaf = { label = "leaf"; children = []; parent = Some Missing } in
  let parent = Some (To { label = "to"; tree = leaf }) in
  check "tree" tree
    ({|Tree { label: "root", children: [|}
    ^ {|Tree { label: "leaf", children: [], parent: Some(Missing) }], |}
    ^ {|parent: Some(To { label: "to", tree: |}
    ^ {|Tree { label: "leaf", children: [], parent: Some(Missing) } }) }|})
    { label = "root"; children = [ leaf ]; parent }

let test_builtin_types () =
  check "no option" options "None" None;
  check "nested none" options "Some(None)" (Some None);
  check "nested options" options "Some(Some(5))" (Some (Some 5));
  check "results" results {|[Ok(1.5), Err("a")]|} [ Ok 1.5; Error "a" ];
  check "tuples" tuples "(1, (2, 3), true)" (1, (2l, 3L), true);
  check "floatarray" floatarray "[1.5, 2.5]" (Float.Array.of_list [ 1.5; 2.5 ]);
  check "int array" int_array "[1, 2]" [| 1; 2 |];
  check "record array" record_array "[Floats { x: 1.5, y: 2.5 }]"
    [| { Records.x = 1.5; y = 2.5 } |];
  check "float uniform array" float_uniform_array "[Meters(1.5), Meters(2.5)]"
    (Base.Uniform_array.of_list [ 1.5; 2.5 ]);
  check "bytes" byte_string "[0, 255]" (Bytes.of_string "\000\255")

let test_bigarrays () =
  let module Array1 = Bigarray.Array1 in
  let floats = Array1.of_array Bigarray.float64 C_layout [| 1.5; 2.5 |] in
  let result = double_floats floats in
  Alcotest.(check bool) "float kind" true (Array1.kind result = Float64);
  Alcotest.(check (float 0.0)) "float value" 5.0 result.{1};
  let ints = Array1.of_array Bigarray.nativeint C_layout [| 1n; -2n |] in
  let result = double_nativeints ints in
  Alcotest.(check bool) "nativeint kind" true (Array1.kind result = Nativeint);
  Alcotest.(check int) "nativeint value" (-4) (Nativeint.to_int result.{1})

let test_opaque_types () =
  let registry =
    create_registry
      [ { Records.key = "a"; value = 5L }; { key = "b"; value = 6L } ]
  in
  Gc.compact ();
  let check = Alcotest.(check (option int64)) in
  check "found" (Some 6L) (find_in_registry registry "b");
  check "not found" None (find_in_registry registry "c")

let test_functions () =
  let open Records in
  let value = { text = "a"; int = 1; float = 1.5; type_ = true; boxed = 7l } in
  let result = update_mixed (fun mixed int -> { mixed with int }) value in
  Alcotest.(check bool) "updated record" true (result = { value with int = 12 });
  Alcotest.(check string)
    "all kinds of arguments"
    "1.5 a -5 true 2.5 6 7 Floats { x: 3.5, y: 4.5 } 5.5 8 Some(First)"
    (show_arguments 1.5 "a" (-5) true 2.5 6L 7l { x = 3.5; y = 4.5 } 5.5 8
       (Some First))

let test_functions_in_impl () =
  Alcotest.(check (float 0.)) "floats" 3.75 (api_scale 1.5 2.5);
  Alcotest.(check string) "a boxed argument" "ababab" (api_repeat "ab" 3);
  Alcotest.(check bool) "6 equal arguments" true (argv 1L 1L 1L 1L 1L 1L);
  Alcotest.(check bool) "6 arguments" false (argv 1L 1L 1L 1L 1L 2L)

let () =
  let mode =
    match Sys.backend_type with Sys.Bytecode -> "bytecode" | _ -> "native"
  in
  Fun.protect ~finally:teardown (fun () ->
      Alcotest.run ~and_exit:false
        (Printf.sprintf "Generated bindings (%s)" mode)
        [
          ( "round trip",
            [
              Alcotest.test_case "convert_records" `Quick test_records;
              Alcotest.test_case "convert_tuple_structs" `Quick
                test_tuple_structs;
              Alcotest.test_case "convert_variants" `Quick test_variants;
              Alcotest.test_case "convert_polymorphic_variants" `Quick
                test_polymorphic_variants;
              Alcotest.test_case "convert_generic_and_recursive_types" `Quick
                test_generic_and_recursive_types;
              Alcotest.test_case "convert_builtin_types" `Quick
                test_builtin_types;
              Alcotest.test_case "use_bigarrays" `Quick test_bigarrays;
              Alcotest.test_case "use_opaque_types" `Quick test_opaque_types;
              Alcotest.test_case "call_functions" `Quick test_functions;
              Alcotest.test_case "call_functions_in_impl" `Quick
                test_functions_in_impl;
            ] );
        ])
