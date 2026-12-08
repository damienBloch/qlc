//! The resolver is the third stage. It checks the names of the AST and returns the resolved AST.
//!
//! It checks that function names are unique, that there is a `main` function,
//! and that each variable is defined before it is used.
//! A `let` can reuse the name of a variable: it defines a new variable,
//! and the name refers to the new variable after this `let`.
//!
//! Places have their own names, separate from functions and variables.
//! In a function header, `[@c]` declares generic parameters and `@(a, b)` declares
//! the places the function runs on. Each name is declared only once in a header.
//! A place the function runs on can have a place type: `@(a: Thread)`.
//! A place with no place type has any place type.
//! The place types are `Host` and `Thread`. They are built-in names, not keywords:
//! the resolver finds them, and any other place type name is an error.
//! A header with no `@(...)` gives one place named `host`, of place type `Host`.
//! `host` is not a reserved name: `fn f@(host)()` declares an ordinary place, with no place type.
//! The `main` function has no generic parameters and is located on one place of type `Host`.
//! So `fn main()` and `fn main@(h: Host)()` are both valid.
//! In `thread(f@a)`, `f` is a function of the program and `a` is a place `f` runs on,
//! so the place name is resolved in the header of `f`, not in the enclosing function.
//!
//! In a block such as `@(a, b) { ... }`, each place name is resolved in the header
//! of the enclosing function, in the same way: it must be a place the function runs on.
//! A block cannot list a place twice.
//! A variable defined in a block is visible only until the end of this block.
//! A variable defined before a block is visible inside it.
//! After a block, each name refers to the same variable as before the block.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast;
use crate::resolved_ast::{
    self, FunctionId, Header, LocatedPlace, LocatedPlaceId, PlaceSet, PlaceType, VariableId,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    MissingMain,
    DuplicateFunction(String),
    UnknownVariable(String),
    UnknownFunction(String),
    /// The function named `function` does not run on the place named `place`.
    FunctionDoesNotRunOnPlace {
        function: String,
        place: String,
    },
    /// A function header declares a place with this name more than once.
    DuplicatePlaceParameter(String),
    /// In `thread(f@x)`, the header of `f` does not declare a place named `x`.
    /// In a block `@x { ... }`, the header of the enclosing function does not declare a place named `x`.
    UnknownPlace(String),
    /// A function header gives a place a place type that does not exist.
    UnknownPlaceType(String),
    /// The `main` function has generic parameters,
    /// or it is not located on exactly one place of type `Host`.
    InvalidMainHeader,
    /// A block lists the place with this name more than once.
    DuplicatePlaceInBlock(String),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::MissingMain => write!(f, "no `main` function found"),
            ResolveError::DuplicateFunction(name) => {
                write!(f, "function `{name}` is defined more than once")
            }
            ResolveError::UnknownVariable(name) => write!(f, "unknown variable `{name}`"),
            ResolveError::UnknownFunction(name) => write!(f, "unknown function `{name}`"),
            ResolveError::FunctionDoesNotRunOnPlace { function, place } => {
                write!(f, "function `{function}` does not run on place `@{place}`")
            }
            ResolveError::DuplicatePlaceParameter(name) => {
                write!(f, "place parameter `@{name}` is declared more than once")
            }
            ResolveError::UnknownPlace(name) => write!(f, "unknown place `@{name}`"),
            ResolveError::UnknownPlaceType(name) => write!(f, "unknown place type `{name}`"),
            ResolveError::InvalidMainHeader => write!(
                f,
                "the `main` function must have no generic parameters \
                 and be located on one place of type `Host`"
            ),
            ResolveError::DuplicatePlaceInBlock(name) => {
                write!(f, "place `@{name}` is listed more than once in a block")
            }
        }
    }
}

/// Checks the names of `program` and returns its resolved AST.
pub fn resolve(program: ast::Program) -> Result<resolved_ast::Program, ResolveError> {
    check_no_duplicate_functions(&program)?;
    let main = program
        .functions
        .iter()
        .position(|function| function.name == "main")
        .ok_or(ResolveError::MissingMain)?;
    // The header of every function is resolved first,
    // so that a body can refer to the part of any function on any of its places.
    let headers = program
        .functions
        .iter()
        .map(resolve_header)
        .collect::<Result<Vec<_>, _>>()?;
    check_main_header(&headers[main])?;
    let functions = Functions::new(headers);
    let resolved = program
        .functions
        .into_iter()
        .enumerate()
        .map(|(index, function)| resolve_function(function, &functions, FunctionId(index)))
        .collect::<Result<_, _>>()?;
    Ok(resolved_ast::Program::new(resolved, FunctionId(main)))
}

