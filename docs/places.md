# Place system: specification (draft)

Status: design draft, 2026-12-06.

This document specifies where values are known, where code runs, and how a
function that runs on several places is split into one part per place.
Timeline constructs (`wait`, durations, parallel branches) are specified
elsewhere. They appear here only where they interact with places.

Items marked **(open)** are not settled. `places-open-points.md` lists them as
numbered open points. `places-rejected-alternatives.md` lists the alternatives
that were rejected.

## 1. Concepts

| Term | Meaning | Section |
|---|---|---|
| Place | A static name for a participant. It is a role, not a physical device. | 6.1 |
| `host` | The place of a function with no `@(...)`. | 5.1 |
| Place type | The type of a place, written after its colon: `p: T`. It gives the operations of the place. | 6.2 |
| Device interface | An interface that place types satisfy. | 6.2 |
| Located | A value is located on the places where it has a part. A function is located on the places it runs on. | 3, 5.1 |
| Context | The places that run a piece of code. | 5.3 |
| Shared call | A call where several places each run their own copy of a function. | 5.4 |
| Placement | The places of the caller that one copy of a callee runs on. | 5.4 |
| Part | The code of a function on one of its places. | 9 |

Two syntactic families never mix:

- `@` says where a thing is located. `Int@a`, `Shot@(a, c)` and `shot@(a, c)`
  all read "this thing, located on these places".
- `[...]` declares and passes the generic parameters that an item is not
  located on: types, and places that the item only mentions.

## 2. Syntax

```
place         = "@" ident
shared        = place | "@{" ident { "," ident } "}"
located       = place | "@(" ident { "," ident } ")"

located_decl  = "@(" place_decl { "," place_decl } ")"
place_decl    = ident [ ":" device ]
device        = type | bounds

type          = path [ generic_args ] [ shared | located ]
              | "fn" [ located ] "(" [ types ] ")" [ "->" type ]

generic_param = place [ ":" device ] | ident [ ":" bounds ]
generic_arg   = place | type

fn_decl       = "fn" ident [ generic_params ] [ located_decl ]
                "(" [ params ] ")" [ "->" type ] ( block | ";" )
struct_decl   = "struct" ident [ generic_params ] [ located_decl ]
                "{" [ fields ] "}"
call          = expr [ generic_args ] [ shared | located ] "(" [ args ] ")"
narrow_block  = located block
device_op     = place "." ident "(" [ args ] ")"
projection    = expr ".@" ident
```

- `@{a, b}` is a set: the same thing at every listed place.
- `@(a, b)` is an ordered tuple: one thing with a different part at each place.
- With one place the two coincide: `@a`.
- `located_decl` is used in a header. It declares the places that the item is
  located on (section 6.1).
- `device` is a type or a list of interfaces. Name resolution decides which
  one a name is.
- A place is listed at most once in `@{...}`, in `@(...)` and in a generic
  argument list (section 6.1).
- A `fn_decl` that ends with `;` has no body in the language (section 7).

## 3. Values

| Form | Meaning |
|---|---|
| `T@a` | Local: known on `a` only. |
| `T@{a, b}` | Shared: one value, with an identical copy on each place. |
| `S@(a, b)` | Distributed: one value of a located struct `S`, with a different part on each place (section 4). |

- A leaf type (`Int`, `Bool`, `Time`) is local or shared. `Int@(a, b)` is not a type.
- A shared value coerces to any non-empty subset of its places. Nothing coerces
  to a larger set (section 7).
- A type takes at most one `@`. `Shot@(a, b)@c` is an error.

## 4. Structs

A struct is place-free or located. Its header says which.

**Place-free.** The header has no `@(...)`. The struct behaves like a leaf type
and receives its place where it is used. No field has a place.

```
struct Point { x: Float, y: Float }
// uses: Point@b, Point@{a, b}
```

**Located.** The header has `@(...)`. A value has a part on each place of the
header.

```
struct Shot@(seq, det) {
  tries:  Int@seq,
  counts: Int@det,
  max:    Int,           // Int@{seq, det}
}
// use: Shot@(a, c)

struct Pair[T]@(p, q) {
  left:  T@p,
  right: T@q,
}
// use: Pair[Int]@(a, b)
```

