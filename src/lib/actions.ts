import { currentAiStructure, useStore } from '../store';
import type { DiagramStructure } from '../store';
import { api } from './api';
import { ensureAnalyzed, syncCanvas } from './pipeline';
import { clearAutosave } from './autosave';
import { renderPngDataUrl, type ExportSource } from './imageExport';
import { toSvg } from './svg';
import { buildAiLayout } from './aiLayout';
import { withMeasuredSize } from './text';
import type { ExportOptions } from './api';

/**
 * Canvas-level commands shared by the toolbar buttons and the keyboard
 * shortcuts. They read the store directly, so they take no arguments and can be
 * called from anywhere.
 */

function exportOptions(filename = 'Untitled'): ExportOptions {
  return {
    filename,
    include_grid: true,
    page_width: 1920,
    page_height: 1080,
    theme: useStore.getState().theme,
  };
}

/** Which diagram a .drawio export writes. */
export type DrawioSource =
  | { kind: 'ai'; structure: DiagramStructure }
  | { kind: 'detected'; aiWasStale: boolean };

/**
 * Bring the backend up to date and decide what the export writes: the AI Format
 * result when the user opted into it and it still describes the canvas,
 * otherwise the detected shapes.
 *
 * Runs `ensureAnalyzed` first because that can re-run detection (if the canvas
 * changed), which is exactly what makes an AI result stale — so the check has
 * to come after it. `aiWasStale` lets the caller say why the AI version was
 * not used instead of silently exporting something else.
 */
async function resolveDrawioSource(): Promise<DrawioSource> {
  const hadAiResult = useStore.getState().aiFormat !== null;

  await ensureAnalyzed();

  const state = useStore.getState();
  const structure = state.useAiFormat ? currentAiStructure(state) : null;
  if (structure) return { kind: 'ai', structure };
  return { kind: 'detected', aiWasStale: state.useAiFormat && hadAiResult };
}

/** The .drawio XML the export would write, and where it came from. */
export async function generateDrawioXml(
  filename = 'preview'
): Promise<{ xml: string; source: DrawioSource }> {
  const source = await resolveDrawioSource();
  const options = exportOptions(filename);
  const xml =
    source.kind === 'ai'
      ? await api.generateDrawioFromStructure(source.structure, options)
      : await api.generateDrawio(options);
  return { xml, source };
}

const STALE_AI_NOTE =
  'The canvas changed after the last AI Format, so the detected shapes were ' +
  'used. Run 🤖 Format again to export the AI version.';

export async function exportDrawio(): Promise<void> {
  const { strokes } = useStore.getState();
  if (strokes.length === 0) {
    alert('Please draw something first!');
    return;
  }

  try {
    const filePath = await api.saveFile('diagram.drawio', [
      { name: 'Draw.io', extensions: ['drawio'] },
    ]);
    if (!filePath) return;

    // Ensure the backend holds shapes matching the canvas. Already-analyzed
    // canvases are not re-detected, so label corrections survive the export.
    const source = await resolveDrawioSource();
    if (source.kind === 'ai') {
      await api.exportDrawioStructureFile(filePath, source.structure, exportOptions());
      alert(`Exported the AI-formatted diagram to ${filePath}`);
    } else {
      await api.exportDrawioFile(filePath, exportOptions());
      alert(
        `Exported to ${filePath}` + (source.aiWasStale ? `\n\n${STALE_AI_NOTE}` : '')
      );
    }
  } catch (error) {
    console.error('Export failed:', error);
    alert(`Export failed: ${error}`);
  }
}

/**
 * What the image exports draw. Mirrors the canvas: with the clean-up view on
 * they get the straightened geometry, otherwise the freehand strokes.
 */
function exportSource(): ExportSource {
  const state = useStore.getState();
  const { strokes, textAnnotations, theme, cleanupView, aiLayoutView, processingResult } = state;
  const shapes = processingResult?.shapes ?? [];
  const aiStructure = aiLayoutView ? currentAiStructure(state) : null;

  return {
    strokes,
    textAnnotations,
    cleanShapes: cleanupView && shapes.length > 0 ? shapes : null,
    aiLayout: aiStructure
      ? buildAiLayout(aiStructure, processingResult?.text_regions ?? [], textAnnotations)
      : null,
    theme,
  };
}

function isEmptyCanvas(): boolean {
  const { strokes, textAnnotations } = useStore.getState();
  if (strokes.length === 0 && textAnnotations.length === 0) {
    alert('Please draw something first!');
    return true;
  }
  return false;
}

