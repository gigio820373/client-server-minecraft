import React from "react";
import { AbsoluteFill, interpolate } from "remotion";
import { C, FONT } from "../config/theme";
import { Background, clamp, EASE_IN_OUT, Eyebrow, Fit, Kinetic, pop, rand, ramp, useLayout, useT, wobble } from "../components/core";
import { AppWindow, Icon, LineChart, Stones, Terminal } from "../components/visuals";

/* ---------- 0:00 hook: the command nobody understands ---------- */

export const Hook: React.FC = () => {
  const { u, w, h, isV, safe } = useLayout();
  const { s } = useT();
  const vlines = [
    { text: "$ java -Xms4G -Xmx4G \\", at: 0.15, cps: 50, color: C.ink },
    { text: "  -XX:+UseG1GC \\", at: 0.6, cps: 60, color: C.ink },
    { text: "  -XX:+ParallelRefProcEnabled \\", at: 0.95, cps: 70, color: C.ink },
    { text: "  -XX:MaxGCPauseMillis=200 \\", at: 1.4, cps: 70, color: C.ink },
    { text: "  -XX:G1NewSizePercent=30 \\", at: 1.8, cps: 70, color: C.ink },
    { text: "  -jar server.jar nogui", at: 2.25, cps: 60, color: C.ink },
    { text: "UnsupportedClassVersionError", at: 2.75, color: C.rust },
    { text: "You need to agree to the EULA", at: 3.05, color: C.sand },
    { text: "**** FAILED TO BIND TO PORT!", at: 3.3, color: C.rust },
    { text: "java.lang.OutOfMemoryError", at: 3.5, color: C.rust },
  ];
  const lines = [
    { text: "$ java -Xms4G -Xmx4G -XX:+UseG1GC \\", at: 0.15, cps: 60, color: C.ink },
    { text: "    -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 \\", at: 0.8, cps: 80, color: C.ink },
    { text: "    -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=30 \\", at: 1.5, cps: 80, color: C.ink },
    { text: "    -jar server.jar nogui", at: 2.2, cps: 60, color: C.ink },
    { text: "Error: UnsupportedClassVersionError: class file version 65.0", at: 2.75, color: C.rust },
    { text: "You need to agree to the EULA in order to run the server.", at: 3.05, color: C.sand },
    { text: "**** FAILED TO BIND TO PORT!", at: 3.3, color: C.rust },
    { text: "Exception in thread \"main\" java.lang.OutOfMemoryError", at: 3.5, color: C.rust },
  ];
  const shake = s > 2.75 && s < 3.9 ? 10 : 0;
  const termArea = isV
    ? { x: safe.left, y: h * 0.3, w: w - safe.left - safe.right, h: h * 0.48 }
    : { x: w * 0.08, y: h * 0.1, w: w * 0.84, h: h * 0.58 };
  const push = interpolate(s, [0, 5], [1.08, 1], clamp);
  return (
    <AbsoluteFill>
      <Background tint={s > 2.7 ? C.rust : C.ember} intensity={0.8} />
      <div style={{ position: "absolute", inset: 0, transform: `scale(${push})` }}>
        <Fit w={isV ? 900 : 1300} h={isV ? 900 : 560} area={termArea}>
          <Terminal lines={isV ? vlines : lines} width={isV ? 900 : 1300} height={isV ? 900 : 560} fontSize={isV ? 34 : 24} shake={shake} title="server — bash" />
        </Fit>
      </div>
      <div
        style={{
          position: "absolute",
          left: safe.left,
          right: safe.right,
          top: isV ? safe.top + 40 * u : undefined,
          bottom: isV ? undefined : h * 0.1,
        }}
      >
        <Kinetic text="Volevi solo *giocare* con gli amici." at={2.9} size={(isV ? 86 : 84) * u} align={isV ? "left" : "center"} />
      </div>
    </AbsoluteFill>
  );
};

