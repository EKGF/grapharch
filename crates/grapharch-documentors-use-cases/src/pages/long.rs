//! Names and phrases that are too long to be part of a sentence, a row or a
//! list.
use super::text::{cell, first_words};

/// Characters of a name or a phrase wherever it is one of several things.
const MOST: usize = 240;
/// Characters of the texts that one page shows in full because it shortened
/// them elsewhere.
const ROOM: usize = 20_000;
/// What follows the start of a text that goes on.
const SHORTENED: &str = "… (shortened)";

/// A text that may be too long, with single spaces between its words.
pub(super) struct Long<'a>(pub(super) &'a str);

impl Long<'_> {
    pub(super) fn is_too_long(&self) -> bool {
        self.0.chars().nth(MOST).is_some()
    }

    /// The text, or its start and that there is more of it.
    pub(super) fn short(&self) -> String { self.within(MOST) }

    /// At most `most` characters of the text, for a message about it.
    pub(super) fn within(&self, most: usize) -> String {
        if self.0.chars().nth(most).is_none() {
            return self.0.to_owned();
        }
        let room = most.saturating_sub(SHORTENED.chars().count());
        let (start, _) = first_words(self.0, room);
        let start = start.trim_end_matches(['.', ',', ';', ':', ' ']);
        format!("{start}{SHORTENED}")
    }
}

/// The whole of the texts that a page shortened, once each, as far as there
/// is room for them.
#[derive(Default)]
pub(super) struct InFull {
    // bounded: ROOM characters.
    texts: Vec<String>,
    used:  usize,
    /// How many there was no room for.
    more:  usize,
}

impl InFull {
    pub(super) fn add(&mut self, text: &str) {
        let length = text.chars().count();
        if self.used + length > ROOM {
            self.more += 1;
        } else if !self.texts.iter().any(|known| known == text) {
            self.used += length;
            self.texts.push(text.to_owned());
        }
    }

    /// Nothing without any text.
    pub(super) fn markdown(&self) -> String {
        let mut markdown = String::new();
        for text in &self.texts {
            markdown.push_str(&format!("**In full:** {}\n\n", cell(text)));
        }
        if self.more > 0 {
            markdown.push_str(&format!(
                "{} too long for this page.\n\n",
                if self.more == 1 {
                    "One shortened text is".to_owned()
                } else {
                    format!("{} shortened texts are", self.more)
                }
            ));
        }
        markdown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_says_that_it_is_shortened() {
        let long = "berth ".repeat(100);
        let long = long.trim();
        let short = Long(long).short();
        assert!(short.ends_with("berth… (shortened)"), "{short}");
        assert!(!Long(&short).is_too_long());
        assert_eq!(Long(&short).short(), short);
        assert_eq!(Long("berth").short(), "berth");
        let mut full = InFull::default();
        assert_eq!(full.markdown(), "");
        full.add(long);
        full.add(long);
        full.add(&"x".repeat(ROOM));
        assert_eq!(
            full.markdown(),
            format!(
                "**In full:** {long}\n\nOne shortened text is too long for \
                 this page.\n\n"
            )
        );
    }
}
