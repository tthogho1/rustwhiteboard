import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { loadAutosavedCanvas } from './lib/autosave';

// Types
export interface Point {
  x: number;
  y: number;
  pressure?: number;
  timestamp: number;
}

export interface Stroke {
  id: string;
  points: Point[];
  color: string;
  width: number;
  tool: string;
}

/** Mirrors `shapes::ShapeType` (serde `rename_all = "lowercase"`). */
export type ShapeType =
  | 'rectangle'
  | 'circle'
  | 'ellipse'
  | 'triangle'
  | 'diamond'
  | 'arrow'
  | 'line'
  | 'connector'
  | 'freeform';

export const SHAPE_TYPES: ShapeType[] = [
  'rectangle',
  'circle',
  'ellipse',
  'triangle',
  'diamond',
  'arrow',
  'line',
  'connector',
  'freeform',
];

/** Mirrors `shapes::ShapeProperties`. Tuples arrive as `[x, y]` arrays. */
export interface ShapeProperties {
  center_x: number;
  center_y: number;
  radius?: number | null;
  start_point?: [number, number] | null;
  end_point?: [number, number] | null;
  corner_radius?: number | null;
  arrow_head?: { style: string; size: number; direction: number } | null;
}

export interface DetectedShape {
  id: string;
  shape_type: ShapeType;
  bounds: {
    x: number;
    y: number;
    width: number;
    height: number;
    rotation: number;
  };
  confidence: number;
  stroke_ids: string[];
  properties: ShapeProperties;
}

/** Text typed with the text tool. Position and size are in canvas space. */
export interface TextAnnotation {
  id: string;
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
  fontSize: number;
}

export interface TextRegion {
  id: string;
  text: string;
  bounds: {
    x: number;
    y: number;
    width: number;
    height: number;
  };
  confidence: number;
  font_size_estimate: number;
}

export interface ProcessingResult {
  shapes: DetectedShape[];
  text_regions: TextRegion[];
  suggested_diagram_type: string;
  confidence: number;
}

/** Mirrors `drawio::DiagramNode`. */
export interface DiagramNode {
  id: string;
  label: string;
  shape_type: string;
  x: number;
  y: number;
  width: number;
  height: number;
  style: string;
}

/** Mirrors `drawio::DiagramEdge`. */
export interface DiagramEdge {
  id: string;
  source: string;
  target: string;
  label?: string | null;
  style: string;
  source_point?: [number, number] | null;
  target_point?: [number, number] | null;
}

/** Mirrors `drawio::DiagramStructure` — what AI Format returns. */
export interface DiagramStructure {
  diagram_type: string;
  nodes: DiagramNode[];
  edges: DiagramEdge[];
  metadata: {
    title?: string | null;
    author?: string | null;
    created_at?: string | null;
    version?: string | null;
    /** Backend that produced it; `rules-fallback` when a model answer was unusable. */
    generator?: string | null;
  };
}

/**
 * An AI Format result plus what it was computed from. It describes the canvas
 * only while both are still the live objects — see `currentAiStructure`.
 */
export interface AiFormat {
  structure: DiagramStructure;
  basis: {
    processingResult: ProcessingResult;
    textAnnotations: TextAnnotation[];
  };
}

export type Tool = 'pen' | 'eraser' | 'text' | 'select' | 'pan';
export type Theme = 'light' | 'dark';

/** One undo step: everything the canvas holds. */
export interface CanvasSnapshot {
  strokes: Stroke[];
  textAnnotations: TextAnnotation[];
}

interface StoreState {
  // Canvas state
  strokes: Stroke[];
  currentStroke: Stroke | null;
  textAnnotations: TextAnnotation[];
  /** Annotation currently open in the inline editor, if any. */
  editingTextId: string | null;

  // Tool state
  tool: Tool;
  penColor: string;
  penWidth: number;
  eraserWidth: number;
  /** Straighten a pen stroke into a clean shape when the pen is held still
   *  at its end (see `straighten_stroke`). */
  snapShapes: boolean;
  fontSize: number;

  // Selection state (select tool)
  /** Ids of the selected strokes *and* text annotations — the two id spaces
   *  are disjoint, so one list covers both. */
  selectedIds: string[];
  /** Detected shape picked on the detection overlay, for correcting it. */
  selectedShapeId: string | null;
  /** Strokes and annotations copied with Ctrl+C / Ctrl+X, at their positions
   *  when copied. In memory only — never persisted, never part of history. */
  clipboard: CanvasSnapshot | null;
  /** Pastes since the last copy, so each paste lands a step further away. */
  pasteCount: number;

