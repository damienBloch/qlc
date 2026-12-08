# Language specification

This document specifies the language as it exists today: its syntax and its meaning.
`design.md` describes the language that qlc aims for.

## Programs

A program is one source file. It is a list of functions.

A program is either **rejected** or **run**:

- A program that breaks one of the rules of this document is rejected.
  It does not run, and it prints nothing.
- Otherwise the program runs: the body of its `main` function is executed.

All rules are checked before the program runs, so a program that runs cannot fail.

## Lexical structure

The source text is a sequence of tokens, separated by optional whitespace.
Whitespace is the ASCII space, tab, line feed, form feed and carriage return.
There are no comments.

| Token       | Form                                                                 |
|-------------|----------------------------------------------------------------------|
| keyword     | `fn`, `let`, `print`, `delete`, `sim_device`, `thread`, `join`       |
| identifier  | an ASCII letter or `_`, followed by ASCII letters, digits or `_`; not a keyword |
| integer     | one or more ASCII digits, in base 10                                 |
| punctuation | `(`, `)`, `{`, `}`, `[`, `]`, `;`, `=`, `,`, `@`, `:`                |

- Each token is as long as possible. For example, `letx` is one identifier, not `let` followed by `x`.
- An integer must be at most 9223372036854775807 (2^63 − 1). Leading zeros are allowed.
- Any other character is an error.

## Syntax

```text
program          = function*
function         = "fn" identifier [ generic_params ] [ located_on ] "(" ")" block
generic_params   = "[" generic_param { "," generic_param } "]"
generic_param    = place
located_on       = "@" "(" located_place { "," located_place } ")"
located_place    = identifier [ ":" identifier ]
place            = "@" identifier
block            = "{" statement* "}"
statement        = print | delete | join | let | narrow
print            = "print" "(" expression ")" ";"
delete           = "delete" "(" expression ")" ";"
join             = "join" "(" expression ")" ";"
let              = "let" identifier "=" expression ";"
narrow           = "@" ( identifier | "(" identifier { "," identifier } ")" ) block
expression       = integer | identifier | sim_device | thread
sim_device       = "sim_device" "(" ")"
thread           = "thread" "(" identifier "@" identifier ")"
```

A program that does not follow this grammar is rejected.

## Functions

- A program must have exactly one function named `main`.
- Two functions cannot have the same name.
- Functions have no parameters, and there is no way to call a function.
  The only way to run another function is to create a thread for one of its parts.
  The rules of this document still apply to every function.
- Each function is checked on its own.

## Places

A place is a participant that runs code. `docs/places.md` describes the place system that qlc aims for.

```text
fn hello@(a, b)() { ... }       // declares a and b; runs on a and b
fn work@(a: Thread)() { ... }   // declares a, of place type Thread; runs on a
fn helper[@a]() { ... }         // declares a and host; runs on host
fn main() { ... }               // declares host; runs on host
```

- `@(a, b)` declares the places the function **runs on**.
- `@(a: T)` gives the place `a` the **place type** `T`.
  A place with no `: T` has no place type.
- The place types are `Host`, the computer that runs qlc,
  and `Thread`, a thread of this computer. Any other name is an error.
  `Host` and `Thread` are not keywords.
- `[...]` is the list of the **generic parameters** of the function.
  For now a generic parameter is a place that the function mentions but does not run on.
  So `[@a]` declares a place that the function mentions but does not run on.
- Both lists declare the **place parameters** of the function.
  A name can be declared only once, in one list or across the two lists.
  Two place parameters are always different places.
- A header with no `@(...)` is the same as `@(host: Host)`. It declares one place named `host`,
  of place type `Host`. The function runs on it.
- `host` is not a reserved name. So `fn f@(host)()` declares an ordinary place named `host`,
  with no place type, and `fn f[@host]()` is rejected because it declares `host` twice.
- `main` has no generic parameters and is located on one place of type `Host`.
  So `fn main()` and `fn main@(h: Host)()` are valid, and `fn main@(a)()` is rejected.

Place names are separate from function and variable names.

### Narrowing blocks

A **narrowing block** is a list of statements that only some of the places of a function run.

```text
fn work@(a: Thread, b: Thread)() {
    print(1);                    // a and b run this
    let x = 4;
    @a {                         // only a runs this block
        let d = sim_device();
        delete(d);
        print(x);
    }
    @(a, b) {                    // a and b run this block
        print(3);
    }
}
```

- The **context** of a statement is the list of places that run it.
  The context of the body of a function is the places the function is located on.
  Inside a block, the context is the places of the block.
- `@a { ... }` is a block on one place. `@(a, b) { ... }` is a block on several places.
  `@(a) { ... }` is the same as `@a { ... }`.
- Each place of a block must be a place the function is located on.
  A generic parameter or any other name is an error.
- A block cannot list a place twice.
- The places of a block must be in the context around the block.
  So a block narrows the context to a non-empty subset of it.
  A block with all the places of the context is accepted.
- The order of the places of a block has no meaning.
- The part of a function on a place contains the statements of a block
  only if the place is one of the places of the block.

### Where values are known

A value is known by every place of the context where it is created.
Each of these places has its own copy of the value.
A value of kind Resource cannot be copied.
So a value of kind Resource can only be used in a context of one place.

```text
fn rejected@(a, b)() {
    let d = sim_device();   // rejected: a SimDevice cannot be known by both a and b
    delete(d);
}

fn accepted@(a, b)() {
    @a {
        let d = sim_device();   // accepted: only a knows this SimDevice
        delete(d);
    }
}
```

