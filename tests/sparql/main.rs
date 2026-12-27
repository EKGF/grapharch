//! SPARQL endpoints and the stores behind them.

#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../sparql_support/mod.rs"]
mod support;

mod endpoint_logins;
mod persistent_family;
mod sparql_charset;
mod sparql_cli;
mod sparql_endpoints;
