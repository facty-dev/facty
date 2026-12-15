//! The policy page: what the system may do here, read from the artifacts that decide it.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-policy-web-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".facty")).expect("scratch");
    dir
}

/// A checkout with no policy artifacts renders the defaults, and says merging is not
/// licensed rather than leaving the reader to infer it.
#[laravel::test]
async fn an_unlicensed_checkout_says_nothing_may_merge(_app: Application) {
    let root = scratch("bare");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/policy")
        .await
        .assert_ok()
        .assert_see("What a finding obliges")
        .assert_see("the default")
        .assert_see("Nothing licenses merging in this checkout")
        .assert_see("auto-merge.json")
        .assert_see("What evidence counts");
    let _ = std::fs::remove_dir_all(&root);
}

/// An opted-in repository names the licence and the person, and the verb table shows the
/// merge licensed while the pack verbs stay licensed by the pack.
#[laravel::test]
async fn a_licensed_checkout_names_who_allowed_the_merge(_app: Application) {
    let root = scratch("licensed");
    std::fs::write(
        root.join(".facty/auto-merge.json"),
        r#"{"enabled": true, "licence": "policy:auto-merge@1", "by": "chart"}"#,
    )
    .expect("policy");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/policy")
        .await
        .assert_ok()
        .assert_see("policy:auto-merge@1")
        .assert_see("chart")
        .assert_see("the pack")
        .assert_see("Licensed by");
    let _ = std::fs::remove_dir_all(&root);
}

/// The evidence table says which class may eliminate, which is the rule the whole
/// credibility model rests on.
#[laravel::test]
async fn the_evidence_table_says_which_class_may_eliminate(_app: Application) {
    let root = scratch("evidence");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/policy")
        .await
        .assert_ok()
        .assert_see("direct")
        .assert_see("hearsay")
        .assert_see("orders only");
    let _ = std::fs::remove_dir_all(&root);
}
