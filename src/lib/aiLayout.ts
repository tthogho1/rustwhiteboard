import type {
  DiagramEdge,
  DiagramNode,
  DiagramStructure,
  TextAnnotation,
  TextRegion,
} from '../store';
import type { Rect } from './geometry';

/**
 * Geometry for the AI layout view: what `generate_xml_from_structure` will put
 * in the .drawio file, in canvas coordinates. Pure data, shared by the canvas
 * (`render.ts`) and the SVG export (`svg.ts`) so the two cannot drift.
 *
 * The rules here mirror `src-tauri/src/drawio.rs` — the 80x40 minimum node
 * size, `get_style_for_type`, dropping edges with an unplaceable end, and the
 * loose-text rule of `write_orphan_text` — so keep them in step with it.
 */

/** Mirrors `MIN_NODE_WIDTH` / `MIN_NODE_HEIGHT` in drawio.rs. */
const MIN_NODE_WIDTH = 80;
const MIN_NODE_HEIGHT = 40;
/** Mirrors `LABEL_MARGIN` in drawio.rs. */
const LABEL_MARGIN = 20;
/** draw.io's default label size, in canvas units. */
export const AI_LABEL_FONT_SIZE = 12;

export type NodeKind = 'rect' | 'rounded' | 'diamond' | 'ellipse' | 'triangle' | 'parallelogram';

export interface LaidOutNode {
  id: string;
  label: string;
  rect: Rect;
  kind: NodeKind;
  /** From the style's fillColor / strokeColor; undefined means theme default. */
  fill?: string;
  stroke?: string;
}

export interface LaidOutEdge {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  label: string;
  arrow: boolean;
}

export interface LooseText {
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  fontSize: number;
  /** Typed annotations keep their colour; OCR text uses the theme's. */
  color?: string;
}

export interface AiLayout {
  nodes: LaidOutNode[];
  edges: LaidOutEdge[];
  looseText: LooseText[];
}

// ---------------------------------------------------------------------------
// Nodes
// ---------------------------------------------------------------------------

/** Mirrors `get_style_for_type` in drawio.rs: the style used when a node has none. */
function styleForType(shapeType: string): string {
  switch (shapeType) {
    case 'process':
    case 'rectangle':
      return 'rounded=1;fillColor=#dae8fc;strokeColor=#6c8ebf;';
    case 'decision':
    case 'diamond':
      return 'rhombus;fillColor=#fff2cc;strokeColor=#d6b656;';
    case 'terminator':
    case 'circle':
    case 'ellipse':
      return 'ellipse;fillColor=#f8cecc;strokeColor=#b85450;';
    case 'data':
    case 'triangle':
      return 'shape=parallelogram;fillColor=#ffe6cc;strokeColor=#d79b00;';
    default:
      return 'rounded=0;fillColor=#dae8fc;strokeColor=#6c8ebf;';
  }
}

/** Parse an mxGraph style: `key=value` pairs and bare flags such as `ellipse`. */
function parseStyle(style: string): Map<string, string> {
  const map = new Map<string, string>();
  for (const part of style.split(';')) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const eq = trimmed.indexOf('=');
    if (eq < 0) map.set(trimmed, '1');
    else map.set(trimmed.slice(0, eq), trimmed.slice(eq + 1));
  }
  return map;
}

function kindOf(style: Map<string, string>): NodeKind {
  const shape = style.get('shape');
  const is = (name: string) => style.has(name) || shape === name;
  if (is('rhombus')) return 'diamond';
  if (is('ellipse')) return 'ellipse';
  if (is('triangle')) return 'triangle';
  if (is('parallelogram')) return 'parallelogram';
  return style.get('rounded') === '1' ? 'rounded' : 'rect';
}

function color(value: string | undefined): string | undefined {
  return value && value !== 'none' ? value : undefined;
}

export function layoutNode(node: DiagramNode): LaidOutNode {
  // Same choice as the export: the node's own style wins, else by type.
  const style = parseStyle(node.style.trim() ? node.style : styleForType(node.shape_type));
  return {
    id: node.id,
    label: node.label,
    rect: {
      x: node.x,
      y: node.y,
      width: Math.max(node.width, MIN_NODE_WIDTH),
      height: Math.max(node.height, MIN_NODE_HEIGHT),
    },
    kind: kindOf(style),
    fill: color(style.get('fillColor')),
    stroke: color(style.get('strokeColor')),
  };
}

/**
 * Corner points for the polygon kinds, or null for the ones drawn with a
 * primitive (rect, rounded rect, ellipse). draw.io's triangle points right.
 */
export function nodePolygon(rect: Rect, kind: NodeKind): [number, number][] | null {
  const { x, y, width: w, height: h } = rect;
  const cx = x + w / 2;
  const cy = y + h / 2;
  switch (kind) {
    case 'diamond':
      return [[cx, y], [x + w, cy], [cx, y + h], [x, cy]];
    case 'triangle':
      return [[x, y], [x + w, cy], [x, y + h]];
    case 'parallelogram': {
      const slant = Math.min(20, w * 0.2);
      return [[x + slant, y], [x + w, y], [x + w - slant, y + h], [x, y + h]];
    }
    default:
      return null;
  }
}

/** Corner radius for the rounded kind (draw.io's arcSize is a fraction of the short side). */
export function cornerRadius(rect: Rect): number {
  return Math.min(rect.width, rect.height) * 0.15;
}

// ---------------------------------------------------------------------------
// Edges
// ---------------------------------------------------------------------------

