//! Integration tests. They run the `qlc` binary on the programs in `tests/programs`
//! and only check its exit code and its output.

use std::process::{Command, Output};

/// Runs `qlc` on the file `tests/programs/<name>`.
fn run_program(name: &str) -> Output {
    let path = format!("{}/tests/programs/{name}", env!("CARGO_MANIFEST_DIR"));
    Command::new(env!("CARGO_BIN_EXE_qlc"))
        .arg(path)
        .output()
        .expect("the qlc binary should start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout should be UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr should be UTF-8")
}

/// Checks that the program ran successfully and printed `expected_stdout`.
fn assert_success(output: &Output, expected_stdout: &str) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), expected_stdout);
    assert_eq!(stderr(output), "");
}

/// Checks that qlc reported `message` as an error.
/// The exit code must be exactly 1, because a panic exits with a different code.
fn assert_error(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), "");
    assert_eq!(stderr(output).trim_end(), format!("error: {message}"));
}

#[test]
fn empty_main() {
    assert_success(&run_program("empty_main.ql"), "");
}

#[test]
fn print_integer() {
    assert_success(&run_program("print_integer.ql"), "42\n");
}

#[test]
fn print_several_integers() {
    assert_success(&run_program("print_several_integers.ql"), "1\n2\n3\n");
}

#[test]
fn only_main_runs() {
    assert_success(&run_program("only_main_runs.ql"), "1\n");
}

#[test]
fn variables() {
    assert_success(
        &run_program("variables.ql"),
        "1
1
2
1
",
    );
}

#[test]
fn unknown_variable() {
    assert_error(&run_program("unknown_variable.ql"), "unknown variable `x`");
}

#[test]
fn sim_device_in_a_variable() {
    assert_success(&run_program("sim_device.ql"), "1\n");
}

#[test]
fn print_of_a_sim_device() {
    assert_error(
        &run_program("print_sim_device.ql"),
        "expected a value of type `Int`, found `SimDevice`",
    );
}

#[test]
fn delete_of_an_integer() {
    assert_error(
        &run_program("delete_integer.ql"),
        "expected a value of type `SimDevice`, found `Int`",
    );
}

#[test]
fn use_of_a_deleted_sim_device() {
    assert_error(
        &run_program("delete_twice.ql"),
        "variable `d` is used after its value is moved",
    );
}

#[test]
fn sim_device_not_deleted() {
    assert_error(
        &run_program("sim_device_not_deleted.ql"),
        "the value of variable `d` is never used",
    );
}

#[test]
fn integer_too_large() {
    assert_error(
        &run_program("integer_too_large.ql"),
        "integer `9223372036854775808` is too large",
    );
}

#[test]
fn missing_main() {
    assert_error(&run_program("missing_main.ql"), "no `main` function found");
}

#[test]
fn duplicate_function() {
    assert_error(
        &run_program("duplicate_function.ql"),
        "function `helper` is defined more than once",
    );
}

#[test]
fn syntax_error() {
    assert_error(
        &run_program("missing_closing_brace.ql"),
        "expected `}`, found end of input",
    );
}

#[test]
fn unknown_character() {
    assert_error(
        &run_program("unknown_character.ql"),
        "unexpected character `$`",
    );
}

#[test]
fn missing_file() {
    let output = run_program("does_not_exist.ql");
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).starts_with("error: cannot read"));
}

/// The error for a `main` function whose header is not valid.
const INVALID_MAIN_HEADER: &str = "the `main` function must have no generic parameters \
                                   and be located on one place of type `Host`";

#[test]
fn main_with_generic_params() {
    assert_error(
        &run_program("main_with_place_parameters.ql"),
        INVALID_MAIN_HEADER,
    );
}

#[test]
fn main_on_a_place_without_place_type() {
    assert_error(&run_program("main_on_a_place.ql"), INVALID_MAIN_HEADER);
}

#[test]
fn main_written_on_host() {
    assert_success(&run_program("main_written_on_host.ql"), "1\n");
}

#[test]
fn unknown_place_type() {
    assert_error(
        &run_program("unknown_place_type.ql"),
        "unknown place type `Laser`",
    );
}

#[test]
fn place_declared_twice() {
    assert_error(
        &run_program("place_declared_twice.ql"),
        "place parameter `@a` is declared more than once",
    );
}

#[test]
fn function_on_places() {
    assert_success(&run_program("function_on_places.ql"), "");
}

