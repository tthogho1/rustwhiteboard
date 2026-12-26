//! Straighten one freehand stroke into clean geometry while it is drawn.
//!
//! The canvas calls this when the pen pauses at the end of a stroke. The
//! stroke is classified with the same single-stroke detector Analyze uses, and
//! a recognised shape comes back as a dense polyline tracing its clean outline.
//! The result is still an ordinary stroke — editable with every tool — and is
//! dense enough that Analyze detects it as the same shape again.

use crate::shapes::{self, DetectedShape, ShapeType};
use crate::{Point, Stroke};
use serde::Serialize;
use std::f64::consts::{PI, TAU};

/// Below this the guess is not worth replacing what the user drew.
pub const MIN_CONFIDENCE: f64 = 0.6;
/// Strokes smaller than this (canvas units) are dots or ticks, never shapes.
const MIN_SIZE: f64 = 12.0;
/// Distance between points of the traced outline, in canvas units.
const SPACING: f64 = 5.0;
const ELLIPSE_SEGMENTS: usize = 64;
/// Half-angle of the arrowhead barbs; matches `drawArrowHead` in render.ts.
const ARROW_SPREAD: f64 = PI / 7.0;
/// Constant pressure so the stroke renders at an even width.
const PRESSURE: f64 = 0.5;

#[derive(Debug, Clone, Serialize)]
pub struct Straightened {
    pub shape_type: ShapeType,
    pub confidence: f64,
    pub points: Vec<Point>,
}

/// The clean version of `stroke`, or `None` when it is not a confident,
/// straightenable shape (connectors and freeform strokes are left alone).
pub fn straighten(stroke: &Stroke) -> Option<Straightened> {
    let shape = shapes::detect_single_shape(stroke)?;
    if shape.confidence < MIN_CONFIDENCE {
        return None;
    }
    if shape.bounds.width.max(shape.bounds.height) < MIN_SIZE {
        return None;
    }

    let outline = outline_for(&shape)?;
    let timestamp = stroke.points.first().map(|p| p.timestamp).unwrap_or(0);
    let points = densify(&outline)
        .into_iter()
        .map(|(x, y)| Point {
            x,
            y,
            pressure: Some(PRESSURE),
            timestamp,
        })
        .collect();

    Some(Straightened {
        shape_type: shape.shape_type,
        confidence: shape.confidence,
        points,
    })
}

/// Corner points of the clean shape. Closed outlines repeat their first point
/// so detection reads them back as closed.
fn outline_for(shape: &DetectedShape) -> Option<Vec<(f64, f64)>> {
    let b = &shape.bounds;
    let (x, y, w, h) = (b.x, b.y, b.width, b.height);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);

    let outline = match shape.shape_type {
        ShapeType::Rectangle => closed(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]),
        ShapeType::Diamond => closed(vec![(cx, y), (x + w, cy), (cx, y + h), (x, cy)]),
        ShapeType::Triangle => closed(vec![(cx, y), (x + w, y + h), (x, y + h)]),
        ShapeType::Circle => {
            let r = (w + h) / 4.0;
            ellipse(cx, cy, r, r)
        }
        ShapeType::Ellipse => ellipse(cx, cy, w / 2.0, h / 2.0),
        ShapeType::Line => {
            let (start, end) = endpoints(shape)?;
            vec![start, end]
        }
        ShapeType::Arrow => {
            let (start, end) = endpoints(shape)?;
            let (dx, dy) = (end.0 - start.0, end.1 - start.1);
            let length = (dx * dx + dy * dy).sqrt();
            if length == 0.0 {
                return None;
            }
            // The head follows the shaft through one barb and across to the
            // other — the shortest path that draws both and keeps the stroke
            // straight enough to be detected as an arrow again.
            let head = (length * 0.15).clamp(8.0, 20.0);
            let angle = dy.atan2(dx);
            let barb = |a: f64| (end.0 - head * a.cos(), end.1 - head * a.sin());
            vec![start, end, barb(angle - ARROW_SPREAD), barb(angle + ARROW_SPREAD)]
        }
        ShapeType::Connector | ShapeType::Freeform => return None,
    };
    Some(outline)
}

fn endpoints(shape: &DetectedShape) -> Option<((f64, f64), (f64, f64))> {
    Some((shape.properties.start_point?, shape.properties.end_point?))
}

