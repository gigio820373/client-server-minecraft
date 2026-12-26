/**
 * The whole trailer in one place. Every scene has a start and an end in seconds; the transitions
 * overlap two scenes around their common boundary, so they never change the total.
 *
 * The boundaries follow the soundtrack (public/audio/trailer.mp3, "The Weight of Dedication"):
 * the first big hit at 22 s is the reveal, the silence at 67-69 s leads into the map scene and the
 * climax, the quieter part from 114 s holds "under the hood", the last rise from 133 s is the
 * fast montage.
 */

/** 60 for the final video; REMOTION_FPS=30 (npm run render:preview) for quick previews. */
export const FPS = Number(process.env.REMOTION_FPS ?? 60);

/** Exact length of the trailer. */
export const DURATION_SECONDS = 150;
export const DURATION_FRAMES = DURATION_SECONDS * FPS;

/** Where the music starts in the video, and from which second of the track. */
export const MUSIC = {
  file: "audio/trailer.mp3",
  startAt: 0,
  trimFrom: 0,
  volume: 0.9,
  fadeIn: 0.4,
  fadeOut: 3,
  /** Gentle dips under key moments: [from, to, volume factor]. */
  duck: [
    [66.6, 69, 0.75],
    [145, 150, 0.8],
  ] as [number, number, number][],
};

export type TransitionKind = "fade" | "slide" | "wipe" | "zoom";

export interface SceneSpec {
  id: string;
  act: 1 | 2 | 3 | 4 | 5;
  from: number;
  to: number;
  /** Transition into the next scene; none means a hard cut (used on the music hits). */
  out?: { kind: TransitionKind; seconds: number };
}

export const SCENES: SceneSpec[] = [
  // Act 1: the problem
  { id: "hook", act: 1, from: 0, to: 5, out: { kind: "fade", seconds: 0.4 } },
  { id: "problems", act: 1, from: 5, to: 11, out: { kind: "slide", seconds: 0.4 } },
  { id: "lag", act: 1, from: 11, to: 16.5, out: { kind: "fade", seconds: 0.4 } },
  { id: "question", act: 1, from: 16.5, to: 22 },
  // Act 2: the reveal (hard cut on the hit at 22 s)
  { id: "reveal", act: 2, from: 22, to: 28 },
  { id: "promise", act: 2, from: 28, to: 35, out: { kind: "zoom", seconds: 0.6 } },
  // Act 3: what it really does
  { id: "composer", act: 3, from: 35, to: 41, out: { kind: "slide", seconds: 0.4 } },
  { id: "architecture", act: 3, from: 41, to: 46, out: { kind: "wipe", seconds: 0.4 } },
  { id: "autotuner", act: 3, from: 46, to: 53, out: { kind: "slide", seconds: 0.4 } },
  { id: "governor", act: 3, from: 53, to: 59, out: { kind: "fade", seconds: 0.4 } },
  { id: "modpack", act: 3, from: 59, to: 66.5, out: { kind: "fade", seconds: 0.4 } },
  { id: "silence", act: 3, from: 66.5, to: 69 },
  { id: "arnis", act: 3, from: 69, to: 81, out: { kind: "zoom", seconds: 0.6 } },
  { id: "console", act: 3, from: 81, to: 88, out: { kind: "slide", seconds: 0.4 } },
  { id: "backups", act: 3, from: 88, to: 94, out: { kind: "wipe", seconds: 0.4 } },
  { id: "friends", act: 3, from: 94, to: 100, out: { kind: "slide", seconds: 0.4 } },
  { id: "helper", act: 3, from: 100, to: 106.5, out: { kind: "fade", seconds: 0.4 } },
  { id: "remote", act: 3, from: 106.5, to: 113.5, out: { kind: "fade", seconds: 0.6 } },
  // Act 4: under the hood
  { id: "tech", act: 4, from: 113.5, to: 121, out: { kind: "fade", seconds: 0.6 } },
  { id: "stability", act: 4, from: 121, to: 127.5, out: { kind: "wipe", seconds: 0.4 } },
  { id: "counters", act: 4, from: 127.5, to: 133 },
  // Act 5: finale (hard cut on the last rise)
  { id: "montage", act: 5, from: 133, to: 141, out: { kind: "fade", seconds: 0.4 } },
  { id: "pillars", act: 5, from: 141, to: 145, out: { kind: "fade", seconds: 0.6 } },
  { id: "endcard", act: 5, from: 145, to: 150 },
];

export const sec = (s: number) => Math.round(s * FPS);

/** Frames of each scene once the transitions overlap: see the note at the top. */
export function layout() {
  return SCENES.map((scene, i) => {
    const before = i > 0 ? SCENES[i - 1].out : undefined;
    const lead = before ? sec(before.seconds) / 2 : 0;
    const tail = scene.out ? sec(scene.out.seconds) / 2 : 0;
    return {
      scene,
      frames: sec(scene.to) - sec(scene.from) + lead + tail,
      transition: scene.out ? sec(scene.out.seconds) : 0,
      /** Frame of the scene's own start inside its sequence. */
      lead,
    };
  });
}

/** Fails loudly when the scenes do not add up to exactly 150 seconds. */
export function checkTimeline() {
  SCENES.forEach((s, i) => {
    if (i === 0 && s.from !== 0) throw new Error("the first scene must start at 0");
    if (i > 0 && SCENES[i - 1].to !== s.from) throw new Error(`gap or overlap before ${s.id}`);
    if (s.out && sec(s.out.seconds) % 2) throw new Error(`odd transition after ${s.id}`);
  });
  const total = layout().reduce((t, l) => t + l.frames - l.transition, 0);
  if (SCENES[SCENES.length - 1].to !== DURATION_SECONDS || total !== DURATION_FRAMES) {
    throw new Error(`the timeline lasts ${total} frames instead of ${DURATION_FRAMES}`);
  }
}
