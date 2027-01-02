//! Notations beyond CommonMark, which many Markdown tools read: `==mark==`,
//! `H~2~O`, `++ctrl+c++`, `:smile:`, bare links and more. Each becomes an
//! element or a link that every output shows, so only this step knows the
//! notations. The rules are strict: text that only looks like a notation, and
//! all code, addresses and formulas, stay as they are.
mod critic;
mod definitions;
mod details;
mod emoji;
mod formulas;
mod headings;
mod keys;
mod links;
mod marks;
mod page;
mod prose;
mod scripts;
mod setting;

pub use setting::MarkdownNotation;

#[cfg(test)]
mod tests;
