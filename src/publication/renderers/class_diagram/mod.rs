//! OWL Class Diagram Renderer Suite: the fragment renderer that turns retained
//! class-diagram blocks into linked HTML and Typst figures. It sits below the
//! render engine, whose Markdown pipeline embeds it, and imports only `core`.

mod fragment;

pub(in crate::publication::renderers) use fragment::{
    html,
    omit,
    resolve,
    typst,
    validate_external,
};
