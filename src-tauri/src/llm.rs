//! LLM (Large Language Model) integration module
//! 
//! Provides diagram enhancement and formatting using local LLM inference
//! or optional Ollama API integration.

use crate::drawio::DiagramStructure;
use crate::ocr::TextRegion;
use crate::shapes::DetectedShape;
use serde::{Deserialize, Serialize};

/// LLM configuration options
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub backend: LlmBackend,
    pub model_path: Option<String>,
    pub model_name: String,
    pub temperature: f32,
    pub max_tokens: usize,
    pub context_size: usize,
    pub ollama_url: Option<String>,
    pub api_key: Option<String>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            backend: LlmBackend::Builtin,
            model_path: None,
            model_name: "llama3-8b-q4".to_string(),
            temperature: 0.7,
            max_tokens: 2048,
            context_size: 4096,
            ollama_url: Some("http://localhost:11434".to_string()),
            api_key: None,
        }
    }
}

/// LLM backend options
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LlmBackend {
    Builtin,   // Built-in rule-based processing
    Local,     // Local GGUF model via llm crate
    Ollama,    // Ollama API
    OpenAI,    // OpenAI API (GPT-4, etc.)
    Disabled,  // No LLM processing
}

/// LLM inference result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponse {
    pub content: String,
    pub tokens_used: usize,
    pub processing_time_ms: u64,
}

/// Enhance diagram structure using LLM
pub async fn enhance_diagram(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    prompt: &str,
    config: &LlmConfig,
) -> Result<DiagramStructure, String> {
    // Build context from detected elements
    let context = build_diagram_context(shapes, text_regions);
    
    match config.backend {
        LlmBackend::Builtin => {
            // Use built-in rule-based enhancement
            enhance_with_rules(shapes, text_regions, &context)
                .map(|s| with_generator(s, "builtin"))
        }
        LlmBackend::Local => {
            // Use local GGUF model
            enhance_with_local_llm(shapes, text_regions, prompt, &context, config).await
        }
        LlmBackend::Ollama => {
            // Use Ollama API
            #[cfg(feature = "ollama")]
            {
                enhance_with_ollama(shapes, text_regions, prompt, &context, config).await
            }
            #[cfg(not(feature = "ollama"))]
            {
                Err("Ollama feature not enabled".to_string())
            }
        }
        LlmBackend::OpenAI => {
            // Use OpenAI API
            #[cfg(feature = "openai")]
            {
                enhance_with_openai(shapes, text_regions, prompt, &context, config).await
            }
            #[cfg(not(feature = "openai"))]
            {
                Err("OpenAI feature not enabled. Rebuild with --features openai".to_string())
            }
        }
        LlmBackend::Disabled => {
            // Return basic structure without enhancement
            Ok(with_generator(create_basic_structure(shapes, text_regions), "disabled"))
        }
    }
}

/// Build context string from detected elements
fn build_diagram_context(shapes: &[DetectedShape], text_regions: &[TextRegion]) -> String {
    let mut context = String::new();
    
    context.push_str("Detected shapes:\n");
    for (i, shape) in shapes.iter().enumerate() {
        context.push_str(&format!(
            "  {}. {:?} at ({:.0}, {:.0}) size {:.0}x{:.0} (confidence: {:.2})\n",
            i + 1,
            shape.shape_type,
            shape.bounds.x,
            shape.bounds.y,
            shape.bounds.width,
            shape.bounds.height,
            shape.confidence
        ));
    }
    
    context.push_str("\nDetected text:\n");
    for (i, text) in text_regions.iter().enumerate() {
        context.push_str(&format!(
            "  {}. \"{}\" at ({:.0}, {:.0}) (confidence: {:.2})\n",
            i + 1,
            text.text,
            text.bounds.x,
            text.bounds.y,
            text.confidence
        ));
    }
    
    context
}