  // View state
  zoom: number;
  panX: number;
  panY: number;

  // Processing state
  isProcessing: boolean;
  processingResult: ProcessingResult | null;
  /** True when the strokes changed after the last analysis, so the detected
   *  shapes / text held by the backend no longer describe the canvas. */
  isAnalysisStale: boolean;
  /** Last AI Format result. May be out of date; read it via `currentAiStructure`. */
  aiFormat: AiFormat | null;
  /** Export the AI Format result instead of the detected shapes when it is current. */
  useAiFormat: boolean;
  /** On Analyze, read handwriting with the OpenAI vision model instead of OCR.
   *  Only meaningful with the OpenAI backend; the settings panel clears it when
   *  another backend is picked. */
  readHandwriting: boolean;

  // UI state
  theme: Theme;
  showGrid: boolean;
  /** Draw the detected shape / text bounds on top of the canvas. */
  showDetection: boolean;
  /** Replace the freehand strokes with the clean detected geometry. */
  cleanupView: boolean;
  /** Draw the AI Format result over faded strokes. Exclusive with
   *  `cleanupView`; has no effect while the result is not current. */
  aiLayoutView: boolean;

  // History for undo/redo
  history: CanvasSnapshot[];
  historyIndex: number;

  // Actions
  setTool: (tool: Tool) => void;
  setPenColor: (color: string) => void;
  setPenWidth: (width: number) => void;
  setEraserWidth: (width: number) => void;
  setSnapShapes: (snap: boolean) => void;
  setZoom: (zoom: number) => void;
  setPan: (x: number, y: number) => void;
  setTheme: (theme: Theme) => void;
  setShowGrid: (show: boolean) => void;
  setShowDetection: (show: boolean) => void;
  setCleanupView: (show: boolean) => void;
  setAiLayoutView: (show: boolean) => void;
  setFontSize: (size: number) => void;

  // Stroke actions
  startStroke: (point: Point) => void;
  continueStroke: (point: Point) => void;
  /** Swap the in-progress stroke's points for straightened ones. */
  setCurrentStrokePoints: (points: Point[]) => void;
  endStroke: () => void;
  addStroke: (stroke: Stroke) => void;
  removeStroke: (id: string) => void;
  clearStrokes: () => void;
  setStrokes: (strokes: Stroke[]) => void;
  /** Swap in a whole canvas (backup restore) as one undo step. */
  replaceCanvas: (contents: CanvasSnapshot) => void;

  // Text annotation actions
  //
  // These are all live edits and deliberately skip history: a keystroke is not
  // an undo step. `finishTextEditing` closes the inline editor and pushes one
  // snapshot for the whole edit.
  addTextAnnotation: (annotation: TextAnnotation) => void;
  updateTextAnnotation: (id: string, patch: Partial<TextAnnotation>) => void;
  removeTextAnnotation: (id: string) => void;
  setTextAnnotations: (annotations: TextAnnotation[]) => void;
  moveTextAnnotation: (id: string, dx: number, dy: number) => void;
  setEditingTextId: (id: string | null) => void;
  finishTextEditing: () => void;

  // Selection actions
  setSelection: (ids: string[]) => void;
  toggleSelection: (id: string) => void;
  clearSelection: () => void;
  selectAll: () => void;
  /** Shift the selected strokes. Does not touch history — the caller commits
   *  once when the drag ends, so a drag is a single undo step. */
  moveSelected: (dx: number, dy: number) => void;
  deleteSelected: () => void;
  duplicateSelected: () => void;
  /** Put the selection on the in-app clipboard. */
  copySelected: () => void;
  /** Copy the selection, then delete it (one undo step). */
  cutSelected: () => void;
  /** Add a fresh copy of the clipboard, offset, and select it (one undo step). */
  paste: () => void;
  restyleSelected: (style: { color?: string; width?: number }) => void;
  setSelectedShapeId: (id: string | null) => void;

  // History actions
  undo: () => void;
  redo: () => void;
  saveHistory: () => void;

  // Processing actions
  setProcessing: (processing: boolean) => void;
  setProcessingResult: (result: ProcessingResult | null) => void;
  setAnalysisStale: (stale: boolean) => void;
  /** Store an AI Format result. Capture `basis` *before* the request, so edits
   *  made while it was in flight mark the result stale instead of current. */
  setAiFormat: (aiFormat: AiFormat | null) => void;
  setUseAiFormat: (use: boolean) => void;
  setReadHandwriting: (read: boolean) => void;
}

