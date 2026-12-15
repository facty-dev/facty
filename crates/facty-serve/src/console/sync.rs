use laravel::Error;
use laravel::console::{Console, command};

use crate::root;
use crate::services::{judgement, strategy};

/// Project the committed tree and the review records into the database.
///
/// The artifacts are the truth; this fills the tables a screen queries. It runs
/// nothing that spends money and changes no artifact, so it is safe to repeat.
///
/// It also reports what the projections saw, because the question a person has
/// when they reach for this command is "is anything out of date?" — and a sync
/// that printed only how many rows it wrote would answer a different one.
#[command("facty:sync")]
pub async fn facty_sync(console: &mut Console) -> laravel::Result<()> {
    let root = root::configured().map_err(|e| Error::msg(e.to_string()))?;

    let synced = strategy::sync(&root).await.map_err(Error::msg)?;
    console.info(format!(
        "Projected {} problem(s), {} bet(s), {} slice(s) and {} piece(s) of evidence from {}.",
        synced.opportunities,
        synced.solutions,
        synced.experiments,
        synced.evidence,
        root.display()
    ));

    let reviews = judgement::sync(&root).await.map_err(Error::msg)?;
    console.success(format!("Projected {reviews} verdict(s)."));

    console.info(judgement::watermark(&root).await.saying("verdicts"));
    console.info(strategy::watermark(&root).await.saying("nodes"));

    Ok(())
}
