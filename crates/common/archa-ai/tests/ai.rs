use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use archa_ai::agent::{
    AdapterId, AgentCliRequest, AgentEvent, AgentLoop, BuiltCliCommand, ChatMessage, ChatRole,
    ChatStore, CliRunConfig, DelegateRequest, MAX_WORKERS, MemoryStore, OrchestraHub, Phase, Plan,
    StepOutcome, TaskSize, WorkerStatus, build_cli_command, classify_task, normalize_plan_steps,
    parser_for, resolve_cli_request, spawn_built_and_stream, tool_summary,
    validate_bin_for_adapter, validate_cwd, validate_env_key,
};
use archa_ai::providers::store::ProviderStore;
use archa_ai::providers::{
    Capability, HttpResponse, HttpTransport, Provider, ProviderRegistry, openrouter::OpenRouter,
};
use archa_ai::{
    AiError, ChatRequest, DecisionOption, DecisionRequest, ImageRequest, MemoryVault, Message,
    Result, SecretVault, home_tag,
};
use serde_json::{Value, json};

#[derive(Default)]
struct MockTransport {
    calls: Mutex<Vec<String>>,
    next_get: Mutex<Option<HttpResponse>>,
    next_post: Mutex<Option<HttpResponse>>,
}

impl HttpTransport for MockTransport {
    fn get(
        &self,
        url: &str,
        _headers: &[(String, String)],
        _timeout: Duration,
    ) -> Result<HttpResponse> {
        self.calls.lock().unwrap().push(format!("GET {url}"));
        if let Some(r) = self.next_get.lock().unwrap().take() {
            return Ok(r);
        }
        if url.ends_with("/key") {
            return Ok(HttpResponse {
                status: 200,
                body: json!({
                    "data": { "label": "dev-key", "usage": 1.25, "limit_remaining": 8.75, "is_free_tier": false }
                })
                .to_string(),
            });
        }
        if url.ends_with("/models") {
            return Ok(HttpResponse {
                status: 200,
                body: json!({
                    "data": [
                        { "id": "anthropic/claude-sonnet-4.5", "name": "Claude Sonnet 4.5", "architecture": { "output_modalities": ["text"] } },
                        { "id": "google/gemini-2.5-flash-image", "name": "Gemini Flash Image", "architecture": { "output_modalities": ["image", "text"] } },
                        { "id": "openrouter/auto", "name": "Auto", "architecture": { "output_modalities": ["image"] } }
                    ]
                })
                .to_string(),
            });
        }
        Ok(HttpResponse {
            status: 404,
            body: "{}".to_owned(),
        })
    }

    fn post_json(
        &self,
        url: &str,
        _headers: &[(String, String)],
        body: &Value,
        _timeout: Duration,
    ) -> Result<HttpResponse> {
        self.calls.lock().unwrap().push(format!("POST {url}"));
        if let Some(r) = self.next_post.lock().unwrap().take() {
            return Ok(r);
        }
        if body.get("modalities").is_some() {
            return Ok(HttpResponse {
                status: 200,
                body: json!({
                    "model": "google/gemini-2.5-flash-image",
                    "choices": [{
                        "message": {
                            "content": "Here is your image",
                            "images": [{ "type": "image_url", "image_url": { "url": "data:image/png;base64,aGk=" } }]
                        }
                    }]
                })
                .to_string(),
            });
        }
        Ok(HttpResponse {
            status: 200,
            body: json!({
                "model": body["model"],
                "choices": [{ "message": { "content": "{\"choice\":\"a\",\"reason\":\"fastest\",\"confidence\":0.92}" } }],
                "usage": { "prompt_tokens": 12, "completion_tokens": 18 }
            })
            .to_string(),
        })
    }
}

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

#[test]
fn provider_store_keeps_keys_in_vault_never_in_json() {
    let tmp = tempfile::tempdir().unwrap();
    let settings_file = tmp.path().join("providers.json");
    let vault = Arc::new(MemoryVault::new());
    let transport = Arc::new(MockTransport::default());
    let store = ProviderStore::with_deps(
        ProviderRegistry::with_builtins(),
        vault.clone(),
        transport.clone(),
        Some(settings_file.clone()),
    );

    let secret = "sk-or-v1-super-secret-value-1234";
    let overview = store.set_key("openrouter", Some(secret)).unwrap();
    assert!(overview.providers[0].has_key);

    store
        .select(
            Capability::Llm,
            Some("openrouter"),
            Some("anthropic/claude-sonnet-4.5"),
        )
        .unwrap();
    store
        .select(Capability::Image, Some("openrouter"), None)
        .unwrap();
    store
        .select(Capability::Decision, Some("openrouter"), None)
        .unwrap();

    // Key must NEVER appear in providers.json.
    let on_disk = std::fs::read_to_string(&settings_file).unwrap();
    assert!(!on_disk.contains(secret));
    assert!(on_disk.contains("openrouter"));

    // Verify key check, model split & caching.
    let first_models = store.models("openrouter", Capability::Llm, false).unwrap();
    assert!(!first_models.cached);
    assert_eq!(first_models.models.len(), 2);
    let cached_models = store.models("openrouter", Capability::Llm, false).unwrap();
    assert!(cached_models.cached);

    let test_res = store.test(
        "openrouter",
        None,
        Some(Capability::Llm),
        Some("anthropic/claude-sonnet-4.5"),
    );
    assert!(test_res.ok, "got: {}", test_res.message);
    assert!(test_res.message.contains("dev-key"));

    // Image list excludes openrouter/auto router models.
    let img_models = store
        .models("openrouter", Capability::Image, false)
        .unwrap();
    assert_eq!(img_models.models.len(), 1);
    assert_eq!(img_models.models[0].id, "google/gemini-2.5-flash-image");

    // LLM complete, image generate, decision.
    let llm = store
        .complete(&ChatRequest::new("", vec![Message::user("hi")]))
        .unwrap();
    assert_eq!(llm.usage.unwrap().output_tokens, Some(18));

    let img = store
        .generate_image(&ImageRequest {
            model: String::new(),
            prompt: "a logo".to_owned(),
            aspect_ratio: Some("1:1".to_owned()),
            input_images: Vec::new(),
        })
        .unwrap();
    assert_eq!(img.images[0].mime, "image/png");

    let dec = store
        .decide(&DecisionRequest {
            model: String::new(),
            question: "Which option?".to_owned(),
            options: vec![
                DecisionOption {
                    id: "a".to_owned(),
                    description: Some("First".to_owned()),
                },
                DecisionOption {
                    id: "b".to_owned(),
                    description: Some("Second".to_owned()),
                },
            ],
            context: None,
        })
        .unwrap();
    assert_eq!(dec.choice, "a");
    assert_eq!(dec.reason, "fastest");

    // Auth failure maps cleanly to PROVIDER_AUTH.
    *transport.next_get.lock().unwrap() = Some(HttpResponse {
        status: 401,
        body: "{}".to_owned(),
    });
    let err = store
        .models("openrouter", Capability::Llm, true)
        .unwrap_err();
    assert_eq!(err.code(), "PROVIDER_AUTH");

    // Delete key removes it from vault.
    let after = store.set_key("openrouter", None).unwrap();
    assert!(!after.providers[0].has_key);
    assert!(vault.get("provider:openrouter").unwrap().is_none());
}

