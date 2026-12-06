//! The resolved AST. The resolver produces it and the type checker consumes it.
//!
//! It is the AST of a program whose names have been checked:
//! function names are unique, the `main` function exists,
//! and each variable is defined before it is used.
//! Variables are referred to by a [`VariableId`] instead of their name.
//! A place in a [`Expression::NewThread`] or in a [`Statement::Narrow`] is referred to
//! by a [`LocatedPlaceId`] instead of its name.
//!
//! The body of each function, including the bodies of its blocks, follows these rules about variables:
//!
//! 1. each [`VariableId`] is smaller than the number of variables of the function;
//! 2. each variable is set by exactly one `let`;
//! 3. each variable is set before it is read;
//! 4. a variable set in a [`Statement::Narrow`] is not read after the end of this block.
//!
//! The places of each [`Statement::Narrow`] follow these rules:
//!
//! 1. there is at least one place;
//! 2. no place is listed twice;
//! 3. each place is a place the function is located on.

use std::collections::HashSet;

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

    /// Returns the functions and the id of the `main` function.
    pub fn into_parts(self) -> (Vec<Function>, FunctionId) {
        (self.functions, self.main)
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
    /// The name of each variable, indexed by its [`VariableId`].
    /// It has one entry for each `let` of the function, including the `let`s in blocks.
    /// Several variables can have the same name.
    variable_names: Vec<String>,
}

impl Function {
    /// Creates a function whose variables have the names `variable_names`.
    /// Panics if `body` does not follow the rules of the module documentation.
    pub fn new(header: Header, body: Vec<Statement>, variable_names: Vec<String>) -> Self {
        check_body(&header, &body, variable_names.len());
        Function {
            header,
            body,
            variable_names,
        }
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn body(&self) -> &[Statement] {
        &self.body
    }

    /// The name of each variable of the function, indexed by its [`VariableId`].
    /// Several variables can have the same name.
    pub fn variable_names(&self) -> &[String] {
        &self.variable_names
    }

    /// The number of variables of the function. Their ids are `0..variable_count`.
    pub fn variable_count(&self) -> usize {
        self.variable_names.len()
    }

    /// Returns the header, the body and the names of the variables of the function.
    pub fn into_parts(self) -> (Header, Vec<Statement>, Vec<String>) {
        (self.header, self.body, self.variable_names)
    }
}

/// The header of a function: what another function needs to know to use it.
///
/// It follows these rules:
///
/// 1. the function is located on at least one place;
/// 2. no name is declared twice, in one list or across the generic parameters and the places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    name: String,
    /// The generic parameters of the function.
    /// For now each one is a place that the function mentions but does not run on, given by its name.
    generic_params: Vec<String>,
    /// The places the function runs on, indexed by their [`LocatedPlaceId`].
    located_on: Vec<LocatedPlace>,
}

impl Header {
    /// Panics if the arguments do not follow the rules of [`Header`].
    pub fn new(name: String, generic_params: Vec<String>, located_on: Vec<LocatedPlace>) -> Self {
        assert!(
            !located_on.is_empty(),
            "a function should be located on at least one place"
        );
        let mut names = HashSet::new();
        let all_names = generic_params
            .iter()
            .chain(located_on.iter().map(|place| &place.name));
        for declared in all_names {
            assert!(
                names.insert(declared.as_str()),
                "a header should not declare a name twice"
            );
        }
        Header {
            name,
            generic_params,
            located_on,
        }
    }

    /// The header of a function named `name` with no generic parameters, located on [`LocatedPlace::host`].
    pub fn on_host(name: String) -> Self {
        Header::new(name, vec![], vec![LocatedPlace::host()])
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The generic parameters of the function.
    pub fn generic_params(&self) -> &[String] {
        &self.generic_params
    }

    /// The places the function runs on, indexed by their [`LocatedPlaceId`].
    pub fn located_on(&self) -> &[LocatedPlace] {
        &self.located_on
    }

    /// The place `id`. Panics if the function is not located on such a place.
    pub fn located_place(&self, id: LocatedPlaceId) -> &LocatedPlace {
        self.located_on
            .get(id.0)
            .expect("a located place id should refer to a place the function is located on")
    }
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
        places: Vec<LocatedPlaceId>,
        body: Vec<Statement>,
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
    /// Creates a thread that runs the part of `function` on `place`.
    ///
    /// `place` is one of the places `function` is located on,
    /// not a place of the function that contains the expression.
    NewThread {
        function: FunctionId,
        place: LocatedPlaceId,
    },
}

/// A place that a function runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedPlace {
    /// The name of the place, without the `@`.
    pub name: String,
    /// The place type of the place. `None` means any place type.
    pub place_type: Option<PlaceType>,
}

