# Architecture

qlc reads one source file and executes it on the host.
The work is split in stages.
Each stage takes the output of the previous stage as input and produces a new representation.

This document describes what exists today. `specification.md` specifies the language as it is today.
`design.md` describes the language and compiler that qlc aims for.

## Stages

```mermaid
flowchart LR
    source["Source text<br/>(String)"]
    tokens["Tokens<br/>(Vec&lt;Token&gt;)"]
    ast["AST<br/>(ast::Program)"]
    rast["Resolved AST<br/>(resolved_ast::Program)"]
    tast["Typed AST<br/>(typed_ast::Program)"]
    placed["Placed IR<br/>(placed_ir::Program)"]
    parts["Parts IR<br/>(parts_ir::Program)"]
    result["Result<br/>(exit code)"]

    source -- "lexer::tokenize" --> tokens
    tokens -- "parser::parse" --> ast
    ast -- "resolver::resolve" --> rast
    rast -- "typechecker::check" --> tast
    tast -- "linearity::check" --> tast
    tast -- "places::place_program" --> placed
    placed -- "projection::project" --> parts
    parts -- "interpreter::run" --> result
```

| Stage        | File                 | Input                   | Output                  |
|--------------|----------------------|-------------------------|-------------------------|
| Lexer        | `src/lexer.rs`       | source text             | `Vec<Token>`            |
| Parser       | `src/parser.rs`      | `&[Token]`              | `ast::Program`          |
| Resolver     | `src/resolver.rs`    | `ast::Program`          | `resolved_ast::Program` |
| Type checker | `src/typechecker.rs` | `resolved_ast::Program` | `typed_ast::Program`    |
| Linearity    | `src/linearity.rs`   | `&typed_ast::Program`   | `()`                    |
| Places       | `src/places/mod.rs`  | `&typed_ast::Program`   | `placed_ir::Program`    |
| Projection   | `src/projection.rs`  | `&placed_ir::Program`   | `parts_ir::Program`     |
| Interpreter  | `src/interpreter.rs` | `&parts_ir::Program`    | `()`                    |

The resolver checks the names of the program: function names must be unique,
there must be a `main` function, and each variable must be defined before it is used.
It builds the `Header` of every function before it resolves any body,
because `thread(f@a)` names a place in the header of `f`.
A header is what another function needs to know to use the function.
The generic parameters (`[@c]`) and the places the function is located on (`@(a, b)`) are two separate lists.
A place the function is located on can have a place type, as in `@(a: Thread)`.
The resolver resolves the place type names `Host` and `Thread`.
They are built-in names, not keywords, so the lexer and the parser see them as identifiers.
A header with no `@(...)` gives one place named `host`, of place type `Host`.
In `thread(f@a)`, the resolved AST refers to the place `a` of `f` by a `LocatedPlaceId`,
its index in the places `f` is located on.
In a narrowing block `@(a, b) { ... }`, the places are looked up in the same way,
in the header of the enclosing function.
A block cannot list a place twice.
The resolved AST stores the places of a block as a `PlaceSet`: a set of at least one place, with no order.
The resolved AST stores which function is `main`.
It refers to each variable by a `VariableId`, its index in its function, instead of its name.
Each function stores the name of each of its variables, indexed by its `VariableId`.
This includes the variables defined in blocks.
Several variables can have the same name. The names are used in error messages.
A variable defined in a block is visible only until the end of this block.
At the end of a block, the resolver restores the names that were visible before the block.

The type checker gives a type to each variable: the type of the value of its `let`.
The typed AST keeps the `Header` of each function.
The typed AST stores the name and the type of each variable of each function, indexed by its `VariableId`.
It also stores the type of each expression, so the later stages do not compute it again.
The types are in `src/types.rs`. Each type has a kind:

- `Data`: a value that can be copied and dropped.
- `Resource`: a value that must be used exactly once. It cannot be copied or dropped.

There are four types:

- `Int`, a 64-bit signed integer, of kind `Data`;
- `SimDevice`, a simulated device, of kind `Resource`;
- `ThreadHandle`, a handle to a thread that runs one part of a function, of kind `Resource`;
- `Function`, a function of the program, of kind `Data`.

The type checker checks that `print` gets an `Int`, `delete` gets a `SimDevice`
and `join` gets a `ThreadHandle`. Otherwise it reports a `TypeError::Mismatch`.

The linearity checker checks how resources are used. It only reads the typed AST.
Reading a variable whose type is of kind `Resource` moves its value,
for example in `delete(d)` or `let e = d;`.
A variable cannot be read after its value is moved.
Otherwise the linearity checker reports a `LinearityError::UseAfterMove`.
The value of each such variable must be moved before the end of its function.
Otherwise the linearity checker reports a `LinearityError::ValueNotUsed`.
So each resource is used exactly once.
The statements of a block are checked as if they were written in place of the block.
A `ThreadHandle` is a resource, so each thread is joined exactly once with no rule of its own.
It is a separate stage from the type checker, so that its algorithm can change
without changing the type checker. For example, branches will need a flow analysis.