#[test]
fn home_tag_is_stable_and_scoped() {
    assert_eq!(home_tag(None), "");
    let a = home_tag(Some(std::path::Path::new("C:\\data-a")));
    let b = home_tag(Some(std::path::Path::new("C:\\data-b")));
    assert_ne!(a, b);
    assert!(a.starts_with('-'));
}

#[test]
fn claude_stream_parser_extracts_thinking_step_meta_and_images() {
    let mut p = parser_for(AdapterId::Claude);
    let session = p.line(r#"{"type":"system","session_id":"sess-42"}"#);
    assert!(matches!(session.as_slice(), [AgentEvent::Session { id }] if id == "sess-42"));

    let t1 = p.line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Planning "}}}"#);
    assert!(matches!(t1.as_slice(), [AgentEvent::Thinking { text }] if text == "Planning "));

    let t2 = p.line(r#"{"type":"stream_event","event":{"type":"content_block_stop"}}"#);
    assert!(matches!(t2.as_slice(), [AgentEvent::Thought { text, .. }] if text == "Planning "));

    let tool = p.line(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"c1","name":"mcp__archadev__set_plan","input":{"steps":["Inspect","Build","Check"],"why":"Break down task","phase":"plan","step":1}}]}}"#);
    match tool.as_slice() {
        [
            AgentEvent::Tool {
                text,
                call_id,
                meta,
                ..
            },
        ] => {
            assert_eq!(text, "plan · 3 steps");
            assert_eq!(call_id.as_deref(), Some("c1"));
            let m = meta.as_ref().unwrap();
            assert_eq!(m.why.as_deref(), Some("Break down task"));
            assert_eq!(m.phase, Some(Phase::Plan));
            assert_eq!(m.step, Some(1));
            assert_eq!(m.plan.as_ref().unwrap().len(), 3);
        }
        other => panic!("unexpected: {other:?}"),
    }

    let res = p.line(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"c1","is_error":false,"content":[{"type":"text","text":"ok"},{"type":"image","source":{"media_type":"image/png","data":"aGk="}}]}]}}"#);
    match res.as_slice() {
        [
            AgentEvent::Result {
                call_id,
                text,
                failed,
                images,
            },
        ] => {
            assert_eq!(call_id, "c1");
            assert_eq!(text, "ok");
            assert!(!failed);
            assert_eq!(images.len(), 1);
            assert_eq!(images[0].mime, "image/png");
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn agy_and_codex_parsers_emit_thinking_and_turns() {
    let mut agy = parser_for(AdapterId::Agy);
    assert!(matches!(
        agy.line(r#"{"conversation_id":"agy-1","event":"thought","text":"Checking contrast","ms":42}"#).as_slice(),
        [AgentEvent::Session { .. }, AgentEvent::Thought { text, ms: 42 }] if text == "Checking contrast"
    ));

    let mut codex = parser_for(AdapterId::Codex);
    assert!(matches!(
        codex.line(r#"{"type":"item.completed","item":{"type":"reasoning","text":"Use grid"}}"#).as_slice(),
        [AgentEvent::Thought { text, .. }] if text == "Use grid"
    ));
    assert!(matches!(
        codex.line(r#"{"type":"turn.completed"}"#).as_slice(),
        [AgentEvent::Turn { ok: true, .. }]
    ));
}

#[test]
fn chat_store_memory_store_and_orchestra_work_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let chats = ChatStore::open(Some(tmp.path()));
    chats
        .append(
            "doc-1",
            ChatMessage {
                id: "m1".to_owned(),
                doc_id: "doc-1".to_owned(),
                run_id: "r1".to_owned(),
                thread_id: Some("t1".to_owned()),
                ts: 100,
                role: ChatRole::User,
                agent: "claude".to_owned(),
                persona: Some("Aria".to_owned()),
                text: "Design a hero".to_owned(),
                detail: None,
                call_id: None,
                result: None,
                failed: None,
                why: None,
                phase: Some(Phase::Understand),
                step: Some(1),
                plan: None,
                elapsed_ms: None,
                size: Some(TaskSize::Standard),
            },
        )
        .unwrap();
    let reopened = ChatStore::open(Some(tmp.path()));
    assert_eq!(reopened.list("doc-1").len(), 1);
    reopened.delete_thread("doc-1", "t1");
    assert_eq!(reopened.list("doc-1"), []);

    let memory = MemoryStore::open(Some(tmp.path()));
    memory
        .remember("brand-color", "#4F46E5", Some("global"))
        .unwrap();
    assert_eq!(memory.recall(Some("4f46"), None).len(), 1);
    assert!(memory.forget("brand-color").unwrap());
    assert_eq!(memory.list(None), []);

    let hub = OrchestraHub::new();
    for i in 0..MAX_WORKERS {
        hub.delegate(DelegateRequest {
            parent_thread_id: "lead-1".to_owned(),
            name: format!("w{i}"),
            task: "build section".to_owned(),
        })
        .unwrap();
    }
    assert!(
        hub.delegate(DelegateRequest {
            parent_thread_id: "lead-1".to_owned(),
            name: "overflow".to_owned(),
            task: "too many".to_owned(),
        })
        .is_err()
    );
    let told = hub.tell("w0", "use dark header").unwrap();
    assert!(told.queued);
    let done = hub.complete("w0", "Hero ready".to_owned(), false).unwrap();
    assert_eq!(done.status, WorkerStatus::Done);
}

#[test]
fn task_classification_and_tool_summary_match_electron() {
    assert_eq!(classify_task("rename frame").size, TaskSize::Quick);
    assert_eq!(
        classify_task("Build a landing page in parallel").size,
        TaskSize::Complex
    );
    assert_eq!(
        tool_summary(
            "mcp__archadev__browser",
            &json!({ "action": "open", "url": "https://example.com" })
        ),
        "browser · open https://example.com"
    );
    assert_eq!(normalize_plan_steps(&json!(["a", "b", "c"])).len(), 3);
    // Agents also send `{label, status}` objects.
    assert_eq!(
        normalize_plan_steps(
            &json!([{ "label": "Page layout", "status": "active" }, { "label": "Four buttons" }])
        ),
        ["Page layout", "Four buttons"]
    );
}

#[test]
fn stream_parser_throughput_benchmark() {
    let mut parser = parser_for(AdapterId::Claude);
    let line = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"step "}}}"#;
    let started = Instant::now();
    let mut first_ms = None;
    for _ in 0..500 {
        let evs = parser.line(line);
        if first_ms.is_none() && !evs.is_empty() {
            first_ms = Some(started.elapsed().as_micros());
        }
    }
    let total_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert!(first_ms.is_some());
    assert!(
        total_ms < 500.0,
        "expected fast parsing, took {total_ms:.2}ms"
    );
    println!(
        "BENCH rust_stream_parser lines=500 first_us={} total_ms={total_ms:.3}",
        first_ms.unwrap()
    );
}

#[test]
fn cli_command_builder_is_injection_safe() {
    let malicious = "hello; rm -rf / && $(whoami) %PATH% \"quoted\" `id`";
    let claude_bin = std::path::PathBuf::from("/usr/bin/claude");
    let agy_bin = std::path::PathBuf::from("/usr/bin/agy");
    let codex_bin = std::path::PathBuf::from("/usr/bin/codex");

    let claude = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Claude,
        bin: Some(claude_bin.clone()),
        prompt: malicious.to_owned(),
        model: Some("claude-sonnet-4-6".to_owned()),
        session_id: Some("sess-1".to_owned()),
        effort: Some("high".to_owned()),
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: false,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    assert_eq!(claude.bin, claude_bin);
    assert_eq!(claude.stdin.as_deref(), Some(malicious));
    assert!(!claude.args.iter().any(|a| a.contains("rm -rf")));
    assert!(!claude.args.iter().any(|a| a == "-c" || a == "/c"));

    // agy receives its prompt via stdin stream-json (no argv, no %VAR% expansion in .cmd shims).
    let agy = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Agy,
        bin: Some(agy_bin),
        prompt: malicious.to_owned(),
        model: Some("gemini-2.5-pro".to_owned()),
        session_id: Some("conv-2".to_owned()),
        effort: None,
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: false,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    assert!(!agy.args.iter().any(|a| a.contains("%PATH%")));
    assert!(agy.args.contains(&"--input-format".to_owned()));
    assert!(agy.stdin.as_deref().unwrap().contains("%PATH%"));

    let codex = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Codex,
        bin: Some(codex_bin),
        prompt: malicious.to_owned(),
        model: None,
        session_id: Some("thr-3".to_owned()),
        effort: Some("medium".to_owned()),
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: false,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    assert_eq!(codex.stdin.as_deref(), Some(malicious));
    assert!(codex.args.contains(&"resume".to_owned()));
    assert!(
        codex
            .args
            .contains(&"model_reasoning_effort=\"medium\"".to_owned()),
        "codex model_reasoning_effort must be TOML-quoted"
    );
}

#[test]
fn cli_request_security_validations_reject_unsafe_inputs() {
    // Reject arbitrary binary names.
    assert!(validate_bin_for_adapter(AdapterId::Claude, std::path::Path::new("cmd.exe")).is_err());
    assert!(validate_bin_for_adapter(AdapterId::Agy, std::path::Path::new("/bin/sh")).is_err());
    assert!(validate_bin_for_adapter(AdapterId::Codex, std::path::Path::new("pwsh.exe")).is_err());
    assert!(
        validate_bin_for_adapter(AdapterId::Claude, std::path::Path::new("claude.exe")).is_ok()
    );

    // Reject disallowed environment variable keys.
    assert!(validate_env_key("PATH").is_err());
    assert!(validate_env_key("LD_PRELOAD").is_err());
    assert!(validate_env_key("NODE_OPTIONS").is_err());
    assert!(validate_env_key("COMSPEC").is_err());
    assert!(validate_env_key("ARCHA_DATA_DIR").is_ok());
    assert!(validate_env_key("ARCHA_DOC_ID").is_ok());

    // Reject extra_args in build_cli_command.
    assert!(
        build_cli_command(&CliRunConfig {
            adapter: AdapterId::Claude,
            bin: Some(std::path::PathBuf::from("claude")),
            prompt: "hi".to_owned(),
            model: None,
            session_id: None,
            effort: None,
            cwd: None,
            env: Vec::new(),
            extra_args: vec!["--dangerously-eval".to_owned()],
            timeout_ms: None,
            mcp: None,
            include_designer_prompt: false,
            research: false,
            fast_mode: false,
            images: Vec::new(),
        })
        .is_err()
    );

    // Reject cwd escaping allowed workspace root.
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let inside = root.path().join("sub");
    std::fs::create_dir_all(&inside).unwrap();
    assert!(validate_cwd(&inside, root.path()).is_ok());
    assert!(validate_cwd(outside.path(), root.path()).is_err());

    // Reject leading-dash or shell metacharacters in model/session_id.
    assert!(
        resolve_cli_request(
            &AgentCliRequest {
                adapter: AdapterId::Claude,
                prompt: "hi".to_owned(),
                run_id: None,
                model: Some("--evil".to_owned()),
                session_id: None,
                effort: None,
                fast_mode: false,
                doc_id: None,
                timeout_ms: None,
                images: Vec::new(),
                account_id: None,
            },
            Some(root.path()),
            Some(root.path()),
        )
        .is_err()
    );
}

#[test]
fn large_stdin_does_not_deadlock_subprocess_streaming() {
    let Some(node) = archa_ai::agent::find_bin("node") else {
        return;
    };
    let big_prompt = "x".repeat(128 * 1024);
    let script = r#"
let bytes = 0;
process.stdin.on('data', (c) => { bytes += c.length; });
process.stdin.on('end', () => {
  console.log(JSON.stringify({type:"result",is_error:false,result:"read:" + bytes}));
});
"#;
    let built = BuiltCliCommand {
        bin: node,
        args: vec!["-e".to_owned(), script.to_owned()],
        stdin: Some(big_prompt.clone()),
    };
    let out = spawn_built_and_stream(
        AdapterId::Claude,
        &built,
        None,
        &[],
        Some(5_000),
        &mut |_| {},
    )
    .unwrap();
    assert!(!out.failed, "stderr: {}", out.stderr);
    assert_eq!(out.final_text, format!("read:{}", big_prompt.len()));
}

#[test]
fn orchestra_consumes_tell_worker_follow_ups() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let hub = OrchestraHub::new();
    let seen = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let runs = std::sync::Arc::new(AtomicUsize::new(0));
    let seen_clone = seen.clone();
    let runs_clone = runs.clone();
    let hub_clone = hub.clone();

    let w = hub
        .delegate_and_spawn(
            DelegateRequest {
                parent_thread_id: "lead-inbox".to_owned(),
                name: "worker-a".to_owned(),
                task: "initial".to_owned(),
            },
            move |wid, prompt| {
                let n = runs_clone.fetch_add(1, Ordering::SeqCst);
                seen_clone.lock().unwrap().push(prompt.to_owned());
                if n == 0 {
                    // Queue a follow-up while the first turn is still running.
                    hub_clone.tell(wid, "follow-up").unwrap();
                }
                Ok(format!("done:{prompt}"))
            },
        )
        .unwrap();

    let res = hub.wait_blocking(
        Some(std::slice::from_ref(&w.thread_id)),
        Duration::from_secs(2),
    );
    assert!(!res.timed_out);
    assert_eq!(res.workers[0].status, WorkerStatus::Done);
    assert_eq!(res.workers[0].report.as_deref(), Some("done:follow-up"));
    assert_eq!(*seen.lock().unwrap(), vec!["initial", "follow-up"]);
}