const generateId = () => Math.random().toString(36).substring(2, 15);

/** Canvas-space offset applied to duplicated strokes so the copy is visible. */
const DUPLICATE_OFFSET = 16;

/** The selected strokes and annotations, as they are now. */
function pickSelected(
  strokes: Stroke[],
  textAnnotations: TextAnnotation[],
  selectedIds: string[]
): CanvasSnapshot {
  const selected = new Set(selectedIds);
  return {
    strokes: strokes.filter(s => selected.has(s.id)),
    textAnnotations: textAnnotations.filter(a => selected.has(a.id)),
  };
}

/** Copies of `items` with fresh ids, shifted by `offset` in canvas space. */
function cloneWithOffset(items: CanvasSnapshot, offset: number): CanvasSnapshot {
  return {
    strokes: items.strokes.map(stroke => ({
      ...stroke,
      id: generateId(),
      points: stroke.points.map(p => ({ ...p, x: p.x + offset, y: p.y + offset })),
    })),
    textAnnotations: items.textAnnotations.map(annotation => ({
      ...annotation,
      id: generateId(),
      x: annotation.x + offset,
      y: annotation.y + offset,
    })),
  };
}

const restored = loadAutosavedCanvas();

export const useStore = create<StoreState>()(
  persist(
    (set, get) => ({
      // Initial state
      strokes: restored.strokes,
      currentStroke: null,
      textAnnotations: restored.textAnnotations,
      editingTextId: null,
      tool: 'pen',
      penColor: '#000000',
      penWidth: 3,
      eraserWidth: 20,
      snapShapes: true,
      fontSize: 16,
      selectedIds: [],
      selectedShapeId: null,
      clipboard: null,
      pasteCount: 0,
      zoom: 1,
      panX: 0,
      panY: 0,
      isProcessing: false,
      processingResult: null,
      isAnalysisStale: true,
      aiFormat: null,
      useAiFormat: true,
      readHandwriting: false,
      theme: 'light',
      showGrid: true,
      showDetection: false,
      cleanupView: false,
      aiLayoutView: false,
      history: [{ strokes: restored.strokes, textAnnotations: restored.textAnnotations }],
      historyIndex: 0,

      // Tool actions
      setTool: tool =>
        set(state => ({
          tool,
          // A selection only means something while the select tool is active.
          selectedIds: tool === 'select' ? state.selectedIds : [],
        })),
      setPenColor: color => set({ penColor: color }),
      setPenWidth: width => set({ penWidth: width }),
      setEraserWidth: width => set({ eraserWidth: width }),
      setSnapShapes: snap => set({ snapShapes: snap }),
      setZoom: zoom => set({ zoom: Math.max(0.1, Math.min(5, zoom)) }),
      setPan: (x, y) => set({ panX: x, panY: y }),
      setTheme: theme => set({ theme }),
      setShowGrid: show => set({ showGrid: show }),
      setShowDetection: show =>
        // Hiding the overlay must take the correction panel with it — the panel
        // is anchored to a box that is no longer on screen.
        set(show ? { showDetection: true } : { showDetection: false, selectedShapeId: null }),
      // The two replacement views are exclusive: each redraws the whole diagram.
      setCleanupView: show =>
        set(show ? { cleanupView: true, aiLayoutView: false } : { cleanupView: false }),
      setAiLayoutView: show =>
        set(show ? { aiLayoutView: true, cleanupView: false } : { aiLayoutView: false }),
      setFontSize: size => set({ fontSize: size }),

      // Stroke actions
      startStroke: point => {
        const { tool, penColor, penWidth, eraserWidth } = get();
        set({
          currentStroke: {
            id: generateId(),
            points: [point],
            color: tool === 'eraser' ? '#ffffff' : penColor,
            width: tool === 'eraser' ? eraserWidth : penWidth,
            tool,
          },
        });
      },

      continueStroke: point => {
        const { currentStroke } = get();
        if (currentStroke) {
          set({
            currentStroke: {
              ...currentStroke,
              points: [...currentStroke.points, point],
            },
          });
        }
      },

      setCurrentStrokePoints: points => {
        const { currentStroke } = get();
        if (currentStroke) set({ currentStroke: { ...currentStroke, points } });
      },

      endStroke: () => {
        const { currentStroke, strokes, tool, selectedIds } = get();
        if (currentStroke && currentStroke.points.length > 1) {
          if (tool === 'eraser') {
            // For eraser, find and remove intersecting strokes
            const eraserPath = currentStroke.points;
            const remainingStrokes = strokes.filter(
              stroke => !strokesIntersect(stroke.points, eraserPath, currentStroke.width)
            );
            const remainingText = get().textAnnotations.filter(
              annotation => !pathCrossesBox(eraserPath, annotation, currentStroke.width)
            );
            set({
              strokes: remainingStrokes,
              textAnnotations: remainingText,
              currentStroke: null,
              isAnalysisStale: true,
              selectedIds: pruneSelection(selectedIds, remainingStrokes, remainingText),
            });
          } else {
            set({
              strokes: [...strokes, currentStroke],
              currentStroke: null,
              isAnalysisStale: true,
            });
          }
          get().saveHistory();
        } else {
          set({ currentStroke: null });
        }
      },

      addStroke: stroke => {
        set(state => ({
          strokes: [...state.strokes, stroke],
          isAnalysisStale: true,
        }));
        get().saveHistory();
      },

      removeStroke: id => {
        set(state => ({
          strokes: state.strokes.filter(s => s.id !== id),
          selectedIds: state.selectedIds.filter(sid => sid !== id),
          isAnalysisStale: true,
        }));
        get().saveHistory();
      },

      clearStrokes: () => {
        set({
          strokes: [],
          textAnnotations: [],
          editingTextId: null,
          selectedIds: [],
          selectedShapeId: null,
          processingResult: null,
          aiFormat: null,
          isAnalysisStale: true,
        });
        get().saveHistory();
      },

      setStrokes: strokes => {
        set({
          strokes,
          selectedIds: [],
          selectedShapeId: null,
          processingResult: null,
          isAnalysisStale: true,
        });
        get().saveHistory();
      },

      replaceCanvas: ({ strokes, textAnnotations }) => {
        set({
          strokes,
          textAnnotations,
          editingTextId: null,
          selectedIds: [],
          selectedShapeId: null,
          processingResult: null,
          aiFormat: null,
          isAnalysisStale: true,
        });
        get().saveHistory();
      },

      // Text annotation actions
      addTextAnnotation: annotation =>
        set(state => ({ textAnnotations: [...state.textAnnotations, annotation] })),

      updateTextAnnotation: (id, patch) =>
        set(state => ({
          textAnnotations: state.textAnnotations.map(a => (a.id === id ? { ...a, ...patch } : a)),
        })),

      removeTextAnnotation: id =>
        set(state => ({
          textAnnotations: state.textAnnotations.filter(a => a.id !== id),
          editingTextId: state.editingTextId === id ? null : state.editingTextId,
        })),

      setTextAnnotations: annotations => {
        set({ textAnnotations: annotations, editingTextId: null });
        get().saveHistory();
      },

      moveTextAnnotation: (id, dx, dy) => {
        if (dx === 0 && dy === 0) return;
        set(state => ({
          textAnnotations: state.textAnnotations.map(a =>
            a.id === id ? { ...a, x: a.x + dx, y: a.y + dy } : a
          ),
        }));
      },

      setEditingTextId: id => set({ editingTextId: id }),

      finishTextEditing: () => {
        const { editingTextId, textAnnotations } = get();
        if (!editingTextId) return;

        const annotation = textAnnotations.find(a => a.id === editingTextId);
        const remaining =
          annotation && annotation.text.trim() === ''
            ? textAnnotations.filter(a => a.id !== editingTextId)
            : textAnnotations;

        set({ editingTextId: null, textAnnotations: remaining });

        // Opening and closing the editor without changing anything must not
        // leave a no-op step in the undo stack.
        const snapshot = get().history[get().historyIndex];
        if (JSON.stringify(snapshot?.textAnnotations) !== JSON.stringify(remaining)) {
          get().saveHistory();
        }
      },

      // Selection actions
      setSelection: ids => set({ selectedIds: ids }),

      toggleSelection: id =>
        set(state => ({
          selectedIds: state.selectedIds.includes(id)
            ? state.selectedIds.filter(sid => sid !== id)
            : [...state.selectedIds, id],
        })),

      clearSelection: () => set({ selectedIds: [] }),

      selectAll: () =>
        set(state => ({
          selectedIds: [
            ...state.strokes.map(s => s.id),
            ...state.textAnnotations.map(a => a.id),
          ],
        })),

      moveSelected: (dx, dy) => {
        if (dx === 0 && dy === 0) return;
        set(state => {
          if (state.selectedIds.length === 0) return state;
          const selected = new Set(state.selectedIds);
          return {
            strokes: state.strokes.map(stroke =>
              selected.has(stroke.id)
                ? {
                    ...stroke,
                    points: stroke.points.map(p => ({ ...p, x: p.x + dx, y: p.y + dy })),
                  }
                : stroke
            ),
            textAnnotations: state.textAnnotations.map(annotation =>
              selected.has(annotation.id)
                ? { ...annotation, x: annotation.x + dx, y: annotation.y + dy }
                : annotation
            ),
            isAnalysisStale: true,
          };
        });
      },

      deleteSelected: () => {
        const { selectedIds } = get();
        if (selectedIds.length === 0) return;
        const selected = new Set(selectedIds);
        set(state => ({
          strokes: state.strokes.filter(s => !selected.has(s.id)),
          textAnnotations: state.textAnnotations.filter(a => !selected.has(a.id)),
          selectedIds: [],
          isAnalysisStale: true,
        }));
        get().saveHistory();
      },

      duplicateSelected: () => {
        const { strokes, textAnnotations, selectedIds } = get();
        if (selectedIds.length === 0) return;

        const copies = cloneWithOffset(
          pickSelected(strokes, textAnnotations, selectedIds),
          DUPLICATE_OFFSET
        );
        const strokeCopies = copies.strokes;
        const textCopies = copies.textAnnotations;

        set({
          strokes: [...strokes, ...strokeCopies],
          textAnnotations: [...textAnnotations, ...textCopies],
          // Leave the copies selected so they can be dragged straight away.
          selectedIds: [...strokeCopies.map(s => s.id), ...textCopies.map(a => a.id)],
          isAnalysisStale: true,
        });
        get().saveHistory();
      },

      copySelected: () => {
        const { strokes, textAnnotations, selectedIds } = get();
        if (selectedIds.length === 0) return;
        set({ clipboard: pickSelected(strokes, textAnnotations, selectedIds), pasteCount: 0 });
      },

      cutSelected: () => {
        if (get().selectedIds.length === 0) return;
        get().copySelected();
        get().deleteSelected();
      },

      paste: () => {
        const { clipboard, pasteCount, strokes, textAnnotations } = get();
        if (!clipboard) return;
        if (clipboard.strokes.length === 0 && clipboard.textAnnotations.length === 0) return;

        // Each paste steps one offset further from the copied position, so
        // repeated pastes fan out instead of stacking on top of each other.
        const next = pasteCount + 1;
        const copies = cloneWithOffset(clipboard, DUPLICATE_OFFSET * next);
        set({
          // Pasted items are selected, which only means something with the
          // select tool (setTool clears the selection for every other tool).
          tool: 'select',
          strokes: [...strokes, ...copies.strokes],
          textAnnotations: [...textAnnotations, ...copies.textAnnotations],
          selectedIds: [
            ...copies.strokes.map(s => s.id),
            ...copies.textAnnotations.map(a => a.id),
          ],
          pasteCount: next,
          isAnalysisStale: true,
        });
        get().saveHistory();
      },

      restyleSelected: ({ color, width }) => {
        const { selectedIds } = get();
        if (selectedIds.length === 0 || (color === undefined && width === undefined)) return;

        const selected = new Set(selectedIds);
        set(state => ({
          strokes: state.strokes.map(stroke =>
            selected.has(stroke.id)
              ? {
                  ...stroke,
                  color: color ?? stroke.color,
                  width: width ?? stroke.width,
                }
              : stroke
          ),
          // Only the colour carries over to text; `width` is a pen concept.
          textAnnotations:
            color === undefined
              ? state.textAnnotations
              : state.textAnnotations.map(annotation =>
                  selected.has(annotation.id) ? { ...annotation, color } : annotation
                ),
          // Width changes the stroke bounds, so detection has to run again.
          isAnalysisStale: width !== undefined ? true : state.isAnalysisStale,
        }));
        get().saveHistory();
      },

      setSelectedShapeId: id => set({ selectedShapeId: id }),

      // History actions
      saveHistory: () => {
        const { strokes, textAnnotations, history, historyIndex } = get();
        const newHistory = history.slice(0, historyIndex + 1);
        newHistory.push({ strokes: [...strokes], textAnnotations: [...textAnnotations] });
        // Trim first, then index into the trimmed list — otherwise the index
        // points past the end once more than 50 states have accumulated.
        const trimmed = newHistory.slice(-50);
        set({
          history: trimmed,
          historyIndex: trimmed.length - 1,
        });
      },

      undo: () => {
        const { history, historyIndex } = get();
        if (historyIndex > 0) restoreSnapshot(set, history[historyIndex - 1], historyIndex - 1);
      },

      redo: () => {
        const { history, historyIndex } = get();
        if (historyIndex < history.length - 1) {
          restoreSnapshot(set, history[historyIndex + 1], historyIndex + 1);
        }
      },

      // Processing actions
      setProcessing: processing => set({ isProcessing: processing }),
      setProcessingResult: result =>
        set(state => ({
          processingResult: result,
          // The picked shape may not exist in the new result.
          selectedShapeId:
            state.selectedShapeId && result?.shapes.some(s => s.id === state.selectedShapeId)
              ? state.selectedShapeId
              : null,
        })),
      setAnalysisStale: stale => set({ isAnalysisStale: stale }),
      setAiFormat: aiFormat => set({ aiFormat }),
      setUseAiFormat: use => set({ useAiFormat: use }),
      setReadHandwriting: read => set({ readHandwriting: read }),
    }),
    {
      name: 'rustwhiteboard-storage',
      // Strokes are deliberately *not* persisted here: this middleware writes on
      // every set(), which includes each pointermove. They go through the
      // debounced autosave in lib/autosave.ts instead.
      partialize: state => ({
        theme: state.theme,
        penColor: state.penColor,
        penWidth: state.penWidth,
        showGrid: state.showGrid,
        snapShapes: state.snapShapes,
        // readHandwriting is deliberately not persisted: it needs the OpenAI
        // key, which lives in memory only, so after a restart it would just
        // fail on every Analyze.
      }),
    }
  )
);

