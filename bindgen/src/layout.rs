// SPDX-License-Identifier: MIT

//! Decides where each type is declared, and the order of the declarations.

use std::{
    any::TypeId,
    collections::{HashMap, HashSet, VecDeque},
};

use ocaml_interop::describe::{
    ConstructorArgs, Signature, SignatureType, TypeBody, TypeDecl, TypeDeclRef, TypeExpr,
};

use crate::{error, names::modules_of_path, Error, Item, Module, NOT_SUPPORTED};

pub struct Layout<'a> {
    pub types: HashMap<TypeId, PlacedType>,
    pub root: Scope<'a>,
}

pub struct PlacedType {
    pub decl: TypeDecl,
    /// The names of the modules where it is, from the outermost one
    pub modules: Vec<String>,
    /// If its module was chosen explicitly
    is_explicit: bool,
}

/// The contents of a module, in the order in which they have to be declared.
pub struct Scope<'a> {
    pub declarations: Vec<Declaration<'a>>,
}

pub enum Declaration<'a> {
    /// There is more than one type only if they are mutually recursive
    Types(Vec<TypeId>),
    External {
        name: &'a str,
        signature: &'a Signature,
    },
    Module {
        name: &'a str,
        contents: Scope<'a>,
    },
}

impl<'a> Layout<'a> {
    pub fn new(root: &'a Module) -> Result<Self, Error> {
        let mut types = HashMap::new();
        place_types(root, &mut Vec::new(), &mut types)?;
        let others = place_other_types(root, &mut types);
        check_descriptions(root, &others, &types)?;
        check_recursion(root, &others, &types)?;
        let root = Scope::new(root, others, &mut Vec::new(), &types)?;
        Ok(Self { types, root })
    }
}

/// Finds the module of the types that were declared explicitly.
fn place_types(
    module: &Module,
    path: &mut Vec<String>,
    types: &mut HashMap<TypeId, PlacedType>,
) -> Result<(), Error> {
    let mut module_names = HashSet::new();

    for item in &module.items {
        match item {
            Item::Type {
                ty: TypeExpr::Declared { decl: decl_ref, .. },
                name,
                ..
            } => {
                let mut decl = decl_ref.declaration();
                if let Some(name) = name {
                    decl.name.clone_from(name);
                }
                let name = decl.name.clone();
                let modules = path.clone();
                let placed = PlacedType {
                    decl,
                    modules,
                    is_explicit: true,
                };
                if types.insert(decl_ref.id(), placed).is_some() {
                    return error(format!("the type `{name}` is declared more than once"));
                }
            }
            Item::Type {
                ty: TypeExpr::Undescribed(name),
                ..
            } => {
                return error(format!("`{name}` has no OCaml description"));
            }
            Item::Type { rust_name, .. } => {
                return error(format!(
                    "`{rust_name}` can't be declared, because its type in OCaml exists already. Only \
                     the types that derive `OCamlDescriber` need a declaration"
                ));
            }
            Item::External { .. } => {}
            Item::Module { name, contents } => {
                if !module_names.insert(name) {
                    return error(format!("the module `{name}` is defined more than once"));
                }
                path.push(name.clone());
                place_types(contents, path, types)?;
                path.pop();
            }
        }
    }

    Ok(())
}

/// The types that are used but were not declared explicitly go in the outermost module.
fn place_other_types(root: &Module, types: &mut HashMap<TypeId, PlacedType>) -> Vec<TypeId> {
    let mut others = Vec::new();
    let mut pending = types_of_module(root, types)
        .into_iter()
        .flat_map(used_by_type)
        .collect::<VecDeque<_>>();
    let mut visited = HashSet::new();

    while let Some(decl_ref) = pending.pop_front() {
        let id = decl_ref.id();
        if !visited.insert(id) {
            continue;
        }
        let placed = types.entry(id).or_insert_with(|| {
            others.push(id);
            PlacedType {
                decl: decl_ref.declaration(),
                modules: Vec::new(),
                is_explicit: false,
            }
        });
        pending.extend(
            types_of_body(&placed.decl.body)
                .into_iter()
                .flat_map(used_by_type),
        );
    }

    others
}

