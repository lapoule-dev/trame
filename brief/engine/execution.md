# The engines

The reference engine, the compiled one, when each runs.

## 5.8 Execution engine

Structures change at run time, so they cannot be compiled with the program.
They are not walked node by node with name lookups either.

- **Plan.** A structure is lowered to a plan before it runs: names resolved
  to slots, constant sizes folded, runs of fixed-size fields fused under one
  bounds check.
- **A run ends.** Whatever the plan and the bytes, a run takes a bounded
  number of steps and then gives up, with an error of its own: a
  structure that is wrong, or a file made to cost, takes milliseconds
  and not hours. Both engines count the same steps and give up on the
  same plans and bytes. The search runs structures nobody has read on
  files nobody has checked: it needs every one of them to end. As built:
  point 48.
- **Generated machine code.** The engine compiles a plan to optimised native
  code at run time with Cranelift, a dedicated code-generation crate, rather
  than a generator of our own. Compiled code is cached by node hash.
- **Every construct compiles.** Whatever the grammar can say, from Kaitai or
  from our enrichments, becomes optimised code: base nodes, composites,
  layers above or below any node. A codec the grammar cannot express is a
  call to a kernel. No construct is left to the reference executor alone.
- **Compiled piece by piece.** Code is compiled per piece, not per
  structure. A sub-structure, a layer or a composite is a unit of its own,
  identified by its content hash (5.7), and the program of a structure is
  assembled from the units of its parts. A part that is already compiled,
  in this process or in the shared cache, is not compiled again: its
  intermediate representation or its machine code is reused. The code of a
  unit names nothing outside itself: which units it calls and which fields
  it records are handed to it when a program is put together. So the same
  code serves every structure that holds the part, wherever it stands and
  whatever it is wired to, and a child that differs from its parent by a
  few nodes compiles those nodes only.
- **Compiled by default, in tiers.** Compiled code is how a structure
  normally runs, whatever the size of the corpus. Compiling has a cost,
  which follows the size of the structure, and it is earned back over the
  bytes the structure runs on. So, as a Java virtual machine does, the
  engine may start a structure in the reference executor and compile it
  once the time compiling saves exceeds the time it costs, estimated from
  the size of the structure and from the bytes left to run. A unit found in
  the cache costs nothing to compile and is used at once. No clock is read:
  the reference executor counts what a run asks of it, and constants turn
  those counts and the size of the structure into times, so a structure is
  compiled at the same input on every machine. Both tiers give the same
  result, so the choice changes times and never results (8.4).
- **Known formats are always compiled.** Decision of the maintainer
  (2026-12-25): a format that is known never starts in the reference
  executor, and its compiled code is packaged in the app. The tiers above
  are for the others: a structure that a search tries, a description that
  was just written.
- **Native kernels.** Reading, writing and decoding whole columns of each
  primitive are written once, by macro, and compiled ahead of time, so the
  Rust compiler vectorises them. Generated code calls them for bulk work.
  Cranelift does not vectorise by itself, so SIMD comes from these kernels;
  a hand-written vector path is added only on a measured gain.
- **Reference executor.** The same plan also runs in plain Rust, without
  `unsafe`. It is the oracle: generated code must give the same tree, the
  same bytes and the same errors, checked by property tests. It is also the
  first tier, above.
- **Exchange and shared cache.** In a distributed run, compiled programs
  travel between machines, and one compilation cache is shared by all of
  them: what one machine compiled, the others do not compile again. The
  cache is keyed by unit, so machines share the parts that structures have
  in common. What travels is the intermediate representation of the code
  generator. To begin with this is Cranelift's own, CLIF, which Cranelift
  prints and reads back. LLVM IR was the first choice and stays the
  candidate to replace or join it: Cranelift does not emit it, so it needs
  a second code generator.

Both directions are covered: parse and serialize.

