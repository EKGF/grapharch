//! Which first word of an English text is certainly no name, so that it has
//! a small first letter in a sentence, and which full stop is not part of a
//! word.
use super::{
    clause::{ALL, BEFORE_ONE, GROUPS, SUBJECTS},
    english::{OPENERS, PEOPLE, ROLES, among, bare, is_capitals},
};

/// Things to achieve that no ending tells.
pub(super) const RESULTS: &str =
    "access accountability accuracy adoption alignment availability awareness \
     business capacity care clarity collaboration completeness compliance \
     consistency control cooperation cost costs coverage culture data \
     decisions departure efficiency experience exposure flexibility freedom \
     funding growth health improvement income insight insights \
     interoperability knowledge learning loyalty margin margins occupancy \
     onboarding outcome outcomes overview performance planning pricing \
     privacy productivity profit profits progress quality reporting \
     reputation resilience results retention revenue safety savings security \
     service speed stability success sustainability throughput time \
     traceability training transparency trust understanding use value view \
     visibility advantage decision-making gains response trail";
/// Words that are never a name, with which the name of an outcome starts.
const COMMON: &str =
    "a an the accurate active actual additional adequate affordable automated \
     automatic basic best better broad business central certain cheap clean \
     clear clearer close coherent common competitive complete compliant \
     consistent continuous correct cost customer data deep detailed digital \
     direct early earlier easier easy economic effective efficient enhanced \
     external fair fairer fast faster fewer financial flexible free full \
     fuller good great greater happy healthy high higher holistic honest \
     immediate improved increased informed integrated internal large larger \
     lean less local long longer low lower market maximum measurable minimal \
     modern more national new objective one open operational optimal \
     optimised optimized organisational organizational overall personal \
     positive predictable proactive product proper public quick quicker quiet \
     rapid real real-time reduced regular regulatory reliable responsible \
     risk robust safe safer secure shared short shorter simple simpler single \
     smart smooth social stable staff steady strategic strong stronger \
     sustainable team technical timely total transparent trusted unified \
     uniform user valid well wide wider agile audit competitor cross crime \
     document employee energy environmental finance fraud fuel growth \
     identity information legal management money network payment people \
     process project quality regulator reputational resource revenue sales \
     service software supplier supply vendor vessel waste work";
/// Words that take the place of a name, or point at something.
const POINTING: &str = "he here one our she such there you";
/// Things and people that a story is about, one of each.
const NOUNS: &str =
    "account accountant actor address administrator adviser advisor agency \
     agent alert analyst answer applicant application approval architect \
     asset auditor author authority bank berth bill board borrower branch \
     broker budget building buyer candidate captain cargo carrier case change \
     citizen claim client colleague community company complaint concept \
     consumer contract contractor cost country course crane crew customer \
     dataset date deal dealer decision defect delay delivery department \
     deposit designer developer device difference director discount doctor \
     document driver duplicate employee employer engineer entity error event \
     exception expert factory failure family farmer fee field figure file \
     finding firm fine form goal government group guest harbour house idea \
     incident industry institution insurer invoice investigation investigator \
     investor issue item job journey keeper language lawyer leader learner \
     lender letter librarian licence license limit line loan loss machine \
     manager manufacturer market measure meeting member merchant message \
     mistake model name nurse obligation offer office officer operator option \
     order organisation organization outage owner parent park participant \
     partner passenger patient payment penalty person place plan planner \
     policy port position problem producer product professional project \
     proposal provider purchase accident algorithm backlog bottleneck bus \
     chart container dashboard deadline dependency disruption emission \
     expense flight fund injury inspection investment lead list mishap node \
     operation outcome part penalty pipeline platform process programme \
     question rate reader reason record regulation relation report reporter \
     request requirement researcher resident resource result reviewer risk \
     road role room rule sailor scientist seller sensor server service ship \
     shipment shop site skipper specialist standard step stock store story \
     student subject supervisor supplier surprise system tariff task tax \
     teacher team tenant term test thing ticket tide tool tourist traveller \
     transaction trip truck tug user vehicle vendor vessel visitor voyage \
     warehouse week winner worker year";
