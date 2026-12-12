use laravel::prelude::*;

use crate::http::handlers::{overview, reviews, strategy};

pub fn routes(route: &mut Router) {
    route.get("/", overview::show);
    route.get("/reviews", reviews::index);
    route.get("/reviews/{key}/{number}", reviews::show);
    route.get("/strategy", strategy::show);

    route.fallback(async || laravel::abort(404));
}
