//! Guesses whether a stranger's chat is spam. Everything is decided on this device from what
//! Telegram already tells every app; nobody is reported and no message leaves the device.

use serde_json::Value;

/// What Telegram says about someone who wrote first and is not a contact.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stranger {
    /// Telegram put the chat in the archive by itself.
    pub archived: bool,
    /// Year and month the account was made, or zeros when unknown.
    pub made: (i64, i64),
    /// Two letters from the phone number, or empty.
    pub country: String,
    pub renamed: i64,
}

const WORDS: &[&str] = &[
    "invest", "investment", "investing", "investor", "crypto", "bitcoin", "btc", "usdt", "forex", "trading", "trader",
    "signals", "profit", "profits", "earn", "earnings", "income", "commission", "salary", "part time", "work from home",
    "remote job", "job offer", "hiring", "recruiter", "vacancy", "casino", "betting", "jackpot", "bonus", "loan", "loans",
    "prize", "winner", "you won", "you have won", "claim", "giveaway", "airdrop", "free gift", "limited offer",
    "verify your account", "account will be", "suspended", "gift card", "wallet", "18", "escort", "onlyfans", "nudes",
    "adult", "promo", "subscribers", "followers", "vip",
];

/// 0 for ordinary text, up to 3 for a sales pitch with a link.
pub(crate) fn pitch(text: &str) -> u8 {
    let low = text.to_lowercase();
    let mut plain = String::from(" ");
    for part in low.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()) {
        plain.push_str(part);
        plain.push(' ');
    }
    let words = WORDS.iter().filter(|w| plain.contains(&format!(" {w} "))).count().min(2) as u8;
    let link = ["http://", "https://", "t.me/", "wa.me/", "bit.ly/", "www."].iter().any(|l| low.contains(l));
    words + link as u8
}

/// Looks at the bar Telegram offers above a chat. Only strangers get the one with "report" on it.
pub(crate) fn stranger(bar: &Value) -> Option<Stranger> {
    if !matches!(bar["@type"].as_str(), Some("chatActionBarReportAddBlock" | "chatActionBarReportSpam")) {
        return None;
    }
    let who = &bar["account_info"];
    let n = |k: &str| who[k].as_i64().unwrap_or(0);
    Some(Stranger {
        archived: bar["can_unarchive"] == true,
        made: (n("registration_year"), n("registration_month")),
        country: who["phone_number_country_code"].as_str().unwrap_or_default().to_uppercase(),
        renamed: n("last_name_change_date"),
    })
}

/// One sign alone is not enough: a friend with a new number has a new account too.
pub(crate) fn likely(s: &Stranger, pitch: u8, home: &str, now: i64) -> bool {
    // Months since year 0. Good to a day or two, which is all this needs.
    let month = (now as f64 / 2_629_746.0) as i64 + 1970 * 12;
    let fresh = s.made.0 > 0 && month - (s.made.0 * 12 + (s.made.1 - 1).max(0)) <= 3;
    let abroad = !s.country.is_empty() && !home.is_empty() && !s.country.eq_ignore_ascii_case(home);
    let renamed = s.renamed > 0 && now - s.renamed < 14 * 86_400;
    pitch as usize + [s.archived, fresh, abroad, renamed].iter().filter(|x| **x).count() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_156_800; // 25 December 2026

    #[test]
    fn a_pitch_is_told_from_ordinary_talk() {
        for text in ["Hi, this is Nimal, my new number", "I want to learn the piano", "Invite accepted, see you there", "හරි, හෙට හමුවෙමු"] {
            assert_eq!(pitch(text), 0, "{text}");
        }
        assert_eq!(pitch("Photos are here: https://example.org"), 1);
        assert_eq!(pitch("What salary are you looking for?"), 1);
        assert_eq!(pitch("Earn daily PROFIT, part-time! t.me/x"), 3);
    }

    #[test]
    fn one_sign_is_not_enough() {
        let local = Stranger { made: (2019, 4), country: "LK".into(), ..Default::default() };
        let fresh = Stranger { made: (2026, 11), ..local.clone() };
        let abroad = Stranger { country: "NG".into(), ..local.clone() };
        for s in [&local, &fresh, &abroad] {
            assert!(!likely(s, 0, "LK", NOW), "{s:?}");
        }
        assert!(likely(&local, 2, "LK", NOW));
        assert!(likely(&fresh, 1, "LK", NOW));
        assert!(likely(&Stranger { made: (2026, 11), ..abroad.clone() }, 0, "LK", NOW));
        // Nothing is held against someone when a fact is unknown.
        assert!(!likely(&abroad, 0, "", NOW));
        assert!(!likely(&Stranger::default(), 1, "LK", NOW));
    }
}
