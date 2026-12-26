open Generated_bindings

let () =
  let team = { Types.name = "Analysts"; members = [] } in
  let team = Functions.add_member team (Functions.make_person "Ada" 36) in
  let team = Functions.add_member team { name = "Charles"; age = 44 } in

  List.iter
    (fun { Types.name; age } -> Printf.printf "Member: %s (%d)\n%!" name age)
    team.members;

  match Functions.oldest_member team with
  | Some { name; _ } -> Printf.printf "The oldest one is %s\n%!" name
  | None -> print_endline "The team is empty"