#[test]
fn spawn_and_stream_runs_real_subprocess_and_enforces_timeout() {
    let Some(node) = archa_ai::agent::find_bin("node") else {
        return;
    };
    let script = r#"
console.log(JSON.stringify({type:"system",session_id:"live-1"}));
console.log(JSON.stringify({type:"stream_event",event:{type:"content_block_delta",delta:{type:"thinking_delta",thinking:"Analyzing "}}}));
console.log(JSON.stringify({type:"stream_event",event:{type:"content_block_stop"}}));
console.log(JSON.stringify({type:"assistant",message:{content:[{type:"tool_use",id:"t1",name:"mcp__archadev__set_plan",input:{steps:["A","B"],why:"Order work",phase:"plan",step:1}}]}}));
console.log(JSON.stringify({type:"result",is_error:false,result:"Done streaming",total_cost_usd:0.01}));
"#;
    let mut streamed = Vec::new();
    let built = BuiltCliCommand {
        bin: node.clone(),
        args: vec!["-e".to_owned(), script.to_owned()],
        stdin: None,
    };
    let outcome = spawn_built_and_stream(
        AdapterId::Claude,
        &built,
        None,
        &[],
        Some(10_000),
        &mut |ev| streamed.push(ev.clone()),
    )
    .unwrap();
    assert!(!outcome.failed, "stderr: {}", outcome.stderr);
    assert!(!outcome.timed_out);
    assert_eq!(outcome.session_id.as_deref(), Some("live-1"));
    assert_eq!(outcome.final_text, "Done streaming");
    assert!(
        streamed
            .iter()
            .any(|e| matches!(e, AgentEvent::Thought { text, .. } if text == "Analyzing "))
    );
    assert!(
        streamed
            .iter()
            .any(|e| matches!(e, AgentEvent::Tool { meta: Some(m), .. } if m.why.as_deref() == Some("Order work")))
    );

    // Timeout enforcement kills a hanging subprocess.
    let hang = BuiltCliCommand {
        bin: node,
        args: vec!["-e".to_owned(), "setTimeout(() => {}, 10000);".to_owned()],
        stdin: None,
    };
    let timed_out =
        spawn_built_and_stream(AdapterId::Claude, &hang, None, &[], Some(250), &mut |_| {})
            .unwrap();
    assert!(timed_out.timed_out);
    assert!(timed_out.failed);
}

