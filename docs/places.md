# Place system: specification (draft)

Status: design draft, 2026-12-06.

This document specifies where values are known, where code runs, and how one
multi-device function is split into per-device parts. Timeline constructs
(`wait`, durations, parallel branches) are specified elsewhere and appear here
only where they interact with places.

Items marked **(open)** are proposals that have not been settled; they are
collected in section 13.

## 1. Concepts

| Term | Meaning |
|---|---|
| Place | A static name for a participant. It is a role, not a physical device. Two different place names in the same scope denote different places. |
| `host` | The place of a function with no `@(...)`. Such a header is short for `@(host: Host)`. The name `host` is not reserved. |
| Device type | The type of a place, written after its colon: `p: T`. It gives the operations that the place offers. Device types are provided by libraries and back ends, not by the language. The only built-in device type is `Host`. |
| Device interface | An interface that device types satisfy. It lists operations (`Pulser`) or capabilities (`Arith`). |
| Located | A value is located on the places where it has a part. A function is located on the places it runs on. |
| Context | Inside a body, the places named by the nearest enclosing `@`: the item header or a `@x { }` block. In a host function it is `{host}`. |
| Part | The projection of a function onto one of its places. |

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
call          = expr [ generic_args ] [ located ] "(" [ args ] ")"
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
  to a larger set; only a function with a back-end body (section 7) can
  return a value that more places know.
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
- The places of a use are pairwise different (section 6.1), so
  `Pair[Int]@(a, a)` is rejected.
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
  `@(host: Host)`: it declares one place named `host`, of the built-in device
  type `Host`.
- The name `host` is not reserved. `fn f@(host)` declares an ordinary place
  named `host`, of any device type.
