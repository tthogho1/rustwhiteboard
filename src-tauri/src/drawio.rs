//! Draw.io (mxGraph XML) generation module
//! 
//! Generates mxGraph XML format compatible with draw.io/diagrams.net
//! for exporting hand-drawn diagrams.

use crate::ocr::TextRegion;
use crate::shapes::DetectedShape;
use crate::ExportOptions;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Diagram structure for export.
///
/// Produced by `llm::enhance_diagram` and written by
/// `generate_xml_from_structure`. Every field has a serde default because the
/// OpenAI / Ollama backends deserialize model output straight into this type,
/// and a model that omits `style` or an edge `id` should not sink the parse.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiagramStructure {
    pub diagram_type: String,
    pub nodes: Vec<DiagramNode>,
    pub edges: Vec<DiagramEdge>,
    pub metadata: DiagramMetadata,
}

/// A node in the diagram
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiagramNode {
    pub id: String,
    pub label: String,
    /// `process`, `decision`, `terminator`, `data`, or a raw shape name.
    /// Models tend to call it `type`, so accept that too.
    #[serde(alias = "type")]
    pub shape_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Empty means "pick from `shape_type`".
    pub style: String,
}

/// An edge/connection in the diagram
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiagramEdge {
    pub id: String,
    #[serde(alias = "from")]
    pub source: String,
    #[serde(alias = "to")]
    pub target: String,
    pub label: Option<String>,
    pub style: String,
    /// Where the drawn connector started / ended. Used as the edge's geometry
    /// when `source` / `target` name no node, so a dangling arrow is still
    /// drawn instead of collapsing to nothing in draw.io.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_point: Option<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_point: Option<(f64, f64)>,
}

/// Diagram metadata
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiagramMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub created_at: Option<String>,
    pub version: Option<String>,
    /// Which backend actually produced the structure (`builtin`, `openai`,
    /// `ollama`, …), with `rules-fallback` when a model's answer could not be
    /// used. Lets the UI say so instead of passing the fallback off as AI output.
    pub generator: Option<String>,
}

/// Style presets for different shape types
pub struct StylePresets;

impl StylePresets {
    pub fn rectangle() -> &'static str {
        "rounded=0;whiteSpace=wrap;html=1;fillColor=#dae8fc;strokeColor=#6c8ebf;"
    }

    pub fn rounded_rectangle() -> &'static str {
        "rounded=1;whiteSpace=wrap;html=1;fillColor=#dae8fc;strokeColor=#6c8ebf;"
    }

    pub fn diamond() -> &'static str {
        "rhombus;whiteSpace=wrap;html=1;fillColor=#fff2cc;strokeColor=#d6b656;"
    }

    pub fn circle() -> &'static str {
        "ellipse;whiteSpace=wrap;html=1;aspect=fixed;fillColor=#d5e8d4;strokeColor=#82b366;"
    }

    pub fn ellipse() -> &'static str {
        "ellipse;whiteSpace=wrap;html=1;fillColor=#d5e8d4;strokeColor=#82b366;"
    }

    pub fn terminator() -> &'static str {
        "ellipse;whiteSpace=wrap;html=1;fillColor=#f8cecc;strokeColor=#b85450;"
    }

    pub fn arrow() -> &'static str {
        "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;html=1;endArrow=classic;endFill=1;"
    }

    pub fn line() -> &'static str {
        "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;html=1;endArrow=none;"
    }

    pub fn dashed_arrow() -> &'static str {
        "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;html=1;endArrow=classic;endFill=1;dashed=1;"
    }
}

