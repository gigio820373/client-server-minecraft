import React from "react";
import { AbsoluteFill, interpolate } from "remotion";
import { C, FONT } from "../config/theme";
import { Background, Chip, clamp, Eyebrow, FeatureFrame, Fit, Kinetic, Panel, pop, rand, ramp, useLayout, useT, wobble } from "../components/core";
import { IsoCity } from "../components/city";
import { Count, Icon, LineChart, Phone, Stones } from "../components/visuals";

/* ---------- 1:53.5 under the hood ---------- */

const TECH = [
  { icon: "cpu", k: "Rust + Tokio", v: "il motore, cairnd" },
  { icon: "disk", k: "Tauri", v: "l'app per Windows" },
  { icon: "pad", k: "SwiftUI · Liquid Glass", v: "l'app nativa per Mac" },
  { icon: "phone", k: "Kotlin + Compose", v: "l'app per Android" },
  { icon: "check", k: "SHA-256", v: "ogni download controllato" },
  { icon: "shield", k: "Log4Shell", v: "mitigato dalla 1.8 in su" },
  { icon: "lock", k: "127.0.0.1", v: "nessuna porta aperta da sola" },
  { icon: "restore", k: "Backup", v: "prima di ogni modifica rischiosa" },
];

export const Tech: React.FC = () => {
  const { isV } = useLayout();
  const { f, fps } = useT();
  const W = isV ? 860 : 1100;
  const H = isV ? 1060 : 620;
  return (
    <FeatureFrame
      eyebrow="Sotto il cofano"
      title="Fatto per *durare*."
      sub="Codice aperto, controlli su ogni file scaricato, niente rete aperta senza il tuo consenso."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, display: "grid", gridTemplateColumns: isV ? "1fr 1fr" : "1fr 1fr 1fr 1fr", gap: 18, alignContent: "center" }}>
        {TECH.map((t, i) => {
          const k = pop(f, fps, 0.4 + i * 0.32, 18, 1);
          return (
            <div key={t.k} style={{ opacity: k, transform: `translateY(${(1 - k) * 40}px)` }}>
              <Panel style={{ height: isV ? 220 : 270, boxSizing: "border-box", padding: 22 }}>
                <Icon name={t.icon} size={42} />
                <div style={{ fontSize: 24, fontWeight: 800, marginTop: 18, fontFamily: t.k.startsWith("127") ? FONT.mono : FONT.sans }}>{t.k}</div>
                <div style={{ fontSize: 18, color: C.dim, marginTop: 8, lineHeight: 1.3 }}>{t.v}</div>
              </Panel>
            </div>
          );
        })}
      </div>
    </FeatureFrame>
  );
};

/* ---------- 2:01 stability ---------- */