**To be studied**, asked by the maintainer (2026-12-24): how functions
prepared on the fly can be transcribed into Cranelift and compiled at run
time. Today a function in Rust, a `process` or an opaque type, is compiled
before trame runs: generated code calls it by its address and knows nothing
of what it does. It is not part of a compiled unit, nor kept, nor sent to
another machine. Code that is already compiled cannot be turned back into
CLIF, so such a function has to come in a form that is read. Three are
known; the order is a proposal to confirm:

1. **As a node of the grammar.** A function on bytes, written with what a
   plan has and what it lacks for this: a loop on bytes, a state, a table, a
   stream that is written. It then has all that a unit has: the reference
   executor beside the compiled code, a hash, a place in the cache, a run
   that ends. The search can make one and change it, such as a checksum or
   a way to decode, and the same form can serve to write files back.
2. **As WebAssembly**, for a function that a person writes in Rust or
   another language: compiled to it, read, and translated to CLIF. The crate
   that did this alone, `cranelift-wasm`, ends at version 0.111 where the
   rest of Cranelift is at 0.139 (crates.io, 2026-12-24); it went on inside
   Wasmtime. The choice is between that dependency and a reader of our own
   for a part of WebAssembly.
3. **As CLIF**, which `cranelift-reader` reads. It is the shortest way and
   the least safe: nothing says that what it does with memory is right, and
   no other engine checks it. It would be for trame's own use.

## Point 8. Execution engine (5.8)

The reference executor is written first,
since generated code is checked against it.

## Point 15. Vectors in generated code (5.8)

Runs of bytes are read sixteen at a
time by vector instructions that the generated code holds itself, not
by a kernel: a call to a kernel measured slower on runs of 16 to 100
bytes, which is what text is made of (report of 2026-12-22 on run
times). Kernels remain the plan for decoding whole columns. Cranelift
generates 128-bit vector code only: wider vectors would come from
kernels or from a second code generator.

The maintainer suggested kernels for AVX2 and AVX-512 (2026-12-25).
Measured first, in GB/s, on 4 KiB in cache, the same loops compiled for
every x86-64, for AVX2 and for AVX-512, by a program that is not in the
repository, on a machine that others were using:

| | every x86-64 | AVX2 | AVX-512 | another way |
|---|---:|---:|---:|---|
| numbers of 4 bytes, first byte first | 15 | 42 | 42 | |
| numbers of 8 bytes, first byte first | 12 | 41 | 44 | |
| whether text with accents is UTF-8 | 2.0 | 1.6 | 1.5 | `simdutf8`: 13 to 16 |
| bytes in hexadecimal | 5.0 | 8.0 | 12 | `faster-hex`: 26 |
| what JSON has to escape | 9.2 | 7.7 | 8.9 | blocks of 64 bytes with AVX2: 36 |

So: AVX2 where it was measured to win, chosen when the program runs
(`multiversion`), proven crates where their way is the better one, and no
AVX-512, which adds little. Nothing is written for one processor: on ARM
the compiler gives the vectors it has. Left for later: a kernel called for
long runs of bytes, which the generated code reads sixteen at a time.

## Numbers in generated code (5.8)

As built, to confirm. Cranelift works a number out where it is first used,
and again in each branch that uses it when none comes before the others. A
number of four operations or more that a slot takes is worked out there, once
(`Emit::now`): a store that nothing reads holds it in place.

## Point 114. Room for the fields of a run (5.8, points 15 and 48)

As built, to confirm. Compiled code writes the fields it finds into a list
of the host. It asks for room for all the fields that a rule may record,
once, before the first of them, and again after a repetition or a call,
which may have taken that room. Where there is none the host makes it and
the run goes on: it never starts again, and what decodes is asked once.
Room is made fourfold, from 256.

A run that holds more fields than it may (`MAX_FIELDS`) ends with the same
error in both engines. Compiled code finds that out a little later than the
reference engine, so the steps it has taken by then may be more. With
`MAX_FIELDS` as it is, that takes a hundred gigabytes.
