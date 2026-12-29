//! The menu as RDF: everything a header shows, in its order.
use {
    super::{
        FamiliesRoot,
        Owner,
        Statements,
        menu::{Entry, Menu, Section},
    },
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
};

const TITLE: &str = "http://purl.org/dc/terms/title";
const DESCRIPTION: &str = "http://purl.org/dc/terms/description";
const SUBJECT: &str = "http://purl.org/dc/terms/subject";

/// The statements of one menu. An empty menu has none.
pub(super) struct MenuRecord {
    menu:  NamedNode,
    // bounded: the repositories of a listing.
    quads: Vec<Quad>,
}

impl MenuRecord {
    /// `file` is the families file of `root`.
    pub(super) fn new(
        project: &NamedNode,
        owner: &Owner,
        root: &FamiliesRoot,
        file: &Statements,
        menu: &Menu,
    ) -> Self {
        let mut record = Self {
            menu:  identity("family-menu", &[project.as_str()]),
            quads: Vec::new(),
        };
        if menu.families.is_empty() {
            return record;
        }
        let node = record.menu.clone();
        record.state(project, term("familyMenu"), node.clone());
        record.state(
            &node,
            NamedNode::new_unchecked(RDF_TYPE),
            term("FamilyMenu"),
        );
        record.text(&node, TITLE, &owner.name);
        record.state(
            &node,
            NamedNode::new_unchecked(SUBJECT),
            owner.account.clone(),
        );
        record.state(
            &node,
            term("url"),
            Literal::new_simple_literal(owner.url.as_str()),
        );
        if root.named {
            record.state(
                &node,
                term("familiesRepository"),
                NamedNode::new_unchecked(root.repository.web_url().as_str()),
            );
        }
        record.quads.extend(owner.umbrella(file, root, &node));
        for (order, family) in menu.families.iter().enumerate() {
            record.section(&node, order, family);
        }
        record
    }

    fn section(&mut self, parent: &NamedNode, order: usize, section: &Section) {
        let node = self.part(
            parent,
            order,
            &section.group.iri,
            &section.group.label,
            section.group.description.as_deref(),
        );
        if let Some(heading) = &section.heading {
            self.state(
                &node,
                term("menuHeading"),
                Literal::new_simple_literal(heading),
            );
        }
        for (order, entry) in section.entries.iter().enumerate() {
            self.entry(&node, order, entry);
        }
        for (order, module) in section.modules.iter().enumerate() {
            self.section(&node, section.entries.len() + order, module);
        }
    }

    fn entry(&mut self, parent: &NamedNode, order: usize, entry: &Entry) {
        let node = self.part(
            parent,
            order,
            &entry.repository,
            &entry.title,
            entry.description.as_deref(),
        );
        self.state(
            &node,
            term("url"),
            Literal::new_simple_literal(entry.url.as_str()),
        );
        if entry.current {
            self.state(&node, term("currentEntry"), Literal::from(true));
        }
    }

    fn part(
        &mut self,
        parent: &NamedNode,
        order: usize,
        about: &NamedNode,
        title: &str,
        description: Option<&str>,
    ) -> NamedNode {
        let node = identity("family-menu-part", &[
            parent.as_str(),
            about.as_str(),
        ]);
        self.state(parent, term("menuPart"), node.clone());
        self.state(
            &node,
            NamedNode::new_unchecked(RDF_TYPE),
            term("FamilyMenuPart"),
        );
        self.state(
            &node,
            NamedNode::new_unchecked(SUBJECT),
            about.clone(),
        );
        self.text(&node, TITLE, title);
        if let Some(description) = description {
            self.text(&node, DESCRIPTION, description);
        }
        self.state(&node, term("order"), Literal::from(order as i64));
        node
    }

    fn text(&mut self, subject: &NamedNode, predicate: &str, text: &str) {
        self.state(
            subject,
            NamedNode::new_unchecked(predicate),
            Literal::new_simple_literal(text),
        );
    }

    fn state(
        &mut self,
        subject: &NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) {
        self.quads.push(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ));
    }

    /// Changes when the menu does.
    pub(super) fn revision(&self) -> String {
        let mut hash = Sha256::new();
        for quad in &self.quads {
            hash.update(quad.to_string().as_bytes());
            hash.update(b"\n");
        }
        format!(
            "repository-families-v2:sha256:{}",
            hex::encode(hash.finalize())
        )
    }

    pub(super) fn into_quads(self) -> Vec<Quad> { self.quads }
}
