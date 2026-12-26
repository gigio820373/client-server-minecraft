import React from "react";
import { Composition, staticFile } from "remotion";
import { loadFont } from "@remotion/fonts";
import { Trailer } from "./Trailer";
import { checkTimeline, DURATION_FRAMES, FPS } from "./config/timeline";

checkTimeline();

for (const [family, weight, file] of [
  ["Inter", "400", "inter-latin-400-normal.woff2"],
  ["Inter", "600", "inter-latin-600-normal.woff2"],
  ["Inter", "800", "inter-latin-800-normal.woff2"],
  ["JetBrains Mono", "400", "jetbrains-mono-latin-400-normal.woff2"],
  ["JetBrains Mono", "600", "jetbrains-mono-latin-600-normal.woff2"],
]) {
  loadFont({ family, weight, url: staticFile(`fonts/${file}`) });
}

export const Root: React.FC = () => (
  <>
    <Composition id="MinecraftTrailerHorizontal" component={Trailer} durationInFrames={DURATION_FRAMES} fps={FPS} width={1920} height={1080} />
    <Composition id="MinecraftTrailerVertical" component={Trailer} durationInFrames={DURATION_FRAMES} fps={FPS} width={1080} height={1920} />
  </>
);
