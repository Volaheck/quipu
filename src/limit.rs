//! What a provider says when a usage limit is spent: which limit it is,
//! when it starts anew and where a person can lift it sooner
//! (docs/DESIGN.md §9.5).

/// The one address a provider's answer may put behind a button on the page.
/// The text comes from outside, so any other address in it stays text.
const LINK_START: &str = "https://opencode.ai/";
/// A longer wait than this is not believed: the longest limit is a month.
const LONGEST: u64 = 32 * 86_400;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Limit {
    /// `5-hour`, `daily`, `weekly`, `monthly`, or empty when not said.
    pub window: String,
    /// Unix seconds; 0 when the answer does not say.
    pub resets_at: u64,
    /// Where the provider lets a person go on before that; may be empty.
    pub link: String,
}

/// Reads the answer of a provider that refused a request for its limit.
pub fn read(text: &str, now: u64) -> Limit {
    let lower = text.to_ascii_lowercase();
    let window = [
        ("weekly", "weekly"),
        ("monthly", "monthly"),
        ("daily", "daily"),
        ("5-hour", "5-hour"),
        ("5 hour", "5-hour"),
    ]
    .iter()
    .find(|(word, _)| lower.contains(word))
    .map_or("", |(_, name)| name);
    let resets_at = ["resets in ", "reset in ", "try again in "]
        .iter()
        .find_map(|lead| {
            let at = lower.find(lead)? + lead.len();
            duration(&lower[at..])
        })
        .filter(|&secs| secs <= LONGEST)
        .map_or(0, |secs| now + secs);
    Limit {
        window: window.to_string(),
        resets_at,
        link: link(text),
    }
}

/// How long a limit of this name lasts, in seconds; 0 when not known.
pub fn length(window: &str) -> u64 {
    match window {
        "5-hour" => 5 * 3600,
        "daily" => 86_400,
        "weekly" => 7 * 86_400,
        "monthly" => 30 * 86_400,
        _ => 0,
    }
}

/// The time a text starts with: `1d 9h`, `3 hours 5 minutes`, `45min`.
fn duration(text: &str) -> Option<u64> {
    let mut rest = text;
    let mut total: Option<u64> = None;
    loop {
        rest = rest.trim_start_matches([' ', ',']);
        rest = rest.strip_prefix("and ").unwrap_or(rest);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(count) = rest[..digits].parse::<u64>() else {
            return total;
        };
        let tail = rest[digits..].trim_start_matches(' ');
        let letters = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
        let unit = match &tail[..letters] {
            "d" | "day" | "days" => 86_400,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            _ => return total,
        };
        total = Some(
            total
                .unwrap_or(0)
                .saturating_add(count.saturating_mul(unit)),
        );
        rest = &tail[letters..];
    }
}

fn link(text: &str) -> String {
    let Some(at) = text.find(LINK_START) else {
        return String::new();
    };
    let plain = |c: &char| c.is_ascii_alphanumeric() || "/:._-?=&%".contains(*c);
    let link: String = text[at..].chars().take_while(plain).collect();
    link.trim_end_matches(['.', ':']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GO: &str = r#"HTTP 429: {"type":"error","error":{"type":"GoUsageLimitError","message":"OpenCode Go usage limit reached (weekly, resets in 1d 9h). To keep going now, turn on Use balance at https://opencode.ai/console/org_EXAMPLE/go?use_balance=1 (it switches back to your Go allowance when the limit resets)"}}"#;

    #[test]
    fn a_weekly_limit_says_when_it_resets_and_where_to_lift_it() {
        assert_eq!(
            read(GO, 1000),
            Limit {
                window: "weekly".into(),
                resets_at: 1000 + 33 * 3600,
                link: "https://opencode.ai/console/org_EXAMPLE/go?use_balance=1".into(),
            }
        );
    }

    #[test]
    fn times_are_read_in_the_ways_they_are_written() {
        let secs = |text: &str| read(text, 0).resets_at;
        assert_eq!(secs("5-hour limit, resets in 45min"), 45 * 60);
        assert_eq!(secs("Try again in 3 hours, 5 minutes."), 3 * 3600 + 300);
        assert_eq!(secs("try again in 2 days and 1 hour"), 49 * 3600);
        assert_eq!(secs("resets in 20s"), 20);
    }

    #[test]
    fn what_is_not_said_or_not_believable_is_left_out() {
        assert_eq!(read("HTTP 429: too many requests", 5), Limit::default());
        for text in [
            "Try again at 5pm",
            "resets in a while",
            "resets in 400 days",
            "resets in 99999999999999999999999 days",
            "resets in 18446744073709551615 days",
            "resets in 5 é",
            "resets in ",
        ] {
            assert_eq!(read(text, 5).resets_at, 0, "{text}");
        }
    }

    #[test]
    fn only_the_providers_own_address_becomes_a_link() {
        let of = |text: &str| read(text, 0).link;
        assert_eq!(of("go to https://evil.example/https"), "");
        assert_eq!(of("go to https://opencode.ai.evil.example/x"), "");
        assert_eq!(of("go to http://opencode.ai/x"), "");
        assert_eq!(
            of("at https://opencode.ai/go\"><script>"),
            "https://opencode.ai/go"
        );
        assert_eq!(of("see https://opencode.ai/go."), "https://opencode.ai/go");
    }
}
