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
/// The value of an expression of type `Function` is a function value:
/// a function of the program and some of the places it is located on.
/// The function value of an expression is:
///
/// - for an [`ExpressionKind::Function`], the function with all the places it is located on;
/// - for an [`ExpressionKind::Projection`], the function value of its `function`
///   with only its `place`;
/// - for an [`ExpressionKind::Variable`], the function value of the `let` of this variable.
///
/// The program follows these rules:
///
/// 1. the `main` function is one of the functions of the program;
/// 2. each [`ExpressionKind::Function`] refers to a function of the program;
/// 3. the `place` of each [`ExpressionKind::Projection`] is one of the places
///    of the function value of its `function`;
/// 4. a function that contains an [`ExpressionKind::NewThread`] is located on exactly one place,
///    of place type [`PlaceType::Host`];
/// 5. the function value of the argument of each [`ExpressionKind::NewThread`]
///    has exactly one place, and this place has the place type [`PlaceType::Thread`].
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
            check_function_values(function, &program);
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
/// 6. each expression that reads a variable has the type of this variable;
/// 7. the value of the `let` of a variable has the type of this variable.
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
/// - an [`ExpressionKind::Function`] has the type `Function`;
/// - an [`ExpressionKind::Projection`] has the type `Function`;
/// - an [`ExpressionKind::NewThread`] has the type `ThreadHandle`;
/// - an [`ExpressionKind::Variable`] has the type of its variable.
///
/// The `function` of an [`ExpressionKind::Projection`] and the argument
/// of an [`ExpressionKind::NewThread`] have the type `Function`.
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

    /// The function `function`, as a value.
    pub fn function(function: FunctionId) -> Self {
        Expression {
            kind: ExpressionKind::Function(function),
            expression_type: Type::Function,
        }
    }

    /// The function value of `function` with only the place `place`.
    /// Returns an error if `function` does not have the type `Function`.
    pub fn projection(function: Expression, place: LocatedPlaceId) -> Result<Self, NotAFunction> {
        check_function_type(&function)?;
        Ok(Expression {
            kind: ExpressionKind::Projection {
                function: Box::new(function),
                place,
            },
            expression_type: Type::Function,
        })
    }

    /// An expression that creates a thread that runs the function value of `function`.
    /// Returns an error if `function` does not have the type `Function`.
    pub fn new_thread(function: Expression) -> Result<Self, NotAFunction> {
        check_function_type(&function)?;
        Ok(Expression {
            kind: ExpressionKind::NewThread(Box::new(function)),
            expression_type: Type::ThreadHandle,
        })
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
    /// A function, as a value. Its function value has every place the function is located on.
    Function(FunctionId),
    /// The function value of `function` with only the place `place`.
    /// `place` is a place of the function of this function value,
    /// not a place of the function that contains the expression.
    Projection {
        function: Box<Expression>,
        place: LocatedPlaceId,
    },
    /// Creates a thread that runs the function value of the expression on its only place.
    NewThread(Box<Expression>),
}

/// An expression that must have the type `Function` has the type `found`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAFunction {
    pub found: Type,
}

/// Returns an error if `expression` does not have the type `Function`.
fn check_function_type(expression: &Expression) -> Result<(), NotAFunction> {
    match expression.expression_type() {
        Type::Function => Ok(()),
        found => Err(NotAFunction { found }),
    }
}

/// Panics if the function values in the body of `function` do not follow the rules of [`Program`].
fn check_function_values(function: &Function, program: &Program) {
    // The function value set by the `let` of each variable, indexed by its id.
    // `None` for a variable of another type than `Function`, and before its `let`.
    let mut variable_values: Vec<Option<FunctionValue>> = vec![None; function.variable_count()];
    for statement in function.body() {
        match &statement.kind {
            StatementKind::Print(value)
            | StatementKind::Delete(value)
            | StatementKind::Join(value) => {
                function_value(value, function.header(), &variable_values, program);
            }
            StatementKind::Let { variable, value } => {
                let function_value =
                    function_value(value, function.header(), &variable_values, program);
                *variable_values
                    .get_mut(variable.0)
                    .expect(VARIABLE_ID_IN_RANGE) = function_value;
            }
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
                assert_eq!(
                    value.expression_type(),
                    variables[variable.0].variable_type,
                    "the value of a `let` should have the type of its variable"
                );
            }
        }
    }
    assert!(
        let_places.iter().all(Option::is_some),
        "each variable should be set by a `let`"
    );
}

