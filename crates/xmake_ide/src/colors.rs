//! The color tags of `cprint("${bright green}done${reset}")`: their
//! completion, and the styles of the text they color, shown by the client.
//!
//! The names and the codes are those of xmake (`core/base/colors.lua`); the
//! `color.*` names are those of its default theme.

use std::borrow::Cow;

use xmake_syntax::{SyntaxToken, TextRange, TextSize};

use crate::{
    AnalyzedFile,
    completion::{CompletionItem, CompletionKind},
    outline::content_range,
};

/// The names of the 8 colors, in the order of their codes (`30 + index`).
const COLORS: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/// The attributes: name, description.
const ATTRIBUTES: &[(&str, &str)] = &[
    ("reset", "Reset every color and attribute."),
    ("clear", "Reset every color and attribute."),
    ("default", "Reset every color and attribute."),
    ("bright", "Bold, bright colors."),
    ("dim", "Dim text."),
    ("underline", "Underlined text."),
    ("blink", "Blinking text."),
    ("reverse", "Swap the foreground and the background."),
    ("hidden", "Hidden text."),
];

/// The colors of the default theme of xmake: `${color.error}`.
const THEME: &[(&str, &str)] = &[
    ("color.success", "green bright"),
    ("color.failure", "red bright"),
    ("color.nothing", "red bright"),
    ("color.error", "red bright"),
    ("color.warning", "yellow bright"),
    ("color.build.progress", "green bright"),
    ("color.build.progress_slow", "yellow"),
    ("color.build.progress_veryslow", "magenta"),
    ("color.build.progress_superslow", "red"),
    ("color.build.target", "magenta bright"),
    ("color.dump.anchor", "yellow"),
    ("color.dump.reference", "yellow"),
    ("color.dump.default", "red"),
    ("color.dump.udata", "yellow"),
    ("color.dump.table", "bright"),
    ("color.dump.string", "magenta bright"),
    ("color.dump.string_quote", "magenta"),
    ("color.dump.keyword", "blue"),
    ("color.dump.number", "green bright"),
    ("color.dump.function", "cyan"),
    ("color.menu.main.task.name", "magenta"),
    ("color.menu.option.name", "green"),
    ("color.menu.usage", "cyan"),
    ("color.interactive.prompt", "green"),
    ("color.interactive.prompt2", "green"),
];

/// The texts of the default theme: `${text.error}`, an emoji.
const TEXTS: &[(&str, &str)] = &[
    ("text.success", "ok"),
    ("text.failure", "failed"),
    ("text.nothing", "no"),
    ("text.error", "error"),
    ("text.warning", "warning"),
];

/// A color of the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermColor {
    /// One of the 8 colors: `0` black .. `7` white; `8..16` their bright
    /// variants.
    Ansi(u8),
    /// `${255;0;0}`, and `${#196}` converted.
    Rgb(u8, u8, u8),
}

/// The style of colored text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorStyle {
    pub foreground: Option<TermColor>,
    pub background: Option<TermColor>,
    pub bold: bool,
    pub dim: bool,
    pub underline: bool,
}

/// Text colored by the tags before it, up to the next tag or the end of
/// the string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorSpan {
    pub range: TextRange,
    pub style: ColorStyle,
}

/// The state of the terminal after the tags read so far.
#[derive(Clone, Copy, Default)]
struct State {
    foreground: Option<TermColor>,
    background: Option<TermColor>,
    bright: bool,
    dim: bool,
    underline: bool,
    reverse: bool,
    hidden: bool,
}

