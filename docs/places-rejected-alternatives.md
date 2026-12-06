# Place system: rejected alternatives

This document lists the alternatives that were considered for the place system
of `places.md` and rejected.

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
- Generic parameters that range over interfaces. A place type is a type, so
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
