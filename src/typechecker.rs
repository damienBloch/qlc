//! The type checker is the fourth stage. It checks the types of the resolved AST
//! and returns the typed AST.
//!
//! The type of a variable is the type of the value of its `let`.
//! `print` only accepts an `Int`, `delete` only accepts a `SimDevice`
//! and `join` only accepts a `ThreadHandle`.
//! The statements of a block are checked like the other statements, and the block is kept.

use std::fmt;

use crate::resolved_ast;
use crate::typed_ast;
use crate::types::Type;

/// An error in the types of a program.
#[derive(Debug, PartialEq, Eq)]
pub enum TypeError {
    /// A value of type `found` is used where a value of type `expected` is needed.
    Mismatch { expected: Type, found: Type },
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeError::Mismatch { expected, found } => {
                write!(f, "expected a value of type `{expected}`, found `{found}`")
            }
        }
    }
}

/// Checks the types of `program` and returns its typed AST.
pub fn check(program: resolved_ast::Program) -> Result<typed_ast::Program, TypeError> {
    let (functions, main) = program.into_parts();
    let functions = functions
        .into_iter()
        .map(check_function)
        .collect::<Result<_, _>>()?;
    Ok(typed_ast::Program::new(functions, main))
}

fn check_function(function: resolved_ast::Function) -> Result<typed_ast::Function, TypeError> {
    let (header, body, variable_names) = function.into_parts();
    // The type of each variable, indexed by its id. `None` until its `let` is checked.
    let mut variable_types = vec![None; variable_names.len()];
    let body = body
        .into_iter()
        .map(|statement| check_statement(statement, &mut variable_types))
        .collect::<Result<_, _>>()?;
    let variables = variable_names
        .into_iter()
        .zip(variable_types)
        .map(|(name, variable_type)| typed_ast::Variable {
            name,
            variable_type: variable_type.expect(
                "`resolved_ast::Function` should ensure that each variable is set by a `let`",
            ),
        })
        .collect();
    Ok(typed_ast::Function::new(header, body, variables))
}

/// Checks `statement`. `variable_types` contains the type of each variable of its function,
/// or `None` if the variable is not set before `statement`.
fn check_statement(
    statement: resolved_ast::Statement,
    variable_types: &mut [Option<Type>],
) -> Result<typed_ast::Statement, TypeError> {
    match statement {
        resolved_ast::Statement::Print(value) => {
            let value = check_expression(value, variable_types);
            expect_type(value.expression_type(), Type::Int)?;
            Ok(typed_ast::Statement::Print(value))
        }
        resolved_ast::Statement::Delete(value) => {
            let value = check_expression(value, variable_types);
            expect_type(value.expression_type(), Type::SimDevice)?;
            Ok(typed_ast::Statement::Delete(value))
        }
        resolved_ast::Statement::Join(value) => {
            let value = check_expression(value, variable_types);
            expect_type(value.expression_type(), Type::ThreadHandle)?;
            Ok(typed_ast::Statement::Join(value))
        }
        resolved_ast::Statement::Let { variable, value } => {
            let value = check_expression(value, variable_types);
            *variable_types
                .get_mut(variable.0)
                .expect(VARIABLE_ID_IN_RANGE) = Some(value.expression_type());
            Ok(typed_ast::Statement::Let { variable, value })
        }
        resolved_ast::Statement::Narrow { places, body } => {
            let body = body
                .into_iter()
                .map(|statement| check_statement(statement, variable_types))
                .collect::<Result<_, _>>()?;
            Ok(typed_ast::Statement::Narrow { places, body })
        }
    }
}

/// Checks that `found` is the type `expected`.
fn expect_type(found: Type, expected: Type) -> Result<(), TypeError> {
    if found == expected {
        Ok(())
    } else {
        Err(TypeError::Mismatch { expected, found })
    }
}

/// Checks `expression` and returns it with its type.
/// `variable_types` contains the type of each variable of its function,
/// or `None` if the variable is not set before `expression`.
fn check_expression(
    expression: resolved_ast::Expression,
    variable_types: &[Option<Type>],
) -> typed_ast::Expression {
    match expression {
        resolved_ast::Expression::Integer(value) => typed_ast::Expression::integer(value),
        resolved_ast::Expression::NewSimDevice => typed_ast::Expression::new_sim_device(),
        resolved_ast::Expression::NewThread { function, place } => {
            typed_ast::Expression::new_thread(function, place)
        }
        resolved_ast::Expression::Variable(variable) => typed_ast::Expression::variable(
            variable,
            variable_types
                .get(variable.0)
                .expect(VARIABLE_ID_IN_RANGE)
                .expect("`resolved_ast::Function` should ensure that a variable is set before it is read"),
        ),
    }
}

const VARIABLE_ID_IN_RANGE: &str = "`resolved_ast::Function::new` checks variable ids";

#[cfg(test)]
mod tests {
    use super::*;
    use resolved_ast::{FunctionId, Header, LocatedPlace, LocatedPlaceId, PlaceSet, VariableId};