impl<'a> Scope<'a> {
    fn new(
        module: &'a Module,
        other_types: Vec<TypeId>,
        path: &mut Vec<String>,
        types: &HashMap<TypeId, PlacedType>,
    ) -> Result<Self, Error> {
        let mut nodes = other_types.into_iter().map(Node::Type).collect::<Vec<_>>();
        nodes.extend(module.items.iter().filter_map(Node::new));

        let mut declarations = Vec::new();
        for group in sort_by_dependencies(&nodes, path, types) {
            let declaration = match group.as_slice() {
                [index] => match nodes[*index] {
                    Node::Type(id) => Declaration::Types(vec![id]),
                    Node::External { name, signature } => Declaration::External { name, signature },
                    Node::Module { name, contents } => {
                        path.push(name.to_owned());
                        let contents = Scope::new(contents, Vec::new(), path, types)?;
                        path.pop();
                        Declaration::Module { name, contents }
                    }
                },
                group => {
                    let ids = group
                        .iter()
                        .map(|index| match nodes[*index] {
                            Node::Type(id) => Some(id),
                            Node::External { .. } | Node::Module { .. } => None,
                        })
                        .collect::<Option<Vec<_>>>();
                    let Some(ids) = ids else {
                        let nodes = group.iter().map(|index| &nodes[*index]);
                        return error_no_valid_order(nodes, types);
                    };
                    Declaration::Types(ids)
                }
            };
            declarations.push(declaration);
        }

        Ok(Self { declarations })
    }
}