/// Rule-based diagram enhancement
fn enhance_with_rules(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    _context: &str,
) -> Result<DiagramStructure, String> {
    let mut structure = DiagramStructure {
        diagram_type: detect_diagram_type(shapes, text_regions),
        nodes: Vec::new(),
        edges: Vec::new(),
        metadata: DiagramMetadata::default(),
    };

    // Convert shapes to nodes
    for shape in shapes {
        if is_container_shape(&shape.shape_type) {
            let label = find_text_for_shape(shape, text_regions)
                .unwrap_or_else(|| "".to_string());
            
            structure.nodes.push(DiagramNode {
                id: shape.id.clone(),
                label,
                shape_type: map_shape_to_diagram_type(&shape.shape_type),
                x: shape.bounds.x,
                y: shape.bounds.y,
                width: shape.bounds.width.max(80.0),
                height: shape.bounds.height.max(40.0),
                style: get_default_style(&shape.shape_type),
            });
        }
    }

    // Convert arrows/lines to edges
    for shape in shapes {
        if is_connector_shape(&shape.shape_type) {
            if let (Some(start), Some(end)) = (
                &shape.properties.start_point,
                &shape.properties.end_point,
            ) {
                // Find connected nodes
                let source = find_node_at_point(&structure.nodes, *start);
                let target = find_node_at_point(&structure.nodes, *end);
                
                structure.edges.push(DiagramEdge {
                    id: shape.id.clone(),
                    source: source.unwrap_or_default(),
                    target: target.unwrap_or_default(),
                    label: None,
                    style: get_edge_style(&shape.shape_type),
                    // Keeps a connector that touches no node drawable.
                    source_point: Some(*start),
                    target_point: Some(*end),
                });
            }
        }
    }

    // Apply layout improvements
    improve_layout(&mut structure);

    Ok(structure)
}

/// Enhance diagram using local LLM
async fn enhance_with_local_llm(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    prompt: &str,
    context: &str,
    _config: &LlmConfig,
) -> Result<DiagramStructure, String> {
    // For now, fall back to rule-based enhancement
    // Full LLM integration would require loading GGUF model
    log::info!("Local LLM requested but falling back to rules");
    log::info!("Prompt: {}", prompt);
    log::info!("Context: {}", context);
    
    // In a full implementation, this would:
    // 1. Load the GGUF model if not already loaded
    // 2. Create a prompt combining the user prompt and context
    // 3. Run inference to get structured output
    // 4. Parse the LLM output into DiagramStructure
    
    enhance_with_rules(shapes, text_regions, context)
        .map(|s| with_generator(s, "rules-fallback"))
}

/// Enhance diagram using Ollama API
#[cfg(feature = "ollama")]
async fn enhance_with_ollama(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    prompt: &str,
    context: &str,
    config: &LlmConfig,
) -> Result<DiagramStructure, String> {
    let url = config.ollama_url.as_ref()
        .ok_or("Ollama URL not configured")?;
    
    let full_prompt = format!(
        "{}\n\nContext:\n{}\n\nUser request: {}\n\nRespond with a JSON structure describing the diagram.",
        SYSTEM_PROMPT,
        context,
        prompt
    );

    let client = reqwest::Client::new();
    let response = client
        .post(format!("{}/api/generate", url))
        .json(&serde_json::json!({
            "model": config.model_name,
            "prompt": full_prompt,
            "stream": false,
            "options": {
                "temperature": config.temperature,
                "num_predict": config.max_tokens
            }
        }))
        .send()
        .await
        .map_err(|e| format!("Ollama request failed: {}", e))?;

    let result: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse Ollama response: {}", e))?;

    let content = result["response"]
        .as_str()
        .ok_or("No response content")?;

    // Try to parse as JSON, fall back to rules if parsing fails
    parse_llm_output(content, shapes, text_regions)
        .map(|s| with_generator(s, "ollama"))
        .or_else(|e| {
            log::warn!("Failed to parse Ollama output: {}. Falling back to rules.", e);
            enhance_with_rules(shapes, text_regions, context)
                .map(|s| with_generator(s, "rules-fallback"))
        })
}