/// Generate mxGraph XML from detected shapes and text
pub fn generate_xml(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    options: &ExportOptions,
) -> Result<String, String> {
    write_document(options, |writer, cell_id| {
        // Convert shapes to cells
        let shape_id_map = write_shapes(writer, shapes, text_regions, cell_id)?;

        // Write connectors
        write_connectors(writer, shapes, &shape_id_map, cell_id)?;

        // Any remaining text becomes a standalone label
        let containers: Vec<Rect> = shapes
            .iter()
            .filter(|s| !is_connector(&s.shape_type))
            .map(|s| Rect::of_shape(s))
            .collect();
        let orphans = write_orphan_text(writer, &containers, &[], text_regions, cell_id)?;
        if orphans > 0 {
            println!("[DRAWIO] Wrote {} standalone text cells", orphans);
        }
        Ok(())
    })
}

/// Write the mxfile / diagram / mxGraphModel / root envelope and the two
/// default parent cells draw.io requires, then hand the writer to `body` with
/// the next free cell id. Both export paths go through here so the files they
/// produce differ only in their cells.
fn write_document<F>(options: &ExportOptions, body: F) -> Result<String, String>
where
    F: FnOnce(&mut Writer<Cursor<Vec<u8>>>, &mut i32) -> Result<(), String>,
{
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    // XML declaration
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .map_err(|e| e.to_string())?;

    // mxfile root element
    let mut mxfile = BytesStart::new("mxfile");
    mxfile.push_attribute(("host", "RustWhiteboard"));
    mxfile.push_attribute(("modified", chrono_timestamp().as_str()));
    mxfile.push_attribute(("agent", "RustWhiteboard/0.1.0"));
    mxfile.push_attribute(("version", "24.0.0"));
    mxfile.push_attribute(("type", "device"));
    writer
        .write_event(Event::Start(mxfile))
        .map_err(|e| e.to_string())?;

    // diagram element
    let diagram_id = uuid::Uuid::new_v4().to_string();
    let mut diagram = BytesStart::new("diagram");
    diagram.push_attribute(("id", diagram_id.as_str()));
    diagram.push_attribute(("name", &options.filename[..]));
    writer
        .write_event(Event::Start(diagram))
        .map_err(|e| e.to_string())?;

    // mxGraphModel
    let mut graph_model = BytesStart::new("mxGraphModel");
    graph_model.push_attribute(("dx", "0"));
    graph_model.push_attribute(("dy", "0"));
    graph_model.push_attribute(("grid", if options.include_grid { "1" } else { "0" }));
    graph_model.push_attribute(("gridSize", "10"));
    graph_model.push_attribute(("guides", "1"));
    graph_model.push_attribute(("tooltips", "1"));
    graph_model.push_attribute(("connect", "1"));
    graph_model.push_attribute(("arrows", "1"));
    graph_model.push_attribute(("fold", "1"));
    graph_model.push_attribute(("page", "1"));
    graph_model.push_attribute(("pageScale", "1"));
    let page_width = options.page_width.to_string();
    let page_height = options.page_height.to_string();
    graph_model.push_attribute(("pageWidth", page_width.as_str()));
    graph_model.push_attribute(("pageHeight", page_height.as_str()));
    graph_model.push_attribute(("math", "0"));
    graph_model.push_attribute(("shadow", "0"));
    writer
        .write_event(Event::Start(graph_model))
        .map_err(|e| e.to_string())?;

    // root element
    writer
        .write_event(Event::Start(BytesStart::new("root")))
        .map_err(|e| e.to_string())?;

    // Default parent cells (required by draw.io)
    write_cell(&mut writer, "0", "", "")?;
    write_cell_with_parent(&mut writer, "1", "0")?;

    let mut cell_id = 2;
    body(&mut writer, &mut cell_id)?;

    for tag in ["root", "mxGraphModel", "diagram", "mxfile"] {
        writer
            .write_event(Event::End(BytesEnd::new(tag)))
            .map_err(|e| e.to_string())?;
    }

    let xml_bytes = writer.into_inner().into_inner();
    String::from_utf8(xml_bytes).map_err(|e| e.to_string())
}