fn error_no_valid_order<'a, T>(
    group: impl Iterator<Item = &'a Node<'a>> + Clone,
    types: &HashMap<TypeId, PlacedType>,
) -> Result<T, Error> {
    let names = group
        .clone()
        .map(|node| node.describe(types))
        .collect::<Vec<_>>()
        .join(", ");
    let not_explicit = group
        .filter_map(|node| match node {
            Node::Type(id) if !types[id].is_explicit => Some(format!("`{}`", types[id].decl.name)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let solution = if not_explicit.is_empty() {
        "Types that are mutually recursive have to be in the same module".to_owned()
    } else {
        format!(
            "The types that are used but not declared are in the outermost module. Use `ty` to \
             declare them in the module that uses them: {}",
            not_explicit.join(", ")
        )
    };
    error(format!(
        "there is no valid order for these declarations, because each one uses another: {names}. \
         {solution}"
    ))
}

/// The derive macros always write valid descriptions, but they can be written by hand too.
///
/// This also rejects the cases of `TypeExpr` and `TypeBody` that are not known here, so the rest of the
/// code can ignore them.
fn check_descriptions(
    root: &Module,
    others: &[TypeId],
    types: &HashMap<TypeId, PlacedType>,
) -> Result<(), Error> {
    let mut ids = others.to_vec();
    declared_by_module(root, &mut ids);
    for id in ids {
        let TypeDecl {
            name, params, body, ..
        } = &types[&id].decl;
        let error = |problem: String| {
            error(format!(
                "the description of the type `{name}` is not valid: {problem}"
            ))
        };

        let mut found = HashSet::new();
        for param in params {
            if !param.is_ascii_lowercase() || !found.insert(param) {
                return error(format!("`'{param}` is repeated or is not a type variable"));
            }
        }
        let is_empty = match body {
            TypeBody::Abstract | TypeBody::Alias(_) => false,
            TypeBody::Record { fields, .. } => fields.is_empty(),
            TypeBody::Variant(constructors) => constructors.iter().any(
                |constructor| matches!(&constructor.args, ConstructorArgs::Record(fields) if fields.is_empty()),
            ) || constructors.is_empty(),
            TypeBody::PolymorphicVariant(tags) => tags.is_empty(),
            _ => return error(NOT_SUPPORTED.to_owned()),
        };
        if is_empty {
            return error(
                "it has no fields or no constructors. Use `TypeBody::Abstract`".to_owned(),
            );
        }
        for ty in types_of_body(body) {
            if let Some(problem) = find_problem(ty, Some(params), types) {
                return error(problem);
            }
        }
    }

    check_signatures(root, types)
}

fn check_signatures(module: &Module, types: &HashMap<TypeId, PlacedType>) -> Result<(), Error> {
    for item in &module.items {
        match item {
            Item::External { signature, .. } => {
                let problem = if signature.params.is_empty() {
                    Some("it has no parameters".to_owned())
                } else {
                    types_of_signature(signature)
                        .into_iter()
                        .find_map(|ty| find_problem(ty, None, types))
                };
                if let Some(problem) = problem {
                    return error(format!(
                        "the signature of the function `{}` is not valid: {problem}",
                        signature.name
                    ));
                }
            }
            Item::Module { contents, .. } => check_signatures(contents, types)?,
            Item::Type { .. } => {}
        }
    }
    Ok(())
}

/// What OCaml would not accept in a type, without considering the names. `params` are the variables
/// that can be used, if it is in a declaration.
fn find_problem(
    ty: &TypeExpr,
    params: Option<&[char]>,
    types: &HashMap<TypeId, PlacedType>,
) -> Option<String> {
    let mut problem = None;
    visit_type(ty, &mut |ty| {
        let found = match ty {
            TypeExpr::Tuple(types) if types.len() < 2 => {
                Some("a tuple needs at least two types".to_owned())
            }
            TypeExpr::Function { params, .. } if params.is_empty() => {
                Some("a function type needs at least one parameter".to_owned())
            }
            TypeExpr::Declared { decl, args, .. } => {
                let TypeDecl { name, params, .. } = &types[&decl.id()].decl;
                (args.len() != params.len()).then(|| {
                    format!(
                        "the type `{name}` has {} parameters, but it is used with {}",
                        params.len(),
                        args.len()
                    )
                })
            }
            TypeExpr::Var(name) => match params {
                Some(params) if !params.contains(name) => {
                    Some(format!("`'{name}` is not one of its parameters"))
                }
                None if !name.is_ascii_lowercase() => {
                    Some(format!("`'{name}` is not a type variable"))
                }
                _ => None,
            },
            TypeExpr::Named { .. }
            | TypeExpr::Tuple(_)
            | TypeExpr::Function { .. }
            | TypeExpr::UniformArray(_)
            | TypeExpr::Undescribed(_) => None,
            _ => Some(NOT_SUPPORTED.to_owned()),
        };
        if problem.is_none() {
            problem = found;
        }
        problem.is_none()
    });
    problem
}

/// Checks the types that use each other. The rest of the code can expand the aliases without checking
/// if they are recursive.
fn check_recursion(
    root: &Module,
    others: &[TypeId],
    types: &HashMap<TypeId, PlacedType>,
) -> Result<(), Error> {
    let mut ids = others.to_vec();
    declared_by_module(root, &mut ids);

    let dependencies = ids
        .iter()
        .map(|id| {
            types_of_body(&types[id].decl.body)
                .into_iter()
                .flat_map(used_by_type)
                .filter_map(|used| ids.iter().position(|id| *id == used.id()))
                .collect()
        })
        .collect();
    for group in Sorter::sort(dependencies) {
        let group = group.iter().map(|index| ids[*index]).collect::<Vec<_>>();
        check_aliases(&group, types)?;
        check_regularity(&group, types)?;
    }
    Ok(())
}

/// OCaml only accepts recursion through records and variants, not when expanding the aliases would
/// never end: `type node = int * node option`
fn check_aliases(group: &[TypeId], types: &HashMap<TypeId, PlacedType>) -> Result<(), Error> {
    let used_by_alias = |id: &TypeId| {
        let mut used = Vec::new();
        if let TypeBody::Alias(ty) = &types[id].decl.body {
            visit_type(ty, &mut |ty| match ty {
                TypeExpr::Declared { decl, .. } => {
                    used.push(decl.id());
                    // The recursion can be through the arguments of a polymorphic variant, but only
                    // if OCaml knows already that it is one: `type json = json node`
                    group.contains(&decl.id()) || !is_polymorphic_variant(ty, types)
                }
                _ => true,
            });
        }
        used
    };

    for id in group {
        let mut pending = used_by_alias(id);
        let mut visited = HashSet::new();
        while let Some(used) = pending.pop() {
            if used == *id {
                return error(format!(
                    "the type `{}` is recursive, but in OCaml that is only possible for records and \
                     variants. Use a struct with named fields or an enum",
                    types[id].decl.name
                ));
            }
            if visited.insert(used) {
                pending.extend(used_by_alias(&used));
            }
        }
    }
    Ok(())
}

fn is_polymorphic_variant(ty: &TypeExpr, types: &HashMap<TypeId, PlacedType>) -> bool {
    match ty {
        TypeExpr::Declared { decl, .. } => match &types[&decl.id()].decl.body {
            TypeBody::PolymorphicVariant(_) => true,
            // Not an infinite loop, because the types that a group uses are checked before
            TypeBody::Alias(ty) => is_polymorphic_variant(ty, types),
            _ => false,
        },
        _ => false,
    }
}

/// OCaml doesn't accept an alias or a polymorphic variant that uses itself with other parameters, not
/// even through other types, unless there is a record or a variant in between: `[ `A of int t ]` in
/// the declaration of `'a t`
fn check_regularity(group: &[TypeId], types: &HashMap<TypeId, PlacedType>) -> Result<(), Error> {
    // The usual case. Expanding the types takes too long if there are many that use each other
    if group
        .iter()
        .all(|id| uses_same_parameters(*id, group, types))
    {
        return Ok(());
    }

    for id in group {
        let TypeDecl {
            name, params, body, ..
        } = &types[id].decl;
        let variables = params
            .iter()
            .copied()
            .map(TypeExpr::Var)
            .collect::<Vec<_>>();
        let is_regular = match body {
            TypeBody::Alias(_) | TypeBody::PolymorphicVariant(_) => types_of_body(body)
                .iter()
                .all(|ty| is_regular(ty, *id, &variables, &mut vec![*id], group, types)),
            _ => true,
        };
        if !is_regular {
            return error(format!(
                "the type `{name}` uses itself with different type parameters, but in OCaml that \
                 is only possible through records and variants, not through polymorphic variants. \
                 Remove `#[ocaml(polymorphic_variant)]`, or use the same parameters"
            ));
        }
    }
    Ok(())
}

/// If a type uses the others of its group only with its own parameters, and in the same order.
fn uses_same_parameters(id: TypeId, group: &[TypeId], types: &HashMap<TypeId, PlacedType>) -> bool {
    fn check(ty: &TypeExpr, variables: &[TypeExpr], group: &[TypeId]) -> bool {
        let check_all = |types: &[TypeExpr]| types.iter().all(|ty| check(ty, variables, group));
        match ty {
            TypeExpr::Declared { decl, args, .. } => {
                (!group.contains(&decl.id()) || args == variables) && check_all(args)
            }
            TypeExpr::Named { args, .. } => check_all(args),
            TypeExpr::Tuple(types) => check_all(types),
            TypeExpr::Function { params, result, .. } => {
                check_all(params) && check(result, variables, group)
            }
            TypeExpr::UniformArray(ty) => check(ty, variables, group),
            _ => true,
        }
    }

    let TypeDecl { params, body, .. } = &types[&id].decl;
    let variables = params
        .iter()
        .copied()
        .map(TypeExpr::Var)
        .collect::<Vec<_>>();
    types_of_body(body)
        .iter()
        .all(|ty| check(ty, &variables, group))
}

/// `expanded` are the types that are being expanded, because each one is expanded only once, like
/// OCaml does. If one of them is not regular, that is found when it is the one being checked.
fn is_regular(
    ty: &TypeExpr,
    id: TypeId,
    variables: &[TypeExpr],
    expanded: &mut Vec<TypeId>,
    group: &[TypeId],
    types: &HashMap<TypeId, PlacedType>,
) -> bool {
    let mut check = |ty: &TypeExpr| is_regular(ty, id, variables, expanded, group, types);
    match ty {
        TypeExpr::Named { args, .. } => args.iter().all(check),
        TypeExpr::Tuple(types) => types.iter().all(check),
        TypeExpr::Function { params, result, .. } => params.iter().all(&mut check) && check(result),
        TypeExpr::UniformArray(ty) => check(ty),
        TypeExpr::Declared { decl, args, .. } => {
            if !args.iter().all(check) {
                return false;
            }
            let used = decl.id();
            if used == id {
                return args == variables;
            }
            if !group.contains(&used) || expanded.contains(&used) {
                return true;
            }
            let TypeDecl { params, body, .. } = &types[&used].decl;
            match body {
                TypeBody::Alias(_) | TypeBody::PolymorphicVariant(_) => {
                    expanded.push(used);
                    let is_regular = types_of_body(body).into_iter().all(|ty| {
                        let ty = replace_variables(ty, params, args);
                        is_regular(&ty, id, variables, expanded, group, types)
                    });
                    expanded.pop();
                    is_regular
                }
                _ => true,
            }
        }
        _ => true,
    }
}

/// The type that results from using the declaration of a generic type with some arguments.
pub fn replace_variables(ty: &TypeExpr, params: &[char], args: &[TypeExpr]) -> TypeExpr {
    let replace = |ty: &TypeExpr| replace_variables(ty, params, args);
    let replace_all = |types: &[TypeExpr]| types.iter().map(replace).collect::<Vec<_>>();
    match ty {
        TypeExpr::Named { path, args, .. } => TypeExpr::named_with(path, replace_all(args)),
        TypeExpr::Declared { decl, args, .. } => TypeExpr::declared(*decl, replace_all(args)),
        TypeExpr::Tuple(types) => TypeExpr::Tuple(replace_all(types)),
        TypeExpr::Function { params, result, .. } => {
            TypeExpr::function(replace_all(params), replace(result))
        }
        TypeExpr::UniformArray(ty) => TypeExpr::UniformArray(Box::new(replace(ty))),
        TypeExpr::Var(name) => match params.iter().position(|param| param == name) {
            Some(index) => args[index].clone(),
            None => ty.clone(),
        },
        _ => ty.clone(),
    }
}

/// If the values of a type are floats, looking through the aliases like OCaml does. It is not known if
/// they could be, at least in some of the instances of the type.
///
/// `group` are the types that are being declared together (`type ... and ...`). OCaml doesn't look
/// through the aliases that are there until all of them have been declared.
pub fn is_float(
    ty: &TypeExpr,
    group: &[TypeId],
    types: &HashMap<TypeId, PlacedType>,
) -> Option<bool> {
    const NOT_FLOATS: &[&str] = &[
        "bool",
        "bytes",
        "exn",
        "floatarray",
        "int",
        "int32",
        "int64",
        "list",
        "option",
        "result",
        "string",
        "unit",
        "Bigarray.Array1.t",
    ];

    match ty {
        TypeExpr::Named { path: "float", .. } => Some(true),
        TypeExpr::Named { path, .. } if NOT_FLOATS.contains(path) => Some(false),
        TypeExpr::Tuple(_) | TypeExpr::Function { .. } | TypeExpr::UniformArray(_) => Some(false),
        TypeExpr::Declared { decl, args, .. } => {
            let TypeDecl { params, body, .. } = &types[&decl.id()].decl;
            match body {
                TypeBody::Record { .. }
                | TypeBody::Variant(_)
                | TypeBody::PolymorphicVariant(_) => Some(false),
                TypeBody::Alias(_) if group.contains(&decl.id()) => None,
                TypeBody::Alias(ty) => is_float(&replace_variables(ty, params, args), group, types),
                // The conversions of the abstract types could have been implemented by hand
                _ => None,
            }
        }
        _ => None,
    }
}

/// The arrays of floats have a different layout in OCaml, so if the elements could be floats the type
/// has to be another one.
pub fn path_of_uniform_array(
    element: &TypeExpr,
    types: &HashMap<TypeId, PlacedType>,
) -> &'static str {
    match is_float(element, &[], types) {
        Some(false) => "array",
        Some(true) | None => "Base.Uniform_array.t",
    }
}

enum Node<'a> {
    Type(TypeId),
    External {
        name: &'a str,
        signature: &'a Signature,
    },
    Module {
        name: &'a str,
        contents: &'a Module,
    },
}

impl<'a> Node<'a> {
    fn new(item: &'a Item) -> Option<Self> {
        match item {
            Item::Type {
                ty: TypeExpr::Declared { decl, .. },
                ..
            } => Some(Self::Type(decl.id())),
            Item::Type { .. } => None,
            Item::External { name, signature } => Some(Self::External { name, signature }),
            Item::Module { name, contents } => Some(Self::Module { name, contents }),
        }
    }

    fn describe(&self, types: &HashMap<TypeId, PlacedType>) -> String {
        match self {
            Self::Type(id) => format!("the type `{}`", types[id].decl.name),
            Self::External { name, .. } => format!("the function `{name}`"),
            Self::Module { name, .. } => format!("the module `{name}`"),
        }
    }

    fn types<'b>(&self, types: &'b HashMap<TypeId, PlacedType>) -> Vec<&'b TypeExpr>
    where
        'a: 'b,
    {
        match self {
            Self::Type(id) => types_of_body(&types[id].decl.body),
            Self::External { signature, .. } => types_of_signature(signature),
            Self::Module { contents, .. } => types_of_module(contents, types),
        }
    }
}

