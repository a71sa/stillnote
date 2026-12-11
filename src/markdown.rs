use crate::direction::Direction;
use crate::store::Entry;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::fmt::Write;

fn rtf_header(colors: [u32; 3]) -> String {
    let mut output =
        String::from(r"{\rtf1\ansi\uc1{\fonttbl{\f0 Segoe UI;}{\f1 Consolas;}}{\colortbl;");
    for color in colors {
        let _ = write!(
            output,
            "\\red{}\\green{}\\blue{};",
            color & 255,
            (color >> 8) & 255,
            (color >> 16) & 255
        );
    }
    output.push_str(r"}\f0\fs24\cf1 ");
    output
}

pub fn note_preview(entry: &Entry, empty: &str, colors: [u32; 3]) -> String {
    if entry.private.is_some() {
        return plain_preview("This note is locked.", entry.direction, colors);
    }
    if entry.body.is_empty() {
        return preview(empty, entry.direction, colors);
    }
    let markdown = entry.source.as_ref().is_none_or(|source| {
        source
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
            })
    });
    if markdown {
        preview(&entry.body, entry.direction, colors)
    } else {
        plain_preview(&entry.body, entry.direction, colors)
    }
}

fn plain_preview(text: &str, direction: Direction, colors: [u32; 3]) -> String {
    let mut output = rtf_header(colors);
    let mut resolved = Direction::LeftToRight;
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            output.push_str(r"\par ");
        }
        resolved = direction.for_text(line).unwrap_or(resolved);
        output.push_str(if resolved == Direction::RightToLeft {
            r"\rtlpar\qr "
        } else {
            r"\ltrpar\ql "
        });
        escape(&mut output, line);
    }
    output.push('}');
    output
}

