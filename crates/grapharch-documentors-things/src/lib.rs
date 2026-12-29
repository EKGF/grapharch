#![doc = include_str!("../README.md")]
//! Each thing that RDF files describe has a page of its own, with what all
//! files together state about it. The pages are listed by class, and the page
//! of a file leads to those of the things it describes.
mod addresses;
mod class_names;
mod classes;
mod crowd;
mod file_list;
mod instance;
mod lists;
mod omitted;
mod plan;
mod referrers;
mod room;
mod text_room;
mod thing;
mod write;
mod write_lists;
mod write_texts;

pub use {
    file_list::FileList,
    instance::{Candidate, Instance},
    plan::{Sources, ThingPages},
    text_room::Room,
    write::Output,
    write_texts::ThingTexts,
};
