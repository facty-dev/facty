//! Retrieval against a real database: the query, the exclusion and the replay.
//!
//! Three claims, and none of them is provable without Postgres: that `<=>` orders by
//! distance the way a prior assumes, that the subject is excluded by the query rather
//! than filtered afterwards, and that a replay reads the pinned set instead of
//! recomputing it. So these write real vectors into the real table and read them back
//! through the same code the screens and the build use.

use app::services::retrieval::{self, Work};
use facty_gate::prior::{NeighbourSet, Refusal};
use laravel::Application;

const MODEL: &str = "knn@test-embed, 1024";

/// A unit vector with one dimension set, which makes the distance arithmetic readable:
/// two of these are `sqrt(2)` apart, and one from `a` is `sqrt(2)/2`… except that an
/// index over unit vectors is easiest to reason about by construction. Here each vector
/// is one-hot, so the cosine distance between any two is exactly 1 and a vector against
/// itself is 0 — which is what makes the exclusion test meaningful.
fn one_hot(at: usize) -> Vec<f32> {
    let mut vector = vec![0.0; 1024];
    vector[at] = 1.0;
    vector
}

/// A vector near `one_hot(at)` but not equal: half the first dimension, half another.
fn near(at: usize, other: usize) -> Vec<f32> {
    let mut vector = vec![0.0; 1024];
    vector[at] = 0.9;
    vector[other] = 0.1;
    vector
}

fn work(id: &str, outcome: &str, settled_by: &str, text: &str) -> Work {
    Work {
        id: id.into(),
        kind: "pull_request".into(),
        text: text.into(),
        outcome: outcome.into(),
        settled_by: settled_by.into(),
        settled_at: Some("2026-12-15T03:00:00Z".into()),
        embedded_by: None,
    }
}

/// The query orders by cosine distance and the nearest neighbour of a one-hot vector is
/// the row on the same dimension.
#[laravel::test]
async fn the_nearest_rows_come_back_in_order_of_distance(_app: Application) {
    retrieval::upsert(&work("o/r#1", "merged", "merge", "one"), Some(&one_hot(1)), MODEL)
        .await
        .expect("row 1");
    retrieval::upsert(&work("o/r#2", "blocked", "merge", "two"), Some(&one_hot(2)), MODEL)
        .await
        .expect("row 2");
    retrieval::upsert(&work("o/r#3", "merged", "merge", "three"), Some(&near(1, 3)), MODEL)
        .await
        .expect("row 3");

    let found = retrieval::nearest("o/r#9", &one_hot(1), 3)
        .await
        .expect("the query runs");
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].work, "o/r#1", "exactly on the dimension");
    assert_eq!(found[1].work, "o/r#3", "mostly on it");
    assert_eq!(found[2].work, "o/r#2", "orthogonal");
    assert!(found[0].distance < found[1].distance);
    assert!(found[1].distance < found[2].distance);
    assert_eq!(found[0].outcome, "merged", "the outcome travels with the neighbour");
}

/// The subject is excluded by the query. Filtering afterwards would break the sample:
/// the caller asked for two and would get one.
#[laravel::test]
async fn the_subject_is_never_its_own_neighbour(_app: Application) {
    retrieval::upsert(&work("o/r#1", "merged", "merge", "one"), Some(&one_hot(1)), MODEL)
        .await
        .expect("row 1");
    retrieval::upsert(&work("o/r#2", "blocked", "merge", "two"), Some(&near(1, 2)), MODEL)
        .await
        .expect("row 2");
    retrieval::upsert(&work("o/r#3", "merged", "merge", "three"), Some(&one_hot(3)), MODEL)
        .await
        .expect("row 3");

    let found = retrieval::nearest("o/r#1", &one_hot(1), 2)
        .await
        .expect("the query runs");
    assert_eq!(found.len(), 2, "two were asked for and two came back");
    assert!(found.iter().all(|neighbour| neighbour.work != "o/r#1"));

    // And the guard behind it still refuses a set built by hand with the subject in it.
    let set = NeighbourSet {
        subject: "o/r#1".into(),
        method: MODEL.into(),
        index: "sha256:x".into(),
        k: 1,
        neighbours: vec![facty_gate::prior::Neighbour {
            work: "o/r#1".into(),
            outcome: "merged".into(),
            settled_by: "merge".into(),
            distance: 0.0,
        }],
    };
    assert_eq!(
        facty_gate::prior::prior(&set).unwrap_err(),
        Refusal::CitesItself("o/r#1".into())
    );
}

/// A pass pins its set, and a replay reads the same set back — not a recomputation.
#[laravel::test]
async fn a_replay_reproduces_the_pinned_set(_app: Application) {
    for (index, outcome) in [(1, "merged"), (2, "merged"), (3, "blocked")] {
        retrieval::upsert(
            &work(&format!("o/r#{index}"), outcome, "merge", "text"),
            Some(&one_hot(index)),
            MODEL,
        )
        .await
        .expect("row");
    }

    let index = retrieval::snapshot().await.expect("a snapshot");
    let found = retrieval::nearest("o/r#9", &one_hot(1), 3)
        .await
        .expect("the query runs");
    let set = NeighbourSet {
        subject: "o/r#9".into(),
        method: MODEL.into(),
        index: index.clone(),
        k: 3,
        neighbours: found,
    };
    let pinned = retrieval::pin(set.clone()).await.expect("the set is legal");
    assert_eq!(pinned.prior.outcome, "merged");
    assert!((pinned.prior.rate - 2.0 / 3.0).abs() < 1e-9);

    let replayed = retrieval::replay(&pinned.key)
        .await
        .expect("the read works")
        .expect("the set was pinned");
    assert_eq!(replayed.set, set, "the same neighbours, in the same order");
    assert_eq!(replayed.prior, pinned.prior, "and the same rate");

    // A second pass over a pinned set replaces it rather than adding a second opinion.
    let again = retrieval::pin(set).await.expect("pin again");
    assert_eq!(again.key, pinned.key);
    let reread = retrieval::replay(&pinned.key).await.unwrap().unwrap();
    assert_eq!(reread.set.neighbours.len(), 3, "one row per neighbour");
}

/// A key nobody pinned is `None`, which is a different answer from an empty set.
#[laravel::test]
async fn an_unpinned_key_reads_as_nothing(_app: Application) {
    assert!(
        retrieval::replay("no-such-key")
            .await
            .expect("the read works")
            .is_none()
    );
}