/* ---------- 0:05 the list of problems ---------- */

const PROBLEMS = [
  { icon: "bolt", title: "9,99 € al mese", sub: "per un hosting che lagga" },
  { icon: "code", title: "server.properties", sub: "modificato a mano, riga per riga" },
  { icon: "cpu", title: "-XX:+UseG1GC", sub: "flag JVM incomprensibili" },
  { icon: "box", title: "Il modpack crasha", sub: "e non dice perché" },
  { icon: "disk", title: "Windows ≠ Mac", sub: "ogni sistema, un setup diverso" },
];

export const Problems: React.FC = () => {
  const { u, w, h, isV, safe } = useLayout();
  const { f, fps, s } = useT();
  const cardW = isV ? w - safe.left - safe.right : w * 0.27;
  const cardH = isV ? 190 * u : 230 * u;
  const pos = (i: number) => {
    if (isV) {
      const top = safe.top + 270 * u;
      const gap = (h - safe.bottom - top - 5 * cardH) / 4;
      return { x: safe.left, y: top + i * (cardH + gap), r: (i % 2 ? 1 : -1) * 1.2 };
    }
    const col = i < 3 ? i : i - 3 + 0.5;
    const row = i < 3 ? 0 : 1;
    return { x: w * 0.08 + col * (cardW + w * 0.035), y: h * 0.32 + row * (cardH + 60 * u), r: (i % 2 ? 1.5 : -1.5) };
  };
  return (
    <AbsoluteFill>
      <Background tint={C.rust} intensity={0.7} />
      <div style={{ position: "absolute", left: safe.left, top: safe.top, right: safe.right }}>
        <Eyebrow text="Gestire un server oggi" size={(isV ? 26 : 22) * u} color={C.rust} />
        <Kinetic text="Un *casino*." at={0.1} size={(isV ? 96 : 80) * u} accent={C.rust} />
      </div>
      {PROBLEMS.map((p, i) => {
        const at = 0.35 + i * 0.7;
        const k = pop(f, fps, at, 11, 0.6);
        const { x, y, r } = pos(i);
        const crossed = ramp(s, at + 0.45, at + 0.75);
        return (
          <div
            key={i}
            style={{
              position: "absolute",
              left: x,
              top: y,
              width: cardW,
              height: cardH,
              transform: `translateY(${(1 - k) * 120 * u}px) scale(${interpolate(k, [0, 1], [1.3, 1])}) rotate(${r}deg)`,
              opacity: interpolate(k, [0, 0.4], [0, 1], clamp),
              background: `linear-gradient(160deg, ${C.slab2}, ${C.slab})`,
              border: `1px solid ${C.rust}66`,
              borderRadius: 20 * u,
              boxShadow: `0 30px 60px #000a, 0 0 40px ${C.rust}22`,
              padding: `${24 * u}px ${30 * u}px`,
              display: "flex",
              alignItems: "center",
              gap: 24 * u,
              fontFamily: FONT.sans,
            }}
          >
            <Icon name={p.icon} size={54 * u} color={C.rust} />
            <div style={{ position: "relative" }}>
              <div style={{ color: C.ink, fontSize: (isV ? 40 : 44) * u, fontWeight: 800, letterSpacing: -1, fontFamily: p.title.startsWith("-") || p.title.includes(".") ? FONT.mono : FONT.sans }}>
                {p.title}
              </div>
              <div style={{ color: C.dim, fontSize: (isV ? 26 : 28) * u, marginTop: 6 * u }}>{p.sub}</div>
              <div style={{ position: "absolute", left: 0, top: "38%", height: 4 * u, width: `${crossed * 100}%`, background: C.rust, boxShadow: `0 0 12px ${C.rust}` }} />
            </div>
          </div>
        );
      })}
    </AbsoluteFill>
  );
};

/* ---------- 0:11 friends join, the server lags ---------- */

