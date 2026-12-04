//! Handing pictures of the shelf on to video-desk, when the environment gives its address
//! ([`crate::switches::VIDEO_DESK`]): its labels are told to choose one, and each picture is
//! sent as its whole PNG into video-desk's assets under the label chosen, one after another.
//! The desks share no database: video-desk keeps a picture once by what it holds.
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

use crate::Desk;
use crate::api::{Failure, bad, unreadable};
use crate::jobs::Size;
use crate::queue::Kind;
use crate::store::Refused;

/// How long video-desk is waited for, each time it is asked.
const WAIT: Duration = Duration::from_secs(30);

/// A label of video-desk, as the page chooses one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Label {
    pub id: String,
    pub name: String,
}

/// The labels of video-desk's answer to `GET /api/labels`: their ids and names alone.
///
/// # Errors
///
/// When it is no answer of labels.
pub fn labels_of(answer: &Value) -> Result<Vec<Label>, String> {
    answer["labels"]
        .as_array()
        .ok_or("video-desk answered no labels")?
        .iter()
        .map(|label| {
            let field = |name: &str| {
                label[name]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "video-desk answered a label without its id or name".to_owned())
            };
            Ok(Label {
                id: field("id")?,
                name: field("name")?,
            })
        })
        .collect()
}

/// The ids of the assets of video-desk's answer to `GET /api/assets`.
///
/// # Errors
///
/// When it is no answer of assets.
pub fn assets_of(answer: &Value) -> Result<HashSet<String>, String> {
    Ok(answer["assets"]
        .as_array()
        .ok_or("video-desk answered no assets")?
        .iter()
        .filter_map(|asset| asset["id"].as_str().map(str::to_owned))
        .collect())
}

/// What is told when video-desk answered `status` with `body`: the status, and the word of the
/// error it named, if it named one; never the rest of what it said.
#[must_use]
pub fn refusal(status: u16, body: &str) -> String {
    let word = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|told| told["error"].as_str().map(str::to_owned))
        .filter(|word| {
            !word.is_empty()
                && word.len() <= 40
                && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        });
    match word {
        Some(word) => format!("video-desk answered HTTP {status} ({word})"),
        None => format!("video-desk answered HTTP {status}"),
    }
}

/// The pictures sent for `character` (the pictures it holds, in their order) and the
/// `pictures` named, each once, in that order.
#[must_use]
pub fn sending(character: &[i64], pictures: &[i64]) -> Vec<i64> {
    let mut sent: Vec<i64> = Vec::new();
    for id in character.iter().chain(pictures) {
        if !sent.contains(id) {
            sent.push(*id);
        }
    }
    sent
}

/// The video-desk pictures are handed on to. Clones share it.
#[derive(Debug, Clone)]
pub struct VideoDesk {
    /// Its address, without a slash at the end.
    base: String,
    http: reqwest::Client,
}

impl VideoDesk {
    /// The video-desk at `base`.
    ///
    /// # Errors
    ///
    /// When the HTTP client cannot be made.
    pub fn new(base: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(WAIT)
            // a connection kept from the last request may be one video-desk has closed since
            // (stopped or started again), which would fail the next request for nothing and
            // tell no true reason: each of the few requests of a send connects anew
            .pool_max_idle_per_host(0)
            .build()
            .map_err(|error| format!("the HTTP client: {error}"))?;
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            http,
        })
    }

    /// What is told when video-desk could not be asked.
    fn unreached(error: &reqwest::Error) -> String {
        if error.is_timeout() {
            format!("video-desk did not answer in {} seconds", WAIT.as_secs())
        } else if error.is_connect() {
            "video-desk cannot be reached".to_owned()
        } else {
            "video-desk could not be asked".to_owned()
        }
    }

    /// What video-desk answers to `request`, as JSON.
    async fn asked(&self, request: reqwest::RequestBuilder) -> Result<Value, String> {
        let answer = request
            .send()
            .await
            .map_err(|error| Self::unreached(&error))?;
        let status = answer.status();
        let text = answer
            .text()
            .await
            .map_err(|error| Self::unreached(&error))?;
        if !status.is_success() {
            return Err(refusal(status.as_u16(), &text));
        }
        serde_json::from_str(&text).map_err(|_| "video-desk answered no JSON".to_owned())
    }

    /// Its labels.
    ///
    /// # Errors
    ///
    /// Why they could not be had.
    pub async fn labels(&self) -> Result<Vec<Label>, String> {
        let answer = self
            .asked(self.http.get(format!("{}/api/labels", self.base)))
            .await?;
        labels_of(&answer)
    }

    /// The ids of its assets.
    ///
    /// # Errors
    ///
    /// Why they could not be had.
    pub async fn assets(&self) -> Result<HashSet<String>, String> {
        let answer = self
            .asked(self.http.get(format!("{}/api/assets", self.base)))
            .await?;
        assets_of(&answer)
    }

    /// Puts `png`, named `name`, among its assets under `label`, and answers with the id of
    /// the asset it is.
    ///
    /// # Errors
    ///
    /// Why it was not put there.
    pub async fn upload(&self, png: &[u8], name: &str, label: &str) -> Result<String, String> {
        let boundary = format!("image-desk-{}", crate::jobs::now());
        let body = crate::multipart::form(
            &boundary,
            &[("label", label)],
            ("file", name, "image/png", png),
        );
        let request = self
            .http
            .post(format!("{}/api/assets", self.base))
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
        let answer = self.asked(request).await?;
        answer["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "video-desk answered no asset".to_owned())
    }
}