- The header gives the context of the fields. A field with no place is known on
  every place of the header (section 5.3).
- The place of a field is one of the places of the header.
- A use gives the places by position: `Shot@(a, c)` binds `seq` to `a` and
  `det` to `c`. The places are always written in full. Use a type alias to
  avoid repetition: `type Counts = Shot@(seq, det);`
- For any type, `knows(T)` is the intersection of the places of its leaves and
  `spans(T)` is their union. A value can be computed with or branched on only
  by places in `knows`.
- `S@(...).@p` on a located struct is its projection: the struct
  restricted to the fields known on `p` (section 9).

## 5. Functions

### 5.1 Where a function runs

```
fn main() { ... }                                    // host
fn atom@(det: Counter)(t: Time) -> Bool { ... }      // one place
fn shot@(seq: Pulser, det: Counter)(max: Int) -> Shot@(seq, det)
```

- A function runs on the places of its `@(...)`.
- A function with no `@(...)` runs on the host. Its header is short for
  `@(host: Host)`: it declares one place named `host`, of the built-in place
  type `Host`.
- The name `host` is not reserved. `fn f@(host)` declares an ordinary place
  named `host`, of any place type.

### 5.2 Function types

```
fn@det(Time) -> Bool
fn@(a, c)(Int) -> Shot@(a, c)
```

The place after `fn` says where the function runs. A postfix place on the whole
type says where the function value is known:
`(fn@det(Time) -> Bool)@{seq, det}`.

### 5.3 Context and defaults

Inside a body, the context is the set of places on the nearest enclosing `@`:

| Position | Context |
|---|---|
| Body of a host function | `{host}` |
| Body of `fn f@(a, b)` | `{a, b}` |
| Fields of `struct S@(a, b)` | `{a, b}` |
| Inside `@b { ... }` within a function body | `{b}` (must be a subset of the enclosing context) |

Defaults, all readable from the item's own header:

1. An unannotated leaf or place-free struct type is known by every place of the
   context: `x: Int` in `fn f@(a, b)` means `x: Int@{a, b}`.
2. A bare function type `fn(...)` means a function running on the context.
3. Local bindings take their places from the right-hand side.
4. Signatures are never inferred from bodies.

There is no default for a located struct type. Its places are always written,
because their order matters.

### 5.4 Calls

```
shot@(a, c)(5)        // shot running on a and c
atom@det(20us)        // atom running on det
bright(n)             // the places are inferred from n
bright@{a, b}(n)      // one copy of bright on a, one copy on b
```

A call runs one or more *copies* of the callee. Each copy has a *placement*
`σ`, which gives one place of the caller to each place the callee runs on.
Most calls have one copy. A shared call has several copies, and each copy
runs on its own place.

A call is handled in two steps:

1. **Inference** gives the placements and the type of the call. It reads only
   the written places and the arguments, never the use of the result
   (open point 22).
2. **Checks** accept or reject the placements. They never choose them.

**Notation.**

- The callee is `g@(q1: T1, ..., qn: Tn)(x1: A1, ..., xk: Ak) -> R`.
- `C` is the context of the call.
- `K(e)` is the set of places of `C` that know `e` (section 8).
- A placement `σ` gives one place `σ(qi)` to each `qi`.
- After the defaults of section 5.3, each type of the signature has one of
  two forms:
  - `B@P`: a leaf type or a place-free struct `B`, known on the places `P`.
  - `N@(p1, ..., pj)`: a located struct `N`, on these places by position. A
    function type `fn@(p1, ..., pj)(...)` counts as this form. The places
    where a function value is known give nothing yet **(open)**
    (open point 23).

**Shared calls.** `g` is *shareable* if it runs on one place and each type of
its signature is `B@{q1}` with `B` of kind Data (`specification.md`). A call
with several placements is a *shared* call. Its copies get the same
arguments, so the result is a shared value. This relies on rules that are
**(open)** (open point 20).