pub fn preview(markdown: &str, direction: Direction, colors: [u32; 3]) -> String {
    let mut output = rtf_header(colors);
    let mut lists = Vec::<Option<u64>>::new();
    let mut quote_depth = 0;
    let mut paragraph = Some(output.len());
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_GFM;
    for event in Parser::new_ext(markdown, options) {
        if matches!(
            &event,
            Event::Start(
                Tag::Paragraph
                    | Tag::Heading { .. }
                    | Tag::CodeBlock(_)
                    | Tag::Item
                    | Tag::TableHead
                    | Tag::TableRow
            )
        ) {
            paragraph.get_or_insert(output.len());
        }
        if let Event::Text(text) | Event::Code(text) = &event
            && let Some(offset) = paragraph
            && let Some(resolved) = direction.for_text(text)
        {
            output.insert_str(
                offset,
                if resolved == Direction::RightToLeft {
                    r"\rtlpar\qr "
                } else {
                    r"\ltrpar\ql "
                },
            );
            paragraph = None;
        }
        let ends_paragraph = matches!(
            &event,
            Event::End(
                TagEnd::Paragraph
                    | TagEnd::Heading(_)
                    | TagEnd::CodeBlock
                    | TagEnd::Item
                    | TagEnd::TableRow
                    | TagEnd::TableHead
            ) | Event::Rule
        );
        match event {
            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => {
                if lists.is_empty() {
                    output.push_str(r"\par\par ");
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let size = match level {
                    HeadingLevel::H1 => 44,
                    HeadingLevel::H2 => 36,
                    HeadingLevel::H3 => 30,
                    _ => 26,
                };
                let _ = write!(output, "{{\\b\\cf2\\fs{size} ");
            }
            Event::End(TagEnd::Heading(_)) => output.push_str(r"}\par\par "),
            Event::Start(Tag::Strong) => output.push_str(r"{\b "),
            Event::Start(Tag::Emphasis) => output.push_str(r"{\i "),
            Event::Start(Tag::Strikethrough) => output.push_str(r"{\strike "),
            Event::Start(Tag::Link { .. }) => output.push_str(r"{\ul\cf2 "),
            Event::Start(Tag::Image { .. }) => output.push_str(r"{\i\cf3 [Image: "),
            Event::Start(Tag::CodeBlock(_)) => output.push_str(r"{\f1\fs21\cf2 "),
            Event::Start(Tag::BlockQuote(_)) => {
                quote_depth += 1;
                let _ = write!(output, "{{\\cf3\\li{} ", quote_depth * 300);
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                output.push('}');
                quote_depth -= 1;
            }
            Event::End(
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
            ) => output.push('}'),
            Event::End(TagEnd::Image) => output.push_str("]}"),
            Event::End(TagEnd::CodeBlock) => output.push_str(r"}\par "),
            Event::Start(Tag::List(number)) => {
                if !lists.is_empty() {
                    output.push_str(r"\par ");
                }
                lists.push(number);
            }
            Event::Start(Tag::Item) => {
                for _ in 1..lists.len() {
                    output.push_str(r"\tab ");
                }
                if let Some(Some(number)) = lists.last_mut() {
                    let _ = write!(output, "{number}.  ");
                    *number = number.saturating_add(1);
                } else {
                    output.push_str(r"\bullet  ");
                }
            }
            Event::End(TagEnd::Item | TagEnd::TableRow | TagEnd::TableHead) => {
                output.push_str(r"\par ")
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                if lists.is_empty() {
                    output.push_str(r"\par ");
                }
            }
            Event::End(TagEnd::TableCell) => output.push_str(r"\tab "),
            Event::End(TagEnd::Table) => output.push_str(r"\par "),
            Event::Text(text) => escape(&mut output, &text),
            Event::Code(text) => {
                output.push_str(r"{\f1\fs22\cf2 ");
                escape(&mut output, &text);
                output.push('}');
            }
            Event::Html(text) | Event::InlineHtml(text) => escape(&mut output, &text),
            Event::SoftBreak | Event::HardBreak => output.push_str(r"\line "),
            Event::Rule => output.push_str(r"{\cf3\emdash\emdash\emdash}\par\par "),
            Event::TaskListMarker(done) => {
                output.push_str(if done { r"\u9745? " } else { r"\u9744? " })
            }
            _ => {}
        }
        if ends_paragraph {
            paragraph = Some(output.len());
        }
    }
    output.push('}');
    output
}

fn escape(output: &mut String, text: &str) {
    for unit in text.encode_utf16() {
        match unit {
            0x5c | 0x7b | 0x7d => {
                output.push('\\');
                output.push(char::from_u32(unit as u32).unwrap());
            }
            0x0a => output.push_str(r"\line "),
            0x09 => output.push_str(r"\tab "),
            0x20..=0x7e => output.push(char::from_u32(unit as u32).unwrap()),
            _ => {
                let _ = write!(output, "\\u{}?", unit as i16);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_formats_markdown_and_escapes_rtf_text() {
        let rtf = preview(
            "# سلام\n\n**Bold** and x{y} 🌱\n\n- [x] Done",
            Direction::Auto,
            [0xffffff, 0xccffbb, 0xaaaaaa],
        );
        assert!(rtf.contains(r"\rtlpar\qr {\b\cf2\fs44 "));
        assert!(rtf.contains(r"\ltrpar\ql {\b Bold}"));
        assert!(rtf.contains(r"\fs44 \u1587?"));
        assert!(rtf.contains(r"{\b Bold}"));
        assert!(rtf.contains(r"x\{y\}"));
        assert!(rtf.contains(r"\u-10180?\u-8399?"));
        assert!(rtf.contains(r"\u9745? Done"));
    }

    #[test]
    fn plain_preview_preserves_line_breaks_and_literal_markdown() {
        let rendered = plain_preview("one\n\n**two**\n  three\n", Direction::Auto, [0; 3]);
        assert!(
            rendered.contains(
                r"one\par \ltrpar\ql \par \ltrpar\ql **two**\par \ltrpar\ql   three\par "
            )
        );
        assert!(preview("one\ntwo", Direction::Auto, [0; 3]).contains(r"one\line two"));
    }
}
