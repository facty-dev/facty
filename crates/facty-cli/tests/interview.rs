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

    // The shape is stated, so the interview moves to what the document cannot
    // hold: the change this repository lets through that the rule would stop.
    write(
        &dir,
        r#"{"repo":"scratch","source":{"path_pattern":"src/**","language":"rust"},
            "tests":{"path_pattern":"tests/**","framework":"cargo test",
                     "assertion_tokens":["assert!"]}}"#,
    );
    let next = ask(&dir);
    assert_eq!(next["stage"], "extend");
    assert_eq!(next["slot"], "extension.exemption.claim");

    // `none` is an answer, and the record is where it lives: the document has no
    // field that distinguishes "lets nothing through" from "never asked".
    std::fs::create_dir_all(dir.join(".facty/interviews")).expect("scratch");
    std::fs::write(
        dir.join(".facty/interviews/ontology.json"),
        r#"{"@type":"InterviewAnswers","kind":"ontology","none":[
            "extension.exemption.claim","extension.exemption.scope",
            "extension.exemption.source"]}"#,
    )
    .expect("write the record");
    assert_eq!(ask(&dir)["stage"], "done");
}

/// The ontology interview writes as it goes: the shape slots land in the
/// document, and one exemption is stated in three answers that land together.
#[test]
fn the_ontology_interview_writes_the_shape_and_the_exemptions() {
    let dir = scratch("ontology-writes");
    std::fs::write(dir.join(".facty/ontology.json"), r#"{"version":"1"}"#)
        .expect("write the document");

    let answer = |slot: &str, value: &str| -> (bool, String) {
        let binary = env!("CARGO_BIN_EXE_facty");
        let out = std::process::Command::new(binary)
            .args(["interview", "--kind", "ontology", "--answer", slot, value])
            .arg("--repo-dir")
            .arg(&dir)
            .output()
            .expect("answer the ontology interview");
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    };

    for (slot, value) in [
        ("source.paths", "crates/**"),
        ("source.language", "rust"),
        ("tests.paths", "crates/**/tests/**"),
        ("tests.runner", "cargo test"),
        ("tests.assertions", "assert_eq!, assert!"),
    ] {
        let (ok, said) = answer(slot, value);
        assert!(ok, "{slot}: {said}");
    }

    // An exemption is three answers. The first two are held, not written.
    assert!(answer("extension.exemption.claim", "a docs change needs no test").0);
    assert!(answer("extension.exemption.scope", "docs/**, *.md").0);
    let (ok, said) = answer("extension.exemption.source", "none");
    assert!(ok, "{said}");
    assert!(said.contains("Wrote the exemption"), "{said}");

    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".facty/ontology.json")).expect("the document"),
    )
    .expect("JSON");
    assert_eq!(document["source"]["path_pattern"], "crates/**");
    assert_eq!(document["tests"]["assertion_tokens"][1], "assert!");
    assert_eq!(
        document["exemptions"][0]["scope"]["paths"],
        serde_json::json!(["docs/**", "*.md"])
    );
    assert_eq!(document["exemptions"][0]["source"], "");

    // The record is cleared once the answer belongs to the document, and that is
    // what makes the question come back: there may be another exemption.
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".facty/interviews/ontology.json")).expect("the record"),
    )
    .expect("JSON");
    assert_eq!(record["said"], serde_json::json!({}));

    let binary = env!("CARGO_BIN_EXE_facty");
    let out = std::process::Command::new(binary)
        .args(["interview", "--kind", "ontology", "--next"])
        .arg("--repo-dir")
        .arg(&dir)
        .output()
        .expect("ask again");
    let next: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a question");
    assert_eq!(next["slot"], "extension.exemption.claim");

    // And `none` closes it for good.
    let (ok, said) = answer("extension.exemption.claim", "none");
    assert!(ok, "{said}");
    assert!(said.contains("lets nothing through"), "{said}");

    // Naming a scope after that is a change of mind, not noise: the claim opens
    // again and the chain asks for it rather than silently dropping the answer.
    let (ok, said) = answer("extension.exemption.scope", "docs/**");
    assert!(ok, "{said}");
    assert!(said.contains("extension.exemption.claim"), "{said}");
}

