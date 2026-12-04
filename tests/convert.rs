//! The conversion of prompts of the binary, by a stand-in for an LLM of an API like `OpenAI`'s:
//! both ways, with the LoRAs and the weights held back from it and put back, its key sent to it
//! alone, one conversion at a time, and why one failed.
use axum::{
    Json, Router,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

use server::Server;

#[path = "support/server.rs"]
mod server;

/// A key of no account.
const KEY: &str = "made-up-key-of-the-test";

/// How the stand-in answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Well,
    /// Words that are no JSON.
    Garbled,
    /// Well, a second and a half late.
    Late,
}

#[derive(Default)]
struct Heard {
    /// What it was asked, with the authorization it was asked with.
    asked: Vec<(Value, Option<String>)>,
}

struct Llm {
    base: String,
    heard: Arc<Mutex<Heard>>,
    way: Arc<Mutex<Way>>,
}

impl Llm {
    async fn start() -> Self {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let way = Arc::new(Mutex::new(Way::Well));
        let app = Router::new()
            .route("/v1/chat/completions", post(answer))
            .with_state((heard.clone(), way.clone()));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            base: format!("http://{address}/v1"),
            heard,
            way,
        }
    }

    fn answer_so(&self, way: Way) {
        *self.way.lock().expect("the way") = way;
    }

    fn asked(&self) -> Vec<(Value, Option<String>)> {
        self.heard.lock().expect("what it heard").asked.clone()
    }
}

type Stand = (Arc<Mutex<Heard>>, Arc<Mutex<Way>>);

