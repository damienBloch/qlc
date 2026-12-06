//! The projection splits each function into parts, one for each place it runs on.
//!
//! Today every value of a function is known by every place the function runs on.
//! So each part has the whole body of the function.

use crate::parts_ir::{self, Part};
use crate::typed_ast::{Expression, Function, Program, Statement};

/// Returns `program` with each function split into parts.
pub fn project(program: &Program) -> parts_ir::Program {
    let functions = program.functions().iter().map(project_function).collect();
    parts_ir::Program::new(functions, program.main())
}

fn project_function(function: &Function) -> parts_ir::Function {
    let header = function.header();
    let parts = header
        .located_on()
        .iter()
        .map(|_| {
            let body = function.body().iter().map(project_statement).collect();
            Part::new(body, function.variable_count())
        })
        .collect();
    parts_ir::Function::new(header.name().to_string(), parts)
}

fn project_statement(statement: &Statement) -> parts_ir::Statement {
    match statement {
        Statement::Print(value) => parts_ir::Statement::Print(project_expression(value)),
        Statement::Delete(value) => parts_ir::Statement::Delete(project_expression(value)),
        Statement::Join(value) => parts_ir::Statement::Join(project_expression(value)),
        Statement::Let { variable, value } => parts_ir::Statement::Let {
            variable: *variable,
            value: project_expression(value),
        },
    }
}

fn project_expression(expression: &Expression) -> parts_ir::Expression {
    match expression {
        Expression::Integer(value) => parts_ir::Expression::Integer(*value),
        Expression::Variable(variable) => parts_ir::Expression::Variable(*variable),
        Expression::NewSimDevice => parts_ir::Expression::NewSimDevice,
        Expression::NewThread { function, place } => parts_ir::Expression::NewThread {
            function: *function,
            place: *place,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_ast::{FunctionId, Header, LocatedPlace, Variable, VariableId};
    use crate::types::Type;

    /// A function located on the host, with the body `body` and one variable of type `Int`.
    fn host_function(name: &str, body: Vec<Statement>) -> Function {
        function_with(Header::on_host(name.to_string()), body)
    }

    /// A function with the header `header`, the body `body` and one variable of type `Int`.
    fn function_with(header: Header, body: Vec<Statement>) -> Function {
        let variables = vec![Variable {
            name: "x".to_string(),
            variable_type: Type::Int,
        }];
        Function::new(header, body, variables)
    }

    /// A located place named `name`, with no device type.
    fn place(name: &str) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            device_type: None,
        }
    }

    /// A statement that sets the variable to `value`.
    fn let_integer(value: i64) -> Statement {
        Statement::Let {
            variable: VariableId(0),
            value: Expression::Integer(value),
        }
    }

    /// The projection of a `let_integer(value)` statement.
    fn projected_let_integer(value: i64) -> parts_ir::Statement {
        parts_ir::Statement::Let {
            variable: VariableId(0),
            value: parts_ir::Expression::Integer(value),
        }
    }

    /// A part with the body `body` and one variable.
    fn part(body: Vec<parts_ir::Statement>) -> Part {
        Part::new(body, 1)
    }

    /// A projected function named `name` with one part, whose body is `body`.
    fn projected_host_function(name: &str, body: Vec<parts_ir::Statement>) -> parts_ir::Function {
        parts_ir::Function::new(name.to_string(), vec![part(body)])
    }

    #[test]
    fn function_on_host_gives_one_part_with_the_same_statements() {
        let body = vec![
            let_integer(1),
            Statement::Print(Expression::Variable(VariableId(0))),
        ];
        let program = Program::new(vec![host_function("main", body)], FunctionId(0));

        let expected_body = vec![
            projected_let_integer(1),
            parts_ir::Statement::Print(parts_ir::Expression::Variable(VariableId(0))),
        ];
        assert_eq!(
            project(&program).functions(),
            [projected_host_function("main", expected_body)]
        );
    }

    #[test]
    fn function_on_two_places_gives_one_part_per_place_with_the_whole_body() {
        let header = Header::new("hello".to_string(), vec![], vec![place("a"), place("b")]);
        let program = Program::new(
            vec![
                host_function("main", vec![let_integer(0)]),
                function_with(header, vec![let_integer(1)]),
            ],
            FunctionId(0),
        );

        let expected_parts = [
            part(vec![projected_let_integer(1)]),
            part(vec![projected_let_integer(1)]),
        ];
        assert_eq!(project(&program).functions()[1].parts(), expected_parts);
    }

    #[test]
    fn every_function_is_projected_and_main_is_kept() {
        let program = Program::new(
            vec![
                host_function("helper", vec![let_integer(1)]),
                host_function("main", vec![let_integer(2)]),
            ],
            FunctionId(1),
        );

        let projected = project(&program);
        assert_eq!(
            projected.functions(),
            [
                projected_host_function("helper", vec![projected_let_integer(1)]),
                projected_host_function("main", vec![projected_let_integer(2)]),
            ]
        );
        assert_eq!(projected.main(), FunctionId(1));
    }
}
