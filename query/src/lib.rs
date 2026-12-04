use arx_core::{Extensions, PluginError, runtime::ServicePlugin};
use gluesql::core::plan::StatementPlan;
use gluesql::core::translate::{IntoParamLiteral, ParamLiteral};
use gluesql::prelude::{Glue, MemoryStorage, Payload};
use prqlc::{Options, Target, sql::Dialect};

pub mod search;

pub use gluesql::prelude::Value;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PRQL: {0}")]
    Prql(String),
    #[error("SQL: {0}")]
    Sql(String),
    #[error("expected one read-only result table")]
    ExpectedTable,
    #[error("invalid relation: {0}")]
    InvalidRelation(&'static str),
    #[error("table provider {name}: {source}")]
    Provider {
        name: &'static str,
        #[source]
        source: PluginError,
    },
}

impl From<gluesql::core::error::Error> for Error {
    fn from(error: gluesql::core::error::Error) -> Self {
        Self::Sql(error.to_string())
    }
}

pub enum ColumnType {
    Text,
    Int128,
    Bool,
}

pub struct Column {
    pub name: &'static str,
    pub kind: ColumnType,
}

/// A plugin projects a typed, read-only snapshot of its own data.
pub struct Table {
    pub name: &'static str,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
}

pub struct TableProvider(Box<dyn Fn() -> Result<Table, PluginError>>);

impl TableProvider {
    pub fn new(read: impl Fn() -> Result<Table, PluginError> + 'static) -> Self {
        Self(Box::new(read))
    }
}

#[derive(Debug)]
pub struct QueryResult {
    pub sql: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

pub struct Query;

pub fn query_plugin() -> ServicePlugin {
    ServicePlugin::new("query", |context| context.publish(Query)).provides::<Query>()
}

impl Query {
    pub fn execute_registered(
        &self,
        services: &Extensions,
        prql: &str,
    ) -> Result<QueryResult, Error> {
        let mut providers: Vec<_> = services.contributions::<TableProvider>().collect();
        providers.sort_by_key(|(name, _)| *name);
        let tables = providers
            .into_iter()
            .map(|(name, provider)| {
                let table = (provider.0)().map_err(|source| Error::Provider { name, source })?;
                if table.name != name {
                    return Err(Error::InvalidRelation(
                        "named provider returned a different table",
                    ));
                }
                Ok(table)
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.execute(tables, prql)
    }

    pub fn execute(
        &self,
        tables: impl IntoIterator<Item = Table>,
        prql: &str,
    ) -> Result<QueryResult, Error> {
        self.execute_sql(tables, compile(prql)?)
    }

    fn execute_sql(
        &self,
        tables: impl IntoIterator<Item = Table>,
        sql: String,
    ) -> Result<QueryResult, Error> {
        let mut db = Glue::new(MemoryStorage::default());
        for table in tables {
            project(&mut db, table)?;
        }
        let plan = db.plan(&sql)?;
        let [query @ StatementPlan::Query(_)] = &plan[..] else {
            return Err(Error::ExpectedTable);
        };
        let Payload::Select { labels, rows } = db.execute_stmt(query)? else {
            return Err(Error::ExpectedTable);
        };
        Ok(QueryResult {
            sql,
            columns: labels,
            rows,
        })
    }
}

fn compile(prql: &str) -> Result<String, Error> {
    let options = Options::default()
        .with_target(Target::Sql(Some(Dialect::Postgres)))
        .with_signature_comment(false);
    prqlc::compile(prql, &options).map_err(|error| Error::Prql(error.to_string()))
}

fn project(db: &mut Glue<MemoryStorage>, table: Table) -> Result<(), Error> {
    let name = identifier(table.name)?;
    if table.columns.is_empty() {
        return Err(Error::InvalidRelation(
            "a table must have at least one column",
        ));
    }
    let columns = table
        .columns
        .iter()
        .map(|column| {
            let field = identifier(column.name)?;
            let kind = match column.kind {
                ColumnType::Text => "TEXT",
                ColumnType::Int128 => "INT128",
                ColumnType::Bool => "BOOLEAN",
            };
            Ok(format!("{field} {kind}"))
        })
        .collect::<Result<Vec<_>, Error>>()?
        .join(", ");
    db.execute(format!("CREATE TABLE {name} ({columns})"))?;
    let mut rows = table.rows.into_iter().peekable();
    while rows.peek().is_some() {
        let mut params = Vec::new();
        let mut tuples = Vec::new();
        for row in rows.by_ref().take(128) {
            if row.len() != table.columns.len() {
                return Err(Error::InvalidRelation(
                    "row does not match the relation schema",
                ));
            }
            let first = params.len() + 1;
            for (value, column) in row.into_iter().zip(&table.columns) {
                let param = match (value, &column.kind) {
                    (Value::Str(value), ColumnType::Text) => value.into_param_literal(),
                    (Value::I128(value), ColumnType::Int128) => value.into_param_literal(),
                    (Value::Bool(value), ColumnType::Bool) => value.into_param_literal(),
                    (Value::Null, _) => ParamLiteral::null(),
                    _ => return Err(Error::InvalidRelation("value does not match column type")),
                };
                params.push(param);
            }
            let placeholders = (first..=params.len())
                .map(|index| format!("${index}"))
                .collect::<Vec<_>>()
                .join(", ");
            tuples.push(format!("({placeholders})"));
        }
        let insert = format!("INSERT INTO {name} VALUES {}", tuples.join(", "));
        db.execute_with_params(insert, params)?;
    }
    Ok(())
}

fn identifier(name: &str) -> Result<String, Error> {
    let mut bytes = name.bytes();
    if bytes
        .next()
        .is_none_or(|byte| !byte.is_ascii_alphabetic() && byte != b'_')
        || !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(Error::InvalidRelation("invalid identifier"));
    }
    Ok(format!("\"{name}\""))
}