/// Write a basic cell element
fn write_cell(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    id: &str,
    parent: &str,
    value: &str,
) -> Result<(), String> {
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", id));
    if !parent.is_empty() {
        cell.push_attribute(("parent", parent));
    }
    if !value.is_empty() {
        cell.push_attribute(("value", value));
    }
    writer
        .write_event(Event::Empty(cell))
        .map_err(|e| e.to_string())
}

/// Write a cell with just parent
fn write_cell_with_parent(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    id: &str,
    parent: &str,
) -> Result<(), String> {
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", id));
    cell.push_attribute(("parent", parent));
    writer
        .write_event(Event::Empty(cell))
        .map_err(|e| e.to_string())
}

/// Write shape cells and return a mapping of original IDs to cell IDs
fn write_shapes(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    cell_id: &mut i32,
) -> Result<std::collections::HashMap<String, String>, String> {
    use crate::shapes::ShapeType;
    let mut id_map = std::collections::HashMap::new();

    for shape in shapes {
        // Skip connector shapes (handled separately)
        if matches!(
            shape.shape_type,
            ShapeType::Arrow | ShapeType::Line | ShapeType::Connector
        ) {
            continue;
        }

        let current_id = cell_id.to_string();
        id_map.insert(shape.id.clone(), current_id.clone());

        // Find label text for this shape
        let label = find_label_for_shape(shape, text_regions);

        // Get style based on shape type
        let style = get_style_for_shape(&shape.shape_type);

        // Write cell with geometry
        write_shape_cell(
            writer,
            &current_id,
            "1",
            &label,
            &style,
            shape.bounds.x,
            shape.bounds.y,
            shape.bounds.width.max(MIN_NODE_WIDTH),
            shape.bounds.height.max(MIN_NODE_HEIGHT),
        )?;

        *cell_id += 1;
    }

    Ok(id_map)
}

/// Write a shape cell with geometry
fn write_shape_cell(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    id: &str,
    parent: &str,
    value: &str,
    style: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", id));
    cell.push_attribute(("value", value));
    cell.push_attribute(("style", style));
    cell.push_attribute(("vertex", "1"));
    cell.push_attribute(("parent", parent));
    writer
        .write_event(Event::Start(cell))
        .map_err(|e| e.to_string())?;

    // Geometry
    let mut geometry = BytesStart::new("mxGeometry");
    let x_str = x.to_string();
    let y_str = y.to_string();
    let w_str = width.to_string();
    let h_str = height.to_string();
    geometry.push_attribute(("x", x_str.as_str()));
    geometry.push_attribute(("y", y_str.as_str()));
    geometry.push_attribute(("width", w_str.as_str()));
    geometry.push_attribute(("height", h_str.as_str()));
    geometry.push_attribute(("as", "geometry"));
    writer
        .write_event(Event::Empty(geometry))
        .map_err(|e| e.to_string())?;

    writer
        .write_event(Event::End(BytesEnd::new("mxCell")))
        .map_err(|e| e.to_string())
}

/// Write connector/edge cells
fn write_connectors(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    shapes: &[DetectedShape],
    shape_id_map: &std::collections::HashMap<String, String>,
    cell_id: &mut i32,
) -> Result<(), String> {
    use crate::shapes::ShapeType;

    for shape in shapes {
        if !matches!(
            shape.shape_type,
            ShapeType::Arrow | ShapeType::Line | ShapeType::Connector
        ) {
            continue;
        }

        // Find source and target based on proximity
        let (source_id, target_id) = find_connection_endpoints(shape, shapes, shape_id_map);

        let current_id = cell_id.to_string();
        let style = get_connector_style(&shape.shape_type);

        // Get start and end points for standalone lines (not connected to shapes)
        let start_point = shape.properties.start_point;
        let end_point = shape.properties.end_point;

        write_edge_cell_with_points(
            writer,
            &current_id,
            "1",
            "",
            &style,
            source_id.as_deref(),
            target_id.as_deref(),
            start_point,
            end_point,
        )?;

        *cell_id += 1;
    }

    Ok(())
}

