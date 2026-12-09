use std::collections::HashSet;
use std::fmt::Write;

use crate::graph::{Graph, Kind};

mod card;
use card::Card;
mod layout;
use layout::Layout;
mod text;
use text::Text;

pub struct Render;

impl Render {
    pub fn svg(title: &str, graph: &Graph) -> String {
        let layout = Layout::new(graph);
        let (width, height) = (layout.width, layout.height);
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"
                viewBox="0 0 {width} {height}" role="group" aria-labelledby="diagram-title">"#
        );
        write!(svg, "<style>{}</style><defs>", include_str!("render/diagram.css")).unwrap();
        for (name, color) in [("red", "#b32e40"), ("green", "#15834c")] {
            for (suffix, size) in [("", 8), ("-highlight", 15)] {
                write!(svg, r#"<marker id="{name}{suffix}" viewBox="0 0 9 8" refX="9" refY="4"
                    markerWidth="{size}" markerHeight="{size}" markerUnits="userSpaceOnUse"
                    orient="auto"><path d="M0 0L9 4L0 8Z" fill="{color}"/></marker>"#).unwrap();
            }
        }
        let title = Text::escape(title);
        write!(svg, r#"</defs><rect class="background" width="{width}" height="{height}"/>
            <text id="diagram-title" class="heading" x="108" y="40">{title}</text>"#).unwrap();
        svg.push_str(r#"<text class="legend" x="108" y="68">Red arrows show calls.
            Green arrows show outputs. Dashed green arrows show struct literals.</text>"#);
        if graph.nodes.iter().any(|node| node.api) {
            svg.push_str(r#"<text class="col" x="108" y="106">Public API</text>"#);
        }
        for (_, _, [x, y, width, height]) in &layout.files {
            write!(svg, r#"<rect class="file-fill" x="{x}" y="{y}" width="{width}"
                height="{height}" aria-hidden="true"/>"#).unwrap();
        }
        svg.push_str(r#"<g id="connections">"#);
        let mut returns: HashSet<_> = graph.edges.iter().filter(|edge| edge.kind == Kind::Output)
            .map(|edge| (&edge.from, &edge.to)).collect();
        for method in graph.nodes.iter().flat_map(|node| &node.methods) {
            returns.extend(method.output_links.iter().map(|link| (&method.id, &link.target)));
        }
        for (index, edge) in graph.arrows().enumerate() {
            let from = &layout.labels[edge.from.as_str()];
            let to = &layout.labels[edge.to.as_str()];
            let (kind, color, action) = match edge.kind {
                Kind::Call => ("call", "red", "calls"),
                Kind::Output => ("output", "green", "returns"),
                Kind::Build if returns.contains(&(&edge.from, &edge.to)) => {
                    ("build output", "green", "constructs and returns")
                }
                Kind::Build => ("build", "green", "constructs"),
            };
            let definition = Text::id(&edge.from);
            let from = Text::escape(from);
            let to = Text::escape(to);
            let path = layout.route(index, edge);
            write!(svg, r##"<a id="edge-{index}" href="#{definition}" data-definition="{definition}"
                class="edge {kind}" data-source="{from}" data-target="{to}"
                data-action="{action}" data-heading="{from} {action} {to}"
                aria-label="{from} {action} {to}" tabindex="0">
                <path class="wire" d="{path}" marker-end="url(#{color})"/>
                <path class="edge-hit" d="{path}" aria-hidden="true"/></a>"##).unwrap();
        }
        svg.push_str("</g>");
        for (path, members, [x, y, width, height]) in &layout.files {
            let file = Text::escape(path);
            write!(svg, r#"<g class="source-file" data-file="{file}" aria-label="{file}">
                <rect class="file-outline" fill="none" x="{x}" y="{y}"
                    width="{width}" height="{height}"/>"#).unwrap();
            let label_x = x + 16;
            for (i, line) in Text::lines(path, 54, &[], 0, "").iter().enumerate() {
                let label_y = y + 25 + i as i32 * 18;
                write!(svg, r#"<text class="file-path" x="{label_x}" y="{label_y}"
                    xml:space="preserve">{line}</text>"#).unwrap();
            }
            for &i in members {
                let card = &layout.cards[i];
                let (x, y) = (card.x, card.y);
                write!(svg, r#"<g transform="translate({x} {y})">{}</g>"#, card.svg).unwrap();
            }
            svg.push_str("</g>");
        }
        svg.push_str(r#"<g id="connection-tip" aria-hidden="true" visibility="hidden">
            <rect rx="4"/><text x="10" y="18"/></g>"#);
        let viewer = include_str!("render/viewer.js");
        write!(svg, "<script><![CDATA[\n{viewer}\n]]></script></svg>").unwrap();
        svg
    }

    pub fn html(title: &str, svg: &str) -> String {
        let title = Text::escape(title);
        let template = include_str!("render/viewer.html");
        let (header, body) = template.split_once("<!-- diagram -->").unwrap();
        format!("{}{svg}{body}", header.replace("<!-- title -->", &title))
    }
}
