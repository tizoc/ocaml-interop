// SPDX-License-Identifier: MIT

//! Which names are valid in OCaml.

use crate::{error, Error};

/// The keywords of OCaml 5.3, including the operators that are written as names.
const KEYWORDS: &[&str] = &[
    "and",
    "as",
    "asr",
    "assert",
    "begin",
    "class",
    "constraint",
    "do",
    "done",
    "downto",
    "effect",
    "else",
    "end",
    "exception",
    "external",
    "false",
    "for",
    "fun",
    "function",
    "functor",
    "if",
    "in",
    "include",
    "inherit",
    "initializer",
    "land",
    "lazy",
    "let",
    "lor",
    "lsl",
    "lsr",
    "lxor",
    "match",
    "method",
    "mod",
    "module",
    "mutable",
    "new",
    "nonrec",
    "object",
    "of",
    "open",
    "or",
    "private",
    "rec",
    "sig",
    "struct",
    "then",
    "to",
    "true",
    "try",
    "type",
    "val",
    "virtual",
    "when",
    "while",
    "with",
];

/// What a name is for, because it determines how it has to start.
#[derive(Clone, Copy)]
pub enum Kind {
    /// Types, fields and functions
    Lowercase,
    /// Modules and constructors
    Uppercase,
    /// Tags of polymorphic variants
    Any,
}

fn has_valid_characters(name: &str, kind: Kind) -> bool {
    let is_lowercase = name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_');
    let is_uppercase = name.starts_with(|c: char| c.is_ascii_uppercase());
    let is_valid_start = match kind {
        Kind::Lowercase => is_lowercase,
        Kind::Uppercase => is_uppercase,
        Kind::Any => is_lowercase || is_uppercase,
    };
    is_valid_start
        && name != "_"
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '\'')
}

/// If it looks like the name of a type, that can be inside of modules: `Map.Make(String).t`
pub fn is_type_path(path: &str) -> bool {
    let is_name = |name| has_valid_characters(name, Kind::Lowercase) && !KEYWORDS.contains(&name);
    match path.rsplit_once('.') {
        Some((module, name)) => is_module_path(module) && is_name(name),
        None => is_name(path),
    }
}

/// `Name`, `Module.Name` or `Functor(Argument)`
fn is_module_path(path: &str) -> bool {
    if let Some(path) = path.strip_suffix(')') {
        let mut depth = 1;
        let start = path.rfind(|c| {
            match c {
                ')' => depth += 1,
                '(' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        return start.is_some_and(|start| {
            is_module_path(&path[..start]) && is_module_path(&path[start + 1..])
        });
    }
    match path.rsplit_once('.') {
        Some((module, name)) => {
            is_module_path(module) && has_valid_characters(name, Kind::Uppercase)
        }
        None => has_valid_characters(path, Kind::Uppercase),
    }
}

/// The modules that are used in the path of a type, without the ones that are inside of others: `Map`
/// and `String` for `Map.Make(String).t`
pub fn modules_of_path(path: &str) -> impl Iterator<Item = &str> {
    let modules = path.rsplit_once('.').map_or("", |(modules, _)| modules);
    modules
        .split('(')
        .filter_map(|modules| modules.split(['.', ')']).next())
        .filter(|module| !module.is_empty())
}

/// `what` describes what has the name, and `solution` how to change it.
pub fn check(name: &str, kind: Kind, what: &str, solution: &str) -> Result<(), Error> {
    if KEYWORDS.contains(&name) {
        error(format!(
            "{what} can't be `{name}`, because it is a keyword in OCaml. {solution}"
        ))
    } else if !has_valid_characters(name, kind) {
        let start = match kind {
            Kind::Lowercase => ", starting with a lowercase letter",
            Kind::Uppercase => ", starting with an uppercase letter",
            Kind::Any => "",
        };
        error(format!(
            "{what} can't be `{name}`. In OCaml it can only have ASCII letters, digits, `_` and \
             `'`{start}. {solution}"
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_paths_of_types() {
        for path in [
            "t",
            "Calendar.Date.t'",
            "Map.Make(String).t",
            "Pair.Make(A.B)(C(D)).Inner.t",
        ] {
            assert!(is_type_path(path), "{path}");
        }
        for path in [
            "Calendar..t",
            ".t",
            "Map.Make().t",
            "(Map).t",
            "Map.(Make).t",
            "Make(A)B.t",
            "Make(A.t",
            "A)(B.t",
            "Make(a).t",
            "Calendar.T",
            "Calendar.type",
            "int * int",
        ] {
            assert!(!is_type_path(path), "{path}");
        }
    }

    #[test]
    fn test_modules_of_paths() {
        let modules = |path| modules_of_path(path).collect::<Vec<_>>();
        assert!(modules("t").is_empty());
        assert_eq!(modules("Calendar.Date.t"), ["Calendar"]);
        assert_eq!(
            modules("Pair.Make(A.B)(C(D)).Inner.t"),
            ["Pair", "A", "C", "D"]
        );
    }
}