/// Groups the nodes that depend on each other, with the groups ordered so that each one only
/// depends on the previous ones. Other than that, the order is not changed.
fn sort_by_dependencies(
    nodes: &[Node],
    path: &[String],
    types: &HashMap<TypeId, PlacedType>,
) -> Vec<Vec<usize>> {
    let types_of_nodes = nodes
        .iter()
        .map(|node| node.types(types))
        .collect::<Vec<_>>();
    let mut dependencies = types_of_nodes
        .iter()
        .map(|node_types| {
            node_types
                .iter()
                .flat_map(|ty| used_by_type(ty))
                .filter_map(|decl| node_of_type(decl.id(), nodes, path, types))
                .collect()
        })
        .collect::<Vec<Vec<_>>>();
    let groups = Sorter::sort(dependencies.clone());

    // What uses something of an outer module has to be before what hides it. If that is not possible,
    // the error is found when the names are written.
    for (index, node_types) in types_of_nodes.iter().enumerate() {
        for name in node_types
            .iter()
            .flat_map(|ty| outer_names(ty, path, types))
        {
            let hidden_by = nodes.iter().position(|node| match (node, &name) {
                (Node::Type(id), OuterName::Type(name)) => types[id].decl.name == *name,
                (Node::Module { name, .. }, OuterName::Module(module)) => name == module,
                _ => false,
            });
            if let Some(hidden_by) = hidden_by.filter(|other| *other != index) {
                dependencies[hidden_by].push(index);
            }
        }
    }
    let groups_with_names = Sorter::sort(dependencies);
    if groups_with_names.len() == groups.len() {
        groups_with_names
    } else {
        groups
    }
}

