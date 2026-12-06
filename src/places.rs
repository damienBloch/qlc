//! The place checker is the sixth stage. It checks where the values of the typed AST are known.
//!
//! Today every value of a function is known by every place the function runs on.
//! A value of kind `Resource` cannot be copied, so it cannot be known by several places.
//! So a function that runs on several places cannot use a value of kind `Resource`.
//!
//! A thread runs the part of a function on one place.
//! Only a function located on one place, of place type `Host`, can create a thread.
//! `thread(f@a)` gives a thread to the place `a`, so `a` must accept a `Thread`:
//! its place type is `Thread`, or it has no place type.

use std::fmt;

use crate::typed_ast::{Expression, Function, PlaceType, Program, Statement};
use crate::types::{Kind, Type};

/// An error in where the values of a program are known.
#[derive(Debug, PartialEq, Eq)]
pub enum PlaceError {
    /// The function named `function` runs on several places and uses a value of type `value_type`,
    /// whose kind is `Resource`.
    ResourceOnSeveralPlaces { function: String, value_type: Type },
    /// The function named `function` creates a thread,
    /// but it is not located on exactly one place of type `Host`.
    ThreadOutsideHost { function: String },
    /// A thread would run the part of the function named `function` on a place
    /// of place type `Host`, which does not accept a `Thread`.
    ThreadOnHost { function: String },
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
            PlaceError::ThreadOnHost { function } => write!(
                f,
                "a thread cannot run the part of function `{function}` on the host"
            ),
        }
    }
}

/// Checks where the values of `program` are known.
pub fn check(program: &Program) -> Result<(), PlaceError> {
    for function in program.functions() {
        check_function(function, program)?;
    }
    Ok(())
}

fn check_function(function: &Function, program: &Program) -> Result<(), PlaceError> {
    for statement in function.body() {
        let value = match statement {
            Statement::Print(value)
            | Statement::Delete(value)
            | Statement::Join(value)
            | Statement::Let { variable: _, value } => value,
        };
        check_thread(value, function, program)?;
        check_resource(value, function)?;
    }
    Ok(())
}

/// Checks a thread created by `expression`, which is in the body of `function`.
fn check_thread(
    expression: &Expression,
    function: &Function,
    program: &Program,
) -> Result<(), PlaceError> {
    let Expression::NewThread {
        function: part,
        place,
    } = expression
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
    match part_header.located_place(*place).place_type {
        None | Some(PlaceType::Thread) => Ok(()),
        Some(PlaceType::Host) => Err(PlaceError::ThreadOnHost {
            function: part_header.name().to_string(),
        }),
    }
}

/// Checks that `expression`, which is in the body of `function`,
/// is not a resource known by several places.
fn check_resource(expression: &Expression, function: &Function) -> Result<(), PlaceError> {
    if function.header().located_on().len() == 1 {
        return Ok(());
    }
    let value_type = expression_type(expression, function);
    if value_type.kind() == Kind::Resource {
        return Err(PlaceError::ResourceOnSeveralPlaces {
            function: function.header().name().to_string(),
            value_type,
        });
    }
    Ok(())
}

/// The type of `expression`, which is in the body of `function`.
fn expression_type(expression: &Expression, function: &Function) -> Type {
    match expression {
        Expression::Integer(_) => Type::Int,
        Expression::NewSimDevice => Type::SimDevice,
        Expression::NewThread { .. } => Type::ThreadHandle,
        Expression::Variable(variable) => {
            function
                .variables()
                .get(variable.0)
                .expect("`typed_ast::Function::new` checks variable ids")
                .variable_type
        }
    }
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
        let variables = variables
            .iter()
            .map(|(name, variable_type)| Variable {
                name: name.to_string(),
                variable_type: *variable_type,
            })
            .collect();
        let f = Function::new(header("f", located_on), body, variables);
        check(&Program::new(vec![empty_main(), f], FunctionId(0)))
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

    /// A statement that deletes `variable`.
    fn delete_variable(variable: usize) -> Statement {
        Statement::Delete(Expression::Variable(VariableId(variable)))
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
        let thread = Expression::NewThread {
            function: FunctionId(1),
            place: LocatedPlaceId(0),
        };
        let spawner = Function::new(
            header("spawner", spawner_located_on),
            vec![Statement::Join(thread)],
            vec![],
        );
        check(&Program::new(vec![empty_main(), f, spawner], FunctionId(0)))
    }

    #[test]
    fn thread_on_a_place_without_place_type_is_accepted() {
        assert_eq!(check_thread(vec![LocatedPlace::host()], vec![a()]), Ok(()));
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
            Err(PlaceError::ThreadOnHost {
                function: "f".to_string()
            })
        );
    }

    #[test]
    fn thread_created_by_a_function_on_one_place_of_place_type_host_is_accepted() {
        assert_eq!(
            check_thread(vec![typed_place("h", PlaceType::Host)], vec![a()]),
            Ok(())
        );
    }

    #[test]
    fn thread_on_a_place_named_host_without_place_type_is_accepted() {
        assert_eq!(
            check_thread(vec![LocatedPlace::host()], vec![place("host")]),
            Ok(())
        );
    }

    #[test]
    fn thread_created_outside_the_host_is_an_error() {
        assert_eq!(
            check_thread(vec![a()], vec![a()]),
            Err(PlaceError::ThreadOutsideHost {
                function: "spawner".to_string()
            })
        );
    }

    #[test]
    fn thread_of_a_part_on_the_host_is_an_error() {
        assert_eq!(
            check_thread(vec![LocatedPlace::host()], vec![LocatedPlace::host()]),
            Err(PlaceError::ThreadOnHost {
                function: "f".to_string()
            })
        );
    }

    #[test]
    fn integers_on_several_places_are_accepted() {
        let body = vec![
            let_statement(0, Expression::Integer(1)),
            Statement::Print(Expression::Variable(VariableId(0))),
        ];
        assert_eq!(check_f(vec![a(), b()], body, &[("x", Type::Int)]), Ok(()));
    }

    #[test]
    fn sim_device_on_one_place_is_accepted() {
        let body = vec![
            let_statement(0, Expression::NewSimDevice),
            delete_variable(0),
        ];
        assert_eq!(check_f(vec![a()], body, &[("d", Type::SimDevice)]), Ok(()));
    }

    #[test]
    fn new_sim_device_on_several_places_is_an_error() {
        let body = vec![Statement::Delete(Expression::NewSimDevice)];
        assert_eq!(check_f(vec![a(), b()], body, &[]), Err(sim_device_error()));
    }

    #[test]
    fn sim_device_in_a_variable_on_several_places_is_an_error() {
        let body = vec![
            let_statement(0, Expression::NewSimDevice),
            delete_variable(0),
        ];
        assert_eq!(
            check_f(vec![a(), b()], body, &[("d", Type::SimDevice)]),
            Err(sim_device_error())
        );
    }
}
