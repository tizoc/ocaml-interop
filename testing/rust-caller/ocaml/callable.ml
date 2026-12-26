(* SPDX-License-Identifier: MIT *)

type test_record = {
  i: int;
  f: float;
  i32: int32;
  i64: int64;
  s: string;
  t: int * float;
}

type movement =
  | Step of int
  | RotateLeft
  | RotateRight

type polymorphic_enum = [
  | `Unit
  | `Single of float
  | `Multiple of (int * string)
]

(* Records where every field is a [float] are stored as a flat block of
   unboxed doubles. Everything else boxes its floats, including generic
   records, constructor arguments and inline records. *)
type float_record = { x: float; y: float }

type single_float_record = { value: float }

type mixed_record = { weight: float; count: int }

(* These ones have the same representation as the type on the right *)
type user_id = int
type label = string
type tags = string list
type meters = float
type distance = meters
type 'a wrapper = 'a
type transparent_floats = { up: meters; down: distance; left: float wrapper; right: float }
type transparent_fields = { id: user_id; label: label; tags: tags option }

type 'a generic_record = { first: 'a; second: 'a }

type float_variant =
  | Pair of float * float
  | Inline of { a: float; b: float }

type polymorphic_payloads = [
  | `Nothing
  | `One of float
  | `Two of int * string
  | `Three of int * float * string
  | `Named of string * int
]

let increment_bytes bytes first_n =
  let limit = (min (Bytes.length bytes) first_n) - 1 in
  for i = 0 to limit do
    let value = (Bytes.get_uint8 bytes i) + 1 in
    Bytes.set_uint8 bytes i value
  done;
  bytes

let decrement_bytes bytes first_n =
  let limit = (min (Bytes.length bytes) first_n) - 1 in
  for i = 0 to limit do
    let value = (Bytes.get_uint8 bytes i) - 1 in
    Bytes.set_uint8 bytes i value
  done;
  bytes

let increment_ints_list ints =
  List.map ((+) 1) ints

let twice x = 2 * x

let make_tuple a b = (a, b)

let make_some x = Some x

let make_ok x = Ok x

let make_error x = Error x

let stringify_record { i; f; i32; i64; s; t = (t1, t2); } =
  Printf.sprintf "{ i=%d; f=%.2f; i32=%ld; i64=%Ld; s=%s; t=(%d, %.2f) }"
    i f i32 i64 s t1 t2

let stringify_variant = function
  | RotateLeft -> "RotateLeft"
  | RotateRight -> "RotateRight"
  | Step n -> Printf.sprintf "Step(%d)" n

let stringify_polymorphic_variant = function
  | `Single n -> Printf.sprintf "Single(%.2f)" n
  | `Multiple (n, s) -> Printf.sprintf "Multiple(%d, %s)" n s
  | `Unit -> "Unit"

let make_float_record x y = { x; y }
let stringify_float_record { x; y } = Printf.sprintf "{ x=%.2f; y=%.2f }" x y

let make_single_float_record value = { value }
let stringify_single_float_record { value } = Printf.sprintf "{ value=%.2f }" value

let make_mixed_record weight count = { weight; count }
let stringify_mixed_record { weight; count } =
  Printf.sprintf "{ weight=%.2f; count=%d }" weight count

let make_transparent_fields (id : user_id) (label : label) (tags : tags) =
  { id; label; tags = Some tags }
let stringify_transparent_fields { id; label; tags } =
  Printf.sprintf "{ id=%d; label=%s; tags=%s }" id label
    (String.concat "," (Option.value tags ~default:[]))

let make_transparent_floats (up : meters) (down : distance) left right =
  { up; down; left; right }
let stringify_transparent_floats { up; down; left; right } =
  Printf.sprintf "{ up=%.2f; down=%.2f; left=%.2f; right=%.2f }" up down left
    right

let make_generic_float_record first second : float generic_record =
  { first; second }
let stringify_generic_float_record ({ first; second } : float generic_record) =
  Printf.sprintf "{ first=%.2f; second=%.2f }" first second

let make_float_variants () = [ Pair (1.5, 2.5); Inline { a = 3.5; b = 4.5 } ]
let stringify_float_variant = function
  | Pair (a, b) -> Printf.sprintf "Pair(%.2f, %.2f)" a b
  | Inline { a; b } -> Printf.sprintf "Inline{ a=%.2f; b=%.2f }" a b

let polymorphic_payloads : polymorphic_payloads list = [
  `Nothing;
  `One 1.5;
  `Two (7, "seven");
  `Three (8, 2.5, "eight");
  `Named ("nine", 9);
]
let make_polymorphic_payloads () = polymorphic_payloads
let is_polymorphic_payloads l = l = polymorphic_payloads

