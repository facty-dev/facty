//! The inbox's screen and the two writes behind it.
//!
//! A question is raised by the gate when it could not read a claim, and answered by a
//! person who could. Both writes go through [`crate::inbox`], which goes through the same
//! store the CLI's `facty answer` uses — so the page and the terminal cannot disagree
//! about who answered what.
//!
//! There is no team tier yet, so the name is asked for rather than assumed. A fabricated
//! identity would be worse than an asked one; when auth lands this becomes
//! `Authenticated(user)` and nothing else changes.

use laravel::prelude::*;
use laravel::view::View;

use crate::inbox;
use crate::root;

fn page() -> View {
    let data = match root::configured() {
        Ok(dir) => inbox::page(&dir),
        Err(error) => inbox::unavailable(error.to_string()),
    };
    view("inbox", data)
}

pub async fn index() -> View {
    page()
}

/// A question is settled by answering it: `held` is whether the claim was satisfied.
#[laravel::input]
pub struct AnswerForm {
    id: Option<String>,
    /// `yes` or `no`, as the form's two buttons send it.
    held: Option<String>,
    because: Option<String>,
    by: Option<String>,
}

pub async fn answer(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<AnswerForm>()?;
    let Some(id) = given(form.id) else {
        return Ok(Redirect::to("/inbox").with("error", "No question was named."));
    };
    let Some(by) = given(form.by) else {
        return Ok(Redirect::to("/inbox").with(
            "error",
            "Say who is answering: an answer nobody signed is not evidence.",
        ));
    };
    let Some(because) = given(form.because) else {
        return Ok(Redirect::to("/inbox").with(
            "error",
            "Say what you saw. The words become the evidence a reader checks.",
        ));
    };
    let held = form.held.as_deref() == Some("yes");
    let done = root::configured().map_err(|error| error.to_string()).and_then(|dir| {
        inbox::answer(&dir, &id, held, &because, &by, &laravel::now().to_string())
            .map(|_| ())
            .map_err(|error| error.to_string())
    });
    Ok(match done {
        Ok(()) => Redirect::to("/inbox").with("status", "Answered. The next gate run reads it."),
        Err(error) => Redirect::to("/inbox").with("error", error),
    })
}

/// A decline is a result too, so it needs a reason.
#[laravel::input]
pub struct DeclineForm {
    id: Option<String>,
    because: Option<String>,
    by: Option<String>,
}

pub async fn decline(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<DeclineForm>()?;
    let Some(id) = given(form.id) else {
        return Ok(Redirect::to("/inbox").with("error", "No question was named."));
    };
    let Some(by) = given(form.by) else {
        return Ok(Redirect::to("/inbox").with("error", "Say who is declining, and why."));
    };
    let Some(because) = given(form.because) else {
        return Ok(Redirect::to("/inbox").with(
            "error",
            "Say why it cannot be answered. A decline with no reason is a hole.",
        ));
    };
    let done = root::configured().map_err(|error| error.to_string()).and_then(|dir| {
        inbox::decline(&dir, &id, &because, &by, &laravel::now().to_string())
            .map(|_| ())
            .map_err(|error| error.to_string())
    });
    Ok(match done {
        Ok(()) => Redirect::to("/inbox").with("status", "Declined. It stays on the page."),
        Err(error) => Redirect::to("/inbox").with("error", error),
    })
}

/// A form field that arrived but said nothing is the same as one that did not arrive.
fn given(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}
