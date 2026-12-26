import React from "react";
import { AbsoluteFill } from "remotion";
import type { TransitionPresentation, TransitionPresentationComponentProps } from "@remotion/transitions";

/** The old scene grows and fades out while the new one settles in from slightly larger. */
const Zoom: React.FC<TransitionPresentationComponentProps<Record<string, never>>> = ({ children, presentationDirection, presentationProgress }) => {
  const p = presentationProgress;
  const entering = presentationDirection === "entering";
  const scale = entering ? 1.12 - 0.12 * p : 1 + 0.18 * p;
  const opacity = entering ? p : 1 - p;
  return <AbsoluteFill style={{ transform: `scale(${scale})`, opacity }}>{children}</AbsoluteFill>;
};

export const zoom = (): TransitionPresentation<Record<string, never>> => ({ component: Zoom, props: {} });
