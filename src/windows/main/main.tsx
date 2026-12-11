import React from "react";
import ReactDOM from "react-dom/client";
import { APP_NAME } from "../../lib/app";

// Main window placeholder. Settings (keys, model, language) arrive in WP9.
function MainWindow() {
  return (
    <main style={{ fontFamily: "system-ui, sans-serif", padding: "2rem" }}>
      <h1>{APP_NAME}</h1>
      <p>Skeleton build. Nothing to see yet.</p>
      <p dir="rtl" lang="ar">
        نسخة هيكلية. لا شيء هنا بعد.
      </p>
    </main>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MainWindow />
  </React.StrictMode>,
);
