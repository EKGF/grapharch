//! What a contribution says that it adds: the words after "so that".
use {
    super::{
        english::lowered,
        facts::Facts,
        long::Long,
        ordinary::{Opening, without_stop},
        text::cell,
        texts::is_english,
        vocabulary::SO_THAT,
    },
    oxrdf::{Literal, NamedNode},
};

const SO_THAT_WORDS: &str = "so that";

/// What the author wrote that the sentence leaves out or changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slip {
    SoThat,
    Capital,
    FullStop,
    TooLong,
}

impl Slip {
    /// What a contribution does to its phrase `words`.
    pub(super) fn message(self, words: &str) -> String {
        /// Characters that show which phrase it is.
        const QUOTED: usize = 80;
        let quoted = Long(words).within(QUOTED);
        match self {
            Self::SoThat => {
                format!("starts its phrase {quoted:?} with \"so that\"")
            },
            Self::Capital => {
                format!("starts its phrase {quoted:?} with a capital")
            },
            Self::FullStop => {
                format!("ends its phrase {quoted:?} with a full stop")
            },
            Self::TooLong => {
                format!(
                    "has a phrase {quoted:?} of {} characters, which is \
                     shortened",
                    words.chars().count()
                )
            },
        }
    }
}

/// The words after "so that", without these two and without a full stop:
/// the sentence has both.
pub(super) struct Phrase {
    words:   String,
    /// Or it does not say what language it is.
    english: bool,
    slips:   Vec<Slip>, // bounded: the kinds of slips.
}

impl Phrase {
    /// `None` when there are no words.
    pub(super) fn new(literal: &Literal) -> Option<Self> {
        let english = is_english(literal);
        let written = literal
            .value()
            .split_whitespace()
            .collect::<Vec<_>>() // bounded: one phrase.
            .join(" ");
        let mut slips = Vec::new(); // bounded: the kinds of slips.
        let mut words = written.as_str();
        if let Some(rest) = Self::after_so_that(words) {
            slips.push(Slip::SoThat);
            words = rest;
        }
        let ordinary = english &&
            words.starts_with(char::is_uppercase) &&
            Opening(words).is_ordinary();
        if ordinary {
            slips.push(Slip::Capital);
        }
        if without_stop(words) != words {
            slips.push(Slip::FullStop);
            words = without_stop(words);
        }
        if Long(words).is_too_long() {
            slips.push(Slip::TooLong);
        }
        let words = if ordinary {
            lowered(words)
        } else {
            words.trim().to_owned()
        };
        (!words.is_empty()).then_some(Self { words, english, slips })
    }

    /// The one of a contribution to show.
    pub(super) fn best(facts: &Facts, link: &NamedNode) -> Option<Self> {
        facts.best(link, SO_THAT).and_then(Self::new)
    }

    pub(super) fn is_english(&self) -> bool { self.english }

    pub(super) fn slips(&self) -> &[Slip] { &self.slips }

    /// The phrase in the sentence. One in another language is quoted, as a
    /// label is.
    pub(super) fn in_sentence(&self) -> String {
        let words = cell(&Long(&self.words).short());
        if self.english {
            words
        } else {
            format!("“{words}”")
        }
    }

    /// The phrase where no sentence is around it: "So that we wait less."
    pub(super) fn by_itself(&self) -> String {
        self.told(&Long(&self.words).short())
    }

    /// All of it, when the pages shorten it.
    pub(super) fn in_full(&self) -> Option<String> {
        Long(&self.words)
            .is_too_long()
            .then(|| self.told(&self.words))
    }

    fn told(&self, words: &str) -> String {
        if !self.english {
            return format!("“{words}”");
        }
        let stop = if words.ends_with('.') { "" } else { "." };
        format!("So that {words}{stop}")
    }

    fn after_so_that(words: &str) -> Option<&str> {
        let start = words.get(..SO_THAT_WORDS.len())?;
        let rest = &words[SO_THAT_WORDS.len()..];
        (start.eq_ignore_ascii_case(SO_THAT_WORDS) &&
            (rest.is_empty() || rest.starts_with([' ', ','])))
        .then(|| rest.trim_start_matches([' ', ',']))
    }
}
