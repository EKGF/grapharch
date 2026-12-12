//! One lexical or structural reader per schema language.
mod braces;
mod json;
mod python;
mod sql;
mod xsd;
mod yaml;

pub(super) use {
    braces::{graphql, prisma, protobuf},
    json::{avro, json_schema},
    python::orm,
    sql::ddl,
    xsd::xsd,
    yaml::{dbt, openapi},
};
