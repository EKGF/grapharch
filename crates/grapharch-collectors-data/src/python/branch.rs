//! The branches of `if` and `try` statements that declare functions and
//! classes.
use {
    super::found::header,
    anyhow::{Context, Result},
    tree_sitter::Node,
};

/// Most characters of one condition; the source has the rest.
const CONDITION: usize = 200;

/// The branch of a statement, within the branches around it.
#[derive(Clone, Debug, Default)]
pub(super) struct Branch {
    /// The conditions as written, the outermost first.
    conditions: Vec<String>, // bounded: the nesting of one source file.
    /// The syntax node of the branch.
    block:      Option<usize>,
    /// Whether only type checkers read it.
    checkers:   bool,
}

/// What the test of an `if` statement means for its declarations.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Test {
    /// `__name__ == "__main__"`: the file runs as a script.
    Script,
    /// `TYPE_CHECKING`: a type checker reads the file.
    Checkers,
    /// `not TYPE_CHECKING`: the program runs.
    Program,
    Other,
}

impl Test {
    fn of(text: &str) -> Self {
        let words: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| if c == '\'' { '"' } else { c })
            .collect();
        if words == "__name__==\"__main__\"" ||
            words == "\"__main__\"==__name__"
        {
            return Self::Script;
        }
        let checks = |text: &str| {
            text.rsplit('.').next() == Some("TYPE_CHECKING") &&
                text.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        };
        let text = text.trim();
        if checks(text) {
            Self::Checkers
        } else if text
            .strip_prefix("not ")
            .is_some_and(|text| checks(text.trim()))
        {
            Self::Program
        } else {
            Self::Other
        }
    }
}

impl Branch {
    pub(super) fn block(&self) -> Option<usize> { self.block }

    pub(super) fn is_for_checkers(&self) -> bool { self.checkers }

    /// The conditions of the branch, when it has any.
    pub(super) fn condition(&self) -> Option<String> {
        (!self.conditions.is_empty()).then(|| self.conditions.join(", "))
    }

    /// The blocks of `node` that can declare something, when it is an `if` or
    /// `try` statement, each with its branch.
    pub(super) fn blocks<'a>(
        &self,
        node: Node<'a>,
        source: &str,
    ) -> Result<Vec<(Node<'a>, Self)>> {
        let test = match node.kind() {
            "if_statement" => {
                Test::of(
                    node.child_by_field_name("condition")
                        .context("Python if statement has no condition")?
                        .utf8_text(source.as_bytes())?,
                )
            },
            "try_statement" => Test::Other,
            _ => return Ok(Vec::new()),
        };
        let first = Self::block_of(node)?;
        let opening = Self::shortened(&header(node, first, source)?);
        let mut blocks = Vec::new(); // bounded: the clauses of one statement.
        match test {
            Test::Script => {},
            Test::Program => blocks.push((first, self.clone())),
            Test::Checkers | Test::Other => {
                blocks.push((
                    first,
                    self.within(first, opening.clone(), test == Test::Checkers),
                ));
            },
        }
        let mut cursor = node.walk();
        for clause in node.named_children(&mut cursor) {
            if !matches!(
                clause.kind(),
                "elif_clause" |
                    "else_clause" |
                    "except_clause" |
                    "except_group_clause" |
                    "finally_clause"
            ) {
                continue;
            }
            let block = Self::block_of(clause)?;
            let branch =
                if clause.kind() == "else_clause" && test == Test::Checkers {
                    self.clone()
                } else {
                    let own = Self::shortened(&header(clause, block, source)?);
                    self.within(
                        block,
                        format!("{opening} … {own}"),
                        clause.kind() == "else_clause" && test == Test::Program,
                    )
                };
            blocks.push((block, branch));
        }
        Ok(blocks)
    }

    fn within(
        &self,
        block: Node<'_>,
        condition: String,
        checkers: bool,
    ) -> Self {
        let mut conditions = self.conditions.clone();
        conditions.push(condition);
        Self {
            conditions,
            block: Some(block.id()),
            checkers: self.checkers || checkers,
        }
    }

    fn block_of(node: Node<'_>) -> Result<Node<'_>> {
        let mut cursor = node.walk();
        node.named_children(&mut cursor)
            .find(|child| child.kind() == "block")
            .context("Python branch has no block")
    }

    fn shortened(text: &str) -> String {
        match text.char_indices().nth(CONDITION) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text.to_owned(),
        }
    }
}