/**
 * The AI Format result, if it still describes the canvas; otherwise null.
 *
 * Validity is identity, not a flag to keep in step: every path that changes
 * what the structure was built from already replaces one of these objects —
 * a re-analysis or a shape / label correction swaps `processingResult`, a text
 * edit swaps `textAnnotations`, and a stroke edit sets `isAnalysisStale`. So
 * nothing has to remember to clear `aiFormat`. Usable as a zustand selector.
 */
export function currentAiStructure(state: StoreState): DiagramStructure | null {
  const { aiFormat } = state;
  if (!aiFormat || state.isAnalysisStale) return null;
  if (aiFormat.basis.processingResult !== state.processingResult) return null;
  if (aiFormat.basis.textAnnotations !== state.textAnnotations) return null;
  return aiFormat.structure;
}

type SetState = (
  updater: (state: StoreState) => Partial<StoreState>
) => void;

function restoreSnapshot(set: SetState, snapshot: CanvasSnapshot, index: number) {
  set(state => ({
    strokes: [...snapshot.strokes],
    textAnnotations: [...snapshot.textAnnotations],
    editingTextId: null,
    historyIndex: index,
    isAnalysisStale: true,
    selectedIds: pruneSelection(state.selectedIds, snapshot.strokes, snapshot.textAnnotations),
  }));
}

/** Drop selected ids whose stroke or annotation no longer exists. */
function pruneSelection(
  ids: string[],
  strokes: Stroke[],
  annotations: TextAnnotation[]
): string[] {
  if (ids.length === 0) return ids;
  const alive = new Set<string>();
  for (const stroke of strokes) alive.add(stroke.id);
  for (const annotation of annotations) alive.add(annotation.id);
  return ids.filter(id => alive.has(id));
}

/** True when any point of the path lands inside the box (plus threshold). */
function pathCrossesBox(
  path: Point[],
  box: { x: number; y: number; width: number; height: number },
  threshold: number
): boolean {
  return path.some(
    p =>
      p.x >= box.x - threshold &&
      p.x <= box.x + box.width + threshold &&
      p.y >= box.y - threshold &&
      p.y <= box.y + box.height + threshold
  );
}

// Helper function to check if two stroke paths intersect
function strokesIntersect(path1: Point[], path2: Point[], threshold: number): boolean {
  for (const p1 of path1) {
    for (const p2 of path2) {
      const dist = Math.sqrt(Math.pow(p1.x - p2.x, 2) + Math.pow(p1.y - p2.y, 2));
      if (dist < threshold) {
        return true;
      }
    }
  }
  return false;
}
