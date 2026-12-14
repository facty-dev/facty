//! The interview, fed a scripted person.
//!
//! Most people asked to write an opportunity solution tree have never seen one,
//! so the way in is a conversation: widen, then choose, at every layer. This
//! feeds it the answers a person would give and asserts the artifact — because
//! the point of asking through the domain model is that what comes out is a tree
//! every other surface can read, not a transcript.

use std::io::Write as _;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "facty-interview-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".facty")).expect("scratch");
    dir
}

fn interview(dir: &std::path::Path, answers: &[&str]) -> String {
    let binary = env!("CARGO_BIN_EXE_facty");
    let mut child = std::process::Command::new(binary)
        .args(["strategy", "--repo-dir"])
        .arg(dir)
        .arg("interview")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn the interview");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for answer in answers {
            writeln!(stdin, "{answer}").expect("write an answer");
        }
    }
    let out = child.wait_with_output().expect("wait for the interview");
    assert!(
        out.status.success(),
        "the interview failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn an_empty_checkout_becomes_a_tree_by_answering_questions() {
    let dir = scratch("whole");
    let said = interview(
        &dir,
        &[
            // the outcome, and how it would be recognised
            "a maintainer trusts the merges they did not read",
            "human attention per merged pull request",
            "",
            // the problems, in the words of whoever has them; empty ends the list
            "stating the tree is data entry",
            "nobody can find the verdict later",
            "",
            // converge on one problem
            "1",
            // a bet, and what it bets will change; empty ends the list
            "the app states the tree one node at a time",
            "typing fewer ids means stating more of the tree",
            "",
            // converge on one bet
            "1",
            // a slice: what would be tested, the path, the measure, the threshold, the source
            "a statement can be corrected where it is shown",
            "open a problem, fix the wording, see the tree agree",
            "blocked verdicts on the pull request that lands it",
            "at most 0",
            "reviews:blocked",
            "",
        ],
    );

    assert!(said.contains("The tree is stated"), "{said}");

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(
        tree.goal.statement,
        "a maintainer trusts the merges they did not read"
    );
    assert_eq!(
        tree.opportunities.len(),
        2,
        "the widened list is kept, not discarded"
    );
    assert_eq!(tree.solutions.len(), 1, "the chosen bet");
    assert_eq!(tree.solutions[0].opportunity, "OPP-1");
    assert_eq!(tree.experiments.len(), 1);
    assert_eq!(tree.experiments[0].solution, "SOL-1");
    assert_eq!(
        tree.experiments[0].pass_signal.source, "reviews:blocked",
        "the slice carries the signal it was asked for"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

/// An interview that stops early leaves a valid tree: what was settled is
/// written, and nothing is left half-added.
#[test]
fn stopping_halfway_leaves_a_tree_that_reads_back() {
    let dir = scratch("halfway");
    let binary = env!("CARGO_BIN_EXE_facty");
    let mut child = std::process::Command::new(binary)
        .args(["strategy", "--repo-dir"])
        .arg(&dir)
        .arg("interview")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn the interview");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(stdin, "an outcome that is stated").expect("write");
        // the measure and the horizon, both left empty
        writeln!(stdin).expect("write");
        writeln!(stdin).expect("write");
        writeln!(stdin, "a problem worth stating").expect("write");
        // and then nothing: the person walked away
    }
    let out = child.wait_with_output().expect("wait");
    assert!(!out.status.success(), "an unfinished interview says so");

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree, because it wrote as it went");
    assert_eq!(tree.goal.statement, "an outcome that is stated");
    assert_eq!(tree.opportunities.len(), 1);
    assert!(tree.solutions.is_empty());
}

/// The harness asks what to ask next. The answer is the unstated layer, not a
/// conversation: read-only, deterministic, and the person supplies the words.
#[test]
fn the_next_question_follows_the_tree() {
    let dir = scratch("next");
    let ask = |dir: &std::path::Path| -> serde_json::Value {
        let binary = env!("CARGO_BIN_EXE_facty");
        let out = std::process::Command::new(binary)
            .args(["strategy", "--repo-dir"])
            .arg(dir)
            .args(["interview", "--next"])
            .output()
            .expect("run the interview's next question");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("a JSON question")
    };

    let first = ask(&dir);
    assert_eq!(first["stage"], "outcome");
    assert_eq!(first["slot"], "goal.statement");

    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal(
                "a maintainer trusts the merges they did not read",
                None,
                None,
            )
        })
        .expect("state the outcome");

    // An outcome with no measure leaves a slot empty, so the chain asks for it
    // rather than moving on. That is the point of slot filling: the order is
    // derived from what is known, not fixed by a script.
    let measure = ask(&dir);
    assert_eq!(measure["slot"], "goal.measure", "{measure}");

    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal(
                "a maintainer trusts the merges they did not read",
                Some("human attention per merge".into()),
                None,
            )
        })
        .expect("complete the same outcome");
    assert_eq!(ask(&dir)["stage"], "problems");

    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.add_opportunity(
                "stating the tree is data entry",
                None,
                facty_model::ost::OpportunityStatus::Unproven,
            )?;
            Ok(())
        })
        .expect("state a problem");
    // A problem is stated, so the next thing is the choice of which one.
    assert_eq!(ask(&dir)["stage"], "pick-problem");

    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.add_solution("OPP-1", "the app states the tree one node at a time", None)?;
            Ok(())
        })
        .expect("state a bet");

    // A bet exists, so the choice moves down a layer.
    assert_eq!(ask(&dir)["stage"], "pick-bet");

    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.add_experiment(
                "SOL-1",
                "a statement can be corrected where it is shown",
                None,
                facty_model::ost::PassSignal {
                    measure: "blocked verdicts".into(),
                    threshold: facty_model::ost::Threshold::AtMost(0.0),
                    source: "reviews:blocked".into(),
                },
            )?;
            Ok(())
        })
        .expect("state a slice");

    // Every slot the tree needs is answered: the chain has nothing left to ask.
    assert_eq!(ask(&dir)["stage"], "done");
}

