//! The assistant that runs in the app itself: it asks the model over the internet with the user's own key and
//! uses the same tools, under the same rules, as an assistant that connects from outside.

use crate::pages::model;
use crate::phone::Wire;
use crate::service::Service;
use crate::tools;
use anthropic::types::beta::messages::{BetaContentBlock, BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTool, BetaToolInputSchema, MessageCreateParams};
use anthropic::transport::{Body, TransportError, client_fn, http, sleep_fn};
use anthropic::{ApiErrorKind, CallError, Client};
use std::sync::Arc;

/// The tools a phone has a use for. Files and other sessions are for computers.
const TOOLS: [&str; 9] = ["get_rules", "list_chats", "search_chats", "read_messages", "message_readers", "send_message", "edit_message", "send_sticker", "list_topics"];
/// How often it may look something up before it has to come to an end.
const STEPS: usize = 12;
const FALLBACK: &str = "server-side-fallback-2026-07-01";

fn client(key: &str, wire: Arc<dyn Wire>) -> Result<Client, String> {
    let send = client_fn(move |request: http::Request<Body>, _| async move {
        let (head, body) = request.into_parts();
        let headers = head.headers.iter().filter_map(|(n, v)| Some((n.as_str().to_owned(), v.to_str().ok()?.to_owned()))).collect();
        let body = body.try_into_bytes().map_err(|_| TransportError::other("only whole requests are sent"))?;
        // It has a thread of its own, so waiting here holds up nobody.
        let r = wire.post(head.uri.to_string(), headers, body.to_vec()).ok_or_else(|| TransportError::connect("no connection"))?;
        let mut answer = http::Response::builder().status(r.status);
        for (n, v) in &r.headers {
            // The phone has unpacked the body already.
            if !["content-encoding", "content-length", "transfer-encoding"].contains(&n.to_lowercase().as_str()) {
                answer = answer.header(n, v);
            }
        }
        answer.body(r.body).map_err(TransportError::other)
    });
    Client::builder()
        .api_key(key)
        .http_client(send)
        .async_sleep(sleep_fn(|time| async move { std::thread::sleep(time) }))
        // The phone watches the time itself.
        .timeout(None)
        .build()
        .map_err(|e| e.to_string())
}

/// What went wrong, for somebody who has never heard of an API.
fn plain(e: &CallError) -> String {
    match e {
        CallError::Api(a) => match a.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => "The key was not accepted. Check it in Settings, AI assistants.".into(),
            ApiErrorKind::PaymentRequired => "There is no credit left on your account with Anthropic.".into(),
            ApiErrorKind::RateLimit => "Your account with Anthropic reached its limit. Try again later.".into(),
            ApiErrorKind::Overloaded | ApiErrorKind::ServiceUnavailable => "Claude is busy right now. Try again in a moment.".into(),
            ApiErrorKind::NotFound => "This model is not there for your account. Choose another one in Settings, AI assistants.".into(),
            _ => "Claude could not answer. Try again in a moment.".into(),
        },
        CallError::Connection(_) | CallError::Timeout(_) => "Claude could not be reached. Is the phone online?".into(),
        _ => "Claude's answer could not be read.".into(),
    }
}

/// Lets the model work on one piece of news until it has nothing more to do. What it says at the end is for the user.
pub(crate) fn work(service: &Service, session: &str, key: &str, chosen: &str, wire: Arc<dyn Wire>, news: &str) -> Result<String, String> {
    let model = model(chosen);
    let client = client(key, wire)?;
    let system = format!(
        "{}\n\nYou run on the user's phone. Write in a chat only what the user would write there, in its language and tone, as short as they would. If news need no answer, a thank you for example, send nothing. When you are done, say in one short sentence to the user what you did, or why you did nothing.",
        service.instructions()
    );
    let mut ask = MessageCreateParams::new(model, [BetaMessageParam::user(news)], 16_000).system(system).output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium));
    if !model.contains("haiku") {
        ask = ask.add_beta(FALLBACK).fallbacks(BetaFallbacksParam::Default);
    }
    for t in tools::list() {
        let name = t["name"].as_str().unwrap_or_default();
        if name.strip_prefix("telegram_").is_some_and(|n| TOOLS.contains(&n)) {
            let schema = BetaToolInputSchema::try_from(t["inputSchema"].clone()).map_err(|e| e.to_string())?;
            ask = ask.add_tool(BetaTool::new(name, schema).description(t["description"].as_str().unwrap_or_default().to_owned()));
        }
    }
    for _ in 0..STEPS {
        let mut said = futures_executor::block_on(async { client.beta().messages().create(&ask).await }).map_err(|e| plain(&e))?;
        // What stands before a change of models came from the one that gave up.
        if let Some(at) = said.content.iter().rposition(|b| b.kind() == "fallback") {
            let mut i = 0;
            said.content.retain(|b| {
                i += 1;
                i > at || !matches!(b, BetaContentBlock::Thinking(_) | BetaContentBlock::RedactedThinking(_) | BetaContentBlock::ToolUse(_))
            });
        }
        said.content.retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));
        match &said.stop_reason {
            Some(BetaStopReason::ToolUse) => {
                let done: Vec<_> = said
                    .tool_uses()
                    .map(|c| {
                        let short = c.name.strip_prefix("telegram_").unwrap_or_default();
                        if !TOOLS.contains(&short) {
                            return c.error_result("There is no such tool.");
                        }
                        let r = service.call(session, &c.name, &serde_json::to_value(&c.input).unwrap_or_default());
                        if r.bad { c.error_result(r.text) } else { c.result(r.text) }
                    })
                    .collect();
                ask = ask.add_message(said).add_message(BetaMessageParam::user(done));
            }
            Some(BetaStopReason::EndTurn) => return Ok(said.text()),
            Some(BetaStopReason::Refusal) => return Err("Claude declined to answer this.".into()),
            _ => return Err("Claude stopped before it was done.".into()),
        }
    }
    Err("It took too many steps, so it was stopped.".into())
}
