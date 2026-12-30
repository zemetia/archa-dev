//! Live repro of a chat send against the real installed CLIs. Ignored: needs a logged-in CLI.
//! `cargo test -p archa-api --test agent_live -- --ignored --nocapture`

use archa_api::{AdapterId, AgentCliRequest, Api};

fn run(adapter: AdapterId, model: Option<&str>, effort: Option<&str>, fast: bool) {
    let api = Api::in_memory().expect("api");
    let req = AgentCliRequest {
        adapter,
        prompt: "test, reply with one short word".to_owned(),
        run_id: Some("run-live-1".to_owned()),
        model: model.map(str::to_owned),
        session_id: None,
        effort: effort.map(str::to_owned),
        fast_mode: fast,
        doc_id: None,
        timeout_ms: Some(120_000),
        images: Vec::new(),
        account_id: None,
    };
    let mut n = 0;
    let res = api.run_agent_cli(&req, |ev| {
        n += 1;
        println!("EVENT {ev:?}");
    });
    match res {
        Ok(o) => println!(
            "OUTCOME exit={:?} failed={} timed_out={} final={:?} stderr={:?} events={}",
            o.exit_code,
            o.failed,
            o.timed_out,
            o.final_text,
            o.stderr,
            o.events.len()
        ),
        Err(e) => println!("ERR {e}"),
    }
}

#[test]
#[ignore = "needs a logged-in CLI"]
fn live_claude_default() {
    run(AdapterId::Claude, None, None, false);
}

#[test]
#[ignore = "needs a logged-in CLI"]
fn live_claude_model() {
    run(
        AdapterId::Claude,
        Some("claude-sonnet-5-5"),
        Some("medium"),
        false,
    );
}

#[test]
#[ignore = "needs a logged-in CLI"]
fn live_agy_default() {
    run(AdapterId::Agy, None, None, false);
}