/// The node of a module where a type is declared, unless it is in an outer module
fn node_of_type(
    id: TypeId,
    nodes: &[Node],
    path: &[String],
    types: &HashMap<TypeId, PlacedType>,
) -> Option<usize> {
    let inner_modules = types[&id].modules.strip_prefix(path)?;
    nodes.iter().position(|node| match (node, inner_modules) {
        (Node::Type(other_id), []) => *other_id == id,
        (Node::Module { name, .. }, [module, ..]) => name == module,
        _ => false,
    })
}

/// How something that is declared outside of a module is found from it
enum OuterName<'a> {
    Type(&'a str),
    Module(&'a str),
}

fn names_of_path(path: &str) -> Vec<OuterName<'_>> {
    if path.contains('.') {
        modules_of_path(path).map(OuterName::Module).collect()
    } else {
        vec![OuterName::Type(path)]
    }
}

fn outer_names<'a>(
    ty: &'a TypeExpr,
    path: &[String],
    types: &'a HashMap<TypeId, PlacedType>,
) -> Vec<OuterName<'a>> {
    let mut names = Vec::new();
    visit_type(ty, &mut |ty| {
        match ty {
            TypeExpr::Named { path, .. } => names.extend(names_of_path(path)),
            TypeExpr::UniformArray(ty) => {
                names.extend(names_of_path(path_of_uniform_array(ty, types)))
            }
            TypeExpr::Declared { decl, .. } => {
                let PlacedType { decl, modules, .. } = &types[&decl.id()];
                if !modules.starts_with(path) {
                    let module = modules
                        .iter()
                        .zip(path)
                        .position(|(module, current)| module != current);
                    names.push(match module {
                        Some(index) => OuterName::Module(&modules[index]),
                        None => OuterName::Type(&decl.name),
                    });
                }
            }
            _ => {}
        }
        true
    });
    names
}

