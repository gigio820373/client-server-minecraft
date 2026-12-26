import React from "react";
import { AbsoluteFill, Audio, getStaticFiles, interpolate, Sequence, staticFile, useVideoConfig } from "remotion";
import { linearTiming, TransitionSeries } from "@remotion/transitions";
import { fade } from "@remotion/transitions/fade";
import { slide } from "@remotion/transitions/slide";
import { wipe } from "@remotion/transitions/wipe";
import { EASE_IN_OUT, SceneClock } from "./components/core";
import { zoom } from "./components/zoom";
import { DURATION_FRAMES, layout, MUSIC, sec, TransitionKind } from "./config/timeline";
import { C } from "./config/theme";
import { Hook, Lag, Pitch, Problems, Question, Reveal } from "./scenes/Act1Act2";
import { Architecture, Arnis, AutoTuner, Composer, Governor, Modpack, Silence } from "./scenes/Act3a";
import { Backups, Console, Friends, Helper, Remote } from "./scenes/Act3b";
import { Counters, EndCard, Montage, Pillars, Stability, Tech } from "./scenes/Act4Act5";

const SCENE_COMPONENTS: Record<string, React.FC> = {
  hook: Hook,
  problems: Problems,
  lag: Lag,
  question: Question,
  reveal: Reveal,
  promise: Pitch,
  composer: Composer,
  architecture: Architecture,
  autotuner: AutoTuner,
  governor: Governor,
  modpack: Modpack,
  silence: Silence,
  arnis: Arnis,
  console: Console,
  backups: Backups,
  friends: Friends,
  helper: Helper,
  remote: Remote,
  tech: Tech,
  stability: Stability,
  counters: Counters,
  montage: Montage,
  pillars: Pillars,
  endcard: EndCard,
};

function presentation(kind: TransitionKind, isV: boolean) {
  switch (kind) {
    case "slide":
      return slide({ direction: isV ? "from-bottom" : "from-right" });
    case "wipe":
      return wipe({ direction: isV ? "from-top" : "from-left" });
    case "zoom":
      return zoom();
    default:
      return fade();
  }
}

/** Music volume at a frame: fade in, fade out at the end, gentle dips (MUSIC.duck). */
function musicVolume(frame: number, fps: number) {
  const t = frame / fps + MUSIC.startAt;
  const fadeIn = interpolate(t, [MUSIC.startAt, MUSIC.startAt + MUSIC.fadeIn], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const end = DURATION_FRAMES / fps;
  const fadeOut = interpolate(t, [end - MUSIC.fadeOut, end], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  let duck = 1;
  for (const [from, to, k] of MUSIC.duck) {
    const edge = 0.35;
    duck *= interpolate(t, [from - edge, from, to, to + edge], [1, k, k, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  }
  return MUSIC.volume * fadeIn * fadeOut * duck;
}

const has = (name: string) => getStaticFiles().some((f) => f.name === name);

export const Trailer: React.FC = () => {
  const { width, height, fps } = useVideoConfig();
  const isV = height > width;
  const scenes = layout();
  const items: React.ReactNode[] = [];
  scenes.forEach((l, i) => {
    const Scene = SCENE_COMPONENTS[l.scene.id];
    const tail = l.transition / 2;
    items.push(
      <TransitionSeries.Sequence key={l.scene.id} durationInFrames={l.frames} name={l.scene.id}>
        <SceneClock lead={l.lead} length={l.frames} tail={tail}>
          <Scene />
        </SceneClock>
      </TransitionSeries.Sequence>,
    );
    if (l.scene.out && i < scenes.length - 1) {
      items.push(
        <TransitionSeries.Transition
          key={`${l.scene.id}-out`}
          presentation={presentation(l.scene.out.kind, isV) as never}
          timing={linearTiming({ durationInFrames: l.transition, easing: EASE_IN_OUT })}
        />,
      );
    }
  });
  // Optional sound effects: put hit.mp3 / whoosh.mp3 in public/audio/sfx/.
  const hits = has("audio/sfx/hit.mp3") ? [22, 69, 133] : [];
  const whooshes = has("audio/sfx/whoosh.mp3")
    ? scenes.filter((l) => l.scene.out).map((l) => l.scene.to - (l.scene.out?.seconds ?? 0) / 2)
    : [];
  return (
    <AbsoluteFill style={{ background: C.deep }}>
      <TransitionSeries>{items}</TransitionSeries>
      {has(MUSIC.file) && (
        <Sequence from={sec(MUSIC.startAt)} name="musica">
          <Audio src={staticFile(MUSIC.file)} trimBefore={sec(MUSIC.trimFrom)} volume={(f) => musicVolume(f, fps)} />
        </Sequence>
      )}
      {hits.map((t) => (
        <Sequence key={`hit${t}`} from={sec(t)} durationInFrames={sec(2)}>
          <Audio src={staticFile("audio/sfx/hit.mp3")} volume={0.6} />
        </Sequence>
      ))}
      {whooshes.map((t) => (
        <Sequence key={`wh${t}`} from={Math.max(0, sec(t))} durationInFrames={sec(1.5)}>
          <Audio src={staticFile("audio/sfx/whoosh.mp3")} volume={0.25} />
        </Sequence>
      ))}
    </AbsoluteFill>
  );
};
