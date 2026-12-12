use laravel::prelude::*;

use crate::http::handlers::{bundles, needs, ontology, reviews, strategy};

pub fn routes(route: &mut Router) {
    route.get("/version", async || {
        Json(serde_json::json!({ "laravel": laravel::VERSION }))
    });
    route.get("/bundles", bundles::json);
    route.get("/needs", needs::json);
    route.get("/reviews", reviews::index_json);
    route.get("/reviews/{key}/{number}", reviews::show_json);
    route.get("/strategy", strategy::json);
    route.get("/ontology", ontology::json);
    route.get("/strategy/slices/{id}", strategy::slice_json);
    route.get("/strategy/problems/{id}", strategy::subtree_json);
}
