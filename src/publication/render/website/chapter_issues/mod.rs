//! Quality issues per chapter: each issue is attributed to the chapter of
//! the page it concerns, and each chapter with issues has its own report,
//! linked as the last item of that chapter's sidebar.
mod attribution;
mod reports;

pub(super) use reports::ChapterIssues;
