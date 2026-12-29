//! Which things have pages, and where.
use {
    super::{
        addresses::{Addresses, Clash},
        class_names::ClassNames,
        classes::{Broader, Class},
        instance::{Candidate, Instance},
        lists::list_pages,
        omitted::OmittedThings,
        room::kept,
        thing::Thing,
    },
    anyhow::Result,
    grapharch_core::{
        thing_limit::{LimitedClass, ThingLimit},
        view::RevisionView,
    },
    grapharch_documentor_support::object_pages::{
        authored::Authored,
        routes::Segment,
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        sync::Arc,
    },
};

/// Most characters of a title. A longer label is shown whole on the page.
const TITLE_CHARS: usize = 200;

/// What the pages of things are planned from.
pub struct Sources<'a> {
    /// Everything that documentors read.
    pub view:      &'a RevisionView,
    /// What was collected only, which holds the pages people wrote.
    pub collected: &'a RevisionView,
    pub project:   &'a NamedNode,
    /// The prefix of each namespace.
    // bounded: the prefixes of the source files.
    pub prefixes: &'a BTreeMap<String, String>,
    /// The classes whose instances have other pages of their own.
    pub elsewhere: &'a [NamedNode],
}

/// One thing and its page.
pub(crate) struct ThingPage {
    pub(crate) thing: Thing,
    pub(crate) title: String,
    pub(crate) route: String,
    /// The place of the class its address is beneath.
    pub(crate) class: usize,
}

/// One class and the page that lists its things.
pub(crate) struct ClassPage {
    pub(crate) class:   Class,
    pub(crate) title:   String,
    pub(crate) route:   String,
    /// The names that several of its things have.
    // bounded: the things of the class.
    pub(crate) clashes: Vec<Clash>,
    /// Whether the website has room for the pages of its things.
    pub(crate) shown:   bool,
}

/// The pages of the things that RDF files describe.
#[derive(Default)]
pub struct ThingPages {
    // bounded: WEBSITE_MAX_PAGES pages, and the things without one.
    pub(crate) things:       Vec<ThingPage>,
    // bounded: the classes of the things.
    pub(crate) classes:      Vec<ClassPage>,
    /// The names that several classes have.
    // bounded: the classes of the things.
    pub(crate) clashes: Vec<Clash>,
    /// The thing with a page that each IRI names.
    // bounded: the named typed subjects of the RDF files.
    pub(crate) places: HashMap<NamedNode, usize>,
    /// The title of the thing that each IRI names, whether or not there is
    /// room for its page, and the names of the classes of things.
    // bounded: as `places`.
    names: Arc<HashMap<NamedNode, String>>,
    limit:                   Option<ThingLimit>,
    /// The classes that lost their pages for want of text.
    // bounded: as `classes`.
    pub(crate) crowded: Vec<LimitedClass>,
    /// The IRIs of their things.
    // bounded: as `places`.
    pub(crate) crowded_iris: HashSet<NamedNode>,
}

impl ThingPages {
    /// Plan at most `room` pages for the things among `candidates`.
    pub async fn plan(
        sources: Sources<'_>,
        candidates: Vec<Candidate>, // bounded: the instances of the RDF files.
        room: usize,
    ) -> Result<Self> {
        let Sources { view, collected, project, prefixes, elsewhere } = sources;
        let omitted = OmittedThings::read(view, project).await?;
        if omitted.all() || candidates.is_empty() {
            return Ok(Self::default());
        }
        let mut instances = Vec::new(); // bounded: `candidates`.
        for candidate in candidates {
            instances.extend(Instance::read(view, candidate).await?);
        }
        instances.sort_by(|left, right| left.iri.cmp(&right.iri));
        instances.dedup_by(|left, right| left.iri == right.iri);
        let broader = Broader::read(view).await?;
        let mut things = Thing::group(instances);
        things.retain(|thing| {
            !omitted.holds(thing, &broader) &&
                !thing
                    .classes()
                    .flat_map(|class| broader.with(class))
                    .any(|class| elsewhere.contains(&class))
        });
        if things.is_empty() {
            return Ok(Self::default());
        }
        let names = ClassNames::read(view, &things).await?;
        let mut classes = Vec::new(); // bounded: the classes of the things.
        for class in Class::of(&things, &broader) {
            let title = names.title(&class.iri, prefixes);
            classes.push((class, title));
        }
        let authored = Authored::read(collected).await?;
        let mut planned =
            Self::place(things, classes, &authored, prefixes, room);
        let known = Arc::make_mut(&mut planned.names);
        for (class, name) in names.links(prefixes) {
            known.entry(class).or_insert(name);
        }
        Ok(planned)
    }