/// An answer that would make the document worse is refused, and nothing is
/// written: the exemption needs paths, and `none` is not one.
#[test]
fn an_exemption_with_no_scope_is_refused() {
    let dir = scratch("ontology-refused");
    std::fs::write(dir.join(".facty/ontology.json"), r#"{"version":"1"}"#)
        .expect("write the document");
    let binary = env!("CARGO_BIN_EXE_facty");
    let out = std::process::Command::new(binary)
        .args([
            "interview",
            "--kind",
            "ontology",
            "--answer",
            "extension.exemption.scope",
            "none",
        ])
        .arg("--repo-dir")
        .arg(&dir)
        .output()
        .expect("answer");
    assert!(!out.status.success(), "a scope of none is not an exemption");
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".facty/ontology.json")).expect("the document"),
    )
    .expect("JSON");
    let exemptions = document["exemptions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(exemptions.is_empty(), "{document}");
}

/// A checkout that never adopted an ontology can still be asked: the answers
/// create the document, with the shape version a document needs.
#[test]
fn answering_creates_the_document_it_is_about() {
    let dir = scratch("ontology-fresh");
    let binary = env!("CARGO_BIN_EXE_facty");
    let out = std::process::Command::new(binary)
        .args([
            "interview",
            "--kind",
            "ontology",
            "--answer",
            "source.paths",
            "crates/**",
        ])
        .arg("--repo-dir")
        .arg(&dir)
        .output()
        .expect("answer");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".facty/ontology.json")).expect("the document"),
    )
    .expect("JSON");
    assert_eq!(document["version"], "1");
    assert_eq!(document["source"]["path_pattern"], "crates/**");
}

/// A person at a terminal gets the conversation: ask, write, and ask what the
/// write opened. The same chain as `--next`, one question at a time.
#[test]
fn the_ontology_interview_can_be_conducted_at_a_terminal() {
    let dir = scratch("ontology-guide");
    std::fs::write(dir.join(".facty/ontology.json"), r#"{"version":"1"}"#)
        .expect("write the document");
    let binary = env!("CARGO_BIN_EXE_facty");
    let mut child = std::process::Command::new(binary)
        .args(["interview", "--kind", "ontology", "--guide"])
        .arg("--repo-dir")
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("start the interview");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for answer in [
            "crates/**",
            "rust",
            "crates/**/tests/**",
            "cargo test",
            "assert_eq!",
            "none",
        ] {
            writeln!(stdin, "{answer}").expect("write an answer");
        }
    }
    let out = child.wait_with_output().expect("finish the interview");
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("Which paths hold the code?"), "{said}");
    assert!(
        said.contains("Which change does this repository let through"),
        "{said}"
    );
    assert!(said.contains("lets nothing through"), "{said}");
    assert!(
        said.contains("Every slot this interview asks for is answered"),
        "{said}"
    );
}