/// Enhance diagram using OpenAI API (GPT-4, etc.)
#[cfg(feature = "openai")]
async fn enhance_with_openai(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
    prompt: &str,
    context: &str,
    config: &LlmConfig,
) -> Result<DiagramStructure, String> {
    let (api_key, model) = openai_credentials(config)?;
    log::info!("Calling OpenAI API with model: {}", model);

    let body = serde_json::json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": SYSTEM_PROMPT
            },
            {
                "role": "user",
                "content": format!(
                    "Diagram context:\n{}\n\nUser request: {}",
                    context,
                    if prompt.is_empty() { "Enhance this diagram" } else { prompt }
                )
            }
        ],
        "temperature": config.temperature,
        "max_tokens": config.max_tokens,
        "response_format": { "type": "json_object" }
    });
    let content = openai_chat(api_key, &body).await?;
    let content = content.as_str();
    log::info!("OpenAI response received ({} chars)", content.len());

    // Try to parse the JSON response into DiagramStructure;
    // fall back to rule-based if parsing fails
    parse_llm_output(content, shapes, text_regions)
        .map(|s| with_generator(s, "openai"))
        .or_else(|e| {
            log::warn!("Failed to parse OpenAI output: {}. Falling back to rules.", e);
            enhance_with_rules(shapes, text_regions, context)
                .map(|s| with_generator(s, "rules-fallback"))
        })
}

/// The API key and model to use for an OpenAI call.
#[cfg(feature = "openai")]
fn openai_credentials(config: &LlmConfig) -> Result<(&str, &str), String> {
    let api_key = config
        .api_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .ok_or("OpenAI API key not configured. Open ⚙️, enter the key and click Apply.")?;
    let model = if config.model_name.is_empty() { "gpt-4o" } else { &config.model_name };
    Ok((api_key, model))
}

/// POST a chat-completions request and return the first choice's text.
#[cfg(feature = "openai")]
async fn openai_chat(api_key: &str, body: &serde_json::Value) -> Result<String, String> {
    let client = reqwest::Client::new();
    let response = client
        .post("https://api.openai.com/v1/chat/completions")
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Content-Type", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|e| format!("OpenAI request failed: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        let error_body = response.text().await.unwrap_or_default();
        return Err(format!("OpenAI API error ({}): {}", status, error_body));
    }

    let result: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse OpenAI response: {}", e))?;

    result["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "No response content from OpenAI".to_string())
}

// ---------------------------------------------------------------------------
// Handwriting recognition (vision)
// ---------------------------------------------------------------------------

/// A piece of text a vision model read off the image, in that image's pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct RecognizedText {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const VISION_PROMPT: &str = r#"You read handwriting on a whiteboard sketch of a diagram.
List every piece of handwritten text: words, labels, numbers. Ignore the drawn shapes,
lines and arrows themselves, and do not describe the picture.
Words that form one label (for example the text inside one box) are ONE item.
For each item give a tight bounding box in pixels of the image you were given, with the
origin at the top-left corner.
Respond with ONE JSON object and nothing else:
{"texts": [{"text": "Start", "x": 120, "y": 40, "width": 80, "height": 30}]}
If there is no text, respond {"texts": []}."#;

/// Read the handwriting in a PNG with a vision model.
///
/// Only OpenAI is wired up: it is the backend whose default model (gpt-4o)
/// takes images. `image` may be a data URL or bare base64.
pub async fn recognize_handwriting(
    image: &str,
    width: u32,
    height: u32,
    config: &LlmConfig,
) -> Result<Vec<RecognizedText>, String> {
    if config.backend != LlmBackend::OpenAI {
        return Err(
            "Reading handwriting needs the OpenAI backend. Open ⚙️, pick OpenAI, enter \
             the key and click Apply — or untick \"Read handwriting with AI\"."
                .to_string(),
        );
    }

    #[cfg(feature = "openai")]
    {
        let (api_key, model) = openai_credentials(config)?;
        let url = if image.starts_with("data:") {
            image.to_string()
        } else {
            format!("data:image/png;base64,{}", image)
        };

        let body = serde_json::json!({
            "model": model,
            "messages": [
                { "role": "system", "content": VISION_PROMPT },
                {
                    "role": "user",
                    "content": [
                        {
                            "type": "text",
                            "text": format!("The image is {} x {} pixels.", width, height)
                        },
                        { "type": "image_url", "image_url": { "url": url, "detail": "high" } }
                    ]
                }
            ],
            // Transcription, not creativity.
            "temperature": 0,
            "max_tokens": config.max_tokens,
            "response_format": { "type": "json_object" }
        });

        log::info!("Reading handwriting with OpenAI model {}", model);
        let content = openai_chat(api_key, &body).await?;
        parse_recognized_text(&content, width as f64, height as f64)
    }
    #[cfg(not(feature = "openai"))]
    {
        let _ = (image, width, height);
        Err("OpenAI feature not enabled. Rebuild with --features openai".to_string())
    }
}