export const Stability: React.FC = () => {
  const { isV } = useLayout();
  const { s } = useT();
  const W = isV ? 860 : 1100;
  const H = isV ? 1060 : 660;
  const cw = isV ? W - 52 : (W - 80) / 2;
  const ch = isV ? 440 : H - 60;
  const progress = ramp(s, 0.3, 5.6, (x) => x);
  return (
    <FeatureFrame
      eyebrow="Stabilità"
      title="*20 TPS.* Anche quando entrano tutti."
      sub="Auto-Tuner e Governor tengono il tempo per tick sotto i 50 ms."
      box={{ h: [W, H], v: [W, H] }}
      tint={C.moss}
    >
      <div style={{ width: W, height: H, display: "flex", flexDirection: isV ? "column" : "row", gap: 26 }}>
        <Panel style={{ padding: 20 }}>
          <LineChart width={cw - 40} height={ch - 40} value={(x) => Math.min(20, 19.97 + wobble(x * 50, 1) * 0.05)} min={0} max={20} progress={progress} color={C.moss} label="TPS" note="dati dimostrativi" />
        </Panel>
        <Panel style={{ padding: 20 }}>
          <LineChart
            width={cw - 40}
            height={ch - 40}
            value={(x) => 22 + wobble(x * 25, 4) * 5 + Math.max(0, wobble(x * 9, 8)) * 4}
            min={0}
            max={60}
            progress={progress}
            color={C.ember}
            label="TEMPO PER TICK"
            unit="ms"
            threshold={{ v: 50, label: "50 ms", color: C.rust }}
          />
        </Panel>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 2:07.5 the numbers ---------- */

export const Counters: React.FC = () => {
  const { u, h, isV, safe } = useLayout();
  const { f, fps } = useT();
  const items = [
    { big: <Count to={100} at={0.4} suffix="%" />, small: "locale, sul tuo computer" },
    { big: <><Count to={0} from={30} at={0.8} /> €</>, small: "al mese, per sempre" },
    { big: <Count to={0} from={12} at={1.2} />, small: "limiti imposti da altri" },
    { big: <span>MIT</span>, small: "codice aperto" },
  ];
  return (
    <AbsoluteFill>
      <Background tint={C.ember} intensity={0.9} />
      <div style={{ position: "absolute", left: safe.left, top: safe.top, right: safe.right }}>
        <Eyebrow text="Il risultato" size={(isV ? 26 : 22) * u} />
      </div>
      <div
        style={{
          position: "absolute",
          left: safe.left,
          right: safe.right,
          top: isV ? h * 0.2 : h * 0.28,
          bottom: isV ? safe.bottom : h * 0.2,
          display: "grid",
          gridTemplateColumns: isV ? "1fr 1fr" : "1fr 1fr 1fr 1fr",
          gap: 28 * u,
          alignContent: "center",
        }}
      >
        {items.map((it, i) => {
          const k = pop(f, fps, 0.3 + i * 0.4, 12, 0.7);
          return (
            <div key={i} style={{ opacity: k, transform: `scale(${0.8 + 0.2 * k})`, textAlign: "left", fontFamily: FONT.sans, borderLeft: `3px solid ${C.ember}`, paddingLeft: 24 * u }}>
              <div style={{ fontSize: (isV ? 130 : 120) * u, fontWeight: 800, color: C.ink, letterSpacing: -4 * u, lineHeight: 1, textShadow: `0 0 ${50 * u}px ${C.ember}44` }}>{it.big}</div>
              <div style={{ fontSize: (isV ? 30 : 28) * u, color: C.dim, marginTop: 14 * u }}>{it.small}</div>
            </div>
          );
        })}
      </div>
    </AbsoluteFill>
  );
};

/* ---------- 2:13 fast montage on the last rise ---------- */

const SHOTS: { word: string; tint: string; draw: (s: number, f: number, fps: number) => React.ReactNode }[] = [
  {
    word: "Crea",
    tint: C.ember,
    draw: () => (
      <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 200px)", gap: 14 }}>
        {["Vanilla", "Paper", "Purpur", "Folia", "Fabric", "Quilt", "Forge", "NeoForge"].map((c, i) => (
          <Chip key={c} label={c} on={i === 1 ? 1 : 0} style={{ fontSize: 24, padding: "18px 0" }} />
        ))}
      </div>
    ),
  },
  {
    word: "Ottimizza",
    tint: C.moss,
    draw: (s) => (
      <Panel style={{ width: 760 }}>
        {[["Memoria", "6144 MB"], ["Distanza visiva", "12"], ["Java", "21 · G1"]].map(([k, v], i) => (
          <div key={k} style={{ display: "flex", justifyContent: "space-between", fontSize: 30, padding: "14px 0", borderBottom: `1px solid ${C.edge}`, opacity: ramp(s, i * 0.12, i * 0.12 + 0.2) }}>
            <span style={{ color: C.dim }}>{k}</span>
            <b>{v}</b>
          </div>
        ))}
      </Panel>
    ),
  },
  {
    word: "Monitora",
    tint: C.moss,
    draw: (s) => (
      <Panel style={{ padding: 20 }}>
        <LineChart width={760} height={360} value={(x) => 19.9 + wobble(x * 30, 2) * 0.08} min={0} max={20} progress={ramp(s, 0, 0.9, (x) => x)} color={C.moss} label="TPS" />
      </Panel>
    ),
  },
  {
    word: "Proteggi",
    tint: C.ember,
    draw: (s) => (
      <div style={{ display: "flex", gap: 30, alignItems: "center" }}>
        {[0, 1, 2, 3, 4].map((i) => (
          <div key={i} style={{ width: 70, height: 70, borderRadius: 70, background: i === 3 ? C.ember : C.moss, boxShadow: `0 0 30px ${i === 3 ? C.ember : C.moss}`, opacity: ramp(s, i * 0.1, i * 0.1 + 0.15) }} />
        ))}
      </div>
    ),
  },
  {
    word: "Condividi",
    tint: C.sand,
    draw: (s) => (
      <div style={{ display: "flex", gap: 22 }}>
        {["MA", "GI", "AL", "SA", "LU"].map((p, i) => (
          <div key={p} style={{ width: 110, height: 110, borderRadius: 26, background: [C.moss, C.ember, C.sand, C.moss, C.ember][i], color: C.deep, fontWeight: 800, fontSize: 36, display: "flex", alignItems: "center", justifyContent: "center", fontFamily: FONT.sans, transform: `translateY(${(1 - ramp(s, i * 0.08, i * 0.08 + 0.3)) * 120}px)` }}>
            {p}
          </div>
        ))}
      </div>
    ),
  },
  {
    word: "Comanda",
    tint: C.ember,
    draw: () => (
      <Phone width={300}>
        <div style={{ padding: "60px 18px", fontFamily: FONT.sans }}>
          <div style={{ fontSize: 26, fontWeight: 800, color: C.ember }}>Cairn</div>
          <div style={{ marginTop: 30, padding: 16, borderRadius: 14, background: C.slab, fontSize: 18 }}>Sopravvivenza · acceso</div>
          <div style={{ marginTop: 14, padding: 14, borderRadius: 12, background: C.ember, color: C.deep, textAlign: "center", fontWeight: 800 }}>Ferma</div>
        </div>
      </Phone>
    ),
  },
  {
    word: "Esplora",
    tint: C.ember,
    draw: (_s, f, fps) => <IsoCity size={720} frame={f} fps={fps} start={-fps * 2} />,
  },
  {
    word: "Gioca",
    tint: C.ember,
    draw: () => <Stones size={360} progress={[1, 1, 1]} glow={1} />,
  },
];

export const Montage: React.FC = () => {
  const { u, w, h, isV, safe } = useLayout();
  const { s, f, fps, len } = useT();
  const per = len / SHOTS.length;
  const i = Math.min(SHOTS.length - 1, Math.floor(s / per));
  const local = s - i * per;
  const shot = SHOTS[i];
  const zoom = interpolate(local, [0, per], [1.12, 1], clamp);
  const flash = interpolate(local, [0, 0.08], [0.55, 0], clamp);
  const area = isV
    ? { x: safe.left, y: h * 0.33, w: w - safe.left - safe.right, h: h * 0.42 }
    : { x: w * 0.42, y: h * 0.14, w: w * 0.52, h: h * 0.72 };
  return (
    <AbsoluteFill>
      <Background tint={shot.tint} intensity={1.2} />
      <div style={{ position: "absolute", inset: 0, transform: `scale(${zoom}) rotate(${(rand(i) - 0.5) * 2}deg)` }}>
        <Fit w={900} h={640} area={area}>
          <div style={{ width: 900, height: 640, display: "flex", alignItems: "center", justifyContent: "center" }}>{shot.draw(local, f - Math.round(i * per * fps), fps)}</div>
        </Fit>
      </div>
      <div style={{ position: "absolute", left: safe.left, top: isV ? safe.top + 30 * u : h * 0.38 }}>
        <div key={i} style={{ fontFamily: FONT.sans, fontWeight: 800, fontSize: (isV ? 150 : 150) * u, color: C.ink, letterSpacing: -5 * u, transform: `translateX(${(1 - ramp(local, 0, 0.18)) * -80 * u}px)`, opacity: ramp(local, 0, 0.12), textShadow: `0 0 ${60 * u}px ${shot.tint}66` }}>
          {shot.word}
          <span style={{ color: shot.tint }}>.</span>
        </div>
        <div style={{ display: "flex", gap: 10 * u, marginTop: 20 * u }}>
          {SHOTS.map((_, j) => (
            <div key={j} style={{ width: 36 * u, height: 5 * u, borderRadius: 5, background: j <= i ? shot.tint : C.edge }} />
          ))}
        </div>
      </div>
      <AbsoluteFill style={{ background: "#fff", opacity: flash, mixBlendMode: "overlay" }} />
    </AbsoluteFill>
  );
};

/* ---------- 2:21 the four pillars ---------- */

export const Pillars: React.FC = () => {
  const { u, isV, safe, w } = useLayout();
  const words = [
    { t: "Crea.", at: 0.1 },
    { t: "Ottimizza.", at: 0.55 },
    { t: "Gioca.", at: 1.0 },
    { t: "*Esplora la tua città.*", at: 1.55 },
  ];
  return (
    <AbsoluteFill>
      <Background tint={C.ember} intensity={1.3} />
      <AbsoluteFill style={{ justifyContent: "center", padding: `0 ${isV ? safe.right : w * 0.1}px 0 ${isV ? safe.left : w * 0.1}px` }}>
        {words.map((x) => (
          <Kinetic key={x.t} text={x.t} at={x.at} size={(isV ? 120 : 112) * u} align={isV ? "left" : "center"} stagger={0.08} lineHeight={1.12} />
        ))}
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

/* ---------- 2:25 end card ---------- */

export const EndCard: React.FC = () => {
  const { u, isV, h, safe } = useLayout();
  const { f, fps, s, len } = useT();
  const stones = [0, 0.1, 0.2].map((d) => pop(f, fps, 0.1 + d, 12, 0.7));
  const out = interpolate(s, [len - 0.8, len], [1, 0], clamp);
  const small = (isV ? 26 : 22) * u;
  return (
    <AbsoluteFill style={{ background: C.deep, opacity: out }}>
      <Background tint={C.ember} intensity={1} />
      <AbsoluteFill style={{ alignItems: "center", justifyContent: "center", flexDirection: "column", fontFamily: FONT.sans, textAlign: "center", paddingBottom: isV ? h * 0.12 : 0, paddingLeft: isV ? safe.left : 0, paddingRight: isV ? safe.right : 0 }}>
        <Stones size={(isV ? 220 : 180) * u} progress={stones} glow={0.8} />
        <div style={{ fontSize: (isV ? 150 : 140) * u, fontWeight: 800, color: C.ink, letterSpacing: -5 * u, marginTop: 10 * u }}>Cairn</div>
        <div style={{ opacity: ramp(s, 0.6, 1.0), fontSize: (isV ? 48 : 44) * u, fontWeight: 700, color: C.ember, marginTop: 6 * u }}>Gratis su GitHub</div>
        <div style={{ opacity: ramp(s, 0.8, 1.2), fontFamily: FONT.mono, fontSize: (isV ? 24 : 28) * u, color: C.ink, marginTop: 16 * u, padding: `${12 * u}px ${22 * u}px`, border: `1px solid ${C.edge}`, borderRadius: 12 * u, background: `${C.slab}cc` }}>
          github.com/gigio820373/client-server-minecraft
        </div>
        <div style={{ opacity: ramp(s, 1.2, 1.6), display: "flex", alignItems: "center", gap: 10 * u, fontSize: small, color: C.dim, marginTop: 26 * u }}>
          <Icon name="heart" size={small * 1.2} /> Offrimi un caffè: ko-fi.com/gigiogi820373
        </div>
        <div style={{ opacity: ramp(s, 1.5, 2.0), fontSize: small * 0.85, color: C.dim, marginTop: 30 * u, lineHeight: 1.5, maxWidth: (isV ? 860 : 1400) * u }}>
          Mappe con Arnis di Louis Erbkamm (louis-e) · Dati © OpenStreetMap contributors
          <br />
          Cairn non è un prodotto ufficiale Minecraft. Non è approvato né associato a Mojang o Microsoft.
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};
