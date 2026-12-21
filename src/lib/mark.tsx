// The iSensei mark: the pointer landing inside its highlight ring. Same drawing
// as src-tauri/icons/icon.svg; icon-small.svg is the bolder drawing for 16 to 32 px.
// Decorative wherever it appears.

export function Mark({ size = 28 }: { size?: number }) {
  return (
    <svg
      className="mark"
      width={size}
      height={size}
      viewBox="0 0 64 64"
      aria-hidden="true"
    >
      <rect
        x="0.5"
        y="0.5"
        width="63"
        height="63"
        rx="14.5"
        fill="#1b1e3f"
        stroke="#4a4f72"
      />
      <circle
        cx="25"
        cy="24"
        r="13"
        fill="none"
        stroke="#ffc933"
        strokeWidth="3.6"
      />
      <path
        transform="translate(17 19) scale(1.65)"
        d="M5 3L5 19L9.5 14.8L12.4 21L15 19.8L12.2 13.8L18 13.6Z"
        fill="#ffc933"
        stroke="#1b1e3f"
        strokeWidth="1.1"
        strokeLinejoin="round"
      />
    </svg>
  );
}
