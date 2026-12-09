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
        let mut ordered: Vec<_> = links.iter().collect();
        ordered.sort_by_key(|link| link.start);
        Self::ranges(value, width).into_iter().map(|line| {
            let mut cursor = line.start;
            let mut out = String::new();
            for link in &ordered {
                let start = (link.start + shift).max(cursor);
                let end = (link.end + shift).min(line.end);
                if start >= end { continue }
                out.push_str(&Self::escape(&value[cursor..start]));
                let id = Self::id(&link.target);
                let display = Self::escape(&value[start..end]);
                write!(out, r##"<a class="{class}" href="#{id}"
                    data-definition="{id}" tabindex="0">{display}</a>"##).unwrap();
                cursor = end;
            }
            out.push_str(&Self::escape(&value[cursor..line.end]));
            out
        }).collect()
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
