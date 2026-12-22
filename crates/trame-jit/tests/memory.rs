//! A test alone in its process: it measures the memory of the process, and
//! must not see what other tests allocate.
#![cfg(target_os = "linux")]

use trame_core::plan::known;
use trame_jit::Program;

/// Resident memory of this process, in KiB.
fn resident() -> usize {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
    statm.split(' ').nth(1).unwrap().parse::<usize>().unwrap() * 4
}

/// Search compiles structures by the million: a program gives its code back.
#[test]
fn a_dropped_program_gives_its_memory_back() {
    let plan = known::json();
    let compile_and_drop =
        |count: usize| (0..count).for_each(|_| drop(Program::compile(&plan).unwrap()));
    // The first programs settle what the allocator keeps for itself.
    compile_and_drop(200);
    let before = resident();
    compile_and_drop(600);
    let grown = resident().saturating_sub(before);
    // Measured: about 13 KiB a program when they are kept, so 8 MiB here.
    assert!(grown < 2048, "{grown} KiB more after 600 programs");
}
