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
| Place | A static name for a participant, written `@name`. It is a role, not a physical device. Two different place names in the same scope denote different places. |
| `host` | Built-in place. Top-level code with no place annotation belongs to it. |
| Device type | The type of a place, written after its colon: `@p: T`. It gives the operations that the place offers. Device types are provided by libraries and back ends, not by the language. |
| Device interface | An interface that device types satisfy. It lists operations (`Pulser`) or capabilities (`Arith`). |
| Context | Inside a body, the places named by the nearest enclosing `@`: the function header or a `@x { }` block. In a host function it is `{host}`. |
| Part | The projection of a function onto one of its places. |

Two syntactic families never mix:

- `[...]` declares and passes generic parameters. There are two sorts: places
  and types.
- `@` marks everything that concerns places.

## 2. Syntax

```
place         = "@" ident
shared        = place | "@{" ident { "," ident } "}"
distributed   = place | "@(" ident { "," ident } ")"

type          = path [ generic_args ] [ shared ]
              | "fn" [ distributed ] "(" [ types ] ")" [ "->" type ]

generic_param = place [ ":" device ] | ident [ ":" bounds ]
device        = type | bounds
generic_arg   = place | type

fn_decl       = [ distributed ] "fn" ident [ generic_params ] [ distributed ]
                "(" [ params ] ")" [ "->" type ] [ where_clause ] block
narrow_block  = distributed block
device_op     = place "." ident "(" [ args ] ")"
projection    = expr "@" ident
where_clause  = "where" link_bound { "," link_bound }
link_bound    = ident ":" "Link" "[" place "," place "]"
```

- `@{a, b}` is a set: the same thing at every listed place.
- `@(a, b)` is an ordered tuple: one thing with a different part at each place.
- With one place the two coincide: `@a`.
- In a generic list, places and types can be declared in any order
  (section 6.1).
- `device` is a type or a list of interfaces. Name resolution decides which
  one a name is.
- A place is listed at most once in `@{...}`, in `@(...)` and in a generic
  argument list (section 6.1).
- A `fn_decl` uses at most one of its two `distributed` slots. The prefix slot
  (decorator style, on the line above or the same line) is allowed only when
  all its places are already in scope. The slot after the generic list is
  always allowed.

```
@det
fn atom(t: Time) -> Bool { ... }            // prefix slot

fn bright[@p: Arith]@p(n: Int) -> Bool      // slot after generics
```

## 3. Values

| Form | Meaning |
|---|---|
| `T@a` | Local: known on `a` only. |
| `T@{a, b}` | Shared: one value, with an identical copy on each place. |

- A leaf type (`Int`, `Bool`, `Time`) is local or shared. `Int@(a, b)` is not a type.
- A shared value coerces to any non-empty subset of its places. Nothing coerces
  to a larger set; only a crossing (section 7) enlarges it.

## 4. Structs

A struct definition is one of two kinds. Mixing the two is an error.

**Place-free.** No field has a place. The struct behaves like a leaf type and
receives its place where it is used.

```
struct Point { x: Float, y: Float }
// uses: Point@b, Point@{a, b}
```

**Placed.** Every field has a place (a field whose type is already placed
counts). The places come from the struct's own generic list or from an
enclosing generic module.

```
struct Pair[@p, @q, T] {
  left:  T@p,
  right: T@q,
}
// use: Pair[@a, @b, Int]
```

- Place arguments of a placed struct are always written in full. There is no
  positional elision. Use a type alias to avoid repetition:
  `type Counts = Pair[@seq, @det, Int];`
- The place arguments are pairwise different (section 6.1), so
  `Pair[@a, @a, Int]` is rejected.
- For any type, `knows(T)` is the intersection of the places of its leaves and
  `spans(T)` is their union. A value can be computed with or branched on only
  by places in `knows`.
- `S@p` on a placed struct is its projection: the struct restricted to the
  fields known on `p`.

## 5. Functions

### 5.1 Where a function runs

```
fn main() { ... }                         // host
fn atom@det(t: Time) -> Bool { ... }      // one place
fn shot@(seq, det)(max: Int) -> Shot      // distributed over two places
```

- A function runs where its `@` says.
- A function with no `@` runs on the host. Nothing is inherited from a module
  or from the function's generic parameters.
- A function may be generic in a place without running on it.

### 5.2 Function types