impl State {
    /// Applies one word of a tag.
    fn apply(&mut self, word: &str) {
        if let Some(&(_, value)) = THEME.iter().find(|(name, _)| *name == word) {
            value.split_whitespace().for_each(|w| self.apply(w));
            return;
        }
        if let Some(index) = COLORS.iter().position(|&c| c == word) {
            self.foreground = Some(TermColor::Ansi(index as u8));
            return;
        }
        if let Some(index) =
            word.strip_prefix("on").and_then(|c| COLORS.iter().position(|&n| n == c))
        {
            self.background = Some(TermColor::Ansi(index as u8));
            return;
        }
        match word {
            "reset" | "clear" | "default" => *self = State::default(),
            "bright" => self.bright = true,
            "dim" => self.dim = true,
            "underline" => self.underline = true,
            "reverse" => self.reverse = true,
            "hidden" => self.hidden = true,
            _ => {
                // `${on;255;0;0}`, `${255;0;0}`, `${on#196}`, `${#196}`.
                let (background, code) =
                    word.strip_prefix("on").map_or((false, word), |rest| (true, rest));
                let color = if code.contains(';') {
                    rgb(code.trim_start_matches(';'))
                } else {
                    code.strip_prefix('#').and_then(|n| n.parse().ok()).map(indexed)
                };
                match (color, background) {
                    (Some(color), true) => self.background = Some(color),
                    (Some(color), false) => self.foreground = Some(color),
                    // An emoji, `$text`, or unknown: printed as text.
                    (None, _) => {}
                }
            }
        }
    }

    fn style(&self) -> ColorStyle {
        // Bright colors, as the terminals show `1;31`.
        let brighten = |c: TermColor| match c {
            TermColor::Ansi(i) if self.bright && i < 8 => TermColor::Ansi(i + 8),
            c => c,
        };
        let (mut foreground, mut background) = (self.foreground.map(brighten), self.background);
        if self.reverse {
            // Without colors, reverse is the default colors swapped: not
            // known here.
            (foreground, background) = (background, foreground);
        }
        if self.hidden {
            foreground = None;
        }
        ColorStyle {
            foreground,
            background,
            bold: self.bright,
            dim: self.dim,
            underline: self.underline,
        }
    }
}

/// `255;0;0`.
fn rgb(code: &str) -> Option<TermColor> {
    let mut parts = code.split(';').map(|p| p.parse::<u8>().ok());
    let (r, g, b) = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(TermColor::Rgb(r, g, b))
}

/// A color of the 256 of xterm.
fn indexed(index: u8) -> TermColor {
    match index {
        0..16 => TermColor::Ansi(index),
        16..232 => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            let i = index - 16;
            TermColor::Rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (index - 232) * 10;
            TermColor::Rgb(v, v, v)
        }
    }
}

/// The tags `${...}` of `text`: the range of each, its words, relative to
/// `text`. A tag ends at the first `}`, as in xmake.
fn tags(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let open = at + text[at..].find("${")?;
        let close = open + 2 + text[open + 2..].find('}')?;
        at = close + 1;
        Some((open, close + 1, &text[open + 2..close]))
    })
}

/// The colored text of the strings of `file`.
pub fn color_spans(file: &AnalyzedFile) -> Vec<ColorSpan> {
    let mut out = Vec::new();
    for token in file.root().descendant_tokens().filter(|t| t.kind().is_string()) {
        let content = content_range(token);
        let text = &file.text[content];
        if !text.contains("${") {
            continue;
        }
        let mut state = State::default();
        let mut tags = tags(text).peekable();
        while let Some((_, end, words)) = tags.next() {
            words.split_whitespace().for_each(|w| state.apply(w));
            let next = tags.peek().map_or(text.len(), |&(start, _, _)| start);
            let style = state.style();
            if next > end && style != ColorStyle::default() {
                let start = content.start() + TextSize::new(end as u32);
                let len = TextSize::new((next - end) as u32);
                out.push(ColorSpan { range: TextRange::at(start, len), style });
            }
        }
    }
    out
}