export const Lag: React.FC = () => {
  const { u, w, h, isV, safe } = useLayout();
  const { s, f, fps } = useT();
  const tps = (x: number) => {
    const drop = interpolate(x, [0.28, 0.42, 0.62, 0.8], [0, 0.35, 0.6, 0.68], clamp);
    return Math.max(4, 20 - drop * 19.5 + wobble(x * 40, 3) * (0.3 + drop * 2.5));
  };
  const joins = ["Marco è entrato", "Giulia è entrata", "Ale è entrato", "Sara è entrata"];
  const chartW = isV ? 900 : 1100;
  const chartH = isV ? 760 : 620;
  const area = isV
    ? { x: safe.left, y: h * 0.33, w: w - safe.left - safe.right, h: h * 0.44 }
    : { x: w * 0.44, y: h * 0.12, w: w * 0.5, h: h * 0.76 };
  return (
    <AbsoluteFill>
      <Background tint={s > 2 ? C.rust : C.moss} intensity={0.8} />
      <div style={{ position: "absolute", left: safe.left, top: isV ? safe.top : h * 0.3, width: isV ? w - safe.left - safe.right : w * 0.34 }}>
        <Eyebrow text="Sabato sera, ore 21" size={(isV ? 26 : 22) * u} color={C.rust} />
        <Kinetic text="Poi entrano gli amici. *E lagga.*" at={0.15} size={(isV ? 88 : 78) * u} accent={C.rust} />
      </div>
      <Fit w={chartW} h={chartH} area={area}>
        <div style={{ width: chartW, height: chartH, background: `${C.slab}e6`, border: `1px solid ${C.edge}`, borderRadius: 22, padding: 20, boxShadow: "0 40px 90px #000a", position: "relative" }}>
          <LineChart
            width={chartW - 40}
            height={chartH - 140}
            value={tps}
            min={0}
            max={20}
            progress={ramp(s, 0.2, 5.2, EASE_IN_OUT)}
            color={(v) => (v > 18 ? C.moss : v > 13 ? C.sand : C.rust)}
            label="TPS"
            threshold={{ v: 20, label: "20 = fluido", color: C.moss }}
          />
          <div style={{ display: "flex", gap: 12, flexWrap: "wrap", padding: "8px 30px" }}>
            {joins.map((j, i) => {
              const k = pop(f, fps, 1.5 + i * 0.7);
              return (
                <div key={j} style={{ opacity: k, transform: `translateY(${(1 - k) * 20}px)`, fontFamily: FONT.sans, fontSize: 20, color: C.sand, border: `1px solid ${C.sand}55`, borderRadius: 10, padding: "8px 14px", background: `${C.sand}14` }}>
                  + {j}
                </div>
              );
            })}
          </div>
        </div>
      </Fit>
    </AbsoluteFill>
  );
};

/* ---------- 0:16.5 does it have to be this hard? ---------- */

export const Question: React.FC = () => {
  const { u, isV, safe, w } = useLayout();
  const { s, f } = useT();
  const glitch = interpolate(s, [2.2, 4.3], [0, 1], clamp);
  const off = glitch * 18 * u * (rand(f) - 0.5);
  const black = s > 4.35;
  return (
    <AbsoluteFill style={{ background: C.deep }}>
      {!black && (
        <>
          <Background tint={C.rust} intensity={0.5} />
          <AbsoluteFill style={{ alignItems: "center", justifyContent: "center", padding: `0 ${isV ? safe.right : w * 0.1}px 0 ${isV ? safe.left : w * 0.1}px` }}>
            <div style={{ transform: `translateX(${off}px) skewX(${glitch * (rand(f + 3) - 0.5) * 8}deg)`, textShadow: glitch ? `${6 * glitch * u}px 0 ${C.rust}aa, ${-6 * glitch * u}px 0 #5f8fb0aa` : undefined }}>
              <Kinetic text="Deve davvero essere *così difficile?*" at={0.2} size={(isV ? 104 : 110) * u} align="center" accent={C.rust} stagger={0.12} />
            </div>
          </AbsoluteFill>
          {glitch > 0.4 &&
            [0, 1, 2].map((i) => (
              <div key={i} style={{ position: "absolute", left: 0, right: 0, top: `${rand(f * 3 + i) * 100}%`, height: 6 * u + rand(f + i) * 30 * u, background: i % 2 ? `${C.rust}55` : `${C.ink}22`, mixBlendMode: "screen" }} />
            ))}
        </>
      )}
    </AbsoluteFill>
  );
};

