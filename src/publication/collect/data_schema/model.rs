//! What a schema declares: named entities and their fields.
use anyhow::{Result, ensure};

/// Most entities recorded per schema file.
pub(super) const MAX_ENTITIES: usize = 512;
/// Most fields recorded per entity.
pub(super) const MAX_FIELDS: usize = 256;

/// One table, type, message, record or model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entity {
    pub(crate) name:   String,
    // bounded: MAX_FIELDS.
    pub(crate) fields: Vec<String>,
}

/// The entities of one schema file, in declaration order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Schema {
    // bounded: MAX_ENTITIES.
    pub(crate) entities:  Vec<Entity>,
    /// More entities or fields exist than were recorded.
    pub(crate) truncated: bool,
}

impl Schema {
    /// Start an entity; `false` once the entity budget is exhausted.
    pub(crate) fn entity(&mut self, name: impl Into<String>) -> bool {
        if self.entities.len() == MAX_ENTITIES {
            self.truncated = true;
            return false;
        }
        self.entities
            .push(Entity { name: name.into(), fields: Vec::new() });
        true
    }

    /// Add a field to the latest entity.
    pub(crate) fn field(&mut self, name: impl Into<String>) -> Result<()> {
        let Some(entity) = self.entities.last_mut() else {
            ensure!(
                self.truncated,
                "a schema field precedes every entity"
            );
            return Ok(());
        };
        if entity.fields.len() == MAX_FIELDS {
            self.truncated = true;
        } else {
            entity.fields.push(name.into());
        }
        Ok(())
    }

    /// An entity with its fields at once.
    pub(crate) fn push(
        &mut self,
        name: impl Into<String>,
        fields: impl IntoIterator<Item = String>,
    ) -> Result<()> {
        if self.entity(name) {
            for field in fields {
                self.field(field)?;
            }
        }
        Ok(())
    }
}
