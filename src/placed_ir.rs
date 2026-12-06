//! The placed IR. The place checker produces it and the projection consumes it.
//!
//! It is a program whose places have been checked.
//! Each statement has the places that run it.

pub use crate::resolved_ast::{
    FunctionId, Header, LocatedPlace, LocatedPlaceId, PlaceType, VariableId,
};
use crate::types::{Kind, Type};

/// A program.
///
/// It follows these rules:
///
/// 1. the `main` function is one of the functions of the program;
/// 2. each [`Expression::NewThread`] refers to a function of the program
///    and to a place this function is located on;
/// 3. a function that contains an [`Expression::NewThread`] is located on exactly one place,
///    of place type [`PlaceType::Host`];
/// 4. the place of each [`Expression::NewThread`] has the place type [`PlaceType::Thread`]
///    or no place type.
pub struct Program {
    functions: Vec<Function>,
    main: FunctionId,
}

impl Program {
    /// Creates a program whose `main` function is `functions[main]`.
    /// Panics if the program does not follow the rules of [`Program`].
    pub fn new(functions: Vec<Function>, main: FunctionId) -> Self {
        assert!(
            main.0 < functions.len(),
            "the `main` function should be one of the functions of the program"
        );
        let program = Program { functions, main };
        for function in program.functions() {
            check_threads(function.body(), function.header(), &program);
        }
        program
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

/// A function.
///
/// Its body is a list of statements, each with the places that run it.
/// The body follows these rules:
///
/// 1. each [`VariableId`] is smaller than the number of variables of the function;
/// 2. each variable is set by exactly one `let`;
/// 3. the places of a statement are not empty, are in strictly increasing order of their ids,
///    and are places the function is located on;
/// 4. a statement reads a variable only after the `let` of this variable,
///    and only if this `let` runs on every place of the statement;
/// 5. a statement whose expression has a type of kind `Resource` has exactly one place.
#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    header: Header,
    body: Vec<Statement>,
    variables: Vec<Variable>,
}

impl Function {
    /// Creates a function whose variables are `variables`, indexed by their [`VariableId`].
    /// Panics if `body` does not follow the rules of [`Function`].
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

/// A statement and the places that run it.
#[derive(Debug, PartialEq, Eq)]
pub struct Statement {
    /// The places that run the statement, in increasing order of their ids.
    pub places: Vec<LocatedPlaceId>,
    pub kind: StatementKind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StatementKind {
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
}

#[derive(Debug, PartialEq, Eq)]
pub enum Expression {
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

/// Panics if the threads created in `statements` do not follow the rules of [`Program`].
/// `header` is the header of the function that contains `statements`.
fn check_threads(statements: &[Statement], header: &Header, program: &Program) {
    for statement in statements {
        match &statement.kind {
            StatementKind::Print(value)
            | StatementKind::Delete(value)
            | StatementKind::Join(value)
            | StatementKind::Let { variable: _, value } => check_thread(value, header, program),
        }
    }
}

/// Panics if `body` does not follow the rules of [`Function`].
/// `header` is the header of the function and `variables` are its variables.
fn check_body(header: &Header, body: &[Statement], variables: &[Variable]) {
    // The places of the `let` of each variable, indexed by its id. `None` before its `let`.
    let mut let_places: Vec<Option<&[LocatedPlaceId]>> = vec![None; variables.len()];
    for statement in body {
        check_statement_places(&statement.places, header);
        match &statement.kind {
            StatementKind::Print(value)
            | StatementKind::Delete(value)
            | StatementKind::Join(value) => {
                check_variables_read(value, &statement.places, &let_places);
                check_resource(value, &statement.places, variables);
            }
            StatementKind::Let { variable, value } => {
                check_variables_read(value, &statement.places, &let_places);
                check_resource(value, &statement.places, variables);
                let places = let_places.get_mut(variable.0).expect(VARIABLE_ID_IN_RANGE);
                assert!(
                    places.is_none(),
                    "each variable should be set by only one `let`"
                );
                *places = Some(&statement.places);
            }
        }
    }
    assert!(
        let_places.iter().all(Option::is_some),
        "each variable should be set by a `let`"
    );
}

/// Panics if `expression` creates a thread that does not follow the rules of [`Program`].
/// `header` is the header of the function that contains `expression`.
fn check_thread(expression: &Expression, header: &Header, program: &Program) {
    let Expression::NewThread {
        function: part,
        place,
    } = expression
    else {
        return;
    };
    assert!(
        matches!(
            header.located_on(),
            [only] if only.place_type == Some(PlaceType::Host)
        ),
        "a function that creates a thread should be located on one place of place type `Host`"
    );
    let place_type = program
        .function(*part)
        .header()
        .located_place(*place)
        .place_type;
    assert!(
        matches!(place_type, None | Some(PlaceType::Thread)),
        "a thread should run a part on a place of place type `Thread` or with no place type"
    );
}

/// Panics if `places`, the places of a statement, do not follow the rules of [`Function`].
/// `header` is the header of the function.
fn check_statement_places(places: &[LocatedPlaceId], header: &Header) {
    assert!(
        !places.is_empty(),
        "a statement should have at least one place"
    );
    assert!(
        places.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "the places of a statement should be in strictly increasing order"
    );
    for &place in places {
        // Panics if the function is not located on `place`.
        header.located_place(place);
    }
}

/// Panics if `expression` reads a variable that is not set on each of `places`.
/// `places` are the places of the statement that contains `expression`.
/// `let_places` are the places of the `let` of each variable, or `None` before its `let`.
fn check_variables_read(
    expression: &Expression,
    places: &[LocatedPlaceId],
    let_places: &[Option<&[LocatedPlaceId]>],
) {
    match expression {
        Expression::Integer(_) | Expression::NewSimDevice | Expression::NewThread { .. } => {}
        Expression::Variable(variable) => {
            let set_on = let_places
                .get(variable.0)
                .expect(VARIABLE_ID_IN_RANGE)
                .expect("a variable should be set before it is read");
            assert!(
                places.iter().all(|place| set_on.contains(place)),
                "a variable should be set on every place of a statement that reads it"
            );
        }
    }
}

/// Panics if `expression` has a type of kind `Resource` and `places` has several places.
/// `places` are the places of the statement that contains `expression`.
/// `variables` are the variables of the function.
fn check_resource(expression: &Expression, places: &[LocatedPlaceId], variables: &[Variable]) {
    assert!(
        places.len() == 1 || expression_type(expression, variables).kind() != Kind::Resource,
        "a statement with a value of kind `Resource` should have exactly one place"
    );
}

/// The type of `expression`. `variables` are the variables of the function.
fn expression_type(expression: &Expression, variables: &[Variable]) -> Type {
    match expression {
        Expression::Integer(_) => Type::Int,
        Expression::NewSimDevice => Type::SimDevice,
        Expression::NewThread { .. } => Type::ThreadHandle,
        Expression::Variable(variable) => {
            variables
                .get(variable.0)
                .expect(VARIABLE_ID_IN_RANGE)
                .variable_type
        }
    }
}

const VARIABLE_ID_IN_RANGE: &str = "variable id should be smaller than the number of variables";

#[cfg(test)]
mod tests {
    use super::*;

