use std::collections::HashMap;
use std::fmt::Write;

use crate::graph::{Kind, Method, Node};
use super::Text;

pub struct Card<'a> {
    pub x: i32,
    pub y: i32,
    pub col: usize,
    pub height: i32,
    width: i32,
    pub api: bool,
    pub complexity: usize,
    pub svg: String,
    pub ports: Vec<(&'a str, i32)>,
    pub call_ports: HashMap<(&'a str, usize), i32>,
}

impl<'a> Card<'a> {
    pub fn new(node: &'a Node, width: i32) -> Self {
        let complexity = node.fields.len() + node.methods.len() + node.dependencies.len();
        let mut card = Self {
            x: 0, y: 0, col: 0, height: 0, width, api: node.api, complexity,
            svg: String::new(), ports: Vec::new(), call_ports: HashMap::new(),
        };
        let label = Self::marked(&node.name, node.api);
        let heading = Text::lines(&label, 36, &[], 0, "");
        let head_height = 18 + heading.len() as i32 * 20;
        let id = Text::id(&node.id);
        let owner = Text::escape(&node.name);
        write!(card.svg, r#"<g id="{id}" class="type-definition" data-type="{owner}">
            <rect class="header-fill" width="{width}" height="{head_height}"/>
            <rect class="definition-band" width="{width}" height="{head_height}"/>"#).unwrap();
        for (i, line) in heading.iter().enumerate() {
            let y = 24 + i * 20;
            let center = width / 2;
            write!(card.svg, r#"<text class="name" x="{center}" y="{y}"
                text-anchor="middle">{line}</text>"#).unwrap();
        }
        card.svg.push_str("</g>");
        card.ports.push((&node.id, head_height / 2));
        card.height = head_height;
        if !node.fields.is_empty() {
            Self::divider(&mut card.svg, card.height, width);
            card.height += 6;
            for field in &node.fields {
                let lines = Text::lines(&field.text, 59, &field.links, 0, "field-link");
                Self::write_text(&mut card.svg, &mut card.height, &lines, "member", 17);
            }
            card.height += 9;
        }
        for method in &node.methods { card.method(node, method); }
        let height = card.height;
        let outline = format!(r#"<rect class="outline" width="{width}" height="{height}"/>"#);
        card.svg.insert_str(0, &outline);
        card
    }

    fn method(&mut self, node: &Node, method: &'a Method) {
        let mut signature = Self::marked(&method.signature, method.api);
        signature.push_str(" -> ");
        let offset = signature.len();
        signature.push_str(&method.output);
        let lines = Text::lines(&signature, 59, &method.output_links, offset, "return-link");
        let (top, width) = (self.height, self.width);
        let band = 12 + lines.len() as i32 * 17;
        let band_mid = band / 2;
        let id = Text::id(&method.id);
        let (owner, name) = (Text::escape(&node.name), Text::escape(&method.name));
        let mut local_h = 0;
        let mut inner = String::new();
        Self::divider(&mut inner, 0, width);
        write!(inner, r#"<rect class="definition-band" width="{width}" height="{band}"/>"#)
            .unwrap();
        local_h += 7;
        Self::write_text(&mut inner, &mut local_h, &lines, "member", 17);
        if !method.description.is_empty() {
            local_h += 3;
            let desc = Text::lines(&method.description, 59, &[], 0, "");
            Self::write_text(&mut inner, &mut local_h, &desc, "method-description", 17);
        }
        if let Some(code) = &method.body {
            let classes: Vec<&str> = code.links.iter().zip(&code.kinds).map(|(link, &kind)| {
                if kind == Kind::Call {
                    if node.methods.iter().any(|m| m.id == link.target) { "intra-link" }
                    else { "callee-link" }
                } else {
                    "construct-link"
                }
            }).collect();
            let (code_lines, line_indices) = Text::code_lines(
                &code.text, 74, &code.links, &classes,
            );
            for (i, &line_idx) in line_indices.iter().enumerate() {
                self.call_ports.insert((&method.id, i), 8 + line_idx as i32 * 15 + 7);
            }
            let hit_w = width - 2;
            let toggle_y = local_h;
            write!(inner,
                r#"<g class="code-toggle" role="button" tabindex="0" aria-expanded="false"
                    data-method-id="{id}" transform="translate(0 {toggle_y})">
                    <rect class="code-toggle-hit" x="1" width="{hit_w}" height="20"/>
                    <text class="code-toggle-label" x="12" y="14">▸ Code</text>
                </g>"#).unwrap();
            local_h += 24;
            let code_y = local_h;
            let code_h = 14 + code_lines.len() as i32 * 15;
            write!(inner,
                r#"<g class="method-code" data-code-y="{code_y}" data-code-height="{code_h}"
                    transform="translate(0 {code_y})" style="display:none">
                    <rect class="code-bg" x="1" width="{hit_w}" height="{code_h}"/>"#).unwrap();
            for (idx, line) in code_lines.iter().enumerate() {
                let y = 8 + idx as i32 * 15 + 11;
                write!(inner,
                    r#"<text class="code-line" x="12" y="{y}" xml:space="preserve">{line}</text>"#
                ).unwrap();
            }
            inner.push_str("</g>");
            local_h += 4;
        } else {
            local_h += 9;
        }
        self.ports.push((&method.id, top + band_mid));
        write!(self.svg,
            r#"<g id="{id}" class="method-definition" data-type="{owner}" data-method="{name}"
                data-base-y="{top}" data-base-height="{local_h}" data-port-y="{band_mid}"
                transform="translate(0 {top})">{inner}</g>"#).unwrap();
        self.height += local_h;
    }

    fn marked(label: &str, public: bool) -> String {
        if public && !label.starts_with("[API]") { format!("[API] {label}") }
        else { label.to_owned() }
    }

    fn divider(svg: &mut String, y: i32, width: i32) {
        write!(svg, r#"<path class="rule" d="M0 {y}H{width}"/>"#).unwrap();
    }

    fn write_text(svg: &mut String, height: &mut i32, lines: &[String], class: &str, step: i32) {
        for line in lines {
            let y = *height + step - 3;
            write!(svg, r#"<text class="{class}" x="12" y="{y}"
                xml:space="preserve">{line}</text>"#).unwrap();
            *height += step;
        }
    }
}
