const PATHS = {
  previous: 'M19 12H5M11 6l-6 6 6 6',
  next: 'M5 12h14M13 6l6 6-6 6',
  close: 'M6 6l12 12M18 6L6 18',
} as const;

/**
 * The dialog's controls are drawn, not typed: an arrow or a cross taken from a
 * font sits wherever that font's baseline and side bearings put it, which was
 * visibly off the middle of a round button.
 */
export function LightboxIcon({ name }: { readonly name: keyof typeof PATHS }) {
  return (
    <svg
      className="lightbox__icon"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      focusable="false"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