**Step 1: inference.** The arguments give clues. The written places and the
clues give the placements. Then the placements give the type of the call.

*Clues.* A parameter type names places of the callee. Its argument is a value
of the caller, so it is tied to places of the caller. Comparing the two gives
a clue: it limits the places of the caller that a placement `σ` can give to a
place of the callee. There are two kinds of clue.

A **Known clue** comes from a parameter of type `B@P`. The callee expects a
value that the places `P` know. So a placement can give to a place of `P`
only a place that knows the argument `e`: `σ(p) ∈ K(e)` for each `p` in `P`.

```
fn bright@(q)(n: Int) -> Bool    // the parameter n is Int@{q}

bright(xa)    // xa is known on a only:   σ(q) is a
bright(n)     // n is known on a and b:   σ(q) is a or b
```

A **Position clue** comes from a parameter of type `N@(p1, ..., pj)`. The
argument has type `N@(a1, ..., aj)`. The two lists match by position:
`σ(pl) = al` for each `l`.

```
fn show@(q, r)(s: Shot@(q, r))

show(s)       // s is Shot@(b, a):   σ(q) = b and σ(r) = a
```

A located type nested in a parameter type also gives a Position clue.

A clue does not choose a placement. The rules below read the clues to choose
the placements, and check 4 then verifies every clue.

*Placements.* The rules depend on the form of the call:

| Rule | Applies when | Gives |
|---|---|---|
| Written | the call is `g@(p1, ..., pn)(...)` | one placement, with `σ(qi) = pi` |
| Written set | the call is `g@{p1, ..., pj}(...)` and `n = 1` | one placement for each `pl`, with `σ(q1) = pl` |
| Set | the call writes no place and `n = 1` | one placement for each place `p` of `C` such that every clue holds with `σ(q1) = p` |
| Position | the call writes no place and `n > 1`; a Position clue is `σ(qi) = a` | `σ(qi) = a` |
| One place | the call writes no place and `n > 1`; a Known clue has `P = {qi}` and `K(e) = {a}` | `σ(qi) = a` |

- `g@(...)` must list exactly `n` places, and `g@{...}` needs `n = 1`.
- A call with `n > 1` has one placement. If no rule gives a `σ(qi)`, the call
  is rejected and its places must be written.
- If rule Set gives no placement, the call is rejected.
- With no argument, rule Set gives one placement for each place of `C`. A
  literal is known on the whole context, so it does not remove a placement
  (open point 21).
- There is no search. If two clues disagree, check 4 rejects the call.
- The context never chooses which function `g` is (section 11).
- A place of `[...]` (section 6.1) gets the same place in every placement. It
  is written at the call, or a Position clue gives it.

*Type of the call.* It is `R` with its places replaced through the
placements.

- `B@P` becomes `B` known on the places `σ(p)`, for each `p` in `P` and each
  placement `σ`. These places are `K` of the call.
- `N@(p1, ..., pj)` becomes `N@(σ(p1), ..., σ(pj))`. Such a call has one
  placement, because a shareable function has no such result.

The places that the placements give act during the call. The other places of
`C` rest.

**Step 2: checks.** Checks 1 to 4 apply to each placement `σ`. Check 5 applies
to the call.

1. `σ(qi) ∈ C` for each `i`.
2. `σ(qi) ≠ σ(qj)` for `i ≠ j`.
3. `σ(qi)` satisfies `qi: Ti` for each `i`. Only the declaration of `σ(qi)` in
   the header of the caller is used. A `qi` with no colon accepts any place.
   A place with no colon is accepted only by a `qi` with no colon.
4. Every clue holds for `σ`.
5. The call has one placement, or `g` is shareable.

Check 3 applies to each placement separately. So the copies of a shared call
can run on places of different place types when `T1` is an interface.

**Body and bindings.**

- The body of `g` is checked once, under what its header states: the context
  is `{q1, ..., qn}`, the places are pairwise different, and each `qi` has
  `Ti`. Checks 1 to 3 establish this for each placement. So a call never
  checks the body of `g` again.
