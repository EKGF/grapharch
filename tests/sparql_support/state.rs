//! What the endpoint answers and what it saw, shared by connection threads.
pub(super) struct State {
    pub(super) source_status: u16,
    pub(super) source:        String,
    pub(super) source_delay:  u64,
    pub(super) authenticated: bool,
    pub(super) writes:        usize,
}