    /// Checks a program whose only function is `main`, with the body `body`
    /// and `variable_count` variables.
    fn check_main_result(
        body: Vec<resolved_ast::Statement>,
        variable_count: usize,
    ) -> Result<typed_ast::Program, TypeError> {
        let variable_names = (0..variable_count).map(|i| format!("v{i}")).collect();
        let main = host_function("main", body, variable_names);
        check(resolved_ast::Program::new(vec![main], FunctionId(0)))
    }

    /// A resolved function named `name` located on the host, without generic parameters.
    fn host_function(
        name: &str,
        body: Vec<resolved_ast::Statement>,
        variable_names: Vec<String>,
    ) -> resolved_ast::Function {
        resolved_ast::Function::new(Header::on_host(name.to_string()), body, variable_names)
    }

    /// A located place named `name`, with no place type.
    fn place(name: &str) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            place_type: None,
        }
    }

    /// Like [`check_main_result`], for a program that has no type error.
    fn check_main(body: Vec<resolved_ast::Statement>, variable_count: usize) -> typed_ast::Program {
        check_main_result(body, variable_count).expect("the program should have no type error")
    }

    /// Like [`check_main_result`], for a program that has a type error. Returns the error.
    fn check_main_error(body: Vec<resolved_ast::Statement>, variable_count: usize) -> TypeError {
        check_main_result(body, variable_count)
            .err()
            .expect("the program should have a type error")
    }

    /// The types of the variables of the `main` function of `program`.
    fn main_variable_types(program: &typed_ast::Program) -> Vec<Type> {
        program
            .function(program.main())
            .variables()
            .iter()
            .map(|variable| variable.variable_type)
            .collect()
    }

    /// A resolved statement that sets `variable` to the integer `value`.
    fn let_integer(variable: usize, value: i64) -> resolved_ast::Statement {
        resolved_ast::Statement::Let {
            variable: VariableId(variable),
            value: resolved_ast::Expression::Integer(value),
        }
    }

    /// A resolved statement that sets `variable` to the value of `source`.
    fn let_variable(variable: usize, source: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Let {
            variable: VariableId(variable),
            value: resolved_ast::Expression::Variable(VariableId(source)),
        }
    }

    /// A resolved statement that sets `variable` to a new simulated device.
    fn let_sim_device(variable: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Let {
            variable: VariableId(variable),
            value: resolved_ast::Expression::NewSimDevice,
        }
    }

    /// A resolved statement that deletes `variable`.
    fn delete_variable(variable: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Delete(resolved_ast::Expression::Variable(VariableId(variable)))
    }

    /// A resolved statement that prints `variable`.
    fn print_variable(variable: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Print(resolved_ast::Expression::Variable(VariableId(variable)))
    }

    /// Checks a program with a `main` function with the body `body` and `variable_count` variables,
    /// and a function `work`, whose id is [`WORK`], located on the place `a`.
    fn check_main_with_work(
        body: Vec<resolved_ast::Statement>,
        variable_count: usize,
    ) -> Result<typed_ast::Program, TypeError> {
        let variable_names = (0..variable_count).map(|i| format!("v{i}")).collect();
        let main = host_function("main", body, variable_names);
        let work = resolved_ast::Function::new(
            Header::new("work".to_string(), vec![], vec![place("a")]),
            vec![],
            vec![],
        );
        check(resolved_ast::Program::new(vec![main, work], FunctionId(0)))
    }

    /// The id of the `work` function of [`check_main_with_work`].
    const WORK: FunctionId = FunctionId(1);

    /// A resolved statement that sets `variable` to a thread
    /// that runs the part of `work` on its place `a`.
    fn let_thread(variable: usize) -> resolved_ast::Statement {
        resolved_ast::Statement::Let {
            variable: VariableId(variable),
            value: resolved_ast::Expression::NewThread {
                function: WORK,
                place: LocatedPlaceId(0),
            },
        }
    }

    /// A resolved block on the first place of its function, with the body `body`.
    fn narrow_on_first_place(body: Vec<resolved_ast::Statement>) -> resolved_ast::Statement {
        resolved_ast::Statement::Narrow {
            places: PlaceSet::new([LocatedPlaceId(0)])
                .expect("the places of a test should be a valid place set"),
            body,
        }
    }

    #[test]
    fn type_error_in_a_block_is_reported() {
        assert_eq!(
            check_main_error(
                vec![
                    let_sim_device(0),
                    narrow_on_first_place(vec![print_variable(0)])
                ],
                1
            ),
            TypeError::Mismatch {
                expected: Type::Int,
                found: Type::SimDevice,
            }
        );
    }

    #[test]
    fn variable_defined_in_a_block_has_the_type_of_its_value() {
        let program = check_main(
            vec![
                let_integer(0, 1),
                narrow_on_first_place(vec![let_sim_device(1), delete_variable(1)]),
            ],
            2,
        );
        assert_eq!(main_variable_types(&program), [Type::Int, Type::SimDevice]);
        assert_eq!(
            program.function(program.main()).body()[1],
            typed_ast::Statement::Narrow {
                places: PlaceSet::new([LocatedPlaceId(0)])
                    .expect("the places of a test should be a valid place set"),
                body: vec![
                    typed_ast::Statement::Let {
                        variable: VariableId(1),
                        value: typed_ast::Expression::new_sim_device(),
                    },
                    typed_ast::Statement::Delete(typed_ast::Expression::variable(
                        VariableId(1),
                        Type::SimDevice,
                    )),
                ],
            }
        );
    }

    #[test]
    fn thread_has_the_thread_type_and_is_joined() {
        let body = vec![
            let_thread(0),
            resolved_ast::Statement::Join(resolved_ast::Expression::Variable(VariableId(0))),
        ];
        let program = check_main_with_work(body, 1).expect("the program should have no type error");
        assert_eq!(main_variable_types(&program), [Type::ThreadHandle]);
    }

    #[test]
    fn join_of_an_integer_is_an_error() {
        let body = vec![resolved_ast::Statement::Join(
            resolved_ast::Expression::Integer(1),
        )];
        assert_eq!(
            check_main_with_work(body, 0)
                .err()
                .expect("the program should have a type error"),
            TypeError::Mismatch {
                expected: Type::ThreadHandle,
                found: Type::Int,
            }
        );
    }

    #[test]
    fn function_bodies_are_checked() {
        let program = check_main(vec![let_integer(0, 42), print_variable(0)], 1);
        assert_eq!(
            program.function(program.main()),
            &typed_ast::Function::new(
                Header::on_host("main".to_string()),
                vec![
                    typed_ast::Statement::Let {
                        variable: VariableId(0),
                        value: typed_ast::Expression::integer(42),
                    },
                    typed_ast::Statement::Print(typed_ast::Expression::variable(
                        VariableId(0),
                        Type::Int,
                    )),
                ],
                vec![typed_ast::Variable {
                    name: "v0".to_string(),
                    variable_type: Type::Int,
                }],
            )
        );
    }

    #[test]
    fn main_stays_the_same() {
        let functions = ["helper", "main"].map(|name| host_function(name, vec![], vec![]));
        let program = check(resolved_ast::Program::new(functions.into(), FunctionId(1)))
            .expect("the program should have no type error");
        assert_eq!(program.main(), FunctionId(1));
    }

    #[test]
    fn variable_set_to_an_integer_is_an_int() {
        let program = check_main(vec![let_integer(0, 1)], 1);
        assert_eq!(main_variable_types(&program), [Type::Int]);
    }

    #[test]
    fn variable_set_to_a_variable_has_its_type() {
        let program = check_main(vec![let_integer(0, 1), let_variable(1, 0)], 2);
        assert_eq!(main_variable_types(&program), [Type::Int, Type::Int]);
    }

    #[test]
    fn variable_set_to_a_new_sim_device_is_a_sim_device() {
        let program = check_main(vec![let_sim_device(0)], 1);
        assert_eq!(main_variable_types(&program), [Type::SimDevice]);
    }

    #[test]
    fn print_of_an_int_is_accepted() {
        check_main(vec![let_integer(0, 1), print_variable(0)], 1);
    }

    #[test]
    fn print_of_a_sim_device_is_an_error() {
        assert_eq!(
            check_main_error(vec![let_sim_device(0), print_variable(0)], 1),
            TypeError::Mismatch {
                expected: Type::Int,
                found: Type::SimDevice,
            }
        );
    }

    #[test]
    fn delete_of_a_sim_device_is_accepted() {
        check_main(vec![let_sim_device(0), delete_variable(0)], 1);
    }

    #[test]
    fn delete_of_an_int_is_an_error() {
        assert_eq!(
            check_main_error(vec![let_integer(0, 1), delete_variable(0)], 1),
            TypeError::Mismatch {
                expected: Type::SimDevice,
                found: Type::Int,
            }
        );
    }

    #[test]
    fn function_on_host_with_generic_params_is_accepted() {
        let main = host_function("main", vec![], vec![]);
        let helper = resolved_ast::Function::new(
            Header::new(
                "helper".to_string(),
                vec!["a".to_string()],
                vec![LocatedPlace::host()],
            ),
            vec![],
            vec![],
        );
        check(resolved_ast::Program::new(
            vec![main, helper],
            FunctionId(0),
        ))
        .expect("the program should have no type error");
    }

    #[test]
    fn function_on_a_place_without_place_type_is_accepted() {
        let main = host_function("main", vec![], vec![]);
        let helper = resolved_ast::Function::new(
            Header::new("helper".to_string(), vec![], vec![place("a")]),
            vec![],
            vec![],
        );
        check(resolved_ast::Program::new(
            vec![main, helper],
            FunctionId(0),
        ))
        .expect("the program should have no type error");
    }
}