- A binding `let f = g@(p1, ..., pn);` fixes one placement. Checks 2 and 3 run
  at the binding. Checks 1 and 4 run at each call of `f`, because the context
  of a call can be narrower than the context of the binding.

**Examples.** Each comment names the rule that gives the placements, or the
check that rejects the call.

```
fn g@(q)() { ... }
fn h@(q, r)() { ... }
fn bright@(q)(n: Int) -> Bool { ... }                  // shareable
fn make@(q)() -> SimDevice { ... }                     // not shareable
fn pair@(q, r)(x: Int@q, y: Int@r) -> Int@q { ... }
fn show@(q, r)(s: Shot@(q, r)) { ... }

// n is Int@{a, b}
fn f@(a, b)(xa: Int@a, xb: Int@b, n: Int, s: Shot@(b, a)) {
  // callee with one place
  bright(xa);             // Set: one copy on a, result Bool@a
  bright(n);              // Set: two copies, on a and on b, result Bool@{a, b}
  g();                    // Set: two copies, on a and on b
  g@b();                  // Written: one copy on b, a rests
  @a { g@b(); }           // rejected by check 1
  bright@{a, b}(xa);      // rejected by check 4: b does not know xa
  delete(make());         // rejected by check 5: SimDevice is of kind Resource
  @a { delete(make()); }  // Set: one copy on a

  // callee with several places
  pair(xa, xb);           // One place: σ(q) = a, σ(r) = b
  show(s);                // Position: σ(q) = b, σ(r) = a
  h();                    // rejected: no rule gives σ(q) or σ(r)
  h@(b, a)();             // Written: σ(q) = b, σ(r) = a
  h@(a, a)();             // rejected by check 2
  pair@(a, b)(xb, xa);    // rejected by check 4: a does not know xb
}
```

Two consequences of these rules are **(open)** (open point 17).

## 6. Generic parameters

### 6.1 The two lists

```
struct Pair[T]@(p, q) { ... }
fn ping@(p: Pulser, q: Pulser)(n: Int)
fn echo[T: Arith]@(p: T, q: T)(n: Int)
fn parts[@a: Pulser, @c: Counter](f: fn@(a, c)(Int))
struct Route[@far]@(a: Pulser, b: Pulser) { ... }
```

An item is generic in every place and type that its header declares. A header
has two lists:

| List | Declares |
|---|---|
| `@(p: T)` | A place that the item is generic in and located on. |
| `[@p: T]` | A place that the item is generic in and not located on. |
| `[T: I]` | A type. |

- Each place is declared once, in one list. `fn f[@p]@(p)` is an error.
- A place of `@(...)` can be used anywhere a place can: after `@`, as a place
  argument of another type, or in a function type.
- An item with no `@(...)` has all its places in `[...]`. This is the case of
  host code that is generic in places (section 10).

**Order.** A header is read from left to right, and `[...]` comes before
`@(...)`. A parameter can be used only in the declarations after it.

- A place of `@(...)` can use a parameter of `[...]`, as `T` in
  `[T: Arith]@(p: T, q: T)`.
- A parameter of `[...]` cannot refer to a place of `@(...)`.
- A constraint between the two is written on the place of `@(...)`. For
  example, "the device of `p` supports `T`" is `[T]@(p: Support[T])`.

**Arguments.** A use passes each place in the list that declared it:
`Route[@c]@(x, y)`. Inside each list, arguments are
matched by position. A type parameter that occurs only as a place type is not
written; the places give it. So `echo@(a, b)(5)` is complete.

**Distinct places.** All place parameters in scope are pairwise distinct
places. The rule covers both lists.

- Inside the item, two place parameters are never the same place.
- At each use, the place arguments are pairwise different. `ping@(a, b)` is
  accepted. `ping@(a, a)` is rejected. In `Route[@c]@(x, y)`, the three places
  differ.
- The rule applies after inference. An inference that gives the same place to
  two place parameters is rejected.
- A written place argument is a name, so this check compares names. The names
  are place parameters in scope at the use, and these are distinct by the same
  rule. Nothing is written in the signature.
- At the outermost host call no place parameter is in scope. The place
  arguments are then fresh roles, one for each place parameter
  (open point 4).
