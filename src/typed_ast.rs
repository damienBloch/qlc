//! The typed AST. The type checker produces it. The linearity checker and the place checker consume it.
//!
//! It is the resolved AST of a program whose types have been checked.
//! Each variable has a name and a type. Each expression has a type.
//!
//! The body of each function, including the bodies of its blocks, follows these rules about variables:
//!
//! 1. each [`VariableId`] is smaller than the number of variables of the function;
//! 2. each variable is set by exactly one `let`;
//! 3. each variable is set before it is read;
//! 4. a variable set in a [`Statement::Narrow`] is not read after the end of this block;
//! 5. each expression that reads a variable has the type of this variable.
//!
//! Each place of a [`Statement::Narrow`] is a place the function is located on.

pub use crate::resolved_ast::{
    FunctionId, Header, LocatedPlace, LocatedPlaceId, PlaceSet, PlaceType, VariableId,
};
use crate::types::Type;

pub struct Program {
    functions: Vec<Function>,
    main: FunctionId,
}

impl Program {
    /// Creates a program whose `main` function is `functions[main]`.
    pub fn new(functions: Vec<Function>, main: FunctionId) -> Self {
        assert!(
            main.0 < functions.len(),
            "the `main` function should be one of the functions of the program"
        );
        Program { functions, main }
    }

    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The id of the `main` function.
    pub fn main(&self) -> FunctionId {
        self.main
    }

    /// The function `id`. Panics if the program has no such function.
    pub fn function(&self, id: FunctionId) -> &Function {
        self.functions
            .get(id.0)
            .expect("a function id should refer to a function of the program")
    }
}

/// A function whose body follows the rules of the module documentation.
#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    header: Header,
    body: Vec<Statement>,
    variables: Vec<Variable>,
}

impl Function {
    /// Creates a function whose variables are `variables`, indexed by their [`VariableId`].
    /// Panics if `body` does not follow the rules of the module documentation.
    pub fn new(header: Header, body: Vec<Statement>, variables: Vec<Variable>) -> Self {
        check_body(&header, &body, &variables);
        Function {
            header,
            body,
            variables,
        }
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn body(&self) -> &[Statement] {
        &self.body
    }

    /// The variables of the function, indexed by their [`VariableId`].
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The number of variables of the function. Their ids are `0..variable_count`.
    pub fn variable_count(&self) -> usize {
        self.variables.len()
    }
}

/// A variable of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// The name of the variable. Several variables of a function can have the same name.
    pub name: String,
    pub variable_type: Type,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Statement {
    /// Prints the value of an expression on its own line.
    Print(Expression),
    /// Deletes the device that is the value of an expression.
    Delete(Expression),
    /// Waits for the thread that is the value of an expression.
    Join(Expression),
    /// Sets `variable` to the value of `value`.
    Let {
        variable: VariableId,
        value: Expression,
    },
    /// Runs `body` on `places` only. `places` are places the function is located on.
    Narrow {
        places: PlaceSet,
        body: Vec<Statement>,
    },
}

/// An expression and its type.
///
/// The type follows from the kind of the expression:
///
/// - an [`ExpressionKind::Integer`] has the type `Int`;
/// - an [`ExpressionKind::NewSimDevice`] has the type `SimDevice`;
/// - an [`ExpressionKind::NewThread`] has the type `ThreadHandle`;
/// - an [`ExpressionKind::Variable`] has the type of its variable.
#[derive(Debug, PartialEq, Eq)]
pub struct Expression {
    kind: ExpressionKind,
    expression_type: Type,
}

impl Expression {
    /// An integer literal, such as `42`.
    pub fn integer(value: i64) -> Self {
        Expression {
            kind: ExpressionKind::Integer(value),
            expression_type: Type::Int,
        }
    }

    /// The value of `variable`, whose type is `variable_type`.
    pub fn variable(variable: VariableId, variable_type: Type) -> Self {
        Expression {
            kind: ExpressionKind::Variable(variable),
            expression_type: variable_type,
        }
    }

    /// An expression that creates a simulated device.
    pub fn new_sim_device() -> Self {
        Expression {
            kind: ExpressionKind::NewSimDevice,
            expression_type: Type::SimDevice,
        }
    }

    /// An expression that creates a thread that runs the part of `function` on `place`.
    pub fn new_thread(function: FunctionId, place: LocatedPlaceId) -> Self {
        Expression {
            kind: ExpressionKind::NewThread { function, place },
            expression_type: Type::ThreadHandle,
        }
    }

    pub fn kind(&self) -> &ExpressionKind {
        &self.kind
    }