export async function exportPng(): Promise<void> {
  if (isEmptyCanvas()) return;

  try {
    const dataUrl = renderPngDataUrl(exportSource());
    if (!dataUrl) {
      alert('Nothing to export.');
      return;
    }

    const filePath = await api.saveFile('diagram.png', [
      { name: 'PNG Image', extensions: ['png'] },
    ]);
    if (!filePath) return;

    await api.exportPngFile(filePath, dataUrl);
    alert(`Exported to ${filePath}`);
  } catch (error) {
    console.error('PNG export failed:', error);
    alert(`PNG export failed: ${error}`);
  }
}

export async function exportSvg(): Promise<void> {
  if (isEmptyCanvas()) return;

  try {
    const svg = toSvg(exportSource());
    if (!svg) {
      alert('Nothing to export.');
      return;
    }

    const filePath = await api.saveFile('diagram.svg', [
      { name: 'SVG Image', extensions: ['svg'] },
    ]);
    if (!filePath) return;

    await api.exportSvgFile(filePath, svg);
    alert(`Exported to ${filePath}`);
  } catch (error) {
    console.error('SVG export failed:', error);
    alert(`SVG export failed: ${error}`);
  }
}

/**
 * Read a .drawio file onto the canvas. The shapes come back as strokes tracing
 * their outlines, so everything stays editable and a re-run of Analyze detects
 * them again.
 */
export async function importDrawio(): Promise<void> {
  const { strokes, textAnnotations, replaceCanvas } = useStore.getState();

  try {
    const filePath = await api.openFile([
      { name: 'Draw.io', extensions: ['drawio', 'xml'] },
    ]);
    if (!filePath) return;

    if (strokes.length > 0 || textAnnotations.length > 0) {
      const proceed = await api.confirm(
        'Import .drawio',
        'This replaces everything currently on the canvas. Continue?'
      );
      if (!proceed) return;
    }

    const data = await api.importDrawioFile(filePath);
    replaceCanvas({
      strokes: data.strokes,
      // The backend can only estimate text sizes; measure them for real so hit
      // testing and the exported bounds match what gets drawn.
      textAnnotations: data.text_annotations.map(withMeasuredSize),
    });

    alert(
      `Imported ${data.strokes.length} shapes and ${data.text_annotations.length} labels.`
    );
  } catch (error) {
    console.error('Import failed:', error);
    alert(`Import failed: ${error}`);
  }
}

export async function saveBackup(): Promise<void> {
  try {
    const filePath = await api.saveFile('whiteboard-backup.rwb.gz', [
      { name: 'Whiteboard Backup', extensions: ['rwb.gz'] },
    ]);
    if (!filePath) return;

    // save_backup serialises the *backend* copy, so push the canvas first.
    await syncCanvas();
    await api.saveBackup(filePath);
    alert('Backup saved!');
  } catch (error) {
    console.error('Backup failed:', error);
    alert(`Backup failed: ${error}`);
  }
}

export async function restoreBackup(): Promise<void> {
  const { strokes, textAnnotations, replaceCanvas } = useStore.getState();

  try {
    const filePath = await api.openFile([
      { name: 'Whiteboard Backup', extensions: ['gz', 'rwb'] },
    ]);
    if (!filePath) return;

    if (strokes.length > 0 || textAnnotations.length > 0) {
      const proceed = await api.confirm(
        'Restore Backup',
        'This replaces everything currently on the canvas. Continue?'
      );
      if (!proceed) return;
    }

    const backup = await api.loadBackup(filePath);
    // One call, so the restore is a single undo step.
    replaceCanvas({
      strokes: backup.strokes,
      textAnnotations: backup.text_annotations,
    });

    const textNote =
      backup.version < 2
        ? ' (this backup predates the text tool, so it carries no text)'
        : ` and ${backup.text_annotations.length} text annotations`;
    alert(`Restored ${backup.strokes.length} strokes${textNote}.`);
  } catch (error) {
    console.error('Restore failed:', error);
    alert(`Restore failed: ${error}`);
  }
}

export async function clearCanvas(): Promise<void> {
  useStore.getState().clearStrokes();
  // Drop the saved session straight away rather than waiting for the debounce,
  // so a crash right after Clear cannot resurrect the drawing.
  clearAutosave();

  try {
    await api.clearStrokes();
  } catch (error) {
    // The canvas is already cleared; a stale backend only matters on re-analysis.
    console.error('Failed to clear backend state:', error);
  }
}
