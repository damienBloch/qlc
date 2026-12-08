//! The interpreter is the last stage. It executes a program from its parts IR.
//!
//! The previous stages check the program, so running it cannot fail.
//!
//! Each thread of the program runs its part on a thread of the computer.
//! What a part prints is kept until its thread is joined,
//! so the output does not depend on when the threads run.

use std::io::Write;
use std::thread::{self, Scope, ScopedJoinHandle};

use crate::parts_ir::{Expression, FunctionId, LocatedPlaceId, Part, Program, Statement};
use crate::places::PlaceSet;

/// Runs the `main` function of `program`, which has only one part.
/// What the program prints is written to `output`.
pub fn run(program: &Program, output: &mut impl Write) {
    let [main] = program.function(program.main()).parts() else {
        panic!("the resolver should ensure that `main` is located on one place");
    };
    // The scope ends when `main` ends, so every thread of the program is finished by then.
    thread::scope(|scope| {
        Runner {
            program,
            scope,
            threads: Threads::default(),
            output,
        }
        .run_part(main);
    });
}

/// Runs parts on one thread of the computer.
struct Runner<'scope, 'env, 'output> {
    program: &'env Program,
    /// Where the threads of the program run.
    scope: &'scope Scope<'scope, 'env>,
    /// The threads that this runner created and that are not joined yet.
    threads: Threads<'scope>,
    /// What the parts print is written here.
    output: &'output mut dyn Write,
}

impl<'scope, 'env> Runner<'scope, 'env, '_> {
    /// Runs `part`.
    fn run_part(&mut self, part: &Part) {
        // The value of each variable, indexed by its id. `None` until the variable is set.
        let mut variables = vec![None; part.variable_count()];
        for statement in part.body() {
            match statement {
                Statement::Print(expression) => match self.evaluate(expression, &variables) {
                    Value::Int(value) => writeln!(self.output, "{value}")
                        .expect("writing the program output should succeed"),
                    _ => panic!("the type checker should ensure that `print` gets an `Int`"),
                },
                Statement::Delete(expression) => match self.evaluate(expression, &variables) {
                    Value::SimDevice => {}
                    _ => panic!("the type checker should ensure that `delete` gets a `SimDevice`"),
                },
                Statement::Join(expression) => match self.evaluate(expression, &variables) {
                    Value::Thread(thread) => self
                        .output
                        .write_all(&self.threads.join(thread))
                        .expect("writing the program output should succeed"),
                    _ => panic!("the type checker should ensure that `join` gets a `ThreadHandle`"),
                },
                Statement::Let { variable, value } => {
                    let value = self.evaluate(value, &variables);
                    *variables.get_mut(variable.0).expect(VARIABLE_ID_IN_RANGE) = Some(value);
                }
            }
        }
    }

    /// Returns the value of `expression`.
    /// `variables` contains the value of each variable of its part, or `None` if it is not set.
    fn evaluate(&mut self, expression: &Expression, variables: &[Option<Value>]) -> Value {
        match expression {
            Expression::Integer(value) => Value::Int(*value),
            Expression::NewSimDevice => Value::SimDevice,
            Expression::Variable(variable) => variables
                .get(variable.0)
                .expect(VARIABLE_ID_IN_RANGE)
                .clone()
                .expect(
                    "`parts_ir::Part::new` should ensure that a variable is set before it is read",
                ),
            Expression::Function(function) => {
                let part_count = self.program.function(*function).parts().len();
                let places = PlaceSet::new((0..part_count).map(LocatedPlaceId)).expect(
                    "`parts_ir::Function::new` should ensure that a function has at least one part",
                );
                Value::Function(FunctionValue {
                    function: *function,
                    places,
                })
            }
            Expression::Projection { function, place } => {
                let value = self.evaluate_function(function, variables);
                assert!(
                    value.places.contains(*place),
                    "the stages before the interpreter should ensure that a projection selects a part of its function value"
                );
                let places = PlaceSet::new([*place])
                    .expect("a set with one place should follow the rules of `PlaceSet`");
                Value::Function(FunctionValue {
                    function: value.function,
                    places,
                })
            }
            Expression::NewThread(argument) => {
                let value = self.evaluate_function(argument, variables);
                let place = value.places.single().expect(
                    "the stages before the interpreter should ensure that a thread runs a function value with one part",
                );
                self.new_thread(value.function, place)
            }
        }
    }

    /// Returns the function value that is the value of `expression`.
    /// `variables` is as in [`Runner::evaluate`].
    fn evaluate_function(
        &mut self,
        expression: &Expression,
        variables: &[Option<Value>],
    ) -> FunctionValue {
        match self.evaluate(expression, variables) {
            Value::Function(value) => value,
            _ => panic!(
                "the stages before the interpreter should ensure that this expression is a function"
            ),
        }
    }

    /// Creates a thread that runs the part of `function` on `place`, and returns this thread.
    fn new_thread(&mut self, function: FunctionId, place: LocatedPlaceId) -> Value {
        let program = self.program;
        let scope = self.scope;
        let part = program.function(function).part(place);
        let handle = scope.spawn(move || {
            let mut part_output = Vec::new();
            // Each thread of the computer has its own runner, with its own output and no thread yet.
            Runner {
                program,
                scope,
                threads: Threads::default(),
                output: &mut part_output,
            }
            .run_part(part);
            part_output
        });
        Value::Thread(self.threads.add(handle))
    }
}