/* ---------- 0:22 reveal ---------- */

export const Reveal: React.FC = () => {
  const { u, isV, h, safe } = useLayout();
  const { f, fps, s } = useT();
  const flash = interpolate(s, [0, 0.35], [0.9, 0], clamp);
  const stones = [0, 0.09, 0.18].map((d) => pop(f, fps, d, 9, 0.7));
  const letters = "Cairn".split("");
  const size = (isV ? 320 : 300) * u;
  return (
    <AbsoluteFill style={{ background: C.deep }}>
      <Background tint={C.ember} intensity={1.4} />
      <AbsoluteFill
        style={{
          background: `conic-gradient(from ${s * 20}deg at 50% ${isV ? 40 : 42}%, transparent 0deg, ${C.ember}18 20deg, transparent 40deg, transparent 90deg, ${C.ember}12 110deg, transparent 130deg, transparent 200deg, ${C.ember}18 220deg, transparent 240deg)`,
          opacity: interpolate(s, [0, 1], [0, 1], clamp),
        }}
      />
      {Array.from({ length: 36 }).map((_, i) => {
        const x = rand(i) * 100;
        const speed = 40 + rand(i + 9) * 80;
        const y = 100 - ((s * speed * 0.6 + rand(i + 4) * 100) % 110);
        return <div key={i} style={{ position: "absolute", left: `${x}%`, top: `${y}%`, width: 6 * u, height: 6 * u, background: C.ember, opacity: 0.25 + rand(i + 2) * 0.4, transform: `rotate(45deg)` }} />;
      })}
      <AbsoluteFill style={{ alignItems: "center", justifyContent: "center", flexDirection: "column", paddingBottom: isV ? h * 0.12 : 0, paddingLeft: isV ? safe.left : 0, paddingRight: isV ? safe.right : 0 }}>
        <Stones size={size} progress={stones} glow={interpolate(s, [0.2, 0.8], [0, 1], clamp)} />
        <div style={{ display: "flex", marginTop: 30 * u, fontFamily: FONT.sans, fontWeight: 800, fontSize: (isV ? 190 : 200) * u, color: C.ink, letterSpacing: -6 * u }}>
          {letters.map((l, i) => {
            const k = pop(f, fps, 0.45 + i * 0.06, 13, 0.6);
            return (
              <span key={i} style={{ display: "inline-block", opacity: k, transform: `translateY(${(1 - k) * 80 * u}px)`, textShadow: `0 0 ${60 * u}px ${C.ember}55` }}>
                {l}
              </span>
            );
          })}
        </div>
        <div style={{ marginTop: 10 * u, maxWidth: isV ? 820 * u : undefined }}>
          <Kinetic text="Il server Minecraft che vive *sul tuo computer*." at={1.5} size={(isV ? 50 : 46) * u} weight={600} color={C.dim} align="center" stagger={0.05} />
        </div>
      </AbsoluteFill>
      <AbsoluteFill style={{ background: C.emberHot, opacity: flash, mixBlendMode: "screen" }} />
    </AbsoluteFill>
  );
};

/* ---------- 0:28 the promise ---------- */

const PLATFORMS = [
  { icon: "disk", label: "Windows" },
  { icon: "cpu", label: "Mac (M1 e successivi)" },
  { icon: "phone", label: "Android" },
  { icon: "pad", label: "iPhone e iPad" },
];