- A function can mention a place without running on it. Such a place is
  declared in `[...]` (section 6.1).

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
bright(n)             // the place is inferred from n
```

- `@(...)` gives the places the function runs on, by position.
- `@(...)` can be omitted when the arguments determine every place. In
  `bright(n)`, the place is where `n` is known.
- Otherwise it is written. In `atom@det(20us)` the literal is known on the
  whole context, so it does not determine the place.
- A place of `[...]` is inferred when the type of a parameter mentions it.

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
matched by position. A type parameter that occurs only as a device type is not
written; the places give it. So `echo@(a, b)(5)` is complete.

**Device type.** The colon of a place gives its device type.

- `p: T`, where `T` is a type: `p` has device type `T`. `T` is a named device
  type or a type parameter. Two places can have the same device type.
- `p: I`, where `I` is an interface: `p` has some device type that satisfies
  `I`. This is a shorthand: `@(p: Arith)` means `[T: Arith]@(p: T)` with an
  unnamed `T`. Two places with the same interface can have different device
  types.
- `p` with no colon: `p` has any device type.
- A place satisfies an interface if its device type does.
- Whether a name such as `Pulser` is a device type or an interface is decided
  by who provides it, not by the language. In `ping` above, `p` and `q` have
  the same device type if `Pulser` is a type. They can have two different
  device types if `Pulser` is an interface.
- A type parameter used as a device type must be a device type. How this is
  declared is **(open)**.
- A type parameter that occurs only as a device type is solved in the place
  pass, with the place arguments. Once a place argument is known, its declared
  device type gives the type argument.
- A type parameter that also occurs in a value type is solved in the type
  pass. The place pass then checks that the place arguments have this device
  type.

No place rule depends on two places having the same device type: `Int@p` and
`Int@q` stay different types. The same device type matters for lowering and
for library code.

**Distinctness.** All place parameters in scope are pairwise distinct places.
The rule covers both lists.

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
  (section 13, item 4).
- `host` cannot be a place argument **(open)**. So a place parameter is never
  `host`.

The rule is needed where the meaning depends on a place not being another
place:

- A part drops the parameters known only elsewhere (section 9).
- The projection of a struct keeps only the fields known on one place
  (section 4).
- The other places rest during a narrowing block (section 8, rule 10).

For example, with `p = q` the type of `f.@p` computed from the header
of `f` would be wrong.

Distinctness is about roles. Two distinct places can still be played by the
same hardware (section 10).

### 6.2 Device types and device interfaces

```
interface Pulser: Branch {
  fn pulse(ch: Chan, t: Time);
}
interface Counter: Branch {
  fn count(t: Time) -> Int;
}
```

- A device type is a type. The language defines one, `Host` (section 5.1).
  Whether a device type has values is left to its provider.
- A device interface lists operations. The example declares `Pulser` and
  `Counter` as interfaces. A provider can instead give device types with these
  names and operations. The declaration `p: Pulser` is valid in both cases,
  but its meaning differs (section 6.1).
- A device operation is written with the place as receiver: `@seq.pulse(mot, 5ms)`
  **(open)**. It is looked up in the declared device type of that place, or in
  its interface.
- Capabilities are interfaces (`Branch`, `Arith`). Run-time control flow
  requires `Branch` on every place that acts inside it.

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

A use checks these requirements with the other bounds (section 8, rule 9).

## 7. Functions with a back-end body

A function can be declared with no body. Its signature is written in the
language and is trusted. A back end provides its code for each device type.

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
| 2 | Device op `@d.op(args)` | `d ∈ C`; `d ∈ K(arg)` for each argument; result `K = {d}` |
| 3 | Built-in operator | `K` = intersection of the operands' `K`; empty is an error. Each place computes its own copy. |
| 4 | Call of a function with a back-end body | as rule 9; the result has the `K` that the signature declares, which can be larger than the `K` of the arguments |
| 5 | `let x = e` | `K(x) = K(e)`; an annotation may shrink it |
| 6 | Assignment `x = e` | requires `K(e) ⊇ K(x)` |
| 7 | `if c`, `while c`, `match c` | every place that acts in the body must be in `K(c)` and satisfy `Branch` |
| 8 | Field access `s.f` | `K` = place of the field |
| 9 | Call `g@(...)(args)` | the places `g` runs on must be a subset of `C`; the place arguments of `g`, in both lists, must be pairwise different and each must have the device type of its parameter (section 6.1); each argument must be known wherever its parameter requires; bounds of `g` must hold |
| 10 | Narrowing `@x { }` | `x ⊆ C`; inside, the context is `x`; other places rest for the block's duration |

A place *acts* in a region if the region contains a device operation on it or
a call to a function that runs on it.

**Time.** The current time `now` is a value with its own `K`.

- A statement of statically known duration leaves `K(now)` unchanged.
- After a branch or loop on `c`, `K(now)` becomes `K(now) ∩ K(c)`, unless all
  arms have the same static duration.
- A place may act only if it is in `K(now)`.
- A function with a back-end body can restore a shared `now`. A library
  provides it, for example `sync`.

**Calls across contexts.**

- Device code cannot call a host function.
- Host code cannot call a device function. It can only take its parts
  (section 9) and pass them to library code (section 10).
- A function that runs on one place can be called with no `@`, as `bright(n)`
  (section 5.4). If the arguments are shared on a set `S`, each place in `S`
  runs its own instance and the result is known on `S`.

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
hardware. The back end gives only the primitive that sends one part
(section 13, item 6). A value that refers to hardware is an ordinary value, of
a type that the library defines.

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

- The device type of a place parameter restricts the parts that a function
  accepts. A function that takes a part on `@p: Counter` rejects
  `f.@a` above, because `a` is not known to be a `Counter`.

On the host, places appear only in generic lists, in types, and in projections.

Not checked by the language:

- which hardware plays a role;
- whether two places are played by the same hardware;
- whether every part is sent to the hardware exactly once;
- whether the hardware is connected as the library functions assume.

Library code can check these at run time. What the language still lacks for
such a library is listed in section 13, item 6.

## 11. Compiler passes

1. Name resolution.
2. Type checking, with places ignored (`Int@a` and `Int@b` are both `Int`).
3. Place pass: apply defaults, infer `K`, place arguments and the type
   parameters that occur only as device types, check section 8 and the
   distinctness and device types of place arguments (section 6.1).
4. Projection.
5. Lowering per device type.

Resolution never depends on the enclosing places. The one place-related lookup
is a device operation, which uses the declared device type of the place written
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
  parts(shot);   // seq and det are fresh roles (section 13, item 4)
}
```

Rejected by the place pass:

```
let n = @det.count(20us);
if n > 12 { @seq.pulse(mot, 1ms); }
// rule 7: seq acts in a branch on `n`, which only det knows

let s = shot@(seq, det)(5);
s.tries + s.counts
// rule 3: no place knows both operands
```

In the loop, the iteration count is only known at run time, yet `now` stays
shared because the condition is shared and `send` has a fixed duration.

## 13. Open points

1. **Device-operation receiver.** `@seq.pulse(...)` versus a bare name in
   receiver position.
2. **Functions with a back-end body.** How a back end provides the code for
   each device type; how the duration is declared; how a part shows its side
   of a call.
3. **Projection spelling.** `f.@p` is a proposal. The same form is used
   for the projection of a struct type.
