use serde::{Deserialize, Serialize};

/// A durable address shared by domain plugins. Names and filesystem paths can change.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ObjectRef {
    pub space: String,
    pub plugin: String,
    pub object: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

impl ObjectRef {
    pub fn new(
        space: impl Into<String>,
        plugin: impl Into<String>,
        object: impl Into<String>,
    ) -> Self {
        Self {
            space: space.into(),
            plugin: plugin.into(),
            object: object.into(),
            part: None,
        }
    }

    pub fn with_part(mut self, part: impl Into<String>) -> Self {
        self.part = Some(part.into());
        self
    }
}