/// The function value of `expression`, or `None` if `expression` does not have the type `Function`.
/// Panics if `expression` does not follow the rules of [`Program`].
/// `header` is the header of the function that contains `expression`.
/// `variable_values` is the function value set by the `let` of each variable,
/// or `None` for a variable of another type than `Function`.
fn function_value(
    expression: &Expression,
    header: &Header,
    variable_values: &[Option<FunctionValue>],
    program: &Program,
) -> Option<FunctionValue> {
    match expression.kind() {
        ExpressionKind::Integer(_) | ExpressionKind::NewSimDevice => None,
        ExpressionKind::Variable(variable) => {
            let value = variable_values.get(variable.0).expect(VARIABLE_ID_IN_RANGE);
            if expression.expression_type() != Type::Function {
                return None;
            }
            Some(value.clone().expect(
                "rules 4 and 7 of `Function` ensure that a variable of type `Function` \
                 is set to a function value before it is read",
            ))
        }
        ExpressionKind::Function(function) => {
            let located_on = program.function(*function).header().located_on().len();
            let places = PlaceSet::new((0..located_on).map(LocatedPlaceId))
                .expect("`Header::new` checks that a function is located on at least one place");
            Some(FunctionValue {
                function: *function,
                places,
            })
        }
        ExpressionKind::Projection { function, place } => {
            let value = function_value(function, header, variable_values, program)
                .expect("an expression of type `Function` should have a function value");
            assert!(
                value.places.contains(*place),
                "a projection should select a place of its function value"
            );
            Some(FunctionValue {
                function: value.function,
                places: PlaceSet::new([*place]).expect("a set of one place is a valid place set"),
            })
        }
        ExpressionKind::NewThread(argument) => {
            check_thread(argument, header, variable_values, program);
            None
        }
    }
}

/// Panics if a thread that runs the function value of `argument`
/// does not follow the rules of [`Program`].
/// The parameters `header`, `variable_values` and `program` are as in [`function_value`].
fn check_thread(
    argument: &Expression,
    header: &Header,
    variable_values: &[Option<FunctionValue>],
    program: &Program,
) {
    assert!(
        matches!(
            header.located_on(),
            [only] if only.place_type == Some(PlaceType::Host)
        ),
        "a function that creates a thread should be located on one place of place type `Host`"
    );
    let value = function_value(argument, header, variable_values, program)
        .expect("an expression of type `Function` should have a function value");
    let place = value
        .places
        .single()
        .expect("a thread should run a function value with exactly one place");
    let place_type = program
        .function(value.function)
        .header()
        .located_place(place)
        .place_type;
    assert!(
        place_type == Some(PlaceType::Thread),
        "a thread should run a part on a place of place type `Thread`"
    );
}

/// A function of the program and some of the places it is located on.
#[derive(Clone)]
struct FunctionValue {
    function: FunctionId,
    /// Places of `function`, not places of the function that contains the expression.
    places: PlaceSet,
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
        ExpressionKind::Integer(_) | ExpressionKind::NewSimDevice | ExpressionKind::Function(_) => {
        }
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
        ExpressionKind::Projection { function, .. } => {
            check_variables_read(function, places, let_places, variables)
        }
        ExpressionKind::NewThread(function) => {
            check_variables_read(function, places, let_places, variables)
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

    /// The function whose id is `function`, as a value.
    fn function_value_of(function: usize) -> Expression {
        Expression::function(FunctionId(function))
    }

    /// The value of `variable`, of type `Function`.
    fn read_function(variable: usize) -> Expression {
        Expression::variable(VariableId(variable), Type::Function)
    }

    /// The function value of `function` with only the place whose id is `place`.
    fn projection(function: Expression, place: usize) -> Expression {
        Expression::projection(function, LocatedPlaceId(place))
            .expect("the function of a test projection should have the type `Function`")
    }

    /// An expression that creates a thread that runs the function value of `function`.
    fn thread_of(function: Expression) -> Expression {
        Expression::new_thread(function)
            .expect("the argument of a test thread should have the type `Function`")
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
            thread_of(function_value_of(0)).expression_type(),
            Type::ThreadHandle
        );
    }

