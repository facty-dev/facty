//! The front door: what needs a person now.

use laravel::prelude::*;
use laravel::view::View;

use crate::needs::{self, Queue};
use crate::root;

fn data() -> Queue {
    match root::configured() {
        Ok(dir) => needs::queue(&dir),
        Err(e) => needs::unreadable(e.to_string()),
    }
}

pub async fn show() -> View {
    view("needs", data())
}

pub async fn json() -> Json<Queue> {
    Json(data())
}
