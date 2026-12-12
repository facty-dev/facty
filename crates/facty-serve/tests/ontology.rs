//! The ontology row comes from a signed pack, not from a row somebody typed.
//!
//! The assertion that matters is not "a row exists" but "the row carries the
//! conventions the signature covered": the seeder loads through
//! `Bundle::load`, so a tampered pack seeds nothing at all.

use std::path::PathBuf;

use app::models::Ontology;
use laravel::Application;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[laravel::test]
async fn the_signed_pack_seeds_the_conventions_it_covers(_app: Application) {
    app::seeders::ontology::seed_from(&repo_root())
        .await
        .expect("the committed pack seeds");

    let row = Ontology::query()
        .find("ontology-facty-dev")
        .await
        .expect("the row is readable")
        .expect("the ontology is projected");

    assert_eq!(row.repo, "facty");
    // The document travels whole; the columns are the few facts a screen
    // filters on. Reading a field out of it is the caller's business.
    assert!(
        row.doc["source"]["path_pattern"]
            .as_str()
            .unwrap_or_default()
            .contains("crates"),
        "the document says where source lives: {}",
        row.doc
    );
    assert_eq!(row.doc["tests"]["framework"], "cargo test");
    assert!(!row.signed_by.is_empty(), "the row records the key that vouched for it");
}

/// Seeding twice replaces the row rather than duplicating it: a re-signature must
/// not leave the previous conventions behind.
#[laravel::test]
async fn seeding_twice_leaves_one_row(_app: Application) {
    app::seeders::ontology::seed_from(&repo_root())
        .await
        .expect("first seed");
    app::seeders::ontology::seed_from(&repo_root())
        .await
        .expect("second seed");

    let rows = Ontology::query().get().await.expect("rows are readable");
    assert_eq!(rows.len(), 1, "{rows:?}");
}

/// A checkout without the pack seeds nothing, and that is not an error: a target
/// repository carries its own ontology, not facty's.
#[laravel::test]
async fn a_checkout_without_the_pack_seeds_nothing(_app: Application) {
    let empty = std::env::temp_dir().join(format!("facty-no-pack-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("scratch");

    app::seeders::ontology::seed_from(&empty)
        .await
        .expect("an absent pack is not a failure");

    assert!(Ontology::query().get().await.expect("rows").is_empty());
    std::fs::remove_dir_all(&empty).ok();
}
