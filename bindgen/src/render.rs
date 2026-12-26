// SPDX-License-Identifier: MIT

//! Writes the OCaml code.

use std::{
    any::TypeId,
    collections::{HashMap, HashSet},
};

use ocaml_interop::{
    describe::{
        Constructor, ConstructorArgs, Field, Passing, RecordLayout, Signature, SignatureType, Tag,
        TypeBody, TypeDecl, TypeExpr,
    },
    internal::hash_variant,
};

use crate::{
    error,
    layout::{self, Declaration, Layout, PlacedType, Scope},
    names::{self, Kind},
    Error, NOT_SUPPORTED,
};

const RENAME_TYPE: &str = "Use `#[ocaml(name = \"...\")]` or `ty_as` to give it another name";
const RENAME_MEMBER: &str = "Use `#[ocaml(name = \"...\")]` to give it another name";
const RENAME_TAG: &str = "Use `#[ocaml(tag = \"...\")]` to give it another name";
const RENAME_FUNCTION: &str = "Use `external_as` to give it another name";
const RENAME_MODULE: &str = "Give it another name";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `.ml`
    Implementation,
    /// `.mli`
    Interface,
}

pub fn render(layout: &Layout, kind: FileKind) -> Result<String, Error> {
    let mut renderer = Renderer {
        kind,
        types: &layout.types,
        modules: Vec::new(),
        scopes: vec![Names::default()],
        output: String::new(),
    };
    renderer.scope(&layout.root)?;
    Ok(renderer.output)
}

/// What was already declared in a module.
#[derive(Default)]
struct Names {
    types: HashMap<String, TypeId>,
    modules: HashMap<String, Names>,
    functions: HashSet<String>,
    /// If the fields and constructors of mutually recursive types can have the same names, here and in
    /// the modules inside
    allows_repeated_members: bool,
}

struct Renderer<'a> {
    kind: FileKind,
    types: &'a HashMap<TypeId, PlacedType>,
    /// The names of the modules that are being written, from the outermost one
    modules: Vec<String>,
    /// The names declared in the file and in each one of `modules`
    scopes: Vec<Names>,
    output: String,
}