#[test]
fn sim_device_on_several_places() {
    assert_error(
        &run_program("sim_device_on_several_places.ql"),
        "function `hello` runs on several places, so it cannot use a value of type `SimDevice`, which cannot be copied",
    );
}

#[test]
fn thread_prints_when_it_is_joined() {
    assert_success(&run_program("thread_prints_after_join.ql"), "2\n1\n");
}

#[test]
fn two_threads_run_two_parts_of_one_function() {
    assert_success(&run_program("two_threads.ql"), "1\n1\n");
}

#[test]
fn thread_can_use_a_sim_device() {
    assert_success(&run_program("thread_with_a_sim_device.ql"), "7\n");
}

#[test]
fn thread_not_joined() {
    assert_error(
        &run_program("thread_not_joined.ql"),
        "the value of variable `t` is never used",
    );
}

#[test]
fn thread_joined_twice() {
    assert_error(
        &run_program("join_twice.ql"),
        "variable `t` is used after its value is moved",
    );
}

#[test]
fn thread_of_unknown_function() {
    assert_error(
        &run_program("thread_of_unknown_function.ql"),
        "unknown function `work`",
    );
}

#[test]
fn thread_on_a_place_the_function_does_not_run_on() {
    assert_error(
        &run_program("thread_on_an_unused_place.ql"),
        "function `work` does not run on place `@b`",
    );
}

#[test]
fn thread_on_an_unknown_place() {
    assert_error(
        &run_program("thread_on_an_unknown_place.ql"),
        "unknown place `@host`",
    );
}

#[test]
fn thread_on_a_place_named_host() {
    assert_success(&run_program("thread_on_a_place_named_host.ql"), "1\n");
}

#[test]
fn thread_of_a_host_function() {
    assert_error(
        &run_program("thread_of_a_host_function.ql"),
        "a thread cannot run the part of function `work` on place `@host`, \
         because the place type of `@host` is not `Thread`",
    );
}

#[test]
fn thread_on_a_place_of_place_type_thread() {
    assert_success(&run_program("thread_on_a_thread_place.ql"), "1\n");
}

#[test]
fn thread_on_a_place_of_place_type_host() {
    assert_error(
        &run_program("thread_on_a_host_place.ql"),
        "a thread cannot run the part of function `work` on place `@a`, \
         because the place type of `@a` is not `Thread`",
    );
}

#[test]
fn thread_on_a_place_without_place_type() {
    assert_error(
        &run_program("thread_on_a_place_without_place_type.ql"),
        "a thread cannot run the part of function `work` on place `@a`, \
         because the place type of `@a` is not `Thread`",
    );
}

#[test]
fn thread_created_outside_the_host() {
    assert_error(
        &run_program("thread_outside_the_host.ql"),
        "function `spawner` does not run on the host, so it cannot create a thread",
    );
}

#[test]
fn narrowing_block() {
    assert_success(&run_program("narrowing_block.ql"), "1\n4\n3\n1\n3\n");
}

#[test]
fn narrowing_block_on_host() {
    assert_success(&run_program("narrowing_block_on_host.ql"), "2\n1\n");
}

#[test]
fn variable_used_after_its_block() {
    assert_error(
        &run_program("variable_used_after_its_block.ql"),
        "unknown variable `x`",
    );
}

#[test]
fn block_on_an_unknown_place() {
    assert_error(
        &run_program("block_on_an_unknown_place.ql"),
        "unknown place `@a`",
    );
}

#[test]
fn block_on_a_generic_param() {
    assert_error(
        &run_program("block_on_a_generic_param.ql"),
        "function `work` does not run on place `@c`",
    );
}

#[test]
fn block_with_a_place_twice() {
    assert_error(
        &run_program("block_with_a_place_twice.ql"),
        "place `@a` is listed more than once in a block",
    );
}

#[test]
fn block_outside_its_context() {
    assert_error(
        &run_program("block_outside_its_context.ql"),
        "in function `work`, a block is on place `@b`, which is not a place of the code around it",
    );
}

#[test]
fn sim_device_in_a_block_not_deleted() {
    assert_error(
        &run_program("sim_device_in_a_block_not_deleted.ql"),
        "the value of variable `d` is never used",
    );
}

#[test]
fn sim_device_in_a_block_on_several_places() {
    assert_error(
        &run_program("sim_device_in_a_block_on_several_places.ql"),
        "function `work` runs on several places, so it cannot use a value of type `SimDevice`, which cannot be copied",
    );
}