/// A harness reads the feed and needs no document: every question says which
/// operation writes the answer, and the operation is one the registry serves.
///
/// The second half is the point. A feed that named a command nobody registered would
/// be a document with a JSON content type, and it would drift the first time a verb
/// moved. So the walk collects what the feed says and checks it against `facty ops`.
#[test]
fn the_feed_names_the_operation_that_writes_each_answer() {
    let dir = scratch("answer-with");
    let binary = env!("CARGO_BIN_EXE_facty");

    let facty = |args: &[&str]| -> String {
        let out = std::process::Command::new(binary)
            .args(args)
            .arg("--repo-dir")
            .arg(&dir)
            .output()
            .expect("run facty");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let next = || -> serde_json::Value {
        serde_json::from_str(&facty(&["interview", "--next"])).expect("the feed is JSON")
    };
    let operation = |feed: &serde_json::Value| -> String {
        feed["answer_with"]["cli"]
            .as_str()
            .unwrap_or_else(|| panic!("no answer_with in {feed}"))
            .trim_start_matches("facty ")
            .to_string()
    };

    // The walk a person and a harness take together: each question names the
    // operation that writes it, and the operation is what the harness runs next.
    let first = next();
    assert_eq!(first["slot"], "goal.statement");
    assert_eq!(operation(&first), "strategy goal-create");

    facty(&[
        "strategy",
        "goal-create",
        "a maintainer trusts the merges they did not read",
        "--measure",
        "attention per merge",
    ]);
    let second = next();
    assert_eq!(second["slot"], "problem");
    assert_eq!(operation(&second), "strategy opportunity-create");

    facty(&[
        "strategy",
        "opportunity-create",
        "stating the tree is data entry",
    ]);
    let third = next();
    assert_eq!(third["slot"], "chosen.problem");
    assert_eq!(operation(&third), "strategy solution-create");

    facty(&[
        "strategy",
        "solution-create",
        "OPP-1",
        "the app states the tree one node at a time",
    ]);
    let fourth = next();
    assert_eq!(fourth["slot"], "chosen.bet");
    assert_eq!(operation(&fourth), "strategy experiment-create");

    facty(&[
        "strategy",
        "experiment-create",
        "SOL-1",
        "a statement can be corrected where it is shown",
        "--measure",
        "blocked verdicts on the landing pull request",
        "--threshold",
        "at most 0",
        "--source",
        "reviews:blocked",
    ]);
    let done = next();
    assert_eq!(done["stage"], "done", "the walk is finished: {done}");

    // Every operation the feed named is one the registry serves.
    let registered: Vec<String> = {
        let out = std::process::Command::new(binary)
            .arg("ops")
            .output()
            .expect("run facty ops");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| line.split('\t').next())
            .map(|path| path.trim().trim_start_matches("facty ").to_string())
            .collect()
    };
    for feed in [&first, &second, &third, &fourth] {
        let path = operation(feed);
        assert!(
            registered.contains(&path),
            "`{path}` is named by the feed and does not appear in `facty ops`"
        );
    }
}

/// The brief a harness would receive is readable before anything is spent.
///
/// `--print-prompt` exists because a run starts an agent: showing the bytes first is how
/// a person decides whether the slice is stated well enough to work. The assertion that
/// matters is the last one — a preview that opened a worktree would leave a run's
/// scaffolding behind for a loop nobody started.
#[test]
fn the_run_brief_can_be_read_before_anything_is_created() {
    let dir = scratch("print-prompt");
    std::fs::write(
        dir.join(".facty/ontology.json"),
        r#"{"repo":"demo","source":{"path_pattern":"src/**"},"tests":{"path_pattern":"tests/**","framework":"cargo test","assertion_tokens":["assert!"]}}"#,
    )
    .expect("an ontology");
    let binary = env!("CARGO_BIN_EXE_facty");
    let facty = |args: &[&str]| {
        let out = std::process::Command::new(binary)
            .args(args)
            .arg("--repo-dir")
            .arg(&dir)
            .output()
            .expect("run facty");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    facty(&[
        "strategy",
        "goal-create",
        "a maintainer trusts the merges they did not read",
        "--measure",
        "attention per merge",
    ]);
    facty(&[
        "strategy",
        "opportunity-create",
        "stating the tree is data entry",
    ]);
    facty(&[
        "strategy",
        "solution-create",
        "OPP-1",
        "the app states the tree one node at a time",
    ]);
    facty(&[
        "strategy",
        "experiment-create",
        "SOL-1",
        "a statement can be corrected where it is shown",
        "--measure",
        "blocked verdicts on the landing pull request",
        "--threshold",
        "at most 0",
        "--source",
        "reviews:blocked",
        "--journey",
        "open a problem, fix the wording, see the tree agree",
    ]);

    let brief = facty(&[
        "run",
        "EXP-1",
        "--proposer",
        "a-harness-that-must-not-run",
        "--print-prompt",
    ]);
    assert!(brief.contains("Where this slice sits"), "{brief}");
    assert!(
        brief.contains("a statement can be corrected where it is shown"),
        "{brief}"
    );
    assert!(brief.contains("Attempt 1 of 3"), "{brief}");
    assert!(
        brief.contains("Nothing has run yet"),
        "a first attempt has no failure to work from: {brief}"
    );
    assert!(
        !dir.join(".facty/worktrees").exists(),
        "a preview creates no worktree"
    );
}