/// Write an edge cell with explicit start/end points for standalone lines
fn write_edge_cell_with_points(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    id: &str,
    parent: &str,
    value: &str,
    style: &str,
    source: Option<&str>,
    target: Option<&str>,
    start_point: Option<(f64, f64)>,
    end_point: Option<(f64, f64)>,
) -> Result<(), String> {
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", id));
    cell.push_attribute(("value", value));
    cell.push_attribute(("style", style));
    cell.push_attribute(("edge", "1"));
    cell.push_attribute(("parent", parent));
    
    // Only add source/target if they exist
    if let Some(src) = source {
        if !src.is_empty() {
            cell.push_attribute(("source", src));
        }
    }
    if let Some(tgt) = target {
        if !tgt.is_empty() {
            cell.push_attribute(("target", tgt));
        }
    }
    
    writer
        .write_event(Event::Start(cell))
        .map_err(|e| e.to_string())?;

    // Each end is either attached to a vertex or pinned to an absolute point.
    // A point is written only for an end with no vertex: draw.io ignores it
    // otherwise, and without it a loose end has nowhere to be drawn. Handling
    // the ends separately covers the half-attached case (an arrow from a box
    // pointing at empty space), which an all-or-nothing check left degenerate.
    let loose = |terminal: Option<&str>| terminal.map_or(true, |t| t.is_empty());
    let points = [
        (if loose(source) { start_point } else { None }, "sourcePoint"),
        (if loose(target) { end_point } else { None }, "targetPoint"),
    ];

    let mut geometry = BytesStart::new("mxGeometry");
    geometry.push_attribute(("relative", "1"));
    geometry.push_attribute(("as", "geometry"));

    if points.iter().all(|(p, _)| p.is_none()) {
        writer
            .write_event(Event::Empty(geometry))
            .map_err(|e| e.to_string())?;
    } else {
        writer
            .write_event(Event::Start(geometry))
            .map_err(|e| e.to_string())?;
        for (point, role) in points {
            if let Some((x, y)) = point {
                let x_str = format!("{:.0}", x);
                let y_str = format!("{:.0}", y);
                let mut pt = BytesStart::new("mxPoint");
                pt.push_attribute(("x", x_str.as_str()));
                pt.push_attribute(("y", y_str.as_str()));
                pt.push_attribute(("as", role));
                writer
                    .write_event(Event::Empty(pt))
                    .map_err(|e| e.to_string())?;
            }
        }
        writer
            .write_event(Event::End(BytesEnd::new("mxGeometry")))
            .map_err(|e| e.to_string())?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("mxCell")))
        .map_err(|e| e.to_string())
}

/// Find label text that belongs to a shape
fn find_label_for_shape(shape: &DetectedShape, text_regions: &[TextRegion]) -> String {
    let labels: Vec<String> = text_regions
        .iter()
        .filter(|text| text_belongs_to_shape(text, shape))
        .map(|text| text.text.clone())
        .collect();

    labels.join("\\n")
}

/// Slack around a shape's bounds within which a text region still counts as
/// that shape's label.
const LABEL_MARGIN: f64 = 20.0;

/// An axis-aligned box: a detected shape's bounds or a structure node's.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn of_shape(shape: &DetectedShape) -> Self {
        Rect {
            x: shape.bounds.x,
            y: shape.bounds.y,
            width: shape.bounds.width,
            height: shape.bounds.height,
        }
    }

    fn of_node(node: &DiagramNode) -> Self {
        Rect { x: node.x, y: node.y, width: node.width, height: node.height }
    }
}

/// True when the text region's centre sits inside the box (plus margin).
///
/// The single predicate for "this text is that container's label": both the
/// label lookup and `write_orphan_text` use it, so a region is never written
/// twice or dropped between the two.
fn text_belongs_to(text: &TextRegion, rect: &Rect) -> bool {
    let text_cx = text.bounds.x + text.bounds.width / 2.0;
    let text_cy = text.bounds.y + text.bounds.height / 2.0;

    text_cx >= rect.x - LABEL_MARGIN
        && text_cx <= rect.x + rect.width + LABEL_MARGIN
        && text_cy >= rect.y - LABEL_MARGIN
        && text_cy <= rect.y + rect.height + LABEL_MARGIN
}

