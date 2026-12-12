use laravel::prelude::*;

use crate::http::handlers::overview;

pub fn routes(route: &mut Router) {
    route.get("/version", async || {
        Json(serde_json::json!({ "laravel": laravel::VERSION }))
    });
    route.get("/bundles", overview::json);
}
