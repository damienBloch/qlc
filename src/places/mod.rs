//! The place checker is the sixth stage. It checks where the values of the typed AST are known
//! and produces the placed IR.
//!
//! The context of a statement is the set of places that run it.
//! The context of the body of a function is the places the function is located on.
//! Inside a block, the context is the places of the block.
//! Each place of a block must be in the context around the block.
//! In the placed IR, a statement has the places of its context.
//! A block gives no statement of its own: its statements get the places of the block.
//!
//! A value is known by every place of the context where it is created.
//! A value of kind `Resource` cannot be copied, so it cannot be known by several places.
//! So a value of kind `Resource` can only be used in a context of one place.
//!
//! A thread runs the part of a function on one place.
//! Only a function located on one place, of place type `Host`, can create a thread.
//! `thread(f@a)` gives a thread to the place `a`, so the place type of `a` must be `Thread`.
//! These two rules depend on the header of the function, not on the context.

use std::fmt;

use crate::placed_ir;
use crate::typed_ast::{
    Expression, ExpressionKind, Function, LocatedPlaceId, PlaceType, Program, Statement,
};
use crate::types::{Kind, Type};

mod place_set;

pub use place_set::{PlaceSet, PlaceSetError};

/// An error in where the values of a program are known.
#[derive(Debug, PartialEq, Eq)]
pub enum PlaceError {
    /// The function named `function` uses a value of type `value_type`, whose kind is `Resource`,
    /// in a context of several places.
    ResourceOnSeveralPlaces { function: String, value_type: Type },
    /// In the function named `function`, a block is on the place named `place`,
    /// which is not in the context around the block.
    /// If several places of the block are outside the context,
    /// `place` is the one that the header of the function declares first.
    PlaceOutsideContext { function: String, place: String },
    /// The function named `function` creates a thread,
    /// but it is not located on exactly one place of type `Host`.
    ThreadOutsideHost { function: String },
    /// A thread would run the part of the function named `function` on its place named `place`,
    /// but the place type of this place is not `Thread`.
    ThreadPlaceNotThread { function: String, place: String },
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaceError::ResourceOnSeveralPlaces {
                function,
                value_type,
            } => write!(
                f,
                "function `{function}` runs on several places, \
                 so it cannot use a value of type `{value_type}`, which cannot be copied"
            ),
            PlaceError::ThreadOutsideHost { function } => write!(
                f,
                "function `{function}` does not run on the host, so it cannot create a thread"
            ),
            PlaceError::ThreadPlaceNotThread { function, place } => write!(
                f,
                "a thread cannot run the part of function `{function}` on place `@{place}`, \
                 because the place type of `@{place}` is not `Thread`"
            ),
            PlaceError::PlaceOutsideContext { function, place } => write!(
                f,
                "in function `{function}`, a block is on place `@{place}`, \
                 which is not a place of the code around it"
            ),
        }
    }
}

/// Checks where the values of `program` are known and returns the placed IR of `program`.
pub fn place_program(program: &Program) -> Result<placed_ir::Program, PlaceError> {
    let functions = program
        .functions()
        .iter()
        .map(|function| place_function(function, program))
        .collect::<Result<_, _>>()?;
    Ok(placed_ir::Program::new(functions, program.main()))
}

fn place_function(
    function: &Function,
    program: &Program,
) -> Result<placed_ir::Function, PlaceError> {
    let located_on = PlaceSet::new((0..function.header().located_on().len()).map(LocatedPlaceId))
        .expect("`Header::new` checks that a function is located on at least one place");
    let mut body = Vec::new();
    place_statements(function.body(), &located_on, function, program, &mut body)?;
    let variables = function
        .variables()
        .iter()
        .map(|variable| placed_ir::Variable {
            name: variable.name.clone(),
            variable_type: variable.variable_type,
        })
        .collect();
    Ok(placed_ir::Function::new(
        function.header().clone(),
        body,
        variables,
    ))
}