/// Words whose full stop is their own.
const ABBREVIATED: &str = "al approx co corp etc excl inc incl ltd no nr vs";

/// How an English text opens.
pub(super) struct Opening<'a>(pub(super) &'a str);

impl Opening<'_> {
    /// Whether the first word is certainly an ordinary one.
    pub(super) fn is_ordinary(&self) -> bool {
        let mut words = self.0.split_whitespace();
        let Some(first) = words.next() else {
            return false;
        };
        let word = bare(first.split('-').next().unwrap_or(first));
        if self.is_coded() || among(PEOPLE, &word) {
            return false;
        }
        if [SUBJECTS, GROUPS, BEFORE_ONE, ALL, OPENERS, POINTING]
            .iter()
            .any(|known| among(known, &word))
        {
            return true;
        }
        // "Open Banking" is a name, and "Fewer KYC cases" is none.
        let named = words.next().is_some_and(|next| {
            next.starts_with(char::is_uppercase) && !is_capitals(next)
        });
        !named && Self::is_known(&word)
    }

    /// Whether `word`, in lower case, is a noun or an adjective and no name.
    pub(super) fn is_known(word: &str) -> bool {
        among(COMMON, word) ||
            among(RESULTS, word) ||
            word.ends_with("tion") ||
            Self::singulars(word)
                .any(|one| among(NOUNS, &one) || among(ROLES, &one))
    }

    /// Whether the first word is an acronym or a code.
    pub(super) fn is_coded(&self) -> bool {
        self.0.split_whitespace().next().is_some_and(|first| {
            first
                .chars()
                .skip(1)
                .any(|c| c.is_uppercase() || c.is_ascii_digit())
        })
    }

    /// `word`, and what it may be the plural of.
    fn singulars(word: &str) -> impl Iterator<Item = String> {
        [
            Some(word.to_owned()),
            word.strip_suffix('s').map(str::to_owned),
            word.strip_suffix("es").map(str::to_owned),
            word.strip_suffix("ies").map(|stem| format!("{stem}y")),
        ]
        .into_iter()
        .flatten()
    }
}

/// `text` without the full stop that ends it, but with the one of "etc.",
/// of "the U.S." and of "and so on...".
pub(super) fn without_stop(text: &str) -> &str {
    let text = text.trim_end();
    let last = text.rsplit(char::is_whitespace).next().unwrap_or(text);
    match last.strip_suffix('.') {
        Some(word)
            if !word.contains('.') && !among(ABBREVIATED, &bare(word)) =>
        {
            text[..text.len() - 1].trim_end()
        },
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_its_capital() {
        for text in [
            "We go",
            "Customers wait",
            "Employees are happy",
            "Companies pay",
            "Our crew rests",
            "Fewer KYC cases remain",
            "The Rotterdam office closes",
            "One vessel leaves",
            "Regulators have confidence",
            "Processes run smoothly",
        ] {
            assert!(Opening(text).is_ordinary(), "{text}");
        }
        for text in [
            "I go",
            "IT saves time",
            "US customers wait",
            "KYC analysts wait",
            "Rotterdam grows",
            "Siemens provide it",
            "Mark waits",
            "Open Banking grows",
            "iPhone users wait",
            "",
        ] {
            assert!(!Opening(text).is_ordinary(), "{text}");
        }
    }

    #[test]
    fn only_the_full_stop_of_a_sentence_goes() {
        for (text, expected) in [
            ("we go.", "we go"),
            ("we go .", "we go"),
            ("we save, etc.", "we save, etc."),
            ("we enter the U.S.", "we enter the U.S."),
            ("and so on...", "and so on..."),
            ("we go", "we go"),
            (".", ""),
            ("", ""),
        ] {
            assert_eq!(without_stop(text), expected);
        }
    }
}
