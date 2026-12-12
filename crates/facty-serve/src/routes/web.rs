use laravel::prelude::*;

use crate::http::handlers::overview;

pub fn routes(route: &mut Router) {
    route.get("/", overview::show);

    route.fallback(async || laravel::abort(404));
}
