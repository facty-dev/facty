use laravel::testing::prelude::*;

#[laravel::test]
async fn the_catalog_lists_the_signed_bundles(app: Application) {
    app.get("/bundles")
        .await
        .assert_ok()
        .assert_see("Signed bundles")
        .assert_see("adjudication-phantom-invoice")
        // the marker class is rendered only for a bundle that verifies, and
        // `tag bad` only for one that does not, so copy changes cannot mask it
        .assert_see("tag ok")
        .assert_dont_see("tag bad");
}

#[laravel::test]
async fn the_health_endpoint_answers(app: Application) {
    app.get("/up").await.assert_ok();
}
