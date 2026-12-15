use laravel::prelude::*;

use crate::http::handlers::{bundles, interview, needs, ontology, policy, questions, reviews, strategy};

pub fn routes(route: &mut Router) {
    route.get("/", needs::show);
    route.get("/bundles", bundles::show);
    route.get("/reviews", reviews::index);
    route.get("/reviews/{key}/{number}", reviews::show);
    route.get("/strategy", strategy::show);
    route.get("/strategy/brief", strategy::brief);
    route.get("/strategy/map", strategy::map);
    route.get("/strategy/interview", interview::start);
    route.get("/strategy/interview/problems", interview::problems);
    route.get("/strategy/interview/pick-problem", interview::pick_problem);
    route.get("/strategy/interview/bets/{problem}", interview::bets);
    route.get("/strategy/interview/pick-bet/{problem}", interview::pick_bet);
    route.get("/strategy/interview/slices/{solution}", interview::slices);
    route.get("/strategy/interview/done", interview::done);
    route.post("/strategy/interview/outcome", interview::post_outcome);
    route.post("/strategy/interview/problem", interview::post_problem);
    route.post("/strategy/interview/bet", interview::post_bet);
    route.post("/strategy/interview/slice", interview::post_slice);
    route.post("/strategy/interview/pick-problem", interview::post_pick_problem);
    route.post("/strategy/interview/pick-bet", interview::post_pick_bet);
    route.get("/policy", policy::show);
    route.get("/inbox", questions::index);
    route.post("/inbox/answer", questions::answer);
    route.post("/inbox/decline", questions::decline);
    route.get("/ontology", ontology::show);
    route.get("/strategy/slices/{id}", strategy::slice);
    route.post("/strategy/goal", strategy::create_goal);
    route.post("/strategy/problems", strategy::create_problem);
    route.post("/strategy/bets", strategy::create_bet);
    route.post("/strategy/slices", strategy::create_slice);
    route.post("/strategy/slices/{id}/spec", strategy::derive_spec);
    route.post("/strategy/bets/{id}/propose", strategy::propose_slices);
    route.post("/strategy/slices/{id}/run", strategy::start_run);
    route.post("/strategy/slices/{id}/merge", strategy::merge_slice);
    route.post("/strategy/slices/{id}/stage", strategy::set_stage);
    route.post("/strategy/slices/{id}/turn", strategy::turn_mode);
    route.post("/strategy/evidence", strategy::attach_evidence);
    route.post("/strategy/statements", strategy::restate);
    route.post("/strategy/evaluate", strategy::evaluate);

    route.fallback(async || laravel::abort(404));
}