async fn answer(
    State((heard, way)): State<Stand>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let authorization = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    heard
        .lock()
        .expect("what it heard")
        .asked
        .push((body.clone(), authorization));
    let way = *way.lock().expect("the way");
    if way == Way::Late {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    }
    let content = if way == Way::Garbled {
        "I would rather talk about the weather.".to_owned()
    } else if body["response_format"]["json_schema"]["name"] == "words" {
        r#"{"text": "A girl with red hair smiles under a blue sky."}"#.to_owned()
    } else if body["response_format"]["json_schema"]["name"] == "instruction" {
        r#"{"text": "Change the sky of <Picture 1> to a starry night."}"#.to_owned()
    } else {
        r#"Here are the tags: {"tags": ["1girl", "red_hair", "smile", "outdoors"]}"#.to_owned()
    };
    Json(json!({"choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}]}))
        .into_response()
}

/// The binary at home in `home`, its LLM at `url` waited for `timeout` seconds, or none.
fn desk(home: &std::path::Path, llm: Option<(&str, u32)>) -> Server {
    let settings = home.join("config.yaml");
    let llm = llm.map_or(String::new(), |(url, timeout)| {
        format!("llm: {{url: '{url}', model: sample, api_key: {KEY}, timeout: {timeout}}}\n")
    });
    std::fs::write(&settings, format!("comfyui: http://127.0.0.1:9\n{llm}")).expect("the settings");
    Server::start(home, |command| {
        command.arg("--config").arg(&settings);
    })
}

async fn convert(server: &Server, text: &str, to: &str) -> (u16, Value) {
    let answer = reqwest::Client::new()
        .post(server.url("/api/prompts/convert"))
        .json(&json!({"text": text, "to": to}))
        .send()
        .await
        .expect("the binary answers");
    let status = answer.status().as_u16();
    (status, answer.json().await.expect("JSON"))
}

async fn info(server: &Server) -> Value {
    reqwest::get(server.url("/api/info"))
        .await
        .expect("the binary answers")
        .json()
        .await
        .expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_is_converted_both_ways_with_its_loras_and_weights_kept() {
    let llm = Llm::start().await;
    let home = tempfile::tempdir().unwrap();
    let server = desk(home.path(), Some((&llm.base, 5)));
    assert_eq!(info(&server).await["llm"], true);

    let (status, words) = convert(
        &server,
        "1girl, (red hair:1.2), <lora:sea_view:0.8>, smile",
        "words",
    )
    .await;
    assert_eq!(status, 200, "{words}");
    assert_eq!(
        words["text"],
        "A girl with red hair smiles under a blue sky.\n<lora:sea_view:0.8>"
    );
    assert_eq!(words["to"], "words");
    let (asked, authorization) = &llm.asked()[0];
    assert_eq!(
        asked["messages"][1]["content"], "1girl, red hair, smile",
        "no LoRA, no weight"
    );
    assert_eq!(asked["model"], "sample");
    assert_eq!(
        authorization.as_deref(),
        Some(format!("Bearer {KEY}").as_str())
    );

    let (status, tags) = convert(
        &server,
        "a girl with (red hair:1.2) smiling outdoors",
        "tags",
    )
    .await;
    assert_eq!(status, 200, "{tags}");
    assert_eq!(tags["text"], "1girl, (red hair:1.2), smile, outdoors");
    assert_eq!(
        llm.asked()[1].0["response_format"]["json_schema"]["name"],
        "tags"
    );

    let (status, empty) = convert(&server, "<lora:sea_view>", "words").await;
    assert_eq!(status, 400, "{empty}");
    let log = std::fs::read_to_string(home.path().join("server.log")).unwrap();
    assert!(!log.contains(KEY), "the key is not logged");
    assert!(!info(&server).await.to_string().contains(KEY));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversion_that_fails_tells_why_and_one_runs_at_a_time() {
    let llm = Llm::start().await;
    let home = tempfile::tempdir().unwrap();
    let server = desk(home.path(), Some((&llm.base, 1)));
    llm.answer_so(Way::Garbled);
    let (status, failed) = convert(&server, "1girl", "words").await;
    assert_eq!(status, 502);
    assert!(
        failed["error"].as_str().unwrap().contains("no JSON"),
        "{failed}"
    );
    llm.answer_so(Way::Late);
    let (status, failed) = convert(&server, "1girl", "words").await;
    assert_eq!(status, 502);
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("did not answer in 1 seconds"),
        "{failed}"
    );

    let home = tempfile::tempdir().unwrap();
    let patient = desk(home.path(), Some((&llm.base, 5)));
    let (one, other) = tokio::join!(convert(&patient, "1girl", "words"), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        convert(&patient, "sky", "words").await
    });
    assert_eq!((one.0, other.0), (200, 409), "{one:?} {other:?}");

    let home = tempfile::tempdir().unwrap();
    let away = desk(home.path(), Some(("http://127.0.0.1:9/v1", 5)));
    let (status, failed) = convert(&away, "1girl", "words").await;
    assert_eq!(status, 502);
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("cannot be reached"),
        "{failed}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_llm_nothing_is_converted_and_the_desk_says_so() {
    let home = tempfile::tempdir().unwrap();
    let server = desk(home.path(), None);
    assert_eq!(info(&server).await["llm"], false);
    let (status, refused) = convert(&server, "1girl", "words").await;
    assert_eq!(status, 409);
    assert!(
        refused["error"].as_str().unwrap().contains("llm"),
        "{refused}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_instruction_is_converted_into_english_for_the_models_that_edit_pictures() {
    let llm = Llm::start().await;
    let home = tempfile::tempdir().unwrap();
    let server = desk(home.path(), Some((&llm.base, 5)));
    let (status, converted) = convert(&server, "<Picture 1>の空を星空にして", "instruction").await;
    assert_eq!(status, 200, "{converted}");
    assert_eq!(
        (&converted["text"], &converted["to"]),
        (
            &json!("Change the sky of <Picture 1> to a starry night."),
            &json!("instruction")
        )
    );
    let (asked, _) = &llm.asked()[0];
    assert_eq!(
        asked["messages"][1]["content"],
        "<Picture 1>の空を星空にして"
    );
    assert!(
        asked["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("edits pictures"),
        "{asked}"
    );
}
