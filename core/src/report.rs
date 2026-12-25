//! Reporting a chat or messages to Telegram's moderators. Telegram asks its own questions, one after the other:
//! every answer goes back with the option that was chosen.

use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReportOption {
    /// Goes back to Telegram as it is.
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ReportStep {
    Choose { title: String, options: Vec<ReportOption> },
    Write { option: String, optional: bool },
    /// Telegram wants to know which messages it is about.
    Messages,
    Done,
    Failed { text: String },
}

/// The request for TDLib. The first one has neither an option nor a text.
#[uniffi::export]
pub fn report_request(chat_id: i64, message_ids: Vec<i64>, option: String, text: String) -> String {
    let text: String = text.trim().chars().take(1024).collect();
    json!({"@type": "reportChat", "chat_id": chat_id, "option_id": option, "message_ids": message_ids, "text": text}).to_string()
}

#[uniffi::export]
pub fn report_step(answer: String) -> ReportStep {
    let v: Value = serde_json::from_str(&answer).unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match v["@type"].as_str().unwrap_or_default() {
        "reportChatResultOk" => ReportStep::Done,
        "reportChatResultMessagesRequired" => ReportStep::Messages,
        "reportChatResultTextRequired" => ReportStep::Write { option: text(&v["option_id"]), optional: v["is_optional"] == true },
        "reportChatResultOptionRequired" => ReportStep::Choose {
            title: text(&v["title"]),
            options: v["options"].as_array().into_iter().flatten().map(|o| ReportOption { id: text(&o["id"]), text: text(&o["text"]) }).collect(),
        },
        _ => {
            let why = v["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("no answer");
            ReportStep::Failed { text: format!("Telegram did not take this report ({why}). You can write to abuse@telegram.org instead.") }
        }
    }
}

/// What the sample chats answer: one question, a text for "Something else", and thanks.
pub fn sample(request: &Value) -> Value {
    match (request["option_id"].as_str().unwrap_or_default(), request["text"].as_str().unwrap_or_default()) {
        ("", _) => {
            let options = [("c3BhbQ==", "Spam"), ("c2NhbQ==", "Scam or fraud"), ("dmlvbGVuY2U=", "Violence"), ("Y2hpbGQ=", "Child abuse"), ("aWxsZWdhbA==", "Illegal goods"), ("b3RoZXI=", "Something else")]
                .map(|(id, text)| json!({"@type": "reportOption", "id": id, "text": text}));
            json!({"@type": "reportChatResultOptionRequired", "title": "What is wrong?", "options": options})
        }
        ("b3RoZXI=", "") => json!({"@type": "reportChatResultTextRequired", "option_id": "b3RoZXI=", "is_optional": false}),
        _ => json!({"@type": "reportChatResultOk"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(option: &str, text: &str) -> ReportStep {
        let request = serde_json::from_str(&report_request(5, vec![7], option.into(), text.into())).unwrap();
        report_step(sample(&request).to_string())
    }

    #[test]
    fn asks_until_it_is_done() {
        let ReportStep::Choose { options, .. } = next("", "") else { panic!("no question") };
        assert_eq!(next(&options[0].id, ""), ReportStep::Done);
        let ReportStep::Write { option, optional: false } = next(&options[5].id, "  ") else { panic!("no text wanted") };
        assert_eq!(next(&option, "It is not me"), ReportStep::Done);
    }

    #[test]
    fn says_why_it_failed() {
        assert!(matches!(report_step(r#"{"@type":"error","message":"CHAT_INVALID"}"#.into()), ReportStep::Failed { text } if text.contains("CHAT_INVALID")));
        assert!(matches!(report_step("nonsense".into()), ReportStep::Failed { .. }));
        assert_eq!(report_step(r#"{"@type":"reportChatResultMessagesRequired"}"#.into()), ReportStep::Messages);
    }
}