fn check_no_duplicate_functions(program: &ast::Program) -> Result<(), ResolveError> {
    let mut names = HashSet::new();
    for function in &program.functions {
        if !names.insert(function.name.as_str()) {
            return Err(ResolveError::DuplicateFunction(function.name.clone()));
        }
    }
    Ok(())
}

/// Resolves the header of `function`.
fn resolve_header(function: &ast::Function) -> Result<Header, ResolveError> {
    let located_on = match &function.located_on {
        Some(places) => places
            .iter()
            .map(resolve_located_place)
            .collect::<Result<_, _>>()?,
        None => vec![LocatedPlace::host()],
    };
    let located_names = located_on.iter().map(|place| &place.name);
    check_no_duplicate_place_parameters(function.generic_params.iter().chain(located_names))?;
    Ok(Header::new(
        function.name.clone(),
        function.generic_params.clone(),
        located_on,
    ))
}

/// Checks that `header`, the header of `main`, has no generic parameters
/// and is located on exactly one place of type `Host`.
fn check_main_header(header: &Header) -> Result<(), ResolveError> {
    let is_on_host_only = matches!(
        header.located_on(),
        [only] if only.place_type == Some(PlaceType::Host)
    );
    if !header.generic_params().is_empty() || !is_on_host_only {
        return Err(ResolveError::InvalidMainHeader);
    }
    Ok(())
}

/// Resolves the body of `function`, whose id is `id`.
/// `functions` contains the header of every function of the program.
fn resolve_function(
    function: ast::Function,
    functions: &Functions,
    id: FunctionId,
) -> Result<resolved_ast::Function, ResolveError> {
    let header = functions.header(id);
    let mut variables = Variables::default();
    let body = resolve_statements(function.body, header, &mut variables, functions)?;
    Ok(resolved_ast::Function::new(
        header.clone(),
        body,
        variables.names,
    ))
}

/// Resolves a place that a function is located on, as written in its header.
fn resolve_located_place(place: &ast::LocatedPlace) -> Result<LocatedPlace, ResolveError> {
    let place_type = match &place.place_type {
        Some(name) => Some(resolve_place_type(name)?),
        None => None,
    };
    Ok(LocatedPlace {
        name: place.name.clone(),
        place_type,
    })
}

/// Resolves the place type named `name`.
/// The place types are built in: `Host` and `Thread`. Any other name is an error.
fn resolve_place_type(name: &str) -> Result<PlaceType, ResolveError> {
    match name {
        "Host" => Ok(PlaceType::Host),
        "Thread" => Ok(PlaceType::Thread),
        _ => Err(ResolveError::UnknownPlaceType(name.to_string())),
    }
}

/// Checks that no name of `names` is declared twice.
fn check_no_duplicate_place_parameters<'a>(
    names: impl Iterator<Item = &'a String>,
) -> Result<(), ResolveError> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name.as_str()) {
            return Err(ResolveError::DuplicatePlaceParameter(name.clone()));
        }
    }
    Ok(())
}

/// Resolves `statements`, which are in the function whose header is `header`.
/// `variables` contains the variables visible before them.
/// `functions` contains the header of every function of the program.
fn resolve_statements(
    statements: Vec<ast::Statement>,
    header: &Header,
    variables: &mut Variables,
    functions: &Functions,
) -> Result<Vec<resolved_ast::Statement>, ResolveError> {
    statements
        .into_iter()
        .map(|statement| resolve_statement(statement, header, variables, functions))
        .collect()
}

/// Resolves `statement`, which is in the function whose header is `header`.
/// `variables` contains the variables visible before it.
/// `functions` contains the header of every function of the program.
fn resolve_statement(
    statement: ast::Statement,
    header: &Header,
    variables: &mut Variables,
    functions: &Functions,
) -> Result<resolved_ast::Statement, ResolveError> {
    match statement {
        ast::Statement::Print(value) => Ok(resolved_ast::Statement::Print(resolve_expression(
            value, variables, functions,
        )?)),
        ast::Statement::Delete(value) => Ok(resolved_ast::Statement::Delete(resolve_expression(
            value, variables, functions,
        )?)),
        ast::Statement::Join(value) => Ok(resolved_ast::Statement::Join(resolve_expression(
            value, variables, functions,
        )?)),
        ast::Statement::Let { name, value } => {
            // The value is resolved before the variable is defined,
            // so in `let x = x;` the value refers to the previous `x`.
            let value = resolve_expression(value, variables, functions)?;
            let variable = variables.define(name);
            Ok(resolved_ast::Statement::Let { variable, value })
        }
        ast::Statement::Narrow { places, body } => {
            let places = resolve_block_places(&places, header)?;
            // The names defined in the block are visible only until the end of the block.
            let names_before_block = variables.by_name.clone();
            let body = resolve_statements(body, header, variables, functions)?;
            variables.by_name = names_before_block;
            Ok(resolved_ast::Statement::Narrow { places, body })
        }
    }
}