    pub fn expression_type(&self) -> Type {
        self.expression_type
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExpressionKind {
    /// An integer literal, such as `42`.
    Integer(i64),
    /// The value of a variable.
    Variable(VariableId),
    /// Creates a simulated device.
    NewSimDevice,
    /// Creates a thread that runs the part of `function` on `place`,
    /// as in [`crate::resolved_ast::Expression::NewThread`].
    NewThread {
        function: FunctionId,
        place: LocatedPlaceId,
    },
}

/// Panics if `body` does not follow the rules of the module documentation.
/// `header` is the header of the function and `variables` are its variables, indexed by their id.
fn check_body(header: &Header, body: &[Statement], variables: &[Variable]) {
    let mut states = VariableStates {
        is_set: vec![false; variables.len()],
        is_visible: vec![false; variables.len()],
    };
    check_statements(header, body, variables, &mut states);
    assert!(
        states.is_set.iter().all(|&is_set| is_set),
        "each variable should be set by a `let`"
    );
}

/// The state of each variable of a function at one point of its body, indexed by its id.
struct VariableStates {
    /// Whether the variable is set by a `let` before this point.
    is_set: Vec<bool>,
    /// Whether the variable is set by a `let` before this point, and not in a block that has ended.
    is_visible: Vec<bool>,
}

/// Panics if `statements` do not follow the rules of the module documentation.
/// `header` is the header of the function and `variables` are its variables, indexed by their id.
/// `states` is the state of the variables before `statements`. It is updated to the state after them.
fn check_statements(
    header: &Header,
    statements: &[Statement],
    variables: &[Variable],
    states: &mut VariableStates,
) {
    for statement in statements {
        match statement {
            Statement::Print(value) | Statement::Delete(value) | Statement::Join(value) => {
                check_variables_read(value, variables, states)
            }
            Statement::Let { variable, value } => {
                check_variables_read(value, variables, states);
                let is_set = states
                    .is_set
                    .get_mut(variable.0)
                    .expect(VARIABLE_ID_IN_RANGE);
                assert!(!*is_set, "each variable should be set by only one `let`");
                *is_set = true;
                states.is_visible[variable.0] = true;
            }
            Statement::Narrow { places, body } => {
                check_block_places(header, places);
                let visible_before_block = states.is_visible.clone();
                check_statements(header, body, variables, states);
                states.is_visible = visible_before_block;
            }
        }
    }
}

/// Panics if one of `places`, the places of a block, is not a place the function is located on.
/// `header` is the header of the function.
fn check_block_places(header: &Header, places: &PlaceSet) {
    for place in places.iter() {
        // Panics if the function is not located on `place`.
        header.located_place(place);
    }
}

/// Panics if `expression` reads a variable that is not set or not visible,
/// or if its type is not the type of the variable it reads.
/// `variables` are the variables of the function, indexed by their id.
/// `states` is the state of the variables before `expression`.
fn check_variables_read(expression: &Expression, variables: &[Variable], states: &VariableStates) {
    match expression.kind() {
        ExpressionKind::Integer(_)
        | ExpressionKind::NewSimDevice
        | ExpressionKind::NewThread { .. } => {}
        ExpressionKind::Variable(variable) => {
            assert!(
                *states.is_set.get(variable.0).expect(VARIABLE_ID_IN_RANGE),
                "a variable should be set before it is read"
            );
            assert!(
                states.is_visible[variable.0],
                "a variable set in a block should not be read after the end of this block"
            );
            assert_eq!(
                expression.expression_type(),
                variables[variable.0].variable_type,
                "an expression that reads a variable should have the type of this variable"
            );
        }
    }
}

const VARIABLE_ID_IN_RANGE: &str = "variable id should be smaller than the number of variables";

#[cfg(test)]
mod tests {
    use super::*;

    /// A function named `main` located on the host, with the body `body` and `variable_count` variables.
    fn function(body: Vec<Statement>, variable_count: usize) -> Function {
        let variables = (0..variable_count)
            .map(|i| Variable {
                name: format!("v{i}"),
                variable_type: Type::Int,
            })
            .collect();
        Function::new(Header::on_host("main".to_string()), body, variables)
    }

    /// A statement that sets `variable` to the integer `value`.
    fn let_integer(variable: usize, value: i64) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value: Expression::integer(value),
        }
    }

