//! The classes whose things lose their pages because a website has no room
//! for the least about each thing.
use {
    super::plan::{ClassPage, ThingPages},
    grapharch_core::thing_limit::{LimitedClass, ThingLimit},
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

impl ClassPage {
    /// The class and how many things it has.
    pub(crate) fn limited(&self) -> LimitedClass {
        LimitedClass {
            iri:    self.class.iri.clone(),
            things: self.class.own.len(),
        }
    }
}

impl ThingPages {
    /// Take the pages of the classes at `places` away.
    pub(crate) fn crowd_out(&mut self, places: &BTreeSet<usize>) {
        for place in places {
            let class = &mut self.classes[*place];
            class.shown = false;
            self.crowded.push(class.limited());
        }
        let (things, crowded) = (&self.things, &mut self.crowded_iris);
        self.places.retain(|iri, place| {
            let kept = !places.contains(&things[*place].class);
            if !kept {
                crowded.insert(iri.clone());
            }
            kept
        });
    }

    /// Whether the thing that `iri` names lost its page for want of text. The
    /// page of its file does not document it either: that would take the
    /// room of the subjects that only the file has.
    pub fn crowded_out(&self, iri: &NamedNode) -> bool {
        self.crowded_iris.contains(iri)
    }

    /// The limits that kept things from having a page.
    pub(crate) fn limits(&self) -> Vec<ThingLimit> {
        let crowded = (!self.crowded.is_empty())
            .then(|| ThingLimit::Crowded { classes: self.crowded.clone() });
        self.limit().cloned().into_iter().chain(crowded).collect() // bounded: two.
    }
}