- `host` cannot be a place argument **(open)**. So a place parameter is never
  `host`.
- The rule is about roles. Two distinct places can still be played by the
  same hardware (section 10).

The rule is needed where the meaning depends on a place not being another
place. For example, with `p = q` the type of `f.@p` computed from the header
of `f` would be wrong.

- A part drops the parameters known only elsewhere (section 9).
- The projection of a struct keeps only the fields known on one place
  (section 4).
- The other places rest during a narrowing block (section 8, rule 11).

### 6.2 Place types and device interfaces

```
interface Pulser: Branch {
  fn pulse(ch: Chan, t: Time);
}
interface Counter: Branch {
  fn count(t: Time) -> Int;
}
```

- A place type is a type. Libraries and back ends provide the place types.
  The language defines only `Host` (section 5.1). Whether a place type has
  values is left to its provider.
- A device interface lists operations (`Pulser`, `Counter`) or is a
  capability (`Branch`, `Arith`). Run-time control flow requires `Branch` on
  every place that acts inside it.
- A place satisfies an interface if its place type does.
- A device operation is written with the place as receiver:
  `@seq.pulse(mot, 5ms)` **(open)**. It is looked up in the declared place
  type of that place, or in its interface.

The colon of a place gives its place type:

| Declaration | Meaning |
|---|---|
| `p: T`, where `T` is a type | `p` has place type `T`. `T` is a named place type or a type parameter. |
| `p: I`, where `I` is an interface | `p` has some place type that satisfies `I`. It is short for `[T: I]@(p: T)` with an unnamed `T`. |
| `p` | `p` has any place type. |

- Two places declared with the same type have the same place type. Two places
  declared with the same interface can have different place types.
- The provider of a name such as `Pulser` decides whether it is a place type
  or an interface. The language does not. `p: Pulser` is valid in both cases,
  with the two meanings of the table.
- A type parameter used as a place type must be a place type. How this is
  declared is **(open)**.
- No place rule depends on two places having the same place type: `Int@p` and
  `Int@q` stay different types. The same place type matters for lowering and
  for library code.

A type parameter used as a place type is solved in one of two passes:

- If it occurs only as a place type, the place pass solves it. The declared
  place type of the place argument gives the type argument.
- If it also occurs in a value type, the type pass solves it. The place pass
  then checks that the place arguments have this place type.

### 6.3 Supported types

A device does not support every type. `Support[T]` is a device interface: a
place that satisfies it can hold values of type `T`.

**Implicit requirements.** A requirement is implicit only when the item's own
header already states it. The header of a function is its signature. The
header of a struct includes its fields.

- A type `T` placed on `p` in the header requires `p: Support[T]`.
  `T@{p, q}` requires it of `p` and of `q`.
- A located type `S@(...)` in the header requires `p: Support[S@(...).@p]` for
  each of its places `p`.

```
fn f@(p)(x: Float) -> Int                     // p: Support[Float], p: Support[Int]
fn h@(p, q)(s: Shot@(p, q))                   // p: Support[Shot@(p, q).@p], same for q

struct Shot@(seq, det) {
  tries:  Int@seq,                            // seq: Support[Int]
  counts: Float@det,                          // det: Support[Float]
}
```

**Explicit requirements.** A type that is used only in a function body is not
in the header. It needs a written bound:

```
fn g@(p: Support[Float])(n: Int) -> Int {
  let y = 1.5;
  ...
}
```

**Structs.** `Support` of a struct follows from its fields. Nothing is
declared for it.

- A place satisfies `Support[S@(...).@p]` if it supports every field of `S`
  that is known on `p`.
- A place satisfies `Support[P]` for a place-free struct `P` if it supports
  every field of `P`.
- For a type parameter, the requirement stays symbolic. In `Pair[T]@(p, q)`,
  the field `left: T@p` requires `p: Support[T]`, which each use checks.

A use checks these requirements with the other bounds (section 8, rule 6).

## 7. Functions with a back-end body

A function can be declared with no body. Its signature is written in the
language and is trusted. A back end provides its code for each place type.