/// Parse the vision model's answer, keeping only items that can be placed:
/// non-blank text with a box that overlaps the image. Boxes are clamped to it.
#[cfg_attr(not(feature = "openai"), allow(dead_code))]
fn parse_recognized_text(
    content: &str,
    img_width: f64,
    img_height: f64,
) -> Result<Vec<RecognizedText>, String> {
    #[derive(Deserialize)]
    struct Item {
        #[serde(default)]
        text: String,
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        height: f64,
    }
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default, alias = "items", alias = "text_regions")]
        texts: Vec<Item>,
    }

    let start = content.find('{').ok_or("No JSON object in vision output")?;
    let end = content.rfind('}').ok_or("No JSON object in vision output")?;
    if end < start {
        return Err("No JSON object in vision output".to_string());
    }
    let reply: Reply = serde_json::from_str(&content[start..=end])
        .map_err(|e| format!("Vision output is not a text list: {}", e))?;

    Ok(reply
        .texts
        .into_iter()
        .filter_map(|item| {
            let text = item.text.trim().to_string();
            let finite = [item.x, item.y, item.width, item.height].iter().all(|v| v.is_finite());
            if text.is_empty() || !finite {
                return None;
            }
            let x0 = item.x.clamp(0.0, img_width);
            let y0 = item.y.clamp(0.0, img_height);
            let x1 = (item.x + item.width.max(0.0)).clamp(0.0, img_width);
            let y1 = (item.y + item.height.max(0.0)).clamp(0.0, img_height);
            if x1 <= x0 || y1 <= y0 {
                return None;
            }
            Some(RecognizedText { text, x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
        })
        .collect())
}

/// System prompt for diagram enhancement.
///
/// The JSON shape spelled out here is exactly `drawio::DiagramStructure`, which
/// the answer is deserialized into and then written to the .drawio file — so
/// keep the two in step.
const SYSTEM_PROMPT: &str = r#"You are an expert at converting hand-drawn diagrams into structured formats.
Given the detected shapes and text, create a clean, organized diagram structure.

Rules:
1. Rectangles with text are process nodes
2. Diamonds are decision nodes (yes/no branches)
3. Circles/ovals at start/end are terminal nodes
4. Arrows indicate flow direction
5. Group related elements
6. Maintain logical flow (typically top-to-bottom or left-to-right)
7. Keep the canvas coordinate system you were given (pixels, origin top-left);
   you may move nodes to align them, but keep them near where they were drawn.

Respond with ONE JSON object and nothing else, in exactly this shape:
{
  "diagram_type": "flowchart",
  "nodes": [
    {"id": "n1", "label": "Start", "shape_type": "terminator",
     "x": 100, "y": 40, "width": 120, "height": 60}
  ],
  "edges": [
    {"id": "e1", "source": "n1", "target": "n2", "label": null}
  ]
}
shape_type is one of: process, decision, terminator, data, rectangle, diamond, ellipse, circle, triangle.
Every edge's source and target must be the id of a node in "nodes"."#;

/// Parse LLM output into diagram structure.
///
/// Accepts the JSON anywhere in the reply (models like to wrap it in prose or
/// a code fence), then repairs what can be repaired: missing or duplicate ids,
/// undersized nodes, edges pointing at nodes that do not exist. An answer with
/// no usable nodes for a canvas that has shapes is an error, so the caller
/// falls back to the rules instead of exporting an empty diagram.
fn parse_llm_output(
    content: &str,
    shapes: &[DetectedShape],
    _text_regions: &[TextRegion],
) -> Result<DiagramStructure, String> {
    let json_start = content.find('{');
    let json_end = content.rfind('}');

    let (start, end) = match (json_start, json_end) {
        (Some(start), Some(end)) if start < end => (start, end),
        _ => return Err("No JSON object in LLM output".to_string()),
    };

    let mut structure = serde_json::from_str::<DiagramStructure>(&content[start..=end])
        .map_err(|e| format!("LLM output is not a diagram structure: {}", e))?;

    sanitize_structure(&mut structure);

    if structure.nodes.is_empty() && shapes.iter().any(|s| is_container_shape(&s.shape_type)) {
        return Err("LLM output has no nodes".to_string());
    }

    Ok(structure)
}

/// Make a model-supplied structure safe to export.
fn sanitize_structure(structure: &mut DiagramStructure) {
    use std::collections::HashSet;

    let mut seen = HashSet::new();
    for (i, node) in structure.nodes.iter_mut().enumerate() {
        if node.id.trim().is_empty() || !seen.insert(node.id.clone()) {
            node.id = format!("node-{}", i + 1);
            seen.insert(node.id.clone());
        }
        if !node.x.is_finite() {
            node.x = 0.0;
        }
        if !node.y.is_finite() {
            node.y = 0.0;
        }
        if !node.width.is_finite() || node.width < 80.0 {
            node.width = 80.0;
        }
        if !node.height.is_finite() || node.height < 40.0 {
            node.height = 40.0;
        }
    }

    // Model edges carry no geometry, so one whose ends name no node cannot be
    // placed at all.
    let node_ids: HashSet<String> = structure.nodes.iter().map(|n| n.id.clone()).collect();
    structure
        .edges
        .retain(|e| node_ids.contains(&e.source) && node_ids.contains(&e.target));

    let mut seen = HashSet::new();
    for (i, edge) in structure.edges.iter_mut().enumerate() {
        if edge.id.trim().is_empty() || !seen.insert(edge.id.clone()) {
            edge.id = format!("edge-{}", i + 1);
            seen.insert(edge.id.clone());
        }
    }

    if structure.diagram_type.trim().is_empty() {
        structure.diagram_type = "generic".to_string();
    }
}

/// Record which backend produced a structure.
fn with_generator(mut structure: DiagramStructure, generator: &str) -> DiagramStructure {
    structure.metadata.generator = Some(generator.to_string());
    structure
}

/// Create basic structure without enhancement
fn create_basic_structure(
    shapes: &[DetectedShape],
    text_regions: &[TextRegion],
) -> DiagramStructure {
    let mut structure = DiagramStructure {
        diagram_type: "generic".to_string(),
        nodes: Vec::new(),
        edges: Vec::new(),
        metadata: DiagramMetadata::default(),
    };

    for shape in shapes {
        if is_container_shape(&shape.shape_type) {
            let label = find_text_for_shape(shape, text_regions)
                .unwrap_or_default();
            
            structure.nodes.push(DiagramNode {
                id: shape.id.clone(),
                label,
                shape_type: format!("{:?}", shape.shape_type).to_lowercase(),
                x: shape.bounds.x,
                y: shape.bounds.y,
                width: shape.bounds.width,
                height: shape.bounds.height,
                style: String::new(),
            });
        }
    }

    structure
}

/// Detect overall diagram type
fn detect_diagram_type(shapes: &[DetectedShape], text_regions: &[TextRegion]) -> String {
    use crate::shapes::ShapeType;
    
    let has_diamonds = shapes.iter().any(|s| s.shape_type == ShapeType::Diamond);
    let has_arrows = shapes.iter().any(|s| s.shape_type == ShapeType::Arrow);
    let has_rectangles = shapes.iter().any(|s| s.shape_type == ShapeType::Rectangle);
    
    let text_lower: String = text_regions
        .iter()
        .map(|t| t.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    
    if has_diamonds && has_arrows {
        "flowchart".to_string()
    } else if text_lower.contains("class") || text_lower.contains("interface") {
        "uml_class".to_string()
    } else if has_rectangles && has_arrows {
        "block_diagram".to_string()
    } else {
        "generic".to_string()
    }
}

/// Check if shape type is a container (can hold content)
fn is_container_shape(shape_type: &crate::shapes::ShapeType) -> bool {
    use crate::shapes::ShapeType;
    matches!(
        shape_type,
        ShapeType::Rectangle
            | ShapeType::Circle
            | ShapeType::Ellipse
            | ShapeType::Diamond
            | ShapeType::Triangle
    )
}

/// Check if shape type is a connector
fn is_connector_shape(shape_type: &crate::shapes::ShapeType) -> bool {
    use crate::shapes::ShapeType;
    matches!(
        shape_type,
        ShapeType::Arrow | ShapeType::Line | ShapeType::Connector
    )
}

/// Map shape type to diagram node type
fn map_shape_to_diagram_type(shape_type: &crate::shapes::ShapeType) -> String {
    use crate::shapes::ShapeType;
    match shape_type {
        ShapeType::Rectangle => "process".to_string(),
        ShapeType::Diamond => "decision".to_string(),
        ShapeType::Circle | ShapeType::Ellipse => "terminator".to_string(),
        ShapeType::Triangle => "data".to_string(),
        _ => "shape".to_string(),
    }
}

/// Get default style for shape
fn get_default_style(shape_type: &crate::shapes::ShapeType) -> String {
    use crate::shapes::ShapeType;
    match shape_type {
        ShapeType::Rectangle => "rounded=0;whiteSpace=wrap;html=1;".to_string(),
        ShapeType::Diamond => "rhombus;whiteSpace=wrap;html=1;".to_string(),
        ShapeType::Circle => "ellipse;whiteSpace=wrap;html=1;aspect=fixed;".to_string(),
        ShapeType::Ellipse => "ellipse;whiteSpace=wrap;html=1;".to_string(),
        _ => "whiteSpace=wrap;html=1;".to_string(),
    }
}

/// Get edge style based on shape type
fn get_edge_style(shape_type: &crate::shapes::ShapeType) -> String {
    use crate::shapes::ShapeType;
    match shape_type {
        ShapeType::Arrow => {
            "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;html=1;endArrow=classic;".to_string()
        }
        ShapeType::Line => {
            "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;html=1;endArrow=none;".to_string()
        }
        _ => "edgeStyle=orthogonalEdgeStyle;html=1;".to_string(),
    }
}

/// Find text that belongs to a shape
fn find_text_for_shape(shape: &DetectedShape, text_regions: &[TextRegion]) -> Option<String> {
    // Find text regions that overlap with the shape bounds
    let mut matching_texts = Vec::new();
    
    for text in text_regions {
        if bounds_overlap(&shape.bounds, &text.bounds) {
            matching_texts.push(text.text.clone());
        }
    }
    
    if matching_texts.is_empty() {
        None
    } else {
        Some(matching_texts.join(" "))
    }
}

/// Check if two bounds overlap
fn bounds_overlap(shape_bounds: &crate::shapes::ShapeBounds, text_bounds: &crate::ocr::TextBounds) -> bool {
    let s_left = shape_bounds.x;
    let s_right = shape_bounds.x + shape_bounds.width;
    let s_top = shape_bounds.y;
    let s_bottom = shape_bounds.y + shape_bounds.height;
    
    let t_left = text_bounds.x;
    let t_right = text_bounds.x + text_bounds.width;
    let t_top = text_bounds.y;
    let t_bottom = text_bounds.y + text_bounds.height;
    
    s_left < t_right && s_right > t_left && s_top < t_bottom && s_bottom > t_top
}

/// Find node at a given point
fn find_node_at_point(nodes: &[DiagramNode], point: (f64, f64)) -> Option<String> {
    for node in nodes {
        if point.0 >= node.x
            && point.0 <= node.x + node.width
            && point.1 >= node.y
            && point.1 <= node.y + node.height
        {
            return Some(node.id.clone());
        }
    }
    
    // Find nearest node within threshold
    let threshold = 50.0;
    let mut nearest: Option<(String, f64)> = None;
    
    for node in nodes {
        let center_x = node.x + node.width / 2.0;
        let center_y = node.y + node.height / 2.0;
        let dist = ((point.0 - center_x).powi(2) + (point.1 - center_y).powi(2)).sqrt();
        
        if dist < threshold {
            if nearest.is_none() || dist < nearest.as_ref().unwrap().1 {
                nearest = Some((node.id.clone(), dist));
            }
        }
    }
    
    nearest.map(|(id, _)| id)
}

/// Improve layout by aligning and spacing elements
fn improve_layout(structure: &mut DiagramStructure) {
    if structure.nodes.is_empty() {
        return;
    }
    
    // Grid alignment
    let grid_size = 20.0;
    
    for node in &mut structure.nodes {
        node.x = (node.x / grid_size).round() * grid_size;
        node.y = (node.y / grid_size).round() * grid_size;
        node.width = (node.width / grid_size).round() * grid_size;
        node.height = (node.height / grid_size).round() * grid_size;
        
        // Ensure minimum size
        node.width = node.width.max(80.0);
        node.height = node.height.max(40.0);
    }
}

// Re-export types from drawio module
pub use crate::drawio::{DiagramMetadata, DiagramNode, DiagramEdge};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_llm_config_default() {
        let config = LlmConfig::default();
        assert_eq!(config.backend, LlmBackend::Builtin);
        assert_eq!(config.temperature, 0.7);
    }

    #[test]
    fn test_build_context() {
        let shapes = vec![];
        let text_regions = vec![];
        let context = build_diagram_context(&shapes, &text_regions);
        assert!(context.contains("Detected shapes:"));
        assert!(context.contains("Detected text:"));
    }

    #[test]
    fn test_is_container_shape() {
        use crate::shapes::ShapeType;
        assert!(is_container_shape(&ShapeType::Rectangle));
        assert!(is_container_shape(&ShapeType::Circle));
        assert!(!is_container_shape(&ShapeType::Arrow));
    }

    #[test]
    fn test_parse_accepts_type_alias_and_missing_fields() {
        let reply = r#"Here you go:
```json
{"nodes": [
   {"id": "a", "label": "Start", "type": "terminator", "x": 10, "y": 10, "width": 20, "height": 20},
   {"id": "b", "label": "Work", "type": "process", "x": 10, "y": 120}
 ],
 "edges": [{"from": "a", "to": "b"}, {"source": "a", "target": "missing"}]}
```"#;
        let s = parse_llm_output(reply, &[], &[]).unwrap();

        assert_eq!(s.nodes.len(), 2);
        assert_eq!(s.nodes[0].shape_type, "terminator");
        // Undersized and missing sizes are clamped to the export minimum.
        assert_eq!(s.nodes[0].width, 80.0);
        assert_eq!(s.nodes[1].height, 40.0);
        // The edge to a node that does not exist is dropped; the other gets an id.
        assert_eq!(s.edges.len(), 1);
        assert_eq!(s.edges[0].source, "a");
        assert!(!s.edges[0].id.is_empty());
        assert_eq!(s.diagram_type, "generic");
    }

    #[test]
    fn test_parse_rejects_non_json() {
        assert!(parse_llm_output("Sorry, I can't help with that.", &[], &[]).is_err());
    }

    #[test]
    fn test_duplicate_node_ids_are_made_unique() {
        let reply = r#"{"nodes": [{"id": "x", "label": "A"}, {"id": "x", "label": "B"}]}"#;
        let s = parse_llm_output(reply, &[], &[]).unwrap();
        assert_ne!(s.nodes[0].id, s.nodes[1].id);
    }

    #[tokio::test]
    async fn test_builtin_backend_is_tagged() {
        let s = enhance_diagram(&[], &[], "", &LlmConfig::default()).await.unwrap();
        assert_eq!(s.metadata.generator.as_deref(), Some("builtin"));
    }

    #[test]
    fn test_vision_reply_is_parsed_and_clamped() {
        let reply = r#"{"texts": [
            {"text": " Start ", "x": 10, "y": 20, "width": 50, "height": 15},
            {"text": "edge", "x": 180, "y": 90, "width": 100, "height": 30},
            {"text": "", "x": 0, "y": 0, "width": 10, "height": 10},
            {"text": "off-image", "x": 500, "y": 500, "width": 10, "height": 10},
            {"text": "no box"}
        ]}"#;
        let items = parse_recognized_text(reply, 200.0, 100.0).unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].text, "Start");
        assert_eq!((items[0].x, items[0].y, items[0].width), (10.0, 20.0, 50.0));
        // Clamped to the 200x100 image.
        assert_eq!((items[1].width, items[1].height), (20.0, 10.0));
    }

    #[test]
    fn test_vision_reply_without_text_is_empty_not_an_error() {
        assert!(parse_recognized_text(r#"{"texts": []}"#, 10.0, 10.0).unwrap().is_empty());
        assert!(parse_recognized_text("I see a diagram.", 10.0, 10.0).is_err());
    }

    #[tokio::test]
    async fn test_vision_needs_openai_backend() {
        let err = recognize_handwriting("", 1, 1, &LlmConfig::default()).await.unwrap_err();
        assert!(err.contains("OpenAI backend"));
    }

    #[test]
    fn test_is_connector_shape() {
        use crate::shapes::ShapeType;
        assert!(is_connector_shape(&ShapeType::Arrow));
        assert!(is_connector_shape(&ShapeType::Line));
        assert!(!is_connector_shape(&ShapeType::Rectangle));
    }
}
