import { useStore } from '../store';
import type { ProcessingResult, TextRegion } from '../store';
import { api } from './api';
import { renderForRecognition } from './imageExport';

function getCanvas(): HTMLCanvasElement {
  const canvas = document.querySelector('.drawing-canvas') as HTMLCanvasElement | null;
  if (!canvas) throw new Error('Canvas not found');
  return canvas;
}

/**
 * Push everything the canvas holds to the backend: the strokes detection runs
 * on, and the typed text the export merges in. Annotations sit outside the
 * detection cycle, so they are pushed even when detection itself is skipped.
 */
export async function syncCanvas(): Promise<void> {
  const { strokes, textAnnotations } = useStore.getState();
  await api.syncStrokes(strokes);
  await api.syncTextAnnotations(textAnnotations);
}

/**
 * Push the canvas strokes to the backend and make sure the shapes / text it
 * holds actually describe them.
 *
 * Detection is skipped when nothing changed since the last run, which is what
 * keeps label corrections made in the preview alive until export. Pass
 * `{ force: true }` for an explicit "Analyze" click.
 */
export async function ensureAnalyzed(
  options: { force?: boolean } = {}
): Promise<ProcessingResult | null> {
  const { processingResult, isAnalysisStale, setProcessingResult, setAnalysisStale } =
    useStore.getState();

  await syncCanvas();

  if (!options.force && processingResult && !isAnalysisStale) {
    return processingResult;
  }

  const canvas = getCanvas();
  let result = await api.processCanvas(
    canvas.toDataURL('image/png'),
    canvas.width,
    canvas.height
  );

  if (useStore.getState().readHandwriting) {
    result = { ...result, text_regions: await readHandwriting(result.text_regions) };
  }

  setProcessingResult(result);
  setAnalysisStale(false);
  return result;
}

/**
 * Replace the OCR text with what a vision model reads off the strokes. Runs
 * after `processCanvas`, which overwrote the backend's OCR text; on failure
 * that OCR result stands and the user is told why, but the analysis itself
 * still succeeds — the shapes do not depend on it.
 */
async function readHandwriting(ocrRegions: TextRegion[]): Promise<TextRegion[]> {
  const { strokes, theme } = useStore.getState();
  const render = renderForRecognition(strokes, theme);
  if (!render) return ocrRegions;

  try {
    return await api.recognizeHandwriting(render.dataUrl, render.frame);
  } catch (error) {
    console.error('Handwriting recognition failed:', error);
    alert(`Reading handwriting with AI failed, so the OCR result is used.\n\n${error}`);
    return ocrRegions;
  }
}