export const Pitch: React.FC = () => {
  const { u, w, h, isV, safe } = useLayout();
  const { f, fps, s } = useT();
  const enter = pop(f, fps, 0.2, 18, 1);
  const tilt = interpolate(s, [0, 7], [-16, -7], clamp);
  const winArea = isV
    ? { x: w * 0.05, y: h * 0.4, w: w * 0.76, h: h * 0.32 }
    : { x: w * 0.5, y: h * 0.16, w: w * 0.42, h: h * 0.58 };
  return (
    <AbsoluteFill>
      <Background tint={C.ember} intensity={1.1} />
      <div style={{ position: "absolute", inset: 0, perspective: 1800 * u, opacity: interpolate(enter, [0, 1], [0, 0.95]) }}>
        <Fit w={1200} h={760} area={winArea} style={{ transform: `rotateY(${tilt}deg) rotateX(8deg) translateX(${(1 - enter) * 300}px)` }}>
          <AppWindow width={1200} height={760} servers={[{ name: "Sopravvivenza", info: "paper 1.21.11", on: true }, { name: "Creativa", info: "fabric 1.21.1", on: false }, { name: "Avventura-Tech", info: "neoforge 1.21.1", on: false }]}>
            <div style={{ padding: 30, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 18 }}>
              {["Console", "Prestazioni", "Amici", "Auto-Tuner", "Backup", "Mappa vera"].map((t, i) => (
                <div key={t} style={{ height: 150, border: `1px solid ${i === 5 ? C.ember : C.edge}`, borderRadius: 14, background: C.slab, padding: 18, fontSize: 22, fontWeight: 600, color: i === 5 ? C.ember : C.ink }}>
                  {t}
                  <div style={{ marginTop: 18, height: 8, width: `${40 + rand(i) * 50}%`, background: i === 5 ? C.ember : C.edge, borderRadius: 8 }} />
                  <div style={{ marginTop: 12, height: 8, width: `${30 + rand(i + 3) * 40}%`, background: C.edge, borderRadius: 8 }} />
                </div>
              ))}
            </div>
          </AppWindow>
        </Fit>
      </div>
      <div style={{ position: "absolute", left: safe.left, top: isV ? safe.top : h * 0.2, width: isV ? w - safe.left - safe.right : w * 0.42 }}>
        <Kinetic text="Il tuo computer diventa un *server Minecraft*." at={0} size={(isV ? 88 : 82) * u} />
        <Kinetic text="*Gratis.* In italiano. Sotto il tuo controllo." at={2.4} size={(isV ? 44 : 40) * u} weight={600} color={C.dim} stagger={0.1} style={{ marginTop: 30 * u }} accent={C.moss} />
      </div>
      <div
        style={{
          position: "absolute",
          left: safe.left,
          right: isV ? safe.right : undefined,
          top: isV ? h * 0.75 : undefined,
          bottom: isV ? undefined : h * 0.12,
          display: "flex",
          flexWrap: "wrap",
          gap: 16 * u,
          maxWidth: isV ? undefined : w * 0.44,
        }}
      >
        {PLATFORMS.map((p, i) => {
          const k = pop(f, fps, 5 + i * 0.12, 11, 0.6);
          return (
            <div key={p.label} style={{ display: "flex", alignItems: "center", gap: 12 * u, padding: `${14 * u}px ${20 * u}px`, borderRadius: 14 * u, border: `1px solid ${C.ember}66`, background: `${C.ember}14`, color: C.ink, fontFamily: FONT.sans, fontWeight: 600, fontSize: (isV ? 30 : 26) * u, opacity: k, transform: `scale(${interpolate(k, [0, 1], [0.6, 1])})` }}>
              <Icon name={p.icon} size={(isV ? 34 : 30) * u} />
              {p.label}
            </div>
          );
        })}
      </div>
    </AbsoluteFill>
  );
};
