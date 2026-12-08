//! The projection splits each function into parts, one for each place it runs on.
//!
//! The part on a place has the statements of the function whose places contain this place, in order.
//! Each part has the number of variables of the whole function,
//! even if some of these variables are set only in the parts on other places.

use crate::parts_ir::{self, Part};
use crate::placed_ir::{
    Expression, ExpressionKind, Function, LocatedPlaceId, Program, Statement, StatementKind,
};

/// Returns `program` with each function split into parts.
pub fn project(program: &Program) -> parts_ir::Program {
    let functions = program.functions().iter().map(project_function).collect();
    parts_ir::Program::new(functions, program.main())
}

fn project_function(function: &Function) -> parts_ir::Function {
    let header = function.header();
    let parts = (0..header.located_on().len())
        .map(|index| {
            let mut body = Vec::new();
            project_statements(function.body(), LocatedPlaceId(index), &mut body);
            Part::new(body, function.variable_count())
        })
        .collect();
    parts_ir::Function::new(header.name().to_string(), parts)
}

/// Appends to `part_body` the statements of `statements` that `place` runs.
fn project_statements(
    statements: &[Statement],
    place: LocatedPlaceId,
    part_body: &mut Vec<parts_ir::Statement>,
) {
    for statement in statements {
        if !statement.places.contains(place) {
            continue;
        }
        match &statement.kind {
            StatementKind::Print(value) => {
                part_body.push(parts_ir::Statement::Print(project_expression(value)))
            }
            StatementKind::Delete(value) => {
                part_body.push(parts_ir::Statement::Delete(project_expression(value)))
            }
            StatementKind::Join(value) => {
                part_body.push(parts_ir::Statement::Join(project_expression(value)))
            }
            StatementKind::Let { variable, value } => part_body.push(parts_ir::Statement::Let {
                variable: *variable,
                value: project_expression(value),
            }),
        }
    }
}

fn project_expression(expression: &Expression) -> parts_ir::Expression {
    match expression.kind() {
        ExpressionKind::Integer(value) => parts_ir::Expression::Integer(*value),
        ExpressionKind::Variable(variable) => parts_ir::Expression::Variable(*variable),
        ExpressionKind::NewSimDevice => parts_ir::Expression::NewSimDevice,
        ExpressionKind::Function(function) => parts_ir::Expression::Function(*function),
        ExpressionKind::Projection { function, place } => parts_ir::Expression::Projection {
            function: Box::new(project_expression(function)),
            place: *place,
        },
        ExpressionKind::NewThread(function) => {
            parts_ir::Expression::NewThread(Box::new(project_expression(function)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::placed_ir::{
        FunctionId, Header, LocatedPlace, PlaceSet, PlaceType, Variable, VariableId,
    };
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

    /// A located place named `name`, with no place type.
    fn place(name: &str) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            place_type: None,
        }
    }

    /// A statement of kind `kind` run by the places `places`, given by their ids.
    fn on(places: &[usize], kind: StatementKind) -> Statement {
        Statement {
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
            kind,
        }
    }

    /// A statement kind that sets the variable to `value`.
    fn let_integer(value: i64) -> StatementKind {
        StatementKind::Let {
            variable: VariableId(0),
            value: Expression::integer(value),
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
            on(&[0], let_integer(1)),
            on(
                &[0],
                StatementKind::Print(Expression::variable(VariableId(0), Type::Int)),
            ),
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
                host_function("main", vec![on(&[0], let_integer(0))]),
                function_with(header, vec![on(&[0, 1], let_integer(1))]),
            ],
            FunctionId(0),
        );

        let expected_parts = [
            part(vec![projected_let_integer(1)]),
            part(vec![projected_let_integer(1)]),
        ];
        assert_eq!(project(&program).functions()[1].parts(), expected_parts);
    }

    /// A statement kind that prints the integer `value`.
    fn print(value: i64) -> StatementKind {
        StatementKind::Print(Expression::integer(value))
    }

    /// The projection of a `print(value)` statement.
    fn projected_print(value: i64) -> parts_ir::Statement {
        parts_ir::Statement::Print(parts_ir::Expression::Integer(value))
    }

    /// Checks that a function without variables, located on places named `located_on`
    /// and with the body `body`, has a part on each place `i` with the body `expected_bodies[i]`.
    fn assert_parts(
        located_on: &[&str],
        body: Vec<Statement>,
        expected_bodies: Vec<Vec<parts_ir::Statement>>,
    ) {
        let located_on = located_on.iter().map(|name| place(name)).collect();
        let header = Header::new("f".to_string(), vec![], located_on);
        let program = Program::new(
            vec![
                host_function("main", vec![on(&[0], let_integer(0))]),
                Function::new(header, body, vec![]),
            ],
            FunctionId(0),
        );

        let expected_parts: Vec<Part> = expected_bodies
            .into_iter()
            .map(|body| Part::new(body, 0))
            .collect();
        assert_eq!(project(&program).functions()[1].parts(), expected_parts);
    }

    #[test]
    fn statement_on_one_place_is_only_in_the_part_of_this_place() {
        assert_parts(
            &["a", "b"],
            vec![on(&[1], print(1))],
            vec![vec![], vec![projected_print(1)]],
        );
    }

    #[test]
    fn statement_on_all_places_is_in_every_part() {
        assert_parts(
            &["a", "b"],
            vec![on(&[0, 1], print(1))],
            vec![vec![projected_print(1)], vec![projected_print(1)]],
        );
    }

    #[test]
    fn statements_keep_their_order_in_each_part() {
        assert_parts(
            &["a", "b"],
            vec![
                on(&[0, 1], print(1)),
                on(&[0], print(2)),
                on(&[0, 1], print(3)),
            ],
            vec![
                vec![projected_print(1), projected_print(2), projected_print(3)],
                vec![projected_print(1), projected_print(3)],
            ],
        );
    }

    #[test]
    fn every_function_is_projected_and_main_is_kept() {
        let program = Program::new(
            vec![
                host_function("helper", vec![on(&[0], let_integer(1))]),
                host_function("main", vec![on(&[0], let_integer(2))]),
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

    /// An empty function named `name`, located on one place of place type `Thread`.
    fn thread_function(name: &str) -> Function {
        let thread_place = LocatedPlace {
            name: "a".to_string(),
            place_type: Some(PlaceType::Thread),
        };
        let header = Header::new(name.to_string(), vec![], vec![thread_place]);
        Function::new(header, vec![], vec![])
    }

    #[test]
    fn thread_of_a_projection_of_a_function_keeps_its_form() {
        let projection =
            Expression::projection(Expression::function(FunctionId(1)), LocatedPlaceId(0))
                .expect("a `Function` expression has the type `Function`");
        let thread =
            Expression::new_thread(projection).expect("a `Projection` has the type `Function`");
        let join = StatementKind::Join(thread);
        let program = Program::new(
            vec![
                Function::new(
                    Header::on_host("main".to_string()),
                    vec![on(&[0], join)],
                    vec![],
                ),
                thread_function("work"),
            ],
            FunctionId(0),
        );

        let projected_thread =
            parts_ir::Expression::NewThread(Box::new(parts_ir::Expression::Projection {
                function: Box::new(parts_ir::Expression::Function(FunctionId(1))),
                place: LocatedPlaceId(0),
            }));
        assert_eq!(
            project(&program).functions()[0].parts(),
            [Part::new(
                vec![parts_ir::Statement::Join(projected_thread)],
                0
            )]
        );
    }
}