    /// A function named `f` located on the places named `located_on`, with no place type,
    /// with the body `body` and the variables of types `variable_types`.
    fn function(located_on: &[&str], body: Vec<Statement>, variable_types: &[Type]) -> Function {
        let located_on = located_on.iter().map(|name| place(name, None)).collect();
        function_with(
            Header::new("f".to_string(), vec![], located_on),
            body,
            variable_types,
        )
    }

    /// A function with the header `header`, the body `body` and the variables of types `variable_types`.
    fn function_with(header: Header, body: Vec<Statement>, variable_types: &[Type]) -> Function {
        let variables = variable_types
            .iter()
            .enumerate()
            .map(|(i, &variable_type)| Variable {
                name: format!("v{i}"),
                variable_type,
            })
            .collect();
        Function::new(header, body, variables)
    }

    /// A located place named `name`, of place type `place_type`.
    fn place(name: &str, place_type: Option<PlaceType>) -> LocatedPlace {
        LocatedPlace {
            name: name.to_string(),
            place_type,
        }
    }

    /// A statement of kind `kind` run by the places `places`, given by their ids.
    fn on(places: &[usize], kind: StatementKind) -> Statement {
        Statement {
            places: places.iter().map(|&place| LocatedPlaceId(place)).collect(),
            kind,
        }
    }

    /// A statement kind that sets `variable` to the value of `value`.
    fn let_kind(variable: usize, value: Expression) -> StatementKind {
        StatementKind::Let {
            variable: VariableId(variable),
            value,
        }
    }

    /// A statement kind that prints `variable`.
    fn print_variable(variable: usize) -> StatementKind {
        StatementKind::Print(Expression::Variable(VariableId(variable)))
    }

    /// A statement kind that prints the integer `value`.
    fn print(value: i64) -> StatementKind {
        StatementKind::Print(Expression::Integer(value))
    }

    #[test]
    fn function_that_follows_the_rules_is_created() {
        let body = vec![
            on(&[0, 1], let_kind(0, Expression::Integer(1))),
            on(&[1], print_variable(0)),
            on(&[0], let_kind(1, Expression::Variable(VariableId(0)))),
            on(&[0], print_variable(1)),
        ];
        let function = function(&["a", "b"], body, &[Type::Int, Type::Int]);
        assert_eq!(function.body().len(), 4);
        assert_eq!(function.variable_count(), 2);
    }

    #[test]
    #[should_panic(expected = "variable id should be smaller than the number of variables")]
    fn variable_out_of_range_panics() {
        function(&["a"], vec![on(&[0], print_variable(1))], &[Type::Int]);
    }