/// The ontology interview asks for what a document does not state, and stops
/// when it states everything it can be asked for.
#[test]
fn the_ontology_question_follows_the_document() {
    let dir = scratch("ontology");
    let ask = |dir: &std::path::Path| -> serde_json::Value {
        let binary = env!("CARGO_BIN_EXE_facty");
        let out = std::process::Command::new(binary)
            .args(["interview", "--kind", "ontology", "--next", "--repo-dir"])
            .arg(dir)
            .output()
            .expect("ask the ontology interview");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("a JSON question")
    };
    let write = |dir: &std::path::Path, doc: &str| {
        std::fs::write(dir.join(".facty/ontology.json"), doc).expect("write the document");
    };

    // Nothing stated: the first slot is the source tree.
    write(&dir, r#"{"repo":"scratch"}"#);
    assert_eq!(ask(&dir)["slot"], "source.paths");

    // The trees are stated but nothing says what an assertion looks like here,
    // which is the mistake that reads real tests as hollow.
    write(
        &dir,
        r#"{"repo":"scratch","source":{"path_pattern":"src/**","language":"rust"},
            "tests":{"path_pattern":"tests/**","framework":"cargo test","assertion_tokens":[]}}"#,
    );
    assert_eq!(ask(&dir)["slot"], "tests.assertions");

    // Everything a person is asked for is stated: the chain has nothing left.
    write(
        &dir,
        r#"{"repo":"scratch","source":{"path_pattern":"src/**","language":"rust"},
            "tests":{"path_pattern":"tests/**","framework":"cargo test",
                     "assertion_tokens":["assert!"]}}"#,
    );
    assert_eq!(ask(&dir)["stage"], "done");
}