#[test]
fn orchestra_delegate_and_spawn_executes_and_wait_blocking_respects_timeout() {
    let hub = OrchestraHub::new();
    let w = hub
        .delegate_and_spawn(
            DelegateRequest {
                parent_thread_id: "lead-fast".to_owned(),
                name: "fast".to_owned(),
                task: "compute".to_owned(),
            },
            |_wid, task| {
                std::thread::sleep(Duration::from_millis(40));
                Ok(format!("completed:{task}"))
            },
        )
        .unwrap();
    assert_eq!(w.status, WorkerStatus::Working);

    let done = hub.wait_blocking(
        Some(std::slice::from_ref(&w.thread_id)),
        Duration::from_secs(2),
    );
    assert!(!done.timed_out);
    assert_eq!(done.workers[0].status, WorkerStatus::Done);
    assert_eq!(done.workers[0].report.as_deref(), Some("completed:compute"));

    let slow = hub
        .delegate_and_spawn(
            DelegateRequest {
                parent_thread_id: "lead-slow".to_owned(),
                name: "slow".to_owned(),
                task: "wait".to_owned(),
            },
            |_wid, _task| {
                std::thread::sleep(Duration::from_millis(300));
                Ok("late".to_owned())
            },
        )
        .unwrap();
    let early = hub.wait_blocking(
        Some(std::slice::from_ref(&slow.thread_id)),
        Duration::from_millis(50),
    );
    assert!(early.timed_out);
    assert_eq!(early.workers[0].status, WorkerStatus::Working);

    let finished = hub.wait_blocking(Some(&[slow.thread_id]), Duration::from_secs(2));
    assert!(!finished.timed_out);
    assert_eq!(finished.workers[0].status, WorkerStatus::Done);
}

