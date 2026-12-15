//! The policy page: what this system may do here, and who allowed it.

use laravel::prelude::*;
use laravel::view::View;

use crate::policy;
use crate::root;

pub async fn show() -> View {
    let data = match root::configured() {
        Ok(dir) => policy::page(&dir),
        Err(error) => policy::unavailable(error.to_string()),
    };
    view("policy", data)
}