/// Checks `statements`, which are in the body of `function`,
/// and appends their placed IR to `placed_body`.
/// `context` is the set of places that run `statements`.
fn place_statements(
    statements: &[Statement],
    context: &PlaceSet,
    function: &Function,
    program: &Program,
    placed_body: &mut Vec<placed_ir::Statement>,
) -> Result<(), PlaceError> {
    for statement in statements {
        let kind = match statement {
            Statement::Print(value) => placed_ir::StatementKind::Print(place_expression(
                value, context, function, program,
            )?),
            Statement::Delete(value) => placed_ir::StatementKind::Delete(place_expression(
                value, context, function, program,
            )?),
            Statement::Join(value) => {
                placed_ir::StatementKind::Join(place_expression(value, context, function, program)?)
            }
            Statement::Let { variable, value } => placed_ir::StatementKind::Let {
                variable: *variable,
                value: place_expression(value, context, function, program)?,
            },
            Statement::Narrow { places, body } => {
                check_block_places(places, context, function)?;
                place_statements(body, places, function, program, placed_body)?;
                continue;
            }
        };
        placed_body.push(placed_ir::Statement {
            places: context.clone(),
            kind,
        });
    }
    Ok(())
}

/// Checks `expression`, which is in the body of `function`, and returns its placed IR.
/// `context` is the set of places that run `expression`.
fn place_expression(
    expression: &Expression,
    context: &PlaceSet,
    function: &Function,
    program: &Program,
) -> Result<placed_ir::Expression, PlaceError> {
    check_thread(expression, function, program)?;
    check_resource(expression, context, function)?;
    Ok(match expression.kind() {
        ExpressionKind::Integer(value) => placed_ir::Expression::integer(*value),
        ExpressionKind::Variable(variable) => {
            placed_ir::Expression::variable(*variable, expression.expression_type())
        }
        ExpressionKind::NewSimDevice => placed_ir::Expression::new_sim_device(),
        ExpressionKind::NewThread { function, place } => {
            let function = placed_ir::Expression::function(*function);
            let projection = placed_ir::Expression::projection(function, *place)
                .expect("a `Function` expression has the type `Function`");
            placed_ir::Expression::new_thread(projection)
                .expect("a `Projection` has the type `Function`")
        }
    })
}

/// Checks that each of `places`, the places of a block in the body of `function`,
/// is in `context`, the context around the block.
fn check_block_places(
    places: &PlaceSet,
    context: &PlaceSet,
    function: &Function,
) -> Result<(), PlaceError> {
    match places.iter().find(|&place| !context.contains(place)) {
        Some(outside) => Err(PlaceError::PlaceOutsideContext {
            function: function.header().name().to_string(),
            place: function.header().located_place(outside).name.clone(),
        }),
        None => Ok(()),
    }
}

/// Checks a thread created by `expression`, which is in the body of `function`.
fn check_thread(
    expression: &Expression,
    function: &Function,
    program: &Program,
) -> Result<(), PlaceError> {
    let ExpressionKind::NewThread {
        function: part,
        place,
    } = expression.kind()
    else {
        return Ok(());
    };
    let is_on_host_only = matches!(
        function.header().located_on(),
        [only] if only.place_type == Some(PlaceType::Host)
    );
    if !is_on_host_only {
        return Err(PlaceError::ThreadOutsideHost {
            function: function.header().name().to_string(),
        });
    }
    let part_header = program.function(*part).header();
    let part_place = part_header.located_place(*place);
    match part_place.place_type {
        Some(PlaceType::Thread) => Ok(()),
        None | Some(PlaceType::Host) => Err(PlaceError::ThreadPlaceNotThread {
            function: part_header.name().to_string(),
            place: part_place.name.clone(),
        }),
    }
}