#[test]
fn mcp_config_file_allowlists_env_and_deletes_on_drop() {
    use archa_ai::agent::{McpRunConfig, write_mcp_config_file};
    let tmp = tempfile::tempdir().unwrap();

    // Rejects API keys / disallowed env keys.
    let bad = McpRunConfig {
        command: std::path::PathBuf::from("archa-mcp"),
        args: vec![],
        env: vec![("OPENROUTER_API_KEY".to_owned(), "sk-secret".to_owned())],
        config_file: None,
        allowed_tools: vec![],
    };
    assert!(write_mcp_config_file(tmp.path(), "run-bad", &bad).is_err());

    let bad2 = McpRunConfig {
        command: std::path::PathBuf::from("archa-mcp"),
        args: vec![],
        env: vec![("ANTHROPIC_API_KEY".to_owned(), "sk-ant".to_owned())],
        config_file: None,
        allowed_tools: vec![],
    };
    assert!(write_mcp_config_file(tmp.path(), "run-bad2", &bad2).is_err());

    let good = McpRunConfig {
        command: std::path::PathBuf::from("/usr/local/bin/archa-mcp"),
        args: vec![
            "--data-dir".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ],
        env: vec![
            ("ARCHA_AGENT".to_owned(), "claude".to_owned()),
            (
                "ARCHA_DATA_DIR".to_owned(),
                tmp.path().to_string_lossy().into_owned(),
            ),
        ],
        config_file: None,
        allowed_tools: vec!["execute".to_owned(), "screenshot".to_owned()],
    };
    let guard = write_mcp_config_file(tmp.path(), "run-ok", &good).unwrap();
    let cfg_path = guard.path().to_path_buf();
    assert!(cfg_path.exists());
    let text = std::fs::read_to_string(&cfg_path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        parsed["mcpServers"]["archadev"]["command"],
        "/usr/local/bin/archa-mcp"
    );
    assert_eq!(
        parsed["mcpServers"]["archadev"]["env"]["ARCHA_AGENT"],
        "claude"
    );
    assert!(!text.contains("OPENROUTER_API_KEY"));
    drop(guard);
    assert!(
        !cfg_path.exists(),
        "temp MCP config should be deleted on drop"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn build_cli_command_wires_mcp_and_designer_prompt_for_all_adapters() {
    use archa_ai::agent::{CORE_GUIDES, DESIGNER_PROMPT, GUIDE_INDEX, McpRunConfig};
    let cfg_path = std::path::PathBuf::from("mcp-test.json");
    let mcp = McpRunConfig {
        command: std::path::PathBuf::from("archa-mcp"),
        args: vec!["--data-dir".to_owned(), "/tmp/archa".to_owned()],
        env: vec![("ARCHA_AGENT".to_owned(), "claude".to_owned())],
        config_file: Some(cfg_path),
        allowed_tools: vec!["create_node".to_owned(), "say".to_owned()],
    };

    // Claude: --mcp-config, --strict-mcp-config, --allowedTools, --thinking, --setting-sources, --tools '', --system-prompt
    let claude = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Claude,
        bin: Some(std::path::PathBuf::from("claude")),
        prompt: "Build hero".to_owned(),
        model: None,
        session_id: None,
        effort: None,
        cwd: None,
        env: vec![],
        extra_args: vec![],
        timeout_ms: None,
        mcp: Some(mcp.clone()),
        include_designer_prompt: true,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    assert!(claude.args.contains(&"--mcp-config".to_owned()));
    assert!(claude.args.contains(&"--strict-mcp-config".to_owned()));
    assert!(
        claude
            .args
            .contains(&"mcp__archadev__create_node,mcp__archadev__say".to_owned())
    );
    assert!(claude.args.contains(&"--thinking".to_owned()));
    assert!(claude.args.contains(&"adaptive".to_owned()));
    assert!(claude.args.contains(&"--thinking-display".to_owned()));
    assert!(claude.args.contains(&"summarized".to_owned()));
    assert!(claude.args.contains(&"--setting-sources".to_owned()));
    assert!(claude.args.contains(&"project,local".to_owned()));
    assert!(claude.args.contains(&"--tools".to_owned()));
    assert!(claude.args.contains(&String::new()));
    assert!(claude.args.contains(&"--system-prompt".to_owned()));
    assert!(claude.args.iter().any(|a| a.contains(DESIGNER_PROMPT)));
    assert!(claude.args.iter().any(|a| a.contains(CORE_GUIDES)));
    assert!(claude.args.iter().any(|a| a.contains(GUIDE_INDEX)));
    assert_eq!(claude.stdin.as_deref(), Some("Build hero"));

    // Agy: DESIGNER_PROMPT + CORE_GUIDES + EXECUTE_API_DOC on fresh stdin; tools note on resumed stdin
    let agy_fresh = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Agy,
        bin: Some(std::path::PathBuf::from("agy")),
        prompt: "Build hero".to_owned(),
        model: None,
        session_id: None,
        effort: None,
        cwd: None,
        env: vec![],
        extra_args: vec![],
        timeout_ms: None,
        mcp: Some(mcp.clone()),
        include_designer_prompt: true,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    let fresh_json: serde_json::Value =
        serde_json::from_str(agy_fresh.stdin.as_deref().unwrap().trim()).unwrap();
    let fresh_content = fresh_json["message"]["content"].as_str().unwrap();
    assert!(fresh_content.contains(DESIGNER_PROMPT));
    assert!(fresh_content.contains(CORE_GUIDES));
    assert!(
        fresh_content.contains("default research=false")
            || fresh_content.contains("never a shell, Python, web browser, or file tools"),
        "default research=false agy_tools_note must forbid web browser"
    );
    assert!(
        fresh_content.contains("create_node { parent?, node }"),
        "agy_tools_note must include registered tools from mcp.allowed_tools"
    );

    let agy_resume = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Agy,
        bin: Some(std::path::PathBuf::from("agy")),
        prompt: "Tweaks".to_owned(),
        model: None,
        session_id: Some("conv-1".to_owned()),
        effort: None,
        cwd: None,
        env: vec![],
        extra_args: vec![],
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: true,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    let resume_json: serde_json::Value =
        serde_json::from_str(agy_resume.stdin.as_deref().unwrap().trim()).unwrap();
    let resume_content = resume_json["message"]["content"].as_str().unwrap();
    assert!(resume_content.contains("create_node { parent?, node }"));
    assert!(!resume_content.contains(DESIGNER_PROMPT));
    assert!(resume_content.ends_with("Tweaks"));

    // Codex: -c mcp_servers.archadev.*, tool_timeout_sec=660, DESIGNER_PROMPT + CORE_GUIDES + EXECUTE_API_DOC on fresh stdin
    let codex = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Codex,
        bin: Some(std::path::PathBuf::from("codex")),
        prompt: "Build nav".to_owned(),
        model: None,
        session_id: None,
        effort: None,
        cwd: None,
        env: vec![],
        extra_args: vec![],
        timeout_ms: None,
        mcp: Some(mcp),
        include_designer_prompt: true,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    })
    .unwrap();
    assert!(
        codex
            .args
            .iter()
            .any(|a| a.starts_with("mcp_servers.archadev.command="))
    );
    assert!(
        codex
            .args
            .iter()
            .any(|a| a.starts_with("mcp_servers.archadev.args="))
    );
    assert!(
        codex
            .args
            .iter()
            .any(|a| a == "mcp_servers.archadev.env.ARCHA_AGENT=\"claude\"")
    );
    assert!(
        codex
            .args
            .iter()
            .any(|a| a == "mcp_servers.archadev.tool_timeout_sec=660")
    );
    let codex_stdin = codex.stdin.as_deref().unwrap();
    assert!(codex_stdin.contains(DESIGNER_PROMPT));
    assert!(codex_stdin.contains(CORE_GUIDES));
    assert!(!codex_stdin.contains("execute tool documentation:"));
}

