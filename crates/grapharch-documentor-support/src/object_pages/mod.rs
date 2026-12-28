//! What every documentor needs that gives each thing a page of its own, with
//! one beneath it for each of its parts: the addresses, the rail, the tables
//! and how the pages are kept within what a website can hold.
pub mod address;
pub mod authored;
pub mod fit;
pub mod kind;
mod landmarks;
pub mod layout;
pub mod object;
pub mod rail;
pub mod routes;
#[cfg(test)]
mod sample;
pub mod state;
pub mod table;