    #[test]
    fn function_has_the_type_function() {
        let expression = function_value_of(1);
        assert_eq!(expression.expression_type(), Type::Function);
        assert_eq!(expression.kind(), &ExpressionKind::Function(FunctionId(1)));
    }

    #[test]
    fn projection_has_the_type_function() {
        assert_eq!(
            projection(function_value_of(1), 0).expression_type(),
            Type::Function
        );
    }

    #[test]
    fn projection_of_an_expression_that_is_not_a_function_is_an_error() {
        assert_eq!(
            Expression::projection(Expression::integer(1), LocatedPlaceId(0)),
            Err(NotAFunction { found: Type::Int })
        );
    }

    #[test]
    fn thread_of_an_expression_that_is_not_a_function_is_an_error() {
        assert_eq!(
            Expression::new_thread(Expression::integer(1)),
            Err(NotAFunction { found: Type::Int })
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
    #[should_panic(expected = "the value of a `let` should have the type of its variable")]
    fn let_with_a_value_of_another_type_than_its_variable_panics() {
        function(
            &["a"],
            vec![on(&[0], let_kind(0, Expression::integer(1)))],
            &[Type::Function],
        );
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
    #[should_panic(expected = "a variable should be set before it is read")]
    fn variable_read_in_a_thread_before_its_let_panics() {
        let body = vec![
            on(&[0], StatementKind::Join(thread_of(read_function(0)))),
            on(&[0], let_kind(0, function_value_of(1))),
        ];
        function(&["a"], body, &[Type::Function]);
    }

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn variable_read_in_a_projection_before_its_let_panics() {
        let body = vec![
            on(&[0], let_kind(1, projection(read_function(0), 0))),
            on(&[0], let_kind(0, function_value_of(1))),
        ];
        function(&["a"], body, &[Type::Function, Type::Function]);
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
    /// of the projection of the function `part_function` on its place 0, and joins it.
    fn spawner(name: &str, located_on: Vec<LocatedPlace>, part_function: usize) -> Function {
        let thread = thread_of(projection(function_value_of(part_function), 0));
        function_with(
            Header::new(name.to_string(), vec![], located_on),
            vec![on(&[0], StatementKind::Join(thread))],
            &[],
        )
    }

    /// A function named `main` located on the host, with the body `body`
    /// and the variables of types `variable_types`. Its statements run on the host.
    fn host_main(body: Vec<StatementKind>, variable_types: &[Type]) -> Function {
        let body = body.into_iter().map(|kind| on(&[0], kind)).collect();
        function_with(Header::on_host("main".to_string()), body, variable_types)
    }

    /// An empty function named `name`, located on one place for each of `place_types`,
    /// of this place type.
    fn empty_function(name: &str, place_types: &[Option<PlaceType>]) -> Function {
        let located_on = place_types
            .iter()
            .enumerate()
            .map(|(i, &place_type)| place(&format!("p{i}"), place_type))
            .collect();
        function_with(
            Header::new(name.to_string(), vec![], located_on),
            vec![],
            &[],
        )
    }

    /// A program of the functions `functions`, whose `main` function is the first one.
    fn program(functions: Vec<Function>) -> Program {
        Program::new(functions, FunctionId(0))
    }

    /// The place type `Thread`, as the place type of a located place.
    const THREAD: Option<PlaceType> = Some(PlaceType::Thread);
    /// The place type `Host`, as the place type of a located place.
    const HOST: Option<PlaceType> = Some(PlaceType::Host);

    #[test]
    fn program_with_a_thread_that_follows_the_rules_is_created() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        let program = program(vec![main, empty_function("f", &[THREAD])]);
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
        program(vec![main]);
    }

    #[test]
    #[should_panic(expected = "a function id should refer to a function of the program")]
    fn unused_function_value_of_a_function_that_does_not_exist_panics() {
        let main = host_main(vec![let_kind(0, function_value_of(1))], &[Type::Function]);
        program(vec![main]);
    }

    #[test]
    #[should_panic(
        expected = "a function that creates a thread should be located on one place of place type `Host`"
    )]
    fn thread_created_outside_the_host_panics() {
        let main = spawner("main", vec![place("a", THREAD)], 1);
        program(vec![main, empty_function("f", &[THREAD])]);
    }

    #[test]
    #[should_panic(expected = "a thread should run a part on a place of place type `Thread`")]
    fn thread_on_a_place_of_place_type_host_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        program(vec![main, empty_function("f", &[HOST])]);
    }