let raises_message_exception msg = failwith msg

let raises_nonblock_exception () = raise Not_found

exception WithInt of int

let raises_nonmessage_exception () = raise (WithInt 10)

let reverse_list_and_compact l =
 let r = List.rev l in
 Gc.compact ();
 r

let double_u16_array arr =
  let open Bigarray in
  let n = Array1.dim arr in
  for i = 0 to pred n do
    Array1.(set arr i ((get arr i) * 2))
  done

let bigarray_size_in_bytes arr = Bigarray.Array1.size_in_bytes arr

(* Maps [len] floats of the file, starting from the byte [pos] *)
let map_floats path pos len =
  let fd = Unix.openfile path [ Unix.O_RDONLY ] 0 in
  let array =
    Unix.map_file fd ~pos Bigarray.float64 Bigarray.c_layout false [| len |]
  in
  Unix.close fd;
  Bigarray.array1_of_genarray array

let describe_4 a b c d = Printf.sprintf "%d %s %.1f %b" a b c d

let describe_10 a b c d e f g h i j =
  Printf.sprintf "%s %d %d %d %d %d %d %d %d %s" a b c d e f g h i j

let register_late_function () =
  Callback.register "late_function" (fun n -> n + 1)

let rec is_even n = n = 0 || is_odd (n - 1)
and is_odd n = n <> 0 && is_even (n - 1)

external rust_at_exit : int -> unit = "rust_at_exit"

let () = at_exit (fun () -> rust_at_exit 42)

let () =
  Callback.register "register_late_function" register_late_function;
  Callback.register "is_even" is_even;
  Callback.register "is_odd" is_odd;
  Callback.register "not_a_function" 1;
  Callback.register "also_not_a_function" "text";
  Callback.register "map_floats" map_floats;
  Callback.register "describe_4" describe_4;
  Callback.register "describe_10" describe_10;
  Callback.register "bigarray_size_in_bytes" bigarray_size_in_bytes;
  Callback.register "increment_bytes" increment_bytes;
  Callback.register "decrement_bytes" decrement_bytes;
  Callback.register "increment_ints_list" increment_ints_list;
  Callback.register "twice" twice;
  Callback.register "make_tuple" make_tuple;
  Callback.register "make_some" make_some;
  Callback.register "make_ok" make_ok;
  Callback.register "make_error" make_error;
  Callback.register "stringify_record" stringify_record;
  Callback.register "stringify_variant" stringify_variant;
  Callback.register "stringify_polymorphic_variant" stringify_polymorphic_variant;
  Callback.register "make_float_record" make_float_record;
  Callback.register "stringify_float_record" stringify_float_record;
  Callback.register "make_single_float_record" make_single_float_record;
  Callback.register "stringify_single_float_record" stringify_single_float_record;
  Callback.register "make_mixed_record" make_mixed_record;
  Callback.register "stringify_mixed_record" stringify_mixed_record;
  Callback.register "make_transparent_fields" make_transparent_fields;
  Callback.register "stringify_transparent_fields" stringify_transparent_fields;
  Callback.register "make_transparent_floats" make_transparent_floats;
  Callback.register "stringify_transparent_floats" stringify_transparent_floats;
  Callback.register "make_generic_float_record" make_generic_float_record;
  Callback.register "stringify_generic_float_record" stringify_generic_float_record;
  Callback.register "make_float_variants" make_float_variants;
  Callback.register "stringify_float_variant" stringify_float_variant;
  Callback.register "make_polymorphic_payloads" make_polymorphic_payloads;
  Callback.register "is_polymorphic_payloads" is_polymorphic_payloads;
  Callback.register "raises_message_exception" raises_message_exception;
  Callback.register "raises_nonmessage_exception" raises_nonmessage_exception;
  Callback.register "raises_nonblock_exception" raises_nonblock_exception;
  Callback.register "gc_compact" Gc.compact;
  Callback.register "reverse_list_and_compact" reverse_list_and_compact;
  Callback.register "double_u16_array" double_u16_array;