#[test]
fn child_exit_with_grandchild_holding_pipe_does_not_false_timeout() {
    let node =
        archa_ai::agent::find_bin("node").expect("node must be installed for grandchild pipe test");
    // Direct child prints result and exits 0 immediately, while spawning a grandchild
    // that inherits stdout and sleeps for 15 seconds. Timeout is 5000ms (<< 15s, with
    // headroom for Node cold start on busy CI runners), and the runner MUST finish
    // cleanly with timed_out == false and failed == false.
    let script = r"
const { spawn } = require('node:child_process');
const child = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 15000)'], {
  stdio: ['ignore', 'inherit', 'inherit'],
  detached: false,
});
child.unref();
console.log(JSON.stringify({ type: 'result', is_error: false, result: 'Exited cleanly' }));
process.exit(0);
";
    let built = BuiltCliCommand {
        bin: node,
        args: vec!["-e".to_owned(), script.to_owned()],
        stdin: None,
    };
    let start = std::time::Instant::now();
    let outcome = spawn_built_and_stream(
        AdapterId::Claude,
        &built,
        None,
        &[],
        Some(5_000),
        &mut |_| {},
    )
    .unwrap();
    let elapsed = start.elapsed();
    assert!(
        !outcome.timed_out,
        "grandchild holding pipe triggered false timeout"
    );
    assert!(
        !outcome.failed,
        "expected success, stderr: {}",
        outcome.stderr
    );
    assert_eq!(outcome.exit_code, Some(0));
    assert_eq!(outcome.final_text, "Exited cleanly");
    assert!(
        elapsed < Duration::from_secs(10),
        "took too long: {elapsed:?}"
    );
}