/// A value computed by the program.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Int(i64),
    /// A simulated device.
    SimDevice,
    /// A thread, which is joined once.
    Thread(ThreadId),
    /// A function value.
    Function(FunctionValue),
}

/// A function, with some of its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FunctionValue {
    function: FunctionId,
    /// The places of the parts that the value has.
    /// They are places of `function`, not places of the code that holds the value.
    places: PlaceSet,
}

/// The threads that a [`Runner`] created and that are not joined yet.
#[derive(Default)]
struct Threads<'scope> {
    /// Each thread that is not joined yet, indexed by its [`ThreadId`].
    /// A thread gives what it printed when it is joined.
    handles: Vec<Option<ScopedJoinHandle<'scope, Vec<u8>>>>,
}

impl<'scope> Threads<'scope> {
    /// Adds the thread `handle` and returns its id.
    fn add(&mut self, handle: ScopedJoinHandle<'scope, Vec<u8>>) -> ThreadId {
        self.handles.push(Some(handle));
        ThreadId(self.handles.len() - 1)
    }

    /// Waits for the thread `thread` and returns what it printed.
    fn join(&mut self, thread: ThreadId) -> Vec<u8> {
        let handle = self
            .handles
            .get_mut(thread.0)
            .expect("a thread id should refer to a thread of its runner")
            .take()
            .expect("the linearity checker should ensure that a thread is joined once");
        // A part only panics if qlc has a bug.
        // The panic is raised again here, so that the host reports it.
        handle
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

/// The index of a thread in the [`Threads`] of its [`Runner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThreadId(usize);

const VARIABLE_ID_IN_RANGE: &str = "`parts_ir::Part::new` checks variable ids";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts_ir::{Function, VariableId};

    /// Runs `program` and returns what it printed.
    fn run_to_string(program: &Program) -> String {
        let mut output = Vec::new();
        run(program, &mut output);
        String::from_utf8(output).expect("the output should be UTF-8")
    }

    /// A function named `name` with one part, whose body is `body` and which has `variable_count` variables.
    fn host_function(name: &str, body: Vec<Statement>, variable_count: usize) -> Function {
        let part = Part::new(body, variable_count);
        Function::new(name.to_string(), vec![part])
    }

    /// A program with only a `main` function, as in [`host_function`].
    fn host_program(body: Vec<Statement>, variable_count: usize) -> Program {
        Program::new(
            vec![host_function("main", body, variable_count)],
            FunctionId(0),
        )
    }

    /// A statement that prints the integer `value`.
    fn print(value: i64) -> Statement {
        Statement::Print(Expression::Integer(value))
    }

    /// A statement that prints `variable`.
    fn print_variable(variable: usize) -> Statement {
        Statement::Print(Expression::Variable(VariableId(variable)))
    }

    /// A statement that sets `variable` to the value of `value`.
    fn let_statement(variable: usize, value: Expression) -> Statement {
        Statement::Let {
            variable: VariableId(variable),
            value,
        }
    }

    /// A function named `work` with one part, whose body is `body`.
    fn work_function(body: Vec<Statement>) -> Function {
        let part = Part::new(body, 0);
        Function::new("work".to_string(), vec![part])
    }

    /// The place of the part of the `work` function of [`work_function`].
    const WORK_PLACE: LocatedPlaceId = LocatedPlaceId(0);

    /// The id of the `work` function in [`program_with_work`].
    const WORK: FunctionId = FunctionId(1);

    /// The id of the `pair` function in [`program_with_work`].
    const PAIR: FunctionId = FunctionId(2);

    /// An expression that creates a thread for the part of the `work` function.
    fn new_thread() -> Expression {
        thread(projection(function(WORK), WORK_PLACE))
    }

    /// The function `function`, as a value.
    fn function(function: FunctionId) -> Expression {
        Expression::Function(function)
    }

    /// The value of `function` with only its part on `place`.
    fn projection(function: Expression, place: LocatedPlaceId) -> Expression {
        Expression::Projection {
            function: Box::new(function),
            place,
        }
    }

    /// An expression that creates a thread for the only part of the function value `function`.
    fn thread(function: Expression) -> Expression {
        Expression::NewThread(Box::new(function))
    }

    /// The value of `variable`.
    fn variable(variable: usize) -> Expression {
        Expression::Variable(VariableId(variable))
    }

    /// A statement that joins `variable`.
    fn join_variable(variable: usize) -> Statement {
        Statement::Join(Expression::Variable(VariableId(variable)))
    }

    /// A program whose `main` function has the body `body` and `variable_count` variables.
    /// Its `work` function prints 1 on its only place.
    /// Its `pair` function prints 1 on place 0 and 2 on place 1.
    fn program_with_work(body: Vec<Statement>, variable_count: usize) -> Program {
        let pair = Function::new(
            "pair".to_string(),
            vec![Part::new(vec![print(1)], 0), Part::new(vec![print(2)], 0)],
        );
        Program::new(
            vec![
                host_function("main", body, variable_count),
                work_function(vec![print(1)]),
                pair,
            ],
            FunctionId(0),
        )
    }

    #[test]
    fn thread_prints_when_it_is_joined() {
        let body = vec![
            let_statement(0, new_thread()),
            print(2),
            join_variable(0),
            print(3),
        ];
        assert_eq!(run_to_string(&program_with_work(body, 1)), "2\n1\n3\n");
    }

    #[test]
    fn each_thread_prints_once() {
        let body = vec![
            let_statement(0, new_thread()),
            let_statement(1, new_thread()),
            join_variable(0),
            join_variable(1),
        ];
        assert_eq!(run_to_string(&program_with_work(body, 2)), "1\n1\n");
    }

    #[test]
    fn thread_of_a_function_with_one_part_runs_this_part() {
        let body = vec![Statement::Join(thread(function(WORK)))];
        assert_eq!(run_to_string(&program_with_work(body, 0)), "1\n");
    }

    #[test]
    fn thread_of_a_function_value_in_a_variable_runs_its_part() {
        let body = vec![
            let_statement(0, function(WORK)),
            let_statement(1, thread(variable(0))),
            join_variable(1),
        ];
        assert_eq!(run_to_string(&program_with_work(body, 2)), "1\n");
    }

    #[test]
    fn thread_of_a_projection_runs_the_part_on_its_place() {
        let body = vec![Statement::Join(thread(projection(
            function(PAIR),
            LocatedPlaceId(1),
        )))];
        assert_eq!(run_to_string(&program_with_work(body, 0)), "2\n");
    }

    #[test]
    fn projection_of_a_function_value_in_a_variable_selects_the_part_on_its_place() {
        let body = vec![
            let_statement(0, function(PAIR)),
            let_statement(1, thread(projection(variable(0), LocatedPlaceId(0)))),
            join_variable(1),
        ];
        assert_eq!(run_to_string(&program_with_work(body, 2)), "1\n");
    }

    #[test]
    #[should_panic(
        expected = "the stages before the interpreter should ensure that a thread runs a function value with one part"
    )]
    fn thread_of_a_function_value_with_two_parts_panics() {
        let body = vec![Statement::Join(thread(function(PAIR)))];
        run_to_string(&program_with_work(body, 0));
    }

    #[test]
    #[should_panic(
        expected = "the stages before the interpreter should ensure that a projection selects a part of its function value"
    )]
    fn projection_on_a_place_that_the_function_value_does_not_have_panics() {
        let on_place_0 = projection(function(PAIR), LocatedPlaceId(0));
        let body = vec![Statement::Join(thread(projection(
            on_place_0,
            LocatedPlaceId(1),
        )))];
        run_to_string(&program_with_work(body, 0));
    }

    #[test]
    fn runs_empty_part() {
        assert_eq!(run_to_string(&host_program(vec![], 0)), "");
    }

    #[test]
    fn runs_only_the_main_function() {
        let program = Program::new(
            vec![
                host_function("helper", vec![print(1)], 0),
                host_function("main", vec![print(2)], 0),
            ],
            FunctionId(1),
        );
        assert_eq!(run_to_string(&program), "2\n");
    }

    #[test]
    fn print_writes_the_value_on_its_own_line() {
        assert_eq!(run_to_string(&host_program(vec![print(42)], 0)), "42\n");
    }

    #[test]
    fn statements_run_in_order() {
        let body = vec![print(1), print(i64::MAX), print(0)];
        assert_eq!(
            run_to_string(&host_program(body, 0)),
            "1\n9223372036854775807\n0\n"
        );
    }

    #[test]
    fn print_writes_the_value_of_a_variable() {
        let body = vec![let_statement(0, Expression::Integer(42)), print_variable(0)];
        assert_eq!(run_to_string(&host_program(body, 1)), "42\n");
    }

    #[test]
    fn let_can_copy_another_variable() {
        let body = vec![
            let_statement(0, Expression::Integer(1)),
            let_statement(1, Expression::Variable(VariableId(0))),
            print_variable(0),
            print_variable(1),
        ];
        assert_eq!(run_to_string(&host_program(body, 2)), "1\n1\n");
    }

    #[test]
    fn new_sim_device_can_be_stored_in_a_variable() {
        let body = vec![let_statement(0, Expression::NewSimDevice), print(1)];
        assert_eq!(run_to_string(&host_program(body, 1)), "1\n");
    }

    #[test]
    fn delete_of_a_sim_device_prints_nothing() {
        let body = vec![
            let_statement(0, Expression::NewSimDevice),
            Statement::Delete(Expression::Variable(VariableId(0))),
        ];
        assert_eq!(run_to_string(&host_program(body, 1)), "");
    }
}