/// Resolves the places named `names` of a block, in the function whose header is `header`.
fn resolve_block_places(names: &[String], header: &Header) -> Result<PlaceSet, ResolveError> {
    let mut places = Vec::new();
    for name in names {
        let place = lookup_located_place(header, name)?;
        if places.contains(&place) {
            return Err(ResolveError::DuplicatePlaceInBlock(name.clone()));
        }
        places.push(place);
    }
    Ok(PlaceSet::new(places).expect(
        "the parser should ensure that a block has at least one place, \
         and the places listed twice are rejected above",
    ))
}

/// Resolves the place named `place_name` in `header`. It must be a place the function is located on.
fn lookup_located_place(header: &Header, place_name: &str) -> Result<LocatedPlaceId, ResolveError> {
    if let Some(index) = header
        .located_on()
        .iter()
        .position(|place| place.name == place_name)
    {
        Ok(LocatedPlaceId(index))
    } else if header
        .generic_params()
        .iter()
        .any(|name| name == place_name)
    {
        Err(ResolveError::FunctionDoesNotRunOnPlace {
            function: header.name().to_string(),
            place: place_name.to_string(),
        })
    } else {
        Err(ResolveError::UnknownPlace(place_name.to_string()))
    }
}

/// Resolves `expression`. `variables` contains the variables defined before it in its function.
/// `functions` contains the header of every function of the program.
fn resolve_expression(
    expression: ast::Expression,
    variables: &Variables,
    functions: &Functions,
) -> Result<resolved_ast::Expression, ResolveError> {
    match expression {
        ast::Expression::Integer(value) => Ok(resolved_ast::Expression::Integer(value)),
        ast::Expression::NewSimDevice => Ok(resolved_ast::Expression::NewSimDevice),
        ast::Expression::Variable(name) => match variables.lookup(&name) {
            Some(variable) => Ok(resolved_ast::Expression::Variable(variable)),
            None => Err(ResolveError::UnknownVariable(name)),
        },
        ast::Expression::NewThread { function, place } => {
            let (function, place) = functions.lookup_part(&function, &place)?;
            Ok(resolved_ast::Expression::NewThread { function, place })
        }
    }
}

/// The header of every function of the program, by name and by id.
struct Functions {
    ids_by_name: HashMap<String, FunctionId>,
    /// The header of each function, indexed by its [`FunctionId`].
    headers: Vec<Header>,
}

impl Functions {
    /// Creates the functions whose headers are `headers`, indexed by their [`FunctionId`].
    fn new(headers: Vec<Header>) -> Self {
        let ids_by_name = headers
            .iter()
            .enumerate()
            .map(|(index, header)| (header.name().to_string(), FunctionId(index)))
            .collect();
        Functions {
            ids_by_name,
            headers,
        }
    }

    /// The header of the function `id`.
    fn header(&self, id: FunctionId) -> &Header {
        self.headers
            .get(id.0)
            .expect("a function id should refer to a function of the program")
    }

    /// Resolves the part of the function named `function_name` on the place named `place_name`.
    /// The place name is looked up in the header of this function.
    fn lookup_part(
        &self,
        function_name: &str,
        place_name: &str,
    ) -> Result<(FunctionId, LocatedPlaceId), ResolveError> {
        let id = *self
            .ids_by_name
            .get(function_name)
            .ok_or_else(|| ResolveError::UnknownFunction(function_name.to_string()))?;
        let place = lookup_located_place(self.header(id), place_name)?;
        Ok((id, place))
    }
}

/// The variables defined so far in a function.
#[derive(Default)]
struct Variables {
    /// The variable that each visible name refers to.
    by_name: HashMap<String, VariableId>,
    /// The name of each variable defined so far, indexed by its id.
    names: Vec<String>,
}

impl Variables {
    /// Defines a new variable named `name` and returns its id.
    /// After this, `name` refers to the new variable.
    fn define(&mut self, name: String) -> VariableId {
        let variable = VariableId(self.names.len());
        self.names.push(name.clone());
        self.by_name.insert(name, variable);
        variable
    }

