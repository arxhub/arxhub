use crate::{Column, ColumnType, Query, Table, Value, compile};
use arx_core::{PluginError, object::ObjectRef, runtime::ServicePlugin};
use caseless::Caseless;
use std::{collections::HashSet, rc::Rc};
use unicode_normalization::UnicodeNormalization;

pub const SEARCH_PRQL: &str = r#"
let literal_position = pattern contents -> s"POSITION({pattern} IN {contents})"

from unit = search_units
join q = search_params (unit.space_id == q.active_space)
filter (q.all_plugins || unit.plugin_id == q.scope_plugin)
filter (q.all_kinds || unit.kind == q.scope_kind)
filter ((literal_position q.needle unit.folded_label) > 0 || (literal_position q.needle unit.folded_context) > 0 || (literal_position q.needle unit.folded_text) > 0)
select {
    unit.row_index,
    priority = case [
        unit.folded_label == q.needle => 0,
        (literal_position q.needle unit.folded_label) == 1 => 1,
        (literal_position q.needle unit.folded_label) > 0 => 2,
        (literal_position q.needle unit.folded_context) > 0 => 3,
        true => 4,
    ],
    unit.folded_label, unit.plugin_id, unit.object_id, unit.has_part, unit.part_id, unit.kind, unit.folded_context,
}
sort {priority, folded_label, plugin_id, object_id, has_part, part_id, kind, folded_context, row_index}
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchUnit {
    pub target: ObjectRef,
    pub kind: String,
    pub label: String,
    pub context: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SearchHit {
    pub target: ObjectRef,
    pub kind: String,
    pub label: String,
    pub context: String,
}

impl From<SearchUnit> for SearchHit {
    fn from(unit: SearchUnit) -> Self {
        Self {
            target: unit.target,
            kind: unit.kind,
            label: unit.label,
            context: unit.context,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SearchScope<'a> {
    pub plugin: Option<&'a str>,
    pub kind: Option<&'a str>,
}

type ReadSource<C> = dyn Fn(&C, &str) -> Result<Vec<SearchUnit>, PluginError>;

/// Register under the same plugin ID used by the source's object addresses.
pub struct SearchSource<C>(Rc<ReadSource<C>>);

impl<C> SearchSource<C> {
    pub fn new(read: impl Fn(&C, &str) -> Result<Vec<SearchUnit>, PluginError> + 'static) -> Self {
        Self(Rc::new(read))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error(transparent)]
    Query(#[from] crate::Error),
    #[error("search source {plugin}: {source}")]
    Source {
        plugin: &'static str,
        #[source]
        source: PluginError,
    },
    #[error("search query returned an invalid row index")]
    InvalidResult,
}

pub struct Search<C> {
    sql: String,
    sources: Vec<(&'static str, Rc<ReadSource<C>>)>,
}

pub fn search_plugin<C: 'static>() -> ServicePlugin {
    ServicePlugin::new("search", |context| {
        let sources = context
            .contributions::<SearchSource<C>>()?
            .map(|(plugin, source)| (plugin, Rc::clone(&source.0)))
            .collect();
        context.publish(Search {
            sql: compile(SEARCH_PRQL)?,
            sources,
        })
    })
    .collects::<SearchSource<C>>()
    .provides::<Search<C>>()
}

impl<C> Search<C> {
    pub fn search(
        &self,
        context: &C,
        space: &str,
        text: &str,
        scope: SearchScope<'_>,
    ) -> Result<Vec<SearchHit>, SearchError> {
        let text = text.trim();
        if space.is_empty() || text.is_empty() {
            return Ok(vec![]);
        }

        let mut hits = Vec::new();
        let mut rows = Vec::new();
        self.visit(context, space, scope.plugin, |unit| {
            let target = &unit.target;
            rows.push(vec![
                Value::I128(hits.len() as i128),
                Value::Str(target.space.clone()),
                Value::Str(target.plugin.clone()),
                Value::Str(target.object.clone()),
                Value::Bool(target.part.is_some()),
                Value::Str(target.part.clone().unwrap_or_default()),
                Value::Str(unit.kind.clone()),
                Value::Str(fold(&unit.label)),
                Value::Str(fold(&unit.context)),
                Value::Str(fold(&unit.text)),
            ]);
            hits.push(Some(SearchHit::from(unit)));
        })?;
        if hits.is_empty() {
            return Ok(vec![]);
        }

        use ColumnType::{Bool, Int128, Text};
        let units = table(
            "search_units",
            [
                ("row_index", Int128),
                ("space_id", Text),
                ("plugin_id", Text),
                ("object_id", Text),
                ("has_part", Bool),
                ("part_id", Text),
                ("kind", Text),
                ("folded_label", Text),
                ("folded_context", Text),
                ("folded_text", Text),
            ],
            rows,
        );
        let params = table(
            "search_params",
            [
                ("active_space", Text),
                ("needle", Text),
                ("all_plugins", Bool),
                ("scope_plugin", Text),
                ("all_kinds", Bool),
                ("scope_kind", Text),
            ],
            vec![vec![
                Value::Str(space.into()),
                Value::Str(fold(text)),
                Value::Bool(scope.plugin.is_none()),
                Value::Str(scope.plugin.unwrap_or_default().into()),
                Value::Bool(scope.kind.is_none()),
                Value::Str(scope.kind.unwrap_or_default().into()),
            ]],
        );
        let result = Query.execute_sql([units, params], self.sql.clone())?;
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for row in result.rows {
            let [Value::I128(index), ..] = row.as_slice() else {
                return Err(SearchError::InvalidResult);
            };
            let index = usize::try_from(*index).map_err(|_| SearchError::InvalidResult)?;
            let hit = hits
                .get_mut(index)
                .and_then(Option::take)
                .ok_or(SearchError::InvalidResult)?;
            if seen.insert(hit.target.clone()) {
                found.push(hit);
            }
        }
        Ok(found)
    }

    /// One row per address from the same providers used by quick search.
    pub fn units(&self, context: &C, space: &str) -> Result<Table, SearchError> {
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        self.visit(context, space, None, |unit| {
            if seen.insert(unit.target.clone()) {
                let ObjectRef {
                    space,
                    plugin,
                    object,
                    part,
                } = unit.target;
                rows.push(vec![
                    Value::Str(space),
                    Value::Str(plugin),
                    Value::Str(object),
                    part.map_or(Value::Null, Value::Str),
                    Value::Str(unit.kind),
                    Value::Str(unit.label),
                    Value::Str(unit.context),
                    Value::Str(unit.text),
                ]);
            }
        })?;
        let columns = [
            "space_id",
            "plugin_id",
            "object_id",
            "part_id",
            "kind",
            "label",
            "context",
            "body",
        ]
        .map(|column| (column, ColumnType::Text));
        Ok(table("units", columns, rows))
    }

    fn visit(
        &self,
        context: &C,
        space: &str,
        owner: Option<&str>,
        mut consume: impl FnMut(SearchUnit),
    ) -> Result<(), SearchError> {
        if !space.is_empty() {
            for (plugin, source) in &self.sources {
                if owner.is_none_or(|selected| selected == *plugin) {
                    read(source.as_ref(), context, space, plugin)?.for_each(&mut consume);
                }
            }
        }
        Ok(())
    }

    pub fn resolve(
        &self,
        context: &C,
        space: &str,
        target: &ObjectRef,
    ) -> Result<Option<SearchHit>, SearchError> {
        if space.is_empty() || target.space != space {
            return Ok(None);
        }
        let Some((plugin, source)) = self
            .sources
            .iter()
            .find(|(plugin, _)| *plugin == target.plugin)
        else {
            return Ok(None);
        };
        Ok(read(source.as_ref(), context, space, plugin)?
            .find(|unit| unit.target == *target)
            .map(SearchHit::from))
    }
}

fn read<'a, C>(
    source: &ReadSource<C>,
    context: &C,
    space: &'a str,
    plugin: &'static str,
) -> Result<impl Iterator<Item = SearchUnit> + 'a, SearchError> {
    let units = source(context, space).map_err(|source| SearchError::Source { plugin, source })?;
    Ok(units
        .into_iter()
        .filter(move |unit| unit.target.space == space && unit.target.plugin == plugin))
}

fn fold(text: &str) -> String {
    text.nfd().default_case_fold().nfc().collect()
}

fn table(
    name: &'static str,
    columns: impl IntoIterator<Item = (&'static str, ColumnType)>,
    rows: Vec<Vec<Value>>,
) -> Table {
    Table {
        name,
        columns: columns
            .into_iter()
            .map(|(name, kind)| Column { name, kind })
            .collect(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_prql_compiles_to_the_read_only_search_query() {
        let sql = compile(SEARCH_PRQL).unwrap();
        assert!(sql.starts_with("SELECT"));
        assert!(sql.contains("POSITION("));
        assert!(sql.contains("ORDER BY"));
    }
}