#[derive(Clone, Copy)]
enum State {
    NotVisited,
    /// In the stack, with the order in which it was visited
    Visiting(usize),
    Grouped,
}

/// Tarjan's algorithm
struct Sorter {
    dependencies: Vec<Vec<usize>>,
    states: Vec<State>,
    visited: usize,
    stack: Vec<usize>,
    groups: Vec<Vec<usize>>,
}

impl Sorter {
    fn sort(dependencies: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let count = dependencies.len();
        let mut sorter = Self {
            dependencies,
            states: vec![State::NotVisited; count],
            visited: 0,
            stack: Vec::new(),
            groups: Vec::new(),
        };
        for index in 0..count {
            if matches!(sorter.states[index], State::NotVisited) {
                sorter.visit(index);
            }
        }
        sorter.groups
    }

    /// Returns the first visited node that can be reached from this one
    fn visit(&mut self, index: usize) -> usize {
        let order = self.visited;
        self.visited += 1;
        self.states[index] = State::Visiting(order);
        self.stack.push(index);

        let mut lowest = order;
        for dependency in self.dependencies[index].clone() {
            match self.states[dependency] {
                State::NotVisited => lowest = lowest.min(self.visit(dependency)),
                State::Visiting(other) => lowest = lowest.min(other),
                State::Grouped => {}
            }
        }

        if lowest == order {
            let start = self.stack.iter().position(|other| *other == index);
            let mut group = self.stack.split_off(start.unwrap_or_default());
            group.sort_unstable();
            for member in &group {
                self.states[*member] = State::Grouped;
            }
            self.groups.push(group);
        }

        lowest
    }
}