#[test]
fn orchestra_atomic_drain_or_complete_never_loses_tell_messages() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};

    for _ in 0..50 {
        let hub = OrchestraHub::new();
        let queued_count = Arc::new(AtomicUsize::new(0));
        let seen_count = Arc::new(AtomicUsize::new(0));
        let seen_clone = seen_count.clone();
        let barrier = Arc::new(Barrier::new(2));
        let worker_barrier = barrier.clone();
        let first_turn = Arc::new(AtomicUsize::new(0));
        let ft = first_turn.clone();

        let w = hub
            .delegate_and_spawn(
                DelegateRequest {
                    parent_thread_id: "lead-race".to_owned(),
                    name: "racer".to_owned(),
                    task: "initial".to_owned(),
                },
                move |_wid, prompt| {
                    if ft.fetch_add(1, Ordering::SeqCst) == 0 {
                        // Synchronize with teller thread so tell() races directly with completion.
                        worker_barrier.wait();
                    }
                    if prompt != "initial" {
                        let n = prompt.split("\n\n").filter(|s| !s.is_empty()).count();
                        seen_clone.fetch_add(n, Ordering::SeqCst);
                    }
                    Ok("ok".to_owned())
                },
            )
            .unwrap();

        let hub_tell = hub.clone();
        let wid = w.thread_id.clone();
        let q = queued_count.clone();
        let teller = std::thread::spawn(move || {
            barrier.wait();
            for i in 0..10 {
                if let Ok(res) = hub_tell.tell(&wid, &format!("msg-{i}"))
                    && res.queued
                {
                    q.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
        teller.join().unwrap();

        let done = hub.wait_blocking(
            Some(std::slice::from_ref(&w.thread_id)),
            Duration::from_secs(2),
        );
        assert!(!done.timed_out);
        assert_eq!(done.workers[0].status, WorkerStatus::Done);
        // Every tell() that reported `queued: true` MUST have been delivered before Done!
        assert_eq!(
            seen_count.load(Ordering::SeqCst),
            queued_count.load(Ordering::SeqCst),
            "a queued tell_worker message was lost during completion"
        );
    }
}

#[cfg(unix)]
#[test]
fn mcp_config_file_has_mode_0600_on_unix() {
    use archa_ai::agent::{McpRunConfig, write_mcp_config_file};
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = McpRunConfig {
        command: std::path::PathBuf::from("archa-mcp"),
        args: vec![],
        env: vec![("ARCHA_AGENT".to_owned(), "claude".to_owned())],
        config_file: None,
        allowed_tools: vec![],
    };
    let guard = write_mcp_config_file(tmp.path(), "perm-test", &cfg).unwrap();
    let mode = std::fs::metadata(guard.path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "MCP config must be owner-only (0600)");
    let dir_mode = std::fs::metadata(tmp.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700, "MCP config dir must be owner-only (0700)");
}

#[cfg(unix)]
#[test]
fn unix_timeout_kills_entire_process_group() {
    let node = archa_ai::agent::find_bin("node").expect("node must be installed for pgid test");
    let pid_file = tempfile::NamedTempFile::new().unwrap();
    let pid_path = pid_file.path().to_string_lossy().into_owned();
    let script = format!(
        r"
const fs = require('node:fs');
const {{ spawn }} = require('node:child_process');
const gc = spawn(process.execPath, ['-e', 'setTimeout(() => {{}}, 30000)'], {{ stdio: 'ignore' }});
fs.writeFileSync({pid_json}, String(gc.pid));
setTimeout(() => {{}}, 30000);
",
        pid_json = serde_json::to_string(&pid_path).unwrap()
    );
    let built = BuiltCliCommand {
        bin: node,
        args: vec!["-e".to_owned(), script],
        stdin: None,
    };
    let outcome = spawn_built_and_stream(
        AdapterId::Claude,
        &built,
        None,
        &[],
        Some(2_000),
        &mut |_| {},
    )
    .unwrap();
    assert!(outcome.timed_out);
    assert!(outcome.failed);
    let wait_deadline = std::time::Instant::now() + Duration::from_secs(2);
    let gc_pid: Option<i32> = loop {
        if let Ok(raw) = std::fs::read_to_string(&pid_path)
            && let Ok(pid) = raw.trim().parse::<i32>()
        {
            break Some(pid);
        }
        if std::time::Instant::now() >= wait_deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let Some(gc_pid) = gc_pid else {
        panic!("grandchild pid file was not written before deadline");
    };
    std::thread::sleep(Duration::from_millis(200));
    let still_alive = std::process::Command::new("kill")
        .args(["-0", &gc_pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(
        !still_alive,
        "grandchild pid {gc_pid} should have been killed with its process group"
    );
}

#[test]
fn agy_tools_note_variants_and_registry_list() {
    use archa_ai::agent::agy_tools_note;
    let tools = vec![
        "get_state".to_owned(),
        "build".to_owned(),
        "say".to_owned(),
        "browser".to_owned(),
        "custom_tool".to_owned(),
    ];
    let no_research = agy_tools_note(false, &tools);
    // The state is already in the message: no hint for get_state, and an explicit "do not call it".
    assert!(!no_research.contains("get_state {}"));
    assert!(no_research.contains("do not call get_state"));
    assert!(no_research.contains("build { parent?, nodes"));
    assert!(no_research.contains("say { text }"));
    assert!(no_research.contains("custom_tool { … }"));
    assert!(!no_research.contains("browser { action"));
    assert!(no_research.contains("never a shell, Python, web browser, or file tools"));

    let with_research = agy_tools_note(true, &tools);
    assert!(with_research.contains("browser { action, … }"));
    assert!(with_research.contains("capture reads a whole web page"));
}

#[test]
fn cleanup_orphan_mcp_configs_keeps_recent_and_unrelated_files() {
    use archa_ai::agent::cleanup_orphan_mcp_configs;
    let tmp = tempfile::tempdir().unwrap();
    let recent = tmp.path().join("mcp-recent.json");
    let other = tmp.path().join("notes.txt");
    std::fs::write(&recent, "{}").unwrap();
    std::fs::write(&other, "keep").unwrap();
    cleanup_orphan_mcp_configs(tmp.path());
    assert!(recent.exists());
    assert!(other.exists());
}

#[test]
fn claude_fast_mode_is_a_fixed_settings_argument() {
    let mk = |fast_mode: bool| CliRunConfig {
        adapter: AdapterId::Claude,
        bin: Some(std::path::PathBuf::from("/usr/bin/claude")),
        prompt: "hi".to_owned(),
        model: Some("claude-opus-5-5".to_owned()),
        session_id: None,
        effort: Some("xhigh".to_owned()),
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: false,
        research: false,
        fast_mode,
        images: Vec::new(),
    };
    let on = build_cli_command(&mk(true)).unwrap().args;
    let i = on
        .iter()
        .position(|a| a == "--settings")
        .expect("--settings");
    assert_eq!(on[i + 1], r#"{"fastMode":true}"#);
    assert!(on.windows(2).any(|w| w[0] == "--effort" && w[1] == "xhigh"));
    assert!(
        !build_cli_command(&mk(false))
            .unwrap()
            .args
            .contains(&"--settings".to_owned())
    );
}

/// Reads the real catalogs of the CLIs installed on this machine. Run by hand:
/// `cargo test -p archa-ai --test ai live_catalogs -- --ignored --nocapture`.
#[test]
#[ignore = "needs the real CLIs; prints what each one offers"]
fn live_catalogs() {
    for id in AdapterId::ALL {
        let c = archa_ai::agent::model_catalog(id, true);
        println!(
            "{}: installed={} source={:?} version={:?} models={}",
            id.bin(),
            c.installed,
            c.source,
            c.cli_version,
            c.models.len()
        );
        for m in &c.models {
            println!(
                "  {} | {} | {:?} | levels={:?} default={:?} fast={} min={:?} needsUpdate={}",
                m.id,
                m.label,
                m.group,
                m.effort_levels,
                m.default_effort,
                m.fast_mode,
                m.min_cli_version,
                m.needs_update
            );
        }
    }
}

/// Real `agy` 1.6.4 stream (`--output-format stream-json`), captured from a run that used a tool.
const AGY_STREAM: &[&str] = &[
    r#"{"event":"init","conversation_id":"c-1","init":{"cwd":"C:\x","tools":["run_command"]}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":0,"state":"DONE","step_type":"user_input"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":1,"state":"DONE","step_type":"agent_response","duration_seconds":2.3,"usage":{"input_tokens":1}}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"echo hi"}}}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"DONE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"echo hi"},"output":"Command exited with code 0.\n\nCommand output:\nhi\r\n"}}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"do"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"ne"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":3,"state":"DONE","step_type":"agent_response","text_delta":"\n"}}"#,
    r#"{"event":"result","result":{"conversation_id":"c-1","status":"SUCCESS","response":"done\n","num_turns":1}}"#,
];

#[test]
fn agy_current_stream_yields_session_tool_reply_and_turn() {
    let mut p = parser_for(AdapterId::Agy);
    let events: Vec<AgentEvent> = AGY_STREAM.iter().flat_map(|l| p.line(l)).collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::Session { id } if id == "c-1"))
    );
    let deltas: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Delta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, ["do", "done"]);
    assert!(events.iter().any(|e| matches!(
        e, AgentEvent::Tool { call_id: Some(id), .. } if id == "c-1:2"
    )));
    assert!(events.iter().any(|e| matches!(
        e, AgentEvent::Result { call_id, failed: false, text, .. } if call_id == "c-1:2" && text.contains("hi")
    )));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::Text { text } if text == "done"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::Final { text } if text == "done"))
    );
    assert!(matches!(
        events.last(),
        Some(AgentEvent::Turn { ok: true, .. })
    ));
}

#[test]
fn agy_error_result_is_reported_as_error_and_failed_turn() {
    let mut p = parser_for(AdapterId::Agy);
    let ev = p.line(r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"invalid model selection (--model \"x\")"}}"#);
    assert!(matches!(
        ev.as_slice(),
        [AgentEvent::Error { text }, AgentEvent::Turn { ok: false, .. }] if text.contains("invalid model")
    ));
}