impl Renderer<'_> {
    fn line(&mut self, line: &str) {
        self.output.push_str(&"  ".repeat(self.modules.len()));
        self.output.push_str(line);
        self.output.push('\n');
    }

    fn current_names(&mut self) -> &mut Names {
        self.scopes
            .last_mut()
            .expect("the scope of the file is always there")
    }

    fn scope(&mut self, scope: &Scope) -> Result<(), Error> {
        for declaration in &scope.declarations {
            match declaration {
                Declaration::Types(ids) => self.type_group(ids)?,
                Declaration::External { name, signature } => self.external(name, signature)?,
                Declaration::Module { name, contents } => {
                    names::check(name, Kind::Uppercase, "the name of a module", RENAME_MODULE)?;
                    // This is the only thing that is not the same in an interface
                    self.line(&match self.kind {
                        FileKind::Implementation => format!("module {name} = struct"),
                        FileKind::Interface => format!("module {name} : sig"),
                    });
                    self.modules.push((*name).to_owned());
                    self.scopes.push(Names::default());
                    self.scope(contents)?;
                    self.modules.pop();
                    let names = self.scopes.pop().unwrap_or_default();
                    self.current_names()
                        .modules
                        .insert((*name).to_owned(), names);
                    self.line("end");
                }
            }
        }
        Ok(())
    }

    fn type_group(&mut self, ids: &[TypeId]) -> Result<(), Error> {
        let types = self.types;

        // All of them can be used by the others
        for id in ids {
            let name = types[id].decl.name.as_str();
            names::check(name, Kind::Lowercase, "the name of a type", RENAME_TYPE)?;
            if self
                .current_names()
                .types
                .insert(name.to_owned(), *id)
                .is_some()
            {
                return error(format!(
                    "there are two types with the name `{name}` in the same module. {RENAME_TYPE}, \
                     or declare them in different modules"
                ));
            }
        }

        let is_allowed = self
            .scopes
            .iter()
            .any(|names| names.allows_repeated_members);
        if ids.len() > 1 && !is_allowed {
            // They can have fields and constructors with the same names. That is only a warning,
            // but it is an error in the default configuration of Dune
            self.line("[@@@ocaml.warning \"-30\"]");
            self.current_names().allows_repeated_members = true;
        }
        for (index, id) in ids.iter().enumerate() {
            let keyword = if index == 0 { "type" } else { "and" };
            self.type_declaration(keyword, &types[id].decl, ids)?;
        }
        Ok(())
    }

    /// `group` are the types that are declared together with this one.
    fn type_declaration(
        &mut self,
        keyword: &str,
        decl: &TypeDecl,
        group: &[TypeId],
    ) -> Result<(), Error> {
        let name = decl.name.as_str();
        let params = decl.params.iter().map(|param| format!("'{param}"));
        let start = format!("{keyword} {}", with_args(params.collect(), name));

        match &decl.body {
            TypeBody::Abstract => self.line(&start),
            TypeBody::Alias(ty) => {
                let ty = self.type_expr(ty, &format!("the type `{name}`"))?;
                self.line(&format!("{start} = {ty}"));
            }
            TypeBody::Record {
                fields, layouts, ..
            } => {
                self.check_layout(fields, layouts, name, group)?;
                self.line(&format!("{start} = {{"));
                for field in self.fields(fields, name)? {
                    self.line(&format!("  {field};"));
                }
                self.line(&format!("}}{}", boxed_attribute(fields.len() == 1)));
            }
            TypeBody::Variant(constructors) => {
                let names = constructors.iter().map(|constructor| constructor.name);
                check_repeated(names, "constructors", name)?;
                self.line(&format!("{start} ="));
                let is_single_value = match constructors.as_slice() {
                    [constructor] => match &constructor.args {
                        ConstructorArgs::Tuple(types) => types.len() == 1,
                        ConstructorArgs::Record(fields) => fields.len() == 1,
                        _ => false,
                    },
                    _ => false,
                };
                for constructor in constructors {
                    let constructor = self.constructor(constructor, name)?;
                    let attribute = boxed_attribute(is_single_value);
                    self.line(&format!("  | {constructor}{attribute}"));
                }
            }
            TypeBody::PolymorphicVariant(tags) => {
                check_tag_values(tags, name)?;
                self.line(&format!("{start} = ["));
                for tag in tags {
                    let what = format!("a tag of the type `{name}`");
                    names::check(tag.name, Kind::Any, &what, RENAME_TAG)?;
                    let tag = match &tag.arg {
                        Some(arg) => {
                            let context = format!("the tag `{}` of the type `{name}`", tag.name);
                            format!("`{} of {}", tag.name, self.type_expr(arg, &context)?)
                        }
                        None => format!("`{}", tag.name),
                    };
                    self.line(&format!("  | {tag}"));
                }
                self.line("]");
            }
            _ => return not_supported(&format!("the type `{name}`")),
        }
        Ok(())
    }

    /// Checks that the conversions of a record use the layout that OCaml will use for it.
    fn check_layout(
        &self,
        fields: &[Field],
        layouts: &[RecordLayout],
        type_name: &str,
        group: &[TypeId],
    ) -> Result<(), Error> {
        let is_float = fields
            .iter()
            .all(|field| layout::is_float(&field.ty, group, self.types) == Some(true));
        let ocaml_layout = if is_float {
            RecordLayout::Floats
        } else {
            RecordLayout::Values
        };
        for layout in layouts {
            match layout {
                layout if *layout == ocaml_layout => {}
                RecordLayout::Values | RecordLayout::Floats => {
                    return error(format!(
                        "OCaml and Rust would use different layouts for the type `{type_name}`, \
                         because they don't agree on whether all its fields are floats. Use \
                         `#[ocaml(as_ = \"OCamlFloat\")]` in the fields that are always floats, or \
                         declare their types with `#[ocaml(transparent)]` and derive \
                         `DefaultOCamlMapping` for them"
                    ));
                }
                _ => return not_supported(&format!("the type `{type_name}`")),
            }
        }
        Ok(())
    }

    fn fields(&self, fields: &[Field], type_name: &str) -> Result<Vec<String>, Error> {
        check_repeated(fields.iter().map(|field| field.name), "fields", type_name)?;
        fields
            .iter()
            .map(|Field { name, ty, .. }| {
                let what = format!("a field of the type `{type_name}`");
                names::check(name, Kind::Lowercase, &what, RENAME_MEMBER)?;
                let context = format!("the field `{name}` of the type `{type_name}`");
                Ok(format!("{name} : {}", self.type_expr(ty, &context)?))
            })
            .collect()
    }

    fn constructor(&self, constructor: &Constructor, type_name: &str) -> Result<String, Error> {
        let Constructor { name, args, .. } = constructor;
        let what = format!("a constructor of the type `{type_name}`");
        names::check(name, Kind::Uppercase, &what, RENAME_MEMBER)?;

        let context = format!("the constructor `{name}` of the type `{type_name}`");
        Ok(match args {
            ConstructorArgs::Tuple(types) if types.is_empty() => (*name).to_owned(),
            ConstructorArgs::Tuple(types) => {
                let types = self.type_exprs(types, &context)?;
                format!("{name} of {}", types.join(" * "))
            }
            ConstructorArgs::Record(fields) => {
                let fields = self.fields(fields, type_name)?;
                format!("{name} of {{ {} }}", fields.join("; "))
            }
            _ => return not_supported(&context),
        })
    }

    fn external(&mut self, name: &str, signature: &Signature) -> Result<(), Error> {
        let Signature {
            name: native_name,
            bytecode_name,
            noalloc,
            params,
            result,
            ..
        } = signature;
        names::check(
            name,
            Kind::Lowercase,
            "the name of a function",
            RENAME_FUNCTION,
        )?;
        if !self.current_names().functions.insert(name.to_owned()) {
            return error(format!(
                "there are two functions with the name `{name}` in the same module"
            ));
        }
        if matches!(result.ty, TypeExpr::Function { .. }) {
            return error(format!(
                "`{native_name}` returns a function. OCaml would call it with the parameters of \
                 both, so the type of the result must be a `#[ocaml(transparent)]` one instead"
            ));
        }

        let context = format!("the function `{native_name}`");
        let types = params
            .iter()
            .chain([result])
            .map(|SignatureType { ty, passing, .. }| {
                let ty = self.type_expr(ty, &context)?;
                Ok(match passing {
                    Passing::Value => ty,
                    Passing::Unboxed => format!("({ty} [@unboxed])"),
                    Passing::Untagged => format!("({ty} [@untagged])"),
                    _ => return not_supported(&context),
                })
            })
            .collect::<Result<Vec<_>, Error>>()?
            .join(" -> ");
        let bytecode_name = bytecode_name
            .map(|name| format!("\"{name}\" "))
            .unwrap_or_default();
        let noalloc = if *noalloc { " [@@noalloc]" } else { "" };
        self.line(&format!(
            "external {name} : {types} = {bytecode_name}\"{native_name}\"{noalloc}"
        ));
        Ok(())
    }

    fn type_exprs(&self, types: &[TypeExpr], context: &str) -> Result<Vec<String>, Error> {
        types.iter().map(|ty| self.type_expr(ty, context)).collect()
    }

    /// `context` is what uses the type, for the errors
    fn type_expr(&self, ty: &TypeExpr, context: &str) -> Result<String, Error> {
        Ok(match ty {
            TypeExpr::Named { path, args, .. } => {
                if !names::is_type_path(path) {
                    return error(format!(
                        "{context} uses `{path}` as the name of an OCaml type, but it can only be \
                         like `name` or `Module.name`. Use the other cases of `TypeExpr` for tuples, \
                         functions and parameters"
                    ));
                }
                self.check_not_declared(path, context)?;
                with_args(self.type_exprs(args, context)?, path)
            }
            TypeExpr::Declared { decl, args, .. } => {
                let path = self.path_to_type(decl.id(), context)?;
                with_args(self.type_exprs(args, context)?, &path)
            }
            TypeExpr::Tuple(types) => {
                format!("({})", self.type_exprs(types, context)?.join(" * "))
            }
            TypeExpr::Function { params, result, .. } => {
                let params = self.type_exprs(params, context)?.join(" -> ");
                format!("({params} -> {})", self.type_expr(result, context)?)
            }
            TypeExpr::UniformArray(ty) => {
                let path = layout::path_of_uniform_array(ty, self.types);
                self.check_not_declared(path, context)?;
                format!("{} {path}", self.type_expr(ty, context)?)
            }
            TypeExpr::Var(name) => format!("'{name}"),
            TypeExpr::Undescribed(name) => {
                return error(format!(
                    "{context} uses `{name}`, that has no OCaml description, or a type inside of \
                     it doesn't. Derive `OCamlDescriber`, or implement it if the type is defined in \
                     OCaml. A `DynBox` of a type parameter can't be described, because it is a \
                     different abstract type for each one"
                ));
            }
            _ => return not_supported(context),
        })
    }

    /// Checks that a type that is not from here is not hidden by one that is.
    fn check_not_declared(&self, path: &str, context: &str) -> Result<(), Error> {
        for module in names::modules_of_path(path) {
            if self
                .scopes
                .iter()
                .any(|names| names.modules.contains_key(module))
            {
                return error(format!(
                    "{context} uses the OCaml type `{path}`, but the generated code has another \
                     module with the name `{module}`. {RENAME_MODULE}"
                ));
            }
        }
        if self
            .scopes
            .iter()
            .any(|names| names.types.contains_key(path))
        {
            return error(format!(
                "{context} uses the OCaml type `{path}`, but the generated code declares another \
                 one with that name. {RENAME_TYPE}"
            ));
        }
        Ok(())
    }

    /// The shortest path from the current module, after checking that it is the right type for
    /// OCaml: another one with the same name could be closer.
    fn path_to_type(&self, id: TypeId, context: &str) -> Result<String, Error> {
        let PlacedType { decl, modules, .. } = &self.types[&id];
        let common = modules
            .iter()
            .zip(&self.modules)
            .take_while(|(module, current)| module == current)
            .count();
        let path = &modules[common..];

        let found = match path {
            [] => self
                .scopes
                .iter()
                .rev()
                .find_map(|names| names.types.get(&decl.name)),
            [first, others @ ..] => self
                .scopes
                .iter()
                .rev()
                .find_map(|names| names.modules.get(first))
                .and_then(|names| {
                    others
                        .iter()
                        .try_fold(names, |names, module| names.modules.get(module))
                })
                .and_then(|names| names.types.get(&decl.name)),
        };
        let full_path = [path, std::slice::from_ref(&decl.name)].concat().join(".");
        if found != Some(&id) {
            let hidden_by = match path {
                [] => format!("type with that name that is closer. {RENAME_TYPE}"),
                [module, ..] => {
                    format!("module `{module}` that is closer. Give another name to one of them")
                }
            };
            return error(format!(
                "{context} uses the type `{full_path}`, but there is another {hidden_by}"
            ));
        }
        Ok(full_path)
    }
}

