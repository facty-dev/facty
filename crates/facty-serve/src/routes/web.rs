use laravel::prelude::*;

use crate::http::handlers::{bundles, needs, ontology, reviews, strategy};

pub fn routes(route: &mut Router) {
    route.get("/", needs::show);
    route.get("/bundles", bundles::show);
    route.get("/reviews", reviews::index);
    route.get("/reviews/{key}/{number}", reviews::show);
    route.get("/strategy", strategy::show);
    route.get("/strategy/brief", strategy::brief);
    route.get("/strategy/map", strategy::map);
    route.get("/ontology", ontology::show);
    route.get("/strategy/slices/{id}", strategy::slice);
    route.post("/strategy/goal", strategy::create_goal);
    route.post("/strategy/problems", strategy::create_problem);
    route.post("/strategy/problems/{id}/statement", strategy::restate_problem);
    route.post("/strategy/bets", strategy::create_bet);
    route.post("/strategy/slices", strategy::create_slice);
    route.post("/strategy/slices/{id}/spec", strategy::derive_spec);
    route.post("/strategy/bets/{id}/propose", strategy::propose_slices);
    route.post("/strategy/slices/{id}/run", strategy::start_run);
    route.post("/strategy/slices/{id}/merge", strategy::merge_slice);
    route.post("/strategy/slices/{id}/stage", strategy::set_stage);
    route.post("/strategy/slices/{id}/turn", strategy::turn_mode);
    route.post("/strategy/evidence", strategy::attach_evidence);
    route.post("/strategy/evaluate", strategy::evaluate);

    route.fallback(async || laravel::abort(404));
}