/// `"${bright gr|"`: the names of the colors.
pub(crate) fn completions<'a>(
    file: &'a AnalyzedFile,
    token: SyntaxToken<'a>,
    offset: TextSize,
) -> Option<Vec<CompletionItem<'a>>> {
    let content = content_range(token);
    let before = &file.text[TextRange::new(content.start(), offset)];
    let open = before.rfind("${").filter(|&o| !before[o..].contains('}'))?;
    let words = &before[open + 2..];
    let typed = &words[words.rfind(char::is_whitespace).map_or(0, |i| i + 1)..];
    let start = offset - TextSize::new(typed.len() as u32);
    // The rest of the word under the cursor is replaced too.
    let after = &file.text[TextRange::new(offset, content.end().max(offset))];
    let rest = after.find(|c: char| c.is_whitespace() || c == '}').unwrap_or(after.len());
    let replace = TextRange::new(start, offset + TextSize::new(rest as u32));

    let item = |label: Cow<'a, str>, detail: Cow<'a, str>, doc: Option<&'a str>| CompletionItem {
        label,
        kind: CompletionKind::Value,
        detail: Some(detail),
        documentation: doc.map(Cow::Borrowed),
        snippet: None,
        replace,
        group: 1,
    };
    let mut items = Vec::new();
    for (index, &color) in COLORS.iter().enumerate() {
        let code = 30 + index;
        items.push(item(Cow::Borrowed(color), Cow::Owned(format!("foreground ({code})")), None));
        let on = Cow::Owned(format!("on{color}"));
        items.push(item(on, Cow::Owned(format!("background ({})", code + 10)), None));
    }
    for &(name, doc) in ATTRIBUTES {
        items.push(item(Cow::Borrowed(name), Cow::Borrowed("attribute"), Some(doc)));
    }
    for &(name, value) in THEME {
        items.push(item(Cow::Borrowed(name), Cow::Owned(format!("theme: {value}")), None));
    }
    for &(name, value) in TEXTS {
        items.push(item(Cow::Borrowed(name), Cow::Owned(format!("theme text: {value}")), None));
    }
    items.retain(|i| i.label.starts_with(typed));
    Some(items)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn spans(text: &str) -> Vec<(&str, ColorStyle)> {
        let file =
            AnalyzedFile::new(Arc::from(text), "xmake.lua", xmake_syntax::Dialect::XMAKE_DEFAULT);
        let spans = color_spans(&file);
        let text = text.to_owned().leak();
        spans.into_iter().map(|s| (&text[s.range], s.style)).collect()
    }

    #[test]
    fn styles_until_reset() {
        let found =
            spans(r#"cprint("${bright green}done ${onred}x${reset} plain ${color.error}e")"#);
        let green = ColorStyle {
            foreground: Some(TermColor::Ansi(10)),
            bold: true,
            ..ColorStyle::default()
        };
        let on_red = ColorStyle { background: Some(TermColor::Ansi(1)), ..green };
        let error = ColorStyle {
            foreground: Some(TermColor::Ansi(9)),
            bold: true,
            ..ColorStyle::default()
        };
        assert_eq!(found, [("done ", green), ("x", on_red), ("e", error)]);
    }

    #[test]
    fn true_and_indexed_colors() {
        let found = spans(r#"print("${255;0;0 on#21}a${beer}b")"#);
        let style = ColorStyle {
            foreground: Some(TermColor::Rgb(255, 0, 0)),
            background: Some(TermColor::Rgb(0, 0, 255)),
            ..ColorStyle::default()
        };
        // An emoji does not change the colors.
        assert_eq!(found, [("a", style), ("b", style)]);
    }

    #[test]
    fn completes_the_word_of_a_tag() {
        let text = r#"cprint("${bright gr}x")"#;
        let file =
            AnalyzedFile::new(Arc::from(text), "xmake.lua", xmake_syntax::Dialect::XMAKE_DEFAULT);
        let offset = TextSize::new(text.find("gr}").unwrap() as u32 + 2);
        let token = file.root().token_at_offset(offset).left_biased().unwrap();
        let items = completions(&file, token, offset).unwrap();
        let labels: Vec<&str> = items.iter().map(|i| &*i.label).collect();
        assert_eq!(labels, ["green"]);
        assert_eq!(&text[items[0].replace], "gr");
        // Closed: not a tag any more.
        let offset = TextSize::new(text.find("}x").unwrap() as u32 + 1);
        assert!(completions(&file, token, offset).is_none());
    }
}