fn not_supported<T>(context: &str) -> Result<T, Error> {
    error(format!("{context} is not valid: {NOT_SUPPORTED}"))
}

fn check_repeated<'a>(
    names: impl Iterator<Item = &'a str>,
    what: &str,
    type_name: &str,
) -> Result<(), Error> {
    let mut found = HashSet::new();
    for name in names {
        if !found.insert(name) {
            return error(format!(
                "the type `{type_name}` has two {what} with the name `{name}`. {RENAME_MEMBER}"
            ));
        }
    }
    Ok(())
}

/// Only a hash of the name of a tag is stored in the values, so two of them can be the same.
fn check_tag_values(tags: &[Tag], type_name: &str) -> Result<(), Error> {
    let mut found = HashMap::new();
    for Tag { name, .. } in tags {
        if let Some(other) = found.insert(hash_variant(name), name) {
            return error(format!(
                "OCaml uses the same value for the tags `{other}` and `{name}` of the type \
                 `{type_name}`. {RENAME_TAG}"
            ));
        }
    }
    Ok(())
}

fn with_args(args: Vec<String>, name: &str) -> String {
    match args.as_slice() {
        [] => name.to_owned(),
        [arg] => format!("{arg} {name}"),
        args => format!("({}) {name}", args.join(", ")),
    }
}

/// OCaml has an option to not allocate a block for the types with only one value inside. The
/// conversions always do it, so this is needed to not depend on that option.
fn boxed_attribute(is_single_value: bool) -> &'static str {
    if is_single_value {
        " [@@boxed]"
    } else {
        ""
    }
}