/// Checks that `expression`, which is in the body of `function`,
/// is not a resource used in `context`, a context of several places.
fn check_resource(
    expression: &Expression,
    context: &PlaceSet,
    function: &Function,
) -> Result<(), PlaceError> {
    if context.len() == 1 {
        return Ok(());
    }
    let value_type = expression.expression_type();
    if value_type.kind() == Kind::Resource {
        return Err(PlaceError::ResourceOnSeveralPlaces {
            function: function.header().name().to_string(),
            value_type,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_ast::{
        FunctionId, Header, LocatedPlace, LocatedPlaceId, Variable, VariableId,
    };

    /// Checks a program with an empty `main` and a function `f` located on `located_on`,
    /// with the body `body` and the variables `variables`, given by their name and type.
    fn check_f(
        located_on: Vec<LocatedPlace>,
        body: Vec<Statement>,
        variables: &[(&str, Type)],
    ) -> Result<(), PlaceError> {
        place_program(&program_with_f(located_on, body, variables)).map(|_| ())
    }

    /// A program with an empty `main` and a function `f` located on `located_on`,
    /// with the body `body` and the variables `variables`, given by their name and type.
    fn program_with_f(
        located_on: Vec<LocatedPlace>,
        body: Vec<Statement>,
        variables: &[(&str, Type)],
    ) -> Program {
        let variables = variables
            .iter()
            .map(|(name, variable_type)| Variable {
                name: name.to_string(),
                variable_type: *variable_type,
            })
            .collect();
        let f = Function::new(header("f", located_on), body, variables);
        Program::new(vec![empty_main(), f], FunctionId(0))
    }

    /// The header of a function named `name` located on `located_on`, with no generic parameters.
    fn header(name: &str, located_on: Vec<LocatedPlace>) -> Header {
        Header::new(name.to_string(), vec![], located_on)
    }

    /// An empty function named `main`, located on the host.
    fn empty_main() -> Function {
        Function::new(Header::on_host("main".to_string()), vec![], vec![])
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

    fn a() -> LocatedPlace {
        place("a")
    }

    fn b() -> LocatedPlace {
        place("b")
    }

    /// A statement that sets `variable` to the value of `value`.
    fn let_statement(variable: usize, value: Expression) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value,
        }
    }

    /// A statement that deletes `variable`, of type `SimDevice`.
    fn delete_variable(variable: usize) -> Statement {
        Statement::Delete(Expression::variable(VariableId(variable), Type::SimDevice))
    }

    /// The error for a `SimDevice` in the function `f`.
    fn sim_device_error() -> PlaceError {
        PlaceError::ResourceOnSeveralPlaces {
            function: "f".to_string(),
            value_type: Type::SimDevice,
        }
    }

    /// Checks a program with an empty `main`, an empty function `f` located on `target_located_on`,
    /// and a function `spawner` located on `spawner_located_on`
    /// that creates a thread for the part of `f` on its first place.
    fn check_thread(
        spawner_located_on: Vec<LocatedPlace>,
        target_located_on: Vec<LocatedPlace>,
    ) -> Result<(), PlaceError> {
        let f = Function::new(header("f", target_located_on), vec![], vec![]);
        let thread = Expression::new_thread(FunctionId(1), LocatedPlaceId(0));
        let spawner = Function::new(
            header("spawner", spawner_located_on),
            vec![Statement::Join(thread)],
            vec![],
        );
        place_program(&Program::new(vec![empty_main(), f, spawner], FunctionId(0))).map(|_| ())
    }

    #[test]
    fn thread_on_a_place_without_place_type_is_an_error() {
        assert_eq!(
            check_thread(vec![LocatedPlace::host()], vec![a()]),
            Err(PlaceError::ThreadPlaceNotThread {
                function: "f".to_string(),
                place: "a".to_string(),
            })
        );
    }

    #[test]
    fn thread_on_a_place_of_place_type_thread_is_accepted() {
        assert_eq!(
            check_thread(
                vec![LocatedPlace::host()],
                vec![typed_place("a", PlaceType::Thread)]
            ),
            Ok(())
        );
    }

    #[test]
    fn thread_on_a_place_of_place_type_host_not_named_host_is_an_error() {
        assert_eq!(
            check_thread(
                vec![LocatedPlace::host()],
                vec![typed_place("h", PlaceType::Host)]
            ),
            Err(PlaceError::ThreadPlaceNotThread {
                function: "f".to_string(),
                place: "h".to_string(),
            })
        );
    }

    #[test]
    fn thread_created_by_a_function_on_one_place_of_place_type_host_is_accepted() {
        assert_eq!(
            check_thread(
                vec![typed_place("h", PlaceType::Host)],
                vec![typed_place("a", PlaceType::Thread)]
            ),
            Ok(())
        );
    }

    #[test]
    fn thread_on_a_place_named_host_of_place_type_thread_is_accepted() {
        assert_eq!(
            check_thread(
                vec![LocatedPlace::host()],
                vec![typed_place("host", PlaceType::Thread)]
            ),
            Ok(())
        );
    }

    #[test]
    fn thread_created_outside_the_host_is_an_error() {
        assert_eq!(
            check_thread(vec![a()], vec![typed_place("a", PlaceType::Thread)]),
            Err(PlaceError::ThreadOutsideHost {
                function: "spawner".to_string()
            })
        );
    }

    #[test]
    fn thread_of_a_part_on_the_host_is_an_error() {
        assert_eq!(
            check_thread(vec![LocatedPlace::host()], vec![LocatedPlace::host()]),
            Err(PlaceError::ThreadPlaceNotThread {
                function: "f".to_string(),
                place: "host".to_string(),
            })
        );
    }

    /// A block on the places `places`, given by their ids, with the body `body`.
    fn narrow(places: &[usize], body: Vec<Statement>) -> Statement {
        Statement::Narrow {
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
            body,
        }
    }

    /// A statement that prints the integer `value`.
    fn print(value: i64) -> Statement {
        Statement::Print(Expression::integer(value))
    }

    /// Statements that create a `SimDevice` in the variable 0 and delete it.
    fn create_and_delete_sim_device() -> Vec<Statement> {
        vec![
            let_statement(0, Expression::new_sim_device()),
            delete_variable(0),
        ]
    }

    #[test]
    fn block_on_a_place_of_the_context_is_accepted() {
        let body = vec![narrow(&[1], vec![print(1)])];
        assert_eq!(check_f(vec![a(), b()], body, &[]), Ok(()));
    }

    #[test]
    fn block_on_all_the_places_of_the_context_is_accepted() {
        let body = vec![narrow(&[1, 0], vec![print(1)])];
        assert_eq!(check_f(vec![a(), b()], body, &[]), Ok(()));
    }

    #[test]
    fn nested_block_on_a_place_outside_its_context_is_an_error() {
        let body = vec![narrow(&[0], vec![narrow(&[1], vec![print(1)])])];
        assert_eq!(
            check_f(vec![a(), b()], body, &[]),
            Err(PlaceError::PlaceOutsideContext {
                function: "f".to_string(),
                place: "b".to_string(),
            })
        );
    }

    #[test]
    fn block_on_two_places_outside_its_context_reports_the_place_declared_first() {
        let body = vec![narrow(&[2], vec![narrow(&[1, 0], vec![])])];
        assert_eq!(
            check_f(vec![a(), b(), place("c")], body, &[]),
            Err(PlaceError::PlaceOutsideContext {
                function: "f".to_string(),
                place: "a".to_string(),
            })
        );
    }

    #[test]
    fn sim_device_in_a_block_on_one_place_is_accepted() {
        let body = vec![narrow(&[0], create_and_delete_sim_device())];
        assert_eq!(
            check_f(vec![a(), b()], body, &[("d", Type::SimDevice)]),
            Ok(())
        );
    }

    #[test]
    fn sim_device_in_a_block_on_two_places_is_an_error() {
        let body = vec![narrow(&[0, 1], create_and_delete_sim_device())];
        assert_eq!(
            check_f(vec![a(), b()], body, &[("d", Type::SimDevice)]),
            Err(sim_device_error())
        );
    }

    #[test]
    fn integers_on_several_places_are_accepted() {
        let body = vec![
            let_statement(0, Expression::integer(1)),
            Statement::Print(Expression::variable(VariableId(0), Type::Int)),
        ];
        assert_eq!(check_f(vec![a(), b()], body, &[("x", Type::Int)]), Ok(()));
    }

    #[test]
    fn sim_device_on_one_place_is_accepted() {
        let body = vec![
            let_statement(0, Expression::new_sim_device()),
            delete_variable(0),
        ];
        assert_eq!(check_f(vec![a()], body, &[("d", Type::SimDevice)]), Ok(()));
    }

    #[test]
    fn new_sim_device_on_several_places_is_an_error() {
        let body = vec![Statement::Delete(Expression::new_sim_device())];
        assert_eq!(check_f(vec![a(), b()], body, &[]), Err(sim_device_error()));
    }

    #[test]
    fn sim_device_in_a_variable_on_several_places_is_an_error() {
        let body = vec![
            let_statement(0, Expression::new_sim_device()),
            delete_variable(0),
        ];
        assert_eq!(
            check_f(vec![a(), b()], body, &[("d", Type::SimDevice)]),
            Err(sim_device_error())
        );
    }

    /// Checks that a function `f` without variables, located on `located_on` and with the body `body`,
    /// has the placed body `expected_body`.
    fn assert_placed_body(
        located_on: Vec<LocatedPlace>,
        body: Vec<Statement>,
        expected_body: Vec<placed_ir::Statement>,
    ) {
        let program = program_with_f(located_on, body, &[]);
        let placed = place_program(&program).expect("the program should be accepted");
        assert_eq!(placed.function(FunctionId(1)).body(), expected_body);
    }

    /// The placed IR of a statement that prints the integer `value`,
    /// run by the places `places`, given by their ids.
    fn placed_print(places: &[usize], value: i64) -> placed_ir::Statement {
        placed_ir::Statement {
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
            kind: placed_ir::StatementKind::Print(placed_ir::Expression::integer(value)),
        }
    }

    #[test]
    fn statement_in_the_body_gets_all_the_places_of_the_function() {
        assert_placed_body(
            vec![a(), b()],
            vec![print(1)],
            vec![placed_print(&[0, 1], 1)],
        );
    }

    #[test]
    fn statement_in_a_nested_block_gets_the_places_of_the_innermost_block() {
        let body = vec![narrow(&[0, 1], vec![narrow(&[1], vec![print(1)])])];
        assert_placed_body(
            vec![a(), b(), place("c")],
            body,
            vec![placed_print(&[1], 1)],
        );
    }

    #[test]
    fn statements_around_a_block_keep_their_order() {
        let body = vec![print(1), narrow(&[0], vec![print(2)]), print(3)];
        assert_placed_body(
            vec![a(), b()],
            body,
            vec![
                placed_print(&[0, 1], 1),
                placed_print(&[0], 2),
                placed_print(&[0, 1], 3),
            ],
        );
    }

    #[test]
    fn empty_block_gives_no_statement() {
        assert_placed_body(vec![a(), b()], vec![narrow(&[0], vec![])], vec![]);
    }

    #[test]
    fn placed_program_has_every_function_and_the_same_main() {
        let f = Function::new(header("f", vec![a(), b()]), vec![print(1)], vec![]);
        let program = Program::new(vec![f, empty_main()], FunctionId(1));

        let placed = place_program(&program).expect("the program should be accepted");
        let headers = program.functions().iter().map(Function::header);
        let placed_headers = placed.functions().iter().map(placed_ir::Function::header);
        assert!(headers.eq(placed_headers));
        assert_eq!(placed.main(), FunctionId(1));
    }
}
