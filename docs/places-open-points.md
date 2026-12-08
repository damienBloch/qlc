# Place system: open points

This document lists the points of `places.md` that are not settled.
They are marked **(open)** in `places.md`. A section number refers to a
section of `places.md`.

1. **Device-operation receiver.** `@seq.pulse(...)` versus a bare name in
   receiver position.
2. **Functions with a back-end body.** How a back end provides the code for
   each place type; how the duration is declared; how a part shows its side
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
   - one primitive per place type that sends a part to the hardware.
7. **Kinds of type parameters.** Whether `T` in `Pair[T]@(p, q)` is place-free
   (used as `T@p`) or located (used bare), and how that is declared.
8. **Shared function types.** Whether `fn@{a, b}` is needed as a written type.
9. **Implicit receiver.** A bare `count(t)` inside `fn atom@(det: Counter)`
   standing for `@det.count(t)`. Deferred; compatible with section 11 since the
   header is syntactic.
10. **`host` as a place argument.** Forbidden for now (section 6.1). A place
    with no place type could accept it. Then that place must also differ from
    `host` wherever the item uses `host`. The place type of `host` is `Host`
    (section 5.1).
11. **Equal places.** Letting an item accept the same place for two of its
    place parameters, for example `Pair[Int]@(a, a)`. The rules that ask
    whether two places differ would then need an explicit `p != q` fact.
    This would be an opt-out for one item; distinctness stays the default
    (`places-rejected-alternatives.md`). Deferred until a program needs it.
12. **Place type parameters.** How a type parameter is declared to be a
    place type, so that `p: Int` is rejected. One option is a root interface
    that every device interface extends.
13. **A place type with extra interfaces.** A place takes a place type or a
    list of interfaces, not both. A form such as
    `@(p: Artiq + Support[T])` would let a place with a named place type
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
17. **Inference of the places of a call.** Two consequences of section 5.4
    disagree with other sections:
    - A call from a host function to a host function is the inferred case,
      with `σ(host) = host`. So `host` is a place argument, which item 10
      forbids.
    - Check 3 accepts a call from host code to a function on a place with no
      colon, such as `fn work@(a)()`. Section 8 says that host code cannot
      call a device function. Either check 3 decides alone, or a separate
      rule stays.
18. **Annotated `let`.** An annotation may shrink `K(x)` (section 8). But a
    type with no place means the whole context (section 5.3, default 1). The
    two disagree for `let n: Int = e` when `e` is known on fewer places than
    the context.
19. **Reading a distributed value.** No place knows all of a value such as
    `Shot@(seq, det)`, so rules 2, 8 and 9 of section 8 do not cover it. What
    a read of such a value gives in a context that lacks one of its places is
    not specified.
20. **Same result in a shared call.** Section 5.4 assumes that the copies of a
    shareable function give the same result. This needs two rules that are
    not specified:
    - An operation whose result can differ between two places takes a value
      of kind Resource.
    - No value of kind Resource is created from nothing.

    The device operations of section 6.2 do not follow the first rule. So
    `atom` of section 12 is shareable as written, and two places that run it
    can count different values.
21. **Largest set in a call.** Rule Set of section 5.4 gives every place of
    the context that knows the arguments. So a call with only literals, or
    with no argument, acts on the whole context. In a branch on a condition
    that some place does not know, rule 10 then rejects the call. An operator
    at the same position is accepted. The alternative is that a set of
    several places is always written, as `bright@{a, b}(5)`.
22. **Places from the result.** Section 5.4 reads only the written places and
    the arguments. So a place that appears only in the result type is always
    written, such as the receiver `t` of `send` (section 7). The expected
    type of the call could give it, as in `have = send(ok)`.
23. **Function values as arguments.** A function type has the places where
    the function runs and the places where its value is known (section 5.2).
    Section 5.4 uses the first only, in rule Arguments and in check 4. The
    rule and the check for the second are not specified.
