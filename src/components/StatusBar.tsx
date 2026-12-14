import { currentAiStructure, useStore } from '../store';

export function StatusBar() {
  const {
    strokes,
    zoom,
    panX,
    panY,
    tool,
    snapShapes,
    selectedIds,
    textAnnotations,
    isProcessing,
    processingResult,
    isAnalysisStale,
    showDetection,
    cleanupView,
    aiLayoutView,
    aiFormat,
  } = useStore();
  const aiStructure = useStore(currentAiStructure);

  const strokeCount = strokes.length;
  const pointCount = strokes.reduce((sum, s) => sum + s.points.length, 0);

  return (
    <div className="status-bar">
      <div className="status-section">
        <span className="status-item">
          Tool: <strong>{tool}</strong>
        </span>
      </div>

      <div className="status-section">
        <span className="status-item">
          Strokes: <strong>{strokeCount}</strong>
        </span>
        <span className="status-item">
          Points: <strong>{pointCount}</strong>
        </span>
        {textAnnotations.length > 0 && (
          <span className="status-item">
            Text: <strong>{textAnnotations.length}</strong>
          </span>
        )}
        {selectedIds.length > 0 && (
          <span className="status-item">
            Selected: <strong>{selectedIds.length}</strong>
          </span>
        )}
      </div>

      <div className="status-section">
        <span className="status-item">
          Zoom: <strong>{Math.round(zoom * 100)}%</strong>
        </span>
        <span className="status-item">
          Pan: ({Math.round(panX)}, {Math.round(panY)})
        </span>
      </div>

      {processingResult && (
        <div className="status-section">
          <span className="status-item">
            Shapes: <strong>{processingResult.shapes.length}</strong>
          </span>
          <span className="status-item">
            Text: <strong>{processingResult.text_regions.length}</strong>
          </span>
          <span className="status-item">
            Type: <strong>{processingResult.suggested_diagram_type}</strong>
          </span>
          {aiLayoutView && !aiStructure && aiFormat && (
            <span
              className="status-item stale"
              title="The canvas changed after the last 🤖 Format, so the drawing is shown as it is"
            >
              ⚠ AI layout out of date — run Format again
            </span>
          )}
          {isAnalysisStale && (showDetection || cleanupView) && (
            <span className="status-item stale" title="The canvas changed since the last Analyze">
              ⚠ stale
            </span>
          )}
        </div>
      )}

      {isProcessing && (
        <div className="status-section processing">
          <span className="status-item">⏳ Processing...</span>
        </div>
      )}

      <div className="status-section right">
        <span className="status-item hint">
          {tool === 'select'
            ? 'Drag: rubber-band | Shift+click: add | Delete: remove | Ctrl+C/X/V: copy/cut/paste'
            : tool === 'pen' && snapShapes
            ? 'Hold still at the end of a stroke to straighten it | S: toggle | Ctrl+Z: Undo'
            : 'Ctrl+Scroll: Zoom | Middle-click: Pan | Ctrl+Z: Undo | ⌨️ for all shortcuts'}
        </span>
      </div>
    </div>
  );
}
