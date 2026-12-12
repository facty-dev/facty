use laravel::prelude::*;

use crate::http::handlers::{overview, reviews};

pub fn routes(route: &mut Router) {
    route.get("/", overview::show);
    route.get("/reviews", reviews::index);
    route.get("/reviews/{key}/{number}", reviews::show);

    route.fallback(async || laravel::abort(404));
}
