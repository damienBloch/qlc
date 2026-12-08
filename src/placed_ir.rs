//! The placed IR. The place checker produces it and the projection consumes it.
//!
//! It is a program whose places have been checked.
//! Each statement has the places that run it.

pub use crate::resolved_ast::{
    FunctionId, Header, LocatedPlace, LocatedPlaceId, PlaceSet, PlaceType, VariableId,
};
use crate::types::{Kind, Type};

/// A program.
///
/// It follows these rules:
///
/// 1. the `main` function is one of the functions of the program;
/// 2. each [`ExpressionKind::NewThread`] refers to a function of the program
///    and to a place this function is located on;
/// 3. a function that contains an [`ExpressionKind::NewThread`] is located on exactly one place,
///    of place type [`PlaceType::Host`];
/// 4. the place of each [`ExpressionKind::NewThread`] has the place type [`PlaceType::Thread`].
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
/// 3. the places of a statement are places the function is located on;
/// 4. a statement reads a variable only after the `let` of this variable,
///    and only if this `let` runs on every place of the statement;
/// 5. a statement whose expression has a type of kind `Resource` has exactly one place;
/// 6. each expression that reads a variable has the type of this variable.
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
    /// The places that run the statement.
    pub places: PlaceSet,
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
    let mut let_places: Vec<Option<&PlaceSet>> = vec![None; variables.len()];
    for statement in body {
        check_statement_places(&statement.places, header);
        match &statement.kind {
            StatementKind::Print(value)
            | StatementKind::Delete(value)
            | StatementKind::Join(value) => {
                check_variables_read(value, &statement.places, &let_places, variables);
                check_resource(value, &statement.places);
            }
            StatementKind::Let { variable, value } => {
                check_variables_read(value, &statement.places, &let_places, variables);
                check_resource(value, &statement.places);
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
    let ExpressionKind::NewThread {
        function: part,
        place,
    } = expression.kind()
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
        place_type == Some(PlaceType::Thread),
        "a thread should run a part on a place of place type `Thread`"
    );
}

/// Panics if one of `places`, the places of a statement, is not a place the function is located on.
/// `header` is the header of the function.
fn check_statement_places(places: &PlaceSet, header: &Header) {
    for place in places.iter() {
        // Panics if the function is not located on `place`.
        header.located_place(place);
    }
}

/// Panics if `expression` reads a variable that is not set on each of `places`,
/// or if its type is not the type of the variable it reads.
/// `places` are the places of the statement that contains `expression`.
/// `let_places` are the places of the `let` of each variable, or `None` before its `let`.
/// `variables` are the variables of the function, indexed by their id.
fn check_variables_read(
    expression: &Expression,
    places: &PlaceSet,
    let_places: &[Option<&PlaceSet>],
    variables: &[Variable],
) {
    match expression.kind() {
        ExpressionKind::Integer(_)
        | ExpressionKind::NewSimDevice
        | ExpressionKind::NewThread { .. } => {}
        ExpressionKind::Variable(variable) => {
            let set_on = let_places
                .get(variable.0)
                .expect(VARIABLE_ID_IN_RANGE)
                .expect("a variable should be set before it is read");
            assert!(
                places.is_subset(set_on),
                "a variable should be set on every place of a statement that reads it"
            );
            assert_eq!(
                expression.expression_type(),
                variables[variable.0].variable_type,
                "an expression that reads a variable should have the type of this variable"
            );
        }
    }
}

/// Panics if `expression` has a type of kind `Resource` and `places` has several places.
/// `places` are the places of the statement that contains `expression`.
fn check_resource(expression: &Expression, places: &PlaceSet) {
    assert!(
        places.len() == 1 || expression.expression_type().kind() != Kind::Resource,
        "a statement with a value of kind `Resource` should have exactly one place"
    );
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
            places: PlaceSet::new(places.iter().map(|&place| LocatedPlaceId(place)))
                .expect("the places of a test should be a valid place set"),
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

    /// A statement kind that prints `variable`, of type `Int`.
    fn print_variable(variable: usize) -> StatementKind {
        StatementKind::Print(Expression::variable(VariableId(variable), Type::Int))
    }

    /// A statement kind that prints the integer `value`.
    fn print(value: i64) -> StatementKind {
        StatementKind::Print(Expression::integer(value))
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
        let body = vec![
            on(&[0], let_kind(0, Expression::integer(1))),
            on(
                &[0],
                StatementKind::Print(Expression::variable(VariableId(0), Type::SimDevice)),
            ),
        ];
        function(&["a"], body, &[Type::Int]);
    }

    #[test]
    fn function_that_follows_the_rules_is_created() {
        let body = vec![
            on(&[0, 1], let_kind(0, Expression::integer(1))),
            on(&[1], print_variable(0)),
            on(
                &[0],
                let_kind(1, Expression::variable(VariableId(0), Type::Int)),
            ),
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
            on(&[0], let_kind(0, Expression::integer(1))),
            on(&[0], let_kind(0, Expression::integer(2))),
        ];
        function(&["a"], body, &[Type::Int]);
    }

    #[test]
    #[should_panic(expected = "each variable should be set by a `let`")]
    fn variable_without_let_panics() {
        function(&["a"], vec![], &[Type::Int]);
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
            on(&[0], let_kind(0, Expression::integer(1))),
        ];
        function(&["a"], body, &[Type::Int]);
    }

    #[test]
    #[should_panic(
        expected = "a variable should be set on every place of a statement that reads it"
    )]
    fn variable_read_on_a_place_where_its_let_did_not_run_panics() {
        let body = vec![
            on(&[0], let_kind(0, Expression::integer(1))),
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
            on(&[0, 1], let_kind(0, Expression::new_sim_device())),
            on(
                &[0, 1],
                StatementKind::Delete(Expression::variable(VariableId(0), Type::SimDevice)),
            ),
        ];
        function(&["a", "b"], body, &[Type::SimDevice]);
    }

    #[test]
    fn sim_device_in_statements_on_one_place_is_accepted() {
        let body = vec![
            on(&[1], let_kind(0, Expression::new_sim_device())),
            on(
                &[1],
                StatementKind::Delete(Expression::variable(VariableId(0), Type::SimDevice)),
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
        let thread = Expression::new_thread(FunctionId(part_function), LocatedPlaceId(0));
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
        let program = Program::new(
            vec![main, empty_function("f", Some(PlaceType::Thread))],
            FunctionId(0),
        );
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
        Program::new(
            vec![main, empty_function("f", Some(PlaceType::Thread))],
            FunctionId(0),
        );
    }

    #[test]
    #[should_panic(expected = "a thread should run a part on a place of place type `Thread`")]
    fn thread_on_a_place_of_place_type_host_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        Program::new(
            vec![main, empty_function("f", Some(PlaceType::Host))],
            FunctionId(0),
        );
    }

    #[test]
    #[should_panic(expected = "a thread should run a part on a place of place type `Thread`")]
    fn thread_on_a_place_without_place_type_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        Program::new(vec![main, empty_function("f", None)], FunctionId(0));
    }
}
