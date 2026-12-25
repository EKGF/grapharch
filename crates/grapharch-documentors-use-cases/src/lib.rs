//! Use Case Documentor Suite.

pub mod pages;
pub mod use_case;

pub use {
    pages::UseCasePagesDocumentor,
    use_case::{UseCaseDocumentor, authored::AuthoredUseCaseDocumentor},
};