fn run_node(adapter: AdapterId, script: &str) -> archa_ai::agent::CliRunOutcome {
    let node = archa_ai::agent::find_bin("node").expect("node on PATH");
    let built = BuiltCliCommand {
        bin: node,
        args: vec!["-e".to_owned(), script.to_owned()],
        stdin: None,
    };
    spawn_built_and_stream(adapter, &built, None, &[], Some(20_000), &mut |_| {}).unwrap()
}

#[test]
fn silent_clean_exit_is_reported_as_a_failed_run_with_a_message() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let out = run_node(
        AdapterId::Agy,
        r#"console.log(JSON.stringify({unknown:"format"}));"#,
    );
    assert!(out.failed);
    let err = out.events.iter().find_map(|e| match e {
        AgentEvent::Error { text } => Some(text.clone()),
        _ => None,
    });
    let err = err.expect("an error event explains the silent run");
    assert!(
        err.contains("without a reply") && err.contains("exit code 0"),
        "{err}"
    );
}

#[test]
fn non_zero_exit_without_output_reports_code_and_stderr() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let out = run_node(
        AdapterId::Claude,
        r#"console.error("Not logged in · Please run /login"); process.exit(1);"#,
    );
    assert!(out.failed);
    assert_eq!(out.exit_code, Some(1));
    let err = out.events.iter().find_map(|e| match e {
        AgentEvent::Error { text } => Some(text.clone()),
        _ => None,
    });
    let err = err.expect("error event");
    assert!(
        err.contains("exited with code 1") && err.contains("Not logged in"),
        "{err}"
    );
}

#[test]
fn a_reply_or_a_cli_error_is_not_overridden_by_the_silent_run_message() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let ok = run_node(
        AdapterId::Claude,
        r#"console.log(JSON.stringify({type:"result",is_error:false,result:"fine"}));"#,
    );
    assert!(!ok.failed);
    assert_eq!(
        ok.events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Error { .. }))
            .count(),
        0
    );
    let bad = run_node(
        AdapterId::Claude,
        r#"console.log(JSON.stringify({type:"result",is_error:true,result:"boom"})); process.exit(1);"#,
    );
    assert_eq!(
        bad.events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Error { .. }))
            .count(),
        1
    );
}

#[test]
fn tool_only_runs_are_legitimate_for_claude_and_agy() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let claude = run_node(
        AdapterId::Claude,
        r#"
console.log(JSON.stringify({type:"assistant",message:{content:[{type:"tool_use",id:"t1",name:"mcp__archadev__done",input:{summary:"x"}}]}}));
console.log(JSON.stringify({type:"user",message:{content:[{type:"tool_result",tool_use_id:"t1",is_error:false,content:""}]}}));
console.log(JSON.stringify({type:"result",is_error:false,result:""}));
"#,
    );
    assert!(
        !claude.failed,
        "claude tool-only run flagged: {:?}",
        claude.events
    );
    assert!(
        !claude
            .events
            .iter()
            .any(|e| matches!(e, AgentEvent::Error { .. }))
    );

    let agy = run_node(
        AdapterId::Agy,
        r#"
console.log(JSON.stringify({event:"step_update",step_update:{conversation_id:"c",step_index:1,state:"ACTIVE",step_type:"tool",tool_name:"run_command",tool_info:{name:"run_command",parameters:{CommandLine:"echo hi"}}}}));
console.log(JSON.stringify({event:"step_update",step_update:{conversation_id:"c",step_index:1,state:"DONE",step_type:"tool",tool_name:"run_command",tool_info:{name:"run_command",parameters:{},output:"Command exited with code 0.\n"}}}));
console.log(JSON.stringify({event:"result",result:{conversation_id:"c",status:"SUCCESS",response:""}}));
"#,
    );
    assert!(!agy.failed, "agy tool-only run flagged: {:?}", agy.events);
    assert!(
        !agy.events
            .iter()
            .any(|e| matches!(e, AgentEvent::Error { .. }))
    );
}

#[test]
fn tool_only_run_with_a_failing_exit_code_is_still_reported() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let out = run_node(
        AdapterId::Claude,
        r#"
console.log(JSON.stringify({type:"assistant",message:{content:[{type:"tool_use",id:"t1",name:"x",input:{}}]}}));
console.error("crashed"); process.exit(2);
"#,
    );
    assert!(out.failed);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, AgentEvent::Error { text } if text.contains("code 2")))
    );
}

#[test]
fn stderr_shown_to_the_user_is_redacted() {
    if archa_ai::agent::find_bin("node").is_none() {
        return;
    }
    let out = run_node(
        AdapterId::Claude,
        r#"console.error("auth failed: token sk-ant-abc123 at /home/Someone/.claude"); process.exit(1);"#,
    );
    let shown: Vec<&str> = std::iter::once(out.stderr.as_str())
        .chain(out.events.iter().filter_map(|e| match e {
            AgentEvent::Error { text } => Some(text.as_str()),
            _ => None,
        }))
        .collect();
    assert!(shown.iter().any(|t| t.contains("auth failed")));
    for t in shown {
        assert!(
            !t.contains("sk-ant-abc123") && !t.contains("Someone"),
            "{t}"
        );
    }
}

/// Runs the real Claude Code (through whatever shim is installed) with the full designer prompt and
/// asserts a reply arrives. Run by hand:
/// `cargo test -p archa-ai --test ai live_claude_replies -- --ignored --nocapture`.
#[test]
#[ignore = "needs the real Claude Code CLI and network"]
fn live_claude_replies() {
    let cfg = CliRunConfig {
        adapter: AdapterId::Claude,
        bin: None,
        prompt: "Reply with the single word PONG. \"quotes\" %PATH% ^ & |\nsecond line".to_owned(),
        model: None,
        session_id: None,
        effort: None,
        cwd: None,
        env: vec![],
        extra_args: vec![],
        timeout_ms: Some(120_000),
        mcp: None,
        include_designer_prompt: true,
        research: false,
        fast_mode: false,
        images: Vec::new(),
    };
    let out = archa_ai::agent::spawn_and_stream(&cfg, |_| {}).expect("spawn Claude Code");
    println!("final_text={:?} stderr={:?}", out.final_text, out.stderr);
    assert!(!out.failed, "run failed: {}", out.stderr);
    assert_ne!(out.final_text.trim(), "");
}