fn declared_by_module(module: &Module, declared: &mut Vec<TypeId>) {
    for item in &module.items {
        match item {
            Item::Type {
                ty: TypeExpr::Declared { decl, .. },
                ..
            } => declared.push(decl.id()),
            Item::Module { contents, .. } => declared_by_module(contents, declared),
            Item::Type { .. } | Item::External { .. } => {}
        }
    }
}

/// The types that are used in the declarations and in the functions of a module. The parameters in the
/// calls to `ty` don't count, because the declaration is the same for all of them.
fn types_of_module<'a>(
    module: &'a Module,
    types: &'a HashMap<TypeId, PlacedType>,
) -> Vec<&'a TypeExpr> {
    module
        .items
        .iter()
        .flat_map(|item| match item {
            Item::Type {
                ty: TypeExpr::Declared { decl, .. },
                ..
            } => types_of_body(&types[&decl.id()].decl.body),
            Item::Type { .. } => Vec::new(),
            Item::External { signature, .. } => types_of_signature(signature),
            Item::Module { contents, .. } => types_of_module(contents, types),
        })
        .collect()
}

fn types_of_signature(signature: &Signature) -> Vec<&TypeExpr> {
    signature
        .params
        .iter()
        .chain([&signature.result])
        .map(|SignatureType { ty, .. }| ty)
        .collect()
}

fn types_of_body(body: &TypeBody) -> Vec<&TypeExpr> {
    match body {
        TypeBody::Alias(ty) => vec![ty],
        TypeBody::Record { fields, .. } => fields.iter().map(|field| &field.ty).collect(),
        TypeBody::Variant(constructors) => constructors
            .iter()
            .flat_map(|constructor| match &constructor.args {
                ConstructorArgs::Tuple(types) => types.iter().collect::<Vec<_>>(),
                ConstructorArgs::Record(fields) => fields.iter().map(|field| &field.ty).collect(),
                _ => Vec::new(),
            })
            .collect(),
        TypeBody::PolymorphicVariant(tags) => {
            tags.iter().filter_map(|tag| tag.arg.as_ref()).collect()
        }
        _ => Vec::new(),
    }
}

fn used_by_type(ty: &TypeExpr) -> Vec<TypeDeclRef> {
    let mut used = Vec::new();
    visit_type(ty, &mut |ty| {
        if let TypeExpr::Declared { decl, .. } = ty {
            used.push(*decl);
        }
        true
    });
    used
}

/// Calls `visit` with a type and with the ones inside of it, unless it returns `false`.
fn visit_type<'a>(ty: &'a TypeExpr, visit: &mut impl FnMut(&'a TypeExpr) -> bool) {
    if !visit(ty) {
        return;
    }
    match ty {
        TypeExpr::Named { args: types, .. }
        | TypeExpr::Declared { args: types, .. }
        | TypeExpr::Tuple(types) => types.iter().for_each(|ty| visit_type(ty, visit)),
        TypeExpr::UniformArray(ty) => visit_type(ty, visit),
        TypeExpr::Function { params, result, .. } => {
            params.iter().for_each(|param| visit_type(param, visit));
            visit_type(result, visit);
        }
        _ => {}
    }
}
