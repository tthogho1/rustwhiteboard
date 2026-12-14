import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { open, save, message as showDialog, ask } from '@tauri-apps/plugin-dialog';
import type {
  Point,
  Stroke,
  ProcessingResult,
  TextRegion,
  TextAnnotation,
  DetectedShape,
  ShapeType,
  DiagramStructure,
} from '../store';

/** Mirrors the Rust `import::CanvasData` struct. */
export interface CanvasData {
  strokes: Stroke[];
  text_annotations: TextAnnotation[];
}

/** Mirrors the Rust `Backup` struct. v1 files load with an empty text list. */
export interface Backup extends CanvasData {
  version: number;
}

/** Mirrors the Rust `straighten::Straightened`: a stroke's clean outline. */
export interface Straightened {
  shape_type: ShapeType;
  confidence: number;
  points: Point[];
}

/** Mirrors the Rust `ImageFrame`: where an off-screen render sits in canvas space. */
export interface ImageFrame {
  origin_x: number;
  origin_y: number;
  scale: number;
  width: number;
  height: number;
}

export interface ExportOptions {
  filename: string;
  include_grid: boolean;
  page_width: number;
  page_height: number;
  theme: string;
}

export interface LlmConfig {
  backend: 'builtin' | 'local' | 'ollama' | 'openai' | 'disabled';
  model_path?: string;
  model_name: string;
  temperature: number;
  max_tokens: number;
  context_size: number;
  ollama_url?: string;
  api_key?: string;
}

export interface AppInfo {
  name: string;
  version: string;
  description: string;
  features: {
    ocr: boolean;
    ollama: boolean;
  };
}

// Tauri API wrapper functions
function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (typeof window !== 'undefined' && !(window as any).__TAURI_INTERNALS__) {
    return Promise.reject(new Error('Tauri API not available. Start the app with `npm run tauri:dev`.'));
  }
  return tauriInvoke<T>(cmd, args);
}

export const api = {
  // Stroke management
  async addStroke(stroke: Stroke): Promise<void> {
    return safeInvoke('add_stroke', { stroke });
  },

  /**
   * Replace the backend stroke list with the canvas contents.
   * Prefer this over looping `addStroke`, which appends duplicates.
   */
  async syncStrokes(strokes: Stroke[]): Promise<number> {
    return safeInvoke('sync_strokes', { strokes });
  },

  async clearStrokes(): Promise<void> {
    return safeInvoke('clear_strokes');
  },

  async getStrokes(): Promise<Stroke[]> {
    return safeInvoke('get_strokes');
  },

  // Processing
  async processCanvas(imageData: string, width: number, height: number): Promise<ProcessingResult> {
    return safeInvoke('process_canvas', { imageData, width, height });
  },

  /** Correct the text of detected OCR regions, keyed by region id. */
  async updateTextLabels(labels: Record<string, string>): Promise<TextRegion[]> {
    return safeInvoke('update_text_labels', { labels });
  },

  /**
   * Replace the backend's copy of the text typed with the text tool. Stored
   * apart from the OCR regions so re-analysis cannot wipe it; both are merged
   * when the .drawio file is written.
   */
  async syncTextAnnotations(annotations: TextAnnotation[]): Promise<number> {
    return safeInvoke('sync_text_annotations', { annotations });
  },

  /** Override a misdetected shape's classification. Returns all shapes. */
  async updateShapeType(shapeId: string, shapeType: ShapeType): Promise<DetectedShape[]> {
    return safeInvoke('update_shape_type', { shapeId, shapeType });
  },

  /**
   * Classify one stroke on its own and return its clean outline, or null when
   * it is not a confident shape. Stateless — touches nothing in AppState.
   */
  async straightenStroke(stroke: Stroke): Promise<Straightened | null> {
    return safeInvoke('straighten_stroke', { stroke });
  },

  /** Drop a spurious detection so it stays out of the export. Returns all shapes. */
  async deleteShape(shapeId: string): Promise<DetectedShape[]> {
    return safeInvoke('delete_shape', { shapeId });
  },

  /**
   * Read the handwriting in an off-screen render of the strokes with a vision
   * model. Replaces the backend's OCR text and returns it in canvas space.
   */
  async recognizeHandwriting(imageData: string, frame: ImageFrame): Promise<TextRegion[]> {
    return safeInvoke('recognize_handwriting', { imageData, frame });
  },

  // LLM
  async enhanceWithLlm(prompt?: string): Promise<DiagramStructure> {
    return safeInvoke('enhance_with_llm', { prompt });
  },

  async configureLlm(config: LlmConfig): Promise<void> {
    return safeInvoke('configure_llm', { config });
  },

  // Export
  async generateDrawio(options: ExportOptions): Promise<string> {
    return safeInvoke('generate_drawio', { options });
  },

  async exportDrawioFile(path: string, options: ExportOptions): Promise<void> {
    return safeInvoke('export_drawio_file', { path, options });
  },

  /** draw.io XML from an AI Format result instead of the detected shapes. */
  async generateDrawioFromStructure(
    structure: DiagramStructure,
    options: ExportOptions
  ): Promise<string> {
    return safeInvoke('generate_drawio_from_structure', { structure, options });
  },

  async exportDrawioStructureFile(
    path: string,
    structure: DiagramStructure,
    options: ExportOptions
  ): Promise<void> {
    return safeInvoke('export_drawio_structure_file', { path, structure, options });
  },

  /** `imageData` is a `canvas.toDataURL('image/png')` string. */
  async exportPngFile(path: string, imageData: string): Promise<void> {
    return safeInvoke('export_png_file', { path, imageData });
  },

  async exportSvgFile(path: string, svg: string): Promise<void> {
    return safeInvoke('export_svg_file', { path, svg });
  },

  /** Read a .drawio file back as strokes and text annotations. */
  async importDrawioFile(path: string): Promise<CanvasData> {
    return safeInvoke('import_drawio_file', { path });
  },

  // Backup
  async saveBackup(path: string): Promise<void> {
    return safeInvoke('save_backup', { path });
  },

  async loadBackup(path: string): Promise<Backup> {
    return safeInvoke('load_backup', { path });
  },

  // Info
  async getAppInfo(): Promise<AppInfo> {
    return safeInvoke('get_app_info');
  },

  // Dialog utilities (Tauri v2 style)
  async openFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
    return open({
      multiple: false,
      directory: false,
      filters,
    }) as Promise<string | null>;
  },

  async saveFile(defaultPath?: string, filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
    return save({
      defaultPath,
      filters,
    });
  },

  async showMessage(title: string, msgText: string, kind?: 'info' | 'warning' | 'error'): Promise<void> {
    await showDialog(msgText, { title, kind: kind || 'info' });
  },

  async confirm(title: string, msgText: string): Promise<boolean> {
    return ask(msgText, { title, kind: 'info' });
  },
};

export default api;