fn text_belongs_to_shape(text: &TextRegion, shape: &DetectedShape) -> bool {
    text_belongs_to(text, &Rect::of_shape(shape))
}

fn is_connector(shape_type: &crate::shapes::ShapeType) -> bool {
    use crate::shapes::ShapeType;
    matches!(shape_type, ShapeType::Arrow | ShapeType::Line | ShapeType::Connector)
}

/// Emit text that no container claimed as its label as free-standing draw.io
/// text cells. Without this, anything written outside a box is silently dropped
/// from the export.
///
/// `used_labels` covers the structure export, where a model may have moved a
/// node away from the text it took its label from: text already used verbatim
/// as a label is not repeated as a loose cell.
fn write_orphan_text(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    containers: &[Rect],
    used_labels: &[&str],
    text_regions: &[TextRegion],
    cell_id: &mut i32,
) -> Result<usize, String> {
    let mut written = 0;
    for text in text_regions {
        let trimmed = text.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if containers.iter().any(|rect| text_belongs_to(text, rect)) {
            continue;
        }
        if used_labels.iter().any(|label| label.contains(trimmed)) {
            continue;
        }

        let current_id = cell_id.to_string();
        let style = format!(
            "text;html=1;strokeColor=none;fillColor=none;align=left;verticalAlign=top;\
whiteSpace=wrap;rounded=0;fontSize={};",
            text.font_size_estimate.max(8.0).round() as i64
        );

        write_shape_cell(
            writer,
            &current_id,
            "1",
            &text.text,
            &style,
            text.bounds.x,
            text.bounds.y,
            text.bounds.width.max(40.0),
            text.bounds.height.max(20.0),
        )?;

        *cell_id += 1;
        written += 1;
    }

    Ok(written)
}

/// Get draw.io style string for shape type
fn get_style_for_shape(shape_type: &crate::shapes::ShapeType) -> String {
    use crate::shapes::ShapeType;
    match shape_type {
        ShapeType::Rectangle => StylePresets::rounded_rectangle().to_string(),
        ShapeType::Diamond => StylePresets::diamond().to_string(),
        ShapeType::Circle => StylePresets::circle().to_string(),
        ShapeType::Ellipse => StylePresets::ellipse().to_string(),
        ShapeType::Triangle => {
            "triangle;whiteSpace=wrap;html=1;fillColor=#ffe6cc;strokeColor=#d79b00;".to_string()
        }
        ShapeType::Freeform => "shape=curlyBracket;whiteSpace=wrap;html=1;".to_string(),
        _ => StylePresets::rectangle().to_string(),
    }
}

/// Get connector style string
fn get_connector_style(shape_type: &crate::shapes::ShapeType) -> String {
    use crate::shapes::ShapeType;
    match shape_type {
        ShapeType::Arrow => StylePresets::arrow().to_string(),
        ShapeType::Line => StylePresets::line().to_string(),
        _ => StylePresets::arrow().to_string(),
    }
}

/// Find source and target shapes for a connector
fn find_connection_endpoints(
    connector: &DetectedShape,
    all_shapes: &[DetectedShape],
    id_map: &std::collections::HashMap<String, String>,
) -> (Option<String>, Option<String>) {
    use crate::shapes::ShapeType;

    let start = connector.properties.start_point;
    let end = connector.properties.end_point;

    let mut source_id = None;
    let mut target_id = None;

    // Find shapes that contain or are near the endpoints
    for shape in all_shapes {
        if matches!(
            shape.shape_type,
            ShapeType::Arrow | ShapeType::Line | ShapeType::Connector
        ) {
            continue;
        }

        if let Some(mapped_id) = id_map.get(&shape.id) {
            if let Some((sx, sy)) = start {
                if point_near_shape(sx, sy, shape, 30.0) && source_id.is_none() {
                    source_id = Some(mapped_id.clone());
                }
            }

            if let Some((ex, ey)) = end {
                if point_near_shape(ex, ey, shape, 30.0) && target_id.is_none() {
                    target_id = Some(mapped_id.clone());
                }
            }
        }
    }

    (source_id, target_id)
}

