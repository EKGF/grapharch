use super::*;

/// The declarations of `source`, each with its variants, as
/// `kind name:line [kind name:line signature]`.
fn read(source: &str) -> Vec<String> {
    let mut declarations = Declaration::read(source, "harbour.py").unwrap();
    declarations.sort_by_key(|declaration| declaration.line);
    declarations
        .into_iter()
        .map(|declaration| {
            let variants: String = declaration
                .variants
                .iter()
                .map(|variant| {
                    format!(
                        " [{} {}:{} {}]",
                        variant.kind,
                        variant.name,
                        variant.line,
                        variant.signature
                    )
                })
                .collect();
            format!(
                "{} {}:{}{variants}",
                declaration.kind, declaration.name, declaration.line
            )
        })
        .collect()
}

#[test]
fn overloads_are_variants_of_the_implementation() {
    assert_eq!(
        read(
            "@overload\ndef berth(ship: int) -> str: \
             ...\n@typing.overload\ndef berth(ship: str = \"a  b\") -> str: \
             ...\nasync def berth(ship): pass\n"
        ),
        [
            "async function berth:5 [overload berth:2 def berth(ship: int) -> \
             str] [overload berth:4 def berth(ship: str = \"a  b\") -> str]"
        ]
    );
}

#[test]
fn overloads_without_an_implementation_are_one_method() {
    assert_eq!(
        read(
            "class Quay:\n    @overload\n    def moor(self, ship: int): \
             ...\n    @overload\n    def moor(self, ship: str): ...\n"
        ),
        [
            "class Quay:1",
            "method Quay.moor:3 [overload Quay.moor:3 def moor(self, ship: \
             int)] [overload Quay.moor:5 def moor(self, ship: str)]"
        ]
    );
}

#[test]
fn unnamed_registrations_are_variants_of_their_function() {
    assert_eq!(
        read(
            "@singledispatch\ndef area(ship): pass\n@area.register\ndef \
             _(ship: int): pass\n@area.register(str)\ndef _(ship): \
             pass\n@area.register\ndef area_of_float(ship: float): pass\n"
        ),
        [
            "function area:2 [registration _:4 def _(ship: int)] \
             [registration _:6 def _(ship)]",
            "function area_of_float:8",
        ]
    );
}

#[test]
fn registrations_of_a_function_from_elsewhere_are_one_function() {
    assert_eq!(
        read(
            "@area.register\ndef _(ship: int): pass\n@area.register\ndef \
             _(ship: str): pass\n"
        ),
        [
            "function _:2 [registration _:2 def _(ship: int)] [registration \
             _:4 def _(ship: str)]"
        ]
    );
}

#[test]
fn a_getter_that_replaces_an_earlier_one_is_a_variant() {
    assert_eq!(
        read(
            "class Quay:\n    @property\n    def depth(self): pass\n    \
             @depth.getter\n    def depth(self): pass\n    @depth.setter\n    \
             def depth(self, depth): pass\n    @depth.deleter\n    def \
             depth(self): pass\n"
        ),
        [
            "class Quay:1",
            "property getter Quay.depth:3 [property getter Quay.depth:5 def \
             depth(self)]",
            "property setter Quay.depth:7",
            "property deleter Quay.depth:9",
        ]
    );
}

#[test]
fn a_name_that_is_declared_again_stays_a_declaration() {
    assert_eq!(
        read(
            "@overload\ndef berth(ship: int): ...\ndef berth(ship): \
             pass\n@cache\ndef berth(ship): pass\nclass Quay: pass\nclass \
             Quay: pass\n"
        ),
        [
            "function berth:3 [overload berth:2 def berth(ship: int)]",
            "function berth:5",
            "class Quay:6",
            "class Quay:7",
        ]
    );
}

#[test]
fn a_signature_of_several_lines_is_shown_on_one() {
    assert_eq!(
        read(
            "@overload\ndef berth(\n    ship: int,  # its number\n    # The \
             place.\n    quay: dict[\n        str, int\n    ],\n) -> str:  # \
             a name\n    ...\ndef berth(ship, quay): pass\n"
        ),
        [
            "function berth:10 [overload berth:2 def berth(ship: int, quay: \
             dict[str, int]) -> str]"
        ]
    );
}