    /// Give every class and thing its address, and pages to those there is
    /// room for. An address never depends on what there is room for.
    pub(crate) fn place(
        things: Vec<Thing>,            // bounded: the things.
        classes: Vec<(Class, String)>, // bounded: the classes of the things.
        authored: &Authored,
        prefixes: &BTreeMap<String, String>,
        room: usize,
    ) -> Self {
        let wanted: Vec<_> = classes
            .iter()
            .map(|(class, title)| {
                (
                    Segment::named(&class.iri, Some(title)),
                    &class.iri,
                )
            })
            .collect(); // bounded: the classes.
        let Addresses { routes, clashes } =
            Addresses::assign("", authored, &wanted);
        let mut places = vec![(0, String::new()); things.len()];
        let mut pages: Vec<ClassPage> = Vec::new(); // bounded: the classes.
        for ((class, title), route) in classes.into_iter().zip(routes) {
            let wanted: Vec<_> = class
                .own
                .iter()
                .map(|place| {
                    let thing = &things[*place];
                    (
                        Segment::named(
                            &thing.main.iri,
                            thing.name().as_deref(),
                        ),
                        &thing.main.iri,
                    )
                })
                .collect(); // bounded: the things.
            let beneath = Addresses::assign(&route, authored, &wanted);
            for (place, route) in class.own.iter().zip(beneath.routes) {
                places[*place] = (pages.len(), route);
            }
            // A clash is between places of `own`.
            let clashes = beneath
                .clashes
                .into_iter()
                .map(|clash| {
                    Clash {
                        of: clash
                            .of
                            .into_iter()
                            .map(|place| class.own[place])
                            .collect(),
                        ..clash
                    }
                })
                .collect();
            pages.push(ClassPage { class, title, route, clashes, shown: true });
        }
        let sizes: Vec<usize> = pages
            .iter()
            .map(|page| {
                page.class.own.len() +
                    page.clashes.len() +
                    list_pages(page.class.listed.len())
            })
            .collect(); // bounded: the classes.
        // One more page lists the classes.
        let room = room.saturating_sub(1 + clashes.len());
        for (page, kept) in pages.iter_mut().zip(kept(&sizes, room)) {
            page.shown = kept;
        }
        let mut planned = Self {
            things: things
                .into_iter()
                .zip(places)
                .map(|(thing, (class, route))| {
                    ThingPage {
                        title: title(thing.name(), &thing.main.iri, prefixes),
                        thing,
                        route,
                        class,
                    }
                })
                .collect(),
            classes: pages,
            clashes,
            ..Self::default()
        };
        planned.places = planned
            .things
            .iter()
            .enumerate()
            .filter(|(_, page)| planned.classes[page.class].shown)
            .flat_map(|(place, page)| {
                page.thing.iris().map(move |iri| (iri.clone(), place))
            })
            .collect();
        planned.names = Arc::new(
            planned
                .things
                .iter()
                .flat_map(|page| {
                    page.thing
                        .iris()
                        .map(|iri| (iri.clone(), page.title.clone()))
                })
                .collect(),
        );
        planned.limit = planned.without_pages(room, sizes.iter().sum());
        planned
    }

    /// The things that the website has no room for.
    fn without_pages(&self, room: usize, wanted: usize) -> Option<ThingLimit> {
        let classes: Vec<_> = self
            .classes
            .iter()
            .filter(|class| !class.shown)
            .map(ClassPage::limited)
            .collect(); // bounded: the classes.
        (!classes.is_empty()).then_some(ThingLimit::Pages {
            room,
            wanted,
            classes,
        })
    }

    /// The limit that kept things from having a page.
    pub(crate) fn limit(&self) -> Option<&ThingLimit> { self.limit.as_ref() }

    /// Whether no thing has a page.
    pub fn is_empty(&self) -> bool { self.places.is_empty() }

