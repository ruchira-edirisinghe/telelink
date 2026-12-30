//! What bots offer: the list behind "/", and the buttons under their messages.

use super::*;

#[uniffi::export]
impl Engine {
    /// The commands of the bots in a chat, once it was opened.
    pub fn commands(&self, chat_id: i64) -> Vec<Command> {
        let s = lock(&self.inner.state);
        let group = s.chats.get(&chat_id).is_some_and(|c| c.kind != Some(ChatKind::Person));
        s.commands.get(&chat_id).into_iter().flatten().map(|(bot, command, description)| {
            let user = s.users.get(bot);
            let tag = user.map(|u| u.username.as_str()).filter(|u| group && !u.is_empty());
            Command {
                // With several bots around, the name says which one is meant.
                text: tag.map_or(format!("/{command}"), |t| format!("/{command}@{t}")),
                command: command.clone(),
                description: description.clone(),
                bot: user.map(|u| u.name.clone()).unwrap_or_default(),
                bot_id: *bot,
            }
        }).collect()
    }

    /// Presses a button under a bot's message.
    pub fn press_button(&self, chat_id: i64, message_id: i64, button: Button) {
        match button.act {
            ButtonAct::Say => self.send_text(chat_id, button.text),
            ButtonAct::Open { url } => self.inner.emit(Change::Web { url }),
            ButtonAct::Call { data } => self.inner.call(json!({
                "@type": "getCallbackQueryAnswer", "chat_id": chat_id, "message_id": message_id,
                "payload": {"@type": "callbackQueryPayloadData", "data": data}
            }), |me, v| {
                let (said, url) = (text(&v["text"]), text(&v["url"]));
                if kind(v) == "error" {
                    // Many bots do their work without ever answering the press itself.
                    if text(&v["message"]) != "BOT_RESPONSE_TIMEOUT" {
                        me.emit(Change::Problem { text: explain(&text(&v["message"])) });
                    }
                    return;
                }
                if !said.is_empty() {
                    me.emit(Change::Problem { text: said });
                }
                if let Some(url) = crate::safe_link(url) {
                    me.emit(Change::Web { url });
                }
            }),
            ButtonAct::Other => self.inner.emit(Change::Problem { text: "This button only works in Telegram's own app so far.".into() }),
        }
    }
}

impl Inner {
    /// Asks for the commands of the bots in a chat.
    pub(super) fn load_commands(&self, chat_id: i64) {
        let request = {
            let mut s = lock(&self.state);
            let Some(c) = s.chats.get(&chat_id) else { return };
            let request = match s.kind(c) {
                ChatKind::Bot => json!({"@type": "getUserFullInfo", "user_id": c.user_id}),
                ChatKind::Group | ChatKind::Channel if c.supergroup != 0 => json!({"@type": "getSupergroupFullInfo", "supergroup_id": c.supergroup}),
                ChatKind::Group => json!({"@type": "getBasicGroupFullInfo", "basic_group_id": -chat_id}),
                _ => return,
            };
            // From now on updates count for this chat, also if there are no commands yet. TDLib answers with what
            // it had last time and sends what is new afterwards.
            s.commands.entry(chat_id).or_default();
            request
        };
        self.call(request, move |me, v| {
            if kind(v) != "error" {
                me.on_commands(chat_id, v);
            }
        });
    }

    fn on_commands(&self, chat_id: i64, info: &Value) {
        let list = |bot: i64, all: &Value| {
            all.as_array().into_iter().flatten().map(|c| (bot, text(&c["command"]), text(&c["description"]))).collect::<Vec<_>>()
        };
        {
            let mut s = lock(&self.state);
            let now = match kind(info) {
                "userFullInfo" => list(s.chats.get(&chat_id).map_or(0, |c| c.user_id), &info["bot_info"]["commands"]),
                _ => info["bot_commands"].as_array().into_iter().flatten().flat_map(|b| list(int(&b["bot_user_id"]), &b["commands"])).collect(),
            };
            if s.commands.get(&chat_id).map_or(now.is_empty(), |old| *old == now) {
                return;
            }
            s.commands.insert(chat_id, now);
        }
        self.emit(Change::Commands { chat_id });
    }

    /// The same facts also arrive by themselves, when a bot joins or changes its commands.
    pub(super) fn on_full_info(&self, v: &Value) {
        let (info, chat) = match kind(v) {
            "updateUserFullInfo" => ("user_full_info", int(&v["user_id"])),
            "updateBasicGroupFullInfo" => ("basic_group_full_info", -int(&v["basic_group_id"])),
            _ => {
                let id = int(&v["supergroup_id"]);
                let s = lock(&self.state);
                let chat = s.chats.iter().find(|(_, c)| c.supergroup == id).map(|(id, _)| *id);
                ("supergroup_full_info", chat.unwrap_or(0))
            }
        };
        if chat != 0 && lock(&self.state).commands.contains_key(&chat) {
            self.on_commands(chat, &v[info]);
        }
    }
}