    /// Returns the variable that `name` refers to, or `None` if no variable has this name.
    fn lookup(&self, name: &str) -> Option<VariableId> {
        self.by_name.get(name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program with empty functions named `function_names`.
    fn program(function_names: &[&str]) -> ast::Program {
        ast::Program {
            functions: function_names
                .iter()
                .map(|name| ast_function(name, vec![]))
                .collect(),
        }
    }

    /// A program with only a `main` function, whose body is `body`.
    fn main_with_body(body: Vec<ast::Statement>) -> ast::Program {
        ast::Program {
            functions: vec![ast_function("main", body)],
        }
    }

    /// An AST function named `name` with the body `body`, whose header does not give places.
    fn ast_function(name: &str, body: Vec<ast::Statement>) -> ast::Function {
        ast::Function {
            name: name.to_string(),
            generic_params: vec![],
            located_on: None,
            body,
        }
    }

    /// An empty AST function named `name`, with the generic parameters `generic_params`
    /// and the places `located_on`, as written in its header.
    /// Each located place is written as in [`ast_place`], such as `"a"` or `"a: Thread"`.
    fn ast_function_with_places(
        name: &str,
        generic_params: &[&str],
        located_on: Option<&[&str]>,
    ) -> ast::Function {
        ast::Function {
            name: name.to_string(),
            generic_params: generic_params.iter().map(|name| name.to_string()).collect(),
            located_on: located_on
                .map(|places| places.iter().map(|place| ast_place(place)).collect()),
            body: vec![],
        }
    }

    /// An AST located place, written as in a header: `"a"` has no place type,
    /// and `"a: Thread"` has the place type `Thread`.
    fn ast_place(written: &str) -> ast::LocatedPlace {
        match written.split_once(": ") {
            Some((name, place_type)) => ast::LocatedPlace {
                name: name.to_string(),
                place_type: Some(place_type.to_string()),
            },
            None => ast::LocatedPlace {
                name: written.to_string(),
                place_type: None,
            },
        }
    }

    /// Resolves a program with an empty `main` and the function `function`.
    fn resolve_with(function: ast::Function) -> Result<resolved_ast::Program, ResolveError> {
        resolve(ast::Program {
            functions: vec![ast_function("main", vec![]), function],
        })
    }

    /// Resolves a program with an empty `main` and the function `f`, as in [`ast_function_with_places`].
    /// Returns the places `f` is located on.
    fn places_of_f(
        generic_params: &[&str],
        located_on: Option<&[&str]>,
    ) -> Result<Vec<LocatedPlace>, ResolveError> {
        let function = ast_function_with_places("f", generic_params, located_on);
        Ok(resolve_with(function)?.functions()[1]
            .header()
            .located_on()
            .to_vec())
    }

    /// Resolves a program whose only function is `main`,
    /// with the generic parameters `generic_params` and the places `located_on`,
    /// as in [`ast_function_with_places`]. Returns the id of `main`.
    fn main_with_places(
        generic_params: &[&str],
        located_on: Option<&[&str]>,
    ) -> Result<FunctionId, ResolveError> {
        let main = ast_function_with_places("main", generic_params, located_on);
        main_id(ast::Program {
            functions: vec![main],
        })
    }

    /// A located place named `name`, with no place type.
    fn place(name: &str) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            place_type: None,
        }
    }