```
fn send[T]@(s: Send[T], t: Receive[T])(x: T@s) -> T@{s, t};
```

- This is the same mechanism as a device operation, for a function that can
  run on several places.
- It is the only way knowledge moves between places. A function written in the
  language cannot return a value that more places know than its arguments
  allow (section 8).
- The language defines no link and no crossing. A crossing such as `send`, and
  `sync` for time, are library functions of this kind. Their bounds say which
  devices can take part: a device with no `Receive[T]` cannot get a value
  during execution.
- Such a function is called like any other function. It is never inserted
  implicitly.
- Such a function declares its duration **(open)**, so that the time rules of
  section 8 apply to a call.

## 8. Place rules

`K(e)` is the set of places that know `e`. `C` is the current context.

| # | Construct | Rule |
|---|---|---|
| 1 | Literal, constant | `K = C` |
| 2 | Variable `x` | `K = K(x) ∩ C`; empty is an error |
| 3 | Field access `s.f` | `K` = the places of the field that are in `C`; empty is an error |
| 4 | Built-in operator | `K` = intersection of the operands' `K`; empty is an error. Each place computes its own copy. |
| 5 | Device op `@d.op(args)` | `d ∈ C`; `d ∈ K(arg)` for each argument; result `K = {d}` |
| 6 | Call `g@(...)(args)` | the checks of section 5.4 hold, with the places of `[...]` included in checks 2 and 3; the bounds of `g` hold |
| 7 | Call of a function with a back-end body | as rule 6; the result has the `K` that the signature declares, which can be larger than the `K` of the arguments |
| 8 | `let x = e` | `K(x) = K(e)` |
| 9 | Assignment `x = e` | `K(e) ⊇ K(x)` |
| 10 | `if c`, `while c`, `match c` | every place that acts in the body must be in `K(c)` and satisfy `Branch` |
| 11 | Narrowing `@x { }` | `x ⊆ C`; inside, the context is `x`; other places rest for the block's duration |

A place *acts* in a region if the region contains a device operation on it or
a call to a function that runs on it.

**Values and bindings.** Rules 2, 8 and 9 are for local and shared values
(section 3). For these values, `K(e)` is a non-empty subset of `C`. A
distributed value is **(open)** (open point 19).

- A read gives only the places of the context (rule 2). In
  `@a { let y = x; }` with `x` known on `{a, b}`, `K(y) = {a}`, because `b`
  does not run this `let`.
- A `let` gives the variable only to the places of `K(e)` (rule 8). An
  annotation may shrink `K(x)` **(open)** (open point 18).
- An assignment to `x` is accepted only where `C ⊇ K(x)`, because
  `K(e) ⊆ C`. So a narrowing block cannot assign a variable that more places
  know, and the copies of a shared value stay identical.
- A built-in statement that every place of `C` runs requires `K(e) = C`.
- A value that cannot be copied requires `|K(e)| = 1`.

`specification.md` gives these statements and these values. In its language
every expression has `K = C`, so only the check on values that cannot be
copied can fail.

**Time.** The current time `now` is a value with its own `K`.

- A statement of statically known duration leaves `K(now)` unchanged.
- After a branch or loop on `c`, `K(now)` becomes `K(now) ∩ K(c)`, unless all
  arms have the same static duration.
- A place may act only if it is in `K(now)`.
- A function with a back-end body can restore a shared `now`. A library
  provides it, for example `sync`.

**Calls across contexts.**

- Device code cannot call a host function.
- Host code cannot call a device function **(open)**. It can only take its
  parts (section 9) and pass them to library code (section 10).
- A shareable function can be called on several places of the context. Each
  place runs its own copy. This is a shared call (section 5.4).

Open point 17 describes the second rule.

## 9. Projection

```
shot.@det              // named function; det is a place of its header
let f = shot@(a, c);
f.@a                   // binding
ping@(a, b).@a         // after the places are given
```

- `f.@p` is the part of `f` that runs on `p`. `p` must be one of the
  places `f` runs on.
