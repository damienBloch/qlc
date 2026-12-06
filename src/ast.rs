//! The abstract syntax tree (AST). The parser produces it and the resolver consumes it.

#[derive(Debug, PartialEq, Eq)]
pub struct Program {
    pub functions: Vec<Function>,
}

/// A function without parameters or return type.
/// These will be added when the language supports them.
#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    /// The generic parameters of the function.
    /// For now each one is a place that the function mentions but does not run on.
    /// They are given by their names, without the `@`.
    ///
    /// - `fn f[@a, @b]() {}` gives `["a", "b"]`.
    /// - `fn f[@c]@(a, b)() {}` gives `["c"]`.
    /// - `fn f() {}` gives `[]`.
    pub generic_params: Vec<String>,
    /// The places the function is located on, as written after the `@`.
    ///
    /// - `fn f@(a: Thread, b)() {}` gives
    ///   `Some([LocatedPlace { name: "a", place_type: Some("Thread") }, LocatedPlace { name: "b", place_type: None }])`.
    /// - `fn f[@c]@(a)() {}` gives `Some([LocatedPlace { name: "a", place_type: None }])`.
    /// - `fn f() {}` gives `None`.
    pub located_on: Option<Vec<LocatedPlace>>,
    pub body: Vec<Statement>,
}

/// A place that a function is located on, as written in its header.
#[derive(Debug, PartialEq, Eq)]
pub struct LocatedPlace {
    /// The name of the place.
    ///
    /// - `fn f@(a)() {}` gives `"a"`.
    /// - `fn f@(a: Thread)() {}` gives `"a"`.
    pub name: String,
    /// The name of the place type of the place, as written after the `:`.
    ///
    /// - `fn f@(a: Thread)() {}` gives `Some("Thread")`.
    /// - `fn f@(a)() {}` gives `None`.
    pub place_type: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Statement {
    /// Prints the value of an expression on its own line.
    Print(Expression),
    /// Deletes the device that is the value of an expression.
    Delete(Expression),
    /// Waits for the thread that is the value of an expression.
    Join(Expression),
    /// Defines a variable named `name` and sets it to the value of `value`.
    Let { name: String, value: Expression },
    /// Runs `body` on the places named `places` only.
    /// The places are given by their names, without the `@`.
    ///
    /// - `fn f@(a, b)() { @a { print(1); } }` gives the statement
    ///   `Narrow { places: ["a"], body: [Print(Integer(1))] }`.
    /// - `fn f@(a, b)() { @(a, b) { } }` gives the statement `Narrow { places: ["a", "b"], body: [] }`.
    /// - `fn f@(a, b)() { @(a) { } }` gives the statement `Narrow { places: ["a"], body: [] }`.
    Narrow {
        places: Vec<String>,
        body: Vec<Statement>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Expression {
    /// An integer literal, such as `42`.
    Integer(i64),
    /// The value of the variable named by the identifier.
    Variable(String),
    /// Creates a simulated device.
    NewSimDevice,
    /// Creates a thread that runs the part of the function named `function` on the place named `place`.
    NewThread { function: String, place: String },
}
