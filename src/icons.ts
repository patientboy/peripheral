// Inline SVG icons: 24 grid, stroke 2, round caps and joins, currentColor, drawn as originals.

const svg = (body: string, extra = "") =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2" aria-hidden="true"${extra}>${body}</svg>`;

/** Profile icons, by the names the Rust side accepts. */
export const PROFILE_ICONS: Record<string, { label: string; svg: string }> = {
  spark: { label: "Spark", svg: svg(`<path d="M12 3l1.9 7.1L21 12l-7.1 1.9L12 21l-1.9-7.1L3 12l7.1-1.9z"/>`) },
  briefcase: { label: "Briefcase", svg: svg(`<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M8 7V5.5A2.5 2.5 0 0 1 10.5 3h3A2.5 2.5 0 0 1 16 5.5V7"/><line x1="3" y1="13" x2="21" y2="13"/>`) },
  home: { label: "Home", svg: svg(`<path d="M3 11l9-7 9 7"/><path d="M5 9.5V20h14V9.5"/><path d="M10 20v-6h4v6"/>`) },
  code: { label: "Code", svg: svg(`<polyline points="8 7 3 12 8 17"/><polyline points="16 7 21 12 16 17"/><line x1="14" y1="4" x2="10" y2="20"/>`) },
  flask: { label: "Flask", svg: svg(`<path d="M9 3h6"/><path d="M10 3v6l-5.4 9.3A1.8 1.8 0 0 0 6.2 21h11.6a1.8 1.8 0 0 0 1.6-2.7L14 9V3"/><line x1="7.4" y1="15" x2="16.6" y2="15"/>`) },
  book: { label: "Book", svg: svg(`<path d="M4 19V5.5A2.5 2.5 0 0 1 6.5 3H20v15H6.5A2.5 2.5 0 0 0 4 20.5"/><path d="M20 18v3H6.5"/><line x1="8.5" y1="7.5" x2="15.5" y2="7.5"/>`) },
  rocket: { label: "Rocket", svg: svg(`<path d="M12 2.5c3.4 2 5 5.4 5 9.5l-2 4H9l-2-4c0-4.1 1.6-7.5 5-9.5z"/><circle cx="12" cy="10" r="2"/><path d="M9 16l-2.5 3.5M15 16l2.5 3.5M12 18v3"/>`) },
  star: { label: "Star", svg: svg(`<polygon points="12 3 14.7 8.6 20.8 9.4 16.4 13.6 17.5 19.7 12 16.8 6.5 19.7 7.6 13.6 3.2 9.4 9.3 8.6"/>`) },
};

export const PROFILE_COLORS: Record<string, string> = {
  violet: "Violet",
  teal: "Teal",
  magenta: "Magenta",
  olive: "Olive",
  indigo: "Indigo",
  sienna: "Sienna",
};

export const I = {
  plus: svg(`<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>`),
  menu: svg(`<line x1="4" y1="7" x2="20" y2="7"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="17" x2="20" y2="17"/>`),
  search: svg(`<circle cx="10.5" cy="10.5" r="7"/><line x1="15.5" y1="15.5" x2="21" y2="21"/>`),
  more: svg(`<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>`),
  open: svg(`<path d="M14 4h6v6"/><line x1="20" y1="4" x2="11" y2="13"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>`),
  stop: svg(`<rect x="6" y="6" width="12" height="12" rx="2"/>`),
  warn: svg(`<path d="M12 3.5L2.5 20h19z"/><line x1="12" y1="10" x2="12" y2="14"/><line x1="12" y1="17" x2="12" y2="17"/>`),
  info: svg(`<circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16"/><line x1="12" y1="8" x2="12" y2="8"/>`),
  close: svg(`<line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/>`),
  keyboard: svg(`<rect x="2.5" y="6" width="19" height="12" rx="2"/><path d="M6.5 10h1M10.5 10h1M14.5 10h1M8 14h8"/>`),
  disk: svg(`<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>`),
};

/** Title-bar caption glyphs: 12 grid, stroke 1.1. */
const cap = (body: string) =>
  `<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.1" aria-hidden="true">${body}</svg>`;
export const CAPTION = {
  min: cap(`<line x1="1.5" y1="6.5" x2="10.5" y2="6.5"/>`),
  max: cap(`<rect x="1.5" y="1.5" width="9" height="9" rx="1.5"/>`),
  close: cap(`<line x1="2" y1="2" x2="10" y2="10"/><line x1="10" y1="2" x2="2" y2="10"/>`),
};