/// The routes of the handing on to video-desk, under `/api/video-desk`. They answer 409 while
/// the environment gives no address of video-desk.
pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/video-desk/labels", get(labels))
        .route("/video-desk/send", post(send))
}

/// The video-desk of `desk`, or why there is none.
fn handed_to(desk: &Desk) -> Result<&VideoDesk, Failure> {
    desk.video_desk.as_ref().ok_or_else(|| {
        Failure(
            StatusCode::CONFLICT,
            format!(
                "pictures are not handed on to video-desk: {} gives no address of it",
                crate::switches::VIDEO_DESK
            ),
        )
    })
}

/// `GET /api/video-desk/labels`: the labels of video-desk, by their ids and names.
async fn labels(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    let labels = handed_to(&desk)?
        .labels()
        .await
        .map_err(|why| Failure(StatusCode::BAD_GATEWAY, why))?;
    Ok(Json(json!({ "labels": labels })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sending {
    /// The id of a label of video-desk.
    label: String,
    #[serde(default)]
    pictures: Vec<i64>,
    /// A character whose pictures are sent, before those named.
    character: Option<i64>,
}

/// How one picture was handed on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sent {
    pub picture: i64,
    /// The id of the asset of video-desk it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Video-desk had it already, and has it under the label as well now.
    pub existed: bool,
    /// Why it was not handed on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `POST /api/video-desk/send`: hands the pictures named (and those of a character) on to
/// video-desk under a label, one after another, each as its whole PNG; one that fails leaves
/// the others to go on. Answers how each went.
async fn send(
    State(desk): State<Desk>,
    asked: Result<Json<Sending>, JsonRejection>,
) -> Result<Json<Value>, Failure> {
    let to = handed_to(&desk)?;
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let held = match asked.character {
        Some(id) => desk
            .tags
            .character(id)?
            .pictures
            .iter()
            .map(|held| held.id)
            .collect(),
        None => Vec::new(),
    };
    let pictures = sending(&held, &asked.pictures);
    if pictures.is_empty() {
        return Err(bad("pictures: no picture is named"));
    }
    let away = |why: String| Failure(StatusCode::BAD_GATEWAY, why);
    if !to
        .labels()
        .await
        .map_err(away)?
        .iter()
        .any(|label| label.id == asked.label)
    {
        return Err(bad("label: video-desk has no such label"));
    }
    let mut known = to.assets().await.map_err(away)?;
    let mut sent = Vec::with_capacity(pictures.len());
    for picture in pictures {
        let png = desk.jobs.picture(Kind::Final, picture, Size::Whole);
        let outcome = match png {
            Ok(png) => {
                to.upload(&png, &format!("image-desk-{picture}.png"), &asked.label)
                    .await
            }
            Err(Refused::NotFound(why) | Refused::Conflict(why) | Refused::Failed(why)) => Err(why),
        };
        sent.push(match outcome {
            Ok(asset) => Sent {
                picture,
                existed: !known.insert(asset.clone()),
                asset: Some(asset),
                error: None,
            },
            Err(why) => {
                tracing::warn!(picture, %why, "a picture was not handed on to video-desk");
                Sent {
                    picture,
                    asset: None,
                    existed: false,
                    error: Some(why),
                }
            }
        });
    }
    Ok(Json(json!({ "label": asked.label, "sent": sent })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_told_by_its_id_and_name_alone() {
        let answer = json!({"labels": [
            {"id": "a1", "name": "Sea", "jobs": 3, "videos": 2},
            {"id": "b2", "name": "Town", "jobs": 0, "videos": 0}
        ]});
        assert_eq!(
            labels_of(&answer),
            Ok(vec![
                Label {
                    id: "a1".into(),
                    name: "Sea".into()
                },
                Label {
                    id: "b2".into(),
                    name: "Town".into()
                },
            ])
        );
        assert!(labels_of(&json!({"error": "x"})).is_err());
        assert!(labels_of(&json!({"labels": [{"name": "no id"}]})).is_err());
    }

    #[test]
    fn the_assets_are_known_by_their_ids() {
        let answer = json!({"assets": [{"id": "0123456789abcdef", "labels": ["a1"]}, {"id": "fedcba9876543210"}]});
        let known = assets_of(&answer).unwrap();
        assert!(known.contains("0123456789abcdef") && known.contains("fedcba9876543210"));
        assert!(assets_of(&json!([])).is_err());
    }

    #[test]
    fn a_refusal_is_told_short() {
        assert_eq!(
            refusal(
                404,
                r#"{"error": "not_found", "message": "no such label: a long story"}"#
            ),
            "video-desk answered HTTP 404 (not_found)"
        );
        assert_eq!(
            refusal(500, "<html>an error page</html>"),
            "video-desk answered HTTP 500"
        );
        assert_eq!(
            refusal(400, r#"{"error": "a sentence, not a word"}"#),
            "video-desk answered HTTP 400"
        );
    }

    #[test]
    fn a_character_is_sent_before_the_pictures_named_each_picture_once() {
        assert_eq!(sending(&[3, 1], &[2, 3, 4, 2]), [3, 1, 2, 4]);
        assert_eq!(sending(&[], &[5]), [5]);
        assert!(sending(&[], &[]).is_empty());
    }
}
