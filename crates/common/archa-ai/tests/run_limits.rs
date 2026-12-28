//! Idle timeout, total cap, stop button and process cleanup of one agent CLI run (real `node` child).

use std::time::{Duration, Instant};

use archa_ai::agent::{
    AdapterId, AgentEvent, BuiltCliCommand, CancelToken, find_bin,
    spawn_built_and_stream_cancellable,
};

fn node_cmd(script: &str) -> Option<BuiltCliCommand> {
    Some(BuiltCliCommand {
        bin: find_bin("node")?,
        args: vec!["-e".to_owned(), script.to_owned()],
        stdin: None,
    })
}

fn run(
    built: &BuiltCliCommand,
    idle_ms: u64,
    cancel: &CancelToken,
) -> (archa_ai::agent::CliRunOutcome, Vec<AgentEvent>) {
    let mut events = Vec::new();
    let out = spawn_built_and_stream_cancellable(
        AdapterId::Claude,
        built,
        None,
        &[],
        Some(idle_ms),
        cancel,
        &mut |e| events.push(e.clone()),
    )
    .unwrap();
    (out, events)
}

const TOOL: &str = r#"{type:"assistant",message:{content:[{type:"tool_use",id:"t",name:"mcp__archadev__create_node",input:{}}]}}"#;

#[test]
fn a_busy_run_outlives_the_idle_window() {
    // Output every 150 ms for ~1.5 s with a 700 ms idle limit: total time far exceeds the limit.
    let script = format!(
        "let n=0;const t=setInterval(()=>{{console.log(JSON.stringify({TOOL}));if(++n==10){{clearInterval(t);console.log(JSON.stringify({{type:'result',is_error:false,result:'done'}}));}}}},150);"
    );
    let Some(built) = node_cmd(&script) else {
        return;
    };
    let started = Instant::now();
    let (out, _) = run(&built, 700, &CancelToken::new());
    assert!(started.elapsed() > Duration::from_millis(1_000));
    assert!(!out.timed_out && !out.failed, "{out:?}");
    assert_eq!(out.final_text, "done");
}

#[test]
fn a_silent_run_is_killed_with_a_message_naming_the_last_step() {
    let script = format!("console.log(JSON.stringify({TOOL}));setTimeout(()=>{{}},30000);");
    let Some(built) = node_cmd(&script) else {
        return;
    };
    let started = Instant::now();
    let (out, events) = run(&built, 600, &CancelToken::new());
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "child was not killed"
    );
    assert!(out.timed_out && out.failed && !out.stopped);
    let msg = events
        .iter()
        .find_map(|e| match e {
            AgentEvent::Error { text } => Some(text.clone()),
            _ => None,
        })
        .expect("an error event");
    assert!(msg.contains("went silent"), "{msg}");
}

#[test]
fn stop_ends_the_run_quickly_and_is_not_a_failure() {
    let Some(built) = node_cmd("setInterval(()=>console.log('{}'),100);") else {
        return;
    };
    let cancel = CancelToken::new();
    let stopper = cancel.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        stopper.cancel();
    });
    let started = Instant::now();
    let (out, _) = run(&built, 60_000, &cancel);
    h.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(8));
    assert!(out.stopped && !out.timed_out && !out.failed, "{out:?}");
}

#[test]
fn stopping_one_run_leaves_a_parallel_run_alone() {
    let (Some(a), Some(b)) = (
        node_cmd("setInterval(()=>console.log('{}'),100);"),
        node_cmd(
            "setTimeout(()=>{console.log(JSON.stringify({type:'result',is_error:false,result:'b done'}));},1200);",
        ),
    ) else {
        return;
    };
    let (ca, cb) = (CancelToken::new(), CancelToken::new());
    let stopper = ca.clone();
    let ha = std::thread::spawn(move || run(&a, 60_000, &ca).0);
    let hb = std::thread::spawn(move || run(&b, 60_000, &cb).0);
    std::thread::sleep(Duration::from_millis(300));
    stopper.cancel();
    let (oa, ob) = (ha.join().unwrap(), hb.join().unwrap());
    assert!(oa.stopped);
    assert!(!ob.stopped && !ob.failed, "{ob:?}");
    assert_eq!(ob.final_text, "b done");
}