The place checker checks where values are known. It reads the typed AST and produces the placed IR.
It tracks the context: the set of places that run a statement.
The context of the body of a function is the places the function is located on.
Inside a block, the context is the places of the block.
Each place of a block must be in the context around the block.
Otherwise the place checker reports a `PlaceError::PlaceOutsideContext`.
A value is known by every place of the context where it is created.
A value of kind `Resource` can only be used in a context of one place,
because such a value cannot be copied to each place.
Otherwise the place checker reports a `PlaceError::ResourceOnSeveralPlaces`.
It also checks the two rules of threads: only a function located on one place of type `Host`
can create a thread (`PlaceError::ThreadOutsideHost`), and the part a thread runs must be on a place
of place type `Thread` (`PlaceError::ThreadPlaceNotThread`).
These two rules depend on the header of the function, not on the context.
The second rule keeps threads out of the parts that threads run.
The placed IR is a program whose places have been checked.
In the placed IR, each statement has the places that run it, as a `PlaceSet`, and there are no blocks.
Each expression of the placed IR has its type, as in the typed AST.
In the placed IR, a function is a value: a function value is a function and some of the places it is located on.
A projection keeps one of these places, and the argument of a thread is an expression.
The place checker turns the `thread(f@a)` of the typed AST into a thread of the function `f` projected on `a`.
`placed_ir::Program::new` computes the function value of each expression to check the rules of projections and threads.
A statement in a block gets the places of the block.

The projection splits each function into **parts**, one for each place the function runs on.
A part is the code of a function that one place runs. A place is a participant that runs code.
The part on a place has the statements that this place runs, in order.
The parts IR refers to functions, variables and places by the same `FunctionId`, `VariableId`
and `LocatedPlaceId` as the placed IR.
The parts of a function are indexed by their `LocatedPlaceId`.
Each part stores its number of variables: the number of variables of the whole function.
The parts IR has the same function, projection and thread expressions as the placed IR.
A projection selects the part of a function value on one place.

The interpreter runs the only part of `main`.
It uses the number of variables of a part to store their values in a `Vec`.
The interpreter also takes an output writer (`&mut impl Write`).
`print` writes to it.
The command line passes stdout, and the unit tests pass a `Vec<u8>` to check the output.
A function value is a function and the places of the parts that the value has.
A projection keeps one of these places.
A thread expression runs the only part of its function value on a thread of the computer
and keeps what the part prints.
A `join` waits for the thread and writes it to the output,
so the output does not depend on when a thread runs.
No thread outlives `main`.
A panic in a part is raised again in the host, so a bug in qlc is still reported.

The AST types are in `src/ast.rs`. They are shared by the parser and the resolver.
The resolved AST types are in `src/resolved_ast.rs`. They are shared by the resolver and the type checker.
The typed AST types are in `src/typed_ast.rs`. They are shared by the type checker, the linearity checker and the place checker.
The placed IR types are in `src/placed_ir.rs`. They are shared by the place checker and the projection.
The parts IR types are in `src/parts_ir.rs`. They are shared by the projection and the interpreter.
Each of these representations has its own types for functions, statements and expressions.
So each stage can store what it finds, and a stage does not depend on the representations of earlier stages.
There are two exceptions:

- The ids `FunctionId`, `VariableId` and `LocatedPlaceId`, and the header types
  `Header`, `LocatedPlace` and `PlaceType`. They are defined in `src/resolved_ast.rs`,
  and the later representations use them too.
- `PlaceSet`. It is defined in `src/places/place_set.rs`, next to the place checker,
  and the resolved AST, the typed AST, the placed IR and the interpreter use it.

Each stage is one public function.
A stage only depends on the types of its input and output.
So the algorithm of a stage can be changed without changing the other stages.

## Errors

Each stage that can fail has its own error type: `LexError`, `ParseError`, `ResolveError`, `TypeError`, `LinearityError` and `PlaceError`.
`src/lib.rs` wraps them in one `Error` type.

There are two kinds of problems:

- **Errors in the user's program.** A stage returns an `Err`.
  As many checks as possible are done before the interpreter, so an error is reported before anything is printed.
  The interpreter cannot fail.
  The command line prints `error: <message>` on stderr and exits with code 1.
- **Bugs in qlc.** The code panics, with `expect` and a reason.
  Features that are not decided yet use `todo!`.
  Each representation checks its rules when it is built, in the constructors of its types.
  For example, `resolved_ast::Function::new` panics if a variable is read before it is set.
  So a bug is found in the stage that builds a wrong representation, not in a later stage.
  The rules of each representation are listed in the documentation of its module or of its types.

## Command line

```mermaid
flowchart TD
    args["qlc &lt;file&gt;"] --> read["Read the file"]
    read --> run["lib::run_source<br/>(all stages)"]
    run -- "Ok" --> ok["exit code 0"]
    run -- "Err" --> err["print error, exit code 1"]
    read -- "cannot read" --> err
```

`src/main.rs` only reads the file and reports the result.
All the language logic is in the library (`src/lib.rs` and the stage modules).

## Language

The syntax and the meaning of the language are in `specification.md`.

## Tests

- **Unit tests** are in each stage module. They test the stage function directly.
- **Integration tests** are in `tests/run_programs.rs`.
  They run the `qlc` binary on the files in `tests/programs/` and check only the exit code, stdout and stderr.