### Threads

A **part** of a function is its code on one of the places it runs on.
`thread(f@a)` creates a thread that runs the part of the function `f` on its place `a`.

- `f` is a function of the program. It can be defined before or after the `thread` expression.
  Any other name is an error.
- `a` is a place declared in the header of `f`, not in the function that contains the expression.
  A name that the header of `f` does not declare is an error.
  It must be one of the places `f` runs on. Otherwise the program is rejected.
- Only a function located on one place of type `Host` can create a thread.
- `thread(f@a)` runs the part on a thread, so `a` must have the place type `Thread`.
  A place with no place type is rejected.
- The place type `Thread` is not the type `ThreadHandle`, which is the type of the value of `thread(f@a)`.

```text
fn work@(a: Thread)() {
    print(1);
}

fn main() {
    let t = thread(work@a);   // the part of `work` on `a` runs in a thread
    print(2);
    join(t);                  // waits for the thread
}
```

So `main` runs on the host, and the code of a function that runs on other places runs
only in a thread. A function that runs on the host other than `main` never runs.

## Variables

A `let` statement defines a variable and sets it to the value of its expression.

- An identifier in an expression refers to the most recent `let` with that name
  before it whose variable is visible.
  If there is no such `let`, the program is rejected.
- In `let x = e;`, the expression `e` is evaluated before `x` is defined.
  So in `let x = x;`, the `x` on the right refers to an earlier `x`.
- A `let` can reuse the name of an earlier variable. This defines a new variable,
  which shadows the earlier one. The earlier variable still exists, but its name
  now refers to the new variable.
- A variable is visible from its `let` to the end of the block that contains this `let`.
  This block is a narrowing block, or the body of the function.
  So a variable defined before a narrowing block is visible inside it,
  and a variable defined in a narrowing block is not visible after the end of this block.
- A `let` in a narrowing block can shadow a variable defined before the block.
  After the block, the name refers to the earlier variable again.
- Variables of one function are not visible in other functions.

Example of a valid function:

```text
fn main() {
    let x = 1;
    @host {
        let x = 2;      // shadows the first x until the end of the block
        print(x);       // prints 2
    }
    print(x);           // prints 1
}
```

Example of a rejected function:

```text
fn main() {
    @host {
        let y = 1;
    }
    print(y);           // y is not visible after the end of its block
}
```

## Types

Each value has a type. Each type has a kind: **Data** or **Resource**.

| Type           | Kind     | Values                                                    |
|----------------|----------|-----------------------------------------------------------|
| `Int`          | Data     | signed 64-bit integers                                    |
| `SimDevice`    | Resource | simulated devices, which have no operations other than creation and deletion |
| `ThreadHandle` | Resource | handles of threads that run one part of a function        |

The type of each expression:

| Expression    | Type                                   |
|---------------|----------------------------------------|
| integer       | `Int`                                  |
| `sim_device()`| `SimDevice`                            |
| `thread(f@a)` | `ThreadHandle`                         |
| identifier    | the type of the variable it refers to  |

The type of a variable is the type of the expression of its `let`.

The statements accept these types. Any other type is an error.

| Statement   | Type of the expression |
|-------------|------------------------|
| `print(e);` | `Int`                  |
| `delete(e);`| `SimDevice`            |
| `join(e);`  | `ThreadHandle`         |
| `let x = e;`| any type               |

## Resources

A value of kind Resource is used exactly once.

- Reading a variable whose type is of kind Resource **moves** its value.
  For example, `delete(d);` and `let e = d;` both move the value of `d`,
  and `join(t);` moves the value of `t`.
- A variable cannot be read after its value is moved.
- The value of each variable whose type is of kind Resource must be moved
  before the end of its function.

Values of kind Data can be read any number of times, or never.

Example of a valid function:

```text
fn main() {
    let d = sim_device();
    let e = d;      // moves the value of d into e
    delete(e);      // moves the value of e
}
```

Examples of rejected functions:

```text
fn main() {
    let d = sim_device();
    delete(d);
    delete(d);      // d is read after its value is moved
}

fn main() {
    let d = sim_device();
}                   // the value of d is never moved
```

## Execution

The statements of `main` are executed one after the other, in order.
A thread executes the statements of its part in the same way.
The part on a place executes the statements of a narrowing block
only if this place is one of the places of the block.

| Statement     | Effect                                                              |
|---------------|---------------------------------------------------------------------|
| `let x = e;`  | evaluates `e` and sets `x` to its value                             |
| `print(e);`   | evaluates `e` and writes its value in base 10, followed by a line feed, to the output |
| `delete(e);`  | evaluates `e` and deletes the simulated device                      |
| `join(e);`    | evaluates `e` and waits for the thread                              |
| `@(a, b) { ... }` | executes the statements of the block, in order, if the place of the part is `a` or `b`; does nothing otherwise |

| Expression     | Value                                     |
|----------------|-------------------------------------------|
| integer        | the integer                               |
| `sim_device()` | a new simulated device                    |
| `thread(f@a)`  | a new thread that runs the part of `f` on `a` |
| identifier     | the current value of the variable         |

Creating and deleting a simulated device have no visible effect.

A thread runs its part at the same time as the code that created it.
What a thread prints is written to the output when the thread is joined,
so the output of a program does not depend on when its threads run.
