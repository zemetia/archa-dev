use archa_ai::agent::{AgentLoop, Plan, StepOutcome};
use archa_ai::providers::{Provider, openrouter::OpenRouter};
use archa_ai::{AiError, ChatRequest, Message};

#[test]
fn openrouter_builds_a_chat_completion_request() {
    let req = OpenRouter::new("k")
        .build_request(&ChatRequest::new("m", vec![Message::user("hi")]))
        .unwrap();
    assert_eq!(req.url, "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(req.body["messages"][0]["role"], "user");
    assert!(
        req.headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer k")
    );
}

#[test]
fn openrouter_validates_input() {
    let empty = ChatRequest::new("m", vec![]);
    assert_eq!(
        OpenRouter::new("k").build_request(&empty),
        Err(AiError::EmptyRequest)
    );
    let one = ChatRequest::new("m", vec![Message::user("x")]);
    assert_eq!(
        OpenRouter::new("").build_request(&one),
        Err(AiError::MissingKey("openrouter"))
    );
}

#[test]
fn loop_stops_on_final_or_budget() {
    let l = AgentLoop { max_steps: 2 };
    assert!(l.should_continue(1, StepOutcome::ToolCall));
    assert!(!l.should_continue(2, StepOutcome::ToolCall));
    assert!(!l.should_continue(0, StepOutcome::Final));
}

#[test]
fn plan_advances() {
    let mut p = Plan::new(["a", "b"]);
    assert_eq!(p.next_pending().unwrap().title, "a");
    assert!(p.complete_next() && p.complete_next() && !p.complete_next());
    assert!(p.next_pending().is_none());
}