    #[test]
    #[should_panic(expected = "a thread should run a part on a place of place type `Thread`")]
    fn thread_on_a_place_without_place_type_panics() {
        let main = spawner("main", vec![LocatedPlace::host()], 1);
        program(vec![main, empty_function("f", &[None])]);
    }

    #[test]
    fn thread_of_a_function_on_one_place_is_accepted() {
        let main = host_main(
            vec![StatementKind::Join(thread_of(function_value_of(1)))],
            &[],
        );
        let program = program(vec![main, empty_function("f", &[THREAD])]);
        assert_eq!(program.functions().len(), 2);
    }

    #[test]
    fn thread_of_a_function_value_in_a_variable_is_accepted() {
        let main = host_main(
            vec![
                let_kind(0, function_value_of(1)),
                let_kind(1, thread_of(read_function(0))),
            ],
            &[Type::Function, Type::ThreadHandle],
        );
        let program = program(vec![main, empty_function("f", &[THREAD])]);
        assert_eq!(program.functions().len(), 2);
    }

    #[test]
    fn thread_of_a_function_value_copied_to_another_variable_is_accepted() {
        let main = host_main(
            vec![
                let_kind(0, function_value_of(1)),
                let_kind(1, read_function(0)),
                let_kind(2, thread_of(read_function(1))),
            ],
            &[Type::Function, Type::Function, Type::ThreadHandle],
        );
        let program = program(vec![main, empty_function("f", &[THREAD])]);
        assert_eq!(program.functions().len(), 2);
    }

    #[test]
    fn thread_of_a_projection_of_a_variable_is_accepted() {
        let main = host_main(
            vec![
                let_kind(0, function_value_of(1)),
                let_kind(1, thread_of(projection(read_function(0), 1))),
            ],
            &[Type::Function, Type::ThreadHandle],
        );
        let program = program(vec![main, empty_function("pair", &[THREAD, THREAD])]);
        assert_eq!(program.functions().len(), 2);
    }

    #[test]
    #[should_panic(expected = "a thread should run a function value with exactly one place")]
    fn thread_of_a_function_on_two_places_panics() {
        let main = host_main(
            vec![StatementKind::Join(thread_of(function_value_of(1)))],
            &[],
        );
        program(vec![main, empty_function("pair", &[THREAD, THREAD])]);
    }

    #[test]
    #[should_panic(expected = "a thread should run a part on a place of place type `Thread`")]
    fn thread_of_a_variable_whose_function_is_on_a_host_place_panics() {
        let main = host_main(
            vec![
                let_kind(0, function_value_of(1)),
                let_kind(1, thread_of(read_function(0))),
            ],
            &[Type::Function, Type::ThreadHandle],
        );
        program(vec![main, empty_function("f", &[HOST])]);
    }

    #[test]
    #[should_panic(expected = "a projection should select a place of its function value")]
    fn projection_on_a_place_outside_its_function_value_panics() {
        let pair_on_place_0 = projection(function_value_of(1), 0);
        let main = host_main(
            vec![StatementKind::Join(thread_of(projection(
                pair_on_place_0,
                1,
            )))],
            &[],
        );
        program(vec![main, empty_function("pair", &[THREAD, THREAD])]);
    }

    #[test]
    #[should_panic(expected = "a projection should select a place of its function value")]
    fn projection_on_a_place_that_the_function_is_not_located_on_panics() {
        let main = host_main(
            vec![StatementKind::Join(thread_of(projection(
                function_value_of(1),
                1,
            )))],
            &[],
        );
        program(vec![main, empty_function("f", &[THREAD])]);
    }
}
