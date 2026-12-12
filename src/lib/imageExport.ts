import type { DetectedShape, Stroke, TextAnnotation, Theme } from '../store';
import type { ImageFrame } from './api';
import { contentBounds, type Rect } from './geometry';
import { drawAiLayout, drawCleanShapes, drawStroke, drawTextAnnotations, leftoverStrokes } from './render';
import { aiLayoutBounds, type AiLayout } from './aiLayout';

/** What the image exports draw, mirroring what the canvas is showing. */
export interface ExportSource {
  strokes: Stroke[];
  textAnnotations: TextAnnotation[];
  /** Detected shapes when the clean-up view is on, otherwise null. */
  cleanShapes: DetectedShape[] | null;
  /**
   * The AI Format result when the AI layout view is on (and the result is
   * current), otherwise null. Takes precedence over `cleanShapes`. Unlike the
   * canvas, which keeps the strokes faintly underneath for orientation, the
   * images show the layout alone — the file it previews has no strokes.
   */
  aiLayout: AiLayout | null;
  theme: Theme;
}

/** Guard against a huge canvas allocation on a very large drawing. */
const MAX_PIXELS = 8192;

export function backgroundFor(theme: Theme): string {
  return theme === 'dark' ? '#1a1a1a' : '#ffffff';
}

/** Framing shared by both exports: the drawing, not the current viewport. */
export function exportBounds(source: ExportSource): Rect | null {
  // The model may have moved nodes off the drawing, so crop to the layout.
  if (source.aiLayout) return aiLayoutBounds(source.aiLayout);
  return contentBounds(source.strokes, source.textAnnotations);
}

/**
 * Render the drawing to a PNG data URL, cropped to its contents.
 *
 * `scale` is capped so a large drawing cannot ask for a canvas the browser
 * refuses to allocate — exceeding it silently produces a blank image.
 */
export function renderPngDataUrl(source: ExportSource, scale = 2): string | null {
  const bounds = exportBounds(source);
  if (!bounds) return null;

  const fit = Math.min(
    scale,
    MAX_PIXELS / Math.max(bounds.width, 1),
    MAX_PIXELS / Math.max(bounds.height, 1)
  );
  const effective = Math.max(0.1, fit);

  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.ceil(bounds.width * effective));
  canvas.height = Math.max(1, Math.ceil(bounds.height * effective));

  const ctx = canvas.getContext('2d');
  if (!ctx) return null;

  ctx.fillStyle = backgroundFor(source.theme);
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  // Same view maths as the on-screen canvas, with the crop as the pan.
  const view = {
    zoom: effective,
    panX: -bounds.x * effective,
    panY: -bounds.y * effective,
  };

  if (source.aiLayout) {
    drawAiLayout(ctx, source.aiLayout, view, source.theme);
    // The layout drew the typed text it keeps as loose text.
    return canvas.toDataURL('image/png');
  }

  if (source.cleanShapes) {
    drawCleanShapes(ctx, source.cleanShapes, view, source.theme);
    for (const stroke of leftoverStrokes(source.strokes, source.cleanShapes)) {
      drawStroke(ctx, stroke, view, 0.25);
    }
  } else {
    for (const stroke of source.strokes) {
      drawStroke(ctx, stroke, view);
    }
  }

  drawTextAnnotations(ctx, source.textAnnotations, view);

  return canvas.toDataURL('image/png');
}

/** Long-side limit for the recognition image: OpenAI downsizes past ~2048 px
 *  anyway, and a smaller upload is faster. */
const RECOGNITION_MAX_SIDE = 1600;

/**
 * Render the strokes alone — no typed text, which is already known exactly,
 * and no overlays — for handwriting recognition, plus the frame that maps the
 * image's pixels back to canvas space. Independent of the current zoom/pan.
 */
export function renderForRecognition(
  strokes: Stroke[],
  theme: Theme
): { dataUrl: string; frame: ImageFrame } | null {
  const bounds = contentBounds(strokes, []);
  if (!bounds) return null;

  const scale = Math.max(
    0.1,
    Math.min(2, RECOGNITION_MAX_SIDE / Math.max(bounds.width, bounds.height, 1))
  );

  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.ceil(bounds.width * scale));
  canvas.height = Math.max(1, Math.ceil(bounds.height * scale));

  const ctx = canvas.getContext('2d');
  if (!ctx) return null;

  ctx.fillStyle = backgroundFor(theme);
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const view = { zoom: scale, panX: -bounds.x * scale, panY: -bounds.y * scale };
  for (const stroke of strokes) drawStroke(ctx, stroke, view);

  return {
    dataUrl: canvas.toDataURL('image/png'),
    frame: {
      origin_x: bounds.x,
      origin_y: bounds.y,
      scale,
      width: canvas.width,
      height: canvas.height,
    },
  };
}