fn closed(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<(f64, f64)> {
    closed(
        (0..ELLIPSE_SEGMENTS)
            .map(|i| {
                let t = i as f64 / ELLIPSE_SEGMENTS as f64 * TAU;
                (cx + rx * t.cos(), cy + ry * t.sin())
            })
            .collect(),
    )
}

/// Fill in each segment so no two points are more than `SPACING` apart.
/// Detection smooths and simplifies, and needs real point density for both.
fn densify(corners: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for pair in corners.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let steps = (length / SPACING).ceil().max(1.0) as usize;
        for i in 0..steps {
            let t = i as f64 / steps as f64;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    if let Some(&last) = corners.last() {
        out.push(last);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A freehand-ish stroke through `corners`: densified, with a small
    /// deterministic wobble so the detector has to do real work.
    fn wobbly(corners: &[(f64, f64)]) -> Stroke {
        let points = densify(corners)
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| Point {
                x: x + (i as f64 * 1.7).sin() * 1.5,
                y: y + (i as f64 * 2.3).cos() * 1.5,
                pressure: None,
                timestamp: i as u64,
            })
            .collect();
        Stroke {
            id: "s".to_string(),
            points,
            color: "#000000".to_string(),
            width: 2.0,
            tool: "pen".to_string(),
        }
    }

    fn as_stroke(points: Vec<Point>) -> Stroke {
        Stroke {
            id: "clean".to_string(),
            points,
            color: "#000000".to_string(),
            width: 2.0,
            tool: "pen".to_string(),
        }
    }

    /// Straightening must be stable: the clean stroke is detected as the same
    /// shape, so a later Analyze agrees with what the user saw snap in.
    fn assert_round_trips(drawn: &Stroke, expected: ShapeType) -> Straightened {
        let result = straighten(drawn).expect("stroke should straighten");
        assert_eq!(result.shape_type, expected);

        let again = shapes::detect_single_shape(&as_stroke(result.points.clone()))
            .expect("clean stroke should be detected");
        assert_eq!(again.shape_type, expected, "clean stroke re-detected differently");
        result
    }

    #[test]
    fn test_rectangle_straightens_to_its_bounds() {
        let drawn = wobbly(&[(0.0, 0.0), (200.0, 0.0), (200.0, 120.0), (0.0, 120.0), (0.0, 0.0)]);
        let result = assert_round_trips(&drawn, ShapeType::Rectangle);

        // Every point sits on the box outline.
        let xs: Vec<f64> = result.points.iter().map(|p| p.x).collect();
        let ys: Vec<f64> = result.points.iter().map(|p| p.y).collect();
        let (min_x, max_x) = (xs.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max));
        let (min_y, max_y) = (ys.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MIN, f64::max));
        for p in &result.points {
            let on_edge = (p.x - min_x).abs() < 1e-6
                || (p.x - max_x).abs() < 1e-6
                || (p.y - min_y).abs() < 1e-6
                || (p.y - max_y).abs() < 1e-6;
            assert!(on_edge, "({}, {}) is not on the outline", p.x, p.y);
        }
    }

    #[test]
    fn test_circle_straightens_to_a_circle() {
        let corners: Vec<(f64, f64)> = (0..=40)
            .map(|i| {
                let t = i as f64 / 40.0 * TAU;
                (100.0 + 60.0 * t.cos(), 100.0 + 60.0 * t.sin())
            })
            .collect();
        let result = assert_round_trips(&wobbly(&corners), ShapeType::Circle);

        // Equal radius everywhere.
        let (cx, cy) = (
            result.points.iter().map(|p| p.x).sum::<f64>() / result.points.len() as f64,
            result.points.iter().map(|p| p.y).sum::<f64>() / result.points.len() as f64,
        );
        let radii: Vec<f64> = result
            .points
            .iter()
            .map(|p| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt())
            .collect();
        let spread = radii.iter().cloned().fold(f64::MIN, f64::max)
            - radii.iter().cloned().fold(f64::MAX, f64::min);
        assert!(spread < 3.0, "radius varies by {}", spread);
    }

    #[test]
    fn test_ellipse_stays_an_ellipse() {
        let corners: Vec<(f64, f64)> = (0..=40)
            .map(|i| {
                let t = i as f64 / 40.0 * TAU;
                (150.0 + 110.0 * t.cos(), 80.0 + 45.0 * t.sin())
            })
            .collect();
        assert_round_trips(&wobbly(&corners), ShapeType::Ellipse);
    }

    #[test]
    fn test_diamond_round_trips() {
        let drawn = wobbly(&[(100.0, 0.0), (200.0, 80.0), (100.0, 160.0), (0.0, 80.0), (100.0, 0.0)]);
        assert_round_trips(&drawn, ShapeType::Diamond);
    }

    #[test]
    fn test_triangle_round_trips() {
        let drawn = wobbly(&[(100.0, 0.0), (200.0, 160.0), (0.0, 160.0), (100.0, 0.0)]);
        assert_round_trips(&drawn, ShapeType::Triangle);
    }

    #[test]
    fn test_line_straightens_between_its_endpoints() {
        let drawn = wobbly(&[(10.0, 10.0), (210.0, 60.0)]);
        let result = assert_round_trips(&drawn, ShapeType::Line);

        let first = result.points.first().unwrap();
        let last = result.points.last().unwrap();
        assert_eq!((first.x, first.y), (drawn.points[0].x, drawn.points[0].y));
        let end = drawn.points.last().unwrap();
        assert_eq!((last.x, last.y), (end.x, end.y));
    }

    #[test]
    fn test_arrow_keeps_its_head() {
        // Shaft, then a barb flicked back from the tip.
        let drawn = wobbly(&[(0.0, 0.0), (200.0, 0.0), (185.0, -12.0)]);
        assert_round_trips(&drawn, ShapeType::Arrow);
    }

    #[test]
    fn test_tiny_and_unshaped_strokes_are_left_alone() {
        let dot = wobbly(&[(0.0, 0.0), (4.0, 3.0)]);
        assert!(straighten(&dot).is_none());

        // An open zig-zag is a connector: nothing clean to snap to.
        let zigzag = wobbly(&[(0.0, 0.0), (60.0, 80.0), (120.0, 0.0), (180.0, 80.0)]);
        assert!(straighten(&zigzag).is_none());
    }

    #[test]
    fn test_points_are_evenly_dense() {
        let pts = densify(&[(0.0, 0.0), (100.0, 0.0)]);
        assert_eq!(pts.len(), 21);
        assert!(pts.windows(2).all(|w| (w[1].0 - w[0].0) <= SPACING + 1e-9));
    }
}
