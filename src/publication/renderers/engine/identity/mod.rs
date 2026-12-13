//! Publication identity: the declared title, status, release rows, people,
//! authority and logo of a publication target, which the specification,
//! PDF, website and bookshelf writers all present.

pub(in crate::publication::renderers) mod authority;
pub(in crate::publication::renderers) mod config;
pub(in crate::publication::renderers) mod front_matter;
pub(in crate::publication::renderers) mod metadata;
pub(in crate::publication::renderers) mod rows;
