use std::collections::HashMap;
use std::fmt::Write;

use crate::graph::{Method, Node};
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
    pub fn new(node: &'a Node, width: i32, labels: &HashMap<&str, String>) -> Self {
        let mut card = Self {
            x: 0, y: 0, col: 0, height: 0, width,
            api: node.api, complexity: node.fields.len() + node.methods.len() + node.dependencies.len(),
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
            card.divider();
            card.height += 6;
            for field in &node.fields {
                card.text(&Text::lines(&field.text, 59, &field.links, 0, "field-link"), "member", 17);
            }
            card.height += 9;
        }
        for method in &node.methods { card.method(node, method, labels); }
        let outline = format!(r#"<rect class="outline" width="{width}" height="{}"/>"#, card.height);
        card.svg.insert_str(0, &outline);
        card
    }

    fn method(&mut self, node: &Node, method: &'a Method, labels: &HashMap<&str, String>) {
        let mut signature = Self::marked(&method.signature, method.api);
        signature.push_str(" -> ");
        let offset = signature.len();
        signature.push_str(&method.output);
        let lines = Text::lines(&signature, 59, &method.output_links, offset, "return-link");
        let (top, width) = (self.height, self.width);
        let band = 12 + lines.len() as i32 * 17;
        let id = Text::id(&method.id);
        let (owner, name) = (Text::escape(&node.name), Text::escape(&method.name));
        write!(self.svg, r#"<g id="{id}" class="method-definition"
            data-type="{owner}" data-method="{name}">
            <rect class="definition-band" y="{top}" width="{width}" height="{band}"/>"#).unwrap();
        self.divider();
        self.ports.push((&method.id, top + band / 2));
        self.height += 7;
        self.text(&lines, "member", 17);
        if !method.description.is_empty() {
            self.height += 3;
            self.text(&Text::lines(&method.description, 59, &[], 0, ""), "method-description", 17);
        }
        for (index, callee) in method.calls.iter().enumerate() {
            self.call_ports.insert((&method.id, index), self.height + 9);
            self.callee(callee, &labels[callee.as_str()]);
        }
        self.height += 9;
        self.svg.push_str("</g>");
    }

    fn callee(&mut self, callee: &str, label: &str) {
        let lines = Text::lines(&format!("→ {label}"), 67, &[], 0, "");
        let (id, top, width) = (Text::id(callee), self.height, self.width - 2);
        let height = lines.len() as i32 * 16;
        write!(self.svg, r##"<a class="callee-link" href="#{id}" data-definition="{id}" tabindex="0">
            <rect class="callee-hit" x="1" y="{top}" width="{width}"
                height="{height}"/>"##).unwrap();
        self.text(&lines, "call-note", 16);
        self.svg.push_str("</a>");
    }

    fn marked(label: &str, public: bool) -> String {
        if public && !label.starts_with("[API]") { format!("[API] {label}") } else { label.to_owned() }
    }

    fn divider(&mut self) {
        let (y, width) = (self.height, self.width);
        write!(self.svg, r#"<path class="rule" d="M0 {y}H{width}"/>"#).unwrap();
    }

    fn text(&mut self, lines: &[String], class: &str, step: i32) {
        for line in lines {
            let y = self.height + step - 3;
            write!(self.svg, r#"<text class="{class}" x="12" y="{y}"
                xml:space="preserve">{line}</text>"#).unwrap();
            self.height += step;
        }
    }
}