    /// A statement that sets `variable` to the value of `source`, of type `Int`.
    fn let_variable(variable: usize, source: usize) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value: Expression::variable(VariableId(source), Type::Int),
        }
    }

    /// A statement that prints `variable`, of type `Int`.
    fn print_variable(variable: usize) -> Statement {
        Statement::Print(Expression::variable(VariableId(variable), Type::Int))
    }

    #[test]
    fn integer_has_the_type_int() {
        let expression = Expression::integer(1);
        assert_eq!(expression.expression_type(), Type::Int);
        assert_eq!(expression.kind(), &ExpressionKind::Integer(1));
    }

    #[test]
    fn new_sim_device_has_the_type_sim_device() {
        assert_eq!(
            Expression::new_sim_device().expression_type(),
            Type::SimDevice
        );
    }

    #[test]
    fn new_thread_has_the_type_thread_handle() {
        assert_eq!(
            Expression::new_thread(FunctionId(0), LocatedPlaceId(0)).expression_type(),
            Type::ThreadHandle
        );
    }

    #[test]
    fn variable_read_has_the_given_type() {
        let expression = Expression::variable(VariableId(0), Type::SimDevice);
        assert_eq!(expression.expression_type(), Type::SimDevice);
        assert_eq!(expression.kind(), &ExpressionKind::Variable(VariableId(0)));
    }

    #[test]
    #[should_panic(
        expected = "an expression that reads a variable should have the type of this variable"
    )]
    fn variable_read_with_another_type_than_its_variable_panics() {
        function(
            vec![
                let_integer(0, 1),
                Statement::Print(Expression::variable(VariableId(0), Type::SimDevice)),
            ],
            1,
        );
    }

    #[test]
    fn function_that_follows_the_rules_is_created() {
        let body = vec![let_integer(0, 1), let_variable(1, 0), print_variable(1)];
        assert_eq!(function(body, 2).body().len(), 3);
    }

    #[test]
    fn variable_count_is_the_number_of_variables() {
        assert_eq!(
            function(vec![let_integer(0, 1), let_integer(1, 2)], 2).variable_count(),
            2
        );
    }

    #[test]
    #[should_panic(expected = "variable id should be smaller than the number of variables")]
    fn let_of_a_variable_out_of_range_panics() {
        function(vec![let_integer(1, 1)], 1);
    }

    #[test]
    #[should_panic(expected = "variable id should be smaller than the number of variables")]
    fn read_of_a_variable_out_of_range_panics() {
        function(vec![let_integer(0, 1), print_variable(1)], 1);
    }

    #[test]
    #[should_panic(expected = "each variable should be set by only one `let`")]
    fn variable_set_twice_panics() {
        function(vec![let_integer(0, 1), let_integer(0, 2)], 1);
    }

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn variable_read_before_its_let_panics() {
        function(vec![print_variable(0), let_integer(0, 1)], 1);
    }

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn let_that_reads_its_own_variable_panics() {
        function(vec![let_variable(0, 0)], 1);
    }

    #[test]
    #[should_panic(expected = "each variable should be set by a `let`")]
    fn variable_without_let_panics() {
        function(vec![], 1);
    }

    #[test]
    #[should_panic(expected = "the `main` function should be one of the functions of the program")]
    fn program_with_an_invalid_main_id_panics() {
        Program::new(vec![], FunctionId(0));
    }

    #[test]
    #[should_panic(expected = "a function id should refer to a function of the program")]
    fn function_with_an_invalid_id_panics() {
        Program::new(vec![function(vec![], 0)], FunctionId(0)).function(FunctionId(1));
    }

    /// A function `f` located on the places `a` and `b`, with the body `body`
    /// and `variable_count` variables of type `Int`.
    fn function_on_a_and_b(body: Vec<Statement>, variable_count: usize) -> Function {
        let variables = (0..variable_count)
            .map(|i| Variable {
                name: format!("v{i}"),
                variable_type: Type::Int,
            })
            .collect();
        let located_on = ["a", "b"]
            .map(|name| LocatedPlace {
                name: name.to_string(),
                place_type: None,
            })
            .into();
        Function::new(
            Header::new("f".to_string(), vec![], located_on),
            body,
            variables,
        )
    }

    /// A block on the places `places`, given by their ids, with the body `body`.
    fn narrow(places: &[usize], body: Vec<Statement>) -> Statement {
        Statement::Narrow {
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
            body,
        }
    }

    #[test]
    fn function_with_blocks_that_follow_the_rules_is_created() {
        let body = vec![
            let_integer(0, 1),
            narrow(
                &[1, 0],
                vec![let_variable(1, 0), narrow(&[0], vec![print_variable(1)])],
            ),
            print_variable(0),
        ];
        assert_eq!(function_on_a_and_b(body, 2).body().len(), 3);
    }

    #[test]
    #[should_panic(
        expected = "a variable set in a block should not be read after the end of this block"
    )]
    fn variable_read_after_the_end_of_its_block_panics() {
        function_on_a_and_b(
            vec![narrow(&[0], vec![let_integer(0, 1)]), print_variable(0)],
            1,
        );
    }

    #[test]
    #[should_panic(
        expected = "a variable set in a block should not be read after the end of this block"
    )]
    fn variable_read_after_the_end_of_its_nested_block_panics() {
        function_on_a_and_b(
            vec![narrow(
                &[0, 1],
                vec![narrow(&[0], vec![let_integer(0, 1)]), print_variable(0)],
            )],
            1,
        );
    }

    #[test]
    #[should_panic(expected = "each variable should be set by only one `let`")]
    fn variable_set_again_in_a_nested_block_panics() {
        function_on_a_and_b(
            vec![
                let_integer(0, 1),
                narrow(&[0, 1], vec![narrow(&[0], vec![let_integer(0, 2)])]),
            ],
            1,
        );
    }

    #[test]
    #[should_panic(
        expected = "a located place id should refer to a place the function is located on"
    )]
    fn block_on_a_place_outside_the_header_panics() {
        function_on_a_and_b(vec![narrow(&[2], vec![])], 0);
    }

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn delete_of_a_variable_before_its_let_panics() {
        function(
            vec![
                Statement::Delete(Expression::variable(VariableId(0), Type::Int)),
                let_integer(0, 1),
            ],
            1,
        );
    }
}
