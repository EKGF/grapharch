use super::machine::{ContainerLimit, Machine, Memory, ThisMachine};

const GIB: u64 = 1 << 30;

#[test]
fn a_container_has_what_it_allows_and_not_what_the_machine_has() {
    let machine = Memory { total: 64 * GIB, free: 40 * GIB };
    assert_eq!(machine.within(None), machine);
    let limit = ContainerLimit { total: 4 * GIB, used: GIB };
    assert_eq!(machine.within(Some(limit)), Memory {
        total: 4 * GIB,
        free:  3 * GIB,
    });
}

#[test]
fn a_busy_machine_can_have_less_than_its_container_allows() {
    let machine = Memory { total: 64 * GIB, free: GIB };
    let limit = ContainerLimit { total: 4 * GIB, used: 0 };
    assert_eq!(machine.within(Some(limit)).free, GIB);
}

#[test]
fn a_part_of_the_memory_stays_free_on_small_and_large_machines() {
    let free = |total, free| Memory { total, free }.is_short();
    assert!(!free(512 << 20, 30 << 20));
    assert!(free(512 << 20, 20 << 20));
    assert!(!free(256 * GIB, GIB));
    assert!(free(256 * GIB, GIB - 1));
}

#[test]
fn this_machine_tells_what_is_free() {
    let memory = ThisMachine.memory().unwrap();
    assert!(memory.free > 0 && memory.free <= memory.total);
    assert!(ThisMachine.temporary_disk().is_some());
}
