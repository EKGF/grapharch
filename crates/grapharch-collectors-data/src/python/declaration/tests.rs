use super::*;

/// The declarations of `source`, each with its condition and variants, as
/// `kind name:line (condition) [kind name:line signature (condition)]`.
fn read(source: &str) -> Vec<String> {
    let mut declarations = Declaration::read(source, "harbour.py").unwrap();
    declarations.sort_by_key(|declaration| declaration.line);
    let under = |condition: &Option<String>| {
        condition
            .as_ref()
            .map(|condition| format!(" ({condition})"))
            .unwrap_or_default()
    };
    declarations
        .into_iter()
        .map(|declaration| {
            let variants: String = declaration
                .variants
                .iter()
                .map(|variant| {
                    format!(
                        " [{} {}:{} {}{}]",
                        variant.kind,
                        variant.name,
                        variant.line,
                        variant.signature,
                        under(&variant.condition)
                    )
                })
                .collect();
            format!(
                "{} {}:{}{}{}{variants}",
                declaration.kind,
                declaration.name,
                declaration.line,
                under(&declaration.condition),
                if declaration.checkers {
                    " checkers"
                } else {
                    ""
                }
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

#[test]
fn a_declaration_in_one_branch_has_its_condition() {
    assert_eq!(
        read(
            "try:\n    from fast import berth\nexcept ImportError:\n    def \
             berth(ship): pass\nif a:\n    if b:\n        class Quay:\n            \
             def moor(self): pass\n"
        ),
        [
            "function berth:4 (try … except ImportError)",
            "class Quay:7 (if a, if b)",
            "method Quay.moor:8 (if a, if b)",
        ]
    );
}

#[test]
fn branches_declare_alternatives_of_one_name() {
    assert_eq!(
        read(
            "if a:\n    def berth(ship): pass\nelif b:\n    async def \
             berth(ship, quay): pass\nelse:\n    def berth(): pass\n"
        ),
        [
            "function berth:2 [function berth:2 def berth(ship) (if a)] \
             [async function berth:4 async def berth(ship, quay) (if a … elif \
             b)] [function berth:6 def berth() (if a … else)]"
        ]
    );
}

#[test]
fn a_declaration_outside_the_branches_leads() {
    assert_eq!(
        read("if a:\n    def berth(ship): pass\ndef berth(): pass\n"),
        ["function berth:3 [function berth:2 def berth(ship) (if a)]"]
    );
}

#[test]
fn the_alternatives_of_a_class_share_their_members() {
    assert_eq!(
        read(
            "if a:\n    class Quay(Base):\n        def moor(self): \
             pass\n        def leave(self): pass\nelse:\n    class \
             Quay:\n        def moor(self, ship): pass\n"
        ),
        [
            "class Quay:2 [class Quay:2 class Quay(Base) (if a)] [class \
             Quay:6 class Quay (if a … else)]",
            "method Quay.moor:3 [method Quay.moor:3 def moor(self) (if a)] \
             [method Quay.moor:7 def moor(self, ship) (if a … else)]",
            "method Quay.leave:4 (if a)",
        ]
    );
}

#[test]
fn a_name_repeated_within_a_branch_stays_a_declaration() {
    assert_eq!(
        read(
            "if a:\n    def berth(): pass\n    def berth(): pass\nelse:\n    \
             def berth(): pass\n"
        ),
        [
            "function berth:2 [function berth:2 def berth() (if a)] [function \
             berth:5 def berth() (if a … else)]",
            "function berth:3 (if a)",
        ]
    );
}

#[test]
fn overloads_in_a_branch_belong_to_the_function() {
    assert_eq!(
        read(
            "if a:\n    @overload\n    def berth(ship: int): ...\n    \
             @overload\n    def berth(ship: str): ...\n    def berth(ship): \
             pass\n"
        ),
        [
            "function berth:6 (if a) [overload berth:3 def berth(ship: int) \
             (if a)] [overload berth:5 def berth(ship: str) (if a)]"
        ]
    );
}

#[test]
fn what_only_type_checkers_read_is_marked_or_left_out() {
    assert_eq!(
        read(
            "if TYPE_CHECKING:\n    def berth(): ...\n    def quay(): \
             ...\n    class Tide:\n        def rise(self): ...\nelse:\n    def \
             quay(): pass\nif not typing.TYPE_CHECKING:\n    class Tide: \
             pass\n"
        ),
        [
            "function berth:2 (if TYPE_CHECKING) checkers",
            "function quay:7",
            "class Tide:9",
        ]
    );
}

#[test]
fn scripts_and_function_bodies_declare_nothing() {
    assert_eq!(
        read(
            "def berth():\n    if a:\n        def inner(): pass\nif __name__ \
             == '__main__':\n    def main(): pass\n    main()\n"
        ),
        ["function berth:1"]
    );
}