```
fn@det(Time) -> Bool
fn@(a, c)(Int) -> Shot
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
| Inside `@b { ... }` within that body | `{b}` (must be a subset of the enclosing context) |

Defaults, all readable from the function's own header:

1. An unannotated leaf or place-free struct type is known by every place of the
   context: `x: Int` in `fn f@(a, b)` means `x: Int@{a, b}`.
2. A bare function type `fn(...)` means a function running on the context.
3. Local bindings take their places from the right-hand side.
4. Signatures are never inferred from bodies.

## 6. Generics over places

### 6.1 Place parameters

```
struct Pair[@p, @q, T] { ... }
fn ping[@p: Pulser, @q: Pulser]@(p, q)(n: Int) where l: Link[@p, @q]
fn echo[T: Arith, @p: T, @q: T]@(p, q)(n: Int)
```

A generic parameter is of one of two sorts: a place or a type. The sigil marks
a place. Both sorts use the same list. Place arguments are inferred in the
place pass (section 11).

**Order.** Places and types can be declared in any order. A parameter can be
used in the declarations after it, as `T` in `@p: T`.

**Arguments.** Arguments are matched per sort, in the declared order: place
arguments to place parameters, and type arguments to type parameters
**(open)**. So `echo[@a, @b]` leaves `T` to inference.

**Device type.** The colon of a place parameter gives its device type.

- `@p: T`, where `T` is a type: `p` has device type `T`. `T` is a named device
  type or a type parameter. Two places can have the same device type.
- `@p: I`, where `I` is an interface: `p` has some device type that satisfies
  `I`. This is a shorthand: `[@p: Arith]` means `[T: Arith, @p: T]` with an
  unnamed `T`. Two places with the same interface can have different device
  types.
- `@p` with no colon: `p` has any device type.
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

- Inside the item, two place parameters are never the same place.
- At each use, the place arguments are pairwise different. `ping[@a, @b]` is
  accepted. `ping[@a, @a]` is rejected.
- The rule applies after inference. An inference that gives the same place to
  two place parameters is rejected.
- A written place argument is a name, so this check compares names. The names
  are place parameters in scope at the use, and these are distinct by the same
  rule. Nothing is written in the signature.
- At the outermost host call no place parameter is in scope. The place
  arguments are then fresh roles, one for each place parameter
  (section 13, item 4).
- The rule covers every place parameter in scope: those of the item and those
  of an enclosing generic module.
- `host` cannot be a place argument **(open)**. So a place parameter is never
  `host`.

The rule is needed where the meaning depends on a place not being another
place:

- A part drops the parameters known only elsewhere (section 9).
- `S@p` keeps only the fields known on `p` (section 4).
- The other places rest during a narrowing block (section 8, rule 10).

For example, with `p = q` the type of `f@p` computed from the header of `f`
would be wrong.

Distinctness is about roles. Two distinct places can still be played by the
same hardware (section 10).

### 6.2 Generic modules

```
mod tweezer[@seq: Pulser, @det: Counter]
  where l: Link[@det, @seq]
{
  struct Shot { tries: Int@seq, counts: Int@det }

  @det
  fn atom(t: Time) -> Bool { ... }

  @(seq, det)
  fn shot(max: Int) -> Shot { ... }
}
```

- The module introduces places once for the items inside it. Places are thus
  declared before any signature that uses them, and the prefix `@` slot can
  refer to them.
- A module has no places of its own. Being generic in `@seq` says nothing about
  where its functions run; each function states that itself.
- Items inside refer to each other by name with no place arguments.
- An item inside can have its own place parameters. They are distinct from the
  places of the module (section 6.1).
- From outside, arguments go on the module: `tweezer[@a, @c].shot`.
- Semantics **(open)**: sugar. The header's parameters are added to each item
  and passed between siblings automatically, so the compiler has a single
  generics mechanism.

### 6.3 Device types and device interfaces

```
interface Pulser: Branch {
  fn pulse(ch: Chan, t: Time);
}
interface Counter: Branch {
  fn count(t: Time) -> Int;
}
```

- A device type is a type. The language defines none. Whether a device type
  has values is left to its provider.
- A device interface lists operations. The example declares `Pulser` and
  `Counter` as interfaces. A provider can instead give device types with these
  names and operations. The declaration `@p: Pulser` is valid in both cases,
  but its meaning differs (section 6.1).
- A device operation is written with the place as receiver: `@seq.pulse(mot, 5ms)`
  **(open)**. It is looked up in the declared device type of that place, or in
  its interface.
- Capabilities are interfaces (`Branch`, `Arith`). Run-time control flow
  requires `Branch` on every place that acts inside it.

## 7. Links and crossings

- A link is declared in a `where` clause: `where l: Link[@det, @seq]` **(open)**.
- A crossing is a call of the link: `l(x)`. It is the only way knowledge moves
  between places.
- `l(x)` requires `det` to know `x`, and returns `x` known additionally on `seq`.
- A crossing takes the link's latency, a constant of the link type, so time
  stays known to both ends.
- Crossings are never inserted implicitly.

## 8. Place rules

`K(e)` is the set of places that know `e`. `C` is the current context.

| # | Construct | Rule |
|---|---|---|
| 1 | Literal, constant | `K = C` |
| 2 | Device op `@d.op(args)` | `d ∈ C`; `d ∈ K(arg)` for each argument; result `K = {d}` |
| 3 | Built-in operator | `K` = intersection of the operands' `K`; empty is an error. Each place computes its own copy. |
| 4 | Crossing `l(x)`, `l: Link[@s, @t]` | requires `s ∈ K(x)`; result `K(x) ∪ {t}` |
| 5 | `let x = e` | `K(x) = K(e)`; an annotation may shrink it |
| 6 | Assignment `x = e` | requires `K(e) ⊇ K(x)` |
| 7 | `if c`, `while c`, `match c` | every place that acts in the body must be in `K(c)` and satisfy `Branch` |
| 8 | Field access `s.f` | `K` = place of the field |
| 9 | Call `g(args)` | the places `g` runs on must be a subset of `C`; the place arguments of `g` must be pairwise different and each must have the device type of its parameter (section 6.1); each argument must be known wherever its parameter requires; bounds and link constraints of `g` must hold |
| 10 | Narrowing `@x { }` | `x ⊆ C`; inside, the context is `x`; other places rest for the block's duration |

A place *acts* in a region if the region contains a device operation on it, a
crossing that starts or ends on it, or a call to a function that runs on it.

**Time.** The current time `now` is a value with its own `K`.

- A statement of statically known duration leaves `K(now)` unchanged.
- After a branch or loop on `c`, `K(now)` becomes `K(now) ∩ K(c)`, unless all
  arms have the same static duration.
- A place may act only if it is in `K(now)`.
- `sync` is the crossing for time: it restores a shared `now`.

**Calls across contexts.**

- Device code cannot call a host function.
- Host code cannot call a device function. It can only take its parts
  (section 9) and pass them to library code (section 10).
- A function generic in the single place it runs on (for example
  `util[@p].bright`) gets `@p` inferred from the places of its arguments. If the
  arguments are shared on a set `S`, each place in `S` runs its own instance and
  the result is known on `S`.

## 9. Projection

```
shot@det          // named function
let f = shot;
f@det             // binding
ping[@a, @b]@a    // after instantiation
```

- `f@p` is the part of `f` that runs on `p`. `p` must be one of the places `f`
  runs on.
- A distributed function value carries one compiled part per place, so
  projection of a binding is a field selection and works for functions chosen
  at run time. Projection itself happens at compilation.
- Type of a part: `shot@det : fn@det(max: Int) -> Shot@det`.
  - Shared parameters stay, known on `det` only.
  - Parameters known only elsewhere disappear.
  - The result is restricted to `det` (section 4).
  - Waits are kept, so parts stay aligned in time.
- A part contains one end of each crossing. It cannot be called from device
  code; parts are values for the host.

## 10. Host side

Places are never concrete. The language does not define which hardware plays a
role. Library code decides this at run time, and sends each part to its
hardware. The back end gives only the primitive that sends one part
(section 13, item 6). A value that refers to hardware is an ordinary value, of
a type that the library defines.

For such a library, the language provides so far:

- A part is a host value (section 9).
- Host code can be generic in places. So a library function can take a
  distributed function and project it:

```
fn parts[@a: Pulser, @c: Counter](f: fn@(a, c)(Int) -> Shot) {
  let pa = f@a;      // fn@a(Int) -> Shot@a
  let pc = f@c;      // fn@c(Int) -> Shot@c
}
```

- The device type of a place parameter restricts the parts that a function
  accepts. A function that takes a part on `@p: Counter` rejects `f@a` above,
  because `a` is not known to be a `Counter`.

On the host, `@` appears only in generic lists, in types, and in projections.

Not checked by the language:

- which hardware plays a role;
- whether two places are played by the same hardware;
- whether every part is sent to the hardware exactly once;
- whether the hardware satisfies the link constraints.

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
mod tweezer[@seq: Pulser, @det: Counter]
  where l: Link[@det, @seq]
{
  struct Shot {
    tries:  Int@seq,
    counts: Int@det,
  }

  @det
  fn atom(t: Time) -> Bool {
    @det.count(t) > 12
  }

  @(seq, det)
  fn shot(max: Int) -> Shot {
    let mut tries = 0;             // Int@{seq, det}
    let mut have = false;          // Bool@{seq, det}

    while !have && tries < max {   // condition known by both
      @seq.pulse(mot, 5ms);        // det rests
      let ok = atom(20us);         // Bool@det, seq rests
      have = l(ok);                // Bool@{seq, det}
      tries = tries + 1;
    }

    @seq.pulse(probe_beam, 10us);
    let c = @det.count(50us);      // Int@det
    Shot { tries: tries, counts: c }
  }
}
```

