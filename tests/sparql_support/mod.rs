//! A SPARQL endpoint on this computer that serves persistent HTTP/1.1
//! connections.
mod http;
mod server;
mod state;

pub use server::Server;
