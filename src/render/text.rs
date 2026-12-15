use std::fmt::Write;
use std::ops::Range;

use crate::graph::TypeLink;

pub struct Text;

impl Text {
    pub fn escape(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        for c in value.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&apos;"),
                '\t' | '\n' | '\r' => out.push(c),
                c if c >= ' ' && c != '\u{fffe}' && c != '\u{ffff}' => out.push(c),
                _ => {}
            }
        }
        out
    }

    pub fn id(value: &str) -> String {
        let mut out = String::from("def-");
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || byte == b'-' {
                out.push(char::from(byte));
            } else {
                write!(out, "_{byte:02x}").unwrap();
            }
        }
        out
    }

    pub fn lines(value: &str, width: usize, links: &[TypeLink], shift: usize, class: &str) -> Vec<String> {
        let mut ordered: Vec<_> = links.iter().enumerate().collect();
        ordered.sort_by_key(|(_, link)| link.start);
        Self::ranges(value, width).into_iter().map(|line| {
            Self::format_line(value, line, &ordered, shift, None, class)
        }).collect()
    }

    pub fn code_lines(value: &str, width: usize, links: &[TypeLink], classes: &[&str]) -> (Vec<String>, Vec<usize>) {
        let mut ordered: Vec<_> = links.iter().enumerate().collect();
        ordered.sort_by_key(|(_, link)| link.start);
        let chunks = Self::code_ranges(value, width);
        let mut line_indices = vec![0; links.len()];
        let lines = chunks.into_iter().enumerate().map(|(line_idx, (range, prefix))| {
            for &(orig_idx, link) in &ordered {
                if link.start >= range.start && link.start < range.end {
                    line_indices[orig_idx] = line_idx;
                }
            }
            let body = Self::format_line(value, range, &ordered, 0, Some(classes), "callee-link");
            format!("{prefix}{body}")
        }).collect();
        (lines, line_indices)
    }

    fn format_line(
        value: &str, line: Range<usize>, ordered: &[(usize, &TypeLink)], shift: usize,
        classes: Option<&[&str]>, default_class: &str,
    ) -> String {
        let mut cursor = line.start;
        let mut out = String::new();
        for &(orig_idx, link) in ordered {
            let start = (link.start + shift).max(cursor);
            let end = (link.end + shift).min(line.end);
            if start >= end { continue }
            out.push_str(&Self::escape(&value[cursor..start]));
            let id = Self::id(&link.target);
            let class = classes.map_or(default_class, |list| list[orig_idx]);
            let display = Self::escape(&value[start..end]);
            write!(out, r##"<a class="{class}" href="#{id}"
                data-definition="{id}" tabindex="0">{display}</a>"##).unwrap();
            cursor = end;
        }
        out.push_str(&Self::escape(&value[cursor..line.end]));
        out
    }

    fn code_ranges(value: &str, width: usize) -> Vec<(Range<usize>, String)> {
        let mut chunks = Vec::new();
        let mut line_start = 0;
        for raw_line in value.split('\n') {
            let line_end = line_start + raw_line.len();
            if raw_line.is_empty() {
                chunks.push((line_start..line_start, String::new()));
                line_start = line_end + 1;
                continue;
            }
            let lead = raw_line.len() - raw_line.trim_start().len();
            let indent = " ".repeat((lead + 2).min(width.saturating_sub(24)));
            let mut pos = line_start;
            let mut first = true;
            while pos < line_end {
                let prefix = if first { String::new() } else { indent.clone() };
                let budget = width.saturating_sub(prefix.len()).max(20);
                let rest = &value[pos..line_end];
                let mut end = rest.len();
                let mut delimiter = 0;
                let mut cells = 0;
                for (offset, ch) in rest.char_indices() {
                    cells += if ch.is_ascii() { 1 } else { 2 };
                    if cells > budget {
                        end = if delimiter == 0 { offset.max(ch.len_utf8()) } else { delimiter };
                        break;
                    }
                    let past_lead = !first || offset >= lead;
                    if past_lead && (ch.is_whitespace() || matches!(ch, ',' | '.' | '(')) {
                        delimiter = offset + ch.len_utf8();
                    }
                }
                let chunk_end = pos + rest[..end].trim_end().len();
                chunks.push((pos..chunk_end.max(pos), prefix));
                pos += end;
                pos += value[pos..line_end].len() - value[pos..line_end].trim_start().len();
                first = false;
            }
            line_start = line_end + 1;
        }
        chunks
    }

    fn ranges(value: &str, width: usize) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        while start < value.len() {
            let rest = &value[start..];
            start += rest.len() - rest.trim_start().len();
            let rest = &value[start..];
            if rest.is_empty() { break }
            let mut end = rest.len();
            let mut delimiter = 0;
            let mut cells = 0;
            for (offset, c) in rest.char_indices() {
                if c == '\n' {
                    end = offset;
                    break;
                }
                cells += if c.is_ascii() { 1 } else { 2 };
                if cells > width {
                    end = if delimiter == 0 { offset } else { delimiter };
                    break;
                }
                if c.is_whitespace() || c == ',' { delimiter = offset + c.len_utf8() }
            }
            lines.push(start..start + rest[..end].trim_end().len());
            start += end;
        }
        lines
    }
}