Host code passes `shot` to library code (section 10). Here `parts` stands for
any place-generic host function:

```
fn main() {
  parts(tweezer.shot);   // seq and det are fresh roles (section 13, item 4)
}
```

Rejected by the place pass:

```
let n = @det.count(20us);
if n > 12 { @seq.pulse(mot, 1ms); }
// rule 7: seq acts in a branch on `n`, which only det knows

let s = shot(5);
s.tries + s.counts
// rule 3: no place knows both operands
```

In the loop, the iteration count is only known at run time, yet `now` stays
shared because the condition is shared and the crossing has a fixed latency.

## 13. Open points

1. **Device-operation receiver.** `@seq.pulse(...)` versus a bare name in
   receiver position.
2. **Link spelling.** `where l: Link[@s, @t]` with a named link; whether there is
   at most one link per ordered pair of places; latency as a constant of the
   link type.
3. **Generic module semantics.** Sugar over item generics (proposed) versus a
   module that alone is generic; spelling of a named instance
   (`mod p = tweezer[@a, @c];`).
4. **Roles at the outermost host call.** A host function with no place
   parameters can pass a place-generic function such as `tweezer.shot` to a
   place-generic host function. The places of both are unified but never bound
   to anything concrete. They are treated as fresh roles, pairwise distinct;
   how link constraints on them are discharged at run time needs a precise
   rule. When a place is declared with an interface, no rule fixes its device
   type, but lowering (section 11) needs one.