/// Check if a point is near a shape
fn point_near_shape(px: f64, py: f64, shape: &DetectedShape, threshold: f64) -> bool {
    let shape_cx = shape.bounds.x + shape.bounds.width / 2.0;
    let shape_cy = shape.bounds.y + shape.bounds.height / 2.0;

    // Check if point is inside shape bounds (expanded by threshold)
    let in_x = px >= shape.bounds.x - threshold
        && px <= shape.bounds.x + shape.bounds.width + threshold;
    let in_y = py >= shape.bounds.y - threshold
        && py <= shape.bounds.y + shape.bounds.height + threshold;

    in_x && in_y
}

/// Generate timestamp string
fn chrono_timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", duration.as_secs())
}

/// Generate draw.io XML from a `DiagramStructure` — the AI Format result.
///
/// Node and edge geometry come from the structure, not from the detected
/// shapes. `text_regions` (OCR plus typed text, as for `generate_xml`) is only
/// consulted for text the structure did not place: anything that is neither
/// inside a node nor already used as a label becomes a free-standing text
/// cell, so notes written beside the diagram survive the AI version too.
pub fn generate_xml_from_structure(
    structure: &DiagramStructure,
    text_regions: &[TextRegion],
    options: &ExportOptions,
) -> Result<String, String> {
    write_document(options, |writer, cell_id| {
        let mut id_map = std::collections::HashMap::new();

        for node in &structure.nodes {
            let current_id = cell_id.to_string();
            if !node.id.is_empty() {
                id_map.insert(node.id.as_str(), current_id.clone());
            }
            let style = if node.style.trim().is_empty() {
                get_style_for_type(&node.shape_type)
            } else {
                node.style.clone()
            };

            write_shape_cell(
                writer,
                &current_id,
                "1",
                &node.label,
                &style,
                node.x,
                node.y,
                node.width.max(MIN_NODE_WIDTH),
                node.height.max(MIN_NODE_HEIGHT),
            )?;
            *cell_id += 1;
        }

        let mut dropped = 0;
        for edge in &structure.edges {
            let source = id_map.get(edge.source.as_str()).map(String::as_str);
            let target = id_map.get(edge.target.as_str()).map(String::as_str);

            // An edge draw.io can place needs each end either attached to a
            // node or pinned to a point; anything else renders as nothing.
            let placeable = (source.is_some() || edge.source_point.is_some())
                && (target.is_some() || edge.target_point.is_some());
            if !placeable {
                dropped += 1;
                continue;
            }

            let style = if edge.style.trim().is_empty() {
                StylePresets::arrow().to_string()
            } else {
                edge.style.clone()
            };

            write_edge_cell_with_points(
                writer,
                &cell_id.to_string(),
                "1",
                edge.label.as_deref().unwrap_or(""),
                &style,
                source,
                target,
                edge.source_point,
                edge.target_point,
            )?;
            *cell_id += 1;
        }
        if dropped > 0 {
            println!("[DRAWIO] Dropped {} edges with no resolvable endpoints", dropped);
        }

        let containers: Vec<Rect> = structure.nodes.iter().map(Rect::of_node).collect();
        let used_labels: Vec<&str> = structure
            .nodes
            .iter()
            .map(|n| n.label.as_str())
            .chain(structure.edges.iter().filter_map(|e| e.label.as_deref()))
            .filter(|l| !l.trim().is_empty())
            .collect();
        let orphans =
            write_orphan_text(writer, &containers, &used_labels, text_regions, cell_id)?;
        if orphans > 0 {
            println!("[DRAWIO] Wrote {} standalone text cells", orphans);
        }

        println!(
            "[DRAWIO] Structure export: {} nodes, {} edges",
            structure.nodes.len(),
            structure.edges.len() - dropped
        );
        Ok(())
    })
}