    /// Whether the thing that `iri` names has a page.
    pub fn has(&self, iri: &NamedNode) -> bool { self.places.contains_key(iri) }

    /// The name of each thing and class by its IRI, for the text of links.
    pub fn names(&self) -> &Arc<HashMap<NamedNode, String>> { &self.names }

    /// The place of the thing with a page that `iri` names.
    pub(crate) fn place_of(&self, iri: &NamedNode) -> Option<usize> {
        self.places.get(iri).copied()
    }

    /// The things that have a page.
    pub(crate) fn shown(&self) -> impl Iterator<Item = &ThingPage> {
        self.things
            .iter()
            .filter(|page| self.classes[page.class].shown)
    }

    /// The classes whose things have pages.
    pub(crate) fn shown_classes(&self) -> impl Iterator<Item = &ClassPage> {
        self.classes.iter().filter(|class| class.shown)
    }
}

/// The title of the page of `iri`.
pub(crate) fn title(
    label: Option<String>,
    iri: &NamedNode,
    prefixes: &BTreeMap<String, String>,
) -> String {
    let title = label
        .unwrap_or_else(|| AnnotatedTermDocumentor::compacted(prefixes, iri));
    if title.chars().count() <= TITLE_CHARS {
        return title;
    }
    title.chars().take(TITLE_CHARS).collect::<String>() + "…"
}

#[cfg(test)]
pub(crate) mod tests {
    use {super::*, crate::thing::tests::instance};

    /// `ships` ships and two berths, with room for `room` pages.
    pub(crate) fn harbour(ships: usize, room: usize) -> ThingPages {
        let mut instances: Vec<_> = (0..ships)
            .map(|ship| instance(&format!("ship{ship:05}"), "Ship", 1, &[]))
            .collect();
        for berth in ["a/Quay", "b/Quay"] {
            let mut berth = instance(berth, "Berth", 1, &[]);
            berth.name.observe(
                &NamedNode::new_unchecked(
                    grapharch_core::resource_name::LABELS[0],
                ),
                &oxrdf::Literal::new_simple_literal("Quay").into(),
            );
            instances.push(berth);
        }
        let mut alias = instance("vessel", "Ship", 0, &["ship00000"]);
        alias.files = vec!["other.ttl".into()];
        instances.push(alias);
        let things = Thing::group(instances);
        let classes = Class::of(&things, &Broader::default())
            .into_iter()
            .map(|class| {
                let title =
                    class.iri.as_str().rsplit('/').next().unwrap().to_owned();
                (class, title)
            })
            .collect();
        ThingPages::place(
            things,
            classes,
            &Authored::default(),
            &BTreeMap::new(),
            room,
        )
    }

    pub(crate) fn iri(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("https://harbour.example/{name}"))
    }

    #[test]
    fn every_thing_has_a_readable_address() {
        let pages = harbour(2, 100);
        assert!(pages.limit().is_none());
        let route = |name: &str| {
            let place = pages.place_of(&iri(name)).unwrap();
            pages.things[place].route.clone()
        };
        assert_eq!(route("ship00001"), "ship/ship00001/");
        // The other name leads to the same page.
        assert_eq!(route("vessel"), route("ship00000"));
        assert!(route("a/Quay").starts_with("berth/quay-"));
        assert_eq!(pages.classes[0].clashes[0].route, "berth/quay/");
        assert_eq!(pages.shown().count(), 4);
    }

    #[test]
    fn the_largest_class_gives_way_and_is_counted() {
        // Two berths, their list and the page of their name, and the index.
        let pages = harbour(50, 5);
        assert!(pages.has(&iri("a/Quay")) && !pages.has(&iri("ship00001")));
        assert_eq!(
            pages.limit(),
            Some(&ThingLimit::Pages {
                room:    4,
                wanted:  55,
                classes: vec![LimitedClass { iri: iri("Ship"), things: 50 }],
            })
        );
        // The address of a thing does not depend on the room.
        let berth = pages.place_of(&iri("a/Quay")).unwrap();
        assert_eq!(
            pages.things[berth].route,
            harbour(1, 100).things
                [harbour(1, 100).place_of(&iri("a/Quay")).unwrap()]
            .route
        );
        assert!(harbour(50, 0).is_empty());
    }
}