5. **Results on the host.** The type under which a placed result such as `Shot`
   is gathered and returned to host code.
6. **Support for library code.** A library that sends parts to hardware needs
   three things that are not specified yet:
   - a type for a part on place `p`, for any signature;
   - variadic place lists and a type parameter that takes places, to work for
     any number of devices and any result type;
   - one primitive per device type that sends a part to the hardware.
7. **Kinds of type parameters.** Whether `T` in `Pair[@p, @q, T]` is place-free
   (used as `T@p`) or placed (used bare), and how that is declared.
8. **Shared function types.** Whether `fn@{a, b}` is needed as a written type.
9. **Implicit receiver.** A bare `count(t)` inside `fn atom@det` standing for
   `@det.count(t)`. Deferred; compatible with section 11 since the header is
   syntactic.
10. **`host` as a place argument.** Forbidden for now (section 6.1). A `[@p]`
    with no device type could accept it. Then `p` must also differ from `host`
    wherever the item uses `host`. The device type of `host` is not defined
    either.
11. **Equal places.** Letting an item accept the same place for two of its
    place parameters, for example `Pair[@a, @a, Int]`. The rules that ask
    whether two places differ would then need an explicit `p != q` fact.
    This would be an opt-out for one item; distinctness stays the default
    (section 14). Deferred until a program needs it.
12. **Device type parameters.** How a type parameter is declared to be a
    device type, so that `@p: Int` is rejected. One option is a root interface
    that every device interface extends.
13. **Matching of generic arguments.** Section 6.1 matches arguments per sort.
    The other option is one positional list, with a way to skip an inferred
    argument.

## 14. Rejected alternatives

- `on (...)` headers and blocks as the carrier of places; replaced by `[...]`
  for declaration and `@` for where code runs.
- Devices as leading call arguments, and the receiver form `(a, b).shot()`.
- Positional binding of places, at calls or in types.
- A default where a function runs on the place parameters it declares.
- Groups of functions inheriting a place from an enclosing `@ { }`.
- A trailing clause `fn atom() -> R on det`.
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
- A fixed order by sort in generic lists, with places first. A place can
  depend on a type parameter, as in `[T: Arith, @p: T]`.
- Generic parameters that range over interfaces. A device type is a type, so
  `T` in `@p: T` is an ordinary type parameter.