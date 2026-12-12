//! The Strategy screen: the outcome, the problems under it, the bets, the slices.

use laravel::prelude::*;
use laravel::view::View;

use crate::root;
use crate::strategy::{self, Strategy};

fn data() -> Strategy {
    match root::find() {
        Ok(dir) => strategy::page(&dir),
        Err(error) => strategy::unavailable(error.to_string()),
    }
}

pub async fn show() -> View {
    view("strategy", data())
}

pub async fn json() -> Json<Strategy> {
    Json(data())
}