function center(rect: Rect): [number, number] {
  return [rect.x + rect.width / 2, rect.y + rect.height / 2];
}

/** Where a ray from the node's centre toward `target` leaves its outline. */
function boundaryPoint(node: LaidOutNode, target: [number, number]): [number, number] {
  const [cx, cy] = center(node.rect);
  const dx = target[0] - cx;
  const dy = target[1] - cy;
  if (dx === 0 && dy === 0) return [cx, cy];

  const rx = node.rect.width / 2;
  const ry = node.rect.height / 2;
  let t: number;
  switch (node.kind) {
    case 'ellipse':
      t = 1 / Math.hypot(dx / rx, dy / ry);
      break;
    case 'diamond':
      t = 1 / (Math.abs(dx) / rx + Math.abs(dy) / ry);
      break;
    default:
      // Rectangle; close enough for the triangle and parallelogram too.
      t = 1 / Math.max(Math.abs(dx) / rx, Math.abs(dy) / ry);
  }
  // A target inside the node would push the point past the centre's far side.
  t = Math.min(t, 1);
  return [cx + dx * t, cy + dy * t];
}

/**
 * A straight segment between the two ends. draw.io routes `orthogonalEdgeStyle`
 * edges with elbows; the straight line is a preview, not a router. Returns
 * null for an edge the export drops (an end with neither a node nor a point).
 */
function layoutEdge(edge: DiagramEdge, nodes: Map<string, LaidOutNode>): LaidOutEdge | null {
  const source = nodes.get(edge.source);
  const target = nodes.get(edge.target);

  const sourceAnchor = source ? center(source.rect) : edge.source_point ?? null;
  const targetAnchor = target ? center(target.rect) : edge.target_point ?? null;
  if (!sourceAnchor || !targetAnchor) return null;

  const [x1, y1] = source ? boundaryPoint(source, targetAnchor) : sourceAnchor;
  const [x2, y2] = target ? boundaryPoint(target, sourceAnchor) : targetAnchor;

  return {
    x1,
    y1,
    x2,
    y2,
    label: edge.label ?? '',
    // An empty style gets the arrow preset in the export.
    arrow: !/(^|;)\s*endArrow=none/.test(edge.style),
  };
}

// ---------------------------------------------------------------------------
// Whole layout
// ---------------------------------------------------------------------------

function regionCenterInside(x: number, y: number, w: number, h: number, rect: Rect): boolean {
  const cx = x + w / 2;
  const cy = y + h / 2;
  return (
    cx >= rect.x - LABEL_MARGIN &&
    cx <= rect.x + rect.width + LABEL_MARGIN &&
    cy >= rect.y - LABEL_MARGIN &&
    cy <= rect.y + rect.height + LABEL_MARGIN
  );
}

/**
 * Lay out an AI Format result together with the text the export would add as
 * free-standing cells. `ocrRegions` then `annotations`, the order
 * `merged_text_regions` uses.
 */
export function buildAiLayout(
  structure: DiagramStructure,
  ocrRegions: TextRegion[],
  annotations: TextAnnotation[]
): AiLayout {
  // The export keeps raw node rects for the loose-text test (before the size
  // minimum) — see `Rect::of_node` in drawio.rs.
  const rawRects: Rect[] = structure.nodes.map(n => ({
    x: n.x,
    y: n.y,
    width: n.width,
    height: n.height,
  }));
  const nodes = structure.nodes.map(layoutNode);
  const byId = new Map(nodes.filter(n => n.id).map(n => [n.id, n]));
  const edges = structure.edges
    .map(edge => layoutEdge(edge, byId))
    .filter((e): e is LaidOutEdge => e !== null);

  const usedLabels = [
    ...structure.nodes.map(n => n.label),
    ...structure.edges.map(e => e.label ?? ''),
  ].filter(l => l.trim() !== '');

  const candidates: LooseText[] = [
    ...ocrRegions.map(r => ({
      text: r.text,
      ...r.bounds,
      fontSize: Math.max(8, Math.round(r.font_size_estimate)),
    })),
    ...annotations.map(a => ({
      text: a.text,
      x: a.x,
      y: a.y,
      width: a.width,
      height: a.height,
      fontSize: a.fontSize,
      color: a.color,
    })),
  ];

  const looseText = candidates.filter(t => {
    const trimmed = t.text.trim();
    if (!trimmed) return false;
    if (rawRects.some(r => regionCenterInside(t.x, t.y, t.width, t.height, r))) return false;
    return !usedLabels.some(label => label.includes(trimmed));
  });

  return { nodes, edges, looseText };
}

/** Bounds of everything the layout draws, for cropping the image exports. */
export function aiLayoutBounds(layout: AiLayout, padding = 24): Rect | null {
  const xs: number[] = [];
  const ys: number[] = [];
  for (const { rect } of layout.nodes) {
    xs.push(rect.x, rect.x + rect.width);
    ys.push(rect.y, rect.y + rect.height);
  }
  for (const e of layout.edges) {
    xs.push(e.x1, e.x2);
    ys.push(e.y1, e.y2);
  }
  for (const t of layout.looseText) {
    xs.push(t.x, t.x + Math.max(t.width, 40));
    ys.push(t.y, t.y + Math.max(t.height, 20));
  }
  if (xs.length === 0) return null;

  const minX = Math.min(...xs) - padding;
  const minY = Math.min(...ys) - padding;
  return {
    x: minX,
    y: minY,
    width: Math.max(...xs) + padding - minX,
    height: Math.max(...ys) + padding - minY,
  };
}