/// Minimum vertex size, shared with the detected-shape export.
const MIN_NODE_WIDTH: f64 = 80.0;
const MIN_NODE_HEIGHT: f64 = 40.0;

/// Get style string for node type
fn get_style_for_type(shape_type: &str) -> String {
    match shape_type {
        "process" | "rectangle" => StylePresets::rounded_rectangle().to_string(),
        "decision" | "diamond" => StylePresets::diamond().to_string(),
        "terminator" | "circle" | "ellipse" => StylePresets::terminator().to_string(),
        "data" | "triangle" => {
            "shape=parallelogram;whiteSpace=wrap;html=1;fillColor=#ffe6cc;strokeColor=#d79b00;"
                .to_string()
        }
        _ => StylePresets::rectangle().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_empty_xml() {
        let shapes = vec![];
        let text_regions = vec![];
        let options = ExportOptions {
            filename: "test".to_string(),
            include_grid: true,
            page_width: 800.0,
            page_height: 600.0,
            theme: "light".to_string(),
        };

        let result = generate_xml(&shapes, &text_regions, &options);
        assert!(result.is_ok());
        let xml = result.unwrap();
        assert!(xml.contains("mxfile"));
        assert!(xml.contains("mxGraphModel"));
    }

    fn text_region(id: &str, text: &str, x: f64, y: f64) -> TextRegion {
        TextRegion {
            id: id.to_string(),
            text: text.to_string(),
            bounds: crate::ocr::TextBounds {
                x,
                y,
                width: 60.0,
                height: 20.0,
            },
            confidence: 1.0,
            font_size_estimate: 14.0,
        }
    }

    fn boxed_shape(id: &str, x: f64, y: f64) -> DetectedShape {
        DetectedShape {
            id: id.to_string(),
            shape_type: crate::shapes::ShapeType::Rectangle,
            bounds: crate::shapes::ShapeBounds {
                x,
                y,
                width: 200.0,
                height: 100.0,
                rotation: 0.0,
            },
            confidence: 1.0,
            stroke_ids: vec![],
            properties: crate::shapes::ShapeProperties {
                center_x: x + 100.0,
                center_y: y + 50.0,
                radius: None,
                start_point: None,
                end_point: None,
                corner_radius: None,
                arrow_head: None,
            },
        }
    }

    fn test_options() -> ExportOptions {
        ExportOptions {
            filename: "test".to_string(),
            include_grid: true,
            page_width: 800.0,
            page_height: 600.0,
            theme: "light".to_string(),
        }
    }

    #[test]
    fn test_text_inside_a_shape_becomes_its_label() {
        let shapes = vec![boxed_shape("s1", 0.0, 0.0)];
        // Centre at (80, 60) — well inside the 200x100 box.
        let text_regions = vec![text_region("t1", "Start", 50.0, 50.0)];

        let xml = generate_xml(&shapes, &text_regions, &test_options()).unwrap();

        assert!(xml.contains("value=\"Start\""));
        // Used as a label, so it must not also appear as a standalone text cell.
        assert!(!xml.contains("strokeColor=none"));
    }

    #[test]
    fn test_text_outside_every_shape_becomes_a_standalone_cell() {
        let shapes = vec![boxed_shape("s1", 0.0, 0.0)];
        let text_regions = vec![text_region("t1", "Note", 500.0, 400.0)];

        let xml = generate_xml(&shapes, &text_regions, &test_options()).unwrap();

        assert!(xml.contains("value=\"Note\""));
        assert!(xml.contains("strokeColor=none"));
    }

    #[test]
    fn test_blank_text_is_not_exported() {
        let shapes = vec![];
        let text_regions = vec![text_region("t1", "   ", 500.0, 400.0)];

        let xml = generate_xml(&shapes, &text_regions, &test_options()).unwrap();

        assert!(!xml.contains("strokeColor=none"));
    }

    #[test]
    fn test_style_presets() {
        assert!(StylePresets::rectangle().contains("rounded=0"));
        assert!(StylePresets::diamond().contains("rhombus"));
        assert!(StylePresets::circle().contains("ellipse"));
        assert!(StylePresets::arrow().contains("endArrow=classic"));
    }

    fn node(id: &str, label: &str, x: f64, y: f64) -> DiagramNode {
        DiagramNode {
            id: id.to_string(),
            label: label.to_string(),
            shape_type: "process".to_string(),
            x,
            y,
            width: 120.0,
            height: 60.0,
            style: String::new(),
        }
    }

    fn edge(source: &str, target: &str) -> DiagramEdge {
        DiagramEdge {
            id: format!("{}-{}", source, target),
            source: source.to_string(),
            target: target.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn test_structure_export_writes_nodes_and_resolved_edges() {
        let structure = DiagramStructure {
            nodes: vec![node("a", "Start", 0.0, 0.0), node("b", "End", 0.0, 200.0)],
            edges: vec![edge("a", "b")],
            ..Default::default()
        };

        let xml = generate_xml_from_structure(&structure, &[], &test_options()).unwrap();

        assert!(xml.contains("value=\"Start\""));
        assert!(xml.contains("value=\"End\""));
        // Nodes take cell ids 2 and 3; the edge must point at those, not at
        // the structure's own ids.
        assert!(xml.contains("source=\"2\""));
        assert!(xml.contains("target=\"3\""));
        assert!(xml.contains("type=\"device\""));
    }

    #[test]
    fn test_structure_export_drops_unplaceable_edges_but_keeps_pinned_ones() {
        let dangling = DiagramEdge {
            target_point: Some((400.0, 400.0)),
            ..edge("a", "")
        };
        let structure = DiagramStructure {
            nodes: vec![node("a", "Start", 0.0, 0.0)],
            edges: vec![edge("a", "nowhere"), dangling],
            ..Default::default()
        };

        let xml = generate_xml_from_structure(&structure, &[], &test_options()).unwrap();

        assert_eq!(xml.matches("edge=\"1\"").count(), 1);
        assert!(xml.contains("targetPoint"));
    }

    #[test]
    fn test_structure_export_keeps_loose_text_but_not_used_labels() {
        let structure = DiagramStructure {
            nodes: vec![node("a", "Start", 0.0, 0.0)],
            ..Default::default()
        };
        let text = vec![
            // Inside the node: its label, not a loose cell.
            text_region("t1", "Start", 20.0, 20.0),
            // Far away but already used verbatim as a label (the model moved
            // the node): not repeated.
            text_region("t2", "Start", 600.0, 600.0),
            // Far away and unused: a free-standing note.
            text_region("t3", "Note", 600.0, 300.0),
        ];

        let xml = generate_xml_from_structure(&structure, &text, &test_options()).unwrap();

        assert_eq!(xml.matches("strokeColor=none").count(), 1);
        assert!(xml.contains("value=\"Note\""));
    }

    #[test]
    fn test_diagram_structure_serialization() {
        let structure = DiagramStructure {
            diagram_type: "flowchart".to_string(),
            nodes: vec![DiagramNode {
                id: "1".to_string(),
                label: "Start".to_string(),
                shape_type: "terminator".to_string(),
                x: 100.0,
                y: 100.0,
                width: 100.0,
                height: 50.0,
                style: "".to_string(),
            }],
            edges: vec![],
            metadata: DiagramMetadata::default(),
        };

        let json = serde_json::to_string(&structure);
        assert!(json.is_ok());
    }
}