    /// A located place named `name`, of place type `place_type`.
    fn typed_place(name: &str, place_type: PlaceType) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            place_type: Some(place_type),
        }
    }

    /// Resolves `program` and returns the id of its `main` function.
    fn main_id(program: ast::Program) -> Result<FunctionId, ResolveError> {
        Ok(resolve(program)?.main())
    }

    /// Checks that a `main` function with the body `body` resolves to the body `expected`.
    fn assert_main_body_resolves_to(
        body: Vec<ast::Statement>,
        expected: Vec<resolved_ast::Statement>,
    ) {
        let program = resolve(main_with_body(body)).expect("the program should be valid");
        assert_eq!(program.function(program.main()).body(), expected);
    }

    /// Returns the error found when resolving a `main` function with the body `body`.
    fn main_body_error(body: Vec<ast::Statement>) -> ResolveError {
        resolve(main_with_body(body))
            .err()
            .expect("the program should be invalid")
    }

    /// An AST statement that defines the variable `name` with the value `value`.
    fn ast_let(name: &str, value: ast::Expression) -> ast::Statement {
        ast::Statement::Let {
            name: name.to_string(),
            value,
        }
    }

    /// An AST statement that prints the variable `name`.
    fn ast_print_variable(name: &str) -> ast::Statement {
        ast::Statement::Print(ast::Expression::Variable(name.to_string()))
    }

    /// A resolved statement that sets `variable` to the integer `value`.
    fn resolved_let_integer(variable: usize, value: i64) -> resolved_ast::Statement {
        resolved_ast::Statement::Let {
            variable: VariableId(variable),
            value: resolved_ast::Expression::Integer(value),
        }
    }

    /// A resolved statement that prints `variable`.
    fn resolved_print_variable(variable: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Print(resolved_ast::Expression::Variable(VariableId(variable)))
    }

    /// A program with a `main` function with the body `body`,
    /// and a function `fn work@(a)`.
    fn program_with_work(body: Vec<ast::Statement>) -> ast::Program {
        ast::Program {
            functions: vec![
                ast_function("main", body),
                ast_function_with_places("work", &[], Some(&["a"])),
            ],
        }
    }

    /// Resolves a program with the function `work` and a `main` function
    /// whose body is `let t = thread(work@place);`.
    /// Returns the place of the thread.
    fn thread_place(work: ast::Function, place: &str) -> Result<LocatedPlaceId, ResolveError> {
        let main = ast_function("main", vec![ast_let("t", ast_thread("work", place))]);
        let program = resolve(ast::Program {
            functions: vec![main, work],
        })?;
        match program.function(program.main()).body() {
            [
                resolved_ast::Statement::Let {
                    value: resolved_ast::Expression::NewThread { place, .. },
                    ..
                },
            ] => Ok(*place),
            body => panic!("the body of `main` should be one `let` of a thread, found {body:?}"),
        }
    }

    /// An AST expression that creates a thread for the part of `function` on `place`.
    fn ast_thread(function: &str, place: &str) -> ast::Expression {
        ast::Expression::NewThread {
            function: function.to_string(),
            place: place.to_string(),
        }
    }

    /// Returns the error found when resolving a program as in [`program_with_work`].
    fn work_body_error(body: Vec<ast::Statement>) -> ResolveError {
        resolve(program_with_work(body))
            .err()
            .expect("the program should be invalid")
    }

    /// Resolves a program with an empty `main` and the function `fn work[@c]@(a, b)()`
    /// with the body `body`. Returns the resolved `work`.
    fn resolve_work(body: Vec<ast::Statement>) -> Result<resolved_ast::Function, ResolveError> {
        let mut work = ast_function_with_places("work", &["c"], Some(&["a", "b"]));
        work.body = body;
        let (mut functions, _) = resolve_with(work)?.into_parts();
        Ok(functions.remove(1))
    }

    /// Like [`resolve_work`], for a valid program. Returns the body of `work`.
    fn resolved_work_body(body: Vec<ast::Statement>) -> Vec<resolved_ast::Statement> {
        let (_, body, _) = resolve_work(body)
            .expect("the program should be valid")
            .into_parts();
        body
    }

    /// Like [`resolve_work`], for an invalid program. Returns the error.
    fn error_in_work(body: Vec<ast::Statement>) -> ResolveError {
        resolve_work(body)
            .err()
            .expect("the program should be invalid")
    }

    /// An AST block on the places named `places`, with the body `body`.
    fn ast_narrow(places: &[&str], body: Vec<ast::Statement>) -> ast::Statement {
        ast::Statement::Narrow {
            places: places.iter().map(|name| name.to_string()).collect(),
            body,
        }
    }

    /// A resolved block on the places `places`, given by their ids, with the body `body`.
    fn resolved_narrow(
        places: &[usize],
        body: Vec<resolved_ast::Statement>,
    ) -> resolved_ast::Statement {
        resolved_ast::Statement::Narrow {
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
            body,
        }
    }

    #[test]
    fn places_of_a_block_are_resolved_to_ids() {
        assert_eq!(
            resolved_work_body(vec![ast_narrow(&["b", "a"], vec![])]),
            [resolved_narrow(&[1, 0], vec![])]
        );
    }

    #[test]
    fn block_on_an_unknown_place_is_an_error() {
        assert_eq!(
            error_in_work(vec![ast_narrow(&["z"], vec![])]),
            ResolveError::UnknownPlace("z".to_string())
        );
    }

    #[test]
    fn block_on_a_generic_param_is_an_error() {
        assert_eq!(
            error_in_work(vec![ast_narrow(&["c"], vec![])]),
            ResolveError::FunctionDoesNotRunOnPlace {
                function: "work".to_string(),
                place: "c".to_string(),
            }
        );
    }

    #[test]
    fn block_with_a_place_twice_is_an_error() {
        assert_eq!(
            error_in_work(vec![ast_narrow(&["a", "b", "a"], vec![])]),
            ResolveError::DuplicatePlaceInBlock("a".to_string())
        );
    }

    #[test]
    fn variable_of_a_block_used_after_the_block_is_an_error() {
        assert_eq!(
            error_in_work(vec![
                ast_narrow(&["a"], vec![ast_let("x", ast::Expression::Integer(1))]),
                ast_print_variable("x"),
            ]),
            ResolveError::UnknownVariable("x".to_string())
        );
    }

    #[test]
    fn variable_defined_before_a_block_is_visible_in_the_block() {
        assert_eq!(
            resolved_work_body(vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_narrow(&["a"], vec![ast_print_variable("x")]),
            ]),
            [
                resolved_let_integer(0, 1),
                resolved_narrow(&[0], vec![resolved_print_variable(0)]),
            ]
        );
    }

    #[test]
    fn variable_shadowed_in_a_block_is_visible_again_after_the_block() {
        assert_eq!(
            resolved_work_body(vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_narrow(
                    &["a"],
                    vec![
                        ast_let("x", ast::Expression::Integer(2)),
                        ast_print_variable("x"),
                    ]
                ),
                ast_print_variable("x"),
            ]),
            [
                resolved_let_integer(0, 1),
                resolved_narrow(
                    &[0],
                    vec![resolved_let_integer(1, 2), resolved_print_variable(1)]
                ),
                resolved_print_variable(0),
            ]
        );
    }

    #[test]
    fn variable_names_contain_the_variables_of_blocks() {
        let work = resolve_work(vec![
            ast_let("x", ast::Expression::Integer(1)),
            ast_narrow(
                &["a", "b"],
                vec![
                    ast_let("y", ast::Expression::Integer(2)),
                    ast_narrow(&["a"], vec![ast_let("x", ast::Expression::Integer(3))]),
                ],
            ),
        ])
        .expect("the program should be valid");
        assert_eq!(work.variable_names(), ["x", "y", "x"]);
    }

    #[test]
    fn nested_blocks_are_resolved() {
        assert_eq!(
            resolved_work_body(vec![ast_narrow(
                &["a", "b"],
                vec![
                    ast_let("x", ast::Expression::Integer(1)),
                    ast_narrow(&["b"], vec![ast_print_variable("x")]),
                ],
            )]),
            [resolved_narrow(
                &[0, 1],
                vec![
                    resolved_let_integer(0, 1),
                    resolved_narrow(&[1], vec![resolved_print_variable(0)]),
                ],
            )]
        );
    }

    #[test]
    fn thread_refers_to_a_function_defined_later() {
        let body = vec![
            ast_let("t", ast_thread("work", "a")),
            ast::Statement::Join(ast::Expression::Variable("t".to_string())),
        ];
        let program = resolve(program_with_work(body)).expect("the program should be valid");
        assert_eq!(
            program.function(program.main()).body(),
            [
                resolved_ast::Statement::Let {
                    variable: VariableId(0),
                    value: resolved_ast::Expression::NewThread {
                        function: FunctionId(1),
                        place: LocatedPlaceId(0),
                    },
                },
                resolved_ast::Statement::Join(resolved_ast::Expression::Variable(VariableId(0))),
            ]
        );
    }

    #[test]
    fn thread_of_an_unknown_function_is_an_error() {
        assert_eq!(
            work_body_error(vec![ast_let("t", ast_thread("other", "a"))]),
            ResolveError::UnknownFunction("other".to_string())
        );
    }

    #[test]
    fn thread_on_an_unknown_place_is_an_error() {
        assert_eq!(
            work_body_error(vec![ast_let("t", ast_thread("work", "z"))]),
            ResolveError::UnknownPlace("z".to_string())
        );
    }

    #[test]
    fn thread_on_host_of_a_function_not_located_on_host_is_an_error() {
        assert_eq!(
            work_body_error(vec![ast_let("t", ast_thread("work", "host"))]),
            ResolveError::UnknownPlace("host".to_string())
        );
    }

    #[test]
    fn thread_on_a_place_the_function_does_not_run_on_is_an_error() {
        let work = ast_function_with_places("work", &["b"], Some(&["a"]));
        assert_eq!(
            thread_place(work, "b"),
            Err(ResolveError::FunctionDoesNotRunOnPlace {
                function: "work".to_string(),
                place: "b".to_string(),
            })
        );
    }

    #[test]
    fn thread_on_host_of_a_function_on_the_host_runs_on_the_host() {
        let work = ast_function_with_places("work", &[], None);
        assert_eq!(thread_place(work, "host"), Ok(LocatedPlaceId(0)));
    }

    #[test]
    fn thread_on_a_located_place_named_host_runs_on_this_place() {
        let work = ast_function_with_places("work", &[], Some(&["host"]));
        assert_eq!(thread_place(work, "host"), Ok(LocatedPlaceId(0)));
    }

    #[test]
    fn thread_on_the_second_located_place_runs_on_this_place() {
        let work = ast_function_with_places("work", &[], Some(&["a", "b"]));
        assert_eq!(thread_place(work, "b"), Ok(LocatedPlaceId(1)));
    }

    #[test]
    fn main_is_found() {
        assert_eq!(main_id(program(&["main"])), Ok(FunctionId(0)));
    }

    #[test]
    fn main_is_found_among_other_functions() {
        assert_eq!(
            main_id(program(&["helper", "main", "other"])),
            Ok(FunctionId(1))
        );
    }

    #[test]
    fn missing_main_is_an_error() {
        assert_eq!(
            resolve(program(&["helper"])).err(),
            Some(ResolveError::MissingMain)
        );
    }

    #[test]
    fn empty_program_has_no_main() {
        assert_eq!(resolve(program(&[])).err(), Some(ResolveError::MissingMain));
    }

    #[test]
    fn function_bodies_are_resolved() {
        let program = main_with_body(vec![ast::Statement::Print(ast::Expression::Integer(42))]);
        let program = resolve(program).expect("the program should be valid");
        assert_eq!(
            program.function(program.main()),
            &resolved_ast::Function::new(
                Header::on_host("main".to_string()),
                vec![resolved_ast::Statement::Print(
                    resolved_ast::Expression::Integer(42)
                )],
                vec![],
            )
        );
    }

    #[test]
    fn duplicate_function_is_an_error() {
        assert_eq!(
            resolve(program(&["main", "helper", "helper"])).err(),
            Some(ResolveError::DuplicateFunction("helper".to_string()))
        );
    }

    #[test]
    fn duplicate_main_is_an_error() {
        assert_eq!(
            resolve(program(&["main", "main"])).err(),
            Some(ResolveError::DuplicateFunction("main".to_string()))
        );
    }

    #[test]
    fn variable_refers_to_its_let() {
        assert_main_body_resolves_to(
            vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_print_variable("x"),
            ],
            vec![resolved_let_integer(0, 1), resolved_print_variable(0)],
        );
    }

    #[test]
    fn each_let_defines_a_new_variable() {
        assert_main_body_resolves_to(
            vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_let("y", ast::Expression::Integer(2)),
                ast_print_variable("x"),
                ast_print_variable("y"),
            ],
            vec![
                resolved_let_integer(0, 1),
                resolved_let_integer(1, 2),
                resolved_print_variable(0),
                resolved_print_variable(1),
            ],
        );
    }

    #[test]
    fn let_with_the_same_name_hides_the_previous_variable() {
        assert_main_body_resolves_to(
            vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_print_variable("x"),
                ast_let("x", ast::Expression::Integer(2)),
                ast_print_variable("x"),
            ],
            vec![
                resolved_let_integer(0, 1),
                resolved_print_variable(0),
                resolved_let_integer(1, 2),
                resolved_print_variable(1),
            ],
        );
    }

    #[test]
    fn value_of_a_let_refers_to_the_previous_variable_with_the_same_name() {
        assert_main_body_resolves_to(
            vec![
                ast_let("x", ast::Expression::Integer(1)),
                ast_let("x", ast::Expression::Variable("x".to_string())),
            ],
            vec![
                resolved_let_integer(0, 1),
                resolved_ast::Statement::Let {
                    variable: VariableId(1),
                    value: resolved_ast::Expression::Variable(VariableId(0)),
                },
            ],
        );
    }

    #[test]
    fn variable_count_counts_each_let() {
        let program = resolve(main_with_body(vec![
            ast_let("x", ast::Expression::Integer(1)),
            ast_let("x", ast::Expression::Integer(2)),
        ]))
        .expect("the program should be valid");
        assert_eq!(program.function(program.main()).variable_count(), 2);
    }

    #[test]
    fn unknown_variable_is_an_error() {
        assert_eq!(
            main_body_error(vec![ast_print_variable("x")]),
            ResolveError::UnknownVariable("x".to_string())
        );
    }

    #[test]
    fn variable_used_before_its_let_is_an_error() {
        assert_eq!(
            main_body_error(vec![
                ast_print_variable("x"),
                ast_let("x", ast::Expression::Integer(1)),
            ]),
            ResolveError::UnknownVariable("x".to_string())
        );
    }

    #[test]
    fn let_value_cannot_refer_to_its_own_variable() {
        assert_eq!(
            main_body_error(vec![ast_let(
                "x",
                ast::Expression::Variable("x".to_string())
            )]),
            ResolveError::UnknownVariable("x".to_string())
        );
    }

    #[test]
    fn variables_of_another_function_are_unknown() {
        let program = ast::Program {
            functions: vec![
                ast_function("helper", vec![ast_let("x", ast::Expression::Integer(1))]),
                ast_function("main", vec![ast_print_variable("x")]),
            ],
        };
        assert_eq!(
            resolve(program).err(),
            Some(ResolveError::UnknownVariable("x".to_string()))
        );
    }

    #[test]
    fn variable_in_delete_is_resolved() {
        assert_main_body_resolves_to(
            vec![
                ast_let("d", ast::Expression::NewSimDevice),
                ast::Statement::Delete(ast::Expression::Variable("d".to_string())),
            ],
            vec![
                resolved_ast::Statement::Let {
                    variable: VariableId(0),
                    value: resolved_ast::Expression::NewSimDevice,
                },
                resolved_ast::Statement::Delete(resolved_ast::Expression::Variable(VariableId(0))),
            ],
        );
    }

    #[test]
    fn variable_names_are_kept_for_each_let() {
        let program = resolve(main_with_body(vec![
            ast_let("x", ast::Expression::Integer(1)),
            ast_let("y", ast::Expression::Integer(2)),
            ast_let("x", ast::Expression::Integer(3)),
        ]))
        .expect("the program should be valid");
        assert_eq!(
            program.function(program.main()).variable_names(),
            ["x", "y", "x"]
        );
    }

    #[test]
    fn function_without_located_on_runs_on_host() {
        assert_eq!(places_of_f(&[], None), Ok(vec![LocatedPlace::host()]));
    }

    #[test]
    fn function_runs_on_the_places_it_is_located_on() {
        assert_eq!(
            places_of_f(&[], Some(&["a", "b"])),
            Ok(vec![place("a"), place("b")])
        );
    }

    #[test]
    fn generic_params_and_located_places_are_separate_lists() {
        let function = ast_function_with_places("f", &["c"], Some(&["a", "b"]));
        let program = resolve_with(function).expect("the program should be valid");
        let header = program.functions()[1].header();
        assert_eq!(header.generic_params(), ["c"]);
        assert_eq!(header.located_on(), [place("a"), place("b")]);
    }

    #[test]
    fn function_with_generic_params_and_without_located_on_runs_on_host() {
        assert_eq!(places_of_f(&["a"], None), Ok(vec![LocatedPlace::host()]));
    }

    #[test]
    fn located_on_a_place_named_host_is_an_ordinary_place() {
        assert_eq!(places_of_f(&[], Some(&["host"])), Ok(vec![place("host")]));
    }

    #[test]
    fn generic_param_named_host_is_an_ordinary_generic_param() {
        assert_eq!(places_of_f(&["host"], Some(&["a"])), Ok(vec![place("a")]));
    }

    #[test]
    fn generic_param_named_host_without_located_on_is_an_error() {
        assert_eq!(
            places_of_f(&["host"], None),
            Err(ResolveError::DuplicatePlaceParameter("host".to_string()))
        );
    }

    #[test]
    fn place_twice_in_generic_params_is_an_error() {
        assert_eq!(
            places_of_f(&["a", "a"], None),
            Err(ResolveError::DuplicatePlaceParameter("a".to_string()))
        );
    }

    #[test]
    fn place_located_on_twice_is_an_error() {
        assert_eq!(
            places_of_f(&[], Some(&["a", "a"])),
            Err(ResolveError::DuplicatePlaceParameter("a".to_string()))
        );
    }

    #[test]
    fn place_in_generic_params_and_located_on_is_an_error() {
        assert_eq!(
            places_of_f(&["a"], Some(&["a"])),
            Err(ResolveError::DuplicatePlaceParameter("a".to_string()))
        );
    }

    #[test]
    fn place_type_of_each_located_place_is_resolved() {
        assert_eq!(
            places_of_f(&[], Some(&["a: Thread", "b"])),
            Ok(vec![typed_place("a", PlaceType::Thread), place("b")])
        );
    }

    #[test]
    fn located_on_host_of_place_type_host_is_the_same_as_no_located_on() {
        assert_eq!(
            places_of_f(&[], Some(&["host: Host"])),
            Ok(vec![LocatedPlace::host()])
        );
    }

    #[test]
    fn unknown_place_type_is_an_error() {
        assert_eq!(
            places_of_f(&[], Some(&["a: Laser"])),
            Err(ResolveError::UnknownPlaceType("Laser".to_string()))
        );
    }

    #[test]
    fn main_located_on_host_of_place_type_host_is_accepted() {
        assert_eq!(
            main_with_places(&[], Some(&["host: Host"])),
            Ok(FunctionId(0))
        );
    }

    #[test]
    fn main_located_on_another_place_of_place_type_host_is_accepted() {
        assert_eq!(main_with_places(&[], Some(&["h: Host"])), Ok(FunctionId(0)));
    }

    #[test]
    fn main_with_generic_params_is_an_error() {
        assert_eq!(
            main_with_places(&["a"], None),
            Err(ResolveError::InvalidMainHeader)
        );
    }

    #[test]
    fn main_located_on_a_place_without_place_type_is_an_error() {
        assert_eq!(
            main_with_places(&[], Some(&["a"])),
            Err(ResolveError::InvalidMainHeader)
        );
    }

    #[test]
    fn main_located_on_a_place_named_host_without_place_type_is_an_error() {
        assert_eq!(
            main_with_places(&[], Some(&["host"])),
            Err(ResolveError::InvalidMainHeader)
        );
    }

    #[test]
    fn main_located_on_a_place_of_place_type_thread_is_an_error() {
        assert_eq!(
            main_with_places(&[], Some(&["a: Thread"])),
            Err(ResolveError::InvalidMainHeader)
        );
    }

    #[test]
    fn main_located_on_two_places_of_place_type_host_is_an_error() {
        assert_eq!(
            main_with_places(&[], Some(&["a: Host", "b: Host"])),
            Err(ResolveError::InvalidMainHeader)
        );
    }
}
