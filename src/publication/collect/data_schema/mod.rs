//! Database and data schemas found by reading source text, never by running
//! it: SQL DDL, JSON Schema, Avro, Protobuf, GraphQL SDL, XSD, OpenAPI
//! components and ORM models (dbt, Prisma, Django, SQLAlchemy).
mod collector;
mod extract;
mod language;
mod model;
#[cfg(test)]
mod tests;

pub(crate) use {collector::SchemaFile, language::SchemaLanguage};
