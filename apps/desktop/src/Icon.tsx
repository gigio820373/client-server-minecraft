/** Small line icons drawn for Cairn, on a 24 point grid. */
const PATHS = {
  plus: "M12 5v14M5 12h14",
  box: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8",
  chat: "M4 5h16v11H9l-5 4z",
  console: "M4 5h16v14H4zM7 9l3 3-3 3M13 15h4",
  friends: "M9 11a3 3 0 100-6 3 3 0 000 6zM3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 11a3 3 0 100-6M17 14c2.3.6 4 2.8 4 6",
  map: "M9 4l6 2 5-2v14l-5 2-6-2-5 2V6zM9 4v14M15 6v14",
  mods: "M5 5h5v2a2 2 0 104 0V5h5v5h-2a2 2 0 100 4h2v5H5v-5h2a2 2 0 100-4H5z",
  file: "M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6",
  backup: "M4 7h16v13H4zM4 7l2-3h12l2 3M9 12h6",
  speed: "M4 17a8 8 0 1116 0M12 17l4-5",
  helper: "M7 9h10v9H7zM12 9V5M12 5h.01M10 13h.01M14 13h.01M4 12v3M20 12v3",
  play: "M8 5l11 7-11 7z",
  stop: "M7 7h10v10H7z",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  cup: "M5 9h11v6a4 4 0 01-4 4H9a4 4 0 01-4-4zM16 10h1a3 3 0 010 6h-1M8 3v3M12 3v3",
  down: "M12 5v14M6 13l6 6 6-6",
  globe: "M12 21a9 9 0 100-18 9 9 0 000 18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
  live: "M12 13a1 1 0 100-2 1 1 0 000 2zM8 8a6 6 0 000 8M16 8a6 6 0 010 8M5 5a10 10 0 000 14M19 5a10 10 0 010 14",
};

export type IconName = keyof typeof PATHS;

export default function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className="shrink-0"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
