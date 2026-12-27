//! The repositories on this machine that a build reads.
mod checkout;
mod identifier;
mod spelling;
#[cfg(test)]
mod tests;

pub use identifier::Checkouts;