impl LocatedPlace {
    /// The place named `host`, of place type [`PlaceType::Host`].
    pub fn host() -> Self {
        LocatedPlace {
            name: "host".to_string(),
            place_type: Some(PlaceType::Host),
        }
    }
}

/// The type of a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceType {
    /// The computer that runs qlc.
    Host,
    /// A thread of the computer that runs qlc.
    Thread,
}

/// The index of a function in the functions of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionId(pub usize);

/// The index of a variable in the variables of its function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariableId(pub usize);

/// The index of a place in the places its function is located on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocatedPlaceId(pub usize);

/// Panics if `body` does not follow the rules of the module documentation.
/// `header` is the header of the function and `variable_count` is its number of variables.
fn check_body(header: &Header, body: &[Statement], variable_count: usize) {
    let mut variables = VariableStates {
        is_set: vec![false; variable_count],
        is_visible: vec![false; variable_count],
    };
    check_statements(header, body, &mut variables);
    assert!(
        variables.is_set.iter().all(|&is_set| is_set),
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
/// `header` is the header of the function.
/// `variables` is the state of the variables before `statements`. It is updated to the state after them.
fn check_statements(header: &Header, statements: &[Statement], variables: &mut VariableStates) {
    for statement in statements {
        match statement {
            Statement::Print(value) | Statement::Delete(value) | Statement::Join(value) => {
                check_variables_read(value, variables)
            }
            Statement::Let { variable, value } => {
                check_variables_read(value, variables);
                let is_set = variables
                    .is_set
                    .get_mut(variable.0)
                    .expect(VARIABLE_ID_IN_RANGE);
                assert!(!*is_set, "each variable should be set by only one `let`");
                *is_set = true;
                variables.is_visible[variable.0] = true;
            }
            Statement::Narrow { places, body } => {
                check_block_places(header, places);
                let visible_before_block = variables.is_visible.clone();
                check_statements(header, body, variables);
                variables.is_visible = visible_before_block;
            }
        }
    }
}

/// Panics if `places`, the places of a block, do not follow the rules of the module documentation.
/// `header` is the header of the function.
fn check_block_places(header: &Header, places: &[LocatedPlaceId]) {
    assert!(!places.is_empty(), "a block should have at least one place");
    let mut seen = HashSet::new();
    for &place in places {
        // Panics if the function is not located on `place`.
        header.located_place(place);
        assert!(seen.insert(place), "a block should not list a place twice");
    }
}

/// Panics if `expression` reads a variable that is not set or not visible.
/// `variables` is the state of the variables before `expression`.
fn check_variables_read(expression: &Expression, variables: &VariableStates) {
    match expression {
        Expression::Integer(_) | Expression::NewSimDevice | Expression::NewThread { .. } => {}
        Expression::Variable(variable) => {
            assert!(
                *variables
                    .is_set
                    .get(variable.0)
                    .expect(VARIABLE_ID_IN_RANGE),
                "a variable should be set before it is read"
            );
            assert!(
                variables.is_visible[variable.0],
                "a variable set in a block should not be read after the end of this block"
            );
        }
    }
}

const VARIABLE_ID_IN_RANGE: &str = "variable id should have a name in `variable_names`";

#[cfg(test)]
mod tests {
    use super::*;

    /// A function named `main` located on the host, with the body `body` and `variable_count` variables.
    fn function(body: Vec<Statement>, variable_count: usize) -> Function {
        let variable_names = (0..variable_count).map(|i| format!("v{i}")).collect();
        Function::new(Header::on_host("main".to_string()), body, variable_names)
    }

    /// The header of a function `f` with the generic parameters `generic_params`,
    /// located on places named `located_on`, with no place type.
    fn header(generic_params: &[&str], located_on: &[&str]) -> Header {
        let generic_params = generic_params.iter().map(|name| name.to_string()).collect();
        let located_on = located_on
            .iter()
            .map(|name| LocatedPlace {
                name: name.to_string(),
                place_type: None,
            })
            .collect();
        Header::new("f".to_string(), generic_params, located_on)
    }

    #[test]
    fn header_that_follows_the_rules_is_created() {
        let header = header(&["c"], &["a", "b"]);
        assert_eq!(header.generic_params(), ["c"]);
        assert_eq!(header.located_place(LocatedPlaceId(1)).name, "b");
    }

    #[test]
    #[should_panic(expected = "a function should be located on at least one place")]
    fn header_without_located_place_panics() {
        header(&["c"], &[]);
    }

    #[test]
    #[should_panic(expected = "a header should not declare a name twice")]
    fn header_with_a_name_twice_in_the_generic_params_panics() {
        header(&["c", "c"], &["a"]);
    }

    #[test]
    #[should_panic(expected = "a header should not declare a name twice")]
    fn header_with_a_name_twice_in_the_located_places_panics() {
        header(&[], &["a", "a"]);
    }

    #[test]
    #[should_panic(expected = "a header should not declare a name twice")]
    fn header_with_a_name_in_both_lists_panics() {
        header(&["a"], &["a"]);
    }

    /// A statement that sets `variable` to the integer `value`.
    fn let_integer(variable: usize, value: i64) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value: Expression::Integer(value),
        }
    }

    /// A statement that sets `variable` to the value of `source`.
    fn let_variable(variable: usize, source: usize) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value: Expression::Variable(VariableId(source)),
        }
    }

    /// A statement that prints `variable`.
    fn print_variable(variable: usize) -> Statement {
        Statement::Print(Expression::Variable(VariableId(variable)))
    }

    #[test]
    fn function_that_follows_the_rules_is_created() {
        let body = vec![let_integer(0, 1), let_variable(1, 0), print_variable(1)];
        assert_eq!(function(body, 2).body().len(), 3);
    }

    #[test]
    #[should_panic(expected = "variable id should have a name in `variable_names`")]
    fn let_of_a_variable_out_of_range_panics() {
        function(vec![let_integer(1, 1)], 1);
    }

    #[test]
    #[should_panic(expected = "variable id should have a name in `variable_names`")]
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

    #[test]
    #[should_panic(expected = "a variable should be set before it is read")]
    fn delete_of_a_variable_before_its_let_panics() {
        function(
            vec![
                Statement::Delete(Expression::Variable(VariableId(0))),
                let_integer(0, 1),
            ],
            1,
        );
    }

    /// A function `f` located on the places `a` and `b`, with the body `body` and `variable_count` variables.
    fn function_on_a_and_b(body: Vec<Statement>, variable_count: usize) -> Function {
        let variable_names = (0..variable_count).map(|i| format!("v{i}")).collect();
        Function::new(header(&[], &["a", "b"]), body, variable_names)
    }

    /// A block on the places `places`, given by their ids, with the body `body`.
    fn narrow(places: &[usize], body: Vec<Statement>) -> Statement {
        Statement::Narrow {
            places: places.iter().map(|&place| LocatedPlaceId(place)).collect(),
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
    #[should_panic(expected = "a block should have at least one place")]
    fn block_without_places_panics() {
        function_on_a_and_b(vec![narrow(&[], vec![])], 0);
    }

    #[test]
    #[should_panic(expected = "a block should not list a place twice")]
    fn block_with_a_place_twice_panics() {
        function_on_a_and_b(vec![narrow(&[0, 0], vec![])], 0);
    }

    #[test]
    #[should_panic(
        expected = "a located place id should refer to a place the function is located on"
    )]
    fn block_on_a_place_outside_the_header_panics() {
        function_on_a_and_b(vec![narrow(&[2], vec![])], 0);
    }

    #[test]
    fn variable_count_is_the_number_of_variable_names() {
        assert_eq!(
            function(vec![let_integer(0, 1), let_integer(1, 2)], 2).variable_count(),
            2
        );
    }
}
