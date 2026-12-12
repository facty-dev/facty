//! The schema against the domain model.
//!
//! The dashboard owns the tables; `facty-model` owns the shape. Those are two
//! statements that only stay true together if something fails when they drift,
//! and this is that something: every field a node type serialises has a column
//! in the table that holds it, unless the test names where it went instead.
//!
//! A field added to `facty_model::ost::Experiment` without a migration therefore
//! fails here, with the column name the migration needs. That is the whole point
//! of the dashboard owning the schema: the database cannot quietly fall behind
//! the artifact.

use laravel::Application;
use laravel::db;
use schemars::schema_for;

/// Columns of a table, as the database names them.
async fn columns(table: &str) -> Vec<String> {
    let connection = db::default_connection().expect("a database connection");
    connection
        .schema()
        .columns(table)
        .await
        .unwrap_or_else(|e| panic!("{table} has no columns: {e}"))
        .into_iter()
        .map(|column| column.name)
        .collect()
}

/// The properties a type serialises, in `snake_case`.
fn fields_of(schema: &serde_json::Value, elsewhere: &[(&str, &[&str])]) -> Vec<String> {
    let properties = schema["properties"].as_object().expect("the schema has properties");
    let mut fields = Vec::new();
    for name in properties.keys() {
        match elsewhere.iter().find(|(nested, _)| nested == name) {
            Some((_, columns)) => fields.extend(columns.iter().map(|c| (*c).to_string())),
            None => fields.push(snake_case(name)),
        }
    }
    fields
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

async fn assert_projected(table: &str, schema: schemars::Schema, elsewhere: &[(&str, &[&str])]) {
    let schema = serde_json::to_value(&schema).expect("a schema is JSON");
    let columns = columns(table).await;
    let missing: Vec<String> = fields_of(&schema, elsewhere)
        .into_iter()
        .filter(|field| !columns.contains(field))
        .collect();
    assert!(
        missing.is_empty(),
        "{table} is missing a column for {missing:?}; add a migration or say in this test where the field is projected"
    );
}

/// The outcome, the problem, the bet and the slice: four tables, one per node
/// type, and every scalar field of each is a column.
#[laravel::test]
async fn every_field_of_a_strategy_node_is_a_column(_app: Application) {
    assert_projected(
        "strategy_goals",
        schema_for!(facty_model::ost::Goal),
        &[("evidence", &[])],
    )
    .await;
    assert_projected(
        "strategy_opportunities",
        schema_for!(facty_model::ost::Opportunity),
        // A link to another node is the link's column: `parent` is `parent_id`,
        // and the foreign key proves it points at a problem that exists.
        &[("parent", &["parent_id"]), ("evidence", &[])],
    )
    .await;
    assert_projected(
        "strategy_solutions",
        schema_for!(facty_model::ost::Solution),
        &[("opportunity", &["opportunity_id"]), ("evidence", &[])],
    )
    .await;
}

/// A slice is the node with nested parts, so this is the test that earns its
/// keep: the pass signal is five columns and the outcome is four, and both are
/// named here rather than looked up.
#[laravel::test]
async fn a_slice_flattens_its_signal_and_its_outcome(_app: Application) {
    assert_projected(
        "strategy_experiments",
        schema_for!(facty_model::ost::Experiment),
        &[
            (
                "passSignal",
                &[
                    "measure",
                    "threshold_kind",
                    "threshold_number",
                    "threshold_text",
                    "signal_source",
                ],
            ),
            (
                "outcome",
                &["outcome_at", "outcome_measured", "outcome_status", "outcome_artifact"],
            ),
            // A slice names its bet the same way every link does.
            ("solution", &["solution_id"]),
            // Evidence is a table of its own, one row per item, because it is a
            // list that grows and a node has many.
            ("evidence", &[]),
        ],
    )
    .await;
}

/// Evidence is one vocabulary across four node types, so it is one table with
/// the owner named by a pair of strings.
#[laravel::test]
async fn evidence_has_its_own_table_with_every_field(_app: Application) {
    assert_projected("strategy_evidence", schema_for!(facty_model::ost::Evidence), &[]).await;
    let columns = columns("strategy_evidence").await;
    for owner in ["owner_type", "owner_id"] {
        assert!(
            columns.contains(&owner.to_string()),
            "evidence names its owner: {columns:?}"
        );
    }
}

/// ltree and hstore are extensions, not built-in types, so a database that has
/// the tables but not the extensions is a database whose queries fail at run
/// time. This asks the catalogue rather than trusting the migration.
#[laravel::test]
async fn the_extensions_the_queries_need_are_installed(_app: Application) {
    let installed: Vec<String> = db::query!("select extname from pg_extension where extname in ('ltree', 'hstore')")
        .select()
        .await
        .expect("the catalogue is readable")
        .iter()
        .map(|row| row.try_get("extname").expect("extname"))
        .collect();
    assert_eq!(installed.len(), 2, "installed extensions: {installed:?}");
    assert!(installed.contains(&"ltree".to_string()));
    assert!(installed.contains(&"hstore".to_string()));
}

/// The ancestry column is what makes the tree queryable, so it exists and it is
/// indexed on the cast that the queries use.
#[laravel::test]
async fn the_problem_tree_carries_an_indexed_ancestry(_app: Application) {
    let columns = columns("strategy_opportunities").await;
    assert!(
        columns.contains(&"path".to_string()),
        "the ancestry column is missing: {columns:?}"
    );

    let index: Option<String> = db::query!(
        "select indexname from pg_indexes \
         where tablename = 'strategy_opportunities' and indexdef like '%gist%'"
    )
    .select()
    .await
    .expect("the catalogue is readable")
    .first()
    .map(|row| row.try_get("indexname").expect("indexname"));
    assert_eq!(
        index.as_deref(),
        Some("strategy_opportunities_path_gist"),
        "the ancestry is not indexed, so a subtree query walks the table"
    );
}

/// A frame's slots are an hstore, which is the column a new slot name does not
/// need a migration for.
#[laravel::test]
async fn a_frame_stores_its_slots_in_an_hstore(_app: Application) {
    let columns = db::default_connection()
        .expect("a database connection")
        .schema()
        .columns("judgement_frames")
        .await
        .expect("judgement_frames has columns");
    let slots = columns
        .iter()
        .find(|column| column.name == "slots")
        .expect("the frame has a slots column");
    assert_eq!(slots.type_name, "hstore", "the slots would need a migration each");

    let position = columns
        .iter()
        .find(|column| column.name == "position")
        .expect("a frame knows its place in the run");
    assert!(!position.nullable, "every frame has a position");
}