4. **Roles at the outermost host call.** A host function with no place
   parameters can pass a place-generic function such as `shot` to a
   place-generic host function. The places of both are unified but never bound
   to anything concrete. They are treated as fresh roles, pairwise distinct.
5. **Results on the host.** The type under which a located result such as `Shot`
   is gathered and returned to host code.
6. **Support for library code.** A library that sends parts to hardware needs
   three things that are not specified yet:
   - a type for a part on place `p`, for any signature;
   - variadic place lists and a type parameter that takes places, to work for
     any number of devices and any result type;
   - one primitive per device type that sends a part to the hardware.
7. **Kinds of type parameters.** Whether `T` in `Pair[T]@(p, q)` is place-free
   (used as `T@p`) or located (used bare), and how that is declared.
8. **Shared function types.** Whether `fn@{a, b}` is needed as a written type.
9. **Implicit receiver.** A bare `count(t)` inside `fn atom@(det: Counter)`
   standing for `@det.count(t)`. Deferred; compatible with section 11 since the
   header is syntactic.
10. **`host` as a place argument.** Forbidden for now (section 6.1). A place
    with no device type could accept it. Then that place must also differ from
    `host` wherever the item uses `host`. The device type of `host` is `Host`
    (section 5.1).
11. **Equal places.** Letting an item accept the same place for two of its
    place parameters, for example `Pair[Int]@(a, a)`. The rules that ask
    whether two places differ would then need an explicit `p != q` fact.
    This would be an opt-out for one item; distinctness stays the default
    (section 14). Deferred until a program needs it.
12. **Device type parameters.** How a type parameter is declared to be a
    device type, so that `p: Int` is rejected. One option is a root interface
    that every device interface extends.
13. **A device type with extra interfaces.** A place takes a device type or a
    list of interfaces, not both. A form such as
    `@(p: Artiq + Support[T])` would let a place with a named device type
    carry a constraint. It is needed when a constraint between a parameter of
    `[...]` and a place of `@(...)` must be written on the place
    (section 6.1).
14. **A parameter of `[...]` that depends on a place of `@(...)`.** Not
    possible with the left-to-right order. If a program needs it, one
    extension is to let `@(...)` refer to a place already declared in `[...]`,
    as in `fn f[@p: Pulser, X: Carries[@p]]@(p)(x: X)`. Headers written
    without it keep their meaning.
15. **Unused place parameters.** Whether a place of `[...]` that no field or
    parameter type mentions is an error.
16. **Types that every device supports.** Whether some types, such as `Bool`
    on a place that satisfies `Branch`, never create a `Support` requirement.
    Section 6.3 assumes none.

## 14. Rejected alternatives

- `on (...)` headers and blocks as the carrier of places; replaced by `[...]`
  and `@`.
- Devices as leading call arguments, and the receiver form `(a, b).shot()`.
- A default where a function runs on the place parameters it declares.
- Groups of functions inheriting a place from an enclosing `@ { }`.
- A trailing clause `fn atom() -> R on det`.
- A prefix slot for the places of a function, as `@det fn atom()`. One slot,
  after the generic list, is enough.
- `where` clauses, which only declared links.
- Links and crossings as language constructs. A crossing is a library
  function with a back-end body.
- Modules generic in places, as `mod tweezer[@seq, @det] { ... }`. Each item
  declares its own place parameters.
- Static `place` declarations.
- Handles as a language concept, such as a built-in type `Handle[@a]`. A value
  that refers to hardware is defined by a library.
- Resolution that depends on the enclosing places.
- Places as ordinary type parameters bounded by a device interface
  (`[P: Pulser]`). The bound would carry rules that no other bound has, such as
  distinctness, with no visible marker.
- Places as ordinary variables. Types would depend on variables, and the
  compiler cannot always see that two variables hold the same place.
- An explicit `p != q` constraint as the default, in place of implicit
  distinctness. Almost every item with two places would need one.
- Generic parameters that range over interfaces. A device type is a type, so
  `T` in `p: T` is an ordinary type parameter.
- All places in `[...]`, as `Shot[@a, @c]`. A use site would not show whether
  the value is located on a place or only mentions it.
- Declaring a place in both lists, as `fn f[@p: Pulser]@(p)`. Each place is
  declared once.
- `f@p` as the spelling of projection. `@` means "located on", and `f@(a, c)`
  gives the places of `f`.
- One scope for the whole header, where a parameter can be used before its
  declaration. A header is read in order.
- A struct where all fields must have a place or none. The header of a struct
  now gives the context of its fields.
