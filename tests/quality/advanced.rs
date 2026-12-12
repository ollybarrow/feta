use super::{read, run};

#[test]
fn matching_exports_are_a_tie_without_spending_a_judge_call() {
    let r = run("same", &["--mode", "professional", "--lanes", "2"], true);
    assert_eq!(r.status["winner"], "01");
    assert_eq!(r.status["comparisons"][0]["identical_exports"], true);
    assert!(!r.roles.iter().any(|role| role == "judge"));
}

#[test]
fn redirect_during_selection_requires_new_approvals_for_the_changed_brief() {
    let r = run(
        "redirect",
        &["--mode", "professional", "--lanes", "2"],
        true,
    );
    assert_eq!(r.status["revision"], 1);
    assert_eq!(r.status["winner"], "04");
    assert_eq!(r.status["candidates"][0]["result"]["revision"], 0);
    assert_eq!(r.status["candidates"][3]["result"]["revision"], 1);
    assert_eq!(r.status["comparisons"][0]["revision"], 1);
}

#[test]
fn multiple_teams_follow_the_same_plan_and_share_a_call_limit() {
    let r = run(
        "teams",
        &[
            "--mode",
            "professional",
            "--lanes",
            "2",
            "--parallel",
            "2",
            "--max-calls",
            "8",
        ],
        true,
    );
    assert_eq!(r.roles.len(), 8);
    assert_eq!(r.roles.iter().filter(|s| *s == "component").count(), 4);
    assert_eq!(r.status["winner"], "02");
    for id in ["01", "02"] {
        let project = r.dir.join("candidates").join(id);
        assert_eq!(
            read(project.join("team.json")),
            read(r.dir.join("team.json"))
        );
        assert_eq!(read(project.join("rounds/01/audit.json"))["pass"], true);
        assert_eq!(read(project.join("rounds/01/review.json"))["accept"], true);
    }
}

#[test]
fn repair_retries_cannot_overrun_the_budget_or_replace_an_approved_winner() {
    let r = run(
        "pressure",
        &["--mode", "masterpiece", "--lanes", "2", "--max-calls", "15"],
        true,
    );
    assert_eq!(r.roles.len(), 15);
    assert_eq!(r.status["winner"], "02");
    assert_eq!(r.status["stop_reason"], "budget");
    assert!(r.roles.iter().any(|role| role == "repair"));
    for item in &r.status["candidates"].as_array().unwrap()[2..] {
        assert_eq!(item["status"], "failed");
    }
    let published = read(r.dir.join("source/scene.json"));
    assert_eq!(
        published,
        read(r.dir.join("candidates/02/source/scene.json"))
    );
}

#[test]
fn repeated_invalid_verdicts_never_promote_a_challenger_or_spend_the_entire_budget() {
    let r = run("invalid", &["--mode", "masterpiece", "--lanes", "2"], true);
    assert_eq!(r.status["winner"], "01");
    assert_eq!(r.status["stop_reason"], "no_comparison");
    assert_eq!(r.status["wave"], 3);
    assert_eq!(r.roles.len(), 22);
    for comparison in r.status["comparisons"].as_array().unwrap() {
        assert!(comparison["error"].is_string());
    }
}