    #[test]
    #[should_panic(expected = "each variable should be set by only one `let`")]
    fn variable_set_twice_panics() {
        let body = vec![
            on(&[0], let_kind(0, Expression::Integer(1))),
            on(&[0], let_kind(0, Expression::Integer(2))),
        ];
        function(&["a"], body, &[Type::Int]);
    }

    #[test]
    #[should_panic(expected = "each variable should be set by a `let`")]
    fn variable_without_let_panics() {
        function(&["a"], vec![], &[Type::Int]);
    }

    #[test]
    #[should_panic(expected = "a statement should have at least one place")]
    fn statement_without_places_panics() {
        function(&["a", "b"], vec![on(&[], print(1))], &[]);
    }

    #[test]
    #[should_panic(expected = "the places of a statement should be in strictly increasing order")]
    fn statement_with_places_in_decreasing_order_panics() {
        function(&["a", "b"], vec![on(&[1, 0], print(1))], &[]);
    }

    #[test]
    #[should_panic(expected = "the places of a statement should be in strictly increasing order")]
    fn statement_with_a_place_twice_panics() {
        function(&["a", "b"], vec![on(&[0, 0], print(1))], &[]);
    }

    #[test]
    #[should_panic(
        expected = "a located place id should refer to a place the function is located on"
    )]
    fn statement_on_a_place_outside_the_header_panics() {
        function(&["a", "b"], vec![on(&[2], print(1))], &[]);
    }

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn variable_read_before_its_let_panics() {
        let body = vec![
            on(&[0], print_variable(0)),
            on(&[0], let_kind(0, Expression::Integer(1))),
        ];
        function(&["a"], body, &[Type::Int]);
    }

    #[test]
    #[should_panic(
        expected = "a variable should be set on every place of a statement that reads it"
    )]
    fn variable_read_on_a_place_where_its_let_did_not_run_panics() {
        let body = vec![
            on(&[0], let_kind(0, Expression::Integer(1))),
            on(&[0, 1], print_variable(0)),
        ];
        function(&["a", "b"], body, &[Type::Int]);
    }

    #[test]
    #[should_panic(
        expected = "a statement with a value of kind `Resource` should have exactly one place"
    )]
    fn sim_device_in_a_statement_on_two_places_panics() {
        let body = vec![
            on(&[0, 1], let_kind(0, Expression::NewSimDevice)),
            on(
                &[0, 1],
                StatementKind::Delete(Expression::Variable(VariableId(0))),
            ),
        ];
        function(&["a", "b"], body, &[Type::SimDevice]);
    }

    #[test]
    fn sim_device_in_statements_on_one_place_is_accepted() {
        let body = vec![
            on(&[1], let_kind(0, Expression::NewSimDevice)),
            on(
                &[1],
                StatementKind::Delete(Expression::Variable(VariableId(0))),
            ),
        ];
        assert_eq!(
            function(&["a", "b"], body, &[Type::SimDevice]).body().len(),
            2
        );
    }

    /// A function named `name` located on `located_on`, whose body creates a thread
    /// of the part of the function `part_function` on its first place, and joins it.
    fn spawner(name: &str, located_on: Vec<LocatedPlace>, part_function: usize) -> Function {
        let thread = Expression::NewThread {
            function: FunctionId(part_function),
            place: LocatedPlaceId(0),
        };
        function_with(
            Header::new(name.to_string(), vec![], located_on),
            vec![on(&[0], StatementKind::Join(thread))],
            &[],
        )
    }
    /// An empty function named `name` located on one place of place type `place_type`.
    fn empty_function(name: &str, place_type: Option<PlaceType>) -> Function {
        function_with(
            Header::new(name.to_string(), vec![], vec![place("a", place_type)]),
            vec![],
            &[],
        )
    }

    #[test]
    fn program_with_a_thread_that_follows_the_rules_is_created() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        let program = Program::new(vec![main, empty_function("f", None)], FunctionId(0));
        assert_eq!(program.functions().len(), 2);
        assert_eq!(program.main(), FunctionId(0));
    }

    #[test]
    #[should_panic(expected = "the `main` function should be one of the functions of the program")]
    fn program_with_an_invalid_main_id_panics() {
        Program::new(vec![], FunctionId(0));
    }

    #[test]
    #[should_panic(expected = "a function id should refer to a function of the program")]
    fn thread_of_a_function_that_does_not_exist_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        Program::new(vec![main], FunctionId(0));
    }

    #[test]
    #[should_panic(
        expected = "a function that creates a thread should be located on one place of place type `Host`"
    )]
    fn thread_created_outside_the_host_panics() {
        let main = spawner("main", vec![place("a", Some(PlaceType::Thread))], 1);
        Program::new(vec![main, empty_function("f", None)], FunctionId(0));
    }

    #[test]
    #[should_panic(
        expected = "a thread should run a part on a place of place type `Thread` or with no place type"
    )]
    fn thread_on_a_place_of_place_type_host_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        Program::new(
            vec![main, empty_function("f", Some(PlaceType::Host))],
            FunctionId(0),
        );
    }
}
