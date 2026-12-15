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
        let (width, height, origin) = (layout.width, layout.height, layout.origin);
        let columns = layout.columns.iter().map(ToString::to_string)
            .collect::<Vec<_>>().join(",");
        let roots = layout.children[graph.files.len()].iter().map(ToString::to_string)
            .collect::<Vec<_>>().join(",");
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"
                viewBox="0 0 {width} {height}" role="group" aria-labelledby="diagram-title"
                data-columns="{columns}" data-card-width="{}" data-roots="{roots}">"#,
            layout.card_width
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
            <text id="diagram-title" class="heading" x="{origin}" y="40">{title}</text>"#)
            .unwrap();
        write!(svg, r#"<text class="legend" x="{origin}" y="68">Red arrows show cross-type calls.
            Solid green arrows show constructors and outputs. Dashed green arrows show struct
            literals. Expand a method&apos;s code for inline links and yellow same-type calls.
            </text>"#).unwrap();
        if graph.nodes.iter().any(|node| node.api) {
            write!(svg, r#"<text class="col" x="{origin}" y="106">Public API</text>"#).unwrap();
        }
        for (index, (_, _, [x, y, width, height])) in layout.files.iter().enumerate() {
            write!(svg, r#"<rect class="file-fill" data-file-idx="{index}" x="{x}" y="{y}"
                width="{width}" height="{height}" aria-hidden="true"/>"#).unwrap();
        }
        svg.push_str(r#"<g id="connections">"#);
        let mut returns: HashSet<_> = graph.edges.iter()
            .filter(|edge| edge.kind == Kind::Output && edge.call_index.is_none())
            .map(|edge| (&edge.from, &edge.to)).collect();
        for method in graph.nodes.iter().flat_map(|node| &node.methods) {
            returns.extend(method.output_links.iter().map(|link| (&method.id, &link.target)));
        }
        for (index, edge) in graph.arrows().enumerate() {
            let from = &layout.labels[edge.from.as_str()];
            let to = &layout.labels[edge.to.as_str()];
            let (kind, color, action, kind_attr) = match edge.kind {
                Kind::Call => ("call", "red", "calls", "call"),
                Kind::Output if edge.call_index.is_some()
                    && returns.contains(&(&edge.from, &edge.to)) => {
                    ("output", "green", "constructs and returns", "output")
                }
                Kind::Output if edge.call_index.is_some() => {
                    ("output", "green", "constructs", "output")
                }
                Kind::Output => ("output", "green", "returns", "output"),
                Kind::Build if returns.contains(&(&edge.from, &edge.to)) => {
                    ("build output", "green", "constructs and returns", "build")
                }
                Kind::Build => ("build", "green", "constructs", "build"),
            };
            let definition = Text::id(&edge.from);
            let target_id = Text::id(&edge.to);
            let from = Text::escape(from);
            let to = Text::escape(to);
            let ((src_card, src_port_y), (dst_card, dst_port_y)) = layout.endpoints(edge);
            let call_attr = edge.call_index
                .and_then(|i| layout.cards[src_card].call_ports.get(&(edge.from.as_str(), i)))
                .map_or_else(String::new, |call_y| format!(r#"data-call-y="{call_y}""#));
            let path = layout.route(edge);
            write!(svg, r##"<a id="edge-{index}" href="#{definition}" data-definition="{definition}"
                class="edge {kind}" data-source="{from}" data-target="{to}"
                data-action="{action}" data-heading="{from} {action} {to}"
                data-from-card="{src_card}" data-to-card="{dst_card}"
                data-from-method="{definition}" data-to-target="{target_id}"
                data-edge-kind="{kind_attr}" data-from-port-y="{src_port_y}"
                data-to-port-y="{dst_port_y}" {call_attr}
                aria-label="{from} {action} {to}" tabindex="0">
                <path class="wire" d="{path}" marker-end="url(#{color})"/>
                <path class="edge-hit" d="{path}" aria-hidden="true"/></a>"##).unwrap();
        }
        svg.push_str("</g>");
        for &root in &layout.children[graph.files.len()] {
            Self::file(&mut svg, graph, &layout, root);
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

    fn file(svg: &mut String, graph: &Graph, layout: &Layout<'_>, index: usize) {
        let path = &graph.files[index].0;
        let children = &layout.children[index];
        let (label_x, members, [x, y, width, height]) = &layout.files[index];
        let (start, end) = layout.file_spans[index];
        let inset = layout.insets[index];
        let heading = layout.headings[index];
        let children_csv = children.iter().map(ToString::to_string)
            .collect::<Vec<_>>().join(",");
        let members_csv = members.iter().map(ToString::to_string)
            .collect::<Vec<_>>().join(",");
        let file = Text::escape(path);
        write!(svg, r#"<g class="source-file" data-file="{file}" data-file-idx="{index}"
            data-start-col="{start}" data-end-col="{end}" data-inset="{inset}"
            data-heading="{heading}" data-children="{children_csv}" data-cards="{members_csv}"
            aria-label="{file}">
            <rect class="file-outline" fill="none" x="{x}" y="{y}"
                width="{width}" height="{height}"/>"#).unwrap();
        for (i, line) in Text::lines(path, 54, &[], 0, "").iter().enumerate() {
            let label_y = y + 25 + i as i32 * 18;
            write!(svg, r#"<text class="file-path" x="{label_x}" y="{label_y}"
                xml:space="preserve">{line}</text>"#).unwrap();
        }
        for &i in members {
            let card = &layout.cards[i];
            let (x, y, col, h) = (card.x, card.y, card.col, card.height);
            write!(svg, r#"<g class="card" data-card-idx="{i}" data-col="{col}"
                data-base-height="{h}" transform="translate({x} {y})">{}</g>"#, card.svg).unwrap();
        }
        for &child in children { Self::file(svg, graph, layout, child); }
        svg.push_str("</g>");
    }
}