- The spelling `.@` is **(open)**. It reads as the selection of the part
  named by a place. It cannot be confused with `f@p`, which gives the place
  that `f` is located on.
- A distributed function value carries one compiled part per place, so
  projection of a binding is a field selection and works for functions chosen
  at run time. Projection itself happens at compilation.
- Type of a part, for
  `fn shot@(seq: Pulser, det: Counter)(max: Int) -> Shot@(seq, det)`:
  `shot.@det : fn@det(max: Int) -> Shot@(seq, det).@det`.
  - Shared parameters stay, known on `det` only.
  - Parameters known only elsewhere disappear.
  - The result is restricted to `det` (section 4).
  - Waits are kept, so parts stay aligned in time.
- A part contains its own side of each call to a function that runs on
  several places. It cannot be called from device code; parts are values for
  the host.

## 10. Host side

Places are never concrete. The language does not define which hardware plays a
role. Library code decides this at run time, and sends each part to its
hardware. The back end gives only the primitive that sends one part. A value
that refers to hardware is an ordinary value, of a type that the library
defines.

For such a library, the language provides so far:

- A part is a host value (section 9).
- Host code can be generic in places. It declares them in `[...]`, because it
  does not run on them. So a library function can take a distributed function
  and project it:

```
fn parts[@a: Pulser, @c: Counter](
  f: fn@(a, c)(Int) -> Shot@(a, c),
) {
  let pa = f.@a;
  let pc = f.@c;
}
```

- The place type of a place parameter restricts the parts that a function
  accepts. A function that takes a part on `@p: Counter` rejects
  `f.@a` above, because `a` is not known to be a `Counter`.

On the host, places appear only in generic lists, in types, and in projections.

Not checked by the language:

- which hardware plays a role;
- whether two places are played by the same hardware;
- whether every part is sent to the hardware exactly once;
- whether the hardware is connected as the library functions assume.

Library code can check these at run time. What the language still lacks for
such a library is listed in open point 6.

## 11. Compiler passes

1. Name resolution.
2. Type checking, with places ignored (`Int@a` and `Int@b` are both `Int`).
3. Place pass: apply defaults, infer `K`, place arguments and the type
   parameters that occur only as place types, check section 8 and the
   distinctness and place types of place arguments (sections 6.1 and 6.2).
4. Projection.
5. Lowering per place type.

Resolution never depends on the enclosing places. The one place-related lookup
is a device operation, which uses the declared place type of the place written
in the expression. Resolution may read declared places, never inferred ones. There is
no overloading by place.

## 12. Example

```
struct Shot@(seq, det) {
  tries:  Int@seq,
  counts: Int@det,
}

fn atom@(det: Counter)(t: Time) -> Bool {
  @det.count(t) > 12
}

fn shot@(seq: Pulser + Receive[Bool], det: Counter + Send[Bool])(
  max: Int,
) -> Shot@(seq, det) {
  let mut tries = 0;             // Int@{seq, det}
  let mut have = false;          // Bool@{seq, det}

  while !have && tries < max {   // condition known by both
    @seq.pulse(mot, 5ms);        // det rests
    let ok = atom@det(20us);     // Bool@det, seq rests
    have = send@(det, seq)(ok);  // Bool@{seq, det}
    tries = tries + 1;
  }

  @seq.pulse(probe_beam, 10us);
  let c = @det.count(50us);      // Int@det
  Shot { tries: tries, counts: c }
}
```

`send` is the library function of section 7. The body of `shot` uses it, so
the header of `shot` states its bounds.

Host code passes `shot` to library code (section 10). Here `parts` stands for
any place-generic host function:

```
fn main() {
  parts(shot);   // seq and det are fresh roles (open point 4)
}
```

Rejected by the place pass:

```
let n = @det.count(20us);
if n > 12 { @seq.pulse(mot, 1ms); }
// rule 10: seq acts in a branch on `n`, which only det knows

let s = shot@(seq, det)(5);
s.tries + s.counts
// rule 4: no place knows both operands
```

In the loop, the iteration count is only known at run time, yet `now` stays
shared because the condition is shared and `send` has a fixed duration.
