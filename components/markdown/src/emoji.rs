use emojis::Emoji;
use regex::{Captures, Regex};
use std::borrow::Cow;

pub struct Replacer {
    regex: Regex,
}

impl Replacer {
    /// There is some small setup cost
    pub fn new() -> Self {
        Self { regex: Regex::new(r":([a-z1238+-][a-z0-9_-]*):").unwrap() }
    }

    /// Replaces all occurrences of `:emoji_names:` in the string
    ///
    /// It may return `Cow::Borrowed` if there were no emoji-like
    /// patterns in the string. Call `.to_string()` if you need
    /// `String` or `.as_ref()` to get `&str`.
    pub fn replace_all<'a>(&self, text: &'a str) -> Cow<'a, str> {
        self.regex.replace_all(text, EmojiRegexReplacer)
    }
}

struct EmojiRegexReplacer;
impl regex::Replacer for EmojiRegexReplacer {
    fn replace_append(&mut self, capts: &Captures<'_>, dst: &mut String) {
        let emoji =
            emojis::get_by_shortcode(&capts[1]).map(Emoji::as_str).unwrap_or_else(|| &capts[0]);
        dst.push_str(emoji);
    }
}
