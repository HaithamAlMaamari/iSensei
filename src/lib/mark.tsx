// The iSensei mark: the pointer landing inside its highlight ring. Same drawing
// as src-tauri/icons/icon.svg. Decorative wherever it appears.

export function Mark({ size = 28 }: { size?: number }) {
  return (
    <svg
      className="mark"
      width={size}
      height={size}
      viewBox="0 0 64 64"
      aria-hidden="true"
    >
      <rect width="64" height="64" rx="15" fill="#1b1e3f" />
      <circle
        cx="24"
        cy="23"
        r="12"
        fill="#ffc933"
        fillOpacity="0.22"
        stroke="#ffc933"
        strokeWidth="3.4"
      />
      <path
        transform="translate(16.5 18.5) scale(1.5)"
        d="M5 3L5 19L9.5 14.8L12.4 21L15 19.8L12.2 13.8L18 13.6Z"
        fill="#ffc933"
        stroke="#1b1e3f"
        strokeWidth="1.15"
        strokeLinejoin="round"
      />
    </svg>
  );
}
