# Many files over many machines

Units of work, processes and hosts.

## Point 7. Distribution (8.4)

A unit of work is a pure function of its explicit
inputs (structure, view, seed, budget), with no global state, so it can
be cached by content hash and shipped to another thread or machine.
Results do not depend on how the work was split.

## Point 109. Many files over many machines (5.8, 8.4 and 11.3)

Readings of the
decisions of 2026-12-24, to confirm:
- one unit of work, whatever carries it: a format named by the hash of
  its plan, and a file, or a part of one. What it gives depends on
  nothing else, so it may run anywhere, run twice, and its results are
  put back in the order of the files. The same unit serves the threads
  of one process, the processes of one host and several hosts;
- a compiled format goes to a host once: the host asks for it by its
  hash, keeps it, and compiles it from the plan when nobody has it. A
  file is not sent through the one who shares the work out when the
  hosts can read it where it is;
- the order: the cores of one machine with the pass over the engine
  (11.3), which settles what a unit is; writing; then processes and
  hosts, before discovery, whose populations and evaluations are units
  of the same kind;
- the operator comes last, and is thin: it starts and stops workers
  that also run without it. What it runs, a batch to read or a search
  to come, is described by a resource of its own;
- points 13 (who may write to the shared cache) and 14 (one version of
  Cranelift for one run) are to be settled before a compiled format
  goes from one host to another.
