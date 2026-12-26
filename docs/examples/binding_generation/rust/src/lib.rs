// SPDX-License-Identifier: MIT

use ocaml_interop::{
    DefaultOCamlMapping, FromOCaml, OCaml, OCamlDescriber, OCamlInt, OCamlRuntime, ToOCaml,
};

#[derive(Clone, Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Person {
    name: String,
    #[ocaml(as_ = "OCamlInt")]
    age: i64,
}

#[derive(Debug, FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
pub struct Team {
    name: String,
    members: Vec<Person>,
}

#[ocaml_interop::export]
pub fn make_person(
    cr: &mut OCamlRuntime,
    name: OCaml<String>,
    age: OCaml<OCamlInt>,
) -> OCaml<Person> {
    let person = Person {
        name: name.to_rust(),
        age: age.to_rust(),
    };
    person.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn add_member(cr: &mut OCamlRuntime, team: OCaml<Team>, person: OCaml<Person>) -> OCaml<Team> {
    let mut team: Team = team.to_rust();
    team.members.push(person.to_rust());
    team.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn oldest_member(cr: &mut OCamlRuntime, team: OCaml<Team>) -> OCaml<Option<Person>> {
    let team: Team = team.to_rust();
    let oldest = team.members.iter().max_by_key(|person| person.age);
    oldest.cloned().to_ocaml(cr)
}
