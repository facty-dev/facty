use laravel::testing::prelude::*;

#[laravel::test]
async fn the_api_reports_laravels_version(app: Application) {
    app.get("/api/version")
        .await
        .assert_ok()
        .assert_json(json!({ "laravel": laravel::VERSION }));
}

#[laravel::test]
async fn the_api_lists_the_bundles(app: Application) {
    let response = app.get("/api/bundles").await;
    response.assert_ok();

    let body = response.json();
    assert!(
        body["count"].as_u64().unwrap_or(0) > 0,
        "expected a bundle count: {body}"
    );
    assert_eq!(
        body["bundles"][0]["verified"].as_bool(),
        Some(true),
        "the first bundle should verify: {body}"
    );
}
