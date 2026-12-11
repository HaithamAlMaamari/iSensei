import React from "react";
import ReactDOM from "react-dom/client";

// Cursor overlay window (one per monitor). Owned by WP1.
function OverlayWindow() {
  return null;
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <OverlayWindow />
  </React.StrictMode>,
);
